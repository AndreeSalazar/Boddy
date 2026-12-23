# Boddy: generador propio bilingüe (experimento v1–v4)

No se importa ningún checkpoint, embedding, tokenizer ni arquitectura de
Qwen. El decoder causal se inicializa con semilla 19473; 6 capas, 5 cabezas,
dimensión 320, 4096 tokens BPE propios, contexto 192, pesos de entrada/salida
compartidos. 8.753.280 parámetros propios. La inferencia experimental corre
en CPU por una ruta explícita del host Rust, sin llamada al maestro:

/propio Hola, ¿cómo estás?

El corpus público está fijado por revisión y licencia Apache-2.0 en
python/sources.lock.json:

- https://huggingface.co/datasets/HuggingFaceTB/smol-smoltalk
- https://huggingface.co/datasets/bertin-project/oasst2_es_instruct_hf

11.612 diálogos (8.000 EN, 3.612 ES), 10.454 train/1.158 held sin
solapamiento de preguntas normalizadas. 2.457.607 tokens únicos de stream
de entrenamiento y 276.069 de examen (no vocabulario único). Es material
lingüístico parcialmente sintético, no conocimiento semánticamente aprobado;
filtro básico, no garantía de privacidad o exactitud. No se ejecuta código.

## Entrenamiento real

- v1 CPU 220 pasos, 112.640 targets; pérdida held 8.353 -> 6.328.
- v2 CUDA 1.800 pasos, 3.686.400 targets; pérdida held 4.236.
- v3 CUDA 1.800 pasos, otros 3.686.400 targets; pérdida held 3.646.
- v4 CUDA, 1.200 pasos de objetivo solo respuesta; 8.497 ejemplos de train
  y 948 held que caben en presupuesto; 2.340.590 targets, pérdida held de
  respuesta 4.092 -> 3.392, plena 3.557. Total 5.020 pasos y 9.826.030
  targets vistos (incluye repeticiones, no 9.8M tokens de datos distintos).
  Checkpoints conservan pesos, momentos Adam y RNG por safetensors; ver
  digests en reportes. CUDA cede ante VRAM ocupada por otras aplicaciones.

## Examen de generación

v1 produce saltos de línea; v2 repite expresiones; v3/v4 responden saludo
básico (v4 «Hola! ¿Cómo puedo ayudarte hoy?»). En las otras preguntas
generales de la prueba, el texto puede ser fluido por fragmentos pero es
incorrecto, repetitivo o irrelevante (universidad, Rust, biblioteca, historia,
cielo). La interfaz experimental no es un asistente competente. No se activa
como modelo predeterminado. No se oculta el fracaso de contenido detrás de
la mejora de pérdida. La inferencia CLI /propio añade no-repetición de
trigramas; no equivale a razonamiento ni corrige errores de significado.
Ver evals/own-language-cli-v4.json con respuestas reales, tokens y tiempos.

Siguiente: más texto natural variado y con licencias fijadas, evaluación
independiente por tema e idioma, supervisión de contenido de SUPER GRAFO
y habilidades verificadas. No se gana generalización solo repitiendo este
mismo corpus ni por inflar parámetros. Qwen sigue disponible como opción
externa local; no se cambió modo ordinario.