//! Consume a frozen public corpus produced by Python. No web access, execution,
//! weight updates, or knowledge promotion. Imported dialogue is unverified.
use boddy_transformer::bpe::Bpe;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::Read,
    path::Path,
};
const DIR: &str = "data/cache/python-corpora/v1";
const PINS: &[u8] = include_bytes!("../../../python/sources.lock.json");
const MAX_FILE: usize = 2 * 1024 * 1024;
fn hash(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
fn read(root: &Path, name: &str, cap: usize) -> Result<Vec<u8>, String> {
    let rel = Path::new(DIR).join(name);
    boddy_reader::plain_path(root, &rel)?;
    let file = File::open(root.join(rel)).map_err(|e| e.to_string())?;
    let mut b = Vec::new();
    file.take((cap + 1) as u64)
        .read_to_end(&mut b)
        .map_err(|e| e.to_string())?;
    if b.len() > cap {
        return Err("Web corpus file exceeds budget".into());
    }
    Ok(b)
}
fn string<'a>(v: &'a Value, name: &str) -> Result<&'a str, String> {
    v[name]
        .as_str()
        .ok_or_else(|| format!("Invalid field {name}"))
}
fn number(v: &Value, name: &str) -> Result<u64, String> {
    v[name]
        .as_u64()
        .ok_or_else(|| format!("Invalid number {name}"))
}
fn normalize(q: &str) -> String {
    q.to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
fn fingerprint(q: &str, a: &str) -> String {
    let mut h = Sha256::new();
    h.update(q.as_bytes());
    h.update([0]);
    h.update(a.as_bytes());
    format!("{:x}", h.finalize())
}
struct Row {
    q: String,
    a: String,
    source: String,
}
fn parse_split(
    data: &[u8],
    split: &str,
    manifest: &Value,
    pins: &Value,
    seen: &mut BTreeSet<String>,
) -> Result<Vec<Row>, String> {
    let meta = &manifest["splits"][split];
    if number(meta, "bytes")? != data.len() as u64 || string(meta, "sha256")? != hash(data) {
        return Err("Corpus SHA or length mismatch".into());
    }
    let text = std::str::from_utf8(data).map_err(|e| e.to_string())?;
    let sources = pins["sources"].as_array().ok_or("Missing source pins")?;
    let mut rows = Vec::new();
    for line in text.lines() {
        if line.len() > 4096 || rows.len() >= 512 {
            return Err("Corpus row count/size limit".into());
        }
        let r: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
        let q = string(&r, "q")?;
        let a = string(&r, "a")?;
        let source = string(&r, "source_id")?;
        let pin = sources
            .iter()
            .find(|p| p["id"] == source)
            .ok_or("Unpinned source")?;
        if string(&r, "status")? != "unverified"
            || r["revision"] != pin["revision"]
            || r["license"] != pin["license"]
            || r["license"] != "apache-2.0"
            || string(&r, "kind")? != format!("dialogue_{}", string(pin, "lang")?)
            || number(&r, "row_index")? >= 4096
            || !(8..=512).contains(&q.len())
            || !(16..=1024).contains(&a.len())
            || q.contains('\0')
            || a.contains('\0')
        {
            return Err("Invalid external corpus row".into());
        }
        let fp = fingerprint(q, a);
        if string(&r, "sha256")? != fp {
            return Err("Row fingerprint mismatch".into());
        }
        let expected = if u32::from_str_radix(&fp[..8], 16).map_err(|e| e.to_string())? % 5 == 0 {
            "held"
        } else {
            "train"
        };
        if split != expected || !seen.insert(normalize(q)) {
            return Err("Split mismatch or duplicate prompt".into());
        }
        rows.push(Row {
            q: q.into(),
            a: a.into(),
            source: source.into(),
        });
    }
    if rows.is_empty() || rows.len() as u64 != number(meta, "rows")? {
        return Err("Corpus row count mismatch".into());
    }
    Ok(rows)
}
pub fn inspect(root: &Path) -> Result<Value, String> {
    let manifest: Value =
        serde_json::from_slice(&read(root, "manifest.json", 16384)?).map_err(|e| e.to_string())?;
    let pins: Value = serde_json::from_slice(PINS).map_err(|e| e.to_string())?;
    if manifest["schema"] != 1
        || manifest["status"] != "unverified"
        || manifest["source_pins_sha256"] != hash(PINS)
        || pins["schema"] != 1
    {
        return Err("Unrecognized source manifest".into());
    }
    let mut seen = BTreeSet::new();
    let train = parse_split(
        &read(root, "train.jsonl", MAX_FILE)?,
        "train",
        &manifest,
        &pins,
        &mut seen,
    )?;
    let held = parse_split(
        &read(root, "held.jsonl", MAX_FILE)?,
        "held",
        &manifest,
        &pins,
        &mut seen,
    )?;
    let mut counts = BTreeMap::<String, usize>::new();
    for r in train.iter().chain(&held) {
        *counts.entry(r.source.clone()).or_default() += 1;
    }
    for (source, count) in &counts {
        if manifest["sources"][source]["accepted"] != *count {
            return Err("Source totals mismatch".into());
        }
    }
    let expected_sources = pins["sources"]
        .as_array()
        .ok_or("Missing source pins")?
        .len();
    if counts.len() != expected_sources {
        return Err("Missing source".into());
    }
    let corpus: Vec<_> = train
        .iter()
        .flat_map(|r| [r.q.as_str(), r.a.as_str()])
        .collect();
    let bpe = Bpe::train(&corpus, 2400).map_err(str::to_owned)?;
    let mut roundtrip = 0;
    let mut train_tokens = 0;
    let mut held_tokens = 0;
    for (rows, tokens) in [(&train, &mut train_tokens), (&held, &mut held_tokens)] {
        for text in rows.iter().flat_map(|r| [r.q.as_str(), r.a.as_str()]) {
            let ids = bpe.encode(text).map_err(str::to_owned)?;
            if bpe.decode(&ids).map_err(str::to_owned)? != text {
                return Err("Token roundtrip failure".into());
            }
            *tokens += ids.len();
            roundtrip += 1;
        }
    }
    Ok(
        json!({"passed":true,"source_counts":counts,"train_rows":train.len(),"held_rows":held.len(),"train_tokens":train_tokens,"held_tokens":held_tokens,"vocab":bpe.vocab(),"roundtrips":roundtrip,"train_held_prompt_overlap":0,"manifest":manifest,"status":"unverified","training_performed":false,"knowledge_promoted":false}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_corrupt_hash_and_unpinned_rows() {
        let pins: Value = serde_json::from_slice(PINS).unwrap();
        let data = b"{}\n";
        let invalid = json!({"splits":{"train":{"bytes":data.len(),"sha256":"wrong","rows":1}}});
        assert!(parse_split(data, "train", &invalid, &pins, &mut BTreeSet::new()).is_err());
        let m = json!({"splits":{"train":{"bytes":data.len(),"sha256":hash(data),"rows":1}}});
        assert!(parse_split(data, "train", &m, &pins, &mut BTreeSet::new()).is_err());
    }
}
