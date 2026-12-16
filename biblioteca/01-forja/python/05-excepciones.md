# Python: errores y excepciones

## Para que sirve
Un error de sintaxis impide analizar el programa. Una excepcion aparece durante la ejecucion y puede propagarse hasta que un bloque compatible la maneje. `try` y `except` permiten definir esa recuperacion; `raise` puede comunicar un fallo intencionalmente.

## Que estudiar
Capturar el tipo concreto que se puede resolver y conservar informacion util del fallo. Evitar capturar todo para continuar como si la operacion hubiera funcionado. Usar `else` para el camino exitoso y `finally` para una limpieza que debe ocurrir en ambos caminos.

## Comprobacion
Leer un numero desde texto. Distinguir el texto invalido de un valor valido y mostrar el error de forma clara sin convertirlo silenciosamente en cero.

## Fuente y alcance
Nota propia introductoria; no pretende ser una guia completa de manejo de recursos.
https://docs.python.org/3.15/tutorial/errors.html
