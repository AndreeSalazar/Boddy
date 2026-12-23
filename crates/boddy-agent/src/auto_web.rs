//! Estudio de documentación oficial: una actualización permitida por ciclo.
use serde_json::{json, Value};
use std::path::Path;

pub const SOURCES: [&str; 15] = [
    "cargo-test",
    "cargo-build",
    "rust-hola",
    "rust-propiedad",
    "rust-prestamos",
    "rust-errores",
    "rust-traits",
    "rust-vidas",
    "rust-iteradores",
    "rust-concurrencia",
    "python-tutorial",
    "python-math",
    "python-statistics",
    "python-fractions",
    "python-decimal",
];
const CHECKS: [(&str, &str, &str, &str); 17] = [
    (
        "cargo-test",
        "--no-run",
        "---no-run",
        "compile, but don’t run tests",
    ),
    (
        "cargo-test",
        "--offline",
        "---offline",
        "prevents cargo from accessing the network",
    ),
    (
        "cargo-test",
        "--locked",
        "---locked",
        "exact same dependencies and versions",
    ),
    (
        "cargo-build",
        "--release",
        "---release",
        "build optimized artifacts",
    ),
    ("rust-hola", "rustc main.rs", "listing-1-1", "rustc main.rs"),
    (
        "rust-propiedad",
        "ownership rules",
        "ownership-rules",
        "each value in rust has an owner",
    ),
    (
        "rust-prestamos",
        "one mutable reference",
        "the-rules-of-references",
        "either one mutable reference",
    ),
    (
        "rust-errores",
        "Result recoverable errors",
        "recoverable-errors-with-result",
        "enum result<t, e>",
    ),
    (
        "rust-traits",
        "trait shared behavior",
        "defining-shared-behavior-with-traits",
        "trait bounds",
    ),
    (
        "rust-vidas",
        "lifetime annotations",
        "lifetime-annotation-syntax",
        "multiple references",
    ),
    (
        "rust-iteradores",
        "iterator next",
        "the-iterator-trait-and-the-next-method",
        "fn next(&mut self)",
    ),
    (
        "rust-concurrencia",
        "Send Sync",
        "fearless-concurrency",
        "concurrency guarantees",
    ),
    (
        "python-tutorial",
        "end point never part generated sequence",
        "tut-range",
        "end point is never part",
    ),
    (
        "python-math",
        "greatest common divisor",
        "math.gcd",
        "greatest common divisor",
    ),
    (
        "python-statistics",
        "arithmetic mean",
        "statistics.mean",
        "sample arithmetic mean",
    ),
    (
        "python-fractions",
        "support rational number arithmetic",
        "fractions-rational-numbers",
        "rational number arithmetic",
    ),
    (
        "python-decimal",
        "exact decimal floating point arithmetic",
        "decimal-decimal-fixed-point-and-floating-point-arithmetic",
        "decimal numbers can be represented exactly",
    ),
];

fn latest(history: &Value, source: &str) -> Option<u64> {
    history["revisiones"]
        .as_array()?
        .iter()
        .filter(|row| row["fuente"] == source)
        .filter_map(|row| row["revision"].as_u64().filter(|id| *id > 0))
        .max()
}

fn select(history: &Value) -> Result<Option<&'static str>, String> {
    if !history["revisiones"].is_array() {
        return Err("Historial web inválido.".into());
    }
    Ok(SOURCES.into_iter().find(|id| latest(history, id).is_none()))
}

fn evidence(
    packet: &Value,
    source: &str,
    revision: u64,
    anchor: &str,
    phrase: &str,
) -> Option<Value> {
    if packet["estado"] != "citas_encontradas" {
        return None;
    }
    packet["citas"]
        .as_array()?
        .iter()
        .find(|row| {
            row["fuente"] == source
                && row["revision"] == revision
                && row["recortada"] == false
                && row["ancla"].as_str().is_some_and(|a| a.ends_with(anchor))
                && row["cita"]
                    .as_str()
                    .is_some_and(|c| c.to_lowercase().contains(phrase))
                && row["sha256"]
                    .as_str()
                    .is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
                && row["bloque"].as_u64().is_some()
        })
        .cloned()
}

/// Sin permiso de red, solo consulta capturas presentes. Con refresh, realiza a
/// lo sumo una actualización a un identificador fijo de la escuela oficial.
pub fn study(root: &Path, refresh: bool, source: Option<&str>) -> Result<Value, String> {
    if source.is_some_and(|id| !refresh || !SOURCES.contains(&id)) {
        return Err("Fuente fuera del catálogo de autoescuela.".into());
    }
    let mut history = boddy_supergrafo::web_rust(root, &json!({"action":"historial"}))?;
    let next = source.or(select(&history)?);
    let update = if refresh {
        if let Some(source) = next {
            let result =
                boddy_supergrafo::web_rust(root, &json!({"action":"actualizar","fuente":source}))?;
            history = boddy_supergrafo::web_rust(root, &json!({"action":"historial"}))?;
            if latest(&history, source).is_none() {
                return Err("Actualización sin captura verificable.".into());
            }
            Some(result)
        } else {
            None
        }
    } else {
        None
    };
    let mut checks = Vec::new();
    for (source, query, anchor, phrase) in CHECKS {
        let citation = if let Some(revision) = latest(&history, source) {
            let packet = boddy_supergrafo::web_rust(
                root,
                &json!({
                    "action":"consultar","fuente":source,"pregunta":query
                }),
            )?;
            evidence(&packet, source, revision, anchor, phrase)
        } else {
            None
        };
        checks.push(
            json!({"source":source,"query":query,"passed":citation.is_some(),"citation":citation}),
        );
    }
    let captured = SOURCES
        .iter()
        .filter(|source| latest(&history, source).is_some())
        .count();
    let passed = checks.iter().filter(|row| row["passed"] == true).count();
    Ok(
        json!({"schema":1,"state":if passed == CHECKS.len() && captured == SOURCES.len() {"Completed"} else {"Incomplete"},
        "sources_captured":captured,"sources_total":SOURCES.len(),"next_source":select(&history)?,"updated":update,"network_requested":refresh,
        "checked":CHECKS.len(),"passed":passed,"checks":checks,"llm_calls":0,
        "auto_publish":false,"weights_updated":false,"method":"citas de revisión exacta; controles textuales, no comprensión general"}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_only_never_repeats_complete_catalog() {
        assert_eq!(
            select(&json!({"revisiones":[]})).unwrap(),
            Some("cargo-test")
        );
        assert!(select(&json!({})).is_err());
        let complete = json!({"revisiones":[
            {"fuente":"cargo-test","revision":6}, {"fuente":"cargo-test","revision":1},
            {"fuente":"cargo-build","revision":3}, {"fuente":"rust-hola","revision":4}
        ]});
        assert_eq!(select(&complete).unwrap(), Some("rust-propiedad"));
        let complete = json!({"revisiones": SOURCES.iter().map(|source|json!({"fuente":source,"revision":1})).collect::<Vec<_>>()});
        assert_eq!(select(&complete).unwrap(), None);
    }

    #[test]
    fn evidence_has_to_match_source_revision_and_body() {
        let valid = json!({"estado":"citas_encontradas","citas":[{"fuente":"cargo-test","revision":1,
            "ancla":"option-cargo-test---no-run","cita":"Compile, but don’t run tests.","recortada":false,
            "bloque":25,"sha256":"a".repeat(64)}]});
        assert!(evidence(
            &valid,
            "cargo-test",
            1,
            "---no-run",
            "compile, but don’t run tests"
        )
        .is_some());
        assert!(evidence(
            &valid,
            "cargo-test",
            2,
            "---no-run",
            "compile, but don’t run tests"
        )
        .is_none());
        assert!(evidence(
            &valid,
            "cargo-build",
            1,
            "---no-run",
            "compile, but don’t run tests"
        )
        .is_none());
        assert!(evidence(&valid, "cargo-test", 1, "---no-run", "some other claim").is_none());
    }
}
