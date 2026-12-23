//! Registro acotado en runtime/resident, con giro y persistencia de cada decisión.
use crate::planner::Memory;
use serde_json::{json, Value};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const BASE: &str = "runtime/resident";
const LIMIT: u64 = 512 * 1024;
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn path(root: &Path, file: &str) -> Result<PathBuf, String> {
    let relative = Path::new(BASE).join(file);
    boddy_reader::plain_path(root, &relative)?;
    Ok(root.join(relative))
}
pub fn prepare(root: &Path) -> Result<(), String> {
    boddy_reader::plain_path(root, Path::new(BASE))?;
    fs::create_dir_all(root.join(BASE)).map_err(|e| e.to_string())
}
fn read(root: &Path, file: &str, limit: u64) -> Result<Option<Vec<u8>>, String> {
    let p = path(root, file)?;
    let source = match fs::File::open(p) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let mut b = Vec::new();
    source
        .take(limit + 1)
        .read_to_end(&mut b)
        .map_err(|e| e.to_string())?;
    if b.len() as u64 > limit {
        return Err("Registro fuera de límite".into());
    }
    Ok(Some(b))
}
pub fn last(root: &Path) -> Result<Option<Value>, String> {
    for name in ["journal.jsonl", "previous.jsonl"] {
        if let Some(bytes) = read(root, name, LIMIT + 32768)? {
            // Si el proceso está escribiendo, solo se leen las filas completas.
            let end = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |n| n + 1);
            if end != bytes.len() && end == 0 {
                return Err("Registro incompleto; no se repetirá una lección".into());
            }
            let text = std::str::from_utf8(&bytes[..end]).map_err(|e| e.to_string())?;
            if let Some(line) = text.lines().last() {
                let value: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
                if value["schema"] != 1 {
                    return Err("Registro incompatible".into());
                }
                return Ok(Some(value));
            }
        }
    }
    Ok(None)
}
/// Only called under the exclusive lease. Discard an incomplete trailing write,
/// retaining the last synced decision. A completely incomplete journal is blocked by memory().
pub fn repair_tail(root: &Path) -> Result<(), String> {
    if let Some(bytes) = read(root, "journal.jsonl", LIMIT + 32768)? {
        let end = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |n| n + 1);
        if end != bytes.len() {
            if end == 0 {
                return Err("Registro truncado sin decisión anterior".into());
            }
            let p = path(root, "journal.jsonl")?;
            let file = OpenOptions::new()
                .write(true)
                .open(p)
                .map_err(|e| e.to_string())?;
            file.set_len(end as u64).map_err(|e| e.to_string())?;
            file.sync_data().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
pub fn memory(root: &Path) -> Result<Memory, String> {
    match last(root)? {
        Some(v) => serde_json::from_value(v["memory"].clone()).map_err(|e| e.to_string()),
        None => Ok(Memory::default()),
    }
}
pub fn append(root: &Path, memory: &Memory, state: &str, result: Value) -> Result<(), String> {
    prepare(root)?;
    let current = path(root, "journal.jsonl")?;
    if fs::metadata(&current)
        .map(|m| m.len() >= LIMIT)
        .unwrap_or(false)
    {
        let previous = path(root, "previous.jsonl")?;
        if previous.exists() {
            fs::remove_file(&previous).map_err(|e| e.to_string())?;
        }
        fs::rename(&current, &previous).map_err(|e| e.to_string())?;
    }
    let event = json!({"schema":1,"time_unix":now(),"pid":std::process::id(),"state":state,"memory":memory,"result":result});
    let mut bytes = serde_json::to_vec(&event).map_err(|e| e.to_string())?;
    if bytes.len() > 32767 {
        return Err("Evento fuera de límite".into());
    }
    bytes.push(b'\n');
    let mut file = OpenOptions::new()
        .append(true)
        .create(true)
        .open(current)
        .map_err(|e| e.to_string())?;
    file.write_all(&bytes).map_err(|e| e.to_string())?;
    file.sync_data().map_err(|e| e.to_string())
}
pub fn flag(root: &Path, name: &str) -> Result<bool, String> {
    Ok(path(root, name)?.exists())
}
pub fn set_flag(root: &Path, name: &str, set: bool) -> Result<(), String> {
    prepare(root)?;
    let p = path(root, name)?;
    if set {
        OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(p)
            .map_err(|e| e.to_string())?;
    } else {
        match fs::remove_file(p) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(())
}
pub struct Lease {
    path: PathBuf,
    token: Vec<u8>,
}
impl Lease {
    pub fn acquire(root: &Path) -> Result<Self, String> {
        prepare(root)?;
        let path = path(root, "lock.json")?;
        let token = serde_json::to_vec(&json!({"pid":std::process::id(),"started":now()}))
            .map_err(|e| e.to_string())?;
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)
            .map_err(|e| format!("Resident ya iniciado o bloqueo pendiente: {e}"))?;
        if let Err(e) = file.write_all(&token).and_then(|_| file.sync_all()) {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(e.to_string());
        }
        Ok(Self { path, token })
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        if fs::read(&self.path).ok().as_deref() == Some(&self.token) {
            let _ = fs::remove_file(&self.path);
        }
    }
}
pub fn status(root: &Path) -> Result<Value, String> {
    let lock = read(root, "lock.json", 4096)?
        .map(|b| serde_json::from_slice::<Value>(&b))
        .transpose()
        .map_err(|e| e.to_string())?;
    Ok(
        json!({"lock":lock,"paused":flag(root,"pause.flag")?,"stop_requested":flag(root,"stop.flag")?,
        "last_event":last(root)?,"note":"El bloqueo no demuestra por sí solo que el proceso siga vivo."}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lease_and_journal_persist_without_repeating_attempt() {
        let root = std::env::temp_dir().join(format!(
            "boddy-resident-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        {
            let _lease = Lease::acquire(&root).unwrap();
            assert!(Lease::acquire(&root).is_err());
            let m = Memory {
                attempted_revision: Some(7),
                ..Memory::default()
            };
            append(&root, &m, "practicing", Value::Null).unwrap();
            let p = path(&root, "journal.jsonl").unwrap();
            OpenOptions::new()
                .append(true)
                .open(&p)
                .unwrap()
                .write_all(b"{partial")
                .unwrap();
            assert_eq!(memory(&root).unwrap(), m);
            repair_tail(&root).unwrap();
            append(&root, &m, "stopped", Value::Null).unwrap();
            assert_eq!(last(&root).unwrap().unwrap()["state"], "stopped");
            set_flag(&root, "pause.flag", true).unwrap();
            assert!(flag(&root, "pause.flag").unwrap());
            set_flag(&root, "pause.flag", false).unwrap();
        }
        assert!(Lease::acquire(&root).is_ok());
        fs::remove_file(path(&root, "journal.jsonl").unwrap()).unwrap();
        fs::remove_dir(root.join(BASE)).unwrap();
        fs::remove_dir(root.join("runtime")).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
