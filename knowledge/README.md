# Knowledge

Boddy no guarda su memoria en JSON ni en los pesos de un modelo. SUPER GRAFO
guarda la evidencia con revisiones, cita y huella del archivo en SQLite.
Rust solo lleva al modelo hasta tres fichas vigentes en texto compacto
y conserva el ID, la ruta, la línea, la versión si existe y la cita literal.
JSON sigue siendo un protocolo en las fronteras (CLI, aplicación y motor);
no es la representación de las fichas dentro del prompt.

## Aprender de un maestro

1. El modelo propone. Un informe con evidencia puede originar hallazgos.
2. El usuario revisa la relación entre la afirmación y su cita. Aprobar
   incorpora una ficha, no una respuesta completa. No se cambian los pesos.
3. Boddy consulta la ficha con el siguiente modelo. Para medir aprendizaje,
   repetir preguntas nuevas con y sin memoria y comparar citas y aciertos.
   La cola y el flujo existen; las evaluaciones entre maestros quedan aparte.

## Rendimiento

Prueba local con Qwen2.5-Coder-7B Q4_K_M: para una ficha vigente, las filas
pasaron de 302 a 264 bytes y de 103 a 96 tokens en el tokenizador real.
El chat siguió citando la fuente correcta. Es una prueba de una ficha,
no una medición de latencia ni VRAM.



Hoy conviene medir recuperación, tokens de entrada y aciertos por separado.
Si crece la memoria, probar un índice derivado [SQLite FTS5] para seleccionar
candidatos y conservar los controles de vigencia. No duplicar la base en un
formato binario propio ni meter todos los documentos en VRAM. Estudiar
[Apache Arrow] o [Lance] si el volumen de vectores o lotes justifica otro
almacén, no para reemplazar las notas transaccionales de SQLite.

[SQLite FTS5]: https://www.sqlite.org/fts5.html
[Apache Arrow]: https://arrow.apache.org/docs/format/Columnar.html
[Lance]: https://github.com/lance-format/lance
