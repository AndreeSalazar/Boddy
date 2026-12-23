# Contexto de conversación y biblioteca Python

La interfaz Windows transmite hasta tres pares anteriores completos del modo
Boddy, sin mezclar modos, con máximo 2300 bytes y límite total 4096. El host
valida rol, alternancia, tamaño y campos. El historial solo existe durante
el chat: Nuevo chat lo elimina. No se guardan conversaciones en SUPER GRAFO,
no se promueven respuestas del modelo a hechos ni se hereda autorización.
El enrutamiento de herramientas recibe únicamente la pregunta actual.
El enriquecimiento del tema para consultas explícitas de memoria es de solo
lectura y se limita a preguntas de seguimiento breves.

La prueba real del CLI con Qwen local da 4/4 referencias esperadas (Rust/OS,
fractions, Cargo, identificador temporal). Es una prueba de referencia
contextual, no exactitud de toda la respuesta: por ejemplo, Rust seguro
permite fugas de memoria; esa primera explicación no es evidencia aprobada.
La prueba de permisos anteriores no activa acciones.
La nueva interfaz requiere recompilar/reabrir la aplicación si estaba abierta.

El comando /python-biblioteca statistics median consulta el catálogo local
FTS5 de SUPER GRAFO, con citas a CPython instalado y hash de fuente actual.
No ejecuta módulos, no genera tokens y no atribuye relevancia semántica
certificada a las coincidencias. El índice se construye desde el proyecto
SUPER GRAFO; no necesita un modelo para recuperar las fichas.