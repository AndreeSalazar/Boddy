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

/// Route only an explicit question about the output of a supplied Python block.
/// Never treat a request to generate, edit, or execute code as a trace request.
pub fn extract(question: &str) -> Option<&str> {
    let asks_output = |head: &str| {
        let h = head.to_lowercase();
        [
            "que imprime",
            "qué imprime",
            "cual es la salida",
            "cuál es la salida",
            "what prints",
            "what is the output",
            "predice la salida",
            "predict the output",
        ]
        .iter()
        .any(|p| h.contains(p))
            || h.contains("what does") && (h.contains("print") || h.contains("output"))
    };
    let ticks = char::from(96).to_string().repeat(3);
    let fence = format!("{ticks}python");
    if let Some(index) = question.find(&fence) {
        if !asks_output(&question[..index]) {
            return None;
        }
        let rest = &question[index + fence.len()..];
        let rest = rest
            .strip_prefix("\r\n")
            .or_else(|| rest.strip_prefix('\n'))?;
        let end = rest.find(&ticks)?;
        let suffix = rest[end + 3..].trim();
        if !suffix.is_empty() && suffix != "?" {
            return None;
        }
        return Some(rest[..end].trim());
    }
    let (head, code) = question.split_once('\n')?;
    if asks_output(head) && head.to_lowercase().contains("python") {
        Some(code.trim())
    } else {
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_output_questions_enter_trace() {
        let q = format!(
            "¿Qué imprime en Python?\n{}python\nprint(2+2)\n{}",
            char::from(96).to_string().repeat(3),
            char::from(96).to_string().repeat(3)
        );
        assert_eq!(extract(&q), Some("print(2+2)"));
        assert!(extract("crea codigo python\nprint(2+2)").is_none());
        assert!(extract("qué imprime este programa rust\nfn main() {}").is_none());
    }
}
