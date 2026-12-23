# Transformer 115M: Adam persistente y tensores en streaming

## Alcance
Modelo real de 16 capas causales, 12 cabezas, dimensión 768, FFN 3072,
contexto 96 y vocabulario 2131 (incluye clase y separadores). Total
114981888 parámetros propios. Todos los bloques y embeddings participan
en la retropropagación CUDA/cuBLAS; no se han reservado matrices ficticias.
El modelo débil no reemplaza los modos de conversación estables.

En una máquina con 16 GB de RAM física y RTX 3060 12 GB, no conviene
duplicar cientos de megabytes de pesos ni los estados del optimizador
en buffers Rust y C++. El protocolo binario v4 envía tensores por fragmentos
acotados de un archivo al stdin y VRAM, y recibe pesos y momentos a archivos
nuevos. Se calcula SHA-256 por streaming y se valida forma, finitud, valor
no negativo de segundo momento, procedencia de corpus, vocabulario y plan.
La inicialización por bloques conserva exactamente la misma secuencia
de RNG que la inicialización vectorial. El examen teacher forcing no devuelve
pesos innecesariamente; la generación también transmite el archivo en bloques.

## Continuidad
Adam FP32 con dos momentos guardados y calendario global de aprendizaje
(6000 pasos planeados; warmup y coseno), norma de gradiente recortada a 1.
El checkpoint incluye pasos y semilla del muestreador; al continuar se
consume la misma secuencia de RNG. Se conserva cada padre local, sin
modificarlo. Paridad fuerte: 12 pasos de una sola pasada y 6+6 en GPU
mostraron pesos, ambos momentos y pérdidas exactamente iguales.
No se cambia corpus/tokenizador/arquitectura en una continuación.

## Primera tanda real
Checkpoint multi-1798039506918324600, 1000 actualizaciones, 959 lecciones
y 30.822 tokens objetivo. Pérdida reservada 7,554 -> 2,269.
Precisión siguiente token final 57,51%; examen expandido 69,32%.
GPU 33,38 s de kernels, 37,87 s de ejecución, 1834 MiB asignados a buffers.
Tiempo total 95,79 s incluye creación, hash, verificación y recarga.
Durante una muestra nvidia-smi registró 100% de utilización, 63°C,
3541 MiB de uso global. La memoria global incluye controlador y otras apps.
No es una certificación de conocimiento completo.

## Calendario completo, 6000 pasos
Los segmentos siguientes reanudaron exactamente los acumuladores del padre y
el contador global. La prueba de gradiente CPU/GPU a dimensión 768 dio error
máximo absoluto 8,25e-5 y diferencia de pérdida 4,77e-7.

| Actualizaciones acumuladas | Pérdida desarrollo | Precisión siguiente token final | Transferencia siguiente token | Generación piloto |
| ---: | ---: | ---: | ---: | ---: |
| 1000 | 2,269 | 57,51% | 69,32% | no medida |
| 3000 | 0,889 | 81,25% | 88,72% | 0/6 |
| 6000 | 0,489 | 88,35% | 93,42% | 3/6 |

El checkpoint final es **multi-1798039858927854200**, padre
multi-1798039688768730400. Los archivos de pesos y dos momentos suman
1.379.782.656 bytes. En la última tanda se procesaron 99.007 tokens objetivo
en 98,45 s de kernels; 103,94 s con transferencia y 114,24 s totales.
El host Rust observado usó aproximadamente 15 MiB de working set y el
proceso CUDA ~400 MiB, sin almacenar simultáneamente las tres matrices
completas en RAM. Al optimizar la validación SHA y el laboratorio Rust se
redujo la sobrecarga de host de las últimas tandas.

El piloto autoregresivo final generó los tres párrafos esperados (dos en
inglés y uno en español), pero falló los tres ejercicios de código: errores
de sintaxis y números equivocados. No se activa como modelo general ni se
ejecuta texto generado. El mismo piloto de seis casos se usó antes y después
para observar progreso; no debe presentarse como una prueba final independiente
general. Se mantienen las lecciones verificadas y el diálogo estable.
## Ruta de escala
El backend admite formas verificadas de dimensión 768 y limita el protocolo
a 1024 dimensiones, 24 capas y 350M parámetros. Ese máximo es un contrato
de protección, no un modelo entrenado. 115M es aproximadamente el 7,7% de
1.500M. La meta de 1,5B necesita BF16/FP16, rematerialización y estados
de optimizador particionados/offload, mejor corpus y evaluación independiente.
Con Adam FP32 completo, 1,5B exige ~24 GB sólo para pesos, gradientes y
dos momentos, más activaciones, por encima de 12 GB. Streaming reduce
el uso de RAM del host, no elimina los límites de VRAM del entrenamiento.

## Reproducción
    pwsh -NoProfile -File tools/Build-CudaMultilayer.ps1
    target/debug/boddy-cli.exe transformer-paridad
    target/debug/boddy-cli.exe transformer-estado-paridad
    target/debug/boddy-cli.exe transformer-100m 1000
    target/debug/boddy-cli.exe transformer-continuar ID 2000
    target/debug/boddy-cli.exe transformer-generar-100m ID

Checkpoint local data/lexical/multi-* (pesos y Adam no se suben a Git).
Los exámenes JSON en evals son generados, no fuentes mantenidas a mano.
