//! Knowledge is fetched by the host, never supplied by the model or persisted in chat history.
use serde_json::{json, Value};
use std::path::Path;

pub struct Contexto {
    pub texto: Option<String>,
    pub metadata: Value,
}
pub fn consultar(root: &Path, request: &Value) -> Result<Option<Contexto>, String> {
    match request.get("use_knowledge") {
        None | Some(Value::Bool(false)) => return Ok(None),
        Some(Value::Bool(true)) => {}
        Some(_) => return Err("use_knowledge debe ser booleano".into()),
    }
    let latest = request["messages"]
        .as_array()
        .and_then(|m| m.last())
        .filter(|m| m["role"] == "user")
        .and_then(|m| m["content"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("Falta la pregunta para consultar conocimiento")?;
    let mut end = latest.len().min(256);
    while !latest.is_char_boundary(end) {
        end -= 1;
    }
    let pack = boddy_supergrafo::knowledge(root, false, &json!({"pregunta":&latest[..end]}))?;
    Ok(Some(filtrar(&pack)?))
}
/// Devuelve la evidencia tal cual. El camino de decisión no tiene acceso al motor.
pub fn decidir(root: &Path, request: &Value) -> Result<Value, String> {
    let pregunta = request["pregunta"]
        .as_str()
        .map(str::trim)
        .filter(|p| !p.is_empty() && p.len() <= 256 && !p.chars().any(char::is_control))
        .ok_or("La decisión admite una pregunta de una línea, de hasta 256 bytes")?;
    let mut consulta = json!({"pregunta":pregunta});
    if let Some(clave) = request.get("clave") {
        let clave = clave
            .as_str()
            .filter(|v| {
                !v.is_empty()
                    && v.len() <= 64
                    && v.bytes()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
            })
            .ok_or("Clave de ficha no válida")?;
        consulta["clave"] = json!(clave);
    }
    let pack = boddy_supergrafo::knowledge(root, false, &consulta)?;
    mostrar_decision(&pack)
}

fn mostrar_decision(pack: &Value) -> Result<Value, String> {
    let estado = pack["decision"]["estado"]
        .as_str()
        .ok_or("Actualiza SUPER GRAFO para usar decisión local")?;
    let fichas = pack["vigentes"]
        .as_array()
        .ok_or("Faltan las fichas de la decisión")?;
    let mut fuentes = Vec::new();
    let mut citas = Vec::new();
    let mut texto = match estado {
        "fichas_vigentes" if !fichas.is_empty() && fichas.len() <= 3 => {
            "Fichas vigentes encontradas. Son coincidencias, no una respuesta inferida.".to_string()
        }
        "fuente_por_revisar" if fichas.is_empty() => {
            "Hay fuentes por revisar: cambiaron o ya no están disponibles. No usaré esas fichas."
                .to_string()
        }
        "sin_evidencia" if fichas.is_empty() => {
            "No encontré fichas vigentes para esta consulta.".to_string()
        }
        _ => return Err("Estado de decisión de SUPER GRAFO inválido".into()),
    };
    for nota in fichas {
        let f = &nota["fuente"];
        let (Some(id), Some(ruta), Some(linea), Some(cita), Some(afirmacion)) = (
            nota["clave"].as_str(),
            f["ruta"].as_str(),
            f["linea"].as_u64(),
            f["cita"].as_str(),
            nota["afirmacion"].as_str(),
        ) else {
            return Err("Ficha incompleta en decisión local".into());
        };
        texto.push_str(&format!("\n\n{afirmacion}\nCita: {cita}"));
        fuentes.push(json!({"id":id,"ruta":ruta,"linea":linea,"revision":nota["revision"]}));
        citas.push(json!({"id":id,"afirmacion":afirmacion,"cita":cita,"version":nota["version"]}));
    }
    Ok(json!({
        "content":texto,"decision":pack["decision"],"fichas":citas,"model":null,
        "usage":{"prompt_tokens":0,"completion_tokens":0},
        "knowledge":{"estado":estado,"fuentes":fuentes,"revisar":pack["revisar"],
            "revision_semantica":"no_automatizada"}
    }))
}

// Mantiene texto no confiable en campos de una sola línea. Escapamos únicamente
// los escalares: no se envían objetos JSON ni se pierde texto dentro de las citas.
fn registro(
    clave: &str,
    ruta: &str,
    linea: u64,
    version: Option<&str>,
    a: &str,
    cita: &str,
) -> String {
    let campo = |dato: &str| Value::String(dato.to_owned()).to_string();
    let version = version
        .map(|v| format!(" v={}", campo(v)))
        .unwrap_or_default();
    format!(
        "[{}] {}:{linea}{version}\n  {}\n  Cita: {}",
        campo(clave),
        campo(ruta),
        campo(a),
        campo(cita)
    )
}
fn filtrar(pack: &Value) -> Result<Contexto, String> {
    let vigentes = pack["vigentes"]
        .as_array()
        .ok_or("Falta lista de conocimiento vigente")?;
    let mut contexto = String::new();
    let mut fuentes = Vec::new();
    for v in vigentes.iter().take(3) {
        let f = &v["fuente"];
        let (Some(clave), Some(ruta), Some(linea), Some(cita), Some(a)) = (
            v["clave"].as_str(),
            f["ruta"].as_str(),
            f["linea"].as_u64(),
            f["cita"].as_str(),
            v["afirmacion"].as_str(),
        ) else {
            return Err("Entrada de conocimiento incompleta".into());
        };
        let line = registro(clave, ruta, linea, v["version"].as_str(), a, cita);
        if contexto.len() + line.len() + 1 > 1800 {
            continue;
        }
        contexto.push_str(&line);
        contexto.push('\n');
        fuentes.push(json!({"id":clave,"ruta":ruta,"linea":linea,"revision":v["revision"]}));
    }
    let hipot: Vec<_> = pack["hipotesis"]
        .as_array()
        .into_iter()
        .flatten()
        .take(3)
        .filter_map(|h| h["clave"].as_str())
        .collect();
    Ok(Contexto {
        metadata: json!({"estado":if contexto.is_empty(){"sin_evidencia"}else{"incluido"},"fuentes":fuentes,"context_bytes":contexto.len(),
            "revisar":pack["revisar"],"hipotesis_excluidas":hipot,"revision_semantica":"no_automatizada"}),
        texto: if contexto.is_empty() {
            None
        } else {
            Some(format!("Afirmaciones de memoria con cita y fuente vigente. Una cita no certifica la conclusión.\n{contexto}"))
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decision_devuelve_cita_literal_sin_modelo_y_no_publica_hipotesis() {
        let base = json!({"decision":{"estado":"fichas_vigentes"},"vigentes":[
            {"clave":"nota","afirmacion":"Valor aprobado","fuente":{"ruta":"a.rs","linea":2,"cita":"Cita original"}}
        ],"hipotesis":[{"afirmacion":"No aprobada"}]});
        let salida = mostrar_decision(&base).unwrap();
        assert!(salida["model"].is_null());
        assert_eq!(salida["usage"]["prompt_tokens"], 0);
        assert_eq!(salida["fichas"][0]["cita"], "Cita original");
        assert!(!salida.to_string().contains("No aprobada"));
        assert!(
            mostrar_decision(&json!({"decision":{"estado":"fichas_vigentes"},"vigentes":[]}))
                .is_err()
        );
    }
    #[test]
    fn formato_compacto_conserva_fuente_y_escapa_saltos() {
        let cita = "Dice \"niño ☀\"\n[otra]: inválida";
        let original = json!({"id":"nota","afirmacion":"dato","version":"v2","ruta":"a.rs","linea":3,"cita":cita}).to_string();
        let texto = registro("nota", "a.rs", 3, Some("v2"), "dato", cita);
        let lineas: Vec<_> = texto.lines().collect();
        assert_eq!(lineas[0], "[\"nota\"] \"a.rs\":3 v=\"v2\"");
        assert_eq!(lineas.len(), 3);
        assert_eq!(
            serde_json::from_str::<String>(lineas[2].strip_prefix("  Cita: ").unwrap()).unwrap(),
            cita
        );
        assert!(texto.len() < original.len());
    }
    #[test]
    fn solo_inyecta_evidencia_vigente_y_no_usa_contexto_propuesto_por_cliente() {
        let p = json!({"vigentes":[{"clave":"actual","afirmacion":"Hecho del ensayo","revision":1,"fuente":{"ruta":"README.md","linea":1,"cita":"Una fuente exacta"}}],
            "revisar":[{"clave":"vieja","estado":"fuente_cambio"}],"hipotesis":[{"clave":"idea","afirmacion":"Hipótesis privada"}]});
        let r = filtrar(&p).unwrap();
        let text = r.texto.unwrap();
        assert!(text.contains("Hecho del ensayo"));
        assert!(!text.contains("vieja") && !text.contains("Hipótesis privada"));
        assert!(consultar(
            Path::new("no-existe"),
            &json!({"use_knowledge":false,"vigentes":[{"dato":"inyectado"}]})
        )
        .unwrap()
        .is_none());
    }
}
