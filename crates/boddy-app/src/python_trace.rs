//! Host adapter to the pinned restricted AST interpreter, not arbitrary Python execution.
use serde_json::{json, Value};
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};
const SCRIPT: &str = "python/boddy_lab/verification/python_trace.py";
#[cfg(windows)]
const PYTHON: &str = "python/.venv/Scripts/python.exe";
#[cfg(not(windows))]
const PYTHON: &str = "python/.venv/bin/python";
pub fn run(root: &Path, source: &str) -> Result<Value, String> {
    if source.is_empty() || source.len() > 4096 {
        return Err("Fuente vacia o mayor que 4096 bytes".into());
    }
    boddy_reader::plain_path(root, Path::new(SCRIPT))?;
    boddy_reader::plain_path(root, Path::new(PYTHON))?;
    let mut cmd = Command::new(root.join(PYTHON));
    cmd.arg("-I")
        .arg("-B")
        .arg(root.join(SCRIPT))
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Interprete restringido no disponible: {e}"))?;
    let bytes = serde_json::to_vec(&json!({"source":source})).map_err(|e| e.to_string())?;
    child
        .stdin
        .take()
        .ok_or("sin stdin")?
        .write_all(&bytes)
        .map_err(|e| e.to_string())?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() || out.stdout.len() > 8192 {
        return Err("No se pudo verificar el fragmento con el interprete".into());
    }
    let report: Value = serde_json::from_slice(&out.stdout).map_err(|_| "verificacion invalida")?;
    let (content,checked)=match report["status"].as_str(){
        Some("verified_subset")=>{
            let value=report["output"].as_str().ok_or("sin salida")?;
            (format!("Resultado comprobado con el intérprete restringido:\n{value}"),true)
        }
        Some("unsupported")=>(format!("Este fragmento usa una construcción fuera de mi subconjunto verificado ({}). No lo ejecutaré ni inventaré el resultado.",report["reason"].as_str().unwrap_or("no soportada")),false),
        _=>return Err("estado de verificacion invalido".into())
    };
    Ok(
        json!({"status":"reply","content":content,"model":"boddy-python-trace-host-v1","intent":"python_trace","executed":false,
        "native_python_code_execution":false,"verified_subset":checked,"free_form_model_generation":false,
        "local_usage":{"prompt_tokens":0,"completion_tokens":0},"trace":report}),
    )
}
