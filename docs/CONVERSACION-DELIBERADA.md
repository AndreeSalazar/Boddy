# Conversacion deliberada v1

Boddy muestra prosa libre mediante Qwen local (no pesos propios), sin llamar
servicios externos. Modo Boddy: preguntas que no resuelve el enrutador de
herramientas o creatividad generativa pasan al asistente local. Escribir
"/razona pregunta" o "/reason question" fuerza deliberacion y consulta
optativa del conocimiento vigente de SUPER GRAFO.

Dos llamadas acotadas: propuesta estructurada (answer, value, source_ids),
critica y revision por el MISMO modelo. Rust valida formato, IDs existentes,
identidad del modelo y aritmetica entera cuando la pregunta admite su
calculadora. No ejecuta texto generado ni acciones del PC. Si falla el
motor o el formato, no publica como confirmado. Cuando hay un resultado
aritmetico independiente, muestra el numero del host, incluso si el
modelo falla. Las respuestas abiertas no se consideran factual ni
semanticamente verificadas. Un filtro de dos palabras descarta coincidencias
de memoria debiles; no garantiza pertinencia semantica.

Evidencia real con Qwen3.5-9B en localhost: 87 de (17+8)*4-13, incluso
cuando dos propuestas estructuradas resultaron invalidas; respuesta
bilingue, filtro descarta ficha i32 en una consulta ownership, usa ficha i32
para consulta suma segura, responde a pregunta abierta sobre videojuegos
desde dialogo ordinario. Se conserva la evidencia inicial de errores en
evals. No se promete que el modelo acierte en todo, ni se ha conectado
el MoE neuronal experimental a esta ruta. Rust mantiene las decisiones
y no concede permisos a partir de controles propuestos por el modelo.
