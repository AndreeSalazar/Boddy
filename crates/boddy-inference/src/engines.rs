//! Contrato de los motores conversacionales. El host conserva historial y evidencia.
use crate::{budget, transport};
use serde_json::{json, Value};

pub(crate) trait ChatBackend {
    fn identity(&self) -> Result<Identity, String>;
    fn context_capacity(&self) -> Result<usize, String>;
    fn count_prompt(&self, messages: &Value) -> Result<usize, String>;
    fn complete(&self, body: &Value) -> Result<Value, String>;
}

pub(crate) struct Identity {
    pub id: String,
    pub alias: String,
    pub label: String,
}
pub(crate) const DEFAULT_ID: &str = "qwen2.5-coder-7b";
pub(crate) fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 48
        && s.as_bytes()[0].is_ascii_lowercase()
        && s.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'_')
        })
}
fn identity_from(models: &Value) -> Result<Identity, String> {
    let entries = models["data"]
        .as_array()
        .filter(|v| v.len() == 1)
        .ok_or("Se requiere un único modelo activo")?;
    let alias = entries[0]["id"]
        .as_str()
        .ok_or("El motor no informó el ID")?;
    let id = if alias == "boddy-1.0" {
        DEFAULT_ID
    } else {
        alias
            .strip_prefix("boddy-")
            .filter(|s| valid_id(s))
            .ok_or("El motor no está identificado por el lanzador local de Boddy")?
    };
    let label = if id == DEFAULT_ID {
        "Qwen2.5-Coder-7B-Instruct Q4_K_M"
    } else {
        id
    };
    Ok(Identity {
        id: id.into(),
        alias: alias.into(),
        label: label.into(),
    })
}

pub(crate) struct LlamaCpp;
impl ChatBackend for LlamaCpp {
    fn identity(&self) -> Result<Identity, String> {
        identity_from(&transport::models()?)
    }
    fn context_capacity(&self) -> Result<usize, String> {
        capacity(&transport::props()?)
    }
    fn count_prompt(&self, messages: &Value) -> Result<usize, String> {
        let template = transport::post("/apply-template", &json!({"messages":messages}))?;
        let prompt = template["prompt"]
            .as_str()
            .ok_or("El motor no devolvió la plantilla")?;
        let result = transport::post(
            "/tokenize",
            &json!({"content":prompt,"add_special":false,"parse_special":true}),
        )?;
        Ok(result["tokens"]
            .as_array()
            .ok_or("El motor no devolvió tokens")?
            .len())
    }
    fn complete(&self, body: &Value) -> Result<Value, String> {
        transport::post("/v1/chat/completions", body)
    }
}
pub(crate) fn capacity(props: &Value) -> Result<usize, String> {
    props["default_generation_settings"]["n_ctx"]
        .as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| *n >= 512)
        .map(|n| n.min(budget::CONTEXT_CAPACITY))
        .ok_or_else(|| "El motor no publicó una capacidad de contexto válida".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_unknown_services_and_preserves_the_old_alias() {
        assert_eq!(
            identity_from(&json!({"data":[{"id":"boddy-1.0"}]}))
                .unwrap()
                .id,
            DEFAULT_ID
        );
        assert_eq!(
            identity_from(&json!({"data":[{"id":"boddy-local-2"}]}))
                .unwrap()
                .id,
            "local-2"
        );
        assert!(identity_from(&json!({"data":[{"id":"otro"}]})).is_err());
        assert!(identity_from(&json!({"data":[{"id":"boddy-../otro"}]})).is_err());
    }
}
