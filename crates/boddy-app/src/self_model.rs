//! Host-derived self model. Historical measurements are not present abilities.
use serde_json::{json, Value};
use std::{fs::File, io::Read, path::Path};

const REVIEW: &str = "evals/metacognition-moe-v1.json";
const DENSE: &str = "evals/transformer-300m-generation-3000.json";
const LANGUAGE: &str = "evals/transformer-100m-exam-6000.json";

fn report(root: &Path, path: &str) -> Option<Value> {
    boddy_reader::plain_path(root, Path::new(path)).ok()?;
    let mut data = Vec::new();
    File::open(root.join(path))
        .ok()?
        .take(512 * 1024 + 1)
        .read_to_end(&mut data)
        .ok()?;
    if data.len() > 512 * 1024 {
        return None;
    }
    serde_json::from_slice(&data).ok()
}
fn metric(root: &Path, path: &str) -> Option<Value> {
    let r = report(root, path)?;
    let (p, n, k) = (
        r["parameters"].as_u64()?,
        r["total"].as_u64()?,
        r["exact"].as_u64()?,
    );
    if p == 0 || p > 2_000_000_000 || n == 0 || n > 10_000 || k > n {
        return None;
    }
    Some(json!({"parameters":p,"correct":k,"total":n,"source":path,"historical":true}))
}
fn review(root: &Path) -> Option<Value> {
    let r = report(root, REVIEW)?;
    let (p, k, n) = (
        r["parameters"].as_u64()?,
        r["after"]["correct"]["2"].as_u64()?,
        r["after"]["rows"].as_u64()?,
    );
    if p == 0 || p > 2_000_000_000 || n == 0 || n > 10_000 || k > n || r["checkpoint_exact"] != true
    {
        return None;
    }
    Some(
        json!({"parameters":p,"correct":k,"total":n,"source":REVIEW,"historical":true,"experimental":true}),
    )
}
pub fn snapshot(root: &Path) -> Value {
    let resident = boddy_resident::status(root).ok();
    let live = resident.as_ref().and_then(|r| r["process_alive"].as_bool());
    let event = resident
        .as_ref()
        .and_then(|r| r["last_event"]["state"].as_str())
        .filter(|s| {
            matches!(
                *s,
                "learned"
                    | "review_required"
                    | "trained_cuda"
                    | "training_cuda"
                    | "deferred"
                    | "stopped"
                    | "paused"
                    | "practicing"
                    | "idle"
            )
        });
    let dense = metric(root, DENSE);
    let language = metric(root, LANGUAGE);
    let review = review(root);
    let known = dense.is_some() && language.is_some() && review.is_some();
    json!({"identity":"Boddy","kind":"local software agent","core":"Rust",
        "knowledge_store":"SUPER GRAFO","teacher_external_weights":"Qwen, not Boddy-owned",
        "subjective_consciousness_verified":false,"resident_alive":live,"last_event":event,
        "dense_experiment":dense,"language_exam":language,"review_experiment":review,
        "next_study":if known{"unseen bilingual language tasks, verified code and retrieval"}
            else{"recover missing evaluation evidence before claiming competence"},
        "executed":false})
}
fn score(v: &Value) -> String {
    match (v["correct"].as_u64(), v["total"].as_u64()) {
        (Some(k), Some(n)) => format!("{k}/{n}"),
        _ => "sin evidencia disponible / no available evidence".into(),
    }
}
pub fn respond(root: &Path, q: &str) -> Option<Value> {
    let en = matches!(
        q,
        "are you conscious"
            | "what have you learned"
            | "what are your limitations"
            | "how many parameters do you have"
            | "what should you learn next"
    );
    if !en
        && !matches!(
            q,
            "eres consciente"
                | "tienes conciencia"
                | "que has aprendido"
                | "cuales son tus limites"
                | "cuantos parametros tienes"
                | "cuantos parametros tiene boddy"
                | "que te falta aprender"
                | "quien eres boddy"
                | "tu estado"
        )
    {
        return None;
    }
    let r = snapshot(root);
    let lang = score(&r["language_exam"]);
    let meta = score(&r["review_experiment"]);
    let p = |key: &str| {
        r[key]["parameters"]
            .as_u64()
            .map(|n| n.to_string())
            .unwrap_or_else(|| "N/D".into())
    };
    let content = if en {
        format!("I'm Boddy, a local Rust agent. My self-review classifier scored {meta} on structured exam states; my own language model scored {lang} on an exact-generation exam. Experimental parameters: {} dense, {} self-review (separate models; Qwen weights are not mine). My next step is unseen language and verified coding tasks. I have no evidence of subjective consciousness.",p("dense_experiment"),p("review_experiment"))
    } else {
        format!("Soy Boddy, un agente local en Rust. Mi clasificador de autorrevision obtuvo {meta} en estados estructurados; mi modelo de lenguaje logro {lang} en un examen de generacion exacta. Parametros experimentales: {} densos y {} de autorrevision (modelos separados; los pesos Qwen no son mios). Mi siguiente paso es practicar preguntas nuevas y codigo verificable. No tengo evidencia de conciencia subjetiva.",p("dense_experiment"),p("review_experiment"))
    };
    Some(
        json!({"status":"reply","content":content,"model":"boddy-self-model-host-v1","intent":"self_model","executed":false,"free_form_model_generation":false,"self_model":r}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_exams_never_invent_competence() {
        let r = snapshot(Path::new("nonexistent-self-model-test-root"));
        assert!(r["dense_experiment"].is_null());
        assert!(r["review_experiment"].is_null());
        assert_eq!(r["subjective_consciousness_verified"], false);
        assert!(respond(
            Path::new("nonexistent-self-model-test-root"),
            "eres consciente"
        )
        .is_some());
        assert!(respond(
            Path::new("nonexistent-self-model-test-root"),
            "abre un archivo"
        )
        .is_none());
    }
}
