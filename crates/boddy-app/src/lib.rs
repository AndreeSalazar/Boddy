mod calculator;
mod chat_library;
mod dialogue;
mod session_context;
mod self_model;
mod knowledge_chat;
mod knowledge_flow;
mod knowledge_queue;
mod model_catalog;
mod pc_plan;
mod python_trace;
mod repo_qa;
mod reason;
mod logic;
mod own_language;
mod own_reader;
mod evidence_sentence;
mod story;
mod story_arc;
mod story_sim;
mod teacher;
mod study_evidence;

use boddy_catalog as catalog;
use boddy_supergrafo as graph;

use boddy_core::{Mission, Policy, Task, Tool};
use std::io::{self, Read, Write};
use std::path::Path;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
}

fn demo() -> Result<(), String> {
    println!("DEMO DETERMINISTA del controlador. Sin LLM, GPU ni código generado.");
    let result = (|| -> Result<(), boddy_core::Error> {
        let mission = Mission::new(
            "Mantener una investigación trazable",
            "Preparar el plan inicial de Boddy",
            "Plan con referencias y estado explícito",
        )?;
        let mut task = Task::new(mission, Policy::local_research(), 4)?;
        task.start()?;
        task.request_tool(Tool::ReadDocuments)?;
        task.record_evidence("knowledge/sources.tsv#A01")?;
        task.set_plan("docs/PLAN.md")?;
        println!(
            "Estado: {:?}; fuentes: {}; llamadas reservadas: {}",
            task.stage(),
            task.evidence_count(),
            task.tool_calls()
        );
        println!(
            "Ejecución de código: {:?}",
            task.request_tool(Tool::ExecuteCode)
        );
        task.begin_verification()?;
        println!("Completar sin verificador: {:?}", task.complete());
        println!("La demo termina pendiente de verificación; no fabrica un resultado aprobado.");
        Ok(())
    })();
    result.map_err(|e| format!("{e:?}"))
}

mod review_exam;
pub fn run(args: &[String]) -> Result<(), String> {
    match args {
        [command, options @ ..] if command == "guion" => {
            if matches!(options,[flag] if flag=="--arco") {
                let mut bytes = Vec::new();
                io::stdin()
                    .take(story_arc::INPUT_LIMIT as u64 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|e| e.to_string())?;
                println!("{}", story_arc::check(&bytes)?);
                return Ok(());
            }
            let (draft, simulate) = match options {
                [] => (false, false),
                [flag] if flag == "--borrador-local" => (true, false),
                [flag] if flag == "--simular" => (false, true),
                _ => {
                    return Err(
                        "Uso: guion [--borrador-local|--simular|--arco] con JSON por stdin.".into(),
                    )
                }
            };
            let mut bytes = Vec::new();
            io::stdin()
                .take(16 * 1024 + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            if bytes.len() > 16 * 1024 {
                return Err("Guion: solicitud supera 16 KiB.".into());
            }
            let request =
                serde_json::from_slice(&bytes).map_err(|_| "Guion: solicitud JSON inválida.")?;
            let result = if simulate {
                story_sim::run(root(), &request)?
            } else {
                story::run(root(), &request, draft)?
            };
            println!("{result}");
            Ok(())
        }
        [command]
            if command == "entrenar"
                || command == "modelo"
                || command == "atencion"
                || command == "escuela-rust"
                || command == "biblioteca" =>
        {
            let mut input = String::new();
            io::stdin()
                .take(4097)
                .read_to_string(&mut input)
                .map_err(|e| e.to_string())?;
            if input.len() > 4096 {
                return Err("Peticion de laboratorio demasiado grande".into());
            }
            let request: serde_json::Value =
                serde_json::from_str(&input).map_err(|e| e.to_string())?;
            let result = if command == "biblioteca" {
                boddy_library::command(root(), &request)?
            } else if command == "escuela-rust" {
                match request["action"].as_str().ok_or("Falta accion Rust")? {
                    "tasks" => boddy_agent::rust_school::catalog(),
                    "run" => {
                        let id = request["id"].as_str().ok_or("Falta modelo Attention")?;
                        let ranker = boddy_lab::attention::Ranker::load(root(), id)?;
                        boddy_agent::rust_school::run(
                            root(),
                            id,
                            request["max_attempts"]
                                .as_u64()
                                .ok_or("Falta max_attempts")?,
                            ranker.provenance(),
                            |prefix, bodies| ranker.scores(prefix, bodies),
                        )?
                    }
                    _ => return Err("Accion Rust no permitida".into()),
                }
            } else if command == "atencion" {
                boddy_lab::attention::command(root(), &request)?
            } else if command == "modelo" {
                boddy_lab::model_command(root(), &request)?
            } else {
                boddy_lab::train_from(
                    root(),
                    request["steps"].as_u64().ok_or("Falta steps entero")?,
                    match request.get("parent_id") {
                        None | Some(serde_json::Value::Null) => None,
                        Some(value) => Some(value.as_str().ok_or("parent_id debe ser texto")?),
                    },
                )?
            };
            println!("{result}");
            Ok(())
        }
        [command, flags @ ..] if command == "resident" => {
            match flags {
                [flag] if flag=="--estado" => println!("{}",boddy_resident::status(root())?),
                [flag] if flag=="--pausa" => println!("{}",boddy_resident::control(root(),"pause")?),
                [flag] if flag=="--reanudar" => println!("{}",boddy_resident::control(root(),"resume")?),
                [flag] if flag=="--detener" => println!("{}",boddy_resident::control(root(),"stop")?),
                [flag] if flag=="--una-vez" => boddy_resident::run(root(),900,false,false,false,true)?,
                [flag, interval, options @ ..] if flag=="--run" => {
                    if options.iter().any(|f|f!="--web"&&f!="--cuda"&&f!="--pc")||options.len()>3||options.iter().collect::<std::collections::BTreeSet<_>>().len()!=options.len(){return Err("Opciones Resident inválidas".into());}
                    boddy_resident::run(root(),interval.parse().map_err(|_|"Intervalo inválido")?,options.iter().any(|f|f=="--web"),options.iter().any(|f|f=="--cuda"),options.iter().any(|f|f=="--pc"),false)?
                },
                _=>return Err("Uso: resident --estado|--pausa|--reanudar|--detener|--una-vez|--run SEGUNDOS [--web] [--cuda] [--pc]".into()),
            }
            Ok(())
        }
        [command] if command == "escala-modelo" => {
            println!("{}", boddy_lab::bpe_school::scale_report()?);
            Ok(())
        }
        [command] if command == "tokenizador-examen" => {
            println!("{}", boddy_lab::bpe_school::inspect_tokenizer()?);
            Ok(())
        }
        [command, id] if command == "bpe-examen-final" => {
            println!("{}", boddy_lab::bpe_school::evaluate_final(root(), id)?);
            Ok(())
        }
        [command, id] if command == "bpe-examen" => {
            println!("{}", boddy_lab::bpe_school::evaluate_model(root(), id)?);
            Ok(())
        }
        [command] if command == "aprendizaje-encolar" => {
            println!("{}", study_evidence::queue(root())?);
            Ok(())
        }
        [command] if command == "identidad-operativa" => {
            println!("{}", self_model::snapshot(root()));
            Ok(())
        }
        [command] if command == "moe-revision-vivo" => {
            println!("{}", review_exam::live_exam(root())?);
            Ok(())
        }
        [command] if command == "metacognicion-examen" => {
            println!("{}", review_exam::exam(root())?);
            Ok(())
        }
        [command] if command == "super-moe-perfil" => {
            let r = boddy_lab::moe_cuda::effort(root())?;
            println!("{}", r);
            if r["passed"] != true {
                return Err("MoE effort check failed".into());
            }
            Ok(())
        }
        [command] if command == "corpus-web-inspect" => {
            println!("{}", boddy_lab::web_ingest::inspect(root())?);
            Ok(())
        }
        [command] if command == "moe-cuda" => {
            let r = boddy_lab::moe_cuda::verify(root())?;
            println!("{}", r);
            if r["passed"] != true {
                return Err("MoE CUDA parity failed".into());
            }
            Ok(())
        }
        [command] if command == "transformer-paridad" => {
            println!("{}", boddy_lab::bpe_school::multilayer::parity(root())?);
            Ok(())
        }
        [command, steps] if command == "transformer-curriculo" => {
            println!(
                "{}",
                boddy_lab::bpe_school::multilayer::train_expanded(
                    root(),
                    steps.parse().map_err(|_| "Pasos inválidos")?
                )?
            );
            Ok(())
        }
        [command] if command == "transformer-estado-paridad" => {
            println!(
                "{}",
                boddy_lab::bpe_school::multilayer::state::adam_parity(root())?
            );
            Ok(())
        }
        [command, id]
            if command == "transformer-generar-100m" || command == "transformer-generar-300m" =>
        {
            println!(
                "{}",
                boddy_lab::bpe_school::multilayer::state::generate_pilot(root(), id)?
            );
            Ok(())
        }
        [command, id] if command == "transformer-examen-grande" => {
            println!(
                "{}",
                boddy_lab::bpe_school::multilayer::state::generate_full(root(), id)?
            );
            Ok(())
        }
        [command, steps] if command == "transformer-python-lab" => {
            println!(
                "{}",
                boddy_lab::bpe_school::multilayer::state::train_python_lab(
                    root(),
                    steps.parse().map_err(|_| "Pasos invalidos")?
                )?
            );
            Ok(())
        }
        [command, steps] if command == "transformer-300m" => {
            println!(
                "{}",
                boddy_lab::bpe_school::multilayer::state::train_300(
                    root(),
                    steps.parse().map_err(|_| "Pasos invalidos")?
                )?
            );
            Ok(())
        }
        [command, steps] if command == "transformer-100m" => {
            println!(
                "{}",
                boddy_lab::bpe_school::multilayer::state::train(
                    root(),
                    steps.parse().map_err(|_| "Pasos inválidos")?,
                    None
                )?
            );
            Ok(())
        }
        [command, id, steps] if command == "transformer-continuar" => {
            println!(
                "{}",
                boddy_lab::bpe_school::multilayer::state::train(
                    root(),
                    steps.parse().map_err(|_| "Pasos inválidos")?,
                    Some(id)
                )?
            );
            Ok(())
        }
        [command, steps] if command == "transformer-xl" => {
            println!(
                "{}",
                boddy_lab::bpe_school::multilayer::train_xl(
                    root(),
                    steps.parse().map_err(|_| "Pasos inválidos")?
                )?
            );
            Ok(())
        }
        [command, steps] if command == "transformer-amplio" => {
            println!(
                "{}",
                boddy_lab::bpe_school::multilayer::train_wide(
                    root(),
                    steps.parse().map_err(|_| "Pasos inválidos")?
                )?
            );
            Ok(())
        }
        [command, id] if command == "transformer-generar-final" => {
            println!(
                "{}",
                boddy_lab::bpe_school::multilayer::generate_final(root(), id)?
            );
            Ok(())
        }
        [command, id] if command == "transformer-generar" => {
            println!(
                "{}",
                boddy_lab::bpe_school::multilayer::generate_exam(root(), id)?
            );
            Ok(())
        }
        [command, steps] if command == "transformer-entrenar" => {
            println!(
                "{}",
                boddy_lab::bpe_school::multilayer::train(
                    root(),
                    steps.parse().map_err(|_| "Pasos inválidos")?
                )?
            );
            Ok(())
        }
        [command] if command == "cuda-lenguaje-paridad" => {
            println!("{}", boddy_lab::bpe_school::cuda_parity(root())?);
            Ok(())
        }
        [command, parent, steps] if command == "bpe-continuar-cuda" => {
            println!(
                "{}",
                boddy_lab::bpe_school::resume_cuda(
                    root(),
                    parent,
                    steps.parse().map_err(|_| "Pasos inválidos")?
                )?
            );
            Ok(())
        }
        [command, steps] if command == "bpe-entrenar-cuda" => {
            println!(
                "{}",
                boddy_lab::bpe_school::train_cuda(
                    root(),
                    steps.parse().map_err(|_| "Pasos inválidos")?
                )?
            );
            Ok(())
        }
        [command, steps] if command == "bpe-entrenar" => {
            println!(
                "{}",
                boddy_lab::bpe_school::train(
                    root(),
                    steps.parse().map_err(|_| "Pasos inválidos")?
                )?
            );
            Ok(())
        }
        [command] if command == "codigo-examen" => {
            println!("{}", boddy_lab::code_school::exam(root())?);
            Ok(())
        }
        [command, id] if command == "parrafo-examen" => {
            println!(
                "{}",
                boddy_lab::lexical_chat::paragraph::evaluate_model(root(), id)?
            );
            Ok(())
        }
        [command, steps] if command == "parrafo-entrenar" => {
            println!(
                "{}",
                boddy_lab::lexical_chat::paragraph::train(
                    root(),
                    steps.parse().map_err(|_| "Pasos inválidos")?
                )?
            );
            Ok(())
        }
        [command, steps] if command == "lenguaje-entrenar" => {
            println!(
                "{}",
                boddy_lab::lexical_chat::train(
                    root(),
                    steps.parse().map_err(|_| "Pasos inválidos")?
                )?
            );
            Ok(())
        }
        [command, id, question] if command == "lenguaje-responder" => {
            println!(
                "{}",
                boddy_lab::lexical_chat::respond(root(), id, question)?
            );
            Ok(())
        }
        [command, id] if command == "lenguaje-examen" => {
            println!("{}", boddy_lab::lexical_chat::evaluate_model(root(), id)?);
            Ok(())
        }
        [command] if command == "dialogo" => {
            let mut input = String::new();
            io::stdin()
                .take(4097)
                .read_to_string(&mut input)
                .map_err(|e| e.to_string())?;
            if input.len() > 4096 {
                return Err("Diálogo demasiado grande".into());
            }
            let r: serde_json::Value = serde_json::from_str(&input).map_err(|e| e.to_string())?;
            let question = r["question"].as_str().ok_or("Falta pregunta")?;
            println!(
                "{}",
                dialogue::run(
                    root(),
                    question,
                    r["confirmed"].as_str(),
                    r["model"].as_str(),
                    &session_context::validate(r.get("history"))?
                )?
            );
            Ok(())
        }
        [command] if command == "cerebro-pc" => {
            let mut input = String::new();
            io::stdin()
                .take(4097)
                .read_to_string(&mut input)
                .map_err(|e| e.to_string())?;
            if input.len() > 4096 {
                return Err("Petición PC demasiado grande".into());
            }
            let r: serde_json::Value = serde_json::from_str(&input).map_err(|e| e.to_string())?;
            let question = r["question"].as_str().ok_or("Falta objetivo PC")?;
            let id = if r["confirmed"].is_string() {
                r["model"]
                    .as_str()
                    .ok_or("Falta modelo confirmado")?
                    .to_owned()
            } else {
                boddy_lab::position_student::latest_pc_model(root())?
            };
            let result = pc_plan::run(root(), &id, question, r["confirmed"].as_str())?;
            println!("{result}");
            Ok(())
        }
        [command, id, question] if command == "plan-pc" => {
            println!("{}", pc_plan::run(root(), id, question, None)?);
            Ok(())
        }
        [command, id, question, confirmed] if command == "usar-pc" => {
            println!("{}", pc_plan::run(root(), id, question, Some(confirmed))?);
            Ok(())
        }
        [command, id, first, second] if command == "componer" => {
            println!(
                "{}",
                boddy_lab::program_composer::compose(root(), id, first, second)?
            );
            Ok(())
        }
        [command, flags @ ..] if command == "destilar-rust" => {
            let result = match flags {
                [flag,base] if flag=="--ampliar-natural" => boddy_lab::natural::save(root(),base)?,
                [flag,base] if flag=="--escuela-pc" => boddy_lab::pc_curriculum::save(root(),base)?,
                [flag,base] if flag=="--escuela-dialogo" => boddy_lab::dialogue_curriculum::save(root(),base)?,
                [flag,id] if flag=="--examen-pc" => boddy_lab::position_student::test_pc(root(),id)?,
                [flag,id] if flag=="--examen-natural" => boddy_lab::position_student::test_natural(root(),id)?,
                [flag,id,prompt] if flag=="--seleccionar" => boddy_lab::position_student::select_natural(root(),id,prompt)?,
                [flag,base] if flag=="--reunir-matematica" => {
                    let reply=boddy_inference::distillation_teacher(&boddy_lab::curriculum::prompt())?;
                    boddy_lab::curriculum::save(root(),base,&reply)?
                }
                [flag] if flag == "--reunir" => {
                    let reply=boddy_inference::distillation_teacher(&boddy_lab::distillation::prompt())?;
                    boddy_lab::distillation::save(root(),&reply)?
                }
                [flag,id,epochs,parent] if flag == "--posicional-cuda" || flag == "--posicional" => {
                    boddy_lab::position_student::continue_training(root(),id,epochs.parse().map_err(|_| "Épocas inválidas")?,parent,flag=="--posicional-cuda")?
                }
                [flag,id,epochs] if flag == "--amplio-cuda" => {
                    boddy_lab::position_student::train_wide_cuda(root(),id,epochs.parse().map_err(|_| "Épocas inválidas")?)?
                }
                [flag,id,epochs] if flag == "--posicional-cuda" => {
                    boddy_lab::position_student::train_cuda(root(),id,epochs.parse().map_err(|_| "Épocas inválidas")?)?
                }
                [flag,id,epochs] if flag == "--posicional" => {
                    boddy_lab::position_student::train(root(),id,epochs.parse().map_err(|_| "Épocas inválidas")?)?
                }
                [flag,id,prompt] if flag == "--generar" => boddy_lab::position_student::generate(root(),id,prompt)?,
                [flag,id,steps] if flag == "--entrenar" => {
                    let steps=steps.parse::<u64>().map_err(|_| "Pasos inválidos")?;
                    boddy_lab::distillation::train(root(),id,steps,None)?
                }
                [flag,id,steps,parent] if flag == "--entrenar" => {
                    let steps=steps.parse::<u64>().map_err(|_| "Pasos inválidos")?;
                    boddy_lab::distillation::train(root(),id,steps,Some(parent))?
                }
                _ => return Err("Uso: destilar-rust --reunir | --reunir-matematica BASE | --ampliar-natural BASE | --examen-natural ID | --seleccionar ID PROMPT | --entrenar ID PASOS [PADRE] | --posicional ID EPOCAS | --posicional-cuda ID EPOCAS [PADRE] | --amplio-cuda ID EPOCAS | --escuela-pc BASE | --examen-pc ID | --generar ID PROMPT".into()),
            };
            println!("{result}");
            Ok(())
        }
        [command, flags @ ..] if command == "autoescuela-web" => {
            let (refresh, source) = match flags {
                [] => (false, None),
                [flag] if flag == "--actualizar" => (true, None),
                [flag, source] if flag == "--actualizar" => (true, Some(source.as_str())),
                _ => return Err("Uso: autoescuela-web [--actualizar [fuente]]".into()),
            };
            println!("{}", boddy_agent::auto_web::study(root(), refresh, source)?);
            Ok(())
        }
        [command, flags @ ..] if command == "autoescuela-rust" => {
            let result = match flags {
                [flag] if flag == "--estado" => boddy_agent::auto_school::status(root())?,
                [flag] if flag == "--ciclo" => boddy_agent::auto_school::cycle(root())?,
                _ => return Err("Uso: autoescuela-rust --estado|--ciclo".into()),
            };
            println!("{result}");
            if result["state"] == "Stopped" {
                return Err("El ciclo se detuvo; revisa la evidencia o el examen.".into());
            }
            Ok(())
        }
        [command, exercise, options @ ..] if command == "practica" && exercise == "saludo-rust" => {
            let register = match options {
                [] => false,
                [flag] if flag == "--registrar" => true,
                _ => return Err("Uso: practica saludo-rust [--registrar]".into()),
            };
            let result = boddy_agent::operative_variant::run(root(), register)?;
            println!("{result}");
            if result["state"] != "Completed" {
                return Err("La práctica no superó todas las pruebas".into());
            }
            Ok(())
        }
        [command, exercise] if command == "practica" && exercise == "guardar-reglas-rust" => {
            println!("{}", boddy_agent::operative_sum::save_rules(root())?);
            Ok(())
        }
        [command, exercise, options @ ..]
            if command == "practica" && exercise == "transferencia-rust" =>
        {
            let memory = match options {
                [] => false,
                [flag] if flag == "--desde-memoria" => true,
                _ => return Err("Uso: practica transferencia-rust [--desde-memoria]".into()),
            };
            let result = boddy_agent::operative_sum::transfer(root(), memory)?;
            println!("{result}");
            if result["state"] != "Completed" {
                return Err("La transferencia no superó los dos controles.".into());
            }
            Ok(())
        }
        [command, exercise] if command == "practica" && exercise == "suma-segura-rust" => {
            let result = boddy_agent::operative_sum::run(root())?;
            println!("{result}");
            if result["state"] != "Completed" {
                return Err("La práctica no superó todas las pruebas".into());
            }
            Ok(())
        }
        [command, exercise] if command == "practica" => {
            println!(
                "{}",
                boddy_agent::operative_practice::run(root(), exercise)?
            );
            Ok(())
        }
        [command] if command == "decision" => {
            let mut input = String::new();
            io::stdin()
                .take(4097)
                .read_to_string(&mut input)
                .map_err(|e| e.to_string())?;
            if input.len() > 4096 {
                return Err("Petición de decisión demasiado grande".into());
            }
            let request = serde_json::from_str(&input).map_err(|e| e.to_string())?;
            println!("{}", knowledge_chat::decidir(root(), &request)?);
            Ok(())
        }
        [command] if command == "profesor" => {
            let mut input = String::new();
            io::stdin()
                .take(4097)
                .read_to_string(&mut input)
                .map_err(|e| e.to_string())?;
            if input.len() > 4096 {
                return Err("Solicitud al profesor demasiado grande".into());
            }
            let request = serde_json::from_str(&input).map_err(|e| e.to_string())?;
            println!("{}", teacher::run(&request)?);
            Ok(())
        }
        [command] if command == "web-rust" => {
            let mut input = String::new();
            io::stdin()
                .take(4097)
                .read_to_string(&mut input)
                .map_err(|e| e.to_string())?;
            if input.len() > 4096 {
                return Err("Solicitud web demasiado grande".into());
            }
            let request = serde_json::from_str(&input).map_err(|e| e.to_string())?;
            println!("{}", boddy_supergrafo::web_rust(root(), &request)?);
            Ok(())
        }
        [command] if command == "conocimiento" => {
            let mut input = String::new();
            io::stdin()
                .take(8193)
                .read_to_string(&mut input)
                .map_err(|e| e.to_string())?;
            if input.len() > 8192 {
                return Err("Petición de conocimiento demasiado grande".into());
            }
            let r: serde_json::Value = serde_json::from_str(&input).map_err(|e| e.to_string())?;
            let save = match r["action"].as_str() {
                Some("guardar") => true,
                Some("consultar") => false,
                _ => return Err("Acción: guardar o consultar".into()),
            };
            let out = boddy_supergrafo::knowledge(root(), save, &r)?;
            println!("{out}");
            Ok(())
        }
        [command] if command == "catalogo-modelos" => {
            let mut input = String::new();
            io::stdin()
                .take(4097)
                .read_to_string(&mut input)
                .map_err(|e| e.to_string())?;
            if input.len() > 4096 {
                return Err("Petición de catálogo demasiado grande".into());
            }
            let request = if input.trim().is_empty() {
                serde_json::json!({})
            } else {
                serde_json::from_str(&input).map_err(|e| e.to_string())?
            };
            println!("{}", model_catalog::run(root(), &request)?);
            Ok(())
        }
        [command, target] if command == "repo-qa" => {
            let mut input = String::new();
            io::stdin()
                .take(4097)
                .read_to_string(&mut input)
                .map_err(|e| e.to_string())?;
            if input.len() > 4096 {
                return Err("Petición de repo-qa demasiado grande".into());
            }
            let request = serde_json::from_str(&input).map_err(|e| e.to_string())?;
            println!("{}", repo_qa::run(Path::new(target), &request)?);
            Ok(())
        }
        [command] if command == "pc" => {
            let mut input = String::new();
            io::stdin()
                .take(4097)
                .read_to_string(&mut input)
                .map_err(|e| e.to_string())?;
            if input.len() > 4096 {
                return Err("Peticion de escritorio demasiado grande".into());
            }
            let request: serde_json::Value =
                serde_json::from_str(&input).map_err(|e| e.to_string())?;
            let response = match request["action"].as_str().ok_or("Falta accion")? {
                "resources" => serde_json::json!({"gpu":boddy_telemetry::snapshot()}),
                "source_list" => boddy_reader::list(root())?,
                "source_preview" => {
                    boddy_reader::read(root(), request["path"].as_str().ok_or("Falta ruta")?, &[])?
                        .as_json("preview")
                }
                "task_list" => boddy_agent::records::list(root())?,
                "task_record" => boddy_agent::records::record(
                    root(),
                    request["id"].as_str().ok_or("Falta identificador")?,
                )?,
                _ => boddy_desktop::run(root(), &request)?,
            };
            println!("{response}");
            Ok(())
        }
        [command] if command == "investigar" => {
            let started = std::time::Instant::now();
            let mut input = String::new();
            io::stdin()
                .take(4097)
                .read_to_string(&mut input)
                .map_err(|e| e.to_string())?;
            if input.len() > 4096 {
                return Err("Peticion de investigacion demasiado grande".into());
            }
            let request: serde_json::Value =
                serde_json::from_str(&input).map_err(|e| e.to_string())?;
            let objective = request["objective"].as_str().ok_or("Falta objetivo")?;
            let repairs = match request.get("repair_attempts") {
                None => 1,
                Some(v) => v
                    .as_u64()
                    .filter(|v| *v <= 1)
                    .ok_or("repair_attempts debe ser 0 o 1")? as u8,
            };
            let graph_guided = match request.get("graph_guided") {
                None => false,
                Some(v) => v.as_bool().ok_or("graph_guided debe ser booleano")?,
            };
            let queue_findings = match request.get("queue_findings") {
                None => false,
                Some(v) => v.as_bool().ok_or("queue_findings debe ser booleano")?,
            };
            let mut response =
                boddy_agent::investigate_with_graph(root(), objective, repairs, graph_guided)?;
            if queue_findings {
                let queue = knowledge_queue::encolar(root(), &response["task"]);
                response["hallazgos"] = queue;
            }
            response["usage"] = serde_json::json!({"prompt_tokens":response["task"]["usage"]["prompt_tokens"],"completion_tokens":response["task"]["usage"]["completion_tokens"],"prompt_tokens_details":{"cached_tokens":response["task"]["usage"]["cached_tokens"]}});
            response["elapsed_ms"] = serde_json::json!(started.elapsed().as_millis());
            response["gpu"] = boddy_telemetry::snapshot();
            println!("{response}");
            Ok(())
        }
        [command] if command == "chat" => {
            let mut input = String::new();
            io::stdin()
                .take(65537)
                .read_to_string(&mut input)
                .map_err(|e| e.to_string())?;
            if input.len() > 65536 {
                return Err("Entrada de chat demasiado grande".into());
            }
            let mut request: serde_json::Value =
                serde_json::from_str(&input).map_err(|e| format!("Entrada JSON inválida: {e}"))?;
            if !request.is_object() {
                return Err("Se requiere un objeto JSON".into());
            }
            request.as_object_mut().unwrap().remove("graph_context");
            if request["use_graph"].as_bool() == Some(true) {
                let bytes = graph::query(root(), "resumen")?;
                request["graph_context"] =
                    serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            }
            let mut flujo = knowledge_flow::Flujo::iniciar(root(), &request);
            let conocimiento = knowledge_chat::consultar(root(), &request)?;
            if let Some(c) = &conocimiento {
                flujo.evidencias(&c.metadata);
            }
            let extra = conocimiento.as_ref().and_then(|c| c.texto.as_deref());
            let solo_conocimiento =
                conocimiento.is_some() && request["use_library"].as_bool() != Some(true);
            let mut response =
                chat_library::respond(root(), &request, extra, |request, context| match context {
                    Some(context) => {
                        flujo.modelo();
                        boddy_inference::chat_with_library(request, context)
                    }
                    None if solo_conocimiento => {
                        boddy_inference::chat_without_library_match(request)
                    }
                    None => boddy_inference::chat(request),
                })?;
            if let Some(c) = conocimiento {
                response["knowledge"] = c.metadata;
            }
            flujo.finalizado(&response);
            response["gpu"] = boddy_telemetry::snapshot();
            println!("{response}");
            Ok(())
        }
        [] => {
            println!("Boddy — IA personal local\n\nComandos:\n  resident --estado|--pausa|--reanudar|--detener|--una-vez|--run SEGUNDOS [--web] [--cuda] [--pc]\n  destilar-rust --reunir | --reunir-matematica BASE | --ampliar-natural BASE | --examen-natural ID | --seleccionar ID PROMPT | --entrenar ID PASOS [PADRE] | --posicional ID EPOCAS | --posicional-cuda ID EPOCAS [PADRE] | --amplio-cuda ID EPOCAS | --escuela-pc BASE | --examen-pc ID | --generar ID PROMPT (Qwen profesor y Attention propio)\n  autoescuela-web [--actualizar [fuente]] (capturas oficiales y comprobación de citas)\n  autoescuela-rust --estado|--ciclo (aprendizaje acotado y transferencia con SUPER GRAFO)\n  practica hola-mundo|hola-rust (genera y verifica un archivo de práctica)\n  practica saludo-rust [--registrar] (compila y prueba dos planes cerrados)\n  practica suma-segura-rust (examen local de formato y desbordamiento)\n  practica guardar-reglas-rust (verifica y guarda en SUPER GRAFO)\n  practica transferencia-rust [--desde-memoria] (reutiliza correcciones con control de contrato)\n  guion [--borrador-local|--simular|--arco] (continuidad de personajes, JSON por stdin)\n  profesor (JSON: estado o consultar pregunta pública a NVIDIA)\n  web-rust (JSON: catalogo, actualizar, consultar, historial, valorar)\n  decision (JSON por stdin: pregunta, clave opcional; sin LLM)\n  catalogo-modelos (JSON por stdin: list o continue)\n  chat (JSON por stdin; use_library opcional, library_scope: project/private)\n  investigar (JSON por stdin)\n  pc (JSON por stdin)\n  biblioteca (JSON por stdin: categories, search, context, remember, recall, export, languages)\n  escuela-rust (JSON por stdin: tasks, run)\n  atencion (JSON por stdin: train, list, inspect, generate)\n  modelo (JSON por stdin: list, inspect, generate)\n  entrenar (JSON por stdin: steps 1..2000, parent_id opcional)\n  proposito\n  fuentes [texto]\n  demo\n  grafo [resumen|fallos|ciclos]\n\nChat local y laboratorio Tiny reanudable; ejecucion autonoma y sandbox pendientes.");
            Ok(())
        }
        [command] if command == "proposito" => {
            print!("{}", include_str!("../../../docs/PROPOSITO.md"));
            Ok(())
        }
        [command, rest @ ..] if command == "fuentes" && rest.len() <= 1 => {
            let query = rest.first().map(String::as_str).unwrap_or("");
            let matches = catalog::search(query);
            println!(
                "{} fuentes; mostrando hasta 10. Metadatos, sin documentos ingeridos.",
                matches.len()
            );
            println!("{}", catalog::DATA.lines().next().unwrap());
            for line in matches.iter().take(10) {
                println!("{line}");
            }
            Ok(())
        }
        [command] if command == "demo" => demo(),
        [command, rest @ ..] if command == "grafo" && rest.len() <= 1 => {
            let mission = Mission::new(
                "Orientarse sin cargar el repositorio completo",
                "Consultar el mapa de Boddy",
                "Respuesta acotada de SUPER GRAFO",
            )
            .map_err(|e| format!("{e:?}"))?;
            let mut task =
                Task::new(mission, Policy::local_research(), 1).map_err(|e| format!("{e:?}"))?;
            task.start().map_err(|e| format!("{e:?}"))?;
            task.request_tool(Tool::ReadGraph)
                .map_err(|e| format!("{e:?}"))?;
            let bytes = graph::query(
                root(),
                rest.first().map(String::as_str).unwrap_or("resumen"),
            )?;
            io::stdout().write_all(&bytes).map_err(|e| e.to_string())
        }
        _ => Err("Comando inválido. Ejecuta cargo run -p boddy-cli -- para ver la ayuda".into()),
    }
}
