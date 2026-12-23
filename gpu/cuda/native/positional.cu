// Kernel CUDA especializado; el host Rust mantiene datos, evaluación y checkpoints.
#include <cuda_runtime.h>
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <fcntl.h>
#include <io.h>
#include <vector>

constexpr int MAX_F=4096,V=96,MAX_P=32;
constexpr uint32_t MAGIC=0x42444331, VERSION=1;
struct Example{uint32_t nf,nt;uint32_t f[MAX_F],t[MAX_P];float scale;};
[[noreturn]] static void fail(const char* message){std::fprintf(stderr,"%s\n",message);std::exit(2);}
static void check(cudaError_t result,const char* stage){
    if(result!=cudaSuccess){std::fprintf(stderr,"%s: %s\n",stage,cudaGetErrorString(result));std::exit(3);}
}
static uint32_t read_word(){uint32_t v;if(std::fread(&v,4,1,stdin)!=1)fail("Entrada incompleta");return v;}

// Una posición de salida por bloque, un token por hilo. SGD conserva orden
// de filas para cada posición; las posiciones no comparten pesos.
__global__ void train_kernel(float* weights,const Example* rows,uint32_t count,uint32_t epochs,uint32_t features){
    int pos=blockIdx.x,token=threadIdx.x;
    __shared__ float probabilities[V];
    __shared__ float maximum,sum;
    float* w=weights+(pos*V+token)*features;
    for(uint32_t e=0;e<epochs;e++){
        for(uint32_t r=0;r<count;r++){
            const Example& row=rows[r];
            if(pos>=row.nt)continue;
            float value=0.0f;
            for(uint32_t i=0;i<row.nf;i++)value+=w[row.f[i]];
            probabilities[token]=value*row.scale;
            __syncthreads();
            if(token==0){
                maximum=probabilities[0];
                for(int i=1;i<V;i++)maximum=fmaxf(maximum,probabilities[i]);
            }
            __syncthreads();
            probabilities[token]=expf(probabilities[token]-maximum);
            __syncthreads();
            if(token==0){
                sum=0.0f;
                for(int i=0;i<V;i++)sum+=probabilities[i];
            }
            __syncthreads();
            float grad=(probabilities[token]/sum-float(token==row.t[pos]))*row.scale;
            for(uint32_t i=0;i<row.nf;i++)w[row.f[i]]-=0.7f*grad;
            __syncthreads();
        }
    }
}
int main(){
    static_assert(sizeof(float)==4 && sizeof(uint32_t)==4);
    if(_setmode(_fileno(stdin),_O_BINARY)==-1||_setmode(_fileno(stdout),_O_BINARY)==-1)fail("Modo binario ausente");
    if(read_word()!=MAGIC||read_word()!=VERSION)fail("Contrato incompatible");
    uint32_t features=read_word();if((features!=256&&features!=1024&&features!=MAX_F)||read_word()!=V)fail("Forma incompatible");
    uint32_t positions=read_word();if((features==256&&positions!=12&&positions!=MAX_P)||(features!=256&&positions!=MAX_P))fail("Forma incompatible");
    size_t weights_count=size_t(features)*V*positions;
    uint32_t epochs=read_word(),count=read_word();
    if(!epochs||epochs>100||!count||count>256)fail("Límites excedidos");
    std::vector<Example> rows(count);
    for(auto& row:rows){
        row.nf=read_word();row.nt=read_word();
        if(!row.nf||row.nf>features||!row.nt||row.nt>positions)fail("Fila inválida");
        for(uint32_t i=0;i<row.nf;i++){row.f[i]=read_word();if(row.f[i]>=features||(i&&row.f[i]<=row.f[i-1]))fail("Índice inválido");}
        for(uint32_t i=0;i<row.nt;i++){row.t[i]=read_word();if(row.t[i]>=V)fail("Objetivo inválido");}
        row.scale=1.0f/std::sqrt(float(row.nf));
    }
    std::vector<float> weights(weights_count);
    if(std::fread(weights.data(),4,weights_count,stdin)!=weights_count||std::fgetc(stdin)!=EOF)fail("Tamaño de pesos inválido");
    for(float value:weights)if(!std::isfinite(value))fail("Pesos no finitos");
    cudaDeviceProp device{};
    check(cudaGetDeviceProperties(&device,0),"device");
    size_t free_bytes,total_bytes;check(cudaMemGetInfo(&free_bytes,&total_bytes),"memory");
    size_t needed=weights.size()*4+rows.size()*sizeof(Example);
    if(free_bytes<needed+size_t(256)*1024*1024)fail("Reserva VRAM insuficiente");
    float* gpu_weights=nullptr;Example* gpu_rows=nullptr;
    check(cudaMalloc(&gpu_weights,weights.size()*4),"weights");
    check(cudaMalloc(&gpu_rows,rows.size()*sizeof(Example)),"rows");
    check(cudaMemcpy(gpu_weights,weights.data(),weights.size()*4,cudaMemcpyHostToDevice),"upload weights");
    check(cudaMemcpy(gpu_rows,rows.data(),rows.size()*sizeof(Example),cudaMemcpyHostToDevice),"upload rows");
    cudaEvent_t start,stop;
    check(cudaEventCreate(&start),"event start");check(cudaEventCreate(&stop),"event stop");
    // Una época por lanzamiento mantiene acotada la duración de un kernel WDDM.
    check(cudaEventRecord(start),"record start");
    for(uint32_t e=0;e<epochs;e++){
        train_kernel<<<positions,V>>>(gpu_weights,gpu_rows,count,1,features);
        check(cudaGetLastError(),"launch");
    }
    check(cudaEventRecord(stop),"record stop");check(cudaEventSynchronize(stop),"sync");
    float ms=0.0f;check(cudaEventElapsedTime(&ms,start,stop),"timing");
    check(cudaMemcpy(weights.data(),gpu_weights,weights.size()*4,cudaMemcpyDeviceToHost),"download weights");
    check(cudaEventDestroy(start),"destroy start");check(cudaEventDestroy(stop),"destroy stop");
    check(cudaFree(gpu_rows),"free rows");check(cudaFree(gpu_weights),"free weights");
    for(float value:weights)if(!std::isfinite(value))fail("Resultado no finito");
    uint32_t header[5]={MAGIC,VERSION,uint32_t(device.major),uint32_t(device.minor),uint32_t(device.totalGlobalMem/(1024*1024))};
    if(std::fwrite(header,4,5,stdout)!=5||std::fwrite(&ms,4,1,stdout)!=1||
        std::fwrite(weights.data(),4,weights_count,stdout)!=weights_count||std::fflush(stdout)!=0)fail("Error de salida");
}
