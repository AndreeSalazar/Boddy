//! Converts only freshly verified report citations to pending knowledge proposals.
use serde_json::{json, Value};
use std::path::Path;

fn preparar(task: &Value) -> Vec<Value> {
    if task["state"] != "Completed" {
        return Vec::new();
    }
    let Some(sources) = task["sources"].as_array() else {
        return Vec::new();
    };
    task["report"]["findings"].as_array().into_iter().flatten().take(3).filter_map(|f|{
        let id=f["source_id"].as_str()?;
        let source=sources.iter().find(|s|s["id"].as_str()==Some(id))?;
        let claim=f["claim"].as_str()?;
        let quote=f["quote"].as_str()?.trim();
        let start=f["line_start"].as_u64()?;
        if !(16..=400).contains(&quote.len()) || quote.chars().any(char::is_control) ||
            claim.chars().any(char::is_control) || f["line_end"].as_u64()!=Some(start){return None;}
        Some(json!({"action":"proponer","afirmacion":claim,
          "ruta":source["path"].as_str()?,"linea":start,"cita":quote,"sha256":source["sha256"].as_str()?}))
    }).collect()
}
pub fn encolar(root: &Path, task: &Value) -> Value {
    let seeds = preparar(task);
    let mut nuevos = Vec::new();
    let mut duplicados = 0;
    let mut errores = Vec::new();
    for a in seeds {
        match boddy_supergrafo::review_findings(root, &a) {
            Ok(v) if v["duplicado"] == true => duplicados += 1,
            Ok(v) => nuevos.push(v["id"].clone()),
            Err(e) => errores.push(e.chars().take(200).collect::<String>()),
        }
    }
    json!({"pendientes_nuevos":nuevos,"duplicados":duplicados,"errores":errores})
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_prepares_sources_from_the_verified_report() {
        let mut part = json!({"state":"Stopped","sources":[{"id":"S1","path":"docs/nota.md","sha256":"demo"}],
            "report":{"findings":[{"source_id":"S1","claim":"Afirmación para revisar","line_start":5,"line_end":5,"quote":"Una cita suficientemente larga"}, {"source_id":"otro","claim":"No autorizada","line_start":5,"line_end":5,"quote":"Una cita suficientemente larga"}]}});
        assert!(preparar(&part).is_empty());
        part["state"] = json!("Completed");
        let result = preparar(&part);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0]["action"], "proponer");
        assert_eq!(result[0]["ruta"], "docs/nota.md");
    }
}
