# MoE: oraculo disperso y ruta a 1.5B

## Implementado (CPU, Rust puro)
- Router lineal aprendido, top-2 determinista, pesos de mezcla normalizados.
- Expertos FFN tanh independientes: solo se ejecutan las dos matrices de cada
  experto elegido; las matrices inactivas reciben gradiente exactamente cero.
- Gradiente respecto del vector de entrada, del router y de cada experto.
- Regularizador de balance: E * suma(probabilidad_router * fraccion_asignada),
  con la fraccion de asignacion del lote separada del gradiente.
- Rechazo de dimensiones y tensores invalidos, paridad con diferencias finitas
  para todos los pesos y entradas en un caso sin empate de seleccion.
- La referencia escalar inspecciona pesos y reserva un gradiente denso; no es
  un kernel eficiente ni demuestra menor tiempo de ejecucion.

## Experimento reproducible
    cargo test -p boddy-transformer --locked --offline moe::tests -- --nocapture

Regresion sintetica de cuatro dominios, 16 ejemplos de entrenamiento y 12
entradas reservadas; 1500 actualizaciones SGD, misma semilla, mismas formas
y mismas filas de entrenamiento. Top-2 112/208 parametros de bloque activos
(router incluido), asignaciones reservadas [6,3,6,9]; perdida media de 0.69745064
a 0.006124463. Control top-4: 0.7037218 a 0.009147081, asignaciones [12,12,12,12].
No es un benchmark de lenguaje ni prueba de superioridad general: es una
prueba de mecanismo, gradiente y ausencia de expertos muertos en este ejemplo.

## Presupuesto hipotetico (no entrenado)
Transformer causal, 24 bloques, ancho 1024, FFN 3584 por experto, 8 expertos
por bloque, top-2, 2131 vocabulario, contexto 96:
- Total 1,512,476,672 parametros; maximo 455,512,064 participantes por token
  (incluye matrices compartidas y tabla completa de embeddings).
- 6.05 GB de pesos FP32, 3.02 GB FP16/BF16, 24.2 GB para pesos, gradientes y
  dos momentos Adam completos FP32; no incluye activaciones.
- El ahorro por token no garantiza que solo se necesite la VRAM de dos expertos:
  se requieren pesos residentes o cache, entrenamiento por lotes y estados
  particionados. La RTX 3060 de 12 GiB no puede sostener Adam FP32 completo.

Siguiente: CUDA agrupacion y dispersado de tokens por experto, backward
comparado con este oraculo, contadores y balance, formato de checkpoint
versionado; despues un Transformer MoE pequeno y su control denso con
identico corpus y examen sin respuestas. No asignar expertos manualmente a
idiomas: los nombres propuestos son una meta a evaluar, no una especializacion
demostrada. Ninguna salida experimental se conecta de forma automatica al PC.

## Despacho por experto
El modulo moe/dispatch.rs representa lotes token-major como offsets y slots
agrupados por experto. Conserva orden, rechaza rutas duplicadas y pesos
invalidos, gather y combine verificados de manera determinista. Es el puente
de referencia para GEMM agrupado en CUDA, no un kernel CUDA activo.

SUPER GRAFO aportara hechos versionados y evidencias recuperadas a la entrada
del modelo; el router neural decide expertos a partir de activaciones y no
debe aceptar hechos sin procedencia. El grafo no reemplaza pesos, optimizador
ni validacion de respuestas. Esta integracion de entrenamiento aun no existe.
