use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

const OUTPUT_LIMIT: usize = 64 * 1024;
const TIME_LIMIT: Duration = Duration::from_secs(30);

fn read_bounded(reader: impl Read) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader
        .take(OUTPUT_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > OUTPUT_LIMIT {
        return Err(io::Error::other("SUPER GRAFO superó 64 KiB de salida"));
    }
    Ok(bytes)
}

fn poll(
    receiver: &Receiver<io::Result<Vec<u8>>>,
    target: &mut Option<Vec<u8>>,
) -> Result<(), String> {
    if target.is_some() {
        return Ok(());
    }
    match receiver.try_recv() {
        Ok(result) => *target = Some(result.map_err(|e| e.to_string())?),
        Err(TryRecvError::Empty) => {}
        Err(TryRecvError::Disconnected) => {
            return Err("Se interrumpió el lector de SUPER GRAFO".into())
        }
    }
    Ok(())
}

pub fn query(root: &Path, name: &str) -> Result<Vec<u8>, String> {
    if !matches!(name, "resumen" | "fallos" | "ciclos") {
        return Err("Consulta permitida: resumen, fallos o ciclos".into());
    }
    invoke(root, name, None)
}

pub fn search(root: &Path, text: &str) -> Result<Vec<u8>, String> {
    if text.trim().is_empty() || text.chars().count() > 64 || text.chars().any(char::is_control) {
        return Err("Busqueda de grafo invalida".into());
    }
    let args = serde_json::json!({"texto":text,"limite":16}).to_string();
    invoke(root, "buscar", Some(&args))
}

/// Solo estas consultas aportan pistas, no conceden permisos al modelo.
pub fn source_hints(root: &Path, name: &str, path: &str) -> Result<Vec<u8>, String> {
    if !matches!(name, "contexto" | "simbolos") {
        return Err("Consulta de fuente permitida: contexto o simbolos".into());
    }
    if path.is_empty()
        || path.len() > 240
        || path.contains(['\\', ':'])
        || path.chars().any(char::is_control)
        || path.split('/').any(|p| p.is_empty() || p.starts_with('.'))
    {
        return Err("Ruta de fuente no permitida".into());
    }
    let args = serde_json::json!({"ruta":path,"limite":8}).to_string();
    invoke(root, name, Some(&args))
}

/// Consulta acotada para repositorios autorizados por el usuario, sin diario ni caché local.
pub fn inspect_repo(root: &Path, name: &str, value: &str) -> Result<serde_json::Value, String> {
    if value.is_empty() || value.len() > 180 || value.chars().any(char::is_control) {
        return Err("Argumento de consulta no permitido".into());
    }
    let args = match name {
        "buscar" | "neuronal" => serde_json::json!({"texto":value,"limite":12}),
        "simbolos" | "contexto" => {
            if value.contains(['\\', ':'])
                || value.split('/').any(|p| p.is_empty() || p.starts_with('.'))
            {
                return Err("Ruta relativa no permitida".into());
            }
            serde_json::json!({"ruta":value, "limite":8})
        }
        _ => return Err("Consulta externa no permitida".into()),
    };
    let data = run(root, name, Some(&args.to_string()), true)?;
    serde_json::from_slice(&data).map_err(|e| e.to_string())
}

fn invoke(root: &Path, name: &str, args: Option<&str>) -> Result<Vec<u8>, String> {
    run(root, name, args, false)
}

fn binary() -> Result<std::path::PathBuf, String> {
    let binary = match std::env::var_os("BODDY_SG_BIN") {
        Some(path) => path.into(),
        None => Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .ok_or("No se encontró la raíz de Boddy")?
            .parent()
            .ok_or("Boddy no tiene carpeta padre")?
            .join("SUPER GRAFO/ultra-carpetas/target/release/ultra-carpetas.exe"),
    };
    if !binary.is_file() {
        return Err(
            "No se encontró SUPER GRAFO. Define BODDY_SG_BIN con la ruta del ejecutable".into(),
        );
    }
    Ok(binary)
}

fn run(root: &Path, name: &str, args: Option<&str>, externo: bool) -> Result<Vec<u8>, String> {
    let mut command = Command::new(binary()?);
    command.arg("--consulta").arg(name).arg(root);
    if externo {
        command
            .env("SUPER_GRAFO_SIN_MEMORIA", "1")
            .env("ULTRA_SIN_CACHE", "1");
    } else if matches!(name, "contexto" | "simbolos") {
        command.env("SUPER_GRAFO_SIN_MEMORIA", "1");
    }
    if let Some(args) = args {
        command.arg(args);
    }
    read_command(command, root)
}

/// Inspección local sobre una ruta ya autorizada por el host.
pub fn model_summary(root: &Path, path: &Path) -> Result<serde_json::Value, String> {
    let mut command = Command::new(binary()?);
    command.arg("--gguf-resumen").arg(path);
    serde_json::from_slice(&read_command(command, root)?).map_err(|e| e.to_string())
}

/// El host elige el modo. No hay herramienta del modelo que pueda escribir aquí.
pub fn web_rust(root: &Path, request: &serde_json::Value) -> Result<serde_json::Value, String> {
    let args = request.to_string();
    if args.len() > 4096 {
        return Err("Solicitud web demasiado grande".into());
    }
    let mut command = Command::new(binary()?);
    command.arg("--web-rust").arg(root).arg(args);
    serde_json::from_slice(&read_command(command, root)?).map_err(|e| e.to_string())
}

/// Local CPython catalog, fixed executable and bounded read-only query.
pub fn python_library(root: &Path, query: &str) -> Result<serde_json::Value, String> {
    if query.trim().is_empty() || query.len() > 180 || query.chars().any(char::is_control) {
        return Err("Consulta Python fuera del presupuesto".into());
    }
    let mut command = Command::new(binary()?);
    command.arg("--python-biblioteca").arg(query);
    serde_json::from_slice(&read_command(command, root)?).map_err(|e| e.to_string())
}
pub fn python_semantic(root: &Path, query: &str) -> Result<serde_json::Value, String> {
    if query.trim().is_empty() || query.len() > 180 || query.chars().any(char::is_control) {
        return Err("Consulta Python fuera del presupuesto".into());
    }
    let mut command = Command::new(binary()?);
    command.arg("--python-semantica").arg(query);
    serde_json::from_slice(&read_command(command, root)?).map_err(|e| e.to_string())
}
pub fn knowledge(
    root: &Path,
    save: bool,
    request: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    let args = request.to_string();
    if args.len() > 8192 {
        return Err("Solicitud de conocimiento demasiado grande".into());
    }
    let mut command = Command::new(binary()?);
    command
        .arg(if save {
            "--guardar-conocimiento"
        } else {
            "--conocimiento"
        })
        .arg(root)
        .arg(args);
    serde_json::from_slice(&read_command(command, root)?).map_err(|e| e.to_string())
}

/// Solo puede proponer: aprobar o descartar queda en la interfaz local de SUPER GRAFO.
pub fn review_findings(
    root: &Path,
    request: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    let args = request.to_string();
    if request["action"] != "proponer" || args.len() > 4096 {
        return Err("Boddy solo envía una propuesta acotada".into());
    }
    let mut command = Command::new(binary()?);
    command.arg("--hallazgos").arg(root).arg(args);
    serde_json::from_slice(&read_command(command, root)?).map_err(|e| e.to_string())
}

pub fn story_scene(root: &Path, request: &serde_json::Value) -> Result<serde_json::Value, String> {
    let bytes = serde_json::to_vec(request).map_err(|e| e.to_string())?;
    if bytes.len() > 16 * 1024 {
        return Err("Guion: solicitud supera 16 KiB.".into());
    }
    let mut command = Command::new(binary()?);
    command.arg("--guion");
    let out = read_command_input(command, root, TIME_LIMIT, Some(bytes))?;
    serde_json::from_slice(&out).map_err(|e| e.to_string())
}

pub fn pulse(root: &Path, request: &serde_json::Value) -> Result<(), String> {
    let args = request.to_string();
    if args.len() > 1024 {
        return Err("Pulso demasiado grande".into());
    }
    let mut command = Command::new(binary()?);
    command.arg("--pulso-boddy").arg(root).arg(args);
    read_command_with_timeout(command, root, Duration::from_millis(700)).map(|_| ())
}

fn read_command(command: Command, root: &Path) -> Result<Vec<u8>, String> {
    read_command_with_timeout(command, root, TIME_LIMIT)
}

fn read_command_with_timeout(
    command: Command,
    root: &Path,
    max: Duration,
) -> Result<Vec<u8>, String> {
    read_command_input(command, root, max, None)
}

fn read_command_input(
    mut command: Command,
    root: &Path,
    max: Duration,
    input: Option<Vec<u8>>,
) -> Result<Vec<u8>, String> {
    let mut child = command
        .current_dir(root)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("No se pudo iniciar SUPER GRAFO: {e}"))?;
    let result = (|| {
        let stdout = child.stdout.take().ok_or("Sin stdout de SUPER GRAFO")?;
        let stderr = child.stderr.take().ok_or("Sin stderr de SUPER GRAFO")?;
        let writer = if let Some(bytes) = input {
            let mut stdin = child.stdin.take().ok_or("Sin stdin de SUPER GRAFO")?;
            Some(std::thread::spawn(move || stdin.write_all(&bytes)))
        } else {
            None
        };
        let (out_tx, out_rx) = mpsc::channel();
        let (err_tx, err_rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = out_tx.send(read_bounded(stdout));
        });
        std::thread::spawn(move || {
            let _ = err_tx.send(read_bounded(stderr));
        });
        let started = Instant::now();
        let (mut out, mut err, mut status) = (None, None, None);
        loop {
            poll(&out_rx, &mut out)?;
            poll(&err_rx, &mut err)?;
            if status.is_none() {
                status = child.try_wait().map_err(|e| e.to_string())?;
            }
            if let (Some(status), Some(out), Some(err)) = (&status, &out, &err) {
                if !status.success() {
                    return Err(format!(
                        "SUPER GRAFO terminó con {status}: {}",
                        String::from_utf8_lossy(err)
                    ));
                }
                if let Some(writer) = writer {
                    writer
                        .join()
                        .map_err(|_| "Falló la entrada de SUPER GRAFO")?
                        .map_err(|err| err.to_string())?;
                }
                return Ok(out.clone());
            }
            if started.elapsed() >= max {
                return Err(format!("SUPER GRAFO excedió {} ms", max.as_millis()));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unapproved_queries_are_rejected_before_launching_any_process() {
        for name in ["guardar", "gcc_diagnosticos", "nota", "resumen; calc.exe"] {
            assert!(query(Path::new("."), name)
                .unwrap_err()
                .starts_with("Consulta permitida"));
        }
    }

    #[test]
    fn source_hints_only_accept_expected_tools_and_relative_paths() {
        assert!(source_hints(Path::new("."), "recordar", "README.md")
            .unwrap_err()
            .starts_with("Consulta"));
        for path in [
            "../README.md",
            "/README.md",
            "C:/Boddy/README.md",
            "docs/.secreto/x.md",
        ] {
            assert!(source_hints(Path::new("."), "simbolos", path)
                .unwrap_err()
                .starts_with("Ruta"));
        }
    }

    #[test]
    fn output_limit_is_exact_and_excess_is_rejected() {
        assert_eq!(read_bounded(&b"ok"[..]).unwrap(), b"ok");
        assert_eq!(
            read_bounded(&vec![0; OUTPUT_LIMIT][..]).unwrap().len(),
            OUTPUT_LIMIT
        );
        assert!(read_bounded(&vec![0; OUTPUT_LIMIT + 1][..]).is_err());
    }
}
