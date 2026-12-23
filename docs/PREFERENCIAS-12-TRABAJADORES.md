# Preferencias matematicas y 12 trabajadores

La penalizacion no es borrar conocimiento ni castigar a una persona; es
optimizar pesos para preferir respuestas verificadas frente a alternativas
incorrectas. Se vuelve al adaptador Qwen1.5B LoRA anterior (18.464.768
pesos entrenables), no al checkpoint SFT que degrado transferencia.

Doce trabajadores de CPU verificaron 432 programas originales (incluyen
fallos intencionales y examen fresco) con compilador/interprete; 12
concurrentes efectivos, 11.03 s. No ejecutan texto generado por LLM.
Separados 288 pares de entrenamiento, 48 de preferencia reservados y 16
programas frescos distintos; respuestas incorrectas son perturbaciones
deterministas del oraculo, no conocimiento confiable.

Referencia congelada: log-probabilidades del adaptador previo para
cada par. Perdida directa relativa a referencia (DPO-style):
  delta = (logp_correcta - logp_incorrecta) - margen_referencia
  L = 2 * [-logsigmoid(0.25 * delta)] + 0.5 * NLL_correcta_por_token
Se entrena exclusivamente LoRA con un paso por par, gradientes acotados.
No se borran pesos, no se modifica base ni adaptador anterior.
RTX3060 128.50 s entrenamiento; pico allocator 4669.94 MiB.

Resultados:
- Preferencia sobre alternativas reservadas: 38/48 -> 44/48,
  margen log-prob medio 6.67 -> 35.43.
- Examen fresco de salida de programas: 5/16 -> 7/16, frente a
  Qwen3.5-9B normal 6/16. Victoria local estrecha, no superioridad general.
- Examen transferencia anterior: 7/24 -> 6/24; Qwen9B normal 12/24.
  Hay regresion, no promover este checkpoint.
- 8 pruebas Python; prueba de monotonia de la perdida y negativos distintos.
  No se ha comprobado retencion completa del examen narrativo anterior.

Siguiente: no repetir optimizaciones que mejoran solo puntuacion interna.
Priorizar herramientas de interpretacion/razonamiento exacto con
subconjuntos seguros y un examen nuevo. Resident permanece supervisando
cada 120 s; los 12 trabajadores solo trabajan cuando hay lote de datos,
una sola cola GPU. Dot comprueba por ciclos horarios; no son doce LLM
cargados de forma permanente ni GPU ocupada si el usuario trabaja.

Comandos raiz:
```powershell
$env:PYTHONPATH=(Join-Path (Get-Location) 'python')
& python/.venv/Scripts/python.exe -B -m boddy_lab.evaluation.preference_school
$env:HF_HUB_OFFLINE='1'
& python/.venv/Scripts/python.exe -B -m boddy_lab.evaluation.preference_train
& python/.venv/Scripts/python.exe -B -m boddy_lab.evaluation.preference_teacher
```
No sobrescriben experimentos de entrenamiento existentes. Evidencia
en evals/preference-school-proof-v1.json, evals/preference-train-v1.json
y evals/preference-teacher-fresh-v1.json. Adaptadores permanecen locales.
