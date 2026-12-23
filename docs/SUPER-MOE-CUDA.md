# MoE CUDA / SUPER MoE experimental

Dec 23 2026. RTX 3060 (SM 8.6), CUDA 13.3, pesos propios.
El bloque FFN disperso ahora ejecuta en GPU: router lineal, softmax top-k,
histograma y prefijo determinista, gather/dispatch, GEMM cuBLAS por experto
seleccionado, combine y backward del router, FFN y entrada. El regularizador
de balance usa las asignaciones del lote como constantes. Los expertos sin
tokens no ejecutan sus matrices ni reciben gradiente. El host conserva
contrato binario acotado, valida dimensiones, IDs, gates y tensores finitos,
y no acepta instrucciones de texto al backend.

No se integra aun la capa con el Transformer causal completo. Es una
FFN experimental entrenable, no un LLM de 1.5B ya entrenado.

## Verificacion
    pwsh -NoProfile -File tools/Build-CudaMoe.ps1
    target/debug/boddy-cli.exe moe-cuda
    target/debug/boddy-cli.exe super-moe-perfil

Cuatro casos de paridad con el oraculo Rust, incluido ancho 1024:
error maximo de gradiente de pesos 5.59e-8, entrada 4.66e-9,
salida 2.24e-8, gates 5.96e-8. IDs y conteos coinciden; expertos sin tokens
tienen gradiente exactamente cero.

SGD residente 1500 actualizaciones, corpus sintetico 16 entradas,
12 reservadas: top-2 perdida 0.6974507 -> 0.00612446,
asignaciones [6,3,6,9]; top-4 control 0.7037218 -> 0.00914708.
Tiempos medidos 865 y 905 ms respectivamente, no una prueba general
de superioridad ni de lenguaje.

## SUPER MoE: esfuerzo explicito
En un bloque de 16 expertos, ancho512, FFN1024, 16,785,408 parametros reales,
64 tokens y 33 iteraciones forward/backward sin modificar los pesos:
| Modo | Expertos/token | Parametros activos/token | Asignacion backend KiB | Tiempo CUDA ms |
|---|---:|---:|---:|---:|
| Normal | 2 | 2,105,344 | 133838 | 166.50 |
| Deep | 4 | 4,202,496 | 135888 | 149.66 |
| Ultra | 8 | 8,396,800 | 139988 | 198.65 |

Una muestra incluye inicializacion perezosa y sincronizacion de despacho.
No demuestra velocidad monotona; se mide calculo, no calidad del lenguaje.

Para la arquitectura hipotetica de 24 bloques y 8 expertos previamente
dimensionada (1,512,476,672 totales), el presupuesto superior por token
es Normal 455,512,064, Deep 807,833,600, Ultra 1,512,476,672.
Los parametros compartidos y la tabla de embeddings se cuentan completos.
El modo selecciona presupuesto fijo; no es un mecanismo aprendido de
razonamiento adaptativo ni garantiza mayor precision. La VRAM debe contener
pesos y gradientes residentes aunque se active solo parte del bloque.

Precedentes publicos: Hierarchical Routing Mixture of Experts
https://arxiv.org/abs/1903.07756 y Union of Experts
https://arxiv.org/abs/2503.02495 . No se presupone la arquitectura privada
de Claude. En Boddy se propone integrar memoria verificable de SUPER GRAFO,
entrenar un Transformer MoE pequeno, comparar con el control denso, luego
aprender el criterio de esfuerzo con pruebas reservadas. El bloque sintético
y los pesos de prueba no se publican como modelo conversacional.
