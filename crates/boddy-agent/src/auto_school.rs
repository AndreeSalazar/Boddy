//! Controlador de autoestudio de una habilidad acotada. No ejecuta texto del grafo.
use crate::operative_sum;
use serde_json::{json, Value};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    Learn,
    Transfer,
    Review,
}

fn next(packet: &Value) -> Result<Next, String> {
    if packet["schema"] != 1 {
        return Err("Versión incompatible de la memoria de SUPER GRAFO.".into());
    }
    let rows = packet["vigentes"].as_array().ok_or("Faltan fichas")?;
    match packet["decision"]["estado"].as_str() {
        Some("sin_evidencia") if rows.is_empty() => Ok(Next::Learn),
        Some("fuente_por_revisar") if rows.is_empty() => Ok(Next::Review),
        Some("fichas_vigentes") => {
            operative_sum::stored_skill(packet)?;
            Ok(Next::Transfer)
        }
        _ => Err("Estado de memoria incoherente; no se ejecuta una práctica.".into()),
    }
}

fn plan(root: &Path) -> Result<(Next, Value), String> {
    let packet = operative_sum::query_skill(root)?;
    let action = next(&packet)?;
    let detail = match action {
        Next::Learn => json!({"next":"learn","reason":"sin_evidencia","revision":null}),
        Next::Transfer => json!({"next":"transfer","reason":"regla_vigente",
            "revision":operative_sum::stored_skill(&packet)?["revision"]}),
        Next::Review => json!({"next":"review","reason":"fuente_por_revisar","revision":null}),
    };
    Ok((action, detail))
}

/// Solo consulta la habilidad exacta, sin compilación o generación.
pub fn status(root: &Path) -> Result<Value, String> {
    let (_, detail) = plan(root)?;
    Ok(json!({"schema":1,"plan":detail,"llm_calls":0,"network":false}))
}

/// Ejecuta como máximo una lección nueva y un examen de transferencia.
/// Las reglas vigentes no se vuelven a aprender; una fuente obsoleta detiene
/// el ciclo (no hay reparación ni publicación automática). Un error se propaga.
pub fn cycle(root: &Path) -> Result<Value, String> {
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let (action, detail) = plan(&root)?;
    let mut steps = Vec::new();
    if action == Next::Review {
        return Ok(json!({"schema":1,"state":"Stopped","initial_plan":detail,
            "steps":steps,"reason":"fuente_por_revisar","llm_calls":0,
            "network":false,"weights_updated":false}));
    }
    if action == Next::Learn {
        let learned = operative_sum::save_rules(&root)?;
        let (after, observed) = plan(&root)?;
        if after != Next::Transfer || observed["revision"] != learned["revision"] {
            return Err("La regla recién guardada no se recuperó con la misma revisión.".into());
        }
        steps.push(json!({"action":"learn","result":learned}));
    }
    let exam = operative_sum::transfer(&root, true)?;
    let completed = exam["state"] == "Completed";
    steps.push(json!({"action":"transfer","result":exam}));
    Ok(
        json!({"schema":1,"state":if completed {"Completed"} else {"Stopped"},
        "initial_plan":detail,"steps":steps,"llm_calls":0,"network":false,
        "weights_updated":false,"scope":"regla de aritmética i32; planes cerrados",
        "max_lessons":1,"max_transfer_exams":1}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_absence_enables_learning() {
        let packet = |state| json!({"schema":1,"decision":{"estado":state},"vigentes":[]});
        assert_eq!(next(&packet("sin_evidencia")).unwrap(), Next::Learn);
        assert_eq!(next(&packet("fuente_por_revisar")).unwrap(), Next::Review);
        assert!(next(&packet("fichas_vigentes")).is_err());
        assert!(next(&packet("unknown")).is_err());
        assert!(next(&json!({"decision":{"estado":"sin_evidencia"},"vigentes":[]})).is_err());
    }

    #[test]
    fn malformed_or_external_evidence_cannot_trigger_execution() {
        let packet = json!({"schema":1,"decision":{"estado":"fichas_vigentes"},
            "vigentes":[{"clave":"other","version":"other","source":"external"}]});
        assert!(next(&packet).is_err());
        let mut contradictory = packet;
        contradictory["decision"]["estado"] = json!("sin_evidencia");
        assert!(next(&contradictory).is_err());
    }
}
