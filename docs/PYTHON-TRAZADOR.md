# Trazador restringido de Python, integrado en Boddy

La expresion de entrada se analiza como AST y se interpreta por un conjunto
limitado de nodos y operaciones que maneja Boddy. Nunca se usa eval, exec,
importacion solicitada por usuario, ni se ejecuta el programa nativo. No
constituye un sandbox general ni implementa todo Python. Si un nodo, nombre,
metodo o tipo no es admitido, se abstiene. Incluye limites de 4096 bytes,
256 nodos, 4096 pasos, 128 elementos, enteros hasta 10^12, profundidad
acotada, salida 4096 chars. Los errores del subconjunto (division por cero,
indice, etc.) son distinguibles de construcciones no soportadas.

Soporta listas, tuplas, conjuntos y mapas acotados, asignaciones, alias,
rebanadas, comprensiones de lista, sum de generadores inmediatos, for y
if acotados, funciones simples y metodos de lista/dict/string permitidos.
Sin imports, eval, exec, archivos, red, reflexion, while, generadores
perezosos ni multiplicacion de colecciones. Python se usa como host de
la maquina, no para ejecutar el fuente ingresado.

En chat: /rastrea-python print(sum([3, 7, 2]))
Rust solo llama el verificador fijo bajo python/boddy_lab/verification;
ruta fija, venv local, modo aislado -I, entrada JSON acotada y salida
estructurada. No LLM, cero tokens generativos. Si no hay venv abstencion
con error. No se usa para acciones del PC.

Prueba en banco de transferencia: 12/12 Python, donde Qwen9B normal 7/12;
banco de preferencias fresco 8/8 Python, Qwen9B normal 4/8; desafio
adicional 8/8. Esto demuestra cobertura de 28 casos de un subconjunto,
NO superioridad del modelo neuronal ni un examen totalmente independiente
del diseno de la herramienta. Usuario puede ver salida de lista, ERROR y
rechazo de importacion por CLI real. Adversariales prueban open, reflexion,
while, rango enorme, generador perezoso, nombre sombreado y ciclo de lista.
Tests Python y cargo test app/Clippy aprobados. Evidencias en evals.
