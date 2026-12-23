# Transformer denso 304M (control para MoE)

Checkpoint de arquitectura experimental, pesos propios, sin Qwen.
24 capas, 16 cabezas, 1024 dimensiones, FFN 4096, contexto 96, vocab 2131.
304,320,512 parametros reales. Adam FP32 persistente en tres archivos de
1,217,282,048 bytes; 3,651,846,144 bytes en total por checkpoint.
RTX 3060: 4795-4796 MiB asignados por el backend (no toda la VRAM del sistema).
Paridad escalar ancho 1024: error maximo del gradiente 0.0000491712,
error de perdida 0; continuidad Adam exacta en prueba dividida 6+6.

| Perfil y pasos | Exactitud siguiente token reservado | Transferencia | Generacion piloto | Examen libre (101) |
|---|---:|---:|---:|---:|
| 304M, 1000 | 58.02% | 68.32% | 0/6 | no evaluado |
| 304M, 3000 | 79.71% | 87.53% | 1/6 | 0/101 |
| 115M, 6000 | 88.35% | 93.42% | 3/6 | 12/101 |

El examen libre compara texto exacto y fin de secuencia en 25 preguntas
reservadas y 76 de transferencia. Es estricto y no ejecuta texto producido.
304M termina las secuencias pero falla contenidos; por ejemplo responde con
una suma al pedir hola mundo y cambia museo por faro. Un acierto de siguiente
token con respuesta correcta como contexto no garantiza respuesta libre.
El calendario fijo de 6000 aun no termino. No se promociona ni se presenta
como sustituto del modelo estable. Corpus de solo 959 filas; se necesita
ampliacion y datos con procedencia, no solo mas parametros.

Reproduccion:
    target/debug/boddy-cli.exe transformer-300m 1000
    target/debug/boddy-cli.exe transformer-continuar multi-1798040242147552700 2000
    target/debug/boddy-cli.exe transformer-examen-grande multi-1798040384605260200
    target/debug/boddy-cli.exe transformer-examen-grande multi-1798039858927854200

Entrenamiento 1000 actualizaciones: 80.38 s de kernels; siguiente tanda
2000: 164.13 s. Evals, hash y IDs de checkpoint locales en el directorio
evals. Pesos no incluidos en Git.
