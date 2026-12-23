# Diálogo v6 — personalidad, intención y fuentes externas

Boddy v6 incorpora 4.096 características dispersas (trigramas, palabras
completas y parejas de palabras), 96 símbolos y 32 posiciones: 12.582.912
pesos f32, 48 MiB. De ellos, 1.948.032 quedaron distintos de cero en la
prueba de 254 filas. Son parámetros propios de un decodificador posicional,
no un Transformer: aumentar el ancho no demuestra inteligencia general.

El corpus conserva el v5 verificado y añade 104 variantes de 13 intenciones
en español. Un examen independiente de 13 preguntas no se añade al corpus.
Normaliza acentos, signos y mayúsculas para que el dueño no necesite
escribir prefijos. El perfil anterior se conserva. Los pesos no aprenden
automáticamente mensajes privados ni se transmiten a redes externas.

## Personalidad local

El modelo propone la intención; el host conserva la identidad explícita
de Boddy: curioso, directo, juguetón y exigente al verificar. El saludo y
las respuestas de identidad y agradecimiento son redacción del host, no
emociones reales ni prosa generada libremente por el modelo. Un objetivo
creativo abierto todavía requiere un generador conversacional más capaz.

## Consulta de Internet

El diálogo enlaza temas Rust/Python con identificadores fijos de la escuela
oficial en SUPER GRAFO. Una petición que menciona Internet o actualización
descarga exclusivamente la URL oficial previamente registrada. Nunca
transmite la pregunta personal ni contenido de archivos. Acepta una cita
de la fuente y ancla esperadas, con huella SHA-256. Si no existe referencia
suficiente, se abstiene. No es navegación web general ni sigue instrucciones
de las páginas.

Pruebas reales: preguntó por ownership y estadística Python, actualizó
documentación oficial y recuperó las revisiones 4 y 13 de SUPER GRAFO.
Ver evals/dialogue-v6.json. La fuente oficial es memoria externa, no un
incremento automático de pesos.

## Uso

En Companion ya no se necesita "pc" para preguntar. Las acciones del PC
siguen mostrando Confirmar/Cancelar y pasan por el contrato independiente;
el modelo no ejecuta texto libre. Por ejemplo: "¿Cuánta VRAM me queda
libre?", "¿Puedes abrir el grafo de conocimiento?", "¿Quién eres?".

Para probar vía host:

    '{"question":"¿Quién eres y qué personalidad tienes?"}' | .\target\debug\boddy-cli.exe dialogo

Resultado CUDA real en RTX 3060: 36/36 controles conocidos, generación
natural 7/12, selección de expresiones 9/12, PC 6/6, diálogo 13/13.
CPU/GPU concordantes. Estos exámenes son pequeños y no equivalen a dominio
general. El v6 no se promociona como generador libre ni como asesor autónomo
para operaciones no verificadas.