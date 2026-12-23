# Boddy nativo (Windows)

La ventana nueva está escrita en Rust con GPUI Kit. No usa WinForms ni
WebView. Su espacio incluye Chat, Escuela web, Profesor y Ajustes.
La vista envía solicitudes al mismo boddy-cli que ya usa el proyecto.

Desde la raíz del repositorio:

    cargo build --locked --offline -p boddy-cli
    .\window\native\Prepare-Gpui.ps1
    cargo run --locked --manifest-path window/native/Cargo.toml

La primera compilación de la UI puede requerir descargar dependencias. Su
manifiesto y lockfile están separados para no cambiar el workspace principal.
El backend GPUI Fast de GPUI Kit está habilitado para Windows. La copia local
de dependencias, generada en vendor/, conserva sus licencias. El preparador
adapta dos llamadas a APIs nocturnas en las versiones fijadas, sin tocar
el caché original ni el toolchain global.

En Ajustes puedes iniciar Qwen bajo demanda y abrir las herramientas de la
ventana anterior. La interfaz no descarga un modelo. SUPER GRAFO se detecta
por la ruta cercana al repositorio o mediante BODDY_SG_BIN. Escuela web y
Decisión CPU lo necesitan; abrir Boddy y el chat básico no. La interfaz antigua
sigue disponible en window/Start-Boddy.ps1.

La composición visual tiene capas grafito y matices violeta, con paneles
opacos para mantener contraste. No depende de transparencias del escritorio.

Una vez compilada, el lanzador habitual boddy-window también la abre. Usa
cargo run -p boddy-window -- --legacy para forzar la ventana anterior,
o ejecútala directamente mediante Start-Boddy.ps1.


## Conversación

- **Boddy** (predeterminado): diálogo operativo por el motor local, con protocolo social bilingüe del host. Las órdenes de PC requieren confirmación explícita y siguen limitadas al catálogo.
- **Creativo**: modelo neuronal propio experimental; en este modo no hace falta escribir /crear. Admite español e inglés sencillos, no escritura general madura.
- **Memoria**: consulta de evidencia en SUPER GRAFO; no es un chatbot.
- **Qwen**: modelo local opcional, con historial acotado de su propio modo.

La conversación y el compositor tienen un ancho máximo de 760 píxeles,
las preguntas se alinean a la derecha y las respuestas indican el motor
que las emitió. Cambiar modo conserva la conversación visible sin enviar
el historial de otros modos a Qwen. No hay persistencia de chats todavía.
## Profesor remoto: Nemotron 3 Ultra

La pestaña Profesor es opcional. Usa el [endpoint NVIDIA NIM] para
nvidia/nemotron-3-ultra-550b-a55b. No sustituye a Qwen y no abre un
servidor público. Solo sale la pregunta que confirmas como pública, sin
archivos, historial, herramientas ni memoria de SUPER GRAFO. NVIDIA se
encarga de la inferencia; la RTX local no carga este modelo.

Genera una clave en [NVIDIA Build]. Abre Boddy, entra a **Profesor**, pega
solo la clave en el campo oculto y pulsa **Usar esta clave**. No la pegues
en chats, comandos, código ni capturas. La clave está disponible mientras
la ventana siga abierta; puedes quitarla sin cerrar la app. Aplicarla no
hace llamadas a NVIDIA.

Como alternativa, desde la raíz de Boddy usa el aviso oculto de PowerShell:

    $key = Read-Host 'Clave NVIDIA' -AsSecureString
    $env:NVIDIA_API_KEY = [Net.NetworkCredential]::new('', $key).Password
    Start-Process .\window\native\target\debug\boddy-native.exe
    Remove-Item Env:\NVIDIA_API_KEY

El proceso nuevo conserva su entorno. El cierre de la ventana lo descarta.
La clave no se escribe en el repositorio ni se imprime. La operación no se
activa sola, no reintenta errores ni incorpora una respuesta a la memoria.
El texto aparece como borrador sin verificar: revisa la documentación y las
pruebas antes de compartirlo o usarlo para enseñar a Boddy.

La CLI también permite consultar la configuración sin abrir la red:

    '{"action":"estado"}' | .\target\debug\boddy-cli.exe profesor

[NVIDIA NIM]: https://docs.api.nvidia.com/nim/reference/nvidia-nemotron-3-ultra-550b-a55b-infer
[endpoint NVIDIA NIM]: https://docs.api.nvidia.com/nim/reference/nvidia-nemotron-3-ultra-550b-a55b-infer
[NVIDIA Build]: https://build.nvidia.com/nvidia/nemotron-3-ultra-550b-a55b

## Compañero de escritorio

Desde la raíz, después de compilar la ventana nativa:

    pwsh -NoProfile -ExecutionPolicy Bypass -File tools/Open-Companion.ps1 -Shortcut

El comando abre una burbuja pequeña en la esquina inferior derecha y crea
un acceso directo Boddy Companion con icono propio en Escritorio.
Pulsar la burbuja abre un panel de conversación. El saludo usa SAPI de
Windows en un hilo separado, elige voz española instalada si existe y
no se conecta a una API externa. Las consultas de chat son decisiones
locales, no escritura generativa independiente; Studio permite elegir Qwen.
Escuchar lee la respuesta bajo petición. Pausar y Reanudar actúan sobre
Resident. Cerrar el icono o la ventana no detiene su aprendizaje.
No se añade el programa al arranque automático ni se modifica el volumen.

El indicador verifica el PID y la ruta del ejecutable, no solo la presencia
del archivo de bloqueo. El estado se consulta cada diez segundos.
Compañero v2: escribe "pc" seguido de una orden para obtener una propuesta
del alumno local. Confirmar o Cancelar son controles explícitos, no órdenes
que el modelo pueda pulsar. Consulta docs/CEREBRO-V5.md.
Compañero v3: puedes escribir en español normal sin prefijo. El modelo
clasifica intenciones; el host responde con personalidad local o consulta
fuentes oficiales. Las acciones del PC continúan requiriendo confirmación.
Ver docs/DIALOGO-V6.md.