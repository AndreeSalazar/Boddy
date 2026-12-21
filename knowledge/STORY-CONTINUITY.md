# Continuidad de guion (piloto local)

La misma petición se puede enviar a SUPER GRAFO con --guion o a Boddy, que
hace de puente. En PowerShell, desde Boddy:

    Get-Content -Raw -Encoding utf8 .\data\private\mi-escena.json |
        .\target\debug\boddy-cli.exe guion
    Get-Content -Raw -Encoding utf8 .\data\private\mi-escena.json |
        .\target\debug\boddy-cli.exe guion --borrador-local

El primer comando no llama a ningún modelo. El segundo pide a un motor local
ya iniciado que escriba solo si el plan pasa el control; no usa NVIDIA.

La entrada tiene tres grupos: personajes (id, nombre, voz, objetivo,
bajo_presion, limite), hechos (id, descripción, momento desde el que existe
y transiciones de conocimiento) y escena (momento, reparto, foco, situación y
beats). Cada transición de conocimiento tiene personaje, desde y estado:
sabe, sospecha o ignora. Cada beat declara personaje, modo (afirma, sospecha,
pregunta o accion), hecho opcional, cruza_limite y motivo opcional.

Una sospecha no autoriza una afirmación, un evento futuro no sirve como
evidencia y una acción no se puede apoyar en un dato desconocido. Si un beat
cruza un límite sin motivo se bloquea; si hay motivo, se marca para revisión
autoral. El contexto que se envía al modelo no incluye la descripción de
hechos que solo se preguntan o sospechan. No metas ese contenido en el texto
libre de situación, motivo o perfiles.

El módulo valida etiquetas del plan, no interpreta automáticamente el texto
del borrador ni mide calidad psicológica. El canon de este piloto es un
archivo local leído por escena; no actualiza la memoria ni convierte un
borrador en hecho. No incluye una red nueva entrenada ni escala todavía a
una novela completa. El modelo existente se encarga de redactar y el grafo
de chequear el plan.

## Lo que sabe el lector

Activa `escena.control_lector: true` para separar el conocimiento del público.
Cada hecho puede tener `lector_desde`: el momento de la primera revelación.
Sin esa fecha, queda reservado en todos los momentos. Una afirmación no puede
publicar un hecho reservado aunque quien hable lo sepa. En el momento indicado
usa un beat `revela` con un personaje que conozca el dato; solo desde ese beat
puede volver a mencionarse en la misma escena. En escenas posteriores ya puede
citarse sin volver a revelar, siempre que quien hable conozca el dato.

El sistema valida el orden declarado; no cambia el canon ni actualiza por su
cuenta qué sabe un personaje. No certifica que el modelo respete el orden en
la prosa final. El modo anterior sigue disponible si no activas este control.

## Comparar decisiones antes de redactar

Pasa `guion --simular` una petición con `base` (plan de guion habitual),
`actor`, `interlocutor`, `intencion`, `contexto`, `referencias` y `ramas`.

Cada rama incluye `id`, `titulo`, `conducta` (`permanece`, `se_retira` o
`explica`) y sus `beats`. Boddy conserva la misma premisa y llama a SUPER
GRAFO por cada plan. Si hay un conflicto de continuidad lo descarta. Para
cada rama admisible separa la consecuencia de puesta en escena de lo que no
se sabe sobre los sentimientos o la intención del personaje.

Cada referencia incluye `id`, `actor`, `interlocutor`, `intencion`,
`contexto`, `conducta`, `estado` (`aprobada`, `hipotesis` o `rechazada`),
`postura` (`respalda` o `contradice`) y un texto breve de `evidencia`. Solo
entran referencias aprobadas por el autor y que coincidan en los campos
estructurados. Si no hay apoyo, hay contraevidencia o hay empate entre las
alternativas con mayor apoyo sin objeciones, no se fuerza una elección para
la rama afectada. No se deduce la aprobación desde el texto ni se busca
canon automáticamente en toda una saga.

La simulación es cualitativa y contrafactual: no emplea un LLM, no predice
psicología ni inventa diálogo y no modifica el canon. Los planes, etiquetas y
referencias los proporciona el autor.

## Auditar una historia larga por escenas

Desde Boddy, envía una escaleta JSON propia:

    Get-Content -Raw -Encoding utf8 .\data\private\mi-arco.json |
        .\target\debug\boddy-cli.exe guion --arco

El objeto declara `titulo`, `meta_palabras`, `hilos`, `escenas` en orden y,
opcionalmente, `escena_objetivo`. Cada escena tiene `id`, `titulo`, `foco`,
`objetivo`, `estado` (`planeada`, `borrador` o `aprobada`), `depende_de`
y `movimientos`. Un movimiento vincula un hilo a `siembra`, `eco` o
`resolucion`. El auditor marca pagos sin preparación, ecos fuera de orden y
dependencias futuras o desconocidas. Cada ficha puede aportar un fragmento
`evidencia`: solo entra a la proyección de canon si el autor la marcó
`aprobada`, la evidencia existe y las dependencias ya se aprobaron.

Para la escena objetivo, devuelve solo las dependencias anteriores,
explícitas y aprobadas, sin texto de borradores ni de escenas futuras.
Un cierre planeado nunca cierra el hilo en la proyección de canon. La
aprobación viene del archivo del autor, no se autentica ni se deduce del texto,
y el comando es de solo lectura.

Límite: 400 fichas, 128 hilos y 256 KiB por arco. No carga ni redacta un
manuscrito completo. La prueba sintética de Windows rastreó un hilo de la
ficha 1 a la 250; valida continuidad estructural, no calidad literaria.
