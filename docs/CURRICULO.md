# Currículo v2: Rust y matemáticas en Python

Boddy estudia solo Rust (ingeniería y errores) y Python (matemática).
Qwen elige entre expresiones permitidas; sus respuestas se verifican antes
de guardar ejemplos. CUDA es un backend de cómputo, no una escuela C++.

Se conservan las seis expresiones de la versión inicial, leyendo el corpus
base verificado. Se añaden checked_add, checked_sub, checked_mul, checked_div,
checked_rem y checked_abs (Rust i32, Option), y gcd, lcm, isqrt, distancia,
cuadrado y potencia entera (Python, biblioteca math).

Por cada nueva operación hay cuatro casos independientes del profesor.
El host acepta únicamente la forma canónica de la gramática educativa,
construye los archivos Rust/Python con esa forma, compila Rust y ejecuta ambos
programas. Compara 24 salidas Rust y 24 Python, guarda el comprobante y
revalida al leer el dataset. No ejecuta instrucciones arbitrarias del profesor.

```powershell
.\tools\Start-Model.ps1 -Perfil 4K
.\target\debug\boddy-cli.exe destilar-rust --reunir-matematica <distill-base>
.\tools\Stop-Model.ps1
```

Resident con CUDA habilitado encuentra el corpus nuevo y lo entrena por sí
mismo cuando hay recursos. También se puede entrenar explícitamente:

```powershell
.\target\debug\boddy-cli.exe destilar-rust --posicional-cuda <distill2-id> 50
.\target\debug\boddy-cli.exe destilar-rust --generar <pos-id> "prueba rust division_segura: "
.\target\debug\boddy-cli.exe destilar-rust --generar <pos-id> "necesito python raiz_entera: "
```

La forma v2 tiene 32 posiciones de salida, 786.432 parámetros y 3.145.728
bytes de pesos. CUDA acepta 12 o 32 posiciones; el modelo v1 permanece
compatible. Los 72 ejemplos incluyen los 24 antiguos; 36 controles
reservados emplean dos variantes de prompt de cada operación.
Los nuevos datos no activan automáticamente un modelo de producción.

## Evidencia

En la RTX 3060, Resident seleccionó un corpus nuevo, entrenó 50 épocas
y obtuvo 36/36 reformulaciones reservadas con paridad CPU/GPU. Rust y
Python: 48/48 casos reales. Regresión v1: 12/12.
En cinco preguntas naturales fuera del formato conocido acertó tres;
división y raíz entera generaron texto incorrecto. No es un programador
general. Siguiente: comprensión de instrucciones y programas completos.
Ver evals/curriculum-rust-python-v2.json.
