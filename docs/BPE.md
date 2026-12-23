# Escuela de código y tokenización BPE

## Diálogo operativo
Boddy reconoce solicitudes explícitas de ejemplos de Rust o Python y presenta
una lección del catálogo. El catálogo es código escrito y revisado, no texto
inventado por pesos. No ejecuta el código al conversar. El examen independiente
compila Rust con rustc y ejecuta Python con -I -S, pruebas concretas de salida
y directorio único local. 13/13 programas superaron sus salidas esperadas.
Reproducción: boddy-cli codigo-examen. El informe está en evals/code-school-v1.json.

## Tokenizador aprendido
BPE sobre bytes UTF-8, 1280 fusiones aprendidas con frecuencias y desempate
deterministas; 256 bytes base y 1536 tokens, sin símbolo desconocido. Separa
letras, números, puntuación y espacios para no empaquetar frases completas
memorizadas. La matriz de fusiones se comprueba para ser acíclica, sin duplicados.
5/5 textos reservados se reconstruyeron byte por byte, incluidos emojis,
acentos, indentación y saltos CRLF. La compresión es medible; no implica
comprensión. Informe evals/bpe-tokenizer-v1.json.

## Modelo mixto experimental
Entrena pesos desde cero, con el nuevo vocabulario, ejemplos de diálogo,
párrafos y 39 indicaciones de código de 13 lecciones. Conserva 256 posiciones
de contexto (128 de historia), dimensión 128, atención pregunta/historial.
La evaluación reserva 12 combinaciones narrativas y 13 preguntas de código
con formulaciones distintas; el código esperado es la lección canónica.
La evaluación del código compara bytes y no ejecuta texto neuronal desconocido.
La prueba de narrativa restaura mayúsculas de oración y nombre propio de la
fuente original (el examen word-level estaba en minúsculas).
Resultado medido: 1037856 parámetros, 491 filas (todas muestreadas), 70000 pasos CPU en 154,1 segundos. Pérdida reservada 7,346 → 1,340 (objetivos narrativos originales en minúsculas). El examen corregido a capitalización de origen y recargado conservó 3/25 exactos: 3/13 de código, 0/12 párrafos. Generó Hola mundo Rust y Python, pero confundió otras operaciones y repitió fragmentos; no se promueve al chat. Recarga de pesos, fusiones, etiquetas, hashes y salidas idénticas verificada. Conservar el motor anterior y priorizar bloques causales multicapa con atención y FFN reales, entrenamiento de secuencias y corpus diverso antes de escalar.

## Presupuesto futuro
La orden escala-modelo calcula cuatro planes decoder-only con embeddings
compartidos, Q/K/V/O, FFN convencional y RMSNorm. Solo es un plan matemático,
no una implementación de bloques ni un checkpoint entrenado.
El plan mayor tiene 1.474.938.880 parámetros: 28 bloques, dimensión 2048,
16 cabezas, FFN 8192, vocabulario 32000. Full FP32 con AdaGrad requiere
cerca de 17,7 GB decimales antes de activaciones y buffers (más que 12 GiB).
Hay que trabajar en kernels CUDA/ROCm, entrenamiento por mini-lotes,
precisión mixta/optimizadores y escalado progresivo, sin confundir almacenamiento
de SUPER GRAFO ni modelos de terceros con parámetros propios.

Comandos: tokenizador-examen, bpe-entrenar PASOS, bpe-examen ID, escala-modelo.
