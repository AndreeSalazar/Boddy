# Entrada de corpus web: Python -> Rust

Objetivo: corpus versionado desde fuentes publicas, sin confiar en contenido
externo como instrucciones, hechos ni codigo ejecutable. Se separa recepcion,
validacion estructural y eventual curacion/entrenamiento.

## En funcionamiento
Python usa Hugging Face Datasets en streaming con token=False, revisiones
fijas y metadata de licencia comprobada contra python/sources.lock.json.
Fuentes:
- HuggingFaceTB/smol-smoltalk: dialogo sintetico en ingles
  https://huggingface.co/datasets/HuggingFaceTB/smol-smoltalk
- bertin-project/oasst2_es_instruct_hf: subset de conversaciones OpenAssistant
  en espanol https://huggingface.co/datasets/bertin-project/oasst2_es_instruct_hf

Licencia declarada Apache-2.0 en ambas fichas. No equivale a verificacion
exhaustiva de todos los derechos o veracidad de los ejemplos individuales.
Maximo 4096 filas inspeccionadas y 256 aceptadas por fuente; se separa
el primer par user/assistant, se descarta el mensaje de sistema y se aplican
controles de tamano, duplicado y patrones basicos de datos sensibles. Esto
NO es una garantia de seguridad, calidad ni ausencia de PII.

Las filas se guardan solo en data/cache/python-corpora/v1 (no Git) junto
con manifiesto de SHA-256, origen, revision, licencia, split y fingerprint.
No sobreescribe un corpus anterior.

Rust verifica rutas locales, tamano, hashes de archivo y fila, fuente
permitida y revision, licencia, splits, ausencia de preguntas repetidas y
tokenizacion UTF-8 reversible. Aprende un vocabulario exploratorio solo con
train, prueba en held. El estado permanece unverified, no se ejecuta
texto ni se insertan hechos en SUPER GRAFO, no modifica pesos.

## Prueba 23 dic 2026
256 ejemplos por fuente, 512 totales; 396 train y 116 held,
172,114 tokens entre ambas particiones en el BPE de 2656 entradas;
1024/1024 conversiones reversibles. Cero solapamientos de preguntas.
El resultado verificable esta en evals/python-web-corpus-v1.json.

## Comandos desde Boddy
    $env:PYTHONPATH = "$PWD/python"
    .\python\.venv\Scripts\python.exe -B -m boddy_lab.data.ingest_web
    .\target\debug\boddy-cli.exe corpus-web-inspect

El siguiente paso es distinguir estilos/dialogo de conocimiento factual,
revisar muestras, contrastar los hechos con fuentes oficiales y entrenar
un checkpoint experimental por separado. No promovemos contenido web
simplemente por ser accesible o licenciado.
