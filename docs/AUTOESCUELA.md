# Autoescuela Rust: primer ciclo acotado

Desde la raíz, con SUPER GRAFO instalado:

```powershell
cargo build -p boddy-cli --locked --offline
.\target\debug\boddy-cli.exe autoescuela-rust --estado
.\target\debug\boddy-cli.exe autoescuela-rust --ciclo
```

Boddy consulta la clave y versión exactas de una habilidad de aritmética i32.
Si no hay evidencia, elige estudiar: genera los planes cerrados de suma,
compila, contrasta ejemplos, corrige a partir de la lección y exige pasar el
examen separado antes de guardar la regla en SUPER GRAFO. Luego recupera la
misma revisión y la aplica a la prueba de multiplicación, respetando también
un contrato modular que no admite las mismas restricciones. Si ya hay una
regla vigente, omite la lección y pasa directamente a transferencia. Si la
fuente cambió, se detiene sin compilar o volver a guardar. Una respuesta
incompatible de la memoria también detiene el proceso.

El ciclo tiene un máximo de una lección y una suite de transferencia; no
usa LLM, Internet ni GPU y no ajusta pesos. Los informes quedan en
data/rust-school/operative, las fichas en SUPER GRAFO. `--estado` solo consulta
la memoria. No ejecuta código libre, no convierte citas web en instrucciones
y no automatiza ratón ni teclado. La escuela web mantiene su actualización
explícita separada. CUDA es una frontera futura para inferencia opcional;
no sustituye a SUPER GRAFO ni modifica el backend Vulkan existente.

`tools/Test-AutoEscuelaRust.ps1` prueba dos procesos y una memoria SQLite
aislada, ruptura de evidencia y ausencia de reaprendizaje. No usa la memoria
habitual de Eddi. Es una demostración limitada de selección y reutilización
de habilidades, no aprendizaje general de Rust.

Siguientes hitos: currículo ampliable de ejercicios inéditos y evidencia
de documentación oficial, ejecución de acciones tipadas en un entorno
aislado, y evaluación de generación local con límites de RAM/VRAM.

## Autoescuela web

```powershell
.\target\debug\boddy-cli.exe autoescuela-web
.\target\debug\boddy-cli.exe autoescuela-web --actualizar
.\target\debug\boddy-cli.exe autoescuela-web --actualizar cargo-test
```

Sin bandera no abre red. Con `--actualizar`, selecciona una fuente faltante
del catálogo oficial (Cargo test, Cargo build y Rust Book) por ciclo.
Al completar las tres no vuelve a descargar automáticamente; para comprobar
una actualización concreta se admite únicamente uno de sus identificadores.
Contrasta cinco citas en sus revisiones vigentes, conserva procedencia y señala
las que faltan. No vota, publica hechos, ejecuta material web ni interpreta
los resultados como entrenamiento de pesos. Las afirmaciones comprobadas
corresponden a un conjunto fijo de controles textuales, no a comprensión libre.

Prueba reproducible: `tools/Test-AutoEscuelaWeb.ps1 -ConInternet`, con memoria
separada. Sin esa bandera solo se prueba detección de fuentes faltantes.
