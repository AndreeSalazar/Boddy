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
