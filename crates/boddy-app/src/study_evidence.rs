//! Queue only fixed host-verified evaluation facts. Never approve a proposal.
use serde_json::{json, Value};
use std::path::Path;
const FILE: &str = "docs/EVIDENCIA-TRAZAS-V1.md";
pub fn queue(root: &Path) -> Result<Value, String> {
    let s = boddy_reader::read(root, FILE, &[])?;
    let mut ids = Vec::new();
    let mut failures = Vec::new();
    let mut duplicates = 0;
    for (i, line) in s.lines.iter().enumerate() {
        if !line.starts_with("EVIDENCIA: ") {
            continue;
        }
        let number = s.start + i;
        if !s.check_quote(number, number, line) || line.len() > 400 {
            return Err("invalid trace evidence".into());
        }
        let request = json!({"action":"proponer","afirmacion":line.trim_start_matches("EVIDENCIA: "),"ruta":FILE,"linea":number,"cita":line,"sha256":s.sha256});
        match boddy_supergrafo::review_findings(root, &request) {
            Ok(v) if v["duplicado"] == true => duplicates += 1,
            Ok(v) => ids.push(v),
            Err(e) => failures.push(e.chars().take(200).collect::<String>()),
        }
    }
    Ok(
        json!({"pending":ids,"duplicates":duplicates,"errors":failures,"approved":false,"source":FILE}),
    )
}
