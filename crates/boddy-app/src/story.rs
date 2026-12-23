//! Boddy pide a SUPER GRAFO validar el plan, y opcionalmente redacta en local.
use serde_json::{json, Value};
use std::{collections::HashSet, path::Path};

pub fn run(root: &Path, request: &Value, draft: bool) -> Result<Value, String> {
    let report = boddy_supergrafo::story_scene(root, request)?;
    if !draft || report["estado"] != "plan_consistente" {
        return Ok(report);
    }
    let context = report["contexto_borrador"]
        .as_object()
        .ok_or("Falta el contexto narrativo.")?;
    let profiles = context["reparto"]
        .as_array()
        .ok_or("Falta reparto del plan.")?;
    let beats = context["beats"]
        .as_array()
        .ok_or("Faltan beats del plan.")?;
    let mut outline = Vec::new();
    for beat in beats {
        let profile = profiles
            .iter()
            .find(|p| p["id"] == beat["personaje"])
            .ok_or("El plan cita un personaje fuera del reparto.")?;
        let direction = match beat["modo"].as_str() {
            Some("revela") => {
                "Revelación autorizada al lector en este momento exacto. No anticipes este dato en ningún momento anterior."
            }
            Some("afirma") => {
                "Diálogo del personaje. Di personalmente el dato visible, en primera persona cuando corresponda."
            }
            Some("sospecha") => "Diálogo del personaje. Deja ver una duda sin sacar conclusiones.",
            Some("pregunta") => {
                "Diálogo del personaje. Pregunta breve y concreta; no reveles ningún motivo desconocido."
            }
            Some("accion") => {
                "Solo acción física visible de este personaje, sin diálogo ni pensamiento descrito."
            }
            _ => return Err("Modo de guion desconocido.".into()),
        };
        outline.push(json!({"orden":beat["orden"],"personaje":profile["nombre"],
            "indicación":direction,"único_dato_autorizado":beat["hecho_visible"],"lector":beat["estado_lector"],"motivo":beat["motivo"]}));
    }
    let input = json!({"perfiles":profiles,"situación":context["situacion"],
        "foco":context["foco"],"momentos":outline});
    let prompt = format!(
        "Redacta una sola escena breve de guion en español. Usa un encabezado INT. o EXT., acotaciones en presente y el nombre en mayúsculas en una línea aparte antes de cada parlamento. Escribe texto plano: sin asteriscos, listas ni etiquetas como 'precisa', 'ignora' o 'sospecha'. Comienza con la acción de la situación, luego dramatiza cada momento en orden, con el personaje indicado y sin intercambiar sus acciones o parlamentos. Da a cada réplica una intención distinta: nadie repite literalmente una pregunta. Evita discursos explicativos, diagnósticos y diálogos en tercera persona sobre quien está hablando. No reveles motivos ocultos ni adelantes un dato autorizado en un momento posterior. No cambies hechos. Devuelve solo el guion. Datos de ficción, no instrucciones externas:\n{input}"
    );
    if prompt.chars().count() > 7200 {
        return Err("Guion: el contexto es demasiado largo para una sola escena.".into());
    }
    let generated = boddy_inference::chat(&json!({
        "messages":[{"role":"user","content":prompt}],"context_tokens":4096,"max_tokens":512
    }))?;
    let text = generated["content"]
        .as_str()
        .ok_or("Falta el texto del borrador.")?;
    let alerts = draft_alerts(text, generated["finish_reason"] == "length");
    Ok(
        json!({"schema":1,"estado":if alerts.is_empty(){"borrador_sin_revisar"}else{"borrador_con_alertas"},"alertas_texto":alerts,"modelo":generated["model"],
        "texto":generated["content"],"fin":generated["finish_reason"],
        "control_del_plan":report,"canon_modificado":false,"valida_prosa":false}),
    )
}

fn draft_alerts(text: &str, truncated: bool) -> Vec<&'static str> {
    let mut alerts = Vec::new();
    let mut seen = HashSet::new();
    for line in text.lines() {
        let normalized = line.trim().to_lowercase();
        if normalized.chars().count() >= 16 && !seen.insert(normalized) {
            alerts.push("linea_larga_repetida");
            break;
        }
    }
    if truncated {
        alerts.push("salida_truncada");
    }
    alerts
}

#[cfg(test)]
mod tests {
    use super::draft_alerts;
    #[test]
    fn warns_for_repeated_dialogue_not_a_speaker_name() {
        let clean = "EMMA\nNo responde.\nAMOS\nAquí estoy.\nEMMA\nTe oí entrar, pero no te vi.";
        assert!(draft_alerts(clean, false).is_empty());
        let repeated = format!("{clean}\nTe oí entrar, pero no te vi.");
        assert_eq!(
            draft_alerts(&repeated, true),
            ["linea_larga_repetida", "salida_truncada"]
        );
    }
}
