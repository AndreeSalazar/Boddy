# Boddy Resident

Proceso local de Rust, iniciado por el dueño (no servicio de Windows ni
programa que eleva privilegios). Permanece en segundo plano hasta detenerlo,
cerrar sesión o apagar Windows. No se agregó al inicio automático.

```powershell
cargo build -p boddy-cli --locked --offline
pwsh -NoProfile -ExecutionPolicy Bypass -File tools/Resident.ps1 -Accion iniciar -Web -Cuda
pwsh -NoProfile -ExecutionPolicy Bypass -File tools/Resident.ps1 -Accion estado
pwsh -NoProfile -ExecutionPolicy Bypass -File tools/Resident.ps1 -Accion pausa
pwsh -NoProfile -ExecutionPolicy Bypass -File tools/Resident.ps1 -Accion reanudar
pwsh -NoProfile -ExecutionPolicy Bypass -File tools/Resident.ps1 -Accion detener
```

El ciclo predeterminado es cada 900 segundos, mínimo 60. El comando de
estado muestra bloqueo, PID comprobado por el lanzador, controles y último
evento. Pausa/detención cooperativas: si hay una acción en curso termina
antes de entrar en pausa. Nunca cierra Blender/juegos ni el profesor.
Si queda un bloqueo después de un fallo, no se rompe automáticamente ni
se inicia un segundo proceso.

## Qué estudia ahora

Cada ciclo hace como máximo una acción de aprendizaje. Comprueba RAM libre,
carga CPU, procesos Blender/PlusD y conocidos, y uso de la GPU cuando se
puede medir. Si faltan recursos, aplaza. El estado registra una muestra,
no garantiza que otra aplicación no pueda iniciarse durante una acción.

1. Consulta en SUPER GRAFO si falta una regla operativa i32 o cambió su
   revisión; solo entonces estudia o verifica transferencia. Un intento
   se registra antes de ejecutarlo, incluso si falla, y no se repite sin
   una revisión nueva. Una fuente obsoleta exige revisión.
2. Si se habilita CUDA y hay un corpus de destilación verificado sin alumno
   aprobado con la misma huella, entrena 50 épocas (CPU de referencia).
   Exige GPU libre, no llama al maestro, no activa un nuevo modelo de producción.
   Los intentos fallidos quedan registrados; no repite el mismo corpus.
3. Con CUDA y recursos libres, Resident prepara hasta tres rondas de autocorrección de desarrollo. Cada fallo genera un ejemplo nuevo respaldado por el corpus verificado; el entrenamiento sucede en el siguiente ciclo. No se contamina el examen final ni se activa un modelo nuevo.
4. La escuela v2 Rust/Python deja datasets nuevos de 32 posiciones en la misma cola CUDA; el profesor no se inicia solo. Si se habilita Web, actualiza una fuente oficial faltante por ciclo;
   cuando están las 15, rota una comprobación semanal y retrocede seis
   horas ante un fallo de red. Solo envía identificadores fijos, sin archivos
   privados ni enlaces seguidos de las páginas.
5. Si no hay novedades, espera. No gasta tokens ni GPU por repetir lo ya
   verificado. El catálogo aún es estrecho: no aprende cualquier profesión
   ni navega Internet libremente. Ampliarlo requiere nuevas tareas verificables.

El diario `runtime/resident/journal.jsonl` (ignorado por Git) guarda estado de
aprendizaje, resultados y fecha. Tiene un archivo anterior rotado a 512 KiB;
no crece sin límite. El bloqueo excluye dos residentes y se recupera al salir
normalmente. Respeta la pausa entre reinicios. No hay acceso libre al ratón,
teclado, shell, credenciales ni autoedición de código. No es un sandbox.
