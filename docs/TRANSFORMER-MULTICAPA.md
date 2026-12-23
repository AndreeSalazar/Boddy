# Transformer causal multicapa: primeras escalas reales

Implementación independiente del decodificador léxico dual anterior:
embeddings de tokens y posición, bloques pre-RMSNorm, atención causal
multi-cabeza, proyecciones Q/K/V/O, residuales y FFN tanh; embedding de salida
compartido. Rust referencia/coordina; CUDA ejecuta forward y retropropagación
con GEMMs cuBLAS FP32 y CUDA Graph. Adam con calentamiento, decay coseno y
recorte de norma global 1 en el currículo ampliado. Las primeras corridas
usaron Adam constante. No usa pesos externos ni servicios.

## Verificación
- Tres bloques de prueba, dos cabezas, 1808 parámetros: pérdidas CPU/GPU
  exactamente iguales; 27 bancos comparados con diferencias finitas.
- Objetivo anterior no cambia al cambiar tokens futuros: diferencia 0.
- Dimensión 384 (normalización repartida): error máximo de gradiente
  finito 0,00015576, error de pérdida 9,54e-7.
- Checkpoints recargados reproducen pérdida y precisión en el examen.
- Inferencia CUDA residente: pesos cargados una vez por lote, sin transferencia
  repetida por token. La inferencia no asigna gradiente ni estados de Adam.

## Educación y tamaños
| Modelo | Parámetros | Capas / cabezas | Pasos | Precisión siguiente token final |
| --- | ---: | --- | ---: | ---: |
| base | 2.090.688 | 4 / 6 | 2.000 | 48,94% |
| base | 2.090.688 | 4 / 6 | 20.000 | 57,73% |
| amplio | 11.260.800 | 6 / 8 | 5.000 | 34,95% |
| amplio | 11.260.800 | 6 / 8 | 20.000 | 36,48% |
| ampliado, currículo + Adam controlado | 11.476.992 | 6 / 8 | 10.000 | 90,99% |
| XL, currículo + Adam controlado | 38.901.760 | 12 / 8 | 3.000 | 79,19% |

Se añadieron 468 preguntas originales de código, conceptos y relatos
bilingües (959 filas totales), más 76 preguntas reservadas. Se verificaron
224 programas cerrados distintos: 112 Rust y 112 Python. El corpus y examen
tienen sus hashes en evals/multilayer-expanded-corpus-proof.json. El currículo
usa combinaciones de ejercicios: no equivale a un conjunto masivo de textos
naturales y no demuestra creatividad general.

La evaluación de siguiente token usa teacher forcing, por lo que no mide
la respuesta completa. El 11,47M obtuvo 94,996% en el examen expandido de
siguiente token, pero sólo 12/25 y 12/76 respuestas autoregresivas exactas.
El XL obtuvo 88,03% en siguiente token expandido, pero 0/25 y 0/76 respuestas
autoregresivas exactas. Los grandes quedan experimentales, sin sustituir
el diálogo, calculadora ni lecciones verificadas. No se ejecuta código
saliente de la red. No se deben subir parámetros sin medir generalización.

El XL (dimensión 512, 12 capas, FFN 2048, contexto 96) procesó 95.234 tokens
objetivo en 39,9 s de kernels y 639 MiB de buffers de entrenamiento. Durante
una muestra nvidia-smi reportó 100% utilización, 69 °C y 2273 MiB de uso
global (incluye Windows y otros procesos). No es un máximo sostenido.
En inferencia GPU residente se evaluaron 25 + 76 respuestas del 11,47M en
~10,7 s de extremo a extremo, sin volver a cargar pesos por token.

## Ruta hacia ~1,5B
El límite actual implementado de esta ruta es ancho 512 y 12 capas.
El siguiente trabajo es checkpoints de momentos Adam (actualmente el
multicapa conserva pesos, no momentos; el léxico BPE sí reanuda AdaGrad),
preentrenamiento de secuencias más largas con corpus licenciado y verificado,
mejores instrucciones multilingües y pruebas de generación. Luego ampliar
a ~100M, con proyecciones precisas y perfiles de memoria, antes de 1,5B.
El plan de 1.474.938.880 parámetros requiere unos 23,6 GB decimales con
Adam FP32 (pesos+gradientes+dos momentos), sin activaciones; excede 12 GiB.
Se requiere precisión mixta, acumulación de gradientes, recomputación de
activaciones y offload/partición del optimizador. Los pesos de inferencia
solos son otra cuestión. No se ha entrenado 1,5B.

Comandos:
    pwsh -NoProfile -File tools/Build-CudaMultilayer.ps1
    target/debug/boddy-cli.exe transformer-paridad
    target/debug/boddy-cli.exe transformer-entrenar 20000
    target/debug/boddy-cli.exe transformer-curriculo 10000
    target/debug/boddy-cli.exe transformer-xl 3000
    target/debug/boddy-cli.exe transformer-generar-final multi-1798039008614590000

Archivos de evaluación automáticos en evals/transformer-*.json.
Pesos en data/lexical/multi-* (locales e ignorados por Git).
