# Comparación de recuperación BMO-X2 v1

Instantánea Git 767a4ff4a75e0e2f75f7ea055038d89cb0abc8e0. Qwen2.5-Coder-7B
Q4_K_M local, misma petición de inferencia, máximo de tres fuentes, casos
y pauta iguales. Nueve preguntas con referencia y tres sin evidencia.
Se rotó el orden de los modos y no se cambiaron las preguntas tras la primera ronda.

| Modo | Fuente de referencia / 9 | Respuesta y cita compatibles con la pauta / 9 | Abstención / 3 | Rechazos de formato o cita | Tokens de entrada totales | Latencia media |
|---|---:|---:|---:|---:|---:|---:|
| Nombre | 9 | 4 | 3 | 1 | 16897 | 1119 ms |
| Grafo | 9 | 4 | 3 | 1 | 16772 | 1135 ms |
| Neuronal | 6 | 4 | 3 | 0 | 15285 | 1323 ms |

La pauta exige fuente, respuesta y cita compatibles; puede penalizar una
paráfrasis o una cita válida retirada de contexto. No es revisión humana
exhaustiva ni un benchmark ciego representativo de todo BMO. Los términos
de las consultas se fijaron en la pauta; no se mide aquí cómo se eligen.

La primera ronda pedía a Qwen copiar la cita y produjo 29 rechazos en 36
ejecuciones. La segunda usó identificadores de líneas emitidos por Boddy
y validación de la fuente original para los tres modos. Tener una cita
auténtica no garantiza una respuesta correcta. En la pregunta sobre el plazo
cero en Q35, el selector Neuronal encontró un temporizador Ryzen; el texto
citado era real, pero la conclusión era incorrecta para el perfil consultado.

Decisión: conservar nombre como predeterminado y Neuronal como opción.
Mejorar la recuperación con negativos de otro perfil y preferencia por
contratos cuando se pregunta por una regla. Usar otras preguntas para medir
la próxima versión, no ajustar el ranker para memorizar esta tabla.
