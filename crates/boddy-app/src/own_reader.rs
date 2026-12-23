//! Experimental own-weight extractive reader. The host validates that every
//! answer is a literal substring; this is not semantic truth verification.
use serde_json::{json, Value};
use std::path::Path;
const SCRIPT: &str = "python/boddy_lab/evaluation/own_reader.py";

fn quote_valid(answer: &str, context: &str) -> bool {
    !answer.trim().is_empty() && context.contains(answer)
}
pub fn run(root: &Path, q: &str, context: &str) -> Result<Value, String> {
    if q.trim().is_empty()
        || q.chars().count() > 500
        || context.trim().is_empty()
        || context.chars().count() > 3000
        || q.len() + context.len() > 3800
    {
        return Err("Pregunta o evidencia fuera del presupuesto".into());
    }
    let tag = if root
        .join("data/lab/boddy-own-reader-v2/report.json")
        .is_file()
    {
        "v2"
    } else {
        "v1"
    };
    for name in ["model.safetensors", "report.json"] {
        let p = format!("data/lab/boddy-own-reader-{tag}/{name}");
        boddy_reader::plain_path(root, Path::new(&p))?;
    }
    for p in [
        "data/lab/boddy-own-language-v4/tokenizer.json",
        SCRIPT,
        "python/boddy_lab/evaluation/own_language.py",
        "python/boddy_lab/data/own_reader_corpus.py",
    ] {
        boddy_reader::plain_path(root, Path::new(p))?;
    }
    let (r, elapsed) = super::own_language::local_worker(
        root,
        SCRIPT,
        &["--infer", "--tag", tag],
        json!({"question":q,"context":context}),
    )?;
    if r["external_base"] != Value::Null || r["checkpoint"] != tag {
        return Err("El lector no es propio".into());
    }
    let answer = r["answer"].as_str().ok_or("Respuesta invalida")?;
    let valid = r["status"] == "span" && r["literal"] == true && quote_valid(answer, context);
    let text = if valid {
        format!("{answer}\n\n[Fragmento literal seleccionado por Boddy. Experimental: relevancia no certificada, sin Qwen.]")
    } else {
        "No encontre una respuesta suficientemente apoyada en ese pasaje. [Lector propio experimental]".into()
    };
    Ok(
        json!({"status":"reply","intent":"own_reader","model":format!("boddy-own-reader-{tag}"),"content":text,"answer":if valid{answer}else{""},
        "literal_validated":valid,"factually_verified":false,"semantic_verified":false,"experimental":true,
        "external_base":null,"executed":false,"free_form_model_generation":false,"parameters":r["parameters"],
        "local_usage":{"prompt_tokens":0,"completion_tokens":0},"neural_context_windows":r["windows"],"reader_input_tokens":r["reader_input_tokens"],"elapsed_ms":elapsed}),
    )
}
pub fn retrieve(q: &str, context: &str) -> Result<Value, String> {
    if q.trim().is_empty()
        || q.chars().count() > 500
        || context.trim().is_empty()
        || context.chars().count() > 3000
        || q.len() + context.len() > 3800
    {
        return Err("Pregunta o evidencia fuera del presupuesto".into());
    }
    let answer = super::evidence_sentence::select(q, context);
    let text=match answer{
        Some(a)=>format!("{a}\n\n[Fragmento pertinente por coincidencia léxica. No es una demostración ni una respuesta neuronal.]"),
        None=>"No encontré un fragmento relacionado con la pregunta. No voy a inventar una respuesta.".into()
    };
    Ok(
        json!({"status":"reply","content":text,"answer":answer.unwrap_or(""),"intent":"evidence_sentence","model":"boddy-evidence-retrieval","literal_validated":answer.is_some(),"semantic_verified":false,"free_form_model_generation":false,"executed":false,"local_usage":{"prompt_tokens":0,"completion_tokens":0}}),
    )
}
pub fn memory(root: &Path, q: &str) -> Result<Value, String> {
    if q.trim().is_empty() || q.len() > 256 || q.chars().any(char::is_control) {
        return Err("Pregunta de memoria invalida".into());
    }
    let pack = boddy_supergrafo::knowledge(root, false, &json!({"pregunta":q}))?;
    let rows = pack["vigentes"].as_array().ok_or("Memoria invalida")?;
    let mut context = String::new();
    let mut sources = Vec::new();
    for r in rows.iter().take(3) {
        if let (Some(a), Some(c)) = (r["afirmacion"].as_str(), r["fuente"]["cita"].as_str()) {
            if context.len() + a.len() + c.len() + 2 > 2200 {
                continue;
            }
            context.push_str(a);
            context.push('\n');
            context.push_str(c);
            context.push('\n');
            sources.push(
                json!({"id":r["clave"],"ruta":r["fuente"]["ruta"],"linea":r["fuente"]["linea"]}),
            );
        }
    }
    if context.is_empty() {
        return Ok(
            json!({"status":"reply","content":"No encontré evidencia vigente para esa pregunta. No inventaré una respuesta.","model":"boddy-own-reader-host","executed":false,"free_form_model_generation":false,"knowledge":{"fuentes":[],"revisar":pack["revisar"]}}),
        );
    }
    let mut result = retrieve(q, &context)?;
    result["knowledge"] =
        json!({"fuentes":sources,"revisar":pack["revisar"],"semantic_verified":false});
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_exact_nonempty_substrings_pass() {
        assert!(quote_valid("Lima", "La capital es Lima."));
        assert!(!quote_valid("lima", "La capital es Lima."));
        assert!(!quote_valid("", "La capital es Lima."));
    }
}
