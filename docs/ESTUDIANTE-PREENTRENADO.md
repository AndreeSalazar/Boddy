# Estudiante preentrenado Qwen 0.5B + adaptador Boddy

Referencia: https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct
Apache-2.0, revision 7ae557604adf67be50417f59c2c2f167def9a775.
Peso safetensors 988097824 bytes, SHA256
fdf756fa7fcbe7404d5c60e26bff1a0c8b8aa1f72ced49e7dd0210fe288fb7fe.

El modelo ajeno tiene 494032768 parametros. Boddy ajusta solo 4399104
parametros LoRA rank 8. No son 494M parametros desarrollados desde cero por
Boddy. El archivo base permanece bit a bit identico. No se modifica el
motor Rust, no se activa un modelo nuevo en chat, no se transmiten datos
ni se ejecutan programas generados. Peso y adaptador quedan locales.

Entrenamiento en 240 pasos, 480 filas seleccionadas de 1748 elegibles
del corpus curado local, 21018 tokens objetivo. Las etiquetas de prompt
se enmascaran. RTX 3060: 48.5 s y 2532.22 MiB de memoria asignada pico.
Separacion por grupo entre train y held. 48 ejemplos congelados de 260
reservados; 8 por cada uno de los seis tipos. No se visita held para actualizar
pesos. Temperatura cero, maximo 160 tokens; formato exacto tras quitar
un posible bloque Markdown. La comparacion exacta no implica correccion
semantica universal; un codigo distinto puede ser tambien valido.

| Prueba | Qwen base | Adaptador |
|---|---:|---:|
| Rust, exacto | 0/8 | 8/8 |
| Python, exacto | 0/8 | 8/8 |
| Python parseable | 1/8 | 8/8 |
| Parrafo ingles exacto | 0/8 | 5/8 |
| Parrafo castellano exacto | 0/8 | 2/8 |
| Conocimiento ES/EN exacto | 0/16 | 0/16 |
| Total exacto | 0/48 | 23/48 |

El primer intento se detuvo antes de entrenar: Transformers trato de
cargar un kernel externo no fijado. Se deshabilito use_kernels y se usa
SDPA local; no se descargo ni ejecuto ese kernel. Experimento v2 completo.
El adaptador no reemplaza Qwen9B ni prueba razonamiento general. Siguiente
examen: problemas no templados, comprobaciones semanticas y mayor diversidad,
incluyendo conocimiento citado en SUPER GRAFO.

Desde raiz:
```powershell
$env:PYTHONPATH=(Join-Path (Get-Location) 'python')
& python/.venv/Scripts/python.exe -B -m boddy_lab.evaluation.fetch_student --download
$env:HF_HUB_OFFLINE='1'
& python/.venv/Scripts/python.exe -B -m boddy_lab.evaluation.pretrained_student
```
El experimento no sobrescribe un directorio de resultados ya existente.
