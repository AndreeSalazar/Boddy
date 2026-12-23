# Laboratorio de datos de Boddy (Python)

Python no reemplaza el motor Rust ni CUDA. Produce corpus estructurados
versionados y verifica resultados; el ejecutable Rust consume dichos archivos
con include_str, tokeniza, entrena, mide y mantiene checkpoints separados.
No necesita Python en tiempo de inferencia.

## Modulos
- boddy_lab/data: contrato de filas, serializacion UTF-8 reproducible.
- boddy_lab/programming: ejemplos originales en Rust y Python, 12 familias.
- boddy_lab/knowledge: hechos breves parafraseados con URL oficial, sin web scraping.
- boddy_lab/writing: escenas originales bilingues con hora, personaje, lugar y pista.
- boddy_lab/verification: compila y ejecuta SOLO plantillas originales acotadas.
- boddy_lab/evaluation: diagnostico estatico de respuestas; nunca ejecuta codigo del modelo.
- boddy_lab/pipeline.py: orquesta generacion, pruebas y congelacion train/held.

No hay paquetes externos que instalar. Python 3.13.14 verificado.
Ejecutar desde la raiz:

    python tools/Build-PythonLab.py --check
    python tools/Build-PythonLab.py --audit evals/transformer-python-lab-generation-6000.json
    target/debug/boddy-cli.exe transformer-python-lab 6000

Los corpus estan en training/corpora/boddy-python-lab-v1.jsonl y
boddy-python-lab-held-v1.jsonl; no se mezclan en entrenamiento. Cada fila
tiene clase, pregunta, respuesta, grupo, fuente, y stdout esperado para codigo.
El generador asigna todas las traducciones y variantes del mismo ejercicio
al mismo split. Conocimiento reservado prueba reformulaciones de hechos
conocidos, no conceptos completamente nuevos. Las escenas usan plantillas
propias; no representan literatura libre de alta calidad.

## Evidencia del 23/12/2026
- 1748 filas nuevas de entrenamiento + 260 reservadas, 0 solapamientos
  de preguntas y 0 respuestas de codigo/escritura identicas entre splits.
- 480 programas Rust compilados dentro de modulos separados y 480 Python
  ejecutados en interprete aislado, salida exacta de todos.
- 2707 filas totales con las 959 anteriores; corpus legado y checkpoints
  de 115M/304M no se modifican. SHA256 y prueba en evals/python-lab-v1-proof.json.
- Nuevo modelo denso experimental 11,675,520 parametros, 6 capas, 6000
  actualizaciones, 3697 ventanas y 2940 vistas. GPU 205 MiB, 27.37 s kernels.
- Exactitud siguiente token en 25 reservadas anteriores 78.97%; en 260 nuevas
  72.49%. Generacion libre 0/285 exactas. Solo 7/102 programas Python
  son sintacticamente analizables; 0/80 de cada lenguaje preservan
  todos los numeros de entrada. 0/48 escenas nuevas conservan los cuatro
  hechos a la vez. No se considera apto para publicar respuestas.
- El modelo de 304M es independiente. El nuevo experimento ensena que
  aumentar datos controlados sin resolver condicionamiento no basta.
  No se ejecuta codigo generado, ni se activa el checkpoint como chat.

Siguiente: datos de mayor diversidad y procedencia verificable, curriculum
de copia de variables/literales, y recuperacion selectiva de SUPER GRAFO.
No importar informacion privada ni documentos arbitrarios en los pesos;
validar licencia, procedencia, duplicados y frescura antes de incorporar.
Despues comparar el Transformer MoE contra un control denso con el mismo corpus.
