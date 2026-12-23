# Metacognicion funcional: laboratorio MoE v1

No implica conciencia subjetiva, intencion propia ni emociones. El objetivo es
aprender a recomendar el siguiente paso sobre hechos estructurados verificados
por el host, no decidir permisos ni generar lenguaje libre.

- Entrada: presupuesto, permiso requerido/concedido, ambiguedad, evidencia
  vigente/ausente/caducada/contradictoria, verificacion pasada/pendiente/fallida
  y dominio (Rust, Python, matematicas, escritura, web, memoria, PC y dialogo).
- Salida: detener, pedir permiso, aclarar, investigar, reparar, verificar
  o responder. Rust no_std mantiene la decision de seguridad como oraculo.
- Python usa PyTorch/CUDA y ocho expertos FFN; en cada ejemplo ejecuta
  solo los expertos seleccionados, con top-2 normal, top-4 profundo y top-8
  como comparacion. El router recibe supervision por dominio y balance de carga.
  No es un Transformer autoregresivo ni una integracion con el chat activo.
- 33,614,863 parametros del clasificador experimental, 8,430,607 activos
  (cota) en normal, 16,825,359 profundo. No se suman al modelo de lenguaje.
- Entrenamiento desde cero: 1000 actualizaciones, 128000 muestras repetidas,
  144 estados distintos de entrenamiento (1152 pares con dominio) y 48
  estados reservados (384 pares); cero solapamiento de estados. Estos casos
  sinteticos no representan preguntas naturales ni comprension.
- RTX 3060: 18.24 s de entrenamiento, pico allocator CUDA 546.25 MiB.
  Archivo safetensors local 134462772 bytes, carga exacta.
- Antes: normal 103/384, profundo 107/384. Despues: 383/384 en ambos
  y top-8; el error pertenece a la clase reparar. No hay beneficio demostrado
  de usar mas expertos aqui. Alta confianza no prueba correccion.
- Oraculo Rust sobre las mismas predicciones: 384/384, cero propuestas
  de respuesta indebida. La supervision determinista es un control de
  seguridad, no inteligencia aprendida. De hecho la regla simple resuelve
  esta tarea sin parametros; el MoE sirve para ensayar el mecanismo.
- Sin promocion a chat, sin acceso nuevo al PC, sin datos privados,
  sin escrituras en SUPER GRAFO ni conocimiento factual nuevo.

Desde raiz (entorno Python aislado):
```powershell
$env:PYTHONPATH = (Join-Path (Get-Location) 'python')
& python/.venv/Scripts/python.exe -B -m boddy_lab.evaluation.metacognition
& target/debug/boddy-cli.exe metacognicion-examen
```

La primera orden congela data/lab/metacognition-v1 (no sobreescribe).
Los pesos quedan locales; el resumen y la auditoria se guardan en evals.
Siguiente: alimentar entradas desde evidencia real de SUPER GRAFO, pruebas
de compilacion y confirmaciones del host; entrenar y medir preguntas
multilingues no vistas antes de decidir si integrar modelos de revision.
