# Boddy nativo (Windows)

La ventana nueva está escrita en Rust con GPUI Kit. No usa WinForms ni
WebView. Su espacio incluye Conversar, Decisión CPU, Escuela web y Ajustes.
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
