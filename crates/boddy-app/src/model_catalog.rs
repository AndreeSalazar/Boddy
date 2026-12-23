//! Model inventory and routing. No filenames or endpoints are chosen by the model.
use serde_json::{json, Value};
use std::{collections::BTreeMap, io::Read, path::Path};
const DEFAULT_ID: &str = "qwen2.5-coder-7b";
const DEFAULT_FILE: &str = "qwen2.5-coder-7b-instruct-q4_k_m.gguf";
const DEFAULT_LOCK: &str = include_str!("../../../models.lock.json");

fn id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 48
        && s.as_bytes()[0].is_ascii_lowercase()
        && s.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'_')
        })
}
fn filename(s: &str) -> bool {
    !s.starts_with('.')
        && s.len() <= 128
        && s.to_ascii_lowercase().ends_with(".gguf")
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn registrations(root: &Path) -> Result<BTreeMap<String, (String, u64)>, String> {
    let lock: Value = serde_json::from_str(DEFAULT_LOCK).map_err(|e| e.to_string())?;
    let mut out = BTreeMap::from([(
        DEFAULT_FILE.to_string(),
        (
            DEFAULT_ID.to_string(),
            lock["model_size"]
                .as_u64()
                .ok_or("Falta el tamaño fijado")?,
        ),
    )]);
    let file = root.join("models/registered.json");
    if !file.exists() {
        return Ok(out);
    }
    boddy_reader::plain_path(root, Path::new("models/registered.json"))?;
    let mut text = String::new();
    std::fs::File::open(file)
        .map_err(|e| e.to_string())?
        .take(32769)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    if text.len() > 32768 {
        return Err("Registro de modelos demasiado grande".into());
    }
    let reg: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let entries = reg["models"]
        .as_array()
        .filter(|x| x.len() <= 12 && reg["schema"] == 1)
        .ok_or("Registro de modelos inválido")?;
    for row in entries {
        let id = row["id"]
            .as_str()
            .filter(|s| id(s) && *s != DEFAULT_ID)
            .ok_or("Identificador de modelo inválido")?;
        let file = row["file"]
            .as_str()
            .filter(|s| filename(s))
            .ok_or("Nombre GGUF no permitido")?;
        let size = row["bytes"]
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or("Falta el tamaño esperado del GGUF")?;
        if !row["sha256"]
            .as_str()
            .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err("Falta la huella SHA-256 esperada".into());
        }
        if out.contains_key(&file.to_ascii_lowercase()) || out.values().any(|(key, _)| key == id) {
            return Err("Modelo duplicado".into());
        }
        out.insert(file.to_ascii_lowercase(), (id.to_string(), size));
    }
    Ok(out)
}

fn listing(root: &Path) -> Result<Value, String> {
    let reg = registrations(root)?;
    let lab = boddy_lab::model_command(root, &json!({"action":"list"}))?;
    let tiny:Vec<_>=lab["models"].as_array().into_iter().flatten().take(20).map(|x|json!({
        "id":x["id"],"backend":"tiny-rust-cpu","tipo":"checkpoint",
        "capacidades":["continuacion"],"contexto_caracteres":8,"entrenamiento_pasos":x["completed_steps"]
    })).collect();
    let mut gguf = Vec::new();
    if root.join("models").is_dir() {
        boddy_reader::plain_path(root, Path::new("models"))?;
        let mut files: Vec<_> = std::fs::read_dir(root.join("models"))
            .map_err(|e| e.to_string())?
            .take(256)
            .filter_map(Result::ok)
            .filter_map(|e| {
                let s = e.file_name().into_string().ok()?;
                (filename(&s) && e.file_type().ok()?.is_file()).then_some(s)
            })
            .collect();
        files.sort_unstable();
        for name in files.into_iter().take(12) {
            let rel = format!("models/{name}");
            if boddy_reader::plain_path(root, Path::new(&rel)).is_err() {
                continue;
            }
            let rec = reg.get(&name.to_ascii_lowercase());
            match boddy_supergrafo::model_summary(root,&root.join(&rel)){
                Ok(meta)=>{
                    let approved=rec.is_some_and(|(_,n)|meta["bytes_archivo"].as_u64()==Some(*n))&&(meta["arquitectura"]=="qwen2"||(meta["arquitectura"]=="qwen35"&&rec.is_some_and(|(id,_)|id=="qwen3.5-9b")));
                    gguf.push(json!({"archivo":name,"id":rec.map(|(id,_)|id),
                        "backend":if approved{Some("local-llama-cpp")}else{None},
                        "estado":if approved{"arrancable_con_verificacion"}else{"solo_inventario"},
                        "capacidades":if approved{vec!["chat","investigacion"]}else{vec![]},
                        "inventario":meta}));
                }
                Err(e)=>gguf.push(json!({"archivo":name,"estado":"inventario_no_disponible","motivo":e.chars().take(170).collect::<String>()})),
            }
        }
    }
    Ok(
        json!({"schema":1,"gguf":gguf,"checkpoints":tiny,"seleccion_chat":"tools/Start-Model.ps1 -Modelo <id>"}),
    )
}

pub fn run(root: &Path, request: &Value) -> Result<Value, String> {
    match request["action"].as_str().unwrap_or("list") {
        "list" => listing(root),
        "continue" => {
            let id = request["id"]
                .as_str()
                .filter(|s| s.starts_with("tiny-"))
                .ok_or("La continuación requiere un checkpoint Tiny")?;
            let prefix = request["prefix"]
                .as_str()
                .ok_or("Falta prefijo ASCII de Tiny")?;
            let count = request["max_tokens"].as_u64().unwrap_or(64);
            let mut reply = boddy_lab::model_command(
                root,
                &json!({"action":"generate","id":id,"prefix":prefix,"max_tokens":count}),
            )?;
            reply["backend"] = json!("tiny-rust-cpu");
            Ok(reply)
        }
        _ => Err("Acción permitida: list o continue".into()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_local_model_names_not_paths() {
        assert!(filename("modelo-q4.gguf"));
        for invalid in [
            "../modelo.gguf",
            "C:\\modelo.gguf",
            ".modelo.gguf",
            "modelo.bin",
        ] {
            assert!(!filename(invalid));
        }
        assert!(id("qwen2-local"));
        assert!(!id("ruta/externa"));
    }
}
