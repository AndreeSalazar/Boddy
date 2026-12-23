//! Identidad local de Boddy y enrutamiento de intención aprendida.
//! Las frases de personalidad son del host; las citas no son invenciones del modelo.
use boddy_lab::dialogue_curriculum as neural;
use serde_json::{json, Value};
use std::path::Path;

const PERSONA:&str="Soy Boddy, tu compañero local. Soy curioso, directo y un poco juguetón. Prefiero probar antes de afirmar; si no sé algo, lo digo. Mi memoria es SUPER GRAFO y mi escuela vive en Rust y Python.";
fn reply(content: impl Into<String>, model: &str, intent: &str) -> Value {
    json!({"status":"reply","content":content.into(),"model":model,"intent":intent,
        "executed":false,"personality":"boddy-local-v1","free_form_model_generation":false})
}
/// Bilingual social protocol: fixed, truthful host replies; never a PC action.
fn social(q: &str) -> Option<&'static str> {
    match q {
        "hola" | "hola boddy" => Some("¡Hola! Aquí estoy, Eddi. ¿Qué vamos a construir hoy? :3"),
        "sabes rust" | "conoces rust" => Some("Puedo consultar documentación oficial de Rust y verificar ejercicios. Pregúntame sobre ownership, préstamos, traits o manejo de errores."),
        "do you know rust" => Some("I can consult official Rust documentation and verify exercises. Ask me about ownership, borrowing, traits, or error handling."),
        "como estas" | "como estas boddy" | "que tal" | "hola como estas" | "hola boddy como estas" =>
            Some("¡Aquí estoy, Eddi! Listo para conversar, estudiar o construir algo contigo. ¿Qué tienes en mente?"),
        "hello" | "hi" | "hey" | "hello boddy" | "hi boddy" | "good morning" =>
            Some("Hello, Eddi! I'm Boddy, your local companion. What shall we build today?"),
        "how are you" | "how are you boddy" | "hi how are you" | "hello how are you" =>
            Some("I'm here, ready to learn and work with you. What do you have in mind?"),
        "who are you" | "what is your name" | "what s your name" | "tell me your name" =>
            Some("I'm Boddy, your local companion. My core is Rust, and SUPER GRAFO is my knowledge store."),
        "thanks" | "thank you" | "thank you boddy" =>
            Some("You're welcome, Eddi. Let's keep learning together."),
        _=>None,
    }
}
struct Topic {
    alias: &'static [&'static str],
    source: &'static str,
    query: &'static str,
    anchor: &'static str,
    phrase: &'static str,
    summary: &'static str,
}
const TOPICS:&[Topic]=&[
    Topic{alias:&["ownership","propiedad","dueno"],source:"rust-propiedad",query:"ownership rules",anchor:"ownership-rules",phrase:"each value in rust has an owner",summary:"Rust asigna un dueño a cada valor. Cuando el dueño sale de alcance, Rust libera el valor según sus reglas."},
    Topic{alias:&["borrow","prestamo","referencia"],source:"rust-prestamos",query:"one mutable reference",anchor:"the-rules-of-references",phrase:"either one mutable reference",summary:"Puedes tener varias referencias inmutables o una mutable, pero no ambas al mismo tiempo."},
    Topic{alias:&["result","error rust","errores rust"],source:"rust-errores",query:"Result recoverable errors",anchor:"recoverable-errors-with-result",phrase:"enum result<t, e>",summary:"Result representa tanto éxito como fallo recuperable; el código debe manejar el caso adecuado."},
    Topic{alias:&["trait"],source:"rust-traits",query:"trait shared behavior",anchor:"defining-shared-behavior-with-traits",phrase:"trait bounds",summary:"Los traits definen comportamiento compartido y límites para tipos genéricos."},
    Topic{alias:&["lifetime","vida"],source:"rust-vidas",query:"lifetime annotations",anchor:"lifetime-annotation-syntax",phrase:"multiple references",summary:"Las anotaciones de duración expresan relaciones entre referencias; no prolongan su existencia."},
    Topic{alias:&["iterador","iterator"],source:"rust-iteradores",query:"iterator next",anchor:"the-iterator-trait-and-the-next-method",phrase:"fn next(&mut self)",summary:"Un iterador obtiene los siguientes elementos mediante next, que devuelve Option."},
    Topic{alias:&["concurren","send sync"],source:"rust-concurrencia",query:"Send Sync",anchor:"fearless-concurrency",phrase:"concurrency guarantees",summary:"Send y Sync representan garantías al compartir y transferir datos entre hilos."},
    Topic{alias:&["cargo test","pruebas","compila test"],source:"cargo-test",query:"--no-run",anchor:"---no-run",phrase:"compile, but don’t run tests",summary:"cargo test --no-run compila el binario de pruebas sin ejecutar las pruebas."},
    Topic{alias:&["gcd","mcd","divisor","math"],source:"python-math",query:"greatest common divisor",anchor:"math.gcd",phrase:"greatest common divisor",summary:"math.gcd calcula el máximo común divisor de enteros."},
    Topic{alias:&["estadistic","statistics","media"],source:"python-statistics",query:"arithmetic mean",anchor:"statistics.mean",phrase:"sample arithmetic mean",summary:"statistics.mean calcula la media aritmética de los datos."},
    Topic{alias:&["fraction","fraccion","racional"],source:"python-fractions",query:"support rational number arithmetic",anchor:"fractions-rational-numbers",phrase:"rational number arithmetic",summary:"Fraction permite representar números racionales de manera exacta."},
    Topic{alias:&["decimal","precision"],source:"python-decimal",query:"exact decimal floating point arithmetic",anchor:"decimal-decimal-fixed-point-and-floating-point-arithmetic",phrase:"decimal numbers can be represented exactly",summary:"Decimal permite representar números decimales exactamente y controlar precisión y redondeo."},
    Topic{alias:&["bucle","range","control de flujo"],source:"python-tutorial",query:"end point never part generated sequence",anchor:"tut-range",phrase:"end point is never part",summary:"range no incluye el extremo final de la secuencia."},
];
fn lookup(root: &Path, model: &str, intent: &str, q: &str) -> Result<Value, String> {
    let Some(topic) = TOPICS.iter().find(|t| {
        ((intent == "web_rust" && !t.source.starts_with("python"))
            || (intent == "web_python" && t.source.starts_with("python")))
            && t.alias.iter().any(|alias| q.contains(alias))
    }) else {
        return Ok(reply("Dime el tema concreto de Rust o Python y buscaré una fuente oficial. No voy a inventar una explicación.",model,intent));
    };
    // Solo descarga una URL fija del catálogo. Jamás transmite la pregunta ni archivos.
    let refresh = q.contains("internet") || q.contains("actualiza");
    if refresh {
        boddy_agent::auto_web::study(root, true, Some(topic.source))?;
    }
    let citations = boddy_supergrafo::web_rust(
        root,
        &json!({"action":"consultar","fuente":topic.source,"pregunta":topic.query}),
    )?;
    let citation = citations["citas"].as_array().and_then(|rows| {
        rows.iter().find(|r| {
            r["fuente"] == topic.source
                && r["ancla"]
                    .as_str()
                    .is_some_and(|a| a.ends_with(topic.anchor))
                && r["recortada"] == false
                && r["cita"]
                    .as_str()
                    .is_some_and(|s| s.to_lowercase().contains(topic.phrase))
                && r["sha256"]
                    .as_str()
                    .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        })
    });
    match citation {
        Some(c) => Ok(
            json!({"status":"reply","content":format!("{}\nFuente: {}\nRevisión {}.",topic.summary,c["url"].as_str().unwrap_or("fuente local"),c["revision"]),
            "model":model,"intent":intent,"executed":false,"internet_refreshed":refresh,"citation":c,"free_form_model_generation":false}),
        ),
        None => Ok(reply(
            "No encontré una cita suficiente para explicar ese tema con rigor. Lo dejo pendiente.",
            model,
            intent,
        )),
    }
}

/// Explicit writing intent; ambiguous greetings, math and programming do not enter this path.
fn creative_kind(q: &str) -> Option<&'static str> {
    let verb = [
        "inventa", "imagina", "crea", "escribe", "narra", "cuenta", "invent", "imagine", "create",
        "write", "tell",
    ]
    .iter()
    .any(|v| q.split_whitespace().any(|w| w == *v));
    if !verb {
        return None;
    }
    if [
        "parrafo",
        "paragraph",
        "historia",
        "story",
        "escena larga",
        "short story",
        "novela",
        "novel",
    ]
    .iter()
    .any(|s| q.contains(s))
    {
        return Some("paragraph");
    }
    if [
        "escena", "scene", "idea", "juego", "game", "cuento", "misterio", "fantasia",
    ]
    .iter()
    .any(|s| q.contains(s))
    {
        return Some("creative");
    }
    None
}
pub fn run(
    root: &Path,
    question: &str,
    confirmed: Option<&str>,
    model: Option<&str>,
    history: &[Value],
) -> Result<Value, String> {
    if confirmed.is_none() && model.is_none() {
        if let Some(code)=question.strip_prefix("/rastrea-python ").or_else(||question.strip_prefix("/trace-python ")){
            return super::python_trace::run(root,code);
        }
    }
    if confirmed.is_none() && model.is_none() {
        if let Some(code)=super::python_trace::extract(question) {
            return super::python_trace::run(root,code);
        }
    }
    if confirmed.is_none() && model.is_none() {
        if let Some(input) = question.strip_prefix("/logica-json ").or_else(||question.strip_prefix("/logic-json ")) {
            return Ok(super::logic::solve(input));
        }
        if let Some(input) = question.strip_prefix("/logica ").or_else(||question.strip_prefix("/lógica ")).or_else(||question.strip_prefix("/logic ")).or_else(||question.strip_prefix("/razona logica: ")).or_else(||question.strip_prefix("/razona lógica: ")) {
            return Ok(super::logic::natural(input));
        }
    }
    if confirmed.is_none() && model.is_none() {
        if let Some(q)=question.strip_prefix("/python-biblioteca ").or_else(||question.strip_prefix("/python-library ")) {
            let pack = boddy_supergrafo::python_library(root,q)?;
            let rows = pack["matches"].as_array().ok_or("Catalogo Python invalido")?;
            let mut text=String::from("SUPER GRAFO: coincidencias en CPython instalado. No son conclusiones verificadas sobre tu pregunta.");
            if rows.is_empty(){text.push_str("\nNo hay coincidencias vigentes.");}
            for row in rows.iter().take(5) {
                if let (Some(module),Some(symbol),Some(line),Some(doc),Some(quote))=(row["module"].as_str(),row["symbol"].as_str(),row["line"].as_u64(),row["doc_excerpt"].as_str(),row["quote"].as_str()){
                    text.push_str(&format!("\n\n{module}.py:{line} · {symbol}\n{quote}\n{doc}"));
                }
            }
            return Ok(json!({"status":"reply","intent":"python_library","model":"super-grafo-python-biblioteca","content":text,"executed":false,"free_form_model_generation":false,"source_catalog":pack}));
        }
    }
    if confirmed.is_none() && model.is_none() {
        if let Some(q)=question.strip_prefix("/propio ").or_else(||question.strip_prefix("/own ")) {
            return super::own_language::run(root,q);
        }
    }
    if confirmed.is_none() && model.is_none() {
        if let Some(q)=question.strip_prefix("/propio-lee ").or_else(||question.strip_prefix("/own-read ")) {
            let Some((q,c))=q.split_once(" | ") else {
                return Ok(reply("Formato: /propio-lee pregunta | texto de evidencia","boddy-own-reader-host","clarify"));
            };
            return super::own_reader::retrieve(q,c);
        }
        if let Some(q)=question.strip_prefix("/propio-neural-lee ") {
            let Some((q,c))=q.split_once(" | ") else {
                return Ok(reply("Formato: /propio-neural-lee pregunta | texto de evidencia","boddy-own-reader-host","clarify"));
            };
            return super::own_reader::run(root,q,c);
        }
        if let Some(q)=question.strip_prefix("/propio-memoria ").or_else(||question.strip_prefix("/own-memory ")) {
            return super::own_reader::memory(root,q);
        }
    }
    if confirmed.is_none() && model.is_none() {
        if let Some(q)=question.strip_prefix("/super-neuronal ").or_else(||question.strip_prefix("/semantic-python ")) {
            let pack=boddy_supergrafo::python_semantic(root,q)?;
            let rows=pack["matches"].as_array().ok_or("Indice semantico invalido")?;
            let mut text=String::from("SUPER NEURONAL: candidatos semánticos de Python. No son respuestas verificadas.");
            for row in rows.iter().take(5) {
                if let (Some(module),Some(symbol),Some(line),Some(doc))=(row["module"].as_str(),row["symbol"].as_str(),row["line"].as_u64(),row["doc_excerpt"].as_str()){
                    text.push_str(&format!("\n\n{module}.py:{line} · {symbol} (similitud {:.3})\n{doc}",row["similarity"].as_f64().unwrap_or(0.0)));
                }
            }
            return Ok(json!({"status":"reply","content":text,"intent":"semantic_python","model":"super-neuronal-e5","free_form_model_generation":false,"executed":false,"source_catalog":pack,"semantic_verified":false}));
        }
    }
    const HOST_INTENT: &str = "boddy-host-intent-v1";
    if let (Some(action),Some(HOST_INTENT))=(confirmed,model){
        let q=neural::normalize(question)?;
        if super::pc_plan::explicit_intent(&q)!=Some(action){
            return Ok(reply("La confirmación no coincide con una acción explícita.",HOST_INTENT,"abstain"));
        }
        return super::pc_plan::route(root,HOST_INTENT,&q,action,confirmed);
    }
    let creative_mode=question.starts_with("/crear ")||question.starts_with("/create ");
    if confirmed.is_none() && model.is_none() && matches!(question.trim(),"/razona" | "/reason" | "/razona-memoria" | "/reason-memory"){
        return Ok(reply("Claro. ¿Sobre qué tema quieres que razonemos?",HOST_INTENT,"clarify"));
    }
    if confirmed.is_none() && model.is_none() {
        if let Some(q)=question.strip_prefix("/razona-memoria ").or_else(||question.strip_prefix("/reason-memory ")) {
            return super::reason::respond_grounded(root,q,history);
        }
    }
    // Explicit reasoning mode uses local inference, never PC actions.
    if confirmed.is_none() && model.is_none() {
        if let Some(q) = question.strip_prefix("/razona ").or_else(|| question.strip_prefix("/reason ")).or_else(|| question.strip_prefix("razona ")) {
            return super::reason::respond(root, q, true, history);
        }
    }
    // Creative mode is a preference, not a forced intent. Never pass generated text to tools.
    let question = if confirmed.is_none() && model.is_none() {
        question
            .strip_prefix("/crear ")
            .or_else(|| question.strip_prefix("/create "))
            .unwrap_or(question)
    } else {
        question
    };
    if confirmed.is_none() && model.is_none() {
        if let Some(result) = super::calculator::evaluate(question) {
            let text = match result {
                Ok(n) => format!("{n}"),
                Err(e) => e.to_owned(),
            };
            return Ok(reply(text, "boddy-calculator-v1", "calculation"));
        }
        if let Ok(normalized) = neural::normalize(question) {
            if let Some(self_report) = super::self_model::respond(root, &normalized) {
                return Ok(self_report);
            }
            if let Some(level) = boddy_lab::code_school::competence(root, &normalized) {
                return Ok(level);
            }
            if let Some(lesson) = boddy_lab::code_school::answer(&normalized) {
                return Ok(lesson);
            }
            if let Some(content) = social(&normalized) {
                return Ok(reply(content, "boddy-social-host-v1", "social"));
            }
            if let Some(kind) = creative_mode.then(||creative_kind(&normalized)).flatten() {
                let en = normalized
                    .split_whitespace()
                    .any(|w| matches!(w, "write" | "tell" | "invent" | "imagine" | "create"))
                    || boddy_lab::lexical_chat::english(question);
                let draft = if kind == "paragraph" {
                    boddy_lab::lexical_chat::paragraph::respond(root, question, en)
                } else {
                    boddy_lab::lexical_chat::creative(root, question)
                };
                return match draft{
                    Ok(g)=>Ok(json!({"status":"reply","content":format!("{} [Experimental: borrador]",g["text"].as_str().unwrap_or("")),"model":g["model"],"intent":kind,"executed":false,"free_form_model_generation":true,"experimental":true,"verified":false,
                      "tokens":g["tokens"],"ended":g["ended"]})),
                    Err(_)=>Ok(reply("Mi generador local todavía no supera el examen necesario para esa escritura. No voy a inventar que ya la domino.","boddy-router-v2","abstain"))
                };
            }
        }
    }
    // Learned intent is not authority to preempt an open natural question.
    // Normal chat uses explicit host actions only; the LLM is the fallback.
    if confirmed.is_none() && model.is_none() {
        let q=neural::normalize(question).unwrap_or_default();
        if let Some(tokens)=super::reason::token_answer(root,&q){
            return Ok(tokens);
        }
        if let Some(action)=super::pc_plan::explicit_intent(&q){
            return super::pc_plan::route(root,HOST_INTENT,&q,action,None);
        }
        if matches!(q.as_str(),"como va tu estudio"|"como va tu escuela"|"como va tu aprendizaje"|"estado de tu escuela"){
            let state=boddy_resident::status(root)?;
            return Ok(reply(format!("Mi escuela tiene este estado registrado: {}.",state["last_event"]["state"].as_str().unwrap_or("sin verificar")),HOST_INTENT,"learning"));
        }
        if let Some(topic)=TOPICS.iter().find(|t|t.alias.iter().any(|a|q.split_whitespace().any(|w|w==*a)) &&
            (q.contains("rust")&&!t.source.starts_with("python")||q.contains("python")&&t.source.starts_with("python"))){
            return lookup(root,HOST_INTENT,if topic.source.starts_with("python"){"web_python"}else{"web_rust"},&q);
        }
        return super::reason::respond(root,question,false,history);
    }
    let id = match (confirmed, model) {
        (Some(_), Some(m)) => m.to_owned(),
        (Some(_), None) => return Err("Falta alumno de la propuesta".into()),
        _ => neural::latest(root)?,
    };
    let interpreted = neural::interpret(root, &id, question)?;
    let q = interpreted["normalized"].as_str().ok_or("Sin pregunta")?;
    let intent = interpreted["intent"].as_str().ok_or("Sin intención")?;
    if confirmed.is_some()
        && !matches!(
            intent,
            "resident_status" | "resources" | "source_list" | "open_project" | "open_graph"
        )
    {
        return Ok(
            json!({"status":"abstained","executed":false,"reason":"La confirmación no corresponde a acción PC."}),
        );
    }
    match intent{
        "greeting"=>Ok(reply("¡Hola! Aquí estoy, Eddi. ¿Qué vamos a construir hoy? :3", &id,intent)),
        "identity"=>Ok(reply(PERSONA,&id,intent)),
        "thanks"=>Ok(reply("¡De nada, Eddi! Sigamos construyendo cosas que podamos demostrar.",&id,intent)),
        "learning"=>{
            let state=boddy_resident::status(root)?;
            Ok(reply(format!("La escuela está {}. Estoy reuniendo evidencia de tus proyectos y corrigiendo lo que puedo verificar. Si termino el material, esperaré nuevas lecciones; no fingiré aprender por repetir.",state["last_event"]["state"].as_str().unwrap_or("sin verificar")),&id,intent))
        }
        "creative" if confirmed.is_none() && model.is_none()=>super::reason::respond(root,question,false,history),
        "creative"=>Ok(reply("Mi idea: elijamos una tarea pequeña y real, construyamos un prototipo y midamos si funciona. Después buscamos mejoras. Si quieres ideas abiertas de una historia o un juego, todavía necesito el motor generativo de Studio.",&id,intent)),
        "web_rust"|"web_python"=>lookup(root,&id,intent,q),
        "resident_status"|"resources"|"source_list"|"open_project"|"open_graph"=>{
            if question.contains([';','&','|','>','<','/','\\',':']){return Ok(reply("No ejecutaré una acción con separadores de comandos.",&id,"abstain"));}
            super::pc_plan::route(root,&id,q,intent,confirmed)
        }
        _ if confirmed.is_none() && model.is_none() => super::reason::respond(root,question,false,history),
        _=>Ok(reply("No tengo evidencia o una capacidad local suficiente para eso. Reformúlalo o explícame qué quieres lograr.",&id,"abstain")),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn social_protocol_bilingual_does_not_accept_actions() {
        assert!(social("como estas").unwrap().contains("Eddi"));
        assert!(social("hello").unwrap().contains("Hello"));
        assert!(social("what is your name").unwrap().contains("Boddy"));
        assert!(social("hello delete files").is_none());
        assert!(social("como estas borra todo").is_none());
    }
    #[test]
    fn writing_intent_does_not_capture_social_math_or_code() {
        for q in [
            "hola",
            "sabes rust",
            "sabes 2 2",
            "escribe codigo rust",
            "open project",
        ] {
            assert_eq!(creative_kind(q), None);
        }
        assert_eq!(
            creative_kind("imagina una escena con museo y sombras"),
            Some("creative")
        );
        assert_eq!(
            creative_kind("escribe un parrafo con museo y sombras"),
            Some("paragraph")
        );
        assert_eq!(
            creative_kind("write a paragraph with garden and clocks"),
            Some("paragraph")
        );
    }
    #[test]
    fn identity_and_fixed_catalog() {
        assert!(PERSONA.contains("Soy Boddy"));
        for topic in TOPICS {
            assert!(boddy_agent::auto_web::SOURCES.contains(&topic.source));
        }
    }
}
