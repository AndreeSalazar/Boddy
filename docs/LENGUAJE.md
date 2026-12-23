# Lenguaje generativo local de Boddy (experimental)

El decodificador de palabras con dos cabezas de atención (pregunta y contexto causal)
se entrena desde cero en Rust. No reproduce una lista de respuestas por selección:
calcula probabilidades de la próxima palabra a partir de sus pesos. Usa tokens locales,
no cobra llamadas a servicios externos y no necesita Qwen para este experimento.
No es un LLM general ni una demostración de dominio completo de idiomas.

## Entrenamiento
- 316 ejemplos supervisados, 649 entradas de vocabulario.
- 212425 parámetros de este generador, separados del clasificador de intención.
- 60000 pasos CPU Rust, 26.7 segundos medidos en el equipo de desarrollo.
- Ventana de 64 palabras (pregunta y hasta 16 palabras previas de respuesta).
- El checkpoint comprueba hashes, dimensiones, valores finitos y recarga exacta.
- CUDA del clasificador existente no es CUDA para este generador.

## Evaluación reservada, no general
11/13 respuestas españolas simples con intención dada, 7/8 inglesas con
enrutamiento estadístico, 3/4 combinaciones de hechos y 7/8 combinaciones
narrativas bilingües exactamente correctas y ausentes del corpus. El chequeo
literal de sustantivos marcó 5/8 por dos falsos negativos (puerta/puertas y
door/doors). Las cuatro preguntas de creatividad abierta aún muestran copia
o respuestas poco pertinentes: no equivalen a creatividad general.

Los artefactos de entrenamiento se almacenan en data/lexical, fuera de Git.
El informe de evaluación incluye salidas reales. Para probar en Companion:
- /crear imagina una escena con museo y sombras
- /create imagine a scene with garden and clocks

Este modo optativo verifica el checkpoint y vuelve a evaluar las ocho
combinaciones; exige al menos seis exactas antes de producir texto. Solo devuelve
borradores, no ejecuta comandos ni reemplaza el diálogo operativo.
La siguiente etapa requiere textos bilingües más amplios con licencias y fuentes
registradas, pruebas de combinaciones nunca vistas, escritura larga, revisión
de gramática, registro, coherencia y pruebas independientes de transferencia.
