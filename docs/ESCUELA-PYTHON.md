# Escuela Python core v1

Esta entrega agrega una carpeta de conocimiento Python consultable en la Biblioteca.
Son notas propias breves, preparadas a partir de la documentacion oficial Python
3.15; no descarga ni copia el tutorial completo. El [manifiesto](../biblioteca/01-forja/python/escuela.json)
fija version, fecha, ocho fichas y estado. La ruta oficial comienza en
<https://docs.python.org/3.15/tutorial/>.

## Recorrido

1. Mapa y limites de la escuela.
2. Control de flujo.
3. Colecciones.
4. Funciones.
5. Modulos e importaciones.
6. Excepciones.
7. Clases.
8. Entornos virtuales y paquetes.

Cada nota tiene una explicacion, una pregunta de comprobacion y su fuente. La
recuperacion de la biblioteca busca primero en metadatos y lee solo las fichas
seleccionadas dentro del presupuesto configurado. La suite
[`library-python-v1-cases.json`](../evals/library-python-v1-cases.json) registra
ocho preguntas con su ficha esperada. No contamos estas preguntas como prueba de
precision general. La corrida inicial obtuvo 8/8
fichas esperadas en primer lugar con cero documentos abiertos; resultados en
[`library-python-v1.json`](../evals/library-python-v1.json). Las preguntas y las
fichas fueron escritas por el proyecto, asi que la medicion comprueba el ranking
lexico de este conjunto conocido, no una evaluacion ciega ni comprension semantica.

## Estado de aprendizaje

La carpeta enseña por consulta documental. No es parte del corpus de entrenamiento,
no se ha optimizado con las respuestas de la suite y no modifica ningun checkpoint.
Integrar ejemplos Python en Attention requiere un conjunto de entrenamiento y
validacion separados, contexto suficiente y evaluaciones de codigo independientes.
El modelo actual con ventana de 16 bytes no puede representar estos apuntes completos.

No se afirma dominio de Python por Boddy. La escuela inicial no cubre la biblioteca
estandar completa, paquetes populares, ciencia de datos, seguridad ni rendimiento.
