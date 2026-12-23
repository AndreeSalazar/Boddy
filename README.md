# Boddy 1.0

![Boddy: Rust, local, Perú](assets/identity/boddy-cover.png)

**Una IA personal desde Perú, construida para entender sus piezas y comprobar
su evolución.** Proyecto de Eddi Salazar con modelos propios en Rust/WGSL,
biblioteca documental y controladores de tareas. Hoy es una base experimental;
todavía no es un asistente conversacional propio de propósito general.

*Portada conceptual. Las capacidades comprobadas se describen más abajo.*

## Por qué nació

Boddy nació como una respuesta personal a depender de servicios de IA comerciales:
el deseo de construir una herramienta propia, aprender cómo funciona y conservar
control sobre sus datos, pesos, componentes y registros de trabajo.

La apuesta por Rust responde a ese objetivo de control y modularidad. Los modelos
propios se entrenan y generan sin Python; la ventana actual usa PowerShell/WinForms
y algunas herramientas de mantenimiento usan Node.js. El chat opcional Qwen usa
un motor externo C++.

La independencia se evaluará con tareas, mediciones y pruebas. La capacidad del
modelo depende también de su arquitectura, datos y entrenamiento; elegir Rust
por sí solo no establece ventaja de calidad o consumo frente a otros sistemas.

**El nombre fue elegido al azar por su creador. No viene del nombre de un perro.**
El proyecto nace en Perú.

## En qué parte estamos

**Etapa actual: infraestructura funcional y modelos propios educativos.**
Hay aprendizaje numérico real, persistencia y recuperación documental, pero falta
conversación útil con el modelo propio y programación general verificada.

| Pieza | Qué funciona | Límite actual |
|---|---|---|
| Aplicación Windows | Chat local, lectura del proyecto, paneles y métricas | La conversación actual depende de Qwen; sus capacidades no se atribuyen a los pesos propios |
| [Tiny 1.0](docs/MODELO-PROPIO.md) | MLP de 27.776 parámetros, entrenamiento WGPU, checkpoints reanudables | ASCII, ocho caracteres de contexto; experimento educativo |
| [Attention 0.1](docs/ATTENTION.md) | Decoder propio: UTF-8, embeddings, atención causal y entrenamiento WGPU | 10.544 parámetros, 16 bytes de contexto; todavía sin diálogo útil |
| [Escuela Rust](docs/ESCUELA-RUST.md) | Ranking neuronal, propuestas, verificación y revisiones acotadas | Nueve expresiones conocidas; 1/6 elecciones iniciales y 2/6 tras búsqueda en la medición registrada |
| [Biblioteca](docs/BIBLIOTECA.md) | Cinco categorías, 22 fichas, referencias, relectura y exportación | Las escuelas Python/Rust siguen siendo apuntes documentales; no se incorporan automáticamente a los pesos |
| [Controlador](docs/MODULARIDAD.md) | Misiones, permisos, cupos y verificación en un núcleo no_std | Ejecutor aislado y autonomía general pendientes |

La biblioteca incluye 8.276 registros de idioma IANA, con alias y rangos; no son
8.276 cursos completos ni idiomas aprendidos por Boddy. Las 56 pruebas registradas
comprueban contratos y comportamientos del software, no una medida de inteligencia
general. Evidencia, hardware y límites en [Estado vigente](docs/ESTADO.md).

## Qué queremos construir

Un asistente personal que pueda conversar con continuidad, desarrollar ideas,
consultar información con procedencia, preparar soluciones y verificar resultados.
Su identidad podrá ser directa, crítica y sarcástica; ese estilo no sustituirá
la precisión ni la capacidad de reconocer incertidumbre.

![Interpretación conceptual de módulos, documentos y nodos de Boddy](assets/identity/boddy-network.png)

*Ilustración conceptual de la visión. El grafo documental organiza referencias;
los parámetros neuronales se entrenan por separado. El diagrama de arquitectura
posterior describe las conexiones implementadas.*

El siguiente salto técnico es ampliar el contexto con cómputo tensorial paralelo,
datos de lenguaje y diálogo, y evaluaciones separadas. El intérprete GPU actual
es una referencia funcional; no se afirma que sea más rápido que CPU. Más capas,
más datos o más pasos solo cuentan como mejora cuando las mediciones lo muestran.

## Probar Boddy

Para abrir los laboratorios propios y la biblioteca sin iniciar Qwen:

```powershell
cargo build -p boddy-cli --offline
powershell.exe -NoProfile -ExecutionPolicy Bypass -STA -File .\window\Boddy.ps1
```

No hace falta descargar Qwen para esos paneles. Rust, sus dependencias y un
controlador Vulkan compatible sí son necesarios para entrenar con WGPU.

Para abrir también el chat Qwen preparado en este proyecto:

Doble clic en `window/Boddy.vbs`, o:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -STA -File .\window\Start-Boddy.ps1
```

Enter envía, Shift+Enter agrega una línea. Nuevo chat borra el historial en memoria.
Activa **Investigar proyecto (lectura)** para un objetivo como «Explica cómo
budget.rs limita los tokens». Boddy buscará fuentes, leerá fragmentos y entregará
un informe con citas comprobadas y ruta del registro local.
El chat no tiene herramientas para leer tus archivos o ejecutar programas.
La respuesta se muestra al finalizar; el historial reciente se recorta con límites.

Primera preparación en otro equipo: `tools/Install-Model.ps1` descarga motor y
pesos oficiales y verifica SHA256. Son unos 4,7 GB de modelo, conservados fuera de
Git. `models.lock.json` fija formato, origen y hashes. El motor permanece cargado;
`tools/Stop-Model.ps1` lo detiene para liberar recursos. [Detalles](window/README.md).

## Perfil de GPU y reposo local

El arranque automático de Boddy pide a SUPER GRAFO el inventario del
Qwen2 GGUF instalado. En Windows encuentra el binario release en el
checkout vecino o usa BODDY_SG_BIN. tools/Plan-Model.ps1 imprime el plan
sin iniciar el motor: elige 8K o 4K según VRAM libre, pesos y caché KV
estimada, presupuesto de buffers y un margen adicional de 1536 MiB.
La estimación no es un pico medido. Si no hay margen, se detiene sin
forzar un arranque en CPU ni descargar otro modelo.

tools/Start-Model.ps1 admite -Perfil 4K, y -Perfil Fijo conserva 8K manual
sin pasar por el plan (elige este modo solo si conoces la VRAM disponible).
Por defecto el motor entra en reposo después de 120 segundos y se reactiva
al recibir una petición. -ReposoSegundos -1 desactiva la suspensión.
La capacidad real del motor se consulta antes de preparar el chat; si
pides 8K con el perfil de 4K, Boddy aplica el presupuesto menor.
El lanzador no reinicia una instancia que ya esté atendiendo.

## Currículo Rust/Python

[Escuela v2](docs/CURRICULO.md): 18 operaciones, código Rust seguro y
matemática Python verificados mediante compilación y ejecución.

## Boddy Resident

[Aprendizaje en segundo plano](docs/RESIDENT.md): supervisor de recursos,
escuela persistente, pausa y reanudación; evita repetir corpus ya validados.

## CUDA IA

[Entrenamiento modular CUDA](docs/CUDA.md): backend optativo para los pesos
propios, con paridad de CPU, reanudación y checkpoint verificado.

## Destilación del generador propio

El laboratorio [Destilación Rust](docs/DESTILACION.md) reúne ejemplos de Qwen
verificados y entrena Attention independiente con examen de generación.

## Autoescuela Rust

`autoescuela-rust --estado` diagnostica una habilidad vigente o ausente;
`--ciclo` elige la lección o reutiliza la regla y verifica la transferencia.
Consulta [Autoescuela](docs/AUTOESCUELA.md) para ejecutar y comprobar sus límites.

## Catálogo de modelos locales

La CLI muestra el inventario acotado de GGUF y checkpoints propios:

    '{"action":"list"}' | .\target\debug\boddy-cli.exe catalogo-modelos

SUPER GRAFO entrega un resumen binario estructurado mediante su CLI
--gguf-resumen; Boddy no lleva el tensor ni el archivo al prompt.
Un GGUF descubierto pero no registrado queda como solo_inventario.
Tiny conserva su modo educativo de continuación ASCII por CPU y no se
anuncia como chat, investigación o sustituto adecuado del LLM.

    '{"action":"continue","id":"tiny-<id>","prefix":"Boddy","max_tokens":24}' | .\target\debug\boddy-cli.exe catalogo-modelos

El modelo distribuido se fija en models.lock.json. Otros archivos GGUF
Qwen2 se pueden registrar explícitamente en models/registered.json,
ignorado por Git. Schema 1 contiene models: cada entrada especifica id
local, file (nombre sin ruta dentro de models), bytes y sha256 de una
fuente de confianza. No se registran descargas ni se declara compatibilidad
por extensión. El lanzador comprueba la huella de los modelos añadidos
y el perfil de memoria antes de abrirlos. Otras arquitecturas pueden
figurar en el inventario, sin activar la inferencia con este perfil.

    .\tools\Stop-Model.ps1
    .\tools\Start-Model.ps1 -Modelo <id-registrado>

Si mantienes abierta la ventana de chat, cambiar el servidor no borra lo
que ya estaba en su historial. La Biblioteca es independiente del motor.
En JSON, model_id es una selección esperada: el host rechaza discrepancias
con el modelo activo; no arranca un proceso a partir de un mensaje de chat.
Las respuestas identifican el modelo devuelto por el servidor local.
El contrato de inferencia separa identidad, capacidad, conteo y generación
de la aplicación. Se mantiene un solo servidor local a la vez.

## Arquitectura

Veinte crates: contratos, misión, permisos, controlador, catálogo, biblioteca, SUPER GRAFO,
inferencia local, telemetría, lector, agente, escritorio, aplicación, CLI, lanzador
gráfico, red neuronal de referencia, Transformer, ejercicios Rust, adaptador WGPU y laboratorio.
Contratos, misión, política, controlador y referencias matemáticas conservan no_std;
los servicios de disco, procesos y ventanas pertenecen al host.
El host usa serde_json; GPU y ventana no entran en el núcleo.

El chat usa Vulkan mediante un proceso externo; el laboratorio usa WGPU propio.
El sandbox del SO y la ejecución operativa de tareas siguen pendientes.
Los tokens son unidades internas de texto del modelo; el cómputo es local,
sin clave ni pago a un proveedor por token.

```mermaid
flowchart LR
    UI["Ventana · PowerShell/WinForms"] --> APP["Aplicación · Rust"]
    APP --> CHAT["Cliente de chat local"]
    CHAT --> QWEN["llama.cpp / Qwen · externo"]
    APP --> LAB["Laboratorios propios"]
    LAB --> MATH["Matemáticas · Rust no_std"]
    LAB --> GPU["gpu/wgpu · cómputo WGSL"]
    APP --> LIB["Biblioteca · registro y fragmentos"]
    APP --> AGENT["Controladores y verificadores"]
    AGENT --> CORE["Misión, permisos y estados · no_std"]
```

El diagrama resume las fronteras implementadas. Separar crates organiza las
dependencias; no constituye aislamiento de seguridad del sistema operativo.

- [Reglas](AGENTS.md) y [fronteras](docs/MODULARIDAD.md).
- [Propósito](docs/PROPOSITO.md), [investigación](docs/INVESTIGACION.md) y [plan](docs/PLAN.md).
- [Estado y comprobaciones](docs/ESTADO.md).
- [Tokens, GPU y presupuestos](docs/RECURSOS.md).
- [Agente de lectura con citas verificadas](docs/AGENTE-LECTURA.md).
- [Escuela Python core v1](docs/ESCUELA-PYTHON.md) y [Escuela Rust](docs/ESCUELA-RUST.md).
- [Programar, Mi PC y Evidencia en Windows](docs/ESCRITORIO.md).
- [Evolución y evaluaciones del agente](docs/EVOLUCION.md).
- [Mapa](super-grafo/MAPA.md) y `super-grafo/nodos.json`.
- [Ilustraciones, prompts y procedencia](assets/identity/README.md).

## Comprobar y mantener

```powershell
cargo test --workspace --offline
cargo clippy --workspace --all-targets --offline -- -D warnings
cargo check -p boddy-core --target wasm32-unknown-unknown --offline
cargo run -p boddy-cli --offline -- fuentes python
cargo run -p boddy-cli --offline -- grafo resumen
.\tools\Update-SuperGrafo.ps1
```

El adaptador del chat solo conecta a 127.0.0.1:17861. No hace peticiones de
inferencia a servidores remotos. El catálogo de fuentes conserva metadatos;
la Biblioteca añade notas propias y una instantánea de datos IANA. No existe
una ingesta general de toda la web. Actualizar el mapa requiere Node.js y Cargo.
