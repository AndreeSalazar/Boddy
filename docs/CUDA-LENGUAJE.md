# Entrenamiento del decodificador léxico en CUDA

CUDA 13.3, RTX 3060 SM 8.6. Puente nativo numérico con orquestación,
tokenización, muestreo, checkpoint y evaluación en Rust. Implementa forward
de doble atención, softmax, gradiente analítico completo y AdaGrad. No usa
Qwen ni un modelo externo. CUDA Graph reutiliza la secuencia de kernels;
sincronización cada 128 pasos y reserva libre de 512 MiB. La VRAM informada
como asignada es la estimación de buffers propios, no el consumo completo de
Windows/controlador. No es un Transformer multicapa ni un motor de 1,5B.

## Paridad y continuidad
- 2375 pesos: 1 y 32 pasos frente a CPU.
- 1037856 pesos: un paso con 70+90 tokens y múltiples IDs repetidos.
- Diferencia de gradiente máximo en la forma grande ~9e-8.
- La versión original usaba atomics en gradientes de IDs duplicados. Se
  sustituyeron por acumulación ordenada por dimensión; tres repeticiones de
  entrenamiento partido 16+16 frente a 32 pasos continuo, pesos, pérdidas y
  acumulador exactamente iguales en GPU.
- Checkpoint con hashes de pesos, fusiones, etiquetas, corpus y AdaGrad.
  Conserva contador de pasos y avanza el mismo RNG al reanudar. Rechaza
  incompatibilidades, corrupción, forma o valores no finitos. Un ciclo permite
  hasta 150000 pasos; límite acumulado de 1500000.

## Evidencia de entrenamiento
Mismo modelo BPE de 1037856 parámetros, 491 filas, 1568 entradas incluidas
intenciones, contexto 256. La prueba de desarrollo tiene 25 preguntas:
12 recombinaciones de relatos y 13 formulaciones desconocidas de lecciones
de código conocidas. No ejecutar texto libre; solo comparar contra referencias.

| Pasos | Motor | Duración total | Exactos desarrollo |
| --- | --- | --- | --- |
| 70000 | CPU Rust | 154,139 s | 3/25 |
| 70000 | CUDA v1 | 7,995 s | 3/25 |
| 150000 | CUDA v2 | 18,202 s | 10/25 |
| 300000 | CUDA v2, reanudado | 18,565 s adicionales | 12/25 |
| 450000 | CUDA v2, reanudado | 19,370 s adicionales | 13/25 |
| 600000 | CUDA v2, reanudado | 18,953 s adicionales | 16/25 |

La comparación aproximada 19x incluye preparación/evaluación; la prueba de
párrafos CPU inicial tenía objetivos en minúsculas y CUDA usa capitalización
original (la recarga CPU confirma los mismos 3/25 aciertos). 5,57 s de kernels
en primera pasada CUDA, 81 MiB de buffers; 160 MiB para tanda de 150k.
El modelo de 600k redujo pérdida de desarrollo hasta 0,03961; al aplicar
una prueba final con 25 paráfrasis independientes obtuvo 13/25
(10/12 párrafos, 3/13 código). El modelo mixto NO sustituye los maestros
pequeños. La siguiente mejora requiere datos variados, pruebas de código
nuevo, atención causal multicapa, FFN, normalización y entrenamiento
por lotes. Más pasos sobre las mismas 491 filas no equivalen a conocimiento universal.

## Uso
    pwsh -NoProfile -File tools/Build-CudaLexical.ps1
    target/debug/boddy-cli.exe cuda-lenguaje-paridad
    target/debug/boddy-cli.exe bpe-entrenar-cuda 150000
    target/debug/boddy-cli.exe bpe-continuar-cuda ID 150000
    target/debug/boddy-cli.exe bpe-examen-final bpe-1798037533193595600

Los informes de evals/bpe-cuda-* y evals/cuda-lexical-* se generan por prueba.
Los checkpoints grandes permanecen locales bajo data/lexical.
En el diálogo, el nivel de Rust y Python se informa con datos del examen
de código. No se declara maestría sin pruebas independientes.
