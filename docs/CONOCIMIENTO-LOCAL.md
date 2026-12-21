# Conocimiento verificable y reutilizable

**El conocimiento pertenece al proyecto y a su dueño; el modelo es
reemplazable.** Una respuesta de Qwen u otro LLM no se convierte en un hecho
porque suena convincente. El modelo puede proponer una nota, pero un guardado
de evidencia requiere una acción explícita del usuario por CLI y una cita
literal del archivo local. La revisión semántica sigue siendo humana.

- **Evidencia:** afirmación breve, clave, fecha, versión opcional, archivo,
  línea y cita. SUPER GRAFO comprueba la cita y calcula SHA-256 del archivo.
- **Hipótesis:** almacena una afirmación no comprobada con su propia
  etiqueta. Las hipótesis no se inyectan al chat como hechos.
- **Vigencia:** si cambia cualquier byte del archivo o la fuente desaparece,
  la nota requiere revisión. No se revalida ni se reescribe sola. Al guardar
  de nuevo la misma clave se conserva otra revisión en SQLite.
- **Portabilidad:** guardamos datos en el SQLite local de SUPER GRAFO por
  proyecto, no en los pesos del modelo. Las consultas devuelven un paquete
  acotado y el motor que redacta la respuesta puede cambiar.

En el chat de Boddy, activa **Conocimiento vigente**. Solo se presenta al
modelo evidencia que coincide con la consulta y cuya fuente no cambió.
Boddy muestra las referencias aparte del texto generado. Si no hay
evidencia, puede abstenerse sin llamar al motor. La Biblioteca, si también
se pidió, sigue siendo una fuente independiente. No hay guardado automático
de respuestas, ni escritura por el modelo, ni entrenamiento.

Desde PowerShell, con la CLI compilada:

    '{"action":"consultar","pregunta":"reposo memoria VRAM"}' | .\target\debug\boddy-cli.exe conocimiento

Guardar evidencia requiere action guardar, tipo evidencia, clave, afirmacion,
ruta, linea y cita exacta. version es opcional. Para guardar una hipótesis,
usa tipo hipotesis sin ruta, linea ni cita. La huella comprueba la vigencia
del archivo, no que una conclusión sea verdadera o aplicable a otras versiones.

## Ver el flujo en vivo

Abre el directorio de Boddy con SUPER GRAFO y selecciona
**Neuronal → Boddy en vivo**. En el chat de Boddy, usa la casilla
**Conocimiento vigente**. La vista lee señales de inicio, evidencia,
inferencia y resultado, o la abstención sin inferencia. Muestra conteos
de fuentes utilizadas, notas por revisar, hipótesis omitidas y tokens.
Si falta el monitor, el chat no lo necesita para responder.
BODDY_SIN_FLUJO=1 desactiva los pulsos en el proceso de Boddy.

Los indicadores son etapas reales del sistema, no activaciones internas
de Qwen, y no cambian los pesos ni convierten todo lo que sale de un modelo
en conocimiento fiable. El registro local de pulsos no guarda texto.

## Hallazgos por revisar

En Boddy, marca **Investigar proyecto (lectura)** y después
**Proponer hallazgos**. Boddy propone hasta tres afirmaciones de un informe
con citas comprobadas. Eso solo registra candidatos en la cola local de
SUPER GRAFO, no los añade al contexto de otras consultas. No se guardan
hallazgos de informes detenidos. En la CLI de investigación, la opción
equivalente es el booleano queue_findings.

Abre la misma carpeta de Boddy en SUPER GRAFO y entra a
**Neuronal → Hallazgos**. La vista presenta afirmación, cita y línea.
Lee si la cita realmente sostiene la conclusión antes de pulsar
**Aprobar con cita**. **Descartar** conserva la decisión y no promueve la
nota. Si cambió el archivo desde que Boddy lo citó, no se puede aprobar:
investiga de nuevo para tener evidencia actual. La aprobación es la que
añade la ficha a Conocimiento vigente, sin tocar los pesos del modelo.

## Decisión local (CPU)

En Chat, marca **Decisión local (CPU)**, o abre Boddy con
window/Start-Boddy.ps1 -SoloDecision para no iniciar el motor.
También puedes consultar por CLI:

    '{"pregunta":"reposo VRAM","clave":"boddy-reposo-120s"}' | .\target\debug\boddy-cli.exe decision

La clave exacta es opcional. SUPER GRAFO responde con un estado cerrado:
fichas_vigentes, fuente_por_revisar o sin_evidencia. Boddy muestra afirmaciones
y citas ya guardadas sin redactar una respuesta, sin tokenizer del LLM y sin
enviar consultas al motor. No cambia el historial del chat. «Vigente» significa
que la evidencia archivada coincide con el archivo actual, no que la búsqueda
haya probado una conclusión semántica. Si hay fichas vigentes y otras por
revisar, muestra las primeras y marca las segundas.

Este modo usa reglas en Rust, no Jev ni la red experimental de la pestaña
Neuronal. SQLite guarda las notas por proyecto en disco, pero consultar sigue
usando CPU y RAM. Si Qwen ya está cargado, este modo no lo descarga.
