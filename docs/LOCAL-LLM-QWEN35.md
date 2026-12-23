# Segundo modelo local Qwen3.5-9B

Modelo de pesos abiertos original Qwen/Qwen3.5-9B (Apache-2.0). Cuantizacion
GGUF Q4_K_M publicada por Unsloth, repositorio y revision exacta en
models.qwen35.lock.json. Archivo de 5,680,522,400 bytes, SHA-256 comprobado.
Texto solamente: no se instala proyector de vision. No se modifica Qwen2.5
Coder 7B ni los checkpoints propios de Boddy.

## Instalacion y uso
    pwsh -NoProfile -File tools/Install-Qwen35.ps1
    pwsh -NoProfile -File tools/Plan-Model.ps1 -Modelo qwen3.5-9b -Perfil 4K
    pwsh -NoProfile -File tools/Start-Model.ps1 -Modelo qwen3.5-9b -Razonamiento Off

En este PC el modelo fue registrado en models/registered.json y seleccionado
en models/preferred.json (ambos locales, ignorados por Git). Start-Model sin
argumentos usa la preferencia; un Modelo explicito tiene precedencia. Para
cambiar la preferencia sin cerrar un proceso existente:
    pwsh -NoProfile -File tools/Select-Model.ps1 -Modelo qwen2.5-coder-7b
    pwsh -NoProfile -File tools/Select-Model.ps1 -Modelo qwen3.5-9b
Al cambiar un motor que ya esta activo, primero detenerlo expresamente con
tools/Stop-Model.ps1 y luego iniciar el nuevo. No se ejecutan dos LLM a la vez.

Native Studio: modo Qwen llama al motor activo por loopback local; la
respuesta Rust conserva model_id real. Modo Boddy conserva su logica propia.
El profesor anterior de destilacion sigue fijado a Qwen2.5-Coder-7B.

El planificador consulta SUPER GRAFO. Para qwen35 solo permite la forma
probada 32 bloques/16 cabezas/4 KV/4096 dim/256 por cabeza, contexto 4096,
presupuesto conservador KV de 512 MiB + reserva recurrente 512 MiB.
Perfil medido 7978 MiB estimados + 1536 MiB de reserva antes de arrancar.
No se modifica el runtime llama.cpp b12110 Vulkan. No se permite CPU
fallback silencioso ni se inicia modelo con VRAM insuficiente.

## Comparacion real 23 dic 2026, RTX 3060
Prueba local 16 casos controlados, misma temperatura 0, contexto 4K y
modo razonamiento Off. No se ejecuta codigo generado.

| Modelo | Formato y contenido | Contenido relajado | Pico VRAM del sistema |
|---|---:|---:|---:|
| Qwen2.5-Coder-7B | 7/16 | 12/16 | 5952 MiB |
| Qwen3.5-9B | 12/16 | 12/16 | 6530 MiB |

El 9B respeta mejor el formato; no es superior en todos los conocimientos.
Ambos fallaron las cuatro pruebas de razonamiento mas dificiles. Modo Deep
del 9B (presupuesto 512 de razonamiento, maximo 768 tokens de respuesta)
recupero dos de cuatro: inventario y aliasing Python. Aun fallo el calculo
modular y el iterador Rust. No es prueba general ni una seleccion automatica
de esfuerzo: se realizaron pruebas separadas. El total combinado 14/16
es una cota retrospectiva, no una evaluacion independiente de routing.
Normal ~14.1 s para 16 respuestas; Deep ~46.2 s para cuatro. Pico total
muestreado Deep 6354 MiB. Resultados en evals/llm-comparison-*.json.
No se almacena razonamiento interno; solo texto final, uso y tiempos.

python/boddy_lab/evaluation/local_llm.py usa solo API local autenticada.
Prueba:
    pwsh -NoProfile -File tools/Test-LocalModels.ps1 -Modelo qwen3.5-9b
    pwsh -NoProfile -File tools/Test-LocalModels.ps1 -Modelo qwen3.5-9b -Deep

Fuentes:
https://huggingface.co/Qwen/Qwen3.5-9B
https://huggingface.co/unsloth/Qwen3.5-9B-GGUF/blob/42c29f9ead88634cbc48378a71d1f55f7c76ad70/Qwen3.5-9B-Q4_K_M.gguf
