# Destilación experimental Rust de Qwen → Attention propio

El profesor instalado Qwen2.5-Coder-7B-Instruct Q4_K_M tiene
[licencia Apache 2.0](https://huggingface.co/Qwen/Qwen2.5-Coder-7B-Instruct-GGUF/blob/main/LICENSE).
Ver también models.lock.json para el modelo y la huella del GGUF.
Se usa su respuesta local, no sus tensores, logits ni claves externas.
El corpus conserva procedencia y huellas; no se redistribuye automáticamente.

```powershell
cargo build -p boddy-cli --locked --offline
pwsh -NoProfile -ExecutionPolicy Bypass -File tools/Distill-Rust.ps1
```

El laboratorio inicia temporalmente el profesor local en perfil 4K, solicita seis
expresiones Rust simples en JSON y exige los cinco casos del verificador de
cada tarea. Rechaza respuestas arbitrarias o incorrectas y no ejecuta texto
generado. El conjunto pasa a 24 líneas mediante cuatro formatos de prompt,
con la expresión seleccionada por el profesor y normalizada a la gramática
verificada. Se guarda en `data/distillation` (no Git). El profesor se cierra
solo si el laboratorio lo inició; no interrumpe otros servidores ni Blender.

El modo predeterminado entrena un decoder posicional CPU de 294.912 parámetros
(1.179.648 bytes de pesos), sin plantillas de salida ni auto-regresión: predice
cada posición del texto (hasta 12 bytes, incluido fin de línea) condicionado
a las características trigramas del prompt completo. La comparación opcional
`-CompararAtencion` también entrena Attention en GPU. Una vez reunidos los
ejemplos, no requiere Qwen para entrenar ni generar:

```powershell
.\target\debug\boddy-cli.exe destilar-rust --posicional <dataset-id> 50
.\target\debug\boddy-cli.exe destilar-rust --generar <pos-id> "calcula el producto de a y b"
```

El resultado de generación es un borrador no verificado; no se ejecuta.
Para comparar el decoder causal:
```powershell
.\target\debug\boddy-cli.exe destilar-rust --entrenar <dataset-id> 1000
.\target\debug\boddy-cli.exe destilar-rust --entrenar <dataset-id> 1000 <attn-padre>
```

Attention usa 10.544 parámetros iniciados al azar, entrenamiento local WGPU,
pérdida de siguiente byte **solo sobre las respuestas** (incluido fin de línea),
ventanas separadas y padding de espacio; los prompts condicionan pero no son
objetivos. Se verifica paridad CPU/GPU, hashes, finitud y recuperación de los
pesos. El entrenamiento posterior únicamente acepta el padre con el mismo
corpus, revisión de protocolo, validación y procedencia; conserva el padre.

El examen de escritura evalúa seis reformulaciones reservadas por generación
greedy, sin seleccionar de una lista ni usar Qwen. Una frase válida requiere
respuesta exacta seguida de salto de línea. Los conceptos son conocidos y
el conjunto es pequeño: no es programación general. La pérdida en bytes no
sustituye ese examen. Los checkpoints no se activan en Conversar; no se
publican resultados como hechos de SUPER GRAFO.

El primer intento (pérdida sobre todo el texto) fue insuficiente, 0/6.
Con pérdida solo sobre respuestas y 4.000 pasos, Attention siguió 0/6
aunque la pérdida de validación pasó de 5,607 a 0,619. El decoder posicional
logró 12/12 con 50 épocas en reformulaciones de las seis operaciones conocidas
y conservó los pesos al recargar; dos consultas adicionales generaron código
correcto sin el profesor. No demuestra habilidades completamente nuevas ni
programación general. La comparación motivó conservar el prompt completo. La fase siguiente consiste en aumentar datos variados,
contexto/capacidad, y realizar evaluaciones verdaderamente inéditas. El backend [CUDA posicional](CUDA.md) es optativo y verificado; Attention conserva WGPU/Vulkan.
