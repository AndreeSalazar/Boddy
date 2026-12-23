# Ablacion: penalizacion mas fuerte sin borrar pesos

Mismo adaptador inicial 18.464.768 parametros, mismas 288 parejas,
mismo orden y learning rate del experimento de preferencias original.
DPO relativo a referencia congelada, beta 0.25 -> 0.35, peso de
preferencia 2 -> 4, peso CE positiva 0.5 -> 0.75. La pendiente del
termino de preferencia en margen cero pasa de -0.25 a -0.70 (2.8x);
la pendiente no es fuerza total del gradiente tras clipping/Adam.
Gradientes acotados. No se borra el checkpoint original. 16 programas
adicionales nuevos verificados antes del entrenamiento por 12 workers,
no incluidos en el entrenamiento. Examen de retencion de 12 preguntas
preexistentes aparte.

| Examen | Antes | Castigo v1 | Castigo v2 |
|---|---:|---:|---:|
| Preferencias correctas | 38/48 | 44/48 | 45/48 |
| Examen fresco anterior | 5/16 | 7/16 | 7/16 |
| Transferencia original | 7/24 | 6/24 | 6/24 |
| Desafio adicional | 4/16 | no medido | 3/16 |
| Retencion | 6/12 | no medido | 6/12 |

Margen medio reservado v2 31.82 (v1 35.43). CUDA RTX3060 128.08 s
entrenamiento, peak allocator 4669.94 MiB. Base y adaptador anterior
identicos. No promocionar: mayor preferencia no implica mayor razonamiento.
En este punto continuar intensificando el mismo objetivo tiene un costo
sin mejora de transferencia; cambiar a trazador, evidencia, nuevos
problemas y retroalimentacion estructurada.

Comandos reproducibles: modulos preference_strong_challenge y preference_strong.
Resultados evals/preference-strong-v1.json y evals/preference-strong-challenge-v1.json.
Trazador Python commit 344f757 constituye una ayuda verificada separada,
no una mejora de las capacidades neuronales.
