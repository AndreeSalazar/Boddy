// CUDA backend for the Rust lexical dual-attention model. No input code or paths.
#include <cuda_runtime.h>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstdint>
#include <fcntl.h>
#include <io.h>
#include <vector>

constexpr uint32_t MAGIC=0x42444C31, VERSION=2;
constexpr int MAX_CONTEXT=256, MAX_DIM=128, BLOCK=256;
struct Shape{int vocab,dim,context,history,table,params;};
struct Sample{int np,nh,target;int ids[MAX_CONTEXT];};
struct Work{float *w,*g,*acc,*q,*mix,*a,*logits,*delta,*dh,*dq,*da,*mean,*loss;int* step;};
[[noreturn]] static void fail(const char* s){fprintf(stderr,"%s\n",s);exit(2);}
static void check(cudaError_t e,const char* s){if(e!=cudaSuccess){fprintf(stderr,"%s: %s\n",s,cudaGetErrorString(e));exit(3);}}
static uint32_t word(){uint32_t n;if(fread(&n,4,1,stdin)!=1)fail("Truncated CUDA lexical input");return n;}
static float fp(){uint32_t n=word();float f;memcpy(&f,&n,4);return f;}
template<class T> static T* alloc(size_t count){T* p=nullptr;check(cudaMalloc(&p,count*sizeof(T)),"alloc");return p;}
__device__ float warp_sum(float x){for(int d=16;d>0;d>>=1)x+=__shfl_down_sync(0xffffffff,x,d);return x;}
__device__ int position(const Shape c,const Sample& s,int i){return i<s.np?i:c.context-c.history+i-s.np;}
__device__ const Sample& sample(const Sample* rows,const Work a){return rows[*a.step];}
__global__ void init_query(Shape c,Work a,const Sample* rows){
    const Sample& s=sample(rows,a);int j=threadIdx.x;if(j>=c.dim)return;
    int last=s.ids[s.np+s.nh-1],intent=s.ids[0];
    float q=a.w[last*c.dim+j]+a.w[intent*c.dim+j];
    float m=a.w[3*c.table+last*c.dim+j]+a.w[3*c.table+intent*c.dim+j];
    if(s.nh>1){int p=s.ids[s.np+s.nh-2];q+=0.5f*a.w[p*c.dim+j];m+=0.5f*a.w[3*c.table+p*c.dim+j];}
    a.q[j]=q;a.mix[j]=m;a.dq[j]=0;
}
__global__ void scores(Shape c,Work a,const Sample* rows){
    const Sample& s=sample(rows,a);
    int i=(blockIdx.x*blockDim.x+threadIdx.x)/32,lane=threadIdx.x%32;
    if(i>=s.np+s.nh)return;
    int id=s.ids[i],p=position(c,s,i);float x=0;
    for(int j=lane;j<c.dim;j+=32)x+=a.q[j]*(a.w[c.table+id*c.dim+j]+a.w[5*c.table+p*c.dim+j]);
    x=warp_sum(x);if(!lane)a.a[i]=x/sqrtf(float(c.dim));
}
__global__ void attention_weights(Work a,const Sample* rows){
    const Sample& s=sample(rows,a);int start=blockIdx.x?s.np:0,n=blockIdx.x?s.nh:s.np;
    __shared__ float scratch[BLOCK];int j=threadIdx.x;
    scratch[j]=j<n?a.a[start+j]:-INFINITY;__syncthreads();
    for(int k=BLOCK/2;k;k>>=1){if(j<k)scratch[j]=fmaxf(scratch[j],scratch[j+k]);__syncthreads();}
    float max=scratch[0];__syncthreads();
    float p=j<n?expf(a.a[start+j]-max):0;scratch[j]=p;__syncthreads();
    for(int k=BLOCK/2;k;k>>=1){if(j<k)scratch[j]+=scratch[j+k];__syncthreads();}
    if(j<n)a.a[start+j]=p/scratch[0];
}
__global__ void hidden(Shape c,Work a,const Sample* rows){
    const Sample& s=sample(rows,a);int j=threadIdx.x;if(j>=c.dim)return;
    float m=a.mix[j];for(int i=0;i<s.np+s.nh;i++)m+=0.5f*a.a[i]*a.w[2*c.table+s.ids[i]*c.dim+j];
    a.mix[j]=tanhf(m);
}
__global__ void logits(Shape c,Work a){
    int i=(blockIdx.x*blockDim.x+threadIdx.x)/32,lane=threadIdx.x%32;
    if(i>=c.vocab)return;
    float v=0;for(int j=lane;j<c.dim;j+=32)v+=a.mix[j]*a.w[4*c.table+i*c.dim+j];
    v=warp_sum(v);if(!lane)a.logits[i]=v+a.w[5*c.table+c.context*c.dim+i];
}
__global__ void output_softmax(Shape c,Work a,const Sample* rows){
    const Sample& s=sample(rows,a);
    __shared__ float v[BLOCK];__shared__ float mx,den;
    int j=threadIdx.x;float m=-INFINITY;
    for(int i=j;i<c.vocab;i+=BLOCK)m=fmaxf(m,a.logits[i]);v[j]=m;__syncthreads();
    for(int k=BLOCK/2;k;k>>=1){if(j<k)v[j]=fmaxf(v[j],v[j+k]);__syncthreads();}
    if(!j)mx=v[0];__syncthreads();
    float z=0;for(int i=j;i<c.vocab;i+=BLOCK)z+=expf(a.logits[i]-mx);v[j]=z;__syncthreads();
    for(int k=BLOCK/2;k;k>>=1){if(j<k)v[j]+=v[j+k];__syncthreads();}
    if(!j){den=v[0];float p=expf(a.logits[s.target]-mx)/den;a.loss[*a.step]=-logf(fmaxf(p,1e-20f));}__syncthreads();
    for(int i=j;i<c.vocab;i+=BLOCK)a.delta[i]=expf(a.logits[i]-mx)/den-float(i==s.target);
}
__global__ void output_gradient(Shape c,Work a){
    int i=blockIdx.x*blockDim.x+threadIdx.x;
    if(i<c.table){int token=i/c.dim,j=i%c.dim;a.g[4*c.table+i]=a.delta[token]*a.mix[j];}
    if(i<c.vocab)a.g[5*c.table+c.context*c.dim+i]=a.delta[i];
}
__global__ void hidden_gradient(Shape c,Work a){
    int j=blockIdx.x,i=threadIdx.x;__shared__ float v[BLOCK];
    float z=0;for(int t=i;t<c.vocab;t+=BLOCK)z+=a.delta[t]*a.w[4*c.table+t*c.dim+j];v[i]=z;__syncthreads();
    for(int k=BLOCK/2;k;k>>=1){if(i<k)v[i]+=v[i+k];__syncthreads();}
    if(!i)a.dh[j]=v[0]*(1-a.mix[j]*a.mix[j]);
}
__global__ void attention_derivative(Shape c,Work a,const Sample* rows){
    const Sample& s=sample(rows,a);int i=(blockIdx.x*blockDim.x+threadIdx.x)/32,lane=threadIdx.x%32;
    if(i>=s.np+s.nh)return;
    float z=0;for(int j=lane;j<c.dim;j+=32)z+=a.dh[j]*a.w[2*c.table+s.ids[i]*c.dim+j];
    z=warp_sum(z);if(!lane)a.da[i]=0.5f*z;
}
__global__ void attention_mean(Work a,const Sample* rows){
    const Sample& s=sample(rows,a);int start=blockIdx.x?s.np:0,n=blockIdx.x?s.nh:s.np,j=threadIdx.x;
    __shared__ float v[BLOCK];v[j]=j<n?a.a[start+j]*a.da[start+j]:0;__syncthreads();
    for(int k=BLOCK/2;k;k>>=1){if(j<k)v[j]+=v[j+k];__syncthreads();}
    if(!j)a.mean[blockIdx.x]=v[0];
}
// One dimension per thread, ordered contribution across token positions.
// Repeated token IDs share rows, so atomics introduced run-to-run rounding
// drift in checkpoint continuation. Distinct dimensions never alias.
__global__ void attention_back(Shape c,Work a,const Sample* rows){
    const Sample& s=sample(rows,a);int j=threadIdx.x;if(j>=c.dim)return;
    float dq=0;
    for(int i=0;i<s.np+s.nh;i++){
        int id=s.ids[i],p=position(c,s,i);
        float ds=a.a[i]*(a.da[i]-a.mean[i>=s.np])/sqrtf(float(c.dim));
        a.g[2*c.table+id*c.dim+j]+=0.5f*a.a[i]*a.dh[j];
        a.g[c.table+id*c.dim+j]+=ds*a.q[j];
        a.g[5*c.table+p*c.dim+j]+=ds*a.q[j];
        dq+=ds*(a.w[c.table+id*c.dim+j]+a.w[5*c.table+p*c.dim+j]);
    }
    a.dq[j]=dq;
}
__global__ void residual_back(Shape c,Work a,const Sample* rows){
    const Sample& s=sample(rows,a);int j=threadIdx.x;if(j>=c.dim)return;
    int last=s.ids[s.np+s.nh-1],intent=s.ids[0];
    a.g[3*c.table+last*c.dim+j]+=a.dh[j];a.g[3*c.table+intent*c.dim+j]+=a.dh[j];
    a.g[last*c.dim+j]+=a.dq[j];a.g[intent*c.dim+j]+=a.dq[j];
    if(s.nh>1){int p=s.ids[s.np+s.nh-2];a.g[3*c.table+p*c.dim+j]+=0.5f*a.dh[j];a.g[p*c.dim+j]+=0.5f*a.dq[j];}
}
__global__ void update(Shape c,Work a,float rate){
    int i=blockIdx.x*blockDim.x+threadIdx.x;if(i>=c.params)return;
    float g=a.g[i];if(g!=0){a.acc[i]+=g*g;a.w[i]-=rate*g/(sqrtf(a.acc[i])+1e-5f);}
}
__global__ void next_step(Work a){++*a.step;}
static void stage(Shape c,Work a,Sample* rows,cudaStream_t st,float rate){
    check(cudaMemsetAsync(a.g,0,size_t(c.params)*4,st),"clear gradient");
    init_query<<<1,MAX_DIM,0,st>>>(c,a,rows);
    scores<<<(c.context+7)/8,BLOCK,0,st>>>(c,a,rows);
    attention_weights<<<2,BLOCK,0,st>>>(a,rows);
    hidden<<<1,MAX_DIM,0,st>>>(c,a,rows);
    logits<<<(c.vocab+7)/8,BLOCK,0,st>>>(c,a);
    output_softmax<<<1,BLOCK,0,st>>>(c,a,rows);
    output_gradient<<<(c.table+BLOCK-1)/BLOCK,BLOCK,0,st>>>(c,a);
    hidden_gradient<<<c.dim,BLOCK,0,st>>>(c,a);
    attention_derivative<<<(c.context+7)/8,BLOCK,0,st>>>(c,a,rows);
    attention_mean<<<2,BLOCK,0,st>>>(a,rows);
    attention_back<<<1,MAX_DIM,0,st>>>(c,a,rows);
    residual_back<<<1,MAX_DIM,0,st>>>(c,a,rows);
    update<<<(c.params+BLOCK-1)/BLOCK,BLOCK,0,st>>>(c,a,rate);
    next_step<<<1,1,0,st>>>(a);
    check(cudaPeekAtLastError(),"launch");
}
int main(){
    static_assert(sizeof(float)==4&&sizeof(int)==4);
    if(_setmode(_fileno(stdin),_O_BINARY)==-1||_setmode(_fileno(stdout),_O_BINARY)==-1)fail("Binary mode missing");
    if(word()!=MAGIC||word()!=VERSION)fail("Lexical CUDA version mismatch");
    Shape c{};c.vocab=int(word());c.dim=int(word());c.context=int(word());c.history=int(word());
    int steps=int(word()),return_grad=int(word()),resume=int(word());float rate=fp();
    if(c.vocab<8||c.vocab>4096||c.dim<8||c.dim>MAX_DIM||c.context<16||c.context>MAX_CONTEXT||c.history<4||c.history>=c.context||
       steps<1||steps>150000||(return_grad!=0&&return_grad!=1)||(resume!=0&&resume!=1)||!(rate>=0.001f&&rate<=1.f))fail("Lexical CUDA bounds");
    c.table=c.vocab*c.dim;c.params=5*c.table+c.context*c.dim+c.vocab;
    std::vector<Sample> rows(steps);
    for(auto& s:rows){
        s.np=int(word());s.nh=int(word());s.target=int(word());
        if(s.np<1||s.np>c.context-c.history||s.nh<1||s.nh>c.history||s.target<0||s.target>=c.vocab)fail("Invalid sample");
        for(int i=0;i<s.np+s.nh;i++){s.ids[i]=int(word());if(s.ids[i]<0||s.ids[i]>=c.vocab)fail("Invalid token");}
    }
    std::vector<float> w(c.params);
    if(fread(w.data(),4,w.size(),stdin)!=w.size())fail("Invalid weight size");
    std::vector<float> initial_acc; if(resume){initial_acc.resize(w.size());if(fread(initial_acc.data(),4,w.size(),stdin)!=w.size())fail("Invalid optimizer size");for(float x:initial_acc)if(!std::isfinite(x)||x<0)fail("Invalid optimizer");} if(fgetc(stdin)!=EOF)fail("Trailing input");
    for(float x:w)if(!std::isfinite(x))fail("Nonfinite weights");
    cudaDeviceProp device{};check(cudaGetDeviceProperties(&device,0),"device");
    size_t free_bytes,total_bytes;check(cudaMemGetInfo(&free_bytes,&total_bytes),"memory");
    size_t needed=3*w.size()*4+rows.size()*sizeof(Sample)+size_t(steps)*4+4*(4*c.dim+2*c.context+2*c.vocab+3);
    if(free_bytes<needed+size_t(512)*1024*1024)fail("Insufficient VRAM reserve");
    Work a{};
    a.w=alloc<float>(c.params);a.g=alloc<float>(c.params);a.acc=alloc<float>(c.params);
    a.q=alloc<float>(c.dim);a.mix=alloc<float>(c.dim);a.a=alloc<float>(c.context);
    a.logits=alloc<float>(c.vocab);a.delta=alloc<float>(c.vocab);a.dh=alloc<float>(c.dim);a.dq=alloc<float>(c.dim);a.da=alloc<float>(c.context);a.mean=alloc<float>(2);a.loss=alloc<float>(steps);a.step=alloc<int>(1);
    Sample* gpu_rows=alloc<Sample>(rows.size());
    check(cudaMemcpy(a.w,w.data(),w.size()*4,cudaMemcpyHostToDevice),"weights");
    check(cudaMemcpy(gpu_rows,rows.data(),rows.size()*sizeof(Sample),cudaMemcpyHostToDevice),"samples");
    if(resume)check(cudaMemcpy(a.acc,initial_acc.data(),w.size()*4,cudaMemcpyHostToDevice),"restore acc");else check(cudaMemset(a.acc,0,w.size()*4),"acc");check(cudaMemset(a.step,0,4),"step index");
    cudaStream_t st;check(cudaStreamCreateWithFlags(&st,cudaStreamNonBlocking),"stream");
    cudaGraph_t graph;cudaGraphExec_t run;
    check(cudaStreamBeginCapture(st,cudaStreamCaptureModeGlobal),"capture");
    stage(c,a,gpu_rows,st,rate);
    check(cudaStreamEndCapture(st,&graph),"graph");
    check(cudaGraphInstantiate(&run,graph,0),"instantiate");
    cudaEvent_t begin,end;check(cudaEventCreate(&begin),"event");check(cudaEventCreate(&end),"event");
    check(cudaEventRecord(begin,st),"start");
    for(int i=0;i<steps;i++){check(cudaGraphLaunch(run,st),"graph launch");if((i+1)%128==0)check(cudaStreamSynchronize(st),"batch sync");}
    check(cudaEventRecord(end,st),"end");check(cudaEventSynchronize(end),"sync");
    float ms=0;check(cudaEventElapsedTime(&ms,begin,end),"duration");
    std::vector<float> losses(steps);check(cudaMemcpy(losses.data(),a.loss,steps*4,cudaMemcpyDeviceToHost),"loss");
    check(cudaMemcpy(w.data(),a.w,w.size()*4,cudaMemcpyDeviceToHost),"download weights");
    for(float x:w)if(!std::isfinite(x))fail("Nonfinite result");
    for(float x:losses)if(!std::isfinite(x))fail("Nonfinite loss");
    uint32_t header[]={MAGIC,VERSION,uint32_t(device.major),uint32_t(device.minor),uint32_t(device.totalGlobalMem/(1024*1024)),uint32_t(c.params),uint32_t(steps),uint32_t(needed/(1024*1024)),uint32_t(return_grad)};
    if(fwrite(header,4,9,stdout)!=9||fwrite(&ms,4,1,stdout)!=1||fwrite(losses.data(),4,steps,stdout)!=size_t(steps)||fwrite(w.data(),4,w.size(),stdout)!=w.size())fail("write");
    if(return_grad){
        std::vector<float> g(c.params),acc(c.params);check(cudaMemcpy(g.data(),a.g,g.size()*4,cudaMemcpyDeviceToHost),"grad");check(cudaMemcpy(acc.data(),a.acc,acc.size()*4,cudaMemcpyDeviceToHost),"acc");
        if(fwrite(g.data(),4,g.size(),stdout)!=g.size()||fwrite(acc.data(),4,acc.size(),stdout)!=acc.size())fail("grad write");
    }
    fflush(stdout);
    check(cudaGraphExecDestroy(run),"destroy graph exec");check(cudaGraphDestroy(graph),"destroy graph");check(cudaEventDestroy(begin),"event");check(cudaEventDestroy(end),"event");check(cudaStreamDestroy(st),"destroy stream");
    for(void* p:{(void*)a.w,(void*)a.g,(void*)a.acc,(void*)a.q,(void*)a.mix,(void*)a.a,(void*)a.logits,(void*)a.delta,(void*)a.dh,(void*)a.dq,(void*)a.da,(void*)a.mean,(void*)a.loss,(void*)a.step,(void*)gpu_rows})check(cudaFree(p),"free");
}
