# Cambio de metodo: resolver mediante herramientas verificables

El piloto GRPO no mejoro transferencia externa. En lugar de escalar otro
generador, se amplio el trazador AST restringido con mas operaciones
numericas, comparaciones, condicionales, bucles acotados y metodos
permitidos de strings/listas/mapas. Continuan los limites y no se usa
eval/exec/imports del codigo ingresado. El trazador proporciona una
respuesta solo en el subconjunto soportado y se abstiene fuera de el.
No es un sandbox general, ni una prueba de que cualquier programa Python
sea correcto.

CRUXEval-O externo: 800 funciones (MIT, Copyright (c) 2023 Meta),
https://huggingface.co/datasets/cruxeval-org/cruxeval
https://github.com/facebookresearch/cruxeval/blob/main/LICENSE
revision/huella en evals/cruxeval-manifest-v1.json. Se usa como datos:
no se ejecuta el fuente ni se usa para actualizar pesos.
Cobertura inicial: 80 correctos, 720 abstenciones, cero incorrectos
entre los aceptados. Tras ampliar operaciones genericas: 557 correctos,
243 abstenciones, cero incorrectos observados. El desarrollo de cobertura
se guio por las construcciones no soportadas del banco; no es una prueba
independiente de generalizacion neural.

En los mismos 32 ejemplos fijados: Qwen9B normal 14/32; LoRA previo 7/32;
GRPO 6/32; herramienta 22/32 y 10 abstenciones. Es comparacion de
funcionalidad sistema/herramienta con LLM, no de pesos neuronales.
Literal comparison no es la metrica oficial completa CRUXEval.

Modo Boddy: pregunta de salida Python con bloque marcado o linea
introductoria explicita activa trazador sin comando especial. No se
activa al pedir que escriba codigo o al consultar Rust. Prueba CLI:
"Que imprime este codigo Python?" seguido de a=[5,8,2,9];
print(sum(x-i for i,x in enumerate(a) if x>4)) -> 18 confirmado,
cero tokens generativos.

Curriculo de trazas separado: 224 ejemplos train, 19 reservados,
639 estados intermedios derivados por el trazador; salida de cada
programa verificada contra oraculo original. No son pensamientos
de modelo ni se ha entrenado aun un LLM con estas trazas.
Tres afirmaciones de evidencia en docs/EVIDENCIA-TRAZAS-V1.md
encoladas en SUPER GRAFO como hallazgos pendientes 4,5,6.
No aprobadas ni declaradas conocimiento vigente; se conservan las huellas
y las referencias. Los datos externos no pasan a entrenamiento.
El MoE generativo se difiere por la nueva prioridad: herramientas
verificables y aprendizaje util, no otro incremento de pesos sin pruebas.

Pruebas Python (14), suite Rust workspace y Clippy aprobaron. Captura de
resultados reales CLI y reportes en evals. No push.
