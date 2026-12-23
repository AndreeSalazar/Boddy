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

## Escuela v3: comprensión de solicitudes

El corpus v3 conserva 72 filas verificadas del v2 y añade 48 reformulaciones
en español de las 12 operaciones comprobadas. No presenta paráfrasis como
nuevas habilidades. Se mantienen modelos v1 y v2; el corpus derivado se
reconstruye y verifica contra el v2 original. Las 12 preguntas reservadas
no se incluyen en el entrenamiento.

```powershell
.\target\debug\boddy-cli.exe destilar-rust --ampliar-natural <distill2-id>
.\target\debug\boddy-cli.exe destilar-rust --examen-natural <pos-id>
```

Resident registra separadamente el examen natural de los pesos propios:
una cadena válida en la gramática no demuestra comprensión general.
Los resultados no se ejecutan ni se promocionan automáticamente.
No se añade C++ a la escuela ni se emplea otro profesor para reformular.

## Biblioteca oficial y ruta de maestría

SUPER GRAFO versiona el catálogo de 15 documentos (10 de Rust/Cargo y
5 de Python 3.13, la rama instalada). Resident estudia una página por
ciclo hasta completar el catálogo. Las capturas íntegras, hashes y
citas recuperables en SQLite son memoria externa, no pesos entrenados.
El resultado indica cobertura de fuentes separada de los controles de citas.

| Nivel | Rust | Python |
|---|---|---|
| 1 | Tipos, funciones, Option, Result | Enteros, math, control de flujo |
| 2 | Ownership, préstamos, lifetimes | Fracciones, decimal, estadística |
| 3 | Traits, iteradores, colecciones | Algoritmos, estructuras de datos |
| 4 | Concurrencia, pruebas, Cargo | Álgebra lineal, optimización, probabilidad |
| 5 | Arquitectura, APIs y proyectos | Modelado matemático y científico |

Acreditar cada nivel exige una tarea ejecutable nueva, casos límite y
pruebas no vistas; almacenar una página no acredita un nivel.
Los niveles 2–5 completos permanecen pendientes.
Resultado real v3: 120 filas; Resident entrenó en CUDA durante 50 épocas,
36/36 reformulaciones de control. Examen natural reservado: generación
2/12 → 4/12, selección cerrada 5/12 → 6/12, por separado.
15/15 capturas oficiales y 17/17 controles de citas de revisión vigente.
No es dominio de Rust/Python; los errores se conservan como diagnóstico.
Ver evals/curriculum-natural-v3.json.
## Autocorrección v4 sin profesor

Con CUDA y recursos libres, Resident toma el alumno más reciente de
currículo v3/v4 y lo evalúa en tres tandas distintas de ocho enunciados
de desarrollo. Examina cada selección estructurada, y convierte solo
los fallos en nuevas filas con la expresión previamente verificada.
Los 12 problemas del examen natural final no se reciclan en la enseñanza.
Se conserva el corpus anterior y los pesos de cada alumno; el dataset
v4 es reconstruible con el checkpoint padre, sus huellas y su ronda.
El nuevo corpus entra a Resident en el ciclo siguiente. Máximo tres
rondas, hasta 24 correcciones, 144 filas; la CPU y CUDA soportan hasta 160.
El examen final mide generación y selección por separado; ninguna
respuesta se ejecuta automáticamente ni se activa como modelo general.
No se llama al profesor en ninguna etapa de corrección.

Primera ronda real: 6/8 aciertos de desarrollo, dos errores registrados
y corregidos en un corpus de 122 filas. El entrenamiento siguiente queda
a cargo de Resident.