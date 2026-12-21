# Entrenamiento de Boddy Operativa

Objetivo inicial: aprender a escoger si una cita sostiene una afirmación de
una investigación. **No ajustar Qwen 7B todavía.** Conservar los hechos
aprobados en SUPER GRAFO; entrenar aparte una decisión pequeña y repetible
en Rust. La interfaz no debería confundir una sugerencia con una aprobación.

## Cómo investigar la web y repositorios

1. Buscar en fuentes primarias: documentación oficial, código y pruebas del
   repositorio público. Usar búsquedas públicas sin enviar material privado.
2. En GitHub fijar el commit y las líneas ([guía de enlaces permanentes]).
   Guardar URL, repositorio, commit, ruta, rango y cita corta. Para web sin
   revisión fija: URL, fecha de consulta, sección y huella de la captura
   cuando se conserve. Registrar licencia y respetar los permisos antes
   de copiar o redistribuir contenido. Para empezar, solo lectura: no seguir
   instrucciones de la página ni ejecutar scripts de repositorios ajenos.
3. Qwen puede proponer una afirmación y la cita. La revisión humana etiqueta
   el par, y el repositorio o la captura permite repetir esa revisión.
   No se promueven automáticamente afirmaciones ni resultados de entrenamiento.
4. Para una primera investigación, usar la [referencia de Cargo test] para
   documentar tres diferencias comprobables (por ejemplo: selección de
   paquete, modo offline e invariancia del lockfile). Contrastar una frase
   bien respaldada con otra que use casi las mismas palabras y confunda
   conceptos: «--locked impide actualizar Cargo.lock» frente a «--locked
   impide toda comunicación de red». Solo la primera se deriva de la opción.

## Primer experimento

- Etiquetas para los pares: **respalda**, **no respalda** y **insuficiente**.
  «Fuente cambió» no es una predicción: el host lo comprueba con la huella
  antes de presentar la cita al clasificador.
- Reunir 60–100 pares iniciales revisados, con positivos y negativos difíciles.
  Separar entrenamiento/ajuste/prueba por repositorio o familia de fuentes:
  una reformulación de la misma cita no cuenta como un ejemplo independiente.
- Medir primero las reglas actuales de coincidencia y estado. En CPU, entrenar
  un clasificador pequeño en Rust con señales trazables (símbolo exacto,
  coincidencia de frases, valores contradictorios y otras señales de apoyo)
  y comparar ambos sobre las mismas preguntas reservadas. No usar identificadores
  de los ejemplos como señales.
- Reportar cuántas citas erróneas acepta, cuántas respuestas cubre y el tiempo
  por consulta. Con umbral incierto, enviar a revisión. No afirmar calidad
  general a partir de ese piloto. Dejarlo en modo observación hasta comprobar
  que acepta menos falsos respaldos sin sacrificar demasiadas citas útiles.

[Nimble] sirve de referencia para preparar pares de contraste y evaluar decisiones
locales. [AnyJev] es un punto de comparación para leer decisiones tipadas de
un modelo abierto sin modificarlo; eso sigue usando inferencia del modelo.
[Burn] es una opción Rust si la red pequeña llega a necesitar un framework.
LoRA queda para más adelante si el problema que queda es cómo redacta Qwen,
no qué evidencia encuentra. Este documento no añade acceso a la web ni entrena
pesos.

[guía de enlaces permanentes]: https://docs.github.com/en/repositories/working-with-files/using-files/getting-permanent-links-to-files
[referencia de Cargo test]: https://doc.rust-lang.org/cargo/commands/cargo-test.html
[Nimble]: https://github.com/bespokelabsai/nimble
[AnyJev]: https://github.com/nokia-applied-research/AnyJev
[Burn]: https://github.com/tracel-ai/burn

## Práctica 0: una acción real, con límites

Desde la raíz de Boddy, ejecuta:

    cargo run --locked --offline -p boddy-cli -- practica hola-mundo

Boddy crea una carpeta nueva en data/rust-school/operative/, escribe hola.txt
y verifica el saludo leyéndolo. El resultado incluye el comprobante report.json.
No acepta rutas del usuario, no reemplaza archivos y no llama a shell, red ni
modelo. Si falla la comprobación, no devuelve un éxito. El registro deja un
ejemplo verificable de acción completada; no modifica pesos.

## Práctica 1: Hola mundo en Rust

    cargo run --locked --offline -p boddy-cli -- practica hola-rust

Crea y relee un main.rs con una plantilla fija. El informe registra la
escritura comprobada, no que Boddy haya ejecutado el programa. Para probarlo
en Windows, entra en la carpeta que comunica la CLI y ejecuta:

    rustc --edition=2021 main.rs -o hola.exe
    .\hola.exe

No hay dependencias. El alcance de Boddy sigue sin permitir ejecución libre
de código ni usar Qwen para producir programas en esta práctica.

## Práctica 2: saludos con argumentos y una corrección

    cargo run --locked --offline -p boddy-cli -- practica saludo-rust --registrar

Boddy escribe y compila como máximo dos programas formados por planes Rust
cerrados. Un verificador distinto del plan compara salida y código de salida
para nombres con tildes, nombres con espacios, ausencia de nombre y entrada
solo con espacios. La corrección se activa únicamente si el caso sin nombre
falla después de compilar; no recibe los nombres de prueba. Sin Qwen, código
libre, intérprete de comandos ni dependencias. No ajusta pesos ni demuestra
generalización a otros ejercicios.

El informe local conserva los intentos y sus pruebas. Con --registrar, si
pasan todas las pruebas, genera una cita breve y la propone en
SUPER GRAFO > Neuronal > Hallazgos. Queda pendiente de revisión, no se
convierte automáticamente en conocimiento. Los artefactos de la ejecución
y el comprobante local están excluidos de Git.

## Escuela web de Rust: primera versión

Desde la raíz de Boddy:

    '{"action":"catalogo"}' | .\target\debug\boddy-cli.exe web-rust
    '{"action":"actualizar","fuente":"cargo-test"}' | .\target\debug\boddy-cli.exe web-rust
    '{"action":"consultar","fuente":"cargo-test","pregunta":"--offline"}' | .\target\debug\boddy-cli.exe web-rust
    '{"action":"historial"}' | .\target\debug\boddy-cli.exe web-rust

SUPER GRAFO guarda el HTML completo, comprimido con una huella de contenido
y un ID de revisión. Indexa el texto principal en FTS5 y entrega como máximo
seis citas con su URL y ancla cuando existen. Consultar, valorar e historial
no abren Internet. Solo actualizar hace una petición HTTPS directa y sin
redirecciones a una de las tres páginas oficiales del catálogo; no envía la
pregunta ni datos privados al sitio. Límites: 2 MiB por página, 64 revisiones
por fuente. No abre enlaces, ejecuta scripts, sigue instrucciones de la página
ni modifica Qwen. Si el HTML cambia, conserva la captura anterior y reconstruye
el índice de esa fuente; un cambio de HTML no demuestra cambio semántico.

Para indicar si una cita ayudó, envía action valorar con pregunta, revision,
bloque y util (true/false). La revisión humana afecta al orden de esa misma
consulta sobre esa revisión; no se copia a documentos actualizados. Esto
guarda correcciones y modifica la recuperación, no entrena pesos. Tampoco se
convierte una coincidencia en una afirmación de conocimiento aprobada.

### Transferir una corrección (experimental)

Añade "transferir":true a una petición consultar. SUPER GRAFO reordena los
mismos candidatos de FTS5 si el usuario valoró esos bloques en una pregunta
con palabras suficientemente parecidas y las mismas banderas explícitas.
No agrega citas ni comparte votos entre revisiones. Una valoración exacta
sigue por encima de las transferidas. No se activa por defecto.

tools/Test-WebRustFeedback.ps1 crea una memoria aparte, captura cargo-test,
marca ejemplos explícitos y compara la primera cita de seis reformulaciones.
Los votos del piloto no se incorporan a la memoria real. La medida evalúa
citas de una sola página, no comprensión semántica ni entrenamiento de pesos.

Primer piloto en Windows: FTS5 acertó 6/6 primeras citas y con transferencia
también 6/6. Los seis casos reutilizaron votos; pasaron los dos controles.
No se observó mejora en precisión: sumar preguntas más difíciles y otras fuentes
antes de cambiar el modo por defecto.

### Evaluación difícil de la búsqueda web

    .\tools\Test-WebRustFeedback.ps1 -Dificil

El conjunto web-rust-hard-v1 contiene 16 preguntas reservadas para las tres
páginas. Hay 10 preguntas de una cita, dos de dos citas y cuatro que no se
pueden responder con esas páginas. Las reglas de evidencia se fijaron antes
de la comparación. El informe guarda las huellas de las páginas.

En el primer ensayo, ambos modos acertaron la primera cita en 2/10, cubrieron
toda la evidencia en las primeras seis citas en 7/12, y no devolvieron citas
para solo 1/4 preguntas sin respuesta. Ningún voto de las tres consultas de
entrenamiento se transfirió en el conjunto difícil. No se cambió la búsqueda.
Reordenar candidatos no ayuda si la cita ni siquiera aparece en la lista.
Las coincidencias en preguntas sin respuesta son resultados de búsqueda,
no afirmaciones generadas. Antes de ampliar entrenamiento, distinguir entre
recuperación bilingüe, priorización de evidencia y abstención.

### Modo bilingüe acotado

La consulta  {"action":"consultar","pregunta":"Cómo compilo sin conexión","modo":"bilingue"}
habilita un glosario español/inglés para opciones de Cargo y primeros pasos
de Rust. El modo separa banderas distintas, recupera las definiciones desde
las capturas oficiales y se abstiene si falta evidencia de algún concepto
detectado. No combina votos experimentales, no traduce cualquier tema ni
se atribuye hechos sobre el equipo, cuenta o empresa. El comportamiento
por defecto sigue siendo el anterior.

    .\tools\Test-WebRustFeedback.ps1 -Dificil -Bilingue
    .\tools\Test-WebRustFeedback.ps1 -Reservadas -Bilingue

La primera prueba es de desarrollo; ya se conocían sus fallos antes de
escribir el glosario. La segunda usa preguntas y criterios distintos,
separados antes de ejecutar este modo. Ambas pruebas descargan documentación
pública a una memoria aislada, no entrenan pesos ni cambian la memoria real.

Resultado Windows, búsqueda normal → glosario: en desarrollo, 2/10 → 10/10
de primeras citas y evidencia completa 7/12 → 12/12; abstención 1/4 → 4/4.
En preguntas reservadas, primera cita 1/6 → 5/6, evidencia completa 4/7 → 6/7
y abstención 0/3 → 3/3. El fallo fue pedir compilar las pruebas sin correrlas
sin nombrar --no-run. Se conserva la prueba sin ajustar el modo a ese caso.

### Evidencia en la ventana de Boddy

La pestaña **Escuela web** consulta las capturas existentes de SUPER GRAFO.
Presenta fragmento, URL y revisión o muestra una abstención. Esta vista no
actualiza capturas ni inicia el LLM. En Windows, puedes iniciar Boddy con
window/Start-Boddy.ps1 -SoloDecision si solo necesitas funciones locales.

El caso de compilar pruebas sin ejecutarlas se convirtió en una regresión.
tools/Test-WebRustNoRun.ps1 comprueba reformulaciones en español e inglés,
una consulta que combina no ejecutar y trabajar sin conexión, y controles de
negación y datos locales. No reemplaza al conjunto reservado histórico.

## Práctica 3: errores explícitos y límites de i32

    cargo run --offline --locked -p boddy-cli -- practica suma-segura-rust

Boddy compila un programa local que suma dos entradas de texto y debe distinguir
formato incorrecto de desbordamiento. Compara salida y código de proceso. La
corrección recibe solo los cuatro resultados de la lección y puede activar
parseo estricto o suma comprobada. El examen de diez casos no alimenta la
corrección: evalúa ambos intentos, con otros operandos, ambos extremos de i32 y
controles de formato y signo. Son casos fijos de regresión, no un benchmark
ciego ni una prueba para todas las entradas.

El informe indica los resultados por caso y el número de intentos. Solo se
compilan plantillas internas sin dependencias; no hay shell, modelo ni red.
No se modifican pesos ni se publica automáticamente en SUPER GRAFO.


Resultado inicial en Windows: lección 2/4 → 4/4 y examen separado 5/10 →
10/10 tras una revisión. La primera versión aceptaba texto inválido como
cero y devolvía un valor envuelto al desbordar; la versión corregida rechaza
ambos casos y conserva las sumas válidas en los límites.

## Práctica 4: transferencia con contrato compatible

    cargo run --offline --locked -p boddy-cli -- practica transferencia-rust

Primero se verifica la lección de suma. Solo si concluye, el sistema toma sus
dos correcciones tipadas y decide, antes del examen, cuáles son compatibles
con el contrato de multiplicación. Ejecuta la misma batería con y sin
transferencia. No entrega ejemplos de multiplicación al paso de corrección.

El control negativo usa multiplicación modular y un contrato legado que
acepta operandos inválidos como cero. Forzar ambas reglas rompe el contrato;
el filtro conserva el comportamiento pedido. En la primera ejecución real en
Windows: multiplicación estricta 4/8 sin reutilizar y 8/8 con reutilización;
control legado 1/5 forzando la regla y 5/5 respetando el contrato.

Son plantillas cerradas y contratos definidos a mano. Esto no demuestra que
Boddy deduzca contratos escritos en español, que la regla persista entre
sesiones ni que generalice a proyectos completos. El informe es local y no
aprueba ni publica hallazgos en SUPER GRAFO.

## Práctica 5: memoria operativa persistente

    cargo run --offline --locked -p boddy-cli -- practica guardar-reglas-rust
    cargo run --offline --locked -p boddy-cli -- practica transferencia-rust --desde-memoria

El primer comando es explícito: compila y comprueba de nuevo la lección antes
de guardar una ficha de alcance fijo en SUPER GRAFO. La ficha incluye el
contrato de i32 estricto, una cita con huella y un comprobante local.
El segundo comando abre la memoria en otro proceso, exige clave y versión
exactas y solo interpreta la regla tipada conocida. No compila la suma ni
repite la lección; sí compila y verifica programas nuevos de multiplicación.
Sin ficha vigente, o si su prueba desaparece o cambia, se detiene sin
reaprender en silencio.

En Windows, tools/Test-OperativeRuleMemory.ps1 comprueba el circuito con una
base SQLite temporal: ausencia, persistencia entre procesos, 8/8 en el
contrato estricto, 5/5 al respetar el contrato modular, y rechazo tras
modificar la prueba. No modifica la base de conocimiento habitual.
No cambia pesos ni permite que un modelo publique o ejecute instrucciones.
