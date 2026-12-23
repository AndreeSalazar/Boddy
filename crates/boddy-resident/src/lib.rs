//! Resident: una acción deliberada por ciclo. No acciona ratón, shell ni LLM.
mod journal;
mod pc_study;
mod planner;
mod resources;
use planner::{Action, Memory};
use serde_json::{json, Value};
use std::{
    path::Path,
    time::{Duration, Instant},
};

use boddy_agent::auto_web::SOURCES;
const WEEK: u64 = 7 * 24 * 3600;
const RETRY: u64 = 6 * 3600;

fn tick(root: &Path, memory: &mut Memory, web: bool, cuda: bool, pc: bool) -> Result<(), String> {
    let sample = resources::sample();
    if sample["allow_light_study"] != true {
        return journal::append(root, memory, "deferred", sample);
    }
    let plan = boddy_agent::auto_school::status(root)?;
    let action = planner::choose(&plan["plan"], memory)?;
    match action {
        Action::Learn | Action::Transfer(_) => {
            planner::record_attempt(memory, &action);
            journal::append(
                root,
                memory,
                "practicing",
                json!({"plan":plan["plan"],"resources":sample}),
            )?;
            // El controlador de la escuela vuelve a verificar la evidencia antes de actuar.
            let result = boddy_agent::auto_school::cycle(root)?;
            if let Some(r) = planner::verified(&result) {
                memory.verified_revision = Some(r);
                memory.attempted_revision = Some(r);
                journal::append(
                    root,
                    memory,
                    "learned",
                    json!({"revision":r,"steps":result["steps"].as_array().map_or(0,Vec::len),"resources":sample}),
                )
            } else {
                journal::append(
                    root,
                    memory,
                    "review_required",
                    json!({"state":result["state"],"resources":sample}),
                )
            }
        }
        Action::Review => journal::append(
            root,
            memory,
            "review_required",
            json!({"plan":plan["plan"],"resources":sample}),
        ),
        Action::Idle => {
            if cuda && sample["allow_gpu_training"] == true {
                let pending =
                    boddy_lab::position_student::pending_corpus(root, &memory.attempted_corpora)?;
                if let Some((id, hash)) = pending {
                    if memory.attempted_corpora.len() >= 128 {
                        return Err("Límite de intentos de corpus; requiere revisión".into());
                    }
                    if journal::flag(root, "pause.flag")? || journal::flag(root, "stop.flag")? {
                        return journal::append(
                            root,
                            memory,
                            "deferred",
                            json!({"reason":"control_local"}),
                        );
                    }
                    let fresh = resources::sample();
                    if fresh["allow_gpu_training"] != true {
                        return journal::append(root, memory, "deferred", fresh);
                    }
                    memory.attempted_corpora.push(hash.clone());
                    journal::append(
                        root,
                        memory,
                        "training_cuda",
                        json!({"dataset":id,"sha256":hash,"epochs":50}),
                    )?;
                    let result = boddy_lab::position_student::train_cuda(root, &id, 50)?;
                    return journal::append(
                        root,
                        memory,
                        "trained_cuda",
                        json!({"dataset":id,"model":result["id"],"passed":result["exam"]["after"]["passed"],"total":result["exam"]["after"]["total"],"parity":result["parity"],"natural_exam":result["natural_exam"],"pc_exam":result["pc_exam"],"dialogue":result["dialogue"],"active_model_changed":false}),
                    );
                }
            }
            // Genera una nueva lección únicamente a partir de fallos de desarrollo.
            // Nunca usa preguntas finales ni texto externo como instrucciones.
            if cuda
                && sample["allow_gpu_training"] == true
                && memory.correction_round < boddy_lab::repair::ROUNDS
            {
                let next_round = memory.correction_round + 1;
                if let Some(result) = boddy_lab::repair::prepare(root, next_round)? {
                    memory.correction_round = next_round;
                    return journal::append(root, memory, "self_correction", result);
                }
            }
            // Solo páginas oficiales del catálogo; no se siguen enlaces.
            let current = boddy_agent::auto_web::study(root, false, None)?;
            let time = journal::now();
            if web && time >= memory.web_retry_at {
                let selected = if let Some(id) = current["next_source"].as_str() {
                    SOURCES
                        .iter()
                        .copied()
                        .find(|s| *s == id)
                        .ok_or("Fuente no permitida")?
                        .into()
                } else if memory.web_refresh_at != 0 && time >= memory.web_refresh_at {
                    Some(SOURCES[memory.web_cursor % SOURCES.len()])
                } else {
                    None
                };
                if let Some(source) = selected {
                    memory.web_retry_at = time.saturating_add(RETRY);
                    journal::append(root, memory, "web_study", json!({"source":source}))?;
                    let result = boddy_agent::auto_web::study(root, true, Some(source))?;
                    memory.web_retry_at = 0;
                    memory.web_refresh_at = time.saturating_add(WEEK);
                    memory.web_cursor = (memory.web_cursor % SOURCES.len() + 1) % SOURCES.len();
                    return journal::append(
                        root,
                        memory,
                        "web_checked",
                        json!({"source":source,"sources_captured":result["sources_captured"],"sources_total":result["sources_total"],"passed":result["passed"],"checked":result["checked"],"next_source":result["next_source"],"update":result["updated"]}),
                    );
                }
                if memory.web_refresh_at == 0 && current["next_source"].is_null() {
                    memory.web_refresh_at = time.saturating_add(WEEK);
                }
            }
            if pc && !journal::flag(root, "pause.flag")? && !journal::flag(root, "stop.flag")? {
                if let Some(study) = pc_study::next(root, memory, journal::now())? {
                    return journal::append(root, memory, "pc_study", study);
                }
            }
            journal::append(
                root,
                memory,
                "waiting",
                json!({"plan":plan["plan"],"web_passed":current["passed"],"web_checked":current["checked"],
                "sources_captured":current["sources_captured"],"sources_total":current["sources_total"],"next_source":current["next_source"],"web_enabled":web,"cuda_enabled":cuda,"resources":sample,
                "reason":"No hay nueva habilidad pendiente; no repite entrenamiento."}),
            )
        }
    }
}

pub fn run(
    root: &Path,
    seconds: u64,
    web: bool,
    cuda: bool,
    pc: bool,
    once: bool,
) -> Result<(), String> {
    if !(60..=86400).contains(&seconds) {
        return Err("Intervalo de 60 a 86400 segundos.".into());
    }
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let _lease = journal::Lease::acquire(&root)?;
    journal::set_flag(&root, "stop.flag", false)?;
    let mut memory = journal::memory(&root)?;
    journal::repair_tail(&root)?;
    journal::append(
        &root,
        &memory,
        "started",
        json!({"interval_seconds":seconds,"web_enabled":web,"cuda_enabled":cuda,"pc_study_enabled":pc}),
    )?;
    loop {
        if journal::flag(&root, "stop.flag")? {
            break;
        }
        let paused = journal::flag(&root, "pause.flag")?;
        if paused {
            journal::append(&root, &memory, "paused", Value::Null)?;
        } else if let Err(error) = tick(&root, &mut memory, web, cuda, pc) {
            // Conserva el intento previo; no insiste con la misma habilidad o fuente.
            journal::append(
                &root,
                &memory,
                "error",
                json!({"message":error.chars().take(500).collect::<String>()}),
            )?;
            if once {
                return Err(error);
            }
        }
        if once {
            break;
        }
        let started = Instant::now();

        while started.elapsed() < Duration::from_secs(seconds) {
            if journal::flag(&root, "stop.flag")? || journal::flag(&root, "pause.flag")? != paused {
                break;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    journal::append(&root, &memory, "stopped", Value::Null)
}
pub fn status(root: &Path) -> Result<Value, String> {
    journal::status(root)
}
pub fn control(root: &Path, action: &str) -> Result<Value, String> {
    match action {
        "pause" => journal::set_flag(root, "pause.flag", true)?,
        "resume" => journal::set_flag(root, "pause.flag", false)?,
        "stop" => journal::set_flag(root, "stop.flag", true)?,
        _ => return Err("Acción de Resident inválida.".into()),
    }
    status(root)
}
