# CUDA IA: entrenamiento propio modular

La CPU (Rust) prepara datos verificados, selecciona el backend, administra
checkpoints, calcula una referencia independiente y evalúa el resultado.
`gpu/cuda` es el adaptador Rust seguro y un ejecutable nativo CUDA compilado
con NVCC; no recibe código generado, rutas arbitrarias ni instrucciones de
Qwen. Solo consume tensores y ejemplos tipados mediante stdin/stdout binario.
No requiere CUDA para compilar el workspace Rust ni altera Vulkan/WGPU.

```powershell
pwsh -NoProfile -ExecutionPolicy Bypass -File tools/Build-Cuda.ps1
cargo build -p boddy-cli --locked --offline
.\target\debug\boddy-cli.exe destilar-rust --posicional-cuda <dataset-id> 50
.\target\debug\boddy-cli.exe destilar-rust --posicional-cuda <dataset-id> 50 <pos-padre>
```

El laboratorio también puede reunir nuevas respuestas de Qwen antes del
entrenamiento con `tools/Distill-Rust.ps1 -Cuda`. El profesor se conserva
en el backend Vulkan ya verificado; en CUDA se entrenan **los pesos propios**.
Sin nueva destilación, usa el corpus que ya está en disco y Qwen apagado.

Contrato: 256 características, 96 símbolos, 12 o 32 posiciones (294.912 o 786.432 pesos); perfil amplio de 1.024 características, 96 símbolos, 32 posiciones (3.145.728 pesos); diálogo de 4.096 características y 32 posiciones (12.582.912 pesos),
máximo 256 filas y 100 épocas por llamada, entradas finitas e índices únicos.
Cada posición tiene su bloque CUDA y cada símbolo su hilo, preservando
el orden SGD de las filas por posición. Una época por lanzamiento, control
de memoria libre y una reserva de 256 MiB del adaptador. Se contrastan
los pesos (tolerancia absoluta 1e-4), la pérdida (1e-5) y las respuestas
del examen con CPU antes de escribir checkpoint. No hay fallback silencioso.
Los pesos se guardan con el mismo formato que CPU; se verifican al recargar.
El modelo padre solo se lee y se exige origen y huella del corpus exactos.

Prueba real, RTX 3060 (sm_86), CUDA Toolkit 13.3.1, 23 dic 2026:
- 50 épocas, 12/12 reformulaciones de seis operaciones conocidas.
- 50 + 50 frente a 100: pesos idénticos bit a bit, padre intacto.
- 100 épocas: error máximo CUDA/CPU ≈ 2,33e-6; pérdida 4,5643 → 0,005109.
- GPU 13,69 ms de kernels; proceso CUDA 116 ms; referencia CPU 290 ms en
  compilación Rust debug. No es un benchmark de entrenamiento de un LLM ni
  una garantía de aceleración: en modelos pequeños la transferencia y creación
  del contexto pueden dominar. CPU sigue siendo una opción válida.

Repetir con `tools/Test-CudaTraining.ps1 -DatasetId <dataset-id>` (Qwen
apagado; no usa Internet). Ver `evals/cuda-positional-v1.json`.

Para ampliar inteligencia: nuevos dominios, datos verificados diversos,
contexto más largo, capas de atención aceleradas y pruebas no vistas.
El generador actual no sustituye un modelo de lenguaje general ni se conecta
a acciones del escritorio. GPU no constituye sandbox.
