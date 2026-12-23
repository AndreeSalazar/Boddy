// Multilayer causal Transformer, FP32 CUDA + cuBLAS GEMMs. Rust owns data and validation.
#include <cuda_runtime.h>
#include <cublas_v2.h>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstdint>
#include <cstring>
#include <fcntl.h>
#include <io.h>
#include <vector>
#include <algorithm>
constexpr uint32_t MAGIC=0x42445431,VERSION=4,GEN_MAGIC=0x42444731,GEN_VERSION=1;
constexpr int B=256, MAX_T=128;
struct Shape{int vocab,d,heads,layers,ff,t,params,final_norm;};
struct Off{int n1,q,k,v,o,n2,f1,f2;};
struct Sample{int active;int tokens[MAX_T],targets[MAX_T];};
struct Act{float *x,*n1,*q,*k,*v,*prob,*mix,*o,*r,*n2,*ff,*fo;Off off;};
struct Device{float *w,*g,*m,*v,*last,*norm,*logits,*loss,*row_loss,*accuracy,*row_acc,*dx1,*dx2,*dr,*dn,*dff,*dm,*dq,*dk,*dv,*dp,*ds,*correction,*rms_inv,*partials;int* step,*prediction;Sample* rows;};
[[noreturn]] static void fail(const char*s){fprintf(stderr,"%s\n",s);exit(2);}
static void cuda_ok(cudaError_t e,const char*s){if(e!=cudaSuccess){fprintf(stderr,"%s: %s\n",s,cudaGetErrorString(e));exit(3);}}
static void blas_ok(cublasStatus_t e,const char*s){if(e!=CUBLAS_STATUS_SUCCESS){fprintf(stderr,"%s: cublas %d\n",s,int(e));exit(4);}}
static uint32_t word(){uint32_t n;if(fread(&n,4,1,stdin)!=1)fail("input truncated");return n;}
static float fp(){uint32_t n=word();float f;memcpy(&f,&n,4);return f;}
template<class T> static T* alloc(size_t n,std::vector<void*>&p,size_t& bytes){T*x;cuda_ok(cudaMalloc(&x,n*sizeof(T)),"alloc");p.push_back(x);bytes+=n*sizeof(T);return x;}
static int tiles(int n){return (n+B-1)/B;}
static Off layer_offset(Shape c,int i){
 int d=c.d;int base=(c.vocab+c.t)*d+i*(2*d+4*d*d+2*d*c.ff);
 Off o{};o.n1=base;o.q=base+d;o.k=o.q+d*d;o.v=o.k+d*d;o.o=o.v+d*d;o.n2=o.o+d*d;o.f1=o.n2+d;o.f2=o.f1+d*c.ff;return o;
}
__global__ void embed(Shape c,Device a,float*x){
 int i=blockIdx.x*blockDim.x+threadIdx.x;if(i>=c.t*c.d)return;
 int t=i/c.d,j=i%c.d;const Sample& s=a.rows[*a.step];
 x[i]=a.w[s.tokens[t]*c.d+j]+a.w[c.vocab*c.d+i];
}
__global__ void rms_forward(Shape c,const float*x,const float*g,float*y){
 int t=blockIdx.x,j=threadIdx.x;__shared__ float z[B];
 float sum=0;for(int i=j;i<c.d;i+=B){float v=x[t*c.d+i];sum+=v*v;}z[j]=sum;__syncthreads();
 for(int k=B/2;k;k>>=1){if(j<k)z[j]+=z[j+k];__syncthreads();}
 float inv=rsqrtf(z[0]/float(c.d)+1e-5f);for(int i=j;i<c.d;i+=B)y[t*c.d+i]=x[t*c.d+i]*inv*g[i];
}
__global__ void rms_back(Shape c,const float*x,const float*g,const float*dy,float*dx,float*scales){
 int t=blockIdx.x,j=threadIdx.x;__shared__ float ss[B],dot[B];
 float sq=0,prod=0;for(int i=j;i<c.d;i+=B){float xval=x[t*c.d+i];sq+=xval*xval;prod+=dy[t*c.d+i]*g[i]*xval;}ss[j]=sq;dot[j]=prod;__syncthreads();
 for(int k=B/2;k;k>>=1){if(j<k){ss[j]+=ss[j+k];dot[j]+=dot[j+k];}__syncthreads();}
 float inv=rsqrtf(ss[0]/float(c.d)+1e-5f);if(!j)scales[t]=inv;for(int i=j;i<c.d;i+=B){dx[t*c.d+i]=dy[t*c.d+i]*g[i]*inv-x[t*c.d+i]*dot[0]*inv*inv*inv/float(c.d);}
}
__global__ void rms_gain(Shape c,const float*x,const float*dy,float*dg,const float*scales){
 int j=blockIdx.x*blockDim.x+threadIdx.x;if(j>=c.d)return;float sum=0;
 for(int t=0;t<c.t;t++)sum+=dy[t*c.d+j]*x[t*c.d+j]*scales[t];
 dg[j]=sum;
}
__global__ void attention(Shape c,const float*q,const float*k,float*p){
 int head=blockIdx.x/c.t,t=blockIdx.x%c.t,j=threadIdx.x,hd=c.d/c.heads,h=head*hd;
 __shared__ float a[B];float score=-INFINITY;if(j<=t&&j<c.t){score=0;for(int i=0;i<hd;i++)score+=q[t*c.d+h+i]*k[j*c.d+h+i];score/=sqrtf(float(hd));}
 a[j]=score;__syncthreads();for(int n=B/2;n;n>>=1){if(j<n)a[j]=fmaxf(a[j],a[j+n]);__syncthreads();}
 float mx=a[0];__syncthreads();float e=j<=t&&j<c.t?expf(score-mx):0;a[j]=e;__syncthreads();
 for(int n=B/2;n;n>>=1){if(j<n)a[j]+=a[j+n];__syncthreads();}
 if(j<c.t)p[(head*c.t+t)*c.t+j]=e/a[0];
}
__global__ void mix(Shape c,const float*p,const float*v,float*m){
 int i=blockIdx.x*blockDim.x+threadIdx.x;if(i>=c.t*c.d)return;
 int t=i/c.d,j=i%c.d,h=j/(c.d/c.heads);float a=0;for(int k=0;k<=t;k++)a+=p[(h*c.t+t)*c.t+k]*v[k*c.d+j];m[i]=a;
}
__global__ void sum_two(int n,const float*x,const float*y,float*z){int i=blockIdx.x*blockDim.x+threadIdx.x;if(i<n)z[i]=x[i]+y[i];}
__global__ void activate(int n,float*x){int i=blockIdx.x*blockDim.x+threadIdx.x;if(i<n)x[i]=tanhf(x[i]);}
__global__ void activate_back(int n,const float*x,float*dx){int i=blockIdx.x*blockDim.x+threadIdx.x;if(i<n)dx[i]*=1-x[i]*x[i];}
__global__ void ce(Shape c,Device a){
 int t=blockIdx.x,j=threadIdx.x;const Sample& s=a.rows[*a.step];int target=s.targets[t];float*row=a.logits+t*c.vocab;
 if(target<0){for(int i=j;i<c.vocab;i+=B)row[i]=0;if(!j){a.row_loss[t]=0;a.row_acc[t]=0;}return;}
 __shared__ float z[B],mx,den;float m=-INFINITY;
 for(int i=j;i<c.vocab;i+=B)m=fmaxf(m,row[i]);z[j]=m;__syncthreads();
 for(int k=B/2;k;k>>=1){if(j<k)z[j]=fmaxf(z[j],z[j+k]);__syncthreads();}
 if(!j)mx=z[0];__syncthreads();
 float sum=0;for(int i=j;i<c.vocab;i+=B)sum+=expf(row[i]-mx);z[j]=sum;__syncthreads();
 for(int k=B/2;k;k>>=1){if(j<k)z[j]+=z[j+k];__syncthreads();}
 if(!j){den=z[0];a.row_loss[t]=(mx+logf(den)-row[target])/float(s.active);a.row_acc[t]=float(row[target]==mx)/float(s.active);if(s.active==1){int pred=0;for(int k=1;k<c.vocab;k++)if(row[k]>row[pred])pred=k;a.prediction[*a.step]=pred;}}__syncthreads();
 for(int i=j;i<c.vocab;i+=B)row[i]=(expf(row[i]-mx)/den-float(i==target))/float(s.active);
}
__global__ void loss_sum(Shape c,Device a){float sum=0,accuracy=0;for(int i=0;i<c.t;i++){sum+=a.row_loss[i];accuracy+=a.row_acc[i];}a.loss[*a.step]=sum;a.accuracy[*a.step]=accuracy;}
__global__ void dp_kernel(Shape c,const float*dm,const float*v,float*dp){
 int i=blockIdx.x*blockDim.x+threadIdx.x;if(i>=c.heads*c.t*c.t)return;
 int j=i%c.t,t=(i/c.t)%c.t,h=(i/(c.t*c.t))*(c.d/c.heads),hd=c.d/c.heads;float z=0;
 if(j<=t)for(int k=0;k<hd;k++)z+=dm[t*c.d+h+k]*v[j*c.d+h+k];dp[i]=z;
}
__global__ void ds_kernel(Shape c,const float*p,const float*dp,float*ds){
 int row=blockIdx.x,j=threadIdx.x,t=row%c.t;
 __shared__ float z[B];int i=row*c.t+j;z[j]=j<=t&&j<c.t?p[i]*dp[i]:0;__syncthreads();
 for(int k=B/2;k;k>>=1){if(j<k)z[j]+=z[j+k];__syncthreads();}
 if(j<c.t)ds[i]=j<=t?p[i]*(dp[i]-z[0])/sqrtf(float(c.d/c.heads)):0;
}
__global__ void att_back(Shape c,const float*p,const float*ds,const float*q,const float*k,const float*dm,float*dq,float*dk,float*dv){
 int i=blockIdx.x*blockDim.x+threadIdx.x;if(i>=c.t*c.d)return;
 int t=i/c.d,j=i%c.d,h=j/(c.d/c.heads);float a=0,b=0,z=0;
 for(int n=0;n<=t;n++)a+=ds[(h*c.t+t)*c.t+n]*k[n*c.d+j];
 for(int n=t;n<c.t;n++){b+=ds[(h*c.t+n)*c.t+t]*q[n*c.d+j];z+=p[(h*c.t+n)*c.t+t]*dm[n*c.d+j];}
 dq[i]=a;dk[i]=b;dv[i]=z;
}
__global__ void embed_back(Shape c,Device a,const float*dx){
 int j=blockIdx.x*blockDim.x+threadIdx.x;if(j>=c.d)return;const Sample&s=a.rows[*a.step];for(int t=0;t<c.t;t++){float v=dx[t*c.d+j];a.g[s.tokens[t]*c.d+j]+=v;a.g[(c.vocab+t)*c.d+j]=v;}
}
// Clip the global gradient norm deterministically; warm up then decay Adam LR.
__global__ void norm_partials(Shape c,Device a){
    int j=threadIdx.x,start=blockIdx.x*4096;__shared__ float z[B];float v=0;
    for(int i=start+j;i<min(c.params,start+4096);i+=B){float x=a.g[i];v+=x*x;}
    z[j]=v;__syncthreads();
    for(int k=B/2;k;k>>=1){if(j<k)z[j]+=z[j+k];__syncthreads();}
    if(!j)a.partials[blockIdx.x]=z[0];
}
__global__ void adam_correction(Shape c,Device a,int total,int offset){
    int j=threadIdx.x,n=(c.params+4095)/4096;__shared__ float z[B];float v=0;
    for(int i=j;i<n;i+=B)v+=a.partials[i];z[j]=v;__syncthreads();
    for(int k=B/2;k;k>>=1){if(j<k)z[j]+=z[j+k];__syncthreads();}
    if(!j){
        float step=float(offset+*a.step+1);a.correction[0]=1-powf(.9f,step);a.correction[1]=1-powf(.999f,step);
        float warm=fmaxf(1.f,fminf(1000.f,float(total)*.1f));
        float progress=fminf(1.f,fmaxf(0.f,(step-warm)/fmaxf(1.f,float(total)-warm)));
        a.correction[2]=fminf(1.f,step/warm)*(.1f+.9f*.5f*(1.f+cosf(3.14159265f*progress)));
        a.correction[3]=fminf(1.f,1.f/fmaxf(1e-12f,sqrtf(z[0])));
    }
}
__global__ void adam(Shape c,Device a,float rate){
    int i=blockIdx.x*blockDim.x+threadIdx.x;if(i>=c.params||rate==0)return;
    float g=a.g[i]*a.correction[3];float m=a.m[i]=.9f*a.m[i]+.1f*g;float v=a.v[i]=.999f*a.v[i]+.001f*g*g;
    a.w[i]-=rate*a.correction[2]*(m/a.correction[0])/(sqrtf(v/a.correction[1])+1e-8f);
}
__global__ void advance(Device a){++*a.step;}

static void forward_mm(cublasHandle_t h,int t,int in,int out,const float*x,const float*w,float*y){
 float one=1,zero=0;
 blas_ok(cublasSgemm(h,CUBLAS_OP_T,CUBLAS_OP_N,out,t,in,&one,w,in,x,in,&zero,y,out),"forward GEMM");
}
static void backward_mm(cublasHandle_t h,int t,int in,int out,const float*x,const float*w,const float*dy,float*dx,float*dw,float accumulate){
 float one=1,zero=0;
 blas_ok(cublasSgemm(h,CUBLAS_OP_N,CUBLAS_OP_N,in,t,out,&one,w,in,dy,out,&accumulate,dx,in),"input gradient GEMM");
 blas_ok(cublasSgemm(h,CUBLAS_OP_N,CUBLAS_OP_T,in,out,t,&one,x,in,dy,out,&zero,dw,in),"weight gradient GEMM");
}
static void norm_back(Shape c,const float*x,const float*g,const float*dy,float*dx,float*dg,float*scales,cudaStream_t st){
 rms_back<<<c.t,B,0,st>>>(c,x,g,dy,dx,scales);rms_gain<<<tiles(c.d),B,0,st>>>(c,x,dy,dg,scales);
}
static void forward_model(Shape c,Device a,std::vector<Act>&acts,cublasHandle_t h,cudaStream_t st){
 int d=c.d,t=c.t,f=c.ff,n=t*d,nf=t*f;
 embed<<<tiles(n),B,0,st>>>(c,a,acts[0].x);
 for(int i=0;i<c.layers;i++){
  Act& x=acts[i];Off o=x.off;
  rms_forward<<<t,B,0,st>>>(c,x.x,a.w+o.n1,x.n1);
  forward_mm(h,t,d,d,x.n1,a.w+o.q,x.q);forward_mm(h,t,d,d,x.n1,a.w+o.k,x.k);forward_mm(h,t,d,d,x.n1,a.w+o.v,x.v);
  attention<<<c.heads*t,B,0,st>>>(c,x.q,x.k,x.prob);
  mix<<<tiles(n),B,0,st>>>(c,x.prob,x.v,x.mix);
  forward_mm(h,t,d,d,x.mix,a.w+o.o,x.o);
  sum_two<<<tiles(n),B,0,st>>>(n,x.x,x.o,x.r);
  rms_forward<<<t,B,0,st>>>(c,x.r,a.w+o.n2,x.n2);
  forward_mm(h,t,d,f,x.n2,a.w+o.f1,x.ff);activate<<<tiles(nf),B,0,st>>>(nf,x.ff);
  forward_mm(h,t,f,d,x.ff,a.w+o.f2,x.fo);
  sum_two<<<tiles(n),B,0,st>>>(n,x.r,x.fo,i+1<c.layers?acts[i+1].x:a.last);
 }
 rms_forward<<<t,B,0,st>>>(c,a.last,a.w+c.final_norm,a.norm);
 forward_mm(h,t,d,c.vocab,a.norm,a.w,a.logits);
}
static void stage(Shape c,Device a,std::vector<Act>&acts,cublasHandle_t h,cudaStream_t st,float rate,bool backward,int total_steps,int offset){
 int d=c.d,t=c.t,f=c.ff,n=t*d,nf=t*f,na=c.heads*t*t;
 if(backward)cuda_ok(cudaMemsetAsync(a.g,0,size_t(c.params)*4,st),"clear");
 forward_model(c,a,acts,h,st);
 ce<<<t,B,0,st>>>(c,a);loss_sum<<<1,1,0,st>>>(c,a);if(!backward){advance<<<1,1,0,st>>>(a);return;}
 backward_mm(h,t,d,c.vocab,a.norm,a.w,a.logits,a.dx1,a.g,0);
 norm_back(c,a.last,a.w+c.final_norm,a.dx1,a.dx2,a.g+c.final_norm,a.rms_inv,st);
 float* cur=a.dx2;float* prev=a.dx1;
 for(int i=c.layers-1;i>=0;i--){
  Act& x=acts[i];Off o=x.off;
  backward_mm(h,t,f,d,x.ff,a.w+o.f2,cur,a.dff,a.g+o.f2,0);
  activate_back<<<tiles(nf),B,0,st>>>(nf,x.ff,a.dff);
  backward_mm(h,t,d,f,x.n2,a.w+o.f1,a.dff,a.dn,a.g+o.f1,0);
  norm_back(c,x.r,a.w+o.n2,a.dn,a.dr,a.g+o.n2,a.rms_inv,st);
  sum_two<<<tiles(n),B,0,st>>>(n,a.dr,cur,a.dr);
  backward_mm(h,t,d,d,x.mix,a.w+o.o,a.dr,a.dm,a.g+o.o,0);
  dp_kernel<<<tiles(na),B,0,st>>>(c,a.dm,x.v,a.dp);
  ds_kernel<<<c.heads*t,B,0,st>>>(c,x.prob,a.dp,a.ds);
  att_back<<<tiles(n),B,0,st>>>(c,x.prob,a.ds,x.q,x.k,a.dm,a.dq,a.dk,a.dv);
  backward_mm(h,t,d,d,x.n1,a.w+o.q,a.dq,a.dn,a.g+o.q,0);
  backward_mm(h,t,d,d,x.n1,a.w+o.k,a.dk,a.dn,a.g+o.k,1);
  backward_mm(h,t,d,d,x.n1,a.w+o.v,a.dv,a.dn,a.g+o.v,1);
  norm_back(c,x.x,a.w+o.n1,a.dn,prev,a.g+o.n1,a.rms_inv,st);
  sum_two<<<tiles(n),B,0,st>>>(n,prev,a.dr,prev);
  std::swap(cur,prev);
 }
 embed_back<<<tiles(c.d),B,0,st>>>(c,a,cur);
 if(rate>0){norm_partials<<<(c.params+4095)/4096,B,0,st>>>(c,a);adam_correction<<<1,B,0,st>>>(c,a,total_steps,offset);adam<<<tiles(c.params),B,0,st>>>(c,a,rate);}
 advance<<<1,1,0,st>>>(a);cuda_ok(cudaPeekAtLastError(),"launch");
}
// Persistent greedy inference: same GPU weights stay resident across all tokens.
// No target/completion bytes are supplied; an unexpected special token stops.
__global__ void select_prompt(Device a,int i){*a.step=i;}
__global__ void generate_one(Shape c,Device a,int eos,int limit,int*counts,int*status,int*output){
    int i=*a.step;if(status[i]!=0||counts[i]>=limit)return;
    Sample& s=a.rows[i];const float*logit=a.logits+(s.active-1)*c.vocab;
    int best=0;for(int j=1;j<c.vocab;j++)if(logit[j]>logit[best])best=j;
    if(!isfinite(logit[best])){status[i]=2;return;}
    if(best==eos){status[i]=1;return;}if(best>eos){status[i]=2;return;}
    output[i*limit+counts[i]++]=best;
    if(s.active<c.t)s.tokens[s.active++]=best;
    else{for(int j=1;j<c.t;j++)s.tokens[j-1]=s.tokens[j];s.tokens[c.t-1]=best;}
}// Stream bounded little-endian float chunks directly between disk pipe and VRAM.
static void read_device(float*dst,size_t count,bool nonnegative,const char*label){
 std::vector<float> chunk(std::min(count,size_t(1<<20)));
 for(size_t i=0;i<count;i+=chunk.size()){
  size_t n=std::min(chunk.size(),count-i);
  if(fread(chunk.data(),4,n,stdin)!=n)fail("truncated tensor");
  for(size_t j=0;j<n;j++)if(!std::isfinite(chunk[j])||(nonnegative&&chunk[j]<0))fail("invalid tensor");
  cuda_ok(cudaMemcpy(dst+i,chunk.data(),n*4,cudaMemcpyHostToDevice),label);
 }
}
static void write_device(const float*src,size_t count,bool nonnegative,const char*label){
 std::vector<float> chunk(std::min(count,size_t(1<<20)));
 for(size_t i=0;i<count;i+=chunk.size()){
  size_t n=std::min(chunk.size(),count-i);cuda_ok(cudaMemcpy(chunk.data(),src+i,n*4,cudaMemcpyDeviceToHost),label);
  for(size_t j=0;j<n;j++)if(!std::isfinite(chunk[j])||(nonnegative&&chunk[j]<0))fail("invalid output tensor");
  if(fwrite(chunk.data(),4,n,stdout)!=n)fail("tensor output");
 }
}int main(){
 if(_setmode(_fileno(stdin),_O_BINARY)==-1||_setmode(_fileno(stdout),_O_BINARY)==-1)fail("binary");
 uint32_t magic=word(),version=word();bool generation=magic==GEN_MAGIC;if((!generation&&(magic!=MAGIC||version!=VERSION))||(generation&&version!=GEN_VERSION))fail("protocol");
 Shape c{};c.vocab=int(word());c.d=int(word());c.heads=int(word());c.layers=int(word());c.ff=int(word());c.t=int(word());
 int steps=int(word()),flags=int(word());int limit=generation?flags:0;int eos=generation?int(word()):-1;float rate=generation?0.f:fp();int offset=generation?0:int(word()),schedule=generation?0:int(word());if(generation)flags=0;bool grad=flags&1,save_state=flags&2,omit_weights=flags&4,resume=flags&8;
 if(c.vocab<8||c.vocab>4096||c.d<8||c.d>1024||c.heads<1||c.heads>16||c.d%c.heads||
 c.layers<1||c.layers>24||c.ff<c.d||c.ff>4*c.d||c.t<4||c.t>MAX_T||steps<1||steps>20000||flags<0||flags>15||!(rate>=0&&rate<=.01f)||(generation&&(steps>32||limit<1||limit>256||eos<256||eos>=c.vocab)))fail("shape");
 if(!generation&&(offset<0||schedule<1||schedule>2000000||offset>schedule-steps||(resume!=(offset>0))||(resume&&rate<=0)||(save_state&&rate<=0)||(save_state&&omit_weights)))fail("optimizer contract");
 c.final_norm=(c.vocab+c.t)*c.d+c.layers*(2*c.d+4*c.d*c.d+2*c.d*c.ff);c.params=c.final_norm+c.d;if(c.params<=0||c.params>350000000)fail("parameter budget");
 std::vector<Sample> rows(steps);
 for(auto& s:rows){
  s.active=generation?int(word()):0;if(generation&&(s.active<1||s.active>c.t))fail("prompt length");for(int i=0;i<c.t;i++){s.tokens[i]=int(word());if(s.tokens[i]<0||s.tokens[i]>=c.vocab)fail("token");}
  if(!generation)for(int i=0;i<c.t;i++){s.targets[i]=int32_t(word());if(s.targets[i]<-1||s.targets[i]>=c.vocab)fail("target");if(s.targets[i]>=0)s.active++;}
  if(!s.active)fail("masked sample");
 }

 cudaDeviceProp prop{};cuda_ok(cudaGetDeviceProperties(&prop,0),"device");
 size_t free,total;cuda_ok(cudaMemGetInfo(&free,&total),"memory");
 int n=c.t*c.d,nf=c.t*c.ff,na=c.heads*c.t*c.t,nlog=c.t*c.vocab;
 bool backward=!generation&&(rate>0||grad);size_t copies=1+(backward?1:0)+(rate>0?2:0);
 size_t estimate=sizeof(float)*(copies*size_t(c.params)+c.layers*(11ull*n+nf+na)+12ull*n+nf+2ull*na+nlog+steps+c.t)+rows.size()*sizeof(Sample)+8*1024*1024;
 if(free<estimate+512ull*1024*1024)fail("VRAM reserve");
 std::vector<void*> ptrs;size_t bytes=0;auto F=[&](size_t count){return alloc<float>(count,ptrs,bytes);};
 Device a{};a.w=F(c.params);if(backward)a.g=F(c.params);if(rate>0){a.m=F(c.params);a.v=F(c.params);}a.last=F(n);a.norm=F(n);a.logits=F(nlog);a.loss=F(steps);a.row_loss=F(c.t);a.accuracy=F(steps);a.row_acc=F(c.t);
 if(backward){a.dx1=F(n);a.dx2=F(n);a.dr=F(n);a.dn=F(n);a.dff=F(nf);a.dm=F(n);a.dq=F(n);a.dk=F(n);a.dv=F(n);a.dp=F(na);a.ds=F(na);a.rms_inv=F(c.t);}if(rate>0){a.correction=F(4);a.partials=F((c.params+4095)/4096);}
 a.prediction=alloc<int>(steps,ptrs,bytes);cuda_ok(cudaMemset(a.prediction,0xff,steps*4),"predictions");a.step=alloc<int>(1,ptrs,bytes);a.rows=alloc<Sample>(steps,ptrs,bytes);
 std::vector<Act> acts(c.layers);for(int i=0;i<c.layers;i++){
  Act&x=acts[i];x.off=layer_offset(c,i);x.x=F(n);x.n1=F(n);x.q=F(n);x.k=F(n);x.v=F(n);x.prob=F(na);x.mix=F(n);x.o=F(n);x.r=F(n);x.n2=F(n);x.ff=F(nf);x.fo=F(n);
 }
 read_device(a.w,c.params,false,"upload weights");if(resume){read_device(a.m,c.params,false,"restore Adam m");read_device(a.v,c.params,true,"restore Adam v");}if(fgetc(stdin)!=EOF)fail("trailing input");cuda_ok(cudaMemcpy(a.rows,rows.data(),rows.size()*sizeof(Sample),cudaMemcpyHostToDevice),"upload rows");
 if(rate>0&&!resume){cuda_ok(cudaMemset(a.m,0,size_t(c.params)*4),"adam m");cuda_ok(cudaMemset(a.v,0,size_t(c.params)*4),"adam v");}cuda_ok(cudaMemset(a.step,0,4),"step");
 cudaStream_t st;cuda_ok(cudaStreamCreateWithFlags(&st,cudaStreamNonBlocking),"stream");
 cublasHandle_t h;blas_ok(cublasCreate(&h),"blas");blas_ok(cublasSetStream(h,st),"blas stream");blas_ok(cublasSetMathMode(h,CUBLAS_PEDANTIC_MATH),"strict FP32");
 void* work=alloc<uint8_t>(4*1024*1024,ptrs,bytes);blas_ok(cublasSetWorkspace(h,work,4*1024*1024),"workspace");
 if(generation){
    int* counts=alloc<int>(steps,ptrs,bytes);int* status=alloc<int>(steps,ptrs,bytes);int* output=alloc<int>(size_t(steps)*limit,ptrs,bytes);
    cuda_ok(cudaMemset(counts,0,steps*4),"gen counts");cuda_ok(cudaMemset(status,0,steps*4),"gen status");cuda_ok(cudaMemset(output,0,size_t(steps)*limit*4),"gen output");
    cudaGraph_t graph;cudaGraphExec_t exec;
    cuda_ok(cudaStreamBeginCapture(st,cudaStreamCaptureModeGlobal),"gen capture");forward_model(c,a,acts,h,st);generate_one<<<1,1,0,st>>>(c,a,eos,limit,counts,status,output);
    cuda_ok(cudaStreamEndCapture(st,&graph),"gen graph");cuda_ok(cudaGraphInstantiate(&exec,graph,0),"gen instantiate");
    cudaEvent_t begin,end;cuda_ok(cudaEventCreate(&begin),"event");cuda_ok(cudaEventCreate(&end),"event");cuda_ok(cudaEventRecord(begin,st),"start");
    for(int i=0;i<steps;i++){select_prompt<<<1,1,0,st>>>(a,i);for(int j=0;j<limit;j++){cuda_ok(cudaGraphLaunch(exec,st),"gen launch");if((j+1)%16==0){int done=0;cuda_ok(cudaMemcpyAsync(&done,status+i,4,cudaMemcpyDeviceToHost,st),"status");cuda_ok(cudaStreamSynchronize(st),"gen sync");if(done)break;}}}
    cuda_ok(cudaEventRecord(end,st),"end");cuda_ok(cudaEventSynchronize(end),"sync");float ms;cuda_ok(cudaEventElapsedTime(&ms,begin,end),"time");
    std::vector<int> n(steps),stopped(steps),tokens(size_t(steps)*limit);
    cuda_ok(cudaMemcpy(n.data(),counts,steps*4,cudaMemcpyDeviceToHost),"gen counts");cuda_ok(cudaMemcpy(stopped.data(),status,steps*4,cudaMemcpyDeviceToHost),"gen status");cuda_ok(cudaMemcpy(tokens.data(),output,tokens.size()*4,cudaMemcpyDeviceToHost),"gen output");
    uint32_t hdr[]={GEN_MAGIC,GEN_VERSION,uint32_t(prop.major),uint32_t(prop.minor),uint32_t(c.params),uint32_t(steps),uint32_t(limit),uint32_t(bytes/(1024*1024))};
    if(fwrite(hdr,4,8,stdout)!=8||fwrite(&ms,4,1,stdout)!=1)fail("gen header");
    for(int i=0;i<steps;i++){if(fwrite(&n[i],4,1,stdout)!=1||fwrite(&stopped[i],4,1,stdout)!=1||fwrite(tokens.data()+i*limit,4,limit,stdout)!=size_t(limit))fail("gen result");}
    fflush(stdout);cuda_ok(cudaGraphExecDestroy(exec),"gen exec");cuda_ok(cudaGraphDestroy(graph),"gen graph");cuda_ok(cudaEventDestroy(begin),"event");cuda_ok(cudaEventDestroy(end),"event");blas_ok(cublasDestroy(h),"blas");cuda_ok(cudaStreamDestroy(st),"stream");for(void*p:ptrs)cuda_ok(cudaFree(p),"free");return 0;
 }
 cudaGraph_t graph;cudaGraphExec_t exec;cuda_ok(cudaStreamBeginCapture(st,cudaStreamCaptureModeGlobal),"capture");stage(c,a,acts,h,st,rate,rate>0||grad,schedule,offset);cuda_ok(cudaStreamEndCapture(st,&graph),"graph");cuda_ok(cudaGraphInstantiate(&exec,graph,0),"instantiate");
 cudaEvent_t begin,end;cuda_ok(cudaEventCreate(&begin),"event");cuda_ok(cudaEventCreate(&end),"event");
 cuda_ok(cudaEventRecord(begin,st),"start");for(int i=0;i<steps;i++){cuda_ok(cudaGraphLaunch(exec,st),"launch graph");if((i+1)%32==0)cuda_ok(cudaStreamSynchronize(st),"batch");}
 cuda_ok(cudaEventRecord(end,st),"end");cuda_ok(cudaEventSynchronize(end),"sync");
 float ms;cuda_ok(cudaEventElapsedTime(&ms,begin,end),"timing");std::vector<float>loss(steps),accuracy(steps);std::vector<int>prediction(steps);
 cuda_ok(cudaMemcpy(loss.data(),a.loss,steps*4,cudaMemcpyDeviceToHost),"loss");cuda_ok(cudaMemcpy(accuracy.data(),a.accuracy,steps*4,cudaMemcpyDeviceToHost),"accuracy");cuda_ok(cudaMemcpy(prediction.data(),a.prediction,steps*4,cudaMemcpyDeviceToHost),"prediction");for(float x:loss)if(!std::isfinite(x))fail("bad loss");
 uint32_t hdr[]={MAGIC,VERSION,uint32_t(prop.major),uint32_t(prop.minor),uint32_t(prop.totalGlobalMem/(1024*1024)),uint32_t(c.params),uint32_t(steps),uint32_t(bytes/(1024*1024)),uint32_t(flags)};
 if(fwrite(hdr,4,9,stdout)!=9||fwrite(&ms,4,1,stdout)!=1||fwrite(loss.data(),4,steps,stdout)!=size_t(steps)||fwrite(accuracy.data(),4,steps,stdout)!=size_t(steps)||fwrite(prediction.data(),4,steps,stdout)!=size_t(steps))fail("output");
 if(!omit_weights)write_device(a.w,c.params,false,"weights output");if(grad)write_device(a.g,c.params,false,"gradient output");if(save_state){write_device(a.m,c.params,false,"Adam m output");write_device(a.v,c.params,true,"Adam v output");}
 fflush(stdout);cuda_ok(cudaGraphExecDestroy(exec),"exec");cuda_ok(cudaGraphDestroy(graph),"graph");cuda_ok(cudaEventDestroy(begin),"event");cuda_ok(cudaEventDestroy(end),"event");
 blas_ok(cublasDestroy(h),"destroy blas");cuda_ok(cudaStreamDestroy(st),"stream");for(void*p:ptrs)cuda_ok(cudaFree(p),"free");
}
