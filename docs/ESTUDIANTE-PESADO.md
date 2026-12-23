# Estudiante pesado Qwen 1,5B + LoRA de Boddy

Modelo publico: https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct
Apache-2.0; revision 989aa7980e4cf806f80c7fef2b1adb7bc71aa306.
Safetensors 3.087.467.144 bytes, SHA256
dd924a11b4c220f385b51ffa522daea7c9f3d850e31b162bb5661df483c6d3ee.
Pesos base 1.543.714.304 (de Qwen, no entrenados de cero por Boddy).
Adaptador rank16: 18.464.768 parametros de Boddy entrenables, 73.911.112 bytes.
Archivo base comprobado identico antes y despues.

Se comparte el mismo protocolo de entrenamiento de pretrained_student.py
que el experimento 0,5B. Perfil separado, base y carpeta de salida congeladas,
800 pasos sobre 800 filas distintas seleccionadas del corpus local curado
(1748 elegibles), 35.440 tokens objetivo. Separacion por grupo, mismo examen
de 48 preguntas reservadas que 0,5B. CUDA RTX3060: 208,66 s entrenamiento;
4461,64 MiB maximo asignado por el proceso. Se exige 7 GiB libre antes de
iniciar, limita el allocator a 60% de VRAM y no detiene el servidor Qwen.
Uso de Qwen concurrente podria competir por memoria; esperar a que este libre.

| Examen exacto | 0,5B LoRA | 1,5B LoRA |
|---|---:|---:|
| Rust | 8/8 | 8/8 |
| Python | 8/8 | 8/8 |
| Parrafos ingles | 5/8 | 8/8 |
| Parrafos espanol | 2/8 | 6/8 |
| Conocimiento bilingue | 0/16 | 0/16 |
| Total | 23/48 | 30/48 |

El nuevo modelo base obtuvo 0/48 coincidencias exactas, no 0 respuestas
semanticamente validas. Los 16 programas adaptados coinciden exactamente
con los ejemplos esperados reservados; no se ejecuta codigo generado.
Conocimiento sigue debil: una respuesta sobre mover String fue
conceptualmente incorrecta, y otras fueron parafrasis imprecisas. El
adaptador aun no debe reemplazar Qwen9B en chat. No se atribuye conocimiento
general por memorizar patrones de plantillas. No datos privados, no red
durante entrenamiento, no subida de pesos.

Desde raiz:
```powershell
$env:PYTHONPATH=(Join-Path (Get-Location) 'python')
& python/.venv/Scripts/python.exe -B -m boddy_lab.evaluation.heavy_student --download
$env:HF_HUB_OFFLINE='1'
& python/.venv/Scripts/python.exe -B -m boddy_lab.evaluation.heavy_student
```
No sobreescribe un experimento ya existente. Evidencia en evals/qwen25-15b-lora-v1.json.
