# Comprensión de pasajes: piloto propio

Fuentes públicas con atribución y revisión fija (los originales se mantienen
localmente y no se redistribuyen con el repositorio):
- SQAC, PlanTL-GOB-ES, BSC/SEDIA, 2022:
  https://huggingface.co/datasets/PlanTL-GOB-ES/SQAC
  La ficha anuncia CC BY-SA 4.0 y su sección licencia CC BY 4.0, con fuentes
  Wikipedia BY-SA y Wikinews/AnCora BY; se conserva BY-SA como condición
  más restrictiva para este piloto local.
- SQuAD v2, Rajpurkar et al.:
  https://huggingface.co/datasets/rajpurkar/squad_v2 (CC BY-SA 4.0).
Se descarga solo JSON/Parquet fijado y se valida tamaño, SHA y revisión;
no se ejecutan scripts remotos. Atribución y hashes en
evals/own-reader-corpus-v1.json.

Lector bidireccional derivado exclusivamente de los pesos propios v4,
8.753.922 parámetros; dos salidas inicio/fin más abstención.
7.000 preguntas de entrenamiento, 19.716 ventanas (incluyen ventanas
sin respuesta) con selección independiente de etiqueta, solapamiento fijo
y evaluación agregada por pregunta. Títulos oficiales del examen excluidos
del entrenamiento. Ambos 1.800 pasos CUDA y 43.200 ventanas vistas.

v1 se abstuvo demasiado. Examen diagnóstico 250 ES + 250 EN:
2/250 ES exactas; 110/250 EN exactas, todas abstenciones correctas.
v2 balanceó 75% positivas/25% negativas y añadió pérdida de margen:
4/250 ES, 37/250 EN (36 abstenciones y una respuesta exacta).
Nuevo examen 250 ES +250 EN: v1 2/250 ES y 113/250 EN; v2 4/250 ES
y 44/250 EN (38 abstenciones correctas, seis respuestas).
**No promover ninguno**. Ser literal no significa seleccionar bien.

Cambio de método: recuperación léxica de una frase literal sin regenerarla.
Examen real por CLI Rust 300 entradas, 4 trabajadores: español frase
contiene respuesta oro 96/150; inglés 68/80 contestables. 300/300
literalidad o abstención, paridad Python 300/300; solo 1/70 abstenciones
en preguntas inglesas sin respuesta. Por tanto no es exactitud QA ni
prueba de verdad y se etiqueta explícitamente como coincidencia.
El sistema no afirma que un fragmento responde si no hay coincidencia.

- /propio-lee ¿De qué material es el casco? | El casco es de cobre. La puerta es de madera.
- /propio-memoria suma segura i32 contrato
  Solo fichas de SUPER GRAFO vigentes; no guarda hipótesis.
- /propio-neural-lee ... (experimento; no sustituye el modo normal).
- /propio ... sigue siendo el generador propio v4, sin cambios.

CLI real: el selector recupera «El casco es de cobre.»; lector v2 genera
selección imperfecta «de cobre. La puerta» y se etiqueta como experimental.
No se ejecuta texto, ni se usa Qwen para estas rutas. Lector neuronal
tokeniza entrada, no genera tokens de salida; selector exacto no usa modelo.