//! Reconocimiento local acotado de fuentes de los tres proyectos conocidos.
//! Solo nombres de declaraciones, tamaños y huellas: no ejecuta ni envía código.
use crate::planner::Memory;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

const PROJECTS: [(&str, &[&str]); 3] = [
    ("Boddy", &["crates", "gpu", "tools"]),
    (
        "SUPER GRAFO",
        &["ultra-carpetas/src", "carpetas-nucleo/src"],
    ),
    ("Game Engine PlusD", &["crates", "src", "tools"]),
];
const MAX_ENTRIES: usize = 4096;
const MAX_FILES: usize = 1024;
const MAX_BYTES: u64 = 256 * 1024;
const BATCH: usize = 4;
const DAY: u64 = 24 * 3600;

fn allowed_component(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    !n.starts_with('.')
        && !n.chars().any(char::is_control)
        && !matches!(
            n.as_str(),
            "target"
                | "vendor"
                | "third_party"
                | "node_modules"
                | "runtime"
                | "data"
                | "assets"
                | "private"
                | "secrets"
                | "claves"
                | "no incluye"
                | "__pycache__"
        )
        && ![
            "credential",
            "password",
            "secret",
            "apikey",
            "api_key",
            "token",
            "privado",
        ]
        .iter()
        .any(|s| n.contains(s))
}
fn allowed_file(path: &Path) -> bool {
    path.components().all(|c|matches!(c,std::path::Component::Normal(name) if allowed_component(&name.to_string_lossy())))
        &&matches!(path.extension().and_then(|x|x.to_str()),Some("rs"|"py"))
}
fn enumerate(root: &Path, scopes: &[&str]) -> Result<(Vec<PathBuf>, bool), String> {
    let mut pending: Vec<PathBuf> = scopes.iter().map(PathBuf::from).collect();
    let mut out = Vec::new();
    let mut entries = 0;
    let mut bounded = false;
    while let Some(rel) = pending.pop() {
        if boddy_reader::plain_path(root, &rel).is_err() {
            continue;
        }
        let dir = match fs::read_dir(root.join(&rel)) {
            Ok(d) => d,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.to_string()),
        };
        let mut children = Vec::new();
        for e in dir {
            entries += 1;
            if entries > MAX_ENTRIES {
                bounded = true;
                break;
            }
            let e = e.map_err(|e| e.to_string())?;
            let name = e.file_name();
            if !allowed_component(&name.to_string_lossy()) {
                continue;
            }
            let child = rel.join(name);
            if boddy_reader::plain_path(root, &child).is_err() {
                continue;
            }
            let kind = e.file_type().map_err(|e| e.to_string())?;
            if kind.is_dir() {
                children.push(child);
            } else if kind.is_file() && allowed_file(&child) {
                out.push(child);
            }
            if out.len() >= MAX_FILES {
                bounded = true;
                break;
            }
        }
        if bounded {
            break;
        }
        children.sort_by(|a, b| b.cmp(a));
        pending.extend(children);
    }
    out.sort();
    out.dedup();
    Ok((out, bounded))
}
fn declarations(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim_start();
        let line = line
            .strip_prefix("pub ")
            .or_else(|| line.strip_prefix("pub(crate) "))
            .unwrap_or(line);
        let line = line.strip_prefix("async ").unwrap_or(line);
        for prefix in ["fn ", "struct ", "enum ", "trait ", "def ", "class "] {
            if let Some(rest) = line.strip_prefix(prefix) {
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .take(64)
                    .collect();
                if !name.is_empty() && !out.contains(&name) {
                    out.push(name);
                }
                break;
            }
        }
        if out.len() >= 12 {
            break;
        }
    }
    out
}
fn review(root: &Path, path: &Path) -> Result<Option<Value>, String> {
    if !allowed_file(path) || boddy_reader::plain_path(root, path).is_err() {
        return Ok(None);
    }
    let target = root.join(path).canonicalize().map_err(|e| e.to_string())?;
    if !target.starts_with(root) {
        return Ok(None);
    }
    let file = fs::File::open(target).map_err(|e| e.to_string())?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Ok(None);
    }
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return Ok(None);
    };
    if text.contains('\0') {
        return Ok(None);
    }
    Ok(Some(
        json!({"path":path.to_string_lossy().replace('\\',"/"),"sha256":format!("{:x}",Sha256::digest(&bytes)),"bytes":bytes.len(),"declarations":declarations(text)}),
    ))
}

pub fn next(root: &Path, memory: &mut Memory, now: u64) -> Result<Option<Value>, String> {
    let parent = root.parent().ok_or("Falta carpeta de proyectos")?;
    for n in 0..PROJECTS.len() {
        let index = (memory.pc_project % PROJECTS.len() + n) % PROJECTS.len();
        if now < memory.pc_review_at[index] {
            continue;
        }
        let (name, scopes) = PROJECTS[index];
        let relative = Path::new(name);
        if boddy_reader::plain_path(parent, relative).is_err() {
            continue;
        }
        let candidate = parent.join(relative);
        let Ok(project) = candidate.canonicalize() else {
            continue;
        };
        if !project.starts_with(parent) || !project.is_dir() {
            continue;
        }
        let (files, truncated) = enumerate(&project, scopes)?;
        let start = memory.pc_after[index].min(files.len());
        let end = (start + BATCH).min(files.len());
        if start == end {
            memory.pc_after[index] = 0;
            memory.pc_review_at[index] = now.saturating_add(DAY);
            continue;
        }
        let mut reviewed = Vec::new();
        for path in &files[start..end] {
            if let Some(card) = review(&project, path)? {
                reviewed.push(card);
            }
        }
        memory.pc_after[index] = end;
        memory.pc_project = (index + 1) % PROJECTS.len();
        if end == files.len() {
            memory.pc_after[index] = 0;
            memory.pc_review_at[index] = now.saturating_add(DAY);
        }
        return Ok(Some(
            json!({"project":name,"reviewed":reviewed.len(),"sources":reviewed,"cursor":end,
            "catalogued":files.len(),"catalogue_truncated":truncated,"source_text_saved":false,
            "network":false,"executed":false,"weights_updated":false,"method":"lectura local de Rust/Python y mapa de declaraciones; no entrenamiento neuronal"}),
        ));
    }
    Ok(None)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn isolated_study_keeps_only_source_fingerprint_and_names() {
        let parent = std::env::temp_dir().join(format!(
            "boddy-pc-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let root = parent.join("Boddy");
        fs::create_dir(&parent).unwrap();
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("crates")).unwrap();
        fs::write(
            root.join("crates/a.rs"),
            b"fn example() {}\nconst ID: &str = \"fake-not-saved\";",
        )
        .unwrap();
        fs::write(root.join("crates/private_token.py"), b"not read").unwrap();
        let mut m = Memory::default();
        let report = next(&root.canonicalize().unwrap(), &mut m, 1)
            .unwrap()
            .unwrap();
        assert_eq!(report["reviewed"], 1);
        assert_eq!(report["sources"][0]["declarations"], json!(["example"]));
        assert_eq!(report["sources"][0]["sha256"].as_str().unwrap().len(), 64);
        assert!(!report.to_string().contains("fake-not-saved"));
        assert!(!report.to_string().contains("private_token"));
        assert!(next(&root.canonicalize().unwrap(), &mut m, 2)
            .unwrap()
            .is_none());
        fs::remove_file(root.join("crates/a.rs")).unwrap();
        fs::remove_file(root.join("crates/private_token.py")).unwrap();
        fs::remove_dir(root.join("crates")).unwrap();
        fs::remove_dir(root).unwrap();
        fs::remove_dir(parent).unwrap();
    }
    #[test]
    fn scope_ignores_credentials_and_parses_only_names() {
        for path in [
            "private/a.rs",
            "src/.env.py",
            "src/credentials.rs",
            "src/token.py",
            "../escape.rs",
            "src/notes.txt",
            "target/foo.rs",
            "assets/x.py",
        ] {
            assert!(!allowed_file(Path::new(path)), "{path}");
        }
        assert!(allowed_file(Path::new("crates/core/src/lib.rs")));
        assert_eq!(declarations("pub fn calculate(a:u32) {}\nstruct Config { secret: String }\nconst KEY: &str = \"ignored\";\n# def private"),vec!["calculate","Config"]);
    }
}
