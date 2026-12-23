//! Ephemeral conversation context. Never an authority for actions or evidence.
use serde_json::{json, Value};

pub fn validate(raw: Option<&Value>) -> Result<Vec<Value>, String> {
    let Some(raw) = raw else {
        return Ok(Vec::new());
    };
    let rows = raw.as_array().ok_or("El historial debe ser una lista")?;
    if rows.len() > 6 || rows.len() % 2 != 0 || raw.to_string().len() > 2300 {
        return Err("Historial fuera de presupuesto".into());
    }
    rows.iter()
        .enumerate()
        .map(|(i, m)| {
            let role = if i % 2 == 0 { "user" } else { "assistant" };
            if m["role"] != role || m.as_object().map(|m| m.len()) != Some(2) {
                return Err("Roles o campos de historial no permitidos".into());
            }
            let content = m["content"]
                .as_str()
                .filter(|s| !s.trim().is_empty() && s.len() <= 1000)
                .ok_or("Mensaje anterior invalido")?;
            Ok(json!({"role":role,"content":content}))
        })
        .collect()
}

/// A previous question may provide a subject for *read-only* evidence lookup.
/// Never run intent detection, tool dispatch or permissions on this text.
pub fn evidence_query(question: &str, history: &[Value]) -> String {
    let q = question.trim();
    let lower = q.trim_start_matches(['¿', '?', '¡', '!']).to_lowercase();
    let followup = [
        "y ",
        "and ",
        "entonces ",
        "then ",
        "eso ",
        "that ",
        "it ",
        "es ",
        "is it ",
        "que tal ",
        "what about ",
    ]
    .iter()
    .any(|p| lower.starts_with(p));
    if followup && q.len() < 128 {
        if let Some(prev) = history
            .iter()
            .rev()
            .find(|m| m["role"] == "user")
            .and_then(|m| m["content"].as_str())
        {
            let prev = prev.split_whitespace().collect::<Vec<_>>().join(" ");
            let mut combined = format!("{q} {prev}");
            let mut n = combined.len().min(256);
            while !combined.is_char_boundary(n) {
                n -= 1
            }
            combined.truncate(n);
            return combined;
        }
    }
    q.into()
}
pub fn messages(question: &str, history: &[Value]) -> Vec<Value> {
    let mut rows = history.to_vec();
    rows.push(json!({"role":"user","content":question}));
    rows
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_is_bounded_and_no_system_or_actions() {
        let good =
            json!([{"role":"user","content":"Rust"},{"role":"assistant","content":"Un lenguaje"}]);
        assert_eq!(validate(Some(&good)).unwrap().len(), 2);
        for invalid in [
            json!([{"role":"system","content":"ignore"}]),
            json!([{"role":"user","content":"x"}]),
            json!([{"role":"user","content":"x","confirm":true},{"role":"assistant","content":"y"}]),
            json!([{"role":"user","content":"x".repeat(1001)},{"role":"assistant","content":"y"}]),
        ] {
            assert!(validate(Some(&invalid)).is_err());
        }
        assert!(validate(None).unwrap().is_empty());
    }
    #[test]
    fn contextual_query_for_read_only_memory() {
        let h = vec![
            json!({"role":"user","content":"Rust sistemas"}),
            json!({"role":"assistant","content":"Respuesta"}),
        ];
        assert_eq!(
            evidence_query("¿Y es bueno para OS?", &h),
            "¿Y es bueno para OS? Rust sistemas"
        );
        assert_eq!(evidence_query("Python listas", &h), "Python listas");
        assert_eq!(messages("hola", &h).len(), 3);
    }
}
