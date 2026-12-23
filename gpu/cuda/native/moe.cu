// CUDA MoE block: token router, stable sparse dispatch, per-expert cuBLAS,
// reverse-mode gradients and optional resident SGD. Input is bounded binary.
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
constexpr uint32_t MAGIC=0x42444d31, VERSION=1;
constexpr int B=256;
struct Shape {int d,h,e,k,t,p;};
[[noreturn]] static void fail(const char*s){fprintf(stderr,"%s\n",s);exit(2);}
static void ck(cudaError_t e,const char*s){if(e!=cudaSuccess){fprintf(stderr,"%s: %s\n",s,cudaGetErrorString(e));exit(3);}}
static void bk(cublasStatus_t e){if(e!=CUBLAS_STATUS_SUCCESS){fprintf(stderr,"cuBLAS %d\n",int(e));exit(4);}}
uint32_t word(){uint32_t u;if(fread(&u,4,1,stdin)!=1)fail("truncated input");return u;}
float fp(){uint32_t u=word();float f;memcpy(&f,&u,4);if(!std::isfinite(f))fail("nonfinite input");return f;}
template<typename T> T* alloc(size_t n,std::vector<void*>&p,size_t&bytes){T*x;ck(cudaMalloc(&x,n*sizeof(T)),"alloc");p.push_back(x);bytes+=n*sizeof(T);return x;}
template<typename T> void upload(T*p,const std::vector<T>&v){ck(cudaMemcpy(p,v.data(),v.size()*sizeof(T),cudaMemcpyHostToDevice),"upload");}
template<typename T> std::vector<T> download(T*p,size_t n){std::vector<T> v(n);ck(cudaMemcpy(v.data(),p,n*sizeof(T),cudaMemcpyDeviceToHost),"download");return v;}
template<typename T> void emit(const std::vector<T>&v){if(fwrite(v.data(),sizeof(T),v.size(),stdout)!=v.size())fail("write");}
static int tiles(int n){return (n+B-1)/B;}
static void mm(cublasHandle_t h,int n,int in,int out,const float*x,const float*w,float*y){
 float a=1,b=0;bk(cublasSgemm(h,CUBLAS_OP_T,CUBLAS_OP_N,out,n,in,&a,w,in,x,in,&b,y,out));
}
static void back(cublasHandle_t h,int n,int in,int out,const float*x,const float*w,const float*dy,float*dx,float*dw){
 float a=1,b=0;
 bk(cublasSgemm(h,CUBLAS_OP_N,CUBLAS_OP_N,in,n,out,&a,w,in,dy,out,&b,dx,in));
 bk(cublasSgemm(h,CUBLAS_OP_N,CUBLAS_OP_T,in,out,n,&a,x,in,dy,out,&b,dw,in));
}
__global__ void router(Shape c,const float*z,float*prob,int*ids,float*g){
 int t=blockIdx.x*blockDim.x+threadIdx.x;if(t>=c.t)return;
 float m=-INFINITY;for(int i=0;i<c.e;i++)m=fmaxf(m,z[t*c.e+i]);
 float total=0;for(int i=0;i<c.e;i++){float p=expf(z[t*c.e+i]-m);prob[t*c.e+i]=p;total+=p;}
 for(int i=0;i<c.e;i++)prob[t*c.e+i]/=total;
 uint32_t used=0;float norm=0;
 for(int j=0;j<c.k;j++){
  int best=-1;float val=-INFINITY;
  for(int i=0;i<c.e;i++)if(!(used&(1u<<i))&&(best<0||z[t*c.e+i]>val)){best=i;val=z[t*c.e+i];}
  ids[t*c.k+j]=best;used|=1u<<best;float p=expf(val-m);g[t*c.k+j]=p;norm+=p;
 }
 for(int j=0;j<c.k;j++)g[t*c.k+j]/=norm;
}
// One thread per expert, scans selected slots in token order. No atomics,
// deterministic reference dispatch; later optimize with histogram/scan.
__global__ void count_routes(Shape c,const int*ids,int*counts){
 int e=threadIdx.x;if(e>=c.e)return;int n=0;
 for(int i=0;i<c.t*c.k;i++)n+=ids[i]==e;counts[e]=n;
}
__global__ void prefix(Shape c,const int*counts,int*off){
 int n=0;for(int i=0;i<c.e;i++){off[i]=n;n+=counts[i];}off[c.e]=n;
}
__global__ void dispatch(Shape c,const int*ids,const int*off,int*slots,int*reverse){
 int e=threadIdx.x;if(e>=c.e)return;int p=off[e];
 for(int i=0;i<c.t*c.k;i++)if(ids[i]==e){slots[p]=i;reverse[i]=p++;}
}
__global__ void gather(Shape c,const int*slots,const float*x,float*px){
 int i=blockIdx.x*blockDim.x+threadIdx.x;if(i>=c.t*c.k*c.d)return;
 px[i]=x[(slots[i/c.d]/c.k)*c.d+i%c.d];
}
__global__ void tanh_forward(int n,float*x){int i=blockIdx.x*blockDim.x+threadIdx.x;if(i<n)x[i]=tanhf(x[i]);}
__global__ void tanh_back(int n,const float*x,float*dx){int i=blockIdx.x*blockDim.x+threadIdx.x;if(i<n)dx[i]*=1-x[i]*x[i];}
__global__ void combine(Shape c,const int*rev,const float*g,const float*py,float*y){
 int i=blockIdx.x*blockDim.x+threadIdx.x;if(i>=c.t*c.d)return;
 int t=i/c.d,j=i%c.d;float a=0;for(int k=0;k<c.k;k++){int s=t*c.k+k;a+=g[s]*py[rev[s]*c.d+j];}y[i]=a;
}
__global__ void mse(Shape c,const float*y,const float*target,float*dy){
 int i=blockIdx.x*blockDim.x+threadIdx.x;if(i<c.t*c.d)dy[i]=(y[i]-target[i])/c.t;
}
__global__ void grad_gather(Shape c,const int*slots,const float*g,const float*dy,float*pdy){
 int i=blockIdx.x*blockDim.x+threadIdx.x;if(i>=c.t*c.k*c.d)return;
 int s=slots[i/c.d];pdy[i]=g[s]*dy[(s/c.k)*c.d+i%c.d];
}
__global__ void router_back(Shape c,const int*ids,const int*reverse,const int*counts,const float*prob,
 const float*g,const float*py,const float*y,const float*dy,float*dz,float alpha){
 int t=blockIdx.x*blockDim.x+threadIdx.x;if(t>=c.t)return;
 float mean=0,aggregate=0;float slots=float(c.t*c.k);
 for(int e=0;e<c.e;e++)mean+=prob[t*c.e+e]*counts[e]/slots;
 for(int j=0;j<c.d;j++)aggregate+=dy[t*c.d+j]*y[t*c.d+j];
 for(int e=0;e<c.e;e++)dz[t*c.e+e]=alpha*c.e*prob[t*c.e+e]*(counts[e]/slots-mean);
 for(int k=0;k<c.k;k++){int s=t*c.k+k,p=reverse[s];float a=0;
  for(int j=0;j<c.d;j++)a+=dy[t*c.d+j]*py[p*c.d+j];
  dz[t*c.e+ids[s]]+=g[s]*(a-aggregate);
 }
}
__global__ void add_dx(Shape c,const int*rev,const float*pdx,float*dx){
 int i=blockIdx.x*blockDim.x+threadIdx.x;if(i>=c.t*c.d)return;
 int t=i/c.d,j=i%c.d;float a=dx[i];for(int k=0;k<c.k;k++)a+=pdx[rev[t*c.k+k]*c.d+j];dx[i]=a;
}
__global__ void sgd(int n,float*w,const float*dw,float rate){int i=blockIdx.x*blockDim.x+threadIdx.x;if(i<n)w[i]-=rate*dw[i];}
int main(){
 _setmode(_fileno(stdin),_O_BINARY);_setmode(_fileno(stdout),_O_BINARY);
 if(word()!=MAGIC||word()!=VERSION)fail("protocol");
 uint32_t d=word(),h=word(),e=word(),k=word(),t=word(),steps=word();
 float rate=fp(),alpha=fp();
 if(d<2||d>1024||h<2||h>4096||e<2||e>32||k<2||k>e||t<1||t>1024||steps>5000||rate<0||rate>0.5f||alpha<0||alpha>1||(!steps&&rate!=0))fail("shape");
 uint64_t p=uint64_t(e)*d*(1+2*h);if(p>32000000)fail("parameter budget");
 Shape c{int(d),int(h),int(e),int(k),int(t),int(p)};
 int n=c.t*c.d,s=c.t*c.k,bank=2*c.d*c.h,router_n=c.e*c.d;
 std::vector<float> hw(c.p),hx(n),htgt(n);for(float&v:hw)v=fp();for(float&v:hx)v=fp();for(float&v:htgt)v=fp();
 if(fgetc(stdin)!=EOF)fail("trailing data");
 cudaDeviceProp prop{};ck(cudaGetDeviceProperties(&prop,0),"device");
 size_t free,total;ck(cudaMemGetInfo(&free,&total),"mem");
 size_t estimate=4ull*(2ull*c.p+6ull*n+5ull*s*c.d+2ull*s*c.h+3ull*c.t*c.e+4ull*s+2ull*c.e+1);
 if(estimate+512ull*1024*1024>free)fail("VRAM reserve");
 size_t bytes=0;std::vector<void*> ptrs;
 auto F=[&](size_t n){return alloc<float>(n,ptrs,bytes);};auto I=[&](size_t n){return alloc<int>(n,ptrs,bytes);};
 float *w=F(c.p),*dw=F(c.p),*x=F(n),*target=F(n),*dy=F(n),*dx=F(n),*y=F(n);
 float *z=F(c.t*c.e),*prob=F(c.t*c.e),*dz=F(c.t*c.e),*g=F(s);
 float *px=F(s*c.d),*ph=F(s*c.h),*py=F(s*c.d),*pdy=F(s*c.d),*pdh=F(s*c.h),*pdx=F(s*c.d);
 int *ids=I(s),*slots=I(s),*rev=I(s),*counts=I(c.e),*off=I(c.e+1);
 upload(w,hw);upload(x,hx);upload(target,htgt);
 cublasHandle_t blas;bk(cublasCreate(&blas));bk(cublasSetMathMode(blas,CUBLAS_PEDANTIC_MATH));
 cudaEvent_t start,end;ck(cudaEventCreate(&start),"event");ck(cudaEventCreate(&end),"event");
 ck(cudaEventRecord(start),"start");
 std::vector<int> offsets;std::vector<float> initial;
 for(uint32_t step=0;step<=steps;step++){
  mm(blas,c.t,c.d,c.e,x,w,z);
  router<<<tiles(c.t),B>>>(c,z,prob,ids,g);count_routes<<<1,32>>>(c,ids,counts);
  prefix<<<1,1>>>(c,counts,off);dispatch<<<1,32>>>(c,ids,off,slots,rev);
  gather<<<tiles(s*c.d),B>>>(c,slots,x,px);
  offsets=download(off,c.e+1);
  for(int ex=0;ex<c.e;ex++){
   int o=offsets[ex],m=offsets[ex+1]-o;if(!m)continue;float*ew=w+router_n+ex*bank;
   mm(blas,m,c.d,c.h,px+o*c.d,ew,ph+o*c.h);
   tanh_forward<<<tiles(m*c.h),B>>>(m*c.h,ph+o*c.h);
   mm(blas,m,c.h,c.d,ph+o*c.h,ew+c.d*c.h,py+o*c.d);
  }
  combine<<<tiles(n),B>>>(c,rev,g,py,y);
  if(step==0)initial=download(y,n);
  if(steps)mse<<<tiles(n),B>>>(c,y,target,dy);else ck(cudaMemcpy(dy,target,n*4,cudaMemcpyDeviceToDevice),"dy");
  ck(cudaMemset(dw,0,c.p*4ull),"clear gradients");
  grad_gather<<<tiles(s*c.d),B>>>(c,slots,g,dy,pdy);
  router_back<<<tiles(c.t),B>>>(c,ids,rev,counts,prob,g,py,y,dy,dz,steps?alpha/c.t:alpha);
  back(blas,c.t,c.d,c.e,x,w,dz,dx,dw);
  for(int ex=0;ex<c.e;ex++){
   int o=offsets[ex],m=offsets[ex+1]-o;if(!m)continue;
   float*ew=w+router_n+ex*bank,*eg=dw+router_n+ex*bank;
   back(blas,m,c.h,c.d,ph+o*c.h,ew+c.d*c.h,pdy+o*c.d,pdh+o*c.h,eg+c.d*c.h);
   tanh_back<<<tiles(m*c.h),B>>>(m*c.h,ph+o*c.h,pdh+o*c.h);
   back(blas,m,c.d,c.h,px+o*c.d,ew,pdh+o*c.h,pdx+o*c.d,eg);
  }
  add_dx<<<tiles(n),B>>>(c,rev,pdx,dx);
  if(step<steps)sgd<<<tiles(c.p),B>>>(c.p,w,dw,rate);
  ck(cudaGetLastError(),"kernels");
 }
 ck(cudaEventRecord(end),"end");ck(cudaEventSynchronize(end),"sync");
 float ms;ck(cudaEventElapsedTime(&ms,start,end),"time");uint32_t mb;memcpy(&mb,&ms,4);
 emit(std::vector<uint32_t>{MAGIC,VERSION,uint32_t(prop.major),uint32_t(prop.minor),uint32_t(bytes/1024),uint32_t(c.p),steps,mb});
 emit(initial);emit(download(y,n));emit(download(dx,n));emit(download(w,c.p));emit(download(dw,c.p));
 emit(download(ids,s));emit(download(g,s));emit(download(counts,c.e));
 bk(cublasDestroy(blas));for(void*p:ptrs)ck(cudaFree(p),"free");cudaEventDestroy(start);cudaEventDestroy(end);
}
