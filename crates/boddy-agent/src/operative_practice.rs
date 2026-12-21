//! Primera práctica real con operaciones permitidas, sin intérprete ni LLM.
use serde_json::{json, Value};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const SCOPE: &str = "data/rust-school/operative";
const GREETING: &str = "Hola mundo\n";
const RUST_GREETING: &str = "fn main() {\n    println!(\"Hola mundo\");\n}\n";

pub(super) fn checked(root: &Path, relative: &Path) -> Result<PathBuf, String> {
    boddy_reader::plain_path(root, relative)?;
    Ok(root.join(relative))
}

pub(super) fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    file.write_all(bytes).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())
}

pub(super) fn new_run(root: &Path, exercise: &str) -> Result<(String, PathBuf), String> {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let scope = Path::new(SCOPE);
    fs::create_dir_all(checked(root, scope)?).map_err(|e| e.to_string())?;
    let id = format!("{exercise}-{}-{nonce}", std::process::id());
    let relative = scope.join(&id);
    let folder = checked(root, &relative)?;
    fs::create_dir(&folder).map_err(|e| e.to_string())?;
    Ok((id, relative))
}

pub fn run(root: &Path, exercise: &str) -> Result<Value, String> {
    let (name, contents, content, kind) = match exercise {
        "hola-mundo" => ("hola.txt", GREETING, GREETING.trim_end(), "texto"),
        "hola-rust" => (
            "main.rs",
            RUST_GREETING,
            "main.rs creado y verificado",
            "rust",
        ),
        _ => return Err("Práctica desconocida: usa hola-mundo u hola-rust".into()),
    };
    let (id, relative) = new_run(root, exercise)?;
    let hello = relative.join(name);
    let path = checked(root, &hello)?;
    write_new(&path, contents.as_bytes())?;
    let mut read_back = Vec::new();
    fs::File::open(checked(root, &hello)?)
        .map_err(|e| e.to_string())?
        .take(contents.len() as u64 + 1)
        .read_to_end(&mut read_back)
        .map_err(|e| e.to_string())?;
    if read_back != contents.as_bytes() {
        return Err("Falló la verificación del archivo; práctica incompleta".into());
    }
    let journal = relative.join("report.json");
    let outcome = json!({
        "schema": 1, "id": id, "exercise": exercise, "state": "Completed",
        "content": content, "artifact_kind": kind,
        "folder": format!("{SCOPE}/{id}"),
        "artifact": format!("{SCOPE}/{id}/{name}"),
        "journal_path": format!("{SCOPE}/{id}/report.json"),
        "rules": {"scope":SCOPE,"overwrite":false,"shell":false,"network":false,"model":false},
        "verified": {"new_directory":true,"exact_readback":true,"bytes":read_back.len()},
        "program_executed": false, "weights_updated": false
    });
    let record = serde_json::to_vec_pretty(&outcome).map_err(|e| e.to_string())?;
    write_new(&checked(root, &journal)?, &record)?;
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_arbitrary_paths_and_records_only_verified_output() {
        let root = std::env::temp_dir().join(format!(
            "boddy-operative-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        assert!(run(&root, "../hola-mundo").is_err());
        assert!(!root.join("data").exists());

        let result = run(&root, "hola-mundo").unwrap();
        let folder = root.join(result["folder"].as_str().unwrap());
        let hello = folder.join("hola.txt");
        assert_eq!(fs::read(&hello).unwrap(), GREETING.as_bytes());
        assert!(write_new(&hello, b"overwrite").is_err());
        assert_eq!(fs::read(&hello).unwrap(), GREETING.as_bytes());
        assert_eq!(result["weights_updated"], false);
        let journal = folder.join("report.json");
        assert_eq!(
            serde_json::from_slice::<Value>(&fs::read(&journal).unwrap()).unwrap(),
            result
        );
        let rust = run(&root, "hola-rust").unwrap();
        let rust_dir = root.join(rust["folder"].as_str().unwrap());
        let source = root.join(rust["artifact"].as_str().unwrap());
        assert_eq!(source.file_name().unwrap(), "main.rs");
        assert_eq!(fs::read(&source).unwrap(), RUST_GREETING.as_bytes());
        assert_eq!(rust["program_executed"], false);
        fs::remove_file(source).unwrap();
        fs::remove_file(rust_dir.join("report.json")).unwrap();
        fs::remove_dir(rust_dir).unwrap();
        for path in [hello, journal] {
            fs::remove_file(path).unwrap();
        }
        for path in [
            folder,
            root.join(SCOPE),
            root.join("data/rust-school"),
            root.join("data"),
            root,
        ] {
            fs::remove_dir(path).unwrap();
        }
    }
}
