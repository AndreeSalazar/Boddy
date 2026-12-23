# Examen de transferencia v1
384 programas originales de traza (192 Rust / 192 Python) con salida
verificada por compilador/interprete; 24 preguntas compuestas distintas
reservadas. Nunca se ejecuta texto generado por modelos. El criterio de
contenido acepta diferencias de espacios, no otros valores.

Qwen3.5-9B normal: 12/24 (Rust 5/12, Python 7/12).
Qwen1.5B con primer adaptador: 7/24 previo (Rust 2, Python 5).
Tras 532 actualizaciones (384 traza + 148 repaso): 5/24 (Rust 3, Python 2).
El repaso anterior paso 6/12 a 8/12 exactos, pero la transferencia empeoro.
No se promueve el adaptador nuevo. Se guardan ambos pesos por separado, base
intacta. Este resultado invalida usar solo baja perdida de entrenamiento
como certificacion de razonamiento. Proximo: contrastar respuestas
incorrectas con oraculo y ampliar salida estructurada/verificacion.