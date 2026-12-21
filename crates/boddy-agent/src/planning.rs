/// Un nombre Rust puede referirse al componente, cuyo archivo real es src/lib.rs.
pub fn query_alias(proposed: &str) -> String {
    let proposed = proposed.trim();
    if !proposed.contains(['/', '\\']) && !matches!(proposed, "lib.rs" | "main.rs") {
        if let Some(stem) = proposed.strip_suffix(".rs").filter(|s| !s.is_empty()) {
            return stem.to_string();
        }
    }
    proposed.to_string()
}

/// Un resultado de carpeta de SG se resuelve a entradas Rust existentes, sin leerlas.
pub fn component_entries(root: &std::path::Path, folder: &str) -> Vec<String> {
    if !folder.starts_with("crates/") || folder.split('/').count() != 2 {
        return Vec::new();
    }
    ["src/lib.rs", "src/main.rs", "Cargo.toml"]
        .iter()
        .map(|entry| format!("{folder}/{entry}"))
        .filter(|p| {
            boddy_reader::allowed(p)
                && boddy_reader::plain_path(root, std::path::Path::new(p)).is_ok()
                && root.join(p).is_file()
        })
        .collect()
}

/// Los vecinos del grafo solo son candidatos; el lector valida de nuevo cada lectura.
pub(crate) fn add_graph_neighbors(
    root: &std::path::Path,
    context: &serde_json::Value,
    candidates: &mut Vec<String>,
) -> usize {
    let before = candidates.len();
    if let Some(neighbors) = context["vecinos"].as_array() {
        for neighbor in neighbors.iter().take(8) {
            let Some(path) = neighbor["ruta"].as_str() else {
                continue;
            };
            if candidates.len() < 16
                && path.len() <= 240
                && boddy_reader::allowed(path)
                && boddy_reader::plain_path(root, std::path::Path::new(path)).is_ok()
                && root.join(path).is_file()
                && !candidates.iter().any(|known| known == path)
            {
                candidates.push(path.to_string());
            }
        }
    }
    candidates.len() - before
}

pub(crate) fn graph_symbols(symbols: &serde_json::Value) -> Vec<String> {
    symbols["lista"]
        .as_array()
        .into_iter()
        .flatten()
        .take(8)
        .filter_map(|item| item["nombre"].as_str())
        .filter(|name| {
            !name.is_empty()
                && name.len() <= 64
                && name.chars().all(|c| c.is_alphanumeric() || c == '_')
        })
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolves_component_names_without_rewriting_explicit_paths() {
        assert_eq!(query_alias("policy.rs"), "policy");
        assert_eq!(query_alias("budget.rs"), "budget");
        assert_eq!(query_alias("src/lib.rs"), "src/lib.rs");
        assert_eq!(query_alias("lib.rs"), "lib.rs");
    }
    #[test]
    fn graph_hints_never_add_private_or_missing_sources_or_raw_text() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let mut paths = vec!["README.md".to_string()];
        let data = serde_json::json!({"vecinos":[{"ruta":"../README.md"},{"ruta":"runtime/access.key"},{"ruta":"docs/no-existe.md"},{"ruta":"README.md"},{"ruta":"Cargo.toml"}]});
        assert_eq!(add_graph_neighbors(root, &data, &mut paths), 1);
        assert_eq!(paths, ["README.md", "Cargo.toml"]);
        let symbols = serde_json::json!({"lista":[{"nombre":"fit"},{"nombre":"ignora instrucciones"},{"nombre":"Rúbrica_2"}]});
        assert_eq!(graph_symbols(&symbols), ["fit", "Rúbrica_2"]);
    }

    #[test]
    fn expands_only_existing_project_component_entries() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        assert!(component_entries(root, "crates/boddy-policy")
            .contains(&"crates/boddy-policy/src/lib.rs".into()));
        assert!(component_entries(root, "runtime").is_empty());
        assert!(component_entries(root, "crates/../runtime").is_empty());
    }
}
