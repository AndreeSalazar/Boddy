//! Destilación de respuestas (no pesos de Qwen). Verificador de dominio cerrado.
use crate::attention;
use boddy_rust_tasks::{verify, EXERCISES, EXPRESSIONS};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const TEACHER: &str = "qwen2.5-coder-7b";
const LICENSE: &str = "Apache-2.0";
const SOURCE: &str = "https://huggingface.co/Qwen/Qwen2.5-Coder-7B-Instruct-GGUF/blob/main/LICENSE";
const SCOPE: &str = "data/distillation";

pub fn prompt() -> String {
    let tasks = EXERCISES
        .iter()
        .map(|t| format!("{}: {}", t.id, t.goal))
        .collect::<Vec<_>>()
        .join("\n");
    format!("Escribe una expresión Rust i32 por tarea, para valores sin desbordamiento. Solo usa variables a y b, operadores infijos +, -, * o métodos primitivos .max(), .min(), .abs(). No uses paréntesis exteriores, if, funciones globales ni let. Devuelve un objeto JSON con exactamente las claves de tarea y valores string, sin explicaciones, sin bloques de código, sin funciones completas.\n{tasks}")
}

fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn verified(response: &Value) -> Result<Vec<(&'static str, &'static str)>, String> {
    let rows = response
        .as_object()
        .filter(|o| o.len() == EXERCISES.len())
        .ok_or("El profesor debe devolver exactamente seis respuestas.")?;
    EXERCISES
        .iter()
        .map(|task| {
            let text = rows
                .get(task.id)
                .and_then(Value::as_str)
                .filter(|s| s.len() <= 64)
                .ok_or("Respuesta de profesor ausente o fuera de límite")?;
            let compact: String = text.chars().filter(|c| !c.is_ascii_whitespace()).collect();
            let expression = EXPRESSIONS
                .into_iter()
                .find(|candidate| {
                    candidate
                        .source()
                        .chars()
                        .filter(|c| !c.is_ascii_whitespace())
                        .eq(compact.chars())
                })
                .ok_or("Expresión fuera de la gramática educativa; no se ejecuta.")?;
            if verify(task, expression).passed != task.cases.len() {
                return Err(format!("El profesor falló un caso de {}.", task.id));
            }
            Ok((task.tag, expression.source()))
        })
        .collect()
}

fn dataset(reply: &Value) -> Result<Value, String> {
    if reply["model_id"] != TEACHER
        || reply["backend"] != "local-llama-cpp"
        || reply["finish_reason"] != "stop"
    {
        return Err("Profesor no identificado o respuesta incompleta.".into());
    }
    let text = reply["content"]
        .as_str()
        .filter(|p| p.len() <= 4096)
        .ok_or("Respuesta inválida")?;
    let answers: Value =
        serde_json::from_str(text).map_err(|_| "El profesor no devolvió JSON válido")?;
    let rows = verified(&answers)?;
    let mut corpus = String::new();
    for (tag, expr) in &rows {
        for start in ["objetivo", "rust", "funcion", "calcular"] {
            corpus.push_str(&format!("{start} {tag}: {expr}\n"));
        }
    }
    Ok(
        json!({"schema":1,"teacher_model":TEACHER,"teacher_license":LICENSE,"license_source":SOURCE,
        "teacher_response":text,"teacher_usage":reply["usage"],"answers":answers,"passed":rows.len(),
        "verification":"gramática cerrada y cinco casos numéricos por expresión","training_text":corpus,
        "training_sha256":sha(corpus.as_bytes()),"rows":rows.len()*4,"pretrained_weights":null}),
    )
}

fn id_valid(id: &str) -> bool {
    id.strip_prefix("distill-")
        .is_some_and(|s| !s.is_empty() && s.len() <= 30 && s.bytes().all(|b| b.is_ascii_digit()))
}

/// Solo el host invoca esto tras recibir la respuesta local, nunca el modelo.
pub fn save(root: &Path, reply: &Value) -> Result<Value, String> {
    let packet = dataset(reply)?;
    let id = format!(
        "distill-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos()
    );
    let relative = format!("{SCOPE}/{id}");
    boddy_reader::plain_path(root, Path::new(&relative))?;
    fs::create_dir_all(root.join(SCOPE)).map_err(|e| e.to_string())?;
    fs::create_dir(root.join(&relative)).map_err(|e| e.to_string())?;
    let bytes = serde_json::to_vec_pretty(&packet).map_err(|e| e.to_string())?;
    super::write_new(&root.join(&relative).join("dataset.json"), &bytes)?;
    Ok(
        json!({"id":id,"path":format!("{relative}/dataset.json"),"teacher":TEACHER,
        "answers_verified":packet["passed"],"training_rows":packet["rows"],
        "training_sha256":packet["training_sha256"],"teacher_usage":packet["teacher_usage"],"weights_updated":false}),
    )
}

pub(super) fn read(root: &Path, id: &str) -> Result<Value, String> {
    if !id_valid(id) {
        return Err("Identificador de destilación inválido.".into());
    }
    let rel = format!("{SCOPE}/{id}/dataset.json");
    boddy_reader::plain_path(root, Path::new(&rel))?;
    let mut bytes = Vec::new();
    fs::File::open(root.join(rel))
        .map_err(|e| e.to_string())?
        .take(16385)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 16384 {
        return Err("Corpus de destilación fuera de límite".into());
    }
    let saved: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if saved["schema"] != 1
        || saved["teacher_model"] != TEACHER
        || saved["teacher_license"] != LICENSE
    {
        return Err("Origen de corpus incompatible".into());
    }
    let rebuilt = dataset(
        &json!({"model_id":TEACHER,"backend":"local-llama-cpp","finish_reason":"stop",
        "content":saved["teacher_response"],"usage":saved["teacher_usage"]}),
    )?;
    if saved != rebuilt {
        return Err("Corpus alterado: no coincide con evidencia reverificada".into());
    }
    Ok(saved)
}

// Prompts y respuestas del examen no se envían al profesor ni al entrenamiento.
pub(super) const HELD: [(&str, &str); 6] = [
    ("prueba suma: ", "a + b"),
    ("prueba resta: ", "a - b"),
    ("prueba producto: ", "a * b"),
    ("prueba mayor: ", "a.max(b)"),
    ("prueba menor: ", "a.min(b)"),
    ("prueba absoluto: ", "a.abs()"),
];

pub(super) fn generation_exam(weights: &[f32]) -> Result<Value, String> {
    let mut results = Vec::new();
    for (prefix, expected) in HELD {
        let text = attention::generate(weights, prefix, 16)?;
        let continuation = &text[prefix.len()..];
        let actual = continuation
            .split_once('\n')
            .map_or(continuation, |(line, _)| line);
        let passed = continuation.contains('\n') && actual.trim() == expected;
        results
            .push(json!({"prompt":prefix,"expected":expected,"generated":actual,"passed":passed}));
    }
    Ok(
        json!({"total":results.len(),"passed":results.iter().filter(|r|r["passed"]==true).count(),"items":results}),
    )
}

pub fn train(root: &Path, id: &str, steps: u64, parent: Option<&str>) -> Result<Value, String> {
    let saved = read(root, id)?;
    let training = saved["training_text"]
        .as_str()
        .ok_or("Falta corpus")?
        .to_string();
    let validation = HELD
        .iter()
        .map(|(prefix, answer)| format!("{prefix}{answer}\n"))
        .collect::<String>();
    attention::train_distillation(
        root,
        steps,
        parent,
        training,
        validation,
        json!({"teacher_model":TEACHER,"teacher_license":LICENSE,
        "dataset":id,"training_sha256":saved["training_sha256"],"teacher_response_sha256":sha(saved["teacher_response"].as_str().ok_or("Respuesta ausente")?.as_bytes())}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn reply(content: Value) -> Value {
        json!({"model_id":TEACHER,"backend":"local-llama-cpp","finish_reason":"stop","content":content.to_string(),"usage":{}})
    }
    #[test]
    fn refuses_unverified_or_arbitrary_code() {
        let good = json!({"suma":"a+b","resta":"a - b","producto":"a*b","mayor":"a.max(b)","menor":"a.min(b)","absoluto":"a.abs()"});
        let d = dataset(&reply(good.clone())).unwrap();
        assert_eq!(d["passed"], 6);
        assert_eq!(d["rows"], 24);
        for (prefix, _) in HELD {
            assert!(!d["training_text"].as_str().unwrap().contains(prefix));
        }
        let mut bad = good.clone();
        bad["suma"] = json!("a-b");
        assert!(dataset(&reply(bad)).is_err());
        let mut bad = good.clone();
        bad["suma"] = json!("std::process::exit(0)");
        assert!(dataset(&reply(bad)).is_err());
        let mut bad = reply(good);
        bad["model_id"] = json!("unknown");
        assert!(dataset(&bad).is_err());
        assert!(!id_valid("distill-../x"));
    }
}
