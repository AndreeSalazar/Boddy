//! Explicit experiment: CPU-generated language from Boddy-owned weights.
//! Never invokes the teacher, never executes model output.
use serde_json::{json, Value};
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
const SCRIPT: &str = "python/boddy_lab/evaluation/own_language.py";
#[cfg(windows)]
const PYTHON: &str = "python/.venv/Scripts/python.exe";
#[cfg(not(windows))]
const PYTHON: &str = "python/.venv/bin/python";

fn tag(root: &Path) -> Result<&'static str, String> {
    for tag in ["v4", "v3", "v2", "v1"] {
        let p = format!("data/lab/boddy-own-language-{tag}/report.json");
        if root.join(&p).is_file() {
            for file in [
                "report.json",
                "model.safetensors",
                "tokenizer.json",
                "optimizer.safetensors",
            ] {
                let p = format!("data/lab/boddy-own-language-{tag}/{file}");
                boddy_reader::plain_path(root, Path::new(&p))?;
            }
            return Ok(tag);
        }
    }
    Err("Todavia no hay checkpoint propio".into())
}
pub fn run(root: &Path, q: &str) -> Result<Value, String> {
    if q.trim().is_empty() || q.len() > 1200 {
        return Err("Pregunta fuera de presupuesto".into());
    }
    let tag = tag(root)?;
    let (r, elapsed_ms) = local_worker(
        root,
        SCRIPT,
        &["--infer", "--tag", tag],
        json!({"question":q}),
    )?;
    if r["experimental"] != true || r["external_base"] != Value::Null || r["checkpoint"] != tag {
        return Err("Identidad de generador invalida".into());
    }
    let answer = r["content"].as_str().ok_or("sin texto")?;
    let msg = if answer.trim().is_empty() {
        "El modelo propio aun no produjo texto util.".into()
    } else {
        format!("{answer}\n\n[Experimental: pesos propios, sin Qwen. No verificado.]")
    };
    Ok(
        json!({"status":"reply","intent":"own_language","model":format!("boddy-own-language-{tag}"),"content":msg,"free_form_model_generation":true,"executed":false,"experimental":true,"external_base":null,"local_usage":{"prompt_tokens":r["prompt_tokens"],"completion_tokens":r["completion_tokens"]},"parameters":r["parameters"],"elapsed_ms":elapsed_ms}),
    )
}

pub(super) fn local_worker(
    root: &Path,
    script: &str,
    args: &[&str],
    payload: Value,
) -> Result<(Value, u128), String> {
    for p in [script, PYTHON] {
        boddy_reader::plain_path(root, Path::new(p))?;
    }
    let mut cmd = Command::new(root.join(PYTHON));
    cmd.args(["-I", "-B"])
        .arg(root.join(script))
        .args(args)
        .current_dir(root)
        .env("PYTHONUTF8", "1")
        .env("HF_HUB_OFFLINE", "1")
        .env("HF_HUB_DISABLE_TELEMETRY", "1")
        .env_remove("NVIDIA_API_KEY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    child
        .stdin
        .take()
        .ok_or("sin stdin")?
        .write_all(&serde_json::to_vec(&payload).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let start = Instant::now();
    while child.try_wait().map_err(|e| e.to_string())?.is_none() {
        if start.elapsed() > Duration::from_secs(20) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("El experimento no termino a tiempo".into());
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() || out.stdout.len() > 8192 {
        return Err("No se pudo cargar el modelo propio".into());
    }
    let r: Value = serde_json::from_slice(&out.stdout).map_err(|_| "Salida propia invalida")?;

    Ok((r, start.elapsed().as_millis()))
}
