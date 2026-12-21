//! Selección de contexto del host. El motor no obtiene acceso a archivos.
use serde_json::{json, Value};
use std::path::Path;

pub fn respond(
    root: &Path,
    request: &Value,
    extra: Option<&str>,
    generate: impl FnOnce(&Value, Option<&str>) -> Result<Value, String>,
) -> Result<Value, String> {
    match request.get("use_library") {
        None | Some(Value::Bool(false)) => return generate(request, extra),
        Some(Value::Bool(true)) => {}
        Some(_) => return Err("use_library debe ser booleano".into()),
    }

    let scope = match request.get("library_scope") {
        None => "project",
        Some(Value::String(scope)) if matches!(scope.as_str(), "project" | "private") => scope,
        Some(_) => return Err("library_scope debe ser project o private".into()),
    };
    let private = root.join("data/private");
    let library_root = if scope == "private" {
        // El lector de Biblioteca comprueba también los componentes dentro de este directorio.
        boddy_reader::plain_path(root, Path::new("data/private"))?;
        &private
    } else {
        root
    };

    let latest = request["messages"]
        .as_array()
        .and_then(|messages| messages.last())
        .filter(|message| message["role"] == "user")
        .and_then(|message| message["content"].as_str())
        .map(str::trim)
        .filter(|question| !question.is_empty())
        .ok_or("Falta la pregunta actual para consultar la Biblioteca")?;
    // El buscador documental admite hasta 256 bytes. No recortamos el mensaje del chat.
    let mut end = latest.len().min(256);
    while !latest.is_char_boundary(end) {
        end -= 1;
    }
    let packet = boddy_library::command(
        library_root,
        &json!({"action":"context","query":&latest[..end],"budget_bytes":1024}),
    )?;
    let context = packet["context"]
        .as_str()
        .ok_or("Falta contexto documental")?;
    let refs = packet["references"]
        .as_array()
        .ok_or("Faltan referencias documentales")?;
    let mut response = if refs.is_empty() && extra.is_none() {
        boddy_inference::chat_without_library_match(request)?
    } else {
        let combinado = match extra {
            Some(extra) => format!(
                "{context}
{extra}"
            ),
            None => context.to_string(),
        };
        generate(request, Some(&combinado))?
    };
    let sources: Vec<_> = refs
        .iter()
        .map(|source| {
            json!({
                "id":source["id"],"title":source["title"],"path":source["path"],
                "from_line":source["from_line"],"to_line":source["to_line"],
                "truncated":source["truncated"]
            })
        })
        .collect();
    response["library"] = json!({
        "scope":scope, "status":if refs.is_empty() {"no_match"} else {"provided"},
        "sources":sources, "context_bytes":packet["context_bytes"],
        "query_truncated":end < latest.len(), "semantic_review":"not_evaluated"
    });
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn disabled_does_not_access_the_library() {
        let reply = respond(
            Path::new("ruta-inexistente-boddy"),
            &json!({"use_library":false,"library_scope":"private","library_context":"no confiable"}),
            None,
            |_, context| {
                assert!(context.is_none());
                Ok(json!({"content":"chat normal"}))
            },
        ).unwrap();
        assert!(reply.get("library").is_none());
    }

    #[test]
    fn private_library_returns_persistent_evidence_or_abstains_without_model() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("boddy-chat-library-{}-{nonce}", std::process::id()));
        let library = root.join("data/private/biblioteca");
        fs::create_dir_all(library.join("decisiones")).unwrap();
        fs::write(
            library.join("categorias.json"),
            r#"{"schema":1,"categories":[{"id":"decisiones","path":"decisiones"}]}"#,
        )
        .unwrap();
        fs::write(library.join("registro.json"), r#"{"schema":1,"cards":[{"id":"bmo-qemu","category":"decisiones","path":"decisiones/qemu.md","title":"BMO QEMU","summary":"Decisión sobre el arranque de BMO","status":"authored_note","tags":["BMO","QEMU"],"related":[],"sources":[]}]}"#).unwrap();
        fs::write(
            library.join("decisiones/qemu.md"),
            "# BMO\n\nQEMU permite repetir pruebas tras reiniciar.\n",
        )
        .unwrap();
        let ask = |question: &str| {
            json!({
                "use_library":true, "library_scope":"private",
                "messages":[{"role":"user","content":question}],
                "library_context":"texto falsificado por la interfaz"
            })
        };
        let found = respond(
            &root,
            &ask("¿Por qué usamos QEMU en BMO?"),
            None,
            |_, context| {
                let context = context.unwrap();
                assert!(context.contains("QEMU permite repetir pruebas"));
                assert!(!context.contains("falsificado"));
                Ok(json!({"content":"Para repetir pruebas tras reiniciar."}))
            },
        )
        .unwrap();
        let absent = respond(&root, &ask("¿Ultramarino?"), None, |_, _| {
            panic!("una búsqueda vacía no llama al motor")
        })
        .unwrap();
        let invalid = respond(
            &root,
            &json!({"use_library":true,"library_scope":"../otro"}),
            None,
            |_, _| panic!("el scope no acepta rutas"),
        );
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(found["library"]["scope"], "private");
        assert_eq!(found["library"]["sources"][0]["id"], "bmo-qemu");
        assert_eq!(found["library"]["sources"][0]["from_line"], 3);
        assert_eq!(absent["library"]["status"], "no_match");
        assert_eq!(absent["usage"]["prompt_tokens"], 0);
        assert!(invalid.is_err());
    }
}
