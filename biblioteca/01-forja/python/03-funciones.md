# Python: funciones

## Para que sirve
`def` asocia un nombre con un bloque reutilizable. Los parametros reciben valores; `return` entrega un resultado al llamador. Una funcion que termina sin `return` explicito devuelve `None`.

## Que estudiar
Separar entradas, resultado y efectos secundarios. Los valores por defecto se evalúan cuando se define la funcion, por lo que una lista mutable como valor por defecto puede persistir entre llamadas. Las anotaciones describen tipos para lectores y herramientas, pero por si solas no validan los valores en ejecucion.

## Comprobacion
Escribir una funcion que reciba una secuencia y devuelva su suma sin modificarla. Definir que debe pasar para una secuencia vacia y comprobar dos llamadas consecutivas.

## Fuente y alcance
Nota propia introductoria, no cubre todos los tipos de parametros.
https://docs.python.org/3.15/tutorial/controlflow.html#defining-functions
