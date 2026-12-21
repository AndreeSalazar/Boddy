//! Auditoría local de un arco. El plan editorial y el canon son proyecciones distintas.
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub const INPUT_LIMIT: usize = 256 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Arc {
    titulo: String,
    meta_palabras: u32,
    escena_objetivo: Option<String>,
    hilos: Vec<Thread>,
    escenas: Vec<Scene>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Thread {
    id: String,
    nombre: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scene {
    id: String,
    titulo: String,
    foco: String,
    objetivo: String,
    estado: Approval,
    evidencia: Option<String>,
    depende_de: Vec<String>,
    movimientos: Vec<Move>,
}
#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Approval {
    Planeada,
    Borrador,
    Aprobada,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Move {
    hilo: String,
    tipo: Kind,
}
#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Siembra,
    Eco,
    Resolucion,
}

#[derive(Default)]
struct Trail<'a> {
    start: Option<(usize, &'a str)>,
    end: Option<(usize, &'a str)>,
    echoes: usize,
}
impl<'a> Trail<'a> {
    fn apply(&mut self, kind: Kind, pos: usize, scene: &'a str) -> Option<&'static str> {
        match (kind, self.start, self.end) {
            (Kind::Siembra, None, _) => self.start = Some((pos, scene)),
            (Kind::Siembra, Some(_), _) => return Some("siembra_duplicada"),
            (Kind::Resolucion, None, _) => return Some("resolucion_sin_siembra"),
            (Kind::Eco, None, _) => return Some("eco_sin_siembra"),
            (Kind::Resolucion, _, Some(_)) => return Some("resolucion_duplicada"),
            (Kind::Eco, _, Some(_)) => return Some("eco_tras_resolucion"),
            (Kind::Eco, Some(_), None) => self.echoes += 1,
            (Kind::Resolucion, Some(_), None) => self.end = Some((pos, scene)),
        }
        None
    }
    fn summary(&self) -> Value {
        json!({"estado":match(self.start,self.end){
            (None,_)=>"no_sembrado",(Some(_),None)=>"abierto",_=>"resuelto"},
            "siembra":self.start.map(|(_,id)|id),"ecos":self.echoes,
            "resolucion":self.end.map(|(_,id)|id),
            "distancia_escenas":self.start.zip(self.end).map(|(a,b)|b.0-a.0)})
    }
}

fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 48
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
fn text(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.len() <= max && !s.chars().any(char::is_control)
}

pub fn check(input: &[u8]) -> Result<Value, String> {
    if input.len() > INPUT_LIMIT {
        return Err("Arco: límite de 256 KiB.".into());
    }
    let arc: Arc = serde_json::from_slice(input).map_err(|_| "Arco: JSON o campos inválidos.")?;
    if !text(&arc.titulo, 120)
        || !(1..=2_000_000).contains(&arc.meta_palabras)
        || !(1..=400).contains(&arc.escenas.len())
        || !(1..=128).contains(&arc.hilos.len())
    {
        return Err("Arco: título, meta, escenas o hilos fuera de límite.".into());
    }
    let mut plan = BTreeMap::<&str, Trail>::new();
    let mut canon = BTreeMap::<&str, Trail>::new();
    for h in &arc.hilos {
        if !valid_id(&h.id)
            || !text(&h.nombre, 160)
            || plan.insert(&h.id, Trail::default()).is_some()
        {
            return Err("Arco: hilo inválido o duplicado.".into());
        }
        canon.insert(&h.id, Trail::default());
    }
    let mut positions = BTreeMap::new();
    for (i, s) in arc.escenas.iter().enumerate() {
        if !valid_id(&s.id)
            || !text(&s.titulo, 120)
            || !text(&s.foco, 80)
            || !text(&s.objetivo, 400)
            || s.depende_de.len() > 8
            || s.movimientos.len() > 12
            || positions.insert(s.id.as_str(), i).is_some()
        {
            return Err("Arco: ficha de escena inválida o duplicada.".into());
        }
        let mut used = BTreeSet::new();
        if s.movimientos
            .iter()
            .any(|m| !plan.contains_key(m.hilo.as_str()) || !used.insert(m.hilo.as_str()))
        {
            return Err("Arco: movimiento en hilo desconocido o repetido en la escena.".into());
        }
        used.clear();
        if s.depende_de
            .iter()
            .any(|d| !positions.get(d.as_str()).is_some_and(|&x| x < i) || !used.insert(d.as_str()))
        {
            return Err("Arco: dependencia futura, inexistente o duplicada.".into());
        }
        if s.evidencia.as_deref().is_some_and(|e| !text(e, 400)) {
            return Err("Arco: evidencia de escena inválida.".into());
        }
    }
    let target = arc
        .escena_objetivo
        .as_ref()
        .map(|id| {
            positions
                .get(id.as_str())
                .copied()
                .ok_or("Arco: escena objetivo no encontrada.")
        })
        .transpose()?;
    let mut certified = BTreeSet::new();
    let mut warnings = Vec::new();
    let mut context = Value::Null;
    for (i, s) in arc.escenas.iter().enumerate() {
        if target == Some(i) {
            let sources: Vec<_>=s.depende_de.iter().filter_map(|d|{
                if !certified.contains(d.as_str()){return None;}
                let prior=&arc.escenas[positions[d.as_str()]];
                Some(json!({"escena":d,"evidencia":prior.evidencia,"por_que":"dependencia explícita aprobada anterior"}))
            }).collect();
            // The drafter never sees a future payoff or unapproved text via this packet.
            context = json!({"id":s.id,"foco":s.foco,"objetivo":s.objetivo,
                "referencias_vigentes":sources,
                "dependencias_sin_aprobar":s.depende_de.iter().filter(|d|!certified.contains(d.as_str())).collect::<Vec<_>>()});
        }
        let mut eligible = s.estado == Approval::Aprobada;
        if eligible
            && (s.evidencia.as_deref().map_or(true, |e| e.len() < 16)
                || !s.depende_de.iter().all(|d| certified.contains(d.as_str())))
        {
            warnings.push(json!({"escena":s.id,"capa":"canon","codigo":"aprobacion_sin_evidencia_o_dependencia"}));
            eligible = false;
        }
        for m in &s.movimientos {
            if let Some(code) = plan
                .get_mut(m.hilo.as_str())
                .unwrap()
                .apply(m.tipo, i, &s.id)
            {
                warnings.push(json!({"escena":s.id,"capa":"plan","hilo":m.hilo,"codigo":code}));
                eligible = false;
            }
        }
        if eligible {
            // Commit the complete scene to the in-memory projection only if every move is admissible.
            let mut tentative = Vec::new();
            for m in &s.movimientos {
                let before = &canon[m.hilo.as_str()];
                let mut next = Trail {
                    start: before.start,
                    end: before.end,
                    echoes: before.echoes,
                };
                if let Some(code) = next.apply(m.tipo, i, &s.id) {
                    warnings
                        .push(json!({"escena":s.id,"capa":"canon","hilo":m.hilo,"codigo":code}));
                    eligible = false;
                }
                tentative.push((m.hilo.as_str(), next));
            }
            if eligible {
                for (key, new) in tentative {
                    canon.insert(key, new);
                }
                certified.insert(s.id.as_str());
            }
        }
    }
    let threads: Vec<_> = arc
        .hilos
        .iter()
        .map(|h| {
            json!({"id":h.id,"nombre":h.nombre,
        "plan":plan[h.id.as_str()].summary(),"canon":canon[h.id.as_str()].summary()})
        })
        .collect();
    Ok(
        json!({"schema":1,"estado":if warnings.is_empty(){"arco_consistente"}else{"arco_con_conflictos"},
        "titulo":arc.titulo,"escenas":arc.escenas.len(),"meta_palabras":arc.meta_palabras,
        "escenas_canon":certified.len(),"conflictos":warnings,"hilos":threads,
        "paquete_escena":context,"canon_modificado":false}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Value {
        json!({"titulo":"Muestra","meta_palabras":500000,"escena_objetivo":"tres","hilos":[{"id":"pregunta","nombre":"Pregunta"}],
            "escenas":[
              {"id":"uno","titulo":"Inicio","foco":"A","objetivo":"Abre una pregunta","estado":"aprobada","evidencia":"A deja la llave sobre el mantel.","depende_de":[],"movimientos":[{"hilo":"pregunta","tipo":"siembra"}]},
              {"id":"dos","titulo":"Eco","foco":"B","objetivo":"Regresa la pregunta","estado":"borrador","evidencia":"Esta hipótesis no debe recuperarse.","depende_de":["uno"],"movimientos":[{"hilo":"pregunta","tipo":"eco"}]},
              {"id":"tres","titulo":"Cierre","foco":"A","objetivo":"Paga la promesa","estado":"planeada","depende_de":["uno","dos"],"movimientos":[{"hilo":"pregunta","tipo":"resolucion"}]}]})
    }
    fn run(v: &Value) -> Value {
        check(v.to_string().as_bytes()).unwrap()
    }
    #[test]
    fn does_not_treat_a_planned_payoff_or_draft_as_canon() {
        let mut v = sample();
        let a = run(&v);
        assert_eq!(a["hilos"][0]["plan"]["distancia_escenas"], 2);
        assert_eq!(a["hilos"][0]["canon"]["estado"], "abierto");
        assert_eq!(
            a["paquete_escena"]["referencias_vigentes"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert!(!a.to_string().contains("Esta hipótesis"));
        v["escenas"][2]["estado"] = json!("aprobada");
        v["escenas"][2]["evidencia"] = json!("A entrega la llave en propia mano.");
        assert_eq!(
            run(&v)["conflictos"][0]["codigo"],
            "aprobacion_sin_evidencia_o_dependencia"
        );
        v["escenas"][1]["estado"] = json!("aprobada");
        assert_eq!(run(&v)["hilos"][0]["canon"]["estado"], "resuelto");
    }
    #[test]
    fn rejects_future_reference_and_flags_payoff_without_setup() {
        let mut v = sample();
        v["escenas"][0]["depende_de"] = json!(["tres"]);
        assert!(check(v.to_string().as_bytes()).is_err());
        v["escenas"][0]["depende_de"] = json!([]);
        v["escenas"][0]["movimientos"] = json!([]);
        assert!(
            run(&v)["conflictos"]
                .as_array()
                .unwrap()
                .iter()
                .any(|w| w["codigo"] == "resolucion_sin_siembra")
        );
    }
}
