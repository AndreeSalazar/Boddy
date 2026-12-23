//! Comparación de ramas dramáticas: reglas del grafo y referencias selectivas.
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::Path};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Simulation {
    base: Value,
    actor: String,
    interlocutor: String,
    intencion: String,
    contexto: String,
    referencias: Vec<Reference>,
    ramas: Vec<Branch>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    id: String,
    actor: String,
    interlocutor: String,
    intencion: String,
    contexto: String,
    conducta: Action,
    estado: Approval,
    postura: Position,
    evidencia: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Approval {
    Aprobada,
    Hipotesis,
    Rechazada,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Position {
    Respalda,
    Contradice,
}
#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Action {
    Permanece,
    SeRetira,
    Explica,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Branch {
    id: String,
    titulo: String,
    conducta: Action,
    beats: Vec<Value>,
}

fn id(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 48
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
fn valid_text(text: &str, max: usize) -> bool {
    !text.trim().is_empty() && text.len() <= max && !text.chars().any(char::is_control)
}
fn select_refs<'a>(sim: &'a Simulation, branch: &Branch) -> Vec<&'a Reference> {
    sim.referencias
        .iter()
        .filter(|r| {
            matches!(r.estado, Approval::Aprobada)
                && r.actor == sim.actor
                && r.interlocutor == sim.interlocutor
                && r.intencion == sim.intencion
                && r.contexto == sim.contexto
                && r.conducta == branch.conducta
        })
        .collect()
}
fn offsets(action: Action) -> (&'static str, &'static str) {
    match action {
        Action::Permanece => (
            "La conversación puede seguir porque ambos permanecen presentes.",
            "El silencio puede sentirse como espacio o como distancia; la escena no establece cuál.",
        ),
        Action::SeRetira => (
            "Se corta el intercambio inmediato y la respuesta se desplaza a una escena futura.",
            "La retirada puede leerse como límite o evasión; depende de lo que ocurra después.",
        ),
        Action::Explica => (
            "La explicación cambia la información disponible si el plan la autoriza.",
            "Una revelación reduce el misterio, pero no garantiza comprensión ni reconciliación.",
        ),
    }
}
fn simulate(
    req: &Value,
    validate: impl Fn(&Value) -> Result<Value, String>,
) -> Result<Value, String> {
    let sim: Simulation =
        serde_json::from_value(req.clone()).map_err(|_| "Simulación: campos inválidos.")?;
    let mut unique = BTreeSet::new();
    let cast = sim.base["escena"]["reparto"]
        .as_array()
        .ok_or("Simulación: falta el reparto base.")?;
    if !(2..=4).contains(&sim.ramas.len())
        || sim.referencias.len() > 24
        || [&sim.actor, &sim.interlocutor, &sim.intencion, &sim.contexto]
            .into_iter()
            .any(|x| !id(x))
        || sim.actor == sim.interlocutor
        || !cast.iter().any(|v| v == &sim.actor)
        || !cast.iter().any(|v| v == &sim.interlocutor)
        || sim.referencias.iter().any(|r| {
            ![&r.id, &r.actor, &r.interlocutor, &r.intencion, &r.contexto]
                .into_iter()
                .all(|x| id(x))
                || !valid_text(&r.evidencia, 320)
                || !unique.insert(r.id.as_str())
        })
    {
        return Err("Simulación: contexto, referencias o ramas fuera de límites.".into());
    }
    unique.clear();
    let mut results = Vec::new();
    let mut supported = Vec::new();
    for branch in &sim.ramas {
        if !id(&branch.id)
            || !unique.insert(branch.id.as_str())
            || !valid_text(&branch.titulo, 120)
            || !(1..=16).contains(&branch.beats.len())
            || !branch.beats.iter().any(|b| {
                b["personaje"] == sim.actor
                    && match branch.conducta {
                        Action::Explica => matches!(b["modo"].as_str(), Some("afirma" | "revela")),
                        _ => b["modo"] == "accion",
                    }
            })
        {
            return Err("Simulación: rama inválida o sin acción correspondiente del actor.".into());
        }
        let mut plan = sim.base.clone();
        plan["escena"]["beats"] = json!(branch.beats);
        let verification = validate(&plan)?;
        let admissible = verification["estado"] == "plan_consistente";
        if !admissible && verification["estado"] != "plan_bloqueado" {
            return Err("La validación de SUPER GRAFO no devolvió un estado conocido.".into());
        }
        let used = select_refs(&sim, branch);
        let count_yes = used
            .iter()
            .filter(|r| matches!(r.postura, Position::Respalda))
            .count();
        let count_no = used
            .iter()
            .filter(|r| matches!(r.postura, Position::Contradice))
            .count();
        let status = match (admissible, count_yes, count_no) {
            (false, _, _) => "bloqueada_por_continuidad",
            (true, 0, 0) => "plausible_sin_referencia_aprobada",
            (true, _, 1..) => "requiere_revision_por_contraevidencia",
            (true, 1.., 0) => {
                supported.push((branch.id.as_str(), count_yes));
                "respaldada_para_este_contexto"
            }
        };
        let impacts = admissible.then(|| {
            let (first, uncertain) = offsets(branch.conducta);
            json!({"consecuencia_dramatica":first,"interpretacion_no_demostrada":uncertain})
        });
        results.push(json!({"id":branch.id,"titulo":branch.titulo,"estado":status,
            "motivos_de_bloqueo":verification["conflictos"],"impactos":impacts,
            "referencias_elegidas":used.iter().map(|r|json!({"id":r.id,"texto":r.evidencia,
                 "por_que":"mismo personaje, interlocutor, intención y contexto; conducta pertinente",
                 "postura":if matches!(r.postura,Position::Respalda){"respalda"}else{"contradice"}})).collect::<Vec<_>>()}));
    }
    supported.sort_by_key(|a| std::cmp::Reverse(a.1));
    let preference = match supported.as_slice() {
        [first, second, ..] if first.1 == second.1 => None,
        [first, ..] => Some(first.0),
        [] => None,
    };
    Ok(
        json!({"schema":1,"estado":"simulacion_comparativa","recomendacion":preference,
        "indicio":if preference.is_some(){"respaldo_contextual_no_determinante"}else{"sin_preferencia_justificada"},
        "metodo":"consecuencias_cualitativas_y_continuidad","canon_modificado":false,
        "ramas":results}),
    )
}

pub fn run(root: &Path, req: &Value) -> Result<Value, String> {
    simulate(req, |plan| boddy_supergrafo::story_scene(root, plan))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn example() -> Value {
        json!({"actor":"a","interlocutor":"b","intencion":"limite","contexto":"privado",
            "base":{"escena":{"reparto":["a","b"]}},
            "referencias":[
                {"id":"ok","actor":"a","interlocutor":"b","intencion":"limite","contexto":"privado",
                "conducta":"permanece","estado":"aprobada","postura":"respalda","evidencia":"A conserva la presencia."},
                {"id":"otro","actor":"a","interlocutor":"c","intencion":"limite","contexto":"privado",
                "conducta":"se_retira","estado":"aprobada","postura":"respalda","evidencia":"Otra relación."},
                {"id":"no","actor":"a","interlocutor":"b","intencion":"limite","contexto":"privado",
                "conducta":"se_retira","estado":"rechazada","postura":"respalda","evidencia":"Borrador descartado."}],
            "ramas":[{"id":"una","titulo":"Permanece","conducta":"permanece","beats":[{"personaje":"a","modo":"accion"}]},
                {"id":"dos","titulo":"Sale","conducta":"se_retira","beats":[{"personaje":"a","modo":"accion"}]}]})
    }
    #[test]
    fn retrieves_only_approved_context_and_can_abstain() {
        let mut req = example();
        let pass = |_: &Value| Ok(json!({"estado":"plan_consistente","conflictos":[]}));
        let report = simulate(&req, pass).unwrap();
        assert_eq!(report["recomendacion"], "una");
        assert_eq!(report["ramas"][0]["referencias_elegidas"][0]["id"], "ok");
        assert_eq!(report["ramas"][1]["referencias_elegidas"], json!([]));
        req["referencias"][0]["postura"] = json!("contradice");
        let report = simulate(&req, pass).unwrap();
        assert!(report["recomendacion"].is_null());
        assert_eq!(
            report["ramas"][0]["estado"],
            "requiere_revision_por_contraevidencia"
        );
        let blocked = simulate(&req, |_| {
            Ok(json!({"estado":"plan_bloqueado","conflictos":[{"codigo":"reserva"}]}))
        })
        .unwrap();
        assert!(blocked["ramas"][0]["impactos"].is_null());
    }
}
