use serde_json::Value;
use std::{
    env, fs,
    io::{Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const HIDDEN: u32 = 0x0800_0000;
const LIMIT: usize = 128 * 1024;

#[derive(Clone)]
pub struct Services {
    pub root: PathBuf,
    pub cli: PathBuf,
}
impl Services {
    pub fn discover() -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .unwrap()
            .to_path_buf();
        let root = env::var_os("BODDY_PROJECT_ROOT")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or(root);
        let cli = env::var_os("BODDY_CLI_BIN")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| root.join("target/debug/boddy-cli.exe"));
        Self { root, cli }
    }
    pub fn graph_present(&self) -> bool {
        env::var_os("BODDY_SG_BIN")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                self.root
                    .parent()
                    .unwrap_or(&self.root)
                    .join("SUPER GRAFO/ultra-carpetas/target/release/ultra-carpetas.exe")
            })
            .is_file()
    }
    pub fn call(&self, command: &'static str, payload: &Value) -> Result<Value, String> {
        self.call_with_key(command, payload, None)
    }
    pub fn call_teacher(&self, payload: &Value, key: Option<&str>) -> Result<Value, String> {
        self.call_with_key("profesor", payload, key)
    }
    fn call_with_key(
        &self,
        command: &'static str,
        payload: &Value,
        key: Option<&str>,
    ) -> Result<Value, String> {
        if !matches!(
            command,
            "chat"
                | "decision"
                | "web-rust"
                | "profesor"
                | "resident-status"
                | "resident-pause"
                | "resident-resume"
                | "cerebro-pc"
                | "dialogo"
        ) {
            return Err("La interfaz no permite ese comando.".into());
        }
        if !self.cli.is_file() {
            return Err("Falta Boddy CLI. Compila boddy-cli en el proyecto.".into());
        }
        let resident = match command {
            "resident-status" => Some("--estado"),
            "resident-pause" => Some("--pausa"),
            "resident-resume" => Some("--reanudar"),
            _ => None,
        };
        let bytes = if resident.is_some() {
            Vec::new()
        } else {
            serde_json::to_vec(payload).map_err(|e| e.to_string())?
        };
        if bytes.len() > 32 * 1024 {
            return Err("Consulta demasiado extensa. Abre una conversación nueva.".into());
        }
        let mut process = Command::new(&self.cli);
        if command != "profesor" {
            process.env_remove("NVIDIA_API_KEY");
        } else if let Some(key) = key {
            process.env("NVIDIA_API_KEY", key);
        }
        if let Some(flag) = resident {
            process.args(["resident", flag]);
        } else {
            process.arg(command);
        }
        let mut child = process
            .current_dir(&self.root)
            .creation_flags(HIDDEN)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        let (Some(mut stdin), Some(stdout), Some(stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            let _ = child.kill();
            let _ = child.wait();
            return Err("No se pudo conectar con Boddy.".into());
        };
        let out = thread::spawn(move || bounded(stdout));
        let err = thread::spawn(move || bounded(stderr));
        let writer = thread::spawn(move || stdin.write_all(&bytes));
        let started = Instant::now();
        let limit = Duration::from_secs(match command {
            "chat" => 120,
            "profesor" => 46,
            _ => 26,
        });
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if started.elapsed() < limit => thread::sleep(Duration::from_millis(30)),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("La operación no terminó a tiempo.".into());
                }
            }
        };
        let output = out.join().map_err(|_| "Falló la lectura de Boddy.")??;
        let errors = err
            .join()
            .map_err(|_| "Falló la lectura de diagnóstico.")??;
        if !status.success() {
            let msg = String::from_utf8_lossy(&errors);
            return Err(if msg.trim().is_empty() {
                "Boddy no pudo completar la consulta.".to_string()
            } else {
                msg.trim().chars().take(380).collect()
            });
        }
        writer
            .join()
            .map_err(|_| "Falló el envío a Boddy.")?
            .map_err(|e| e.to_string())?;
        serde_json::from_slice(&output)
            .map_err(|_| "Boddy devolvió una respuesta no reconocida.".into())
    }
    pub fn open_legacy(&self) -> Result<(), String> {
        let system = env::var_os("SystemRoot")
            .map(PathBuf::from)
            .ok_or("No se encontró Windows.")?;
        let script = self.root.join("window/Start-Boddy.ps1");
        if !script.is_file() {
            return Err("No se encontró la interfaz anterior.".into());
        }
        Command::new(system.join("System32/WindowsPowerShell/v1.0/powershell.exe"))
            .args(["-NoProfile", "-STA", "-File"])
            .arg(script)
            .current_dir(&self.root)
            .creation_flags(HIDDEN)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn start_engine(&self) -> Result<(), String> {
        let system = env::var_os("SystemRoot")
            .map(PathBuf::from)
            .ok_or("No se encontró Windows.")?;
        let script = self.root.join("tools/Start-Model.ps1");
        if !script.is_file() {
            return Err("No se encontró el inicio del motor local.".into());
        }
        let out = Command::new(system.join("System32/WindowsPowerShell/v1.0/powershell.exe"))
            .args(["-NoProfile", "-NonInteractive", "-File"])
            .arg(script)
            .creation_flags(HIDDEN)
            .current_dir(&self.root)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(
                "No se pudo iniciar Qwen. Verifica el modelo local o usa la ventana anterior."
                    .into(),
            );
        }
        Ok(())
    }
    pub fn retry_dependency(&mut self) {
        *self = Self::discover();
    }
}
fn bounded(stream: impl Read) -> Result<Vec<u8>, String> {
    let mut ret = Vec::new();
    stream
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut ret)
        .map_err(|e| e.to_string())?;
    if ret.len() > LIMIT {
        return Err("La respuesta del host supera el límite de la interfaz.".into());
    }
    Ok(ret)
}
pub fn append_log(event: &str) {
    if let Some(path) = env::var_os("BODDY_NATIVE_SMOKE_LOG")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "{event}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_se_permiten_operaciones_del_host_y_se_acota_su_salida() {
        let host = Services {
            root: PathBuf::from("no-se-usa"),
            cli: PathBuf::from("no-se-ejecuta"),
        };
        assert!(
            host.call("powershell", &serde_json::json!({}))
                .unwrap_err()
                .contains("no permite")
        );
        assert_eq!(bounded(&b"respuesta"[..]).unwrap(), b"respuesta");
        assert!(bounded(std::io::repeat(b'x')).is_err());
    }
}
