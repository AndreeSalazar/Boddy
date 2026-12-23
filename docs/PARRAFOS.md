# Boddy híbrido: coherencia de párrafos y ruta a 1,5B

## Implementado
El diálogo decide primero entre protocolo social, calculadora entera exacta,
escritura creativa explícita, conocimiento citado y acciones PC autorizadas.
El modo Creativo es una preferencia, no fuerza la intención. Nunca se ejecuta
el texto generado. Las expresiones se analizan con una gramática limitada,
operaciones comprobadas y rechazo de desbordamiento/división por cero; no eval
ni shell. Las consultas de Rust/Python mantienen fuentes SUPER GRAFO.

El antiguo generador de frases conserva su checkpoint y contexto 64/16.
Un segundo decodificador genera párrafos desde pesos inicializados al azar:
128 dimensiones, 128 tokens de contexto (64 de historia), 483 palabras,
325987 parámetros, 136 ejemplos supervisados, 110000 actualizaciones CPU.
Entrenamiento medido 88,61 segundos; todos los ejemplos muestreados.
La pérdida en combinaciones reservadas bajó de 6,1841 a 0,001296.
Doce combinaciones inéditas de lugar y acontecimiento obtuvieron párrafos
de tres frases exactamente correctos, seis por idioma. El corpus construye
variantes controladas de un patrón narrativo y otras 16 historias originales.
Cuatro preguntas abiertas fuera de ese patrón devolvieron textos de entrenamiento no pertinentes. El control de salida los rechaza en diálogo, sin presentarlos como invención. La exactitud no significa dominio abierto de escritura; hay que ampliar
el vocabulario, las estructuras, los estilos y las pruebas de transferencia.

## Objetivo 1,5B, no resultado actual
Una arquitectura futura posible: 28 bloques decoder-only, d_model 2048,
16 cabezas, FFN 8192, vocabulario 32000 y embeddings de salida compartidos.
Sin contar sesgos y normalización, 28 * 12 * 2048^2 + 32000 * 2048 =
1474822144 parámetros (aprox. 1,475B). No está implementada todavía.

Con 1500M parámetros, pesos FP32 pesan 6 GB decimales; pesos, gradientes
y acumulador FP32 AdaGrad suman 18 GB antes de activaciones. Una GPU de
12 GB no basta para entrenar ese modelo completo de esa manera.
Pesos BF16 solos: 3 GB, más gradientes, estados del optimizador y activaciones.
La meta requiere tokenizador subpalabra, capas Transformer reales, datos
bilingües licenciados con procedencia, almacenamiento de checkpoints,
mini-lotes/tensores optimizados, CUDA modular y evaluación independiente.
Escalar de 0,3M a 1M, 10M, 100M y 1,5B solo si mejora el examen.
No repetir filas ni aumentar tamaños de matrices vacías para presumir parámetros.
SUPER GRAFO sigue siendo memoria verificable, no reemplaza los pesos.

## Reproducción
    cargo build -p boddy-cli --locked --offline
    target/debug/boddy-cli.exe parrafo-entrenar 110000
    target/debug/boddy-cli.exe parrafo-examen para-1798036048229425400

En el Studio, modo Boddy o Creativo:
- ¿Sabes 2 + 2?
- escribe un párrafo con museo y sombras
- write a paragraph with garden and clocks

El checkpoint vive en data/lexical/paragraphs (ignorado por Git).
Los resultados quedan en evals/paragraph-v1.json.
