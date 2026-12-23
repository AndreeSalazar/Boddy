//! Decoder posicional: conserva el objetivo completo en cada predicción.
//! No es un LLM general. Aprende bytes con entropía cruzada; no contiene plantillas de salida.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

#[cfg(test)]
use boddy_cuda::PARAMETERS;
use boddy_cuda::{
    features_for_weights, positions_for_weights, DIALOGUE_FEATURES, EXTENDED_POSITIONS, FEATURES,
    POSITIONS, VOCAB, WIDE_FEATURES,
};
const SCOPE: &str = "data/distillation";

fn symbol(b: u8) -> Option<usize> {
    match b {
        b'\n' => Some(0),
        32..=126 => Some(usize::from(b - 31)),
        _ => None,
    }
}
fn byte(id: usize) -> u8 {
    if id == 0 {
        b'\n'
    } else {
        (id + 31) as u8
    }
}
fn features(prompt: &str, count: usize) -> Result<Vec<usize>, String> {
    if prompt.is_empty() || prompt.len() > 128 || !prompt.bytes().all(|b| (32..=126).contains(&b)) {
        return Err("Prompt ASCII de 1 a 128 bytes requerido.".into());
    }
    let lower = prompt.to_ascii_lowercase();
    let mut indices = vec![0];
    // The legacy checkpoints retain exactly the original 255 trigram buckets.
    let trigram_buckets = if count == DIALOGUE_FEATURES {
        2047
    } else if count == WIDE_FEATURES {
        767
    } else {
        count - 1
    };
    for gram in lower.as_bytes().windows(3) {
        let mut hash = 2166136261u32;
        for b in gram {
            hash = (hash ^ u32::from(*b)).wrapping_mul(16777619);
        }
        indices.push(1 + hash as usize % trigram_buckets);
    }
    if count == WIDE_FEATURES || count == DIALOGUE_FEATURES {
        for word in lower
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .filter(|s| !s.is_empty())
        {
            let mut hash = 2166136261u32;
            for b in word.bytes() {
                hash = (hash ^ u32::from(b)).wrapping_mul(16777619);
            }
            indices.push(if count == DIALOGUE_FEATURES {
                2048 + hash as usize % 1024
            } else {
                768 + hash as usize % 256
            });
        }
    }
    if count == DIALOGUE_FEATURES {
        let words: Vec<_> = lower
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .filter(|s| !s.is_empty())
            .collect();
        for pair in words.windows(2) {
            let mut hash = 2166136261u32;
            for b in pair[0]
                .bytes()
                .chain(std::iter::once(b' '))
                .chain(pair[1].bytes())
            {
                hash = (hash ^ u32::from(b)).wrapping_mul(16777619);
            }
            indices.push(3072 + hash as usize % 1024);
        }
    }
    indices.sort_unstable();
    indices.dedup();
    Ok(indices)
}
fn distribution(weights: &[f32], position: usize, x: &[usize]) -> [f32; VOCAB] {
    let scale = 1.0 / (x.len() as f32).sqrt();
    let count = features_for_weights(weights.len()).expect("validated shape");
    let mut p = [0.0; VOCAB];
    for (t, v) in p.iter_mut().enumerate() {
        let base = (position * VOCAB + t) * count;
        *v = x.iter().map(|f| weights[base + f]).sum::<f32>() * scale;
    }
    let max = p.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    for v in &mut p {
        *v = (*v - max).exp();
    }
    let sum = p.iter().sum::<f32>();
    for v in &mut p {
        *v /= sum;
    }
    p
}
fn predict(weights: &[f32], prompt: &str) -> Result<(String, bool), String> {
    let x = features(
        prompt,
        features_for_weights(weights.len()).ok_or("Forma inválida")?,
    )?;
    let mut out = String::new();
    let positions = positions_for_weights(weights.len()).ok_or("Forma de alumno inválida")?;
    for pos in 0..positions {
        let p = distribution(weights, pos, &x);
        let token = p
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .ok_or("Predicción ausente")?
            .0;
        if token == 0 {
            return Ok((out, true));
        }
        out.push(char::from(byte(token)));
    }
    Ok((out, false))
}
struct Row {
    features: Vec<usize>,
    targets: Vec<usize>,
}
fn rows(text: &str, positions: usize, count: usize) -> Result<Vec<Row>, String> {
    let mut rows = Vec::new();
    for line in text.lines() {
        let (prefix, answer) = line.split_once(": ").ok_or("Fila no válida")?;
        let targets = answer
            .bytes()
            .chain(std::iter::once(b'\n'))
            .map(|b| symbol(b).ok_or("Símbolo fuera de vocabulario"))
            .collect::<Result<Vec<_>, _>>()?;
        if targets.len() > positions {
            return Err("Respuesta demasiado larga.".into());
        }
        rows.push(Row {
            features: features(&format!("{prefix}: "), count)?,
            targets,
        });
    }
    if rows.is_empty() || rows.len() > 256 {
        return Err("Corpus fuera de límites.".into());
    }
    Ok(rows)
}
fn loss(weights: &[f32], rows: &[Row]) -> f32 {
    let mut sum = 0.0;
    let mut n = 0;
    for row in rows {
        for (pos, target) in row.targets.iter().enumerate() {
            let p = distribution(weights, pos, &row.features);
            sum -= p[*target].max(1e-20).ln();
            n += 1;
        }
    }
    sum / n as f32
}
fn fit(weights: &mut [f32], rows: &[Row], epochs: u64) {
    let count = features_for_weights(weights.len()).expect("validated shape");
    for _ in 0..epochs {
        for row in rows {
            let scale = 1.0 / (row.features.len() as f32).sqrt();
            for (pos, target) in row.targets.iter().enumerate() {
                let p = distribution(weights, pos, &row.features);
                for (token, probability) in p.iter().enumerate() {
                    let gradient = (probability - f32::from(token == *target)) * scale;
                    let base = (pos * VOCAB + token) * count;
                    for feature in &row.features {
                        weights[base + feature] -= 0.7 * gradient;
                    }
                }
            }
        }
    }
}
fn exam(weights: &[f32]) -> Result<Value, String> {
    let mut items = Vec::new();
    let mut held = super::distillation::HELD
        .iter()
        .map(|(prompt, expected)| (prompt.to_string(), *expected))
        .collect::<Vec<_>>();
    if positions_for_weights(weights.len()) == Some(EXTENDED_POSITIONS) {
        held.extend(super::curriculum::held());
    }
    for (prompt, expected) in held {
        let (text, end) = predict(weights, &prompt)?;
        items.push(json!({"prompt":prompt,"expected":expected,"generated":text,"passed":end&&text==expected}));
        let second = prompt.replace("prueba ", "necesito ");
        let (text, end) = predict(weights, &second)?;
        items.push(json!({"prompt":second,"expected":expected,"generated":text,"passed":end&&text==expected}));
    }
    Ok(
        json!({"passed":items.iter().filter(|x|x["passed"]==true).count(),"total":items.len(),"items":items}),
    )
}
pub(super) fn select_expression(weights: &[f32], prompt: &str) -> Result<Value, String> {
    let language = prompt.split_whitespace().next().ok_or("Idioma ausente")?;
    let candidates: Vec<_> = if language == "pc" {
        super::pc_curriculum::candidates().collect()
    } else {
        super::natural::candidates(language).collect()
    };
    rank_candidates(weights, prompt, candidates)
}
pub(super) fn rank_candidates(
    weights: &[f32],
    prompt: &str,
    candidates: Vec<&str>,
) -> Result<Value, String> {
    let x = features(
        &format!("{prompt}: "),
        features_for_weights(weights.len()).ok_or("Forma inválida")?,
    )?;
    let positions = positions_for_weights(weights.len()).ok_or("Forma inválida")?;
    let scores: Vec<_> = (0..positions)
        .map(|pos| distribution(weights, pos, &x))
        .collect();
    let mut ranked = Vec::new();

    for expr in candidates {
        let ids: Vec<_> = expr
            .bytes()
            .chain(std::iter::once(b'\n'))
            .map(|b| symbol(b).ok_or("Símbolo inválido"))
            .collect::<Result<_, _>>()?;
        if ids.len() > positions {
            continue;
        }
        let score = ids
            .iter()
            .enumerate()
            .map(|(pos, t)| scores[pos][*t].max(1e-20).ln())
            .sum::<f32>()
            / ids.len() as f32;
        ranked.push((expr, score));
    }
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    Ok(
        json!({"candidate":ranked.first().map(|r|r.0),"score":ranked.first().map(|r|r.1),
        "margin":ranked.first().zip(ranked.get(1)).map(|(a,b)|a.1-b.1),
        "verified":false,"method":"ranking de expresiones cerradas; no generación ni probabilidad calibrada"}),
    )
}

pub fn select_natural(root: &Path, id: &str, prompt: &str) -> Result<Value, String> {
    let (_, weights) = load(root, id)?;
    select_expression(&weights, prompt)
}

fn natural_exam(weights: &[f32]) -> Result<Value, String> {
    let mut items = Vec::new();
    for (prompt, expected) in super::natural::held() {
        let (text, end) = predict(weights, &format!("{prompt}: "))?;
        let selected = select_expression(weights, prompt)?;
        items.push(json!({"prompt":prompt,"expected":expected,"generated":text,"passed":end&&text==expected,
            "selected":selected["candidate"],"selection_passed":selected["candidate"]==expected}));
    }
    Ok(
        json!({"passed":items.iter().filter(|x|x["passed"]==true).count(),"selection_passed":items.iter().filter(|x|x["selection_passed"]==true).count(),"total":items.len(),"items":items}),
    )
}
pub fn test_natural(root: &Path, id: &str) -> Result<Value, String> {
    let (_, weights) = load(root, id)?;
    natural_exam(&weights)
}
fn pc_exam(weights: &[f32]) -> Result<Value, String> {
    let mut items = Vec::new();
    for (prompt, expected) in super::pc_curriculum::held() {
        let result = select_expression(weights, prompt)?;
        items.push(json!({"prompt":prompt,"expected":expected,"selected":result["candidate"],"passed":result["candidate"]==expected}));
    }
    Ok(
        json!({"passed":items.iter().filter(|r|r["passed"]==true).count(),"total":items.len(),"items":items}),
    )
}
/// Only checkpoints trained on the checked PC curriculum may be selected for UI suggestions.
pub fn latest_pc_model(root: &Path) -> Result<String, String> {
    boddy_reader::plain_path(root, Path::new(SCOPE))?;
    let mut ids = Vec::new();
    for (i, e) in fs::read_dir(root.join(SCOPE))
        .map_err(|e| e.to_string())?
        .enumerate()
    {
        if i >= 256 {
            return Err("Inventario excedido".into());
        }
        let e = e.map_err(|e| e.to_string())?;
        let id = e.file_name().to_string_lossy().into_owned();
        if e.file_type().map_err(|e| e.to_string())?.is_dir() && valid(&id) {
            ids.push(id);
        }
    }
    ids.sort_by(|a, b| b.cmp(a));
    for id in ids {
        let Ok((m, w)) = load(root, &id) else {
            continue;
        };
        let Some(dataset) = m["dataset"]
            .as_str()
            .filter(|id| id.starts_with("distill5-"))
        else {
            continue;
        };
        let data = read_dataset(root, dataset)?;
        if m["training_sha256"] != data["training_sha256"]
            || m["architecture"] != "boddy-positional-lexical-v3"
        {
            continue;
        }
        let basic = exam(&w)?;
        let pc = pc_exam(&w)?;
        if basic["passed"] == basic["total"] && pc["passed"].as_u64().unwrap_or(0) >= 5 {
            return Ok(id);
        }
    }
    Err("No hay alumno PC verificado; abre Studio para otras consultas.".into())
}
pub fn test_pc(root: &Path, id: &str) -> Result<Value, String> {
    let (_, w) = load(root, id)?;
    pc_exam(&w)
}
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn valid(id: &str) -> bool {
    id.strip_prefix("pos-")
        .is_some_and(|s| !s.is_empty() && s.len() <= 30 && s.bytes().all(|b| b.is_ascii_digit()))
}
pub(super) fn load(root: &Path, id: &str) -> Result<(Value, Vec<f32>), String> {
    if !valid(id) {
        return Err("ID posicional inválido".into());
    }
    let path = format!("{SCOPE}/{id}");
    let read = |name: &str, limit: u64| -> Result<Vec<u8>, String> {
        let rel = format!("{path}/{name}");
        boddy_reader::plain_path(root, Path::new(&rel))?;
        let mut b = Vec::new();
        fs::File::open(root.join(rel))
            .map_err(|e| e.to_string())?
            .take(limit + 1)
            .read_to_end(&mut b)
            .map_err(|e| e.to_string())?;
        if b.len() as u64 > limit {
            return Err("Checkpoint fuera del límite".into());
        }
        Ok(b)
    };
    let m: Value =
        serde_json::from_slice(&read("checkpoint.json", 4096)?).map_err(|e| e.to_string())?;
    let positions = match m["architecture"].as_str() {
        Some("boddy-positional-trigram-v1") => POSITIONS,
        Some("boddy-positional-trigram-v2") if m["positions"] == EXTENDED_POSITIONS => {
            EXTENDED_POSITIONS
        }
        Some("boddy-dialogue-v4")
            if m["positions"] == EXTENDED_POSITIONS && m["features"] == DIALOGUE_FEATURES =>
        {
            EXTENDED_POSITIONS
        }
        Some("boddy-positional-lexical-v3")
            if m["positions"] == EXTENDED_POSITIONS && m["features"] == WIDE_FEATURES =>
        {
            EXTENDED_POSITIONS
        }
        _ => return Err("Arquitectura incompatible".into()),
    };
    let parameters = if m["architecture"] == "boddy-dialogue-v4" {
        DIALOGUE_FEATURES
    } else if m["architecture"] == "boddy-positional-lexical-v3" {
        WIDE_FEATURES
    } else {
        FEATURES
    } * VOCAB
        * positions;
    let bytes = read("weights.f32le", (parameters * 4) as u64)?;
    if m["schema"] != 1
        || m["parameters"] != parameters
        || m["weights_sha256"] != hash(&bytes)
        || bytes.len() != parameters * 4
    {
        return Err("Checkpoint incompatible o corrupto".into());
    }
    let w = bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect::<Vec<_>>();
    if w.iter().any(|v| !v.is_finite()) {
        return Err("Pesos no finitos".into());
    }
    Ok((m, w))
}
pub fn generate(root: &Path, id: &str, prompt: &str) -> Result<Value, String> {
    let (_, weights) = load(root, id)?;
    let (text, ended) = predict(&weights, prompt)?;
    Ok(
        json!({"model":id,"text":text,"ended":ended,"backend":"CPU","llm_calls":0,"verified":false,"scope":"expresiones educativas conocidas; no ejecutar"}),
    )
}
/// Finds an untrained verified corpus; duplicate training hashes are not new abilities.
fn read_dataset(root: &Path, id: &str) -> Result<Value, String> {
    if id.starts_with("distill6-") {
        super::dialogue_curriculum::read(root, id)
    } else if id.starts_with("distill5-") {
        super::pc_curriculum::read(root, id)
    } else if id.starts_with("distill4-") {
        super::repair::read(root, id)
    } else if id.starts_with("distill3-") {
        super::natural::read(root, id)
    } else if id.starts_with("distill2-") {
        super::curriculum::read(root, id)
    } else {
        super::distillation::read(root, id)
    }
}
pub fn pending_corpus(
    root: &Path,
    attempted: &[String],
) -> Result<Option<(String, String)>, String> {
    let scope = Path::new(SCOPE);
    boddy_reader::plain_path(root, scope)?;
    let entries = match fs::read_dir(root.join(scope)) {
        Ok(v) => v,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let mut ids = Vec::new();
    for (index, entry) in entries.enumerate() {
        if index >= 256 {
            return Err("Inventario de alumnos fuera de límite; requiere organización".into());
        }
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            ids.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    ids.sort();
    let mut trained = std::collections::BTreeSet::new();
    // Los checkpoints corruptos no cuentan como una habilidad adquirida.
    for id in ids.iter().filter(|id| valid(id)) {
        if let Ok((m, w)) = load(root, id) {
            let checked = exam(&w)?;
            if checked["passed"] == checked["total"] {
                if let Some(hash) = m["training_sha256"].as_str() {
                    trained.insert(hash.to_string());
                }
            }
        }
    }
    for id in ids.iter().filter(|id| {
        id.starts_with("distill-")
            || id.starts_with("distill2-")
            || id.starts_with("distill3-")
            || id.starts_with("distill4-")
            || id.starts_with("distill5-")
            || id.starts_with("distill6-")
    }) {
        let data = read_dataset(root, id)?;
        let hash = data["training_sha256"]
            .as_str()
            .ok_or("Huella de corpus ausente")?;
        if !trained.contains(hash) && !attempted.iter().any(|h| h == hash) {
            return Ok(Some((id.clone(), hash.to_string())));
        }
    }
    Ok(None)
}

pub fn train(root: &Path, dataset_id: &str, epochs: u64) -> Result<Value, String> {
    train_backend(root, dataset_id, epochs, false, None, false)
}

pub fn train_cuda(root: &Path, dataset_id: &str, epochs: u64) -> Result<Value, String> {
    train_backend(root, dataset_id, epochs, true, None, false)
}

pub fn continue_training(
    root: &Path,
    dataset_id: &str,
    epochs: u64,
    parent: &str,
    cuda: bool,
) -> Result<Value, String> {
    train_backend(root, dataset_id, epochs, cuda, Some(parent), false)
}

pub fn train_wide_cuda(root: &Path, dataset_id: &str, epochs: u64) -> Result<Value, String> {
    train_backend(root, dataset_id, epochs, true, None, true)
}
fn train_backend(
    root: &Path,
    dataset_id: &str,
    epochs: u64,
    cuda: bool,
    parent: Option<&str>,
    wide: bool,
) -> Result<Value, String> {
    if !(1..=100).contains(&epochs) {
        return Err("Épocas: 1..100".into());
    }
    let data = read_dataset(root, dataset_id)?;
    let dialogue = data["schema"] == 6;
    let wide = wide || data["schema"] == 5 || dialogue;
    let corpus = data["training_text"].as_str().ok_or("Corpus ausente")?;
    let positions = if data["schema"] == 2
        || data["schema"] == 3
        || data["schema"] == 4
        || data["schema"] == 5
        || data["schema"] == 6
    {
        EXTENDED_POSITIONS
    } else {
        POSITIONS
    };
    if wide && positions != EXTENDED_POSITIONS {
        return Err("El perfil amplio requiere corpus v2 o posterior".into());
    }
    let count = if dialogue {
        DIALOGUE_FEATURES
    } else if wide {
        WIDE_FEATURES
    } else {
        FEATURES
    };
    let parameters = count * VOCAB * positions;
    let architecture = if dialogue {
        "boddy-dialogue-v4"
    } else if wide {
        "boddy-positional-lexical-v3"
    } else if positions == EXTENDED_POSITIONS {
        "boddy-positional-trigram-v2"
    } else {
        "boddy-positional-trigram-v1"
    };
    let rows = rows(corpus, positions, count)?;
    let (mut weights, prior_epochs) = if let Some(parent) = parent {
        let (manifest, weights) = load(root, parent)?;
        if manifest["dataset"] != dataset_id
            || manifest["training_sha256"] != data["training_sha256"]
            || manifest["teacher_model"] != data["teacher_model"]
            || weights.len() != parameters
        {
            return Err("El padre no corresponde al corpus verificado.".into());
        }
        let prior = manifest["completed_epochs"]
            .as_u64()
            .or_else(|| manifest["epochs"].as_u64())
            .filter(|n| *n > 0)
            .ok_or("Épocas del padre inválidas")?;
        (weights, prior)
    } else {
        (vec![0.0; parameters], 0)
    };
    let completed_epochs = prior_epochs
        .checked_add(epochs)
        .ok_or("Épocas acumuladas fuera de límite")?;
    let before = exam(&weights)?;
    let loss_before = loss(&weights, &rows);
    let (backend, parity) = if cuda {
        let instances = rows
            .iter()
            .map(|r| boddy_cuda::Example {
                features: &r.features,
                targets: &r.targets,
            })
            .collect::<Vec<_>>();
        let trained = boddy_cuda::train(root, &weights, &instances, epochs)?;
        let mut reference = weights.clone();
        let cpu_start = std::time::Instant::now();
        fit(&mut reference, &rows, epochs);
        let cpu_ms = cpu_start.elapsed().as_secs_f64() * 1000.0;
        let error = reference
            .iter()
            .zip(&trained.weights)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        let loss_error = (loss(&reference, &rows) - loss(&trained.weights, &rows)).abs();
        if error > 1e-4
            || loss_error > 1e-5
            || exam(&reference)? != exam(&trained.weights)?
            || natural_exam(&reference)? != natural_exam(&trained.weights)?
            || ((data["schema"] == 5 || dialogue)
                && pc_exam(&reference)? != pc_exam(&trained.weights)?)
            || (dialogue
                && super::dialogue_curriculum::exam(&reference)?
                    != super::dialogue_curriculum::exam(&trained.weights)?)
        {
            return Err(format!(
                "CUDA no coincide con la referencia: pesos {error}, pérdida {loss_error}"
            ));
        }
        weights = trained.weights;
        (
            "CUDA positional SGD",
            json!({"weight_max_abs":error,"loss_abs":loss_error,"exam_identical":true,
            "cpu_fit_ms":cpu_ms,"gpu_kernel_ms":trained.gpu_kernel_ms,"cuda_process_ms":trained.elapsed_ms,
            "compute_capability":format!("{}.{}",trained.sm.0,trained.sm.1),"vram_mib":trained.vram_mib}),
        )
    } else {
        fit(&mut weights, &rows, epochs);
        (
            "CPU sparse features + learned positional decoder",
            Value::Null,
        )
    };
    let after = exam(&weights)?;
    let loss_after = loss(&weights, &rows);
    let id = format!(
        "pos-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos()
    );
    let rel = format!("{SCOPE}/{id}");
    boddy_reader::plain_path(root, Path::new(&rel))?;
    fs::create_dir(root.join(&rel)).map_err(|e| e.to_string())?;
    let bytes = weights
        .iter()
        .flat_map(|x| x.to_le_bytes())
        .collect::<Vec<_>>();
    let manifest = json!({"schema":1,"architecture":architecture,"features":count,"positions":positions,"id":id,"parameters":parameters,
        "weights_sha256":hash(&bytes),"dataset":dataset_id,"training_sha256":data["training_sha256"],"teacher_model":data["teacher_model"],
        "epochs":epochs,"completed_epochs":completed_epochs,"parent_id":parent,"pretrained_weights":null,"training_backend":backend});
    super::write_new(&root.join(&rel).join("weights.f32le"), &bytes)?;
    super::write_new(
        &root.join(&rel).join("checkpoint.json"),
        &serde_json::to_vec(&manifest).map_err(|e| e.to_string())?,
    )?;
    let (_, reloaded) = load(root, &id)?;
    if weights
        .iter()
        .zip(&reloaded)
        .any(|(a, b)| a.to_bits() != b.to_bits())
        || exam(&reloaded)? != after
    {
        return Err("Recuperación posicional no exacta".into());
    }
    let report = json!({"id":id,"parameters":parameters,"features":count,"nonzero_parameters":weights.iter().filter(|w|**w!=0.0).count(),"positions":positions,"backend":backend,"parity":parity,"weights_bytes":bytes.len(),
        "corpus":dataset_id,"epochs":epochs,"completed_epochs":completed_epochs,"parent_id":parent,"loss":{"before":loss_before,"after":loss_after},"exam":{"before":before,"after":after},"checkpoint_roundtrip":true,
        "natural_exam":natural_exam(&weights)?,"pc_exam":pc_exam(&weights)?,"dialogue":if dialogue{super::dialogue_curriculum::exam(&weights)?}else{Value::Null},"llm_calls":0,"production_model_changed":false});
    super::write_new(
        &root.join(rel).join("metrics.json"),
        &serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?,
    )?;
    Ok(report)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn queue_accepts_new_verified_corpus_and_skips_duplicate_after_training() {
        let root = std::env::temp_dir().join(format!(
            "boddy-pending-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let reply = json!({"model_id":"qwen2.5-coder-7b","backend":"local-llama-cpp","finish_reason":"stop","content":json!({"suma":"a+b","resta":"a-b","producto":"a*b","mayor":"a.max(b)","menor":"a.min(b)","absoluto":"a.abs()"}).to_string(),"usage":{}});
        let first = super::super::distillation::save(&root, &reply).unwrap();
        let first_id = first["id"].as_str().unwrap();
        let hash = first["training_sha256"].as_str().unwrap().to_string();
        assert_eq!(
            pending_corpus(&root, &[]).unwrap(),
            Some((first_id.to_string(), hash.clone()))
        );
        assert!(pending_corpus(&root, &[hash]).unwrap().is_none());
        let model = train(&root, first_id, 50).unwrap();
        assert_eq!(model["exam"]["after"]["passed"], 12);
        let second = super::super::distillation::save(&root, &reply).unwrap();
        assert!(pending_corpus(&root, &[]).unwrap().is_none());
        for id in [first_id, second["id"].as_str().unwrap()] {
            let dir = root.join(SCOPE).join(id);
            fs::remove_file(dir.join("dataset.json")).unwrap();
            fs::remove_dir(dir).unwrap();
        }
        let dir = root.join(SCOPE).join(model["id"].as_str().unwrap());
        for name in ["weights.f32le", "checkpoint.json", "metrics.json"] {
            fs::remove_file(dir.join(name)).unwrap();
        }
        fs::remove_dir(dir).unwrap();
        fs::remove_dir(root.join(SCOPE)).unwrap();
        fs::remove_dir(root.join("data")).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn closed_selection_cannot_invent_expression_or_execute() {
        let w = vec![0.0; FEATURES * VOCAB * EXTENDED_POSITIONS];
        let result = select_expression(&w, "rust suma").unwrap();
        assert!(super::super::natural::candidates("rust").any(|p| result["candidate"] == p));
        assert_eq!(result["verified"], false);
        assert!(select_expression(&w, "otro lenguaje").unwrap()["candidate"].is_null());
    }
    #[test]
    fn decoder_learns_bytes_instead_of_replaying_answer() {
        let rows = rows(
            "objetivo suma: a+b\nrust suma: a+b\nobjetivo resta: a-b\nrust resta: a-b\n",
            POSITIONS,
            FEATURES,
        )
        .unwrap();
        let mut w = vec![0.0; PARAMETERS];
        let before = loss(&w, &rows);
        fit(&mut w, &rows, 30);
        assert!(loss(&w, &rows) < before);
        assert_eq!(predict(&w, "prueba suma: ").unwrap(), ("a+b".into(), true));
        assert_eq!(predict(&w, "prueba resta: ").unwrap(), ("a-b".into(), true));
        assert!(predict(&w, "").is_err());
    }
}
