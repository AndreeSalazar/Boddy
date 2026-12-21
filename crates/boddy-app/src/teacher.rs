//! Profesor remoto, optativo: no recibe historial, archivos ni herramientas.
use serde_json::{json, Value};
use std::{
    env,
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
};
const MODEL: &str = "nvidia/nemotron-3-ultra-550b-a55b";
const URL: &str = "https://integrate.api.nvidia.com/v1/chat/completions";
const KEY_ENV: &str = "NVIDIA_API_KEY";
const CAP: usize = 128 * 1024;
const LESSON: &str = "Eres profesor externo de Rust para Boddy. Responde en español y brevemente. Incluye explicación, un ejercicio pequeño y pruebas esperadas. Distingue hechos de propuestas y no inventes fuentes. No pidas credenciales ni acceso al equipo. Tu texto será una propuesta para revisión, no una orden.";

fn executable() -> Result<PathBuf, String> {
    #[cfg(windows)]
    let path = env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .map(|p| p.join("System32/curl.exe"))
        .ok_or("No se encontró la carpeta de sistema de Windows.")?;
    #[cfg(not(windows))]
    let path = PathBuf::from("/usr/bin/curl");
    if path.is_file() {
        Ok(path)
    } else {
        Err("Falta curl del sistema para HTTPS.".into())
    }
}
fn valid_key(key: &str) -> bool {
    (12..=256).contains(&key.len())
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}
fn question(r: &Value) -> Result<&str, String> {
    let fields = r.as_object().ok_or("Se requiere un objeto de profesor.")?;
    if fields
        .keys()
        .any(|k| !matches!(k.as_str(), "action" | "pregunta" | "publico"))
    {
        return Err("El profesor solo recibe una pregunta pública, sin historial, archivos ni campos extra.".into());
    }
    if r["publico"] != true {
        return Err("Confirma que la pregunta es pública antes de enviarla a NVIDIA.".into());
    }
    let q = r["pregunta"]
        .as_str()
        .map(str::trim)
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 1600
                && !s
                    .chars()
                    .any(|c| c.is_control() && !matches!(c, '\n' | '\t' | '\r'))
        })
        .ok_or("Escribe una pregunta pública de hasta 1600 bytes.")?;
    if ["-----BEGIN", "nvapi-", "sk-proj-", "ghp_", "github_pat_"]
        .iter()
        .any(|pattern| q.contains(pattern))
    {
        return Err("La pregunta parece contener una credencial. No se enviará.".into());
    }
    Ok(q)
}
fn body(q: &str) -> Value {
    json!({"model":MODEL,"messages":[{"role":"system","content":LESSON},{"role":"user","content":q}],
        "stream":false,"temperature":0.2,"reasoning_effort":"none",
        "chat_template_kwargs":{"enable_thinking":false},"max_tokens":768})
}
// Credencial y solicitud por stdin de curl, no por argumentos ni archivos.
fn config(secret: &str, request: &Value) -> String {
    let escape = |v: &str| v.replace('\\', "\\\\").replace('"', "\\\"");
    format!("header = \"Authorization: Bearer {}\"\nheader = \"Content-Type: application/json\"\nheader = \"Accept: application/json\"\ndata = \"{}\"\n",
        escape(secret),escape(&request.to_string()))
}
fn response(data: &[u8]) -> Result<Value, String> {
    if data.len() < 5 || data.len() > CAP + 5 {
        return Err("Respuesta de NVIDIA fuera de límite.".into());
    }
    let (document, status) = data.split_at(data.len() - 5);
    match status {
        b"\n200\n" => {}
        b"\n401\n" | b"\n403\n" => {
            return Err("NVIDIA rechazó la clave o el acceso al modelo.".into())
        }
        b"\n429\n" => return Err("NVIDIA limitó esta consulta. Revisa la cuota.".into()),
        b"\n202\n" => {
            return Err(
                "La solicitud está pendiente; Boddy no hará más llamadas automáticamente.".into(),
            )
        }
        b"\n422\n" | b"\n400\n" => {
            return Err("NVIDIA no aceptó la solicitud para este modelo.".into())
        }
        _ => return Err("NVIDIA no entregó una respuesta válida.".into()),
    }
    let wire: Value =
        serde_json::from_slice(document).map_err(|_| "NVIDIA devolvió JSON inesperado.")?;
    if wire["model"].as_str().is_some_and(|m| m != MODEL) {
        return Err("El proveedor indicó un modelo distinto al profesor solicitado.".into());
    }
    let choice = &wire["choices"][0];
    let text = choice["message"]["content"]
        .as_str()
        .map(str::trim)
        .filter(|x| !x.is_empty() && x.len() <= 12_000)
        .ok_or("El profesor no devolvió una lección utilizable.")?;
    Ok(
        json!({"estado":"borrador_sin_verificar","model":MODEL,"content":text,
        "finish_reason":choice["finish_reason"].as_str().unwrap_or("desconocido"),
        "usage":{"prompt_tokens":wire["usage"]["prompt_tokens"].as_u64(),
            "completion_tokens":wire["usage"]["completion_tokens"].as_u64()},
        "memoria_modificada":false,"entrenamiento":false}),
    )
}
fn call(key: &str, request: &Value) -> Result<Value, String> {
    let mut command = Command::new(executable()?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command
        .args([
            "-q",
            "--proto",
            "=https",
            "--noproxy",
            "*",
            "--silent",
            "--connect-timeout",
            "6",
            "--max-time",
            "40",
            "--max-filesize",
            "131072",
            "--write-out",
            "\n%{http_code}\n",
            "--config",
            "-",
            "--",
            URL,
        ])
        .env_remove(KEY_ENV)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "No se pudo iniciar la conexión HTTPS a NVIDIA.")?;
    let Some(mut stdin) = child.stdin.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("No se pudo preparar la solicitud.".into());
    };
    let sent = stdin.write_all(config(key, request).as_bytes());
    drop(stdin);
    if sent.is_err() {
        let _ = child.kill();
        let _ = child.wait();
        return Err("La solicitud a NVIDIA se interrumpió.".into());
    }
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("No se recibió salida del transporte.".into());
    };
    let mut data = Vec::new();
    if stdout
        .take((CAP + 6) as u64)
        .read_to_end(&mut data)
        .is_err()
        || data.len() > CAP + 5
    {
        let _ = child.kill();
        let _ = child.wait();
        return Err("NVIDIA superó el límite de respuesta.".into());
    }
    if !child
        .wait()
        .map_err(|_| "No se pudo comprobar la conexión con NVIDIA.")?
        .success()
    {
        return Err("No se pudo conectar con NVIDIA o se agotó el tiempo de espera.".into());
    }
    response(&data)
}
fn route(
    r: &Value,
    key: Option<&str>,
    send: impl FnOnce(&str, &Value) -> Result<Value, String>,
) -> Result<Value, String> {
    match r["action"].as_str() {
        Some("estado") => Ok(json!({"provider":"NVIDIA","model":MODEL,
            "clave_configurada":key.is_some_and(valid_key),"endpoint":URL,"solo_pregunta_publica":true})),
        Some("consultar") => {
            let q = question(r)?;
            let key = key.filter(|k| valid_key(k)).ok_or(
                "Configura NVIDIA_API_KEY en el entorno de Boddy. No pegues la clave en el chat.",
            )?;
            if q.contains(key) {
                return Err("La pregunta contiene tu clave; no se enviará.".into());
            }
            send(key, &body(q))
        }
        _ => Err("Usa action estado o consultar para el profesor.".into()),
    }
}
pub fn run(r: &Value) -> Result<Value, String> {
    let key = env::var(KEY_ENV).ok();
    route(r, key.as_deref(), call)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn modo_externo_explicito_sin_archivos_ni_memoria() {
        let never =
            |_: &str, _: &Value| -> Result<Value, String> { panic!("No debe abrir la red") };
        let fake = "nvapi-mock_test_123";
        assert_eq!(
            route(&json!({"action":"estado"}), None, never).unwrap()["clave_configurada"],
            false
        );
        for r in [
            json!({"action":"consultar","pregunta":"Rust"}),
            json!({"action":"consultar","pregunta":"Rust","publico":true,"archivo":"README.md"}),
            json!({"action":"consultar","pregunta":"nvapi-no_debe_salir","publico":true}),
        ] {
            assert!(route(&r, Some(fake), never).is_err());
        }
        let data=route(&json!({"action":"consultar","pregunta":"Explica fn.\nAgrega un ejemplo.","publico":true}),Some(fake),|k,r|{
            assert_eq!(k,fake);
            assert_eq!(r["model"], MODEL);
            assert_eq!(r["messages"].as_array().unwrap().len(),2);
            assert_eq!(r["max_tokens"],768);
            assert!(r["tools"].is_null());
            assert_eq!(config(k,r).lines().count(),4);
            assert!(!r.to_string().contains(k));
            response(b"{\"choices\":[{\"message\":{\"content\":\"Leccion propuesta.\",\"reasoning_content\":\"No mostrar\"},\"finish_reason\":\"stop\"}]}\n200\n")
        }).unwrap();
        assert_eq!(data["memoria_modificada"], false);
        assert!(!data.to_string().contains("No mostrar"));
        assert!(response(b"error\n429\n").unwrap_err().contains("cuota"));
    }
}
