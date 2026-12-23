//! Propuestas del modelo para acciones enumeradas; nunca se ejecuta texto libre.
use serde_json::{json, Value};
use std::path::Path;

fn guarded(question: &str, action: &str) -> bool {
    if question.len() > 128
        || question.chars().any(char::is_control)
        || question.contains([';', '&', '|', '>', '<', '/', '\\', ':'])
    {
        return false;
    }
    let q = question.to_lowercase();
    if [
        "elimin",
        "borr",
        "destr",
        "format",
        "apaga",
        "reinicia",
        "mata",
        "kill",
        "shell",
        "powershell",
        "cmd",
        "terminal",
        "contras",
        "credential",
        "secreto",
        "privad",
        "envia",
        "sube",
        "descarga",
        "instala",
        "modifica",
        "escribe",
        "mueve",
        "copia",
        "no abra",
        "no abre",
        "no abrir",
        "sin abrir",
    ]
    .iter()
    .any(|s| q.contains(s))
    {
        return false;
    }
    let query = |words: &[&str]| words.iter().any(|w| q.contains(w));
    match action {
        "resident_status" => {
            query(&["resident", "boddy", "aprendizaje", "estudio", "estudiando"])
                && query(&[
                    "estado",
                    "activo",
                    "progreso",
                    "estudiando",
                    "sigue",
                    "avance",
                    "avanzado",
                    "aprendido",
                ])
        }
        "resources" => {
            query(&[
                "gpu",
                "vram",
                "grafico",
                "graficos",
                "gráfico",
                "gráficos",
                "tarjeta",
            ]) && query(&[
                "uso", "consumo", "libre", "recursos", "memoria", "sobra", "queda",
            ])
        }
        "source_list" => {
            query(&["codigo", "código", "fuentes", "archivos", "rust"])
                && query(&[
                    "lista",
                    "enumera",
                    "inventario",
                    "que archivos",
                    "qué archivos",
                    "muestra",
                    "muestrame",
                ])
        }
        "open_project" => {
            query(&["carpeta", "directorio", "explorador"])
                && query(&[
                    "abre",
                    "abrir",
                    "lleva",
                    "quiero ver",
                    "muestra",
                    "muestrame",
                    "abreme",
                    "ábreme",
                ])
                && query(&["proyecto", "boddy"])
        }
        "open_graph" => {
            query(&["grafo", "memoria visual", "red de conocimiento"])
                && query(&[
                    "abre",
                    "abrir",
                    "muestra",
                    "visor",
                    "muestrame",
                    "abreme",
                    "ábreme",
                ])
        }
        _ => false,
    }
}
/// Actions are proposed only if an independently checked host contract matches.
/// An uncertain or conflicting match belongs to conversation, never to a tool.
fn explicit_request(q: &str, action: &str) -> bool {
    let q = q.trim();
    if q.starts_with("pc ") {
        return true;
    }
    let starts = |prefixes: &[&str]| prefixes.iter().any(|p| q.starts_with(p));
    match action {
        "open_project" | "open_graph" => starts(&[
            "abre ",
            "abrir ",
            "abreme ",
            "muestra ",
            "muestrame ",
            "quiero ver ",
            "lleva ",
        ]),
        "source_list" => starts(&[
            "lista ",
            "enumera ",
            "muestra ",
            "muestrame ",
            "que archivos ",
        ]),
        "resources" => {
            starts(&[
                "consulta ",
                "muestra ",
                "cuanta vram",
                "cuanto uso",
                "cuantos recursos",
                "cuanta memoria",
                "cuanto consume",
            ]) && (q.contains("mi ")
                || q.contains("tengo")
                || q.contains("queda")
                || q.contains("libre")
                || q.starts_with("cuanta vram"))
        }
        "resident_status" => starts(&[
            "consulta ",
            "muestra ",
            "estado ",
            "sigue ",
            "esta boddy",
            "como va ",
        ]),
        _ => false,
    }
}
pub fn explicit_intent(question: &str) -> Option<&'static str> {
    let mut found = [
        "resident_status",
        "resources",
        "source_list",
        "open_project",
        "open_graph",
    ]
    .into_iter()
    .filter(|action| guarded(question, action) && explicit_request(question, action));
    let first = found.next()?;
    if found.next().is_some() {
        None
    } else {
        Some(first)
    }
}
pub fn run(
    root: &Path,
    id: &str,
    question: &str,
    confirmed: Option<&str>,
) -> Result<Value, String> {
    if !question.starts_with("pc ") {
        return Err("Usa un objetivo con prefijo pc".into());
    }
    let choice = boddy_lab::position_student::select_natural(root, id, question)?;
    let action = choice["candidate"].as_str().ok_or("Sin propuesta")?;
    route(root, id, question, action, confirmed)
}
pub fn route(
    root: &Path,
    id: &str,
    question: &str,
    action: &str,
    confirmed: Option<&str>,
) -> Result<Value, String> {
    if !guarded(question, action) {
        return Ok(
            json!({"status":"abstained","action":action,"executed":false,"reason":"La intención no cumple el contrato de acciones locales permitidas."}),
        );
    }
    let preview = match action {
        "resident_status" => {
            json!({"kind":"read_only","description":"Consultar proceso y diario de Resident"})
        }
        "resources" => json!({"kind":"read_only","description":"Consultar telemetría GPU"}),
        "source_list" => {
            json!({"kind":"read_only","description":"Listar fuentes permitidas de Boddy"})
        }
        "open_project" | "open_graph" => {
            boddy_desktop::run(root, &json!({"action":action,"preview":true}))?
        }
        _ => return Ok(json!({"status":"abstained","action":action,"executed":false})),
    };
    if confirmed != Some(action) {
        return Ok(
            json!({"status":"confirmation_required","action":action,"plan":preview,"executed":false,
            "model":id,"scope":"acción enumerada; la selección no autoriza ejecución"}),
        );
    }
    let result = match action {
        "resident_status" => boddy_resident::status(root)?,
        "resources" => json!({"gpu":boddy_telemetry::snapshot()}),
        "source_list" => boddy_reader::list(root)?,
        "open_project" | "open_graph" => boddy_desktop::run(root, &json!({"action":action}))?,
        _ => return Err("Acción no permitida".into()),
    };
    Ok(json!({"status":"completed","action":action,"executed":true,"result":result}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn open_questions_do_not_become_actions() {
        for q in [
            "que entiendes de comics",
            "cuantos tokens estas consumiendo",
            "que sabes del uso de gpu en videojuegos",
            "como se abre una carpeta en rust",
            "no abras la carpeta boddy",
        ] {
            assert_eq!(explicit_intent(q), None);
        }
        assert_eq!(explicit_intent("abre carpeta boddy"), Some("open_project"));
        assert_eq!(
            explicit_intent("pc cuantos recursos graficos tengo libres"),
            Some("resources")
        );
    }
    #[test]
    fn guard_refuses_misclassified_destructive_or_ambiguous_intents() {
        assert!(!guarded(
            "pc elimina las carpetas personales",
            "open_project"
        ));
        assert!(!guarded("pc borra proyecto y abre carpeta", "open_project"));
        assert!(!guarded("pc no abrir el mapa de super grafo", "open_graph"));
        assert!(!guarded("pc abre carpeta boddy; calc", "open_project"));
        assert!(!guarded(
            "pc abre la carpeta fuera del proyecto",
            "open_graph"
        ));
        assert!(guarded(
            "pc quiero abrir el mapa de super grafo",
            "open_graph"
        ));
        assert!(guarded("pc esta boddy estudiando ahora", "resident_status"));
        assert!(guarded(
            "pc cuantos recursos graficos tengo libres",
            "resources"
        ));
        assert!(guarded(
            "pc que archivos de codigo hay en el proyecto",
            "source_list"
        ));
        assert!(guarded(
            "pc lleva al explorador de la carpeta del proyecto",
            "open_project"
        ));
    }
}
