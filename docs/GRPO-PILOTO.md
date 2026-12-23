# GRPO piloto y examen externo

Inspiracion: DeepSeek-R1 https://arxiv.org/abs/2501.12948 y el tutorial de
Hugging Face https://huggingface.co/learn/cookbook/fine_tuning_llm_grpo_trl.
El objetivo de este piloto es aprender de respuestas generadas por la
politica, no de pares negativos sinteticos. No es una reproduccion de
entrenamiento industrial, ni conciencia.

- 12 trabajadores verificaron 80 programas originales: 64 entreno, 16
  reservados. Python se contrasta con el trazador restringido y ejecución
  de fixtures originales; Rust se compila/ejecuta solo para fixtures
  originales. Ninguna respuesta generada por modelos se ejecuta.
- Desde Qwen 1.5B + LoRA 18.464.768 parametros del checkpoint previo.
  64 grupos con 4 completaciones muestreadas cada uno (256 rollouts);
  recompensa 1 para salida exacta, 0 para error; ventaja normalizada por
  grupo. Dos actualizaciones con cociente de politica recortado (0.2)
  y KL muestreada al modelo base congelado (peso .015).
- Solo 7/64 grupos informativos, 14 actualizaciones reales. Sin variacion
  de recompensa no hay gradiente relativo, por lo que se omiten grupos.
  Recompensa promedio 0.21484. RTX3060: 53.77 s y 3731.19 MiB pico asignado.
- Examen local 3/16 -> 4/16. CRUXEval-O 32 ejemplos literales 7/32 -> 6/32.
  No promueve el adaptador: hay regresion externa. No escalar ciegamente.
- CRUXEval: https://huggingface.co/datasets/cruxeval-org/cruxeval y paper
  https://arxiv.org/abs/2401.03065. MIT, Copyright (c) 2023 Meta,
  licencia https://github.com/facebookresearch/cruxeval/blob/main/LICENSE .
  Revision b96af0450242eb4da433032b90998f25588a5d0f, sha256 del artefacto
  8368b81047dc5014e4caf5a2f97604eff7644e0ecd7415e3ceeb184bbc2e0c96.
  800 filas, muestra determinista de 32; los datos no se incluyen en el
  repo ni se entrenan. Evaluacion CRUX literal-only no metric oficial full.
- Siguiente: usar trazas verificables para enseñar pasos y herramientas
  exactas. No añadir un MoE generativo sin evidencia; arquitectura
  generativa MoE permanece como siguiente experimento separado.

Comandos locales: modulos crux_external (descarga publica), grpo_school
y grpo_student (offline). Evidencias evals/grpo-school-v1.json,
evals/grpo-student-v1.json, evals/cruxeval-manifest-v1.json.
