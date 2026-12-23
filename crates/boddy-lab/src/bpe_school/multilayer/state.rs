//! Persistent Adam checkpoints and streamed large-model training.
use super::{
    cpu, curriculum, exam_rows, extra_rows, final_rows, gpu, hash, parity, shape, tokenizer,
    windows, Encoding,
};
use boddy_neural::Rng;
use gpu::state::{Options, Report, StateFiles};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

fn unique(prefix: &str) -> Result<String, String> {
    Ok(format!(
        "{}-{}",
        prefix,
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos()
    ))
}
fn paths(dir: &Path) -> StateFiles {
    StateFiles {
        weights: dir.join("weights.f32le"),
        first: dir.join("adam-m.f32le"),
        second: dir.join("adam-v.f32le"),
    }
}
fn digest(p: &Path) -> Result<String, String> {
    let mut f = File::open(p).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut bytes = vec![0; 1024 * 1024];
    loop {
        let n = f.read(&mut bytes).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&bytes[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}
fn initialize(c: cpu::Config, p: &Path) -> Result<(), String> {
    let f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(p)
        .map_err(|e| e.to_string())?;
    let mut f = std::io::BufWriter::new(f);
    cpu::initialize_chunks::<String>(c, 2027, |chunk| {
        let mut bytes = Vec::with_capacity(chunk.len() * 4);
        for &x in chunk {
            bytes.extend_from_slice(&x.to_le_bytes());
        }
        f.write_all(&bytes).map_err(|e| e.to_string())
    })?;
    f.flush().map_err(|e| e.to_string())?;
    f.get_ref().sync_all().map_err(|e| e.to_string())
}
fn verify_tensor(p: &Path, count: usize, nonnegative: bool) -> Result<(), String> {
    let mut f = File::open(p).map_err(|e| e.to_string())?;
    if f.metadata().map_err(|e| e.to_string())?.len() != count as u64 * 4 {
        return Err("Tensor truncado".into());
    }
    let mut b = vec![0u8; 1024 * 1024];
    for remaining in (0..count).step_by(b.len() / 4) {
        let n = (count - remaining).min(b.len() / 4) * 4;
        f.read_exact(&mut b[..n]).map_err(|e| e.to_string())?;
        for chunk in b[..n].chunks_exact(4) {
            let x = f32::from_le_bytes(chunk.try_into().unwrap());
            if !x.is_finite() || (nonnegative && x < 0.) {
                return Err("Tensor no finito".into());
            }
        }
    }
    Ok(())
}
pub fn adam_parity(root: &Path) -> Result<Value, String> {
    let name = unique("multi-state-proof")?;
    let rel = Path::new("data/lexical").join(name);
    boddy_reader::plain_path(root, &rel)?;
    let dir = root.join(rel);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let c = cpu::Config {
        vocab: 19,
        dim: 8,
        heads: 2,
        layers: 2,
        ff: 16,
        context: 8,
    };
    let start = dir.join("initial.f32le");
    initialize(c, &start)?;
    let rows: Vec<_> = (0..12)
        .map(|i| gpu::Sample {
            tokens: (0..8).map(|j| (i + j) % 19).collect(),
            targets: (0..8)
                .map(|j| if j < 2 { -1 } else { ((i + j + 1) % 19) as i32 })
                .collect(),
        })
        .collect();
    let make = |s: &str| -> Result<StateFiles, String> {
        let p = dir.join(s);
        fs::create_dir(&p).map_err(|e| e.to_string())?;
        Ok(paths(&p))
    };
    let full = make("full")?;
    let first = make("first")?;
    let resumed = make("resumed")?;
    let opts = |offset| Options {
        rate: 0.001,
        offset,
        schedule: 12,
    };
    let a = gpu::state::run(root, shape(c), &start, None, &rows, opts(0), Some(&full))?;
    let b = gpu::state::run(
        root,
        shape(c),
        &start,
        None,
        &rows[..6],
        opts(0),
        Some(&first),
    )?;
    let d = gpu::state::run(
        root,
        shape(c),
        &first.weights,
        Some(&first),
        &rows[6..],
        opts(6),
        Some(&resumed),
    )?;
    let weights = digest(&full.weights)? == digest(&resumed.weights)?;
    let moment1 = digest(&full.first)? == digest(&resumed.first)?;
    let moment2 = digest(&full.second)? == digest(&resumed.second)?;
    let losses = a.losses == [b.losses, d.losses].concat();
    Ok(
        json!({"passed":weights&&moment1&&moment2&&losses,"weights_bit_exact":weights,"adam_m_bit_exact":moment1,"adam_v_bit_exact":moment2,"losses_bit_exact":losses,"steps":12,"split":[6,6],"method":"streaming de pesos y momentos, mismo calendario LR y secuencia de muestras"}),
    )
}
fn metrics(out: &Report, samples: &[gpu::Sample]) -> Value {
    let counts: Vec<_> = samples
        .iter()
        .map(|r| r.targets.iter().filter(|&&t| t >= 0).count())
        .collect();
    let total = counts.iter().sum::<usize>();
    let loss = out
        .losses
        .iter()
        .zip(&counts)
        .map(|(x, n)| f64::from(*x) * (*n as f64))
        .sum::<f64>()
        / total as f64;
    let accuracy = out
        .accuracy
        .iter()
        .zip(&counts)
        .map(|(x, n)| f64::from(*x) * (*n as f64))
        .sum::<f64>()
        / total as f64;
    json!({"windows":samples.len(),"tokens":total,"cross_entropy":loss,"perplexity":loss.exp(),"next_token_accuracy":accuracy,"kernel_ms":out.kernel_ms,"elapsed_ms":out.elapsed_ms})
}
pub fn train(root: &Path, steps: usize, parent: Option<&str>) -> Result<Value, String> {
    train_profile(root, steps, parent, false, false)
}
pub fn train_300(root: &Path, steps: usize) -> Result<Value, String> {
    train_profile(root, steps, None, true, false)
}
pub fn train_python_lab(root: &Path, steps: usize) -> Result<Value, String> {
    train_profile(root, steps, None, false, true)
}
fn lab_profile(vocab: usize) -> (cpu::Config, f32) {
    (
        cpu::Config {
            vocab,
            dim: 384,
            heads: 8,
            layers: 6,
            ff: 1536,
            context: 96,
        },
        0.0003,
    )
}
fn data_rows(lab: bool) -> Result<Vec<super::super::Row>, String> {
    if lab {
        super::lab_data::rows()
    } else {
        curriculum(true)
    }
}
fn data_held(lab: bool) -> Result<Vec<super::super::Row>, String> {
    if lab {
        super::lab_data::held_rows()
    } else {
        extra_rows(super::EXPANDED_HELD)
    }
}
fn curriculum_name(lab: bool) -> &'static str {
    if lab {
        super::lab_data::NAME
    } else {
        "expanded-v1"
    }
}
fn metadata(root: &Path, id: &str) -> Result<Value, String> {
    if !id
        .strip_prefix("multi-")
        .is_some_and(|s| !s.is_empty() && s.len() <= 30 && s.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("Invalid checkpoint id".into());
    }
    let rel = Path::new("data/lexical").join(id).join("checkpoint.json");
    boddy_reader::plain_path(root, &rel)?;
    let p = root.join(rel);
    if fs::metadata(&p).map_err(|e| e.to_string())?.len() > 16384 {
        return Err("Metadata limit".into());
    }
    serde_json::from_slice(&fs::read(p).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}
fn is_lab(m: &Value) -> Result<bool, String> {
    match m["curriculum"].as_str() {
        Some("expanded-v1") => Ok(false),
        Some(super::lab_data::NAME) => Ok(true),
        _ => Err("Unknown curriculum".into()),
    }
}
fn profile(vocab: usize, large: bool) -> (cpu::Config, f32) {
    let (dim, heads, layers, ff, rate) = if large {
        (1024, 16, 24, 4096, 0.0001)
    } else {
        (768, 12, 16, 3072, 0.00015)
    };
    (
        cpu::Config {
            vocab,
            dim,
            heads,
            layers,
            ff,
            context: 96,
        },
        rate,
    )
}
fn train_profile(
    root: &Path,
    steps: usize,
    parent: Option<&str>,
    large: bool,
    lab: bool,
) -> Result<Value, String> {
    if !(1..=20000).contains(&steps) {
        return Err("Pasos 1..20000".into());
    }
    let started = Instant::now();
    let math = parity(root)?;
    let state_proof = adam_parity(root)?;
    if math["passed"] != true || state_proof["passed"] != true {
        return Err(format!("Paridad no aprobada: {math} / {state_proof}"));
    }
    let parent_meta = parent.map(|id| metadata(root, id)).transpose()?;
    let lab = if let Some(m) = &parent_meta {
        is_lab(m)?
    } else {
        lab
    };
    let rows = data_rows(lab)?;
    let bpe = tokenizer(&rows, 2400)?;
    let e = Encoding::new(bpe, &rows);
    let (mut c, mut rate) = if lab {
        lab_profile(e.config().vocab)
    } else {
        profile(e.config().vocab, large)
    };
    c.validate().map_err(str::to_owned)?;
    let corpus = serde_json::to_vec(
        &rows
            .iter()
            .map(|r| (&r.kind, &r.q, &r.a))
            .collect::<Vec<_>>(),
    )
    .map_err(|e| e.to_string())?;
    let merges = serde_json::to_vec(e.bpe.merges()).map_err(|e| e.to_string())?;
    let labels = serde_json::to_vec(&e.kinds).map_err(|e| e.to_string())?;
    let mut offset = 0usize;
    let schedule = 6000usize;
    let mut prior = None;
    if let Some(id) = parent {
        let dir = root.join("data/lexical").join(id);
        let m = parent_meta.as_ref().ok_or("Missing checkpoint metadata")?;
        (c, rate) = match (lab, m["dim"].as_u64(), m["layers"].as_u64()) {
            (false, Some(768), Some(16)) => profile(e.config().vocab, false),
            (false, Some(1024), Some(24)) => profile(e.config().vocab, true),
            (true, Some(384), Some(6)) => lab_profile(e.config().vocab),
            _ => return Err("Unknown profile".into()),
        };
        c.validate().map_err(str::to_owned)?;
        offset = m["total_steps"]
            .as_u64()
            .and_then(|x| usize::try_from(x).ok())
            .ok_or("Pasos del checkpoint ausentes")?;
        if m["schema"] != 1
            || m["state_format"] != "adam-fp32-stream-v1"
            || m["architecture"] != "causal-multihead-rms-ffn-v1"
            || m["parameters"] != c.parameters()
            || m["vocab"] != c.vocab
            || m["dim"] != c.dim
            || m["heads"] != c.heads
            || m["layers"] != c.layers
            || m["ff"] != c.ff
            || m["context"] != c.context
            || m["schedule"] != schedule
            || m["seed"] != 2027
            || m["sampler"] != "lcg404-hi24"
            || m["training_sha256"] != hash(&corpus)
            || m["merges_sha256"] != hash(&merges)
            || m["labels_sha256"] != hash(&labels)
            || m["rate"] != json!(rate)
            || offset == 0
            || offset >= schedule
        {
            return Err("Checkpoint incompatible".into());
        }
        let state = paths(&dir);
        for (p, key) in [
            (&state.weights, "weights_sha256"),
            (&state.first, "adam_m_sha256"),
            (&state.second, "adam_v_sha256"),
        ] {
            boddy_reader::plain_path(
                root,
                &Path::new("data/lexical")
                    .join(id)
                    .join(p.file_name().ok_or("archivo")?),
            )?;
            if m[key] != digest(p)? {
                return Err(format!("Hash incorrecto: {key}"));
            }
        }
        prior = Some(state);
    }
    if steps > schedule - offset {
        return Err("El segmento excede el calendario de 6000 actualizaciones".into());
    }
    let id = unique("multi")?;
    let rel = Path::new("data/lexical").join(&id);
    boddy_reader::plain_path(root, &rel)?;
    let dir = root.join(rel);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let init = dir.join("initial.f32le");
    if prior.is_none() {
        initialize(c, &init)?;
    }
    let input = prior.as_ref().map(|p| p.weights.as_path()).unwrap_or(&init);
    let dest = paths(&dir);
    let mut train = Vec::new();
    for r in &rows {
        train.extend(windows(&e, r, c.context)?);
    }
    let mut dev = Vec::new();
    for r in exam_rows() {
        dev.extend(windows(&e, &r, c.context)?);
    }
    let mut final_set = Vec::new();
    for r in final_rows() {
        final_set.extend(windows(&e, &r, c.context)?);
    }
    let mut transfer = Vec::new();
    for r in data_held(lab)? {
        transfer.extend(windows(&e, &r, c.context)?);
    }
    let eval = |p: &Path, s: &[gpu::Sample]| {
        gpu::state::run(
            root,
            shape(c),
            p,
            None,
            s,
            Options {
                rate: 0.,
                offset: 0,
                schedule: s.len(),
            },
            None,
        )
    };
    let before = eval(input, &dev)?;
    let mut rng = Rng(404);
    for _ in 0..offset {
        rng.next_u32();
    }
    let mut seen = vec![false; train.len()];
    let mut batch = Vec::with_capacity(steps);
    for _ in 0..steps {
        let i = (rng.next_u32() >> 8) as usize % train.len();
        seen[i] = true;
        batch.push(train[i].clone());
    }
    let trained = gpu::state::run(
        root,
        shape(c),
        input,
        prior.as_ref(),
        &batch,
        Options {
            rate,
            offset,
            schedule,
        },
        Some(&dest),
    )?;
    verify_tensor(&dest.weights, c.parameters(), false)?;
    verify_tensor(&dest.first, c.parameters(), false)?;
    verify_tensor(&dest.second, c.parameters(), true)?;
    let after = eval(&dest.weights, &dev)?;
    let final_after = eval(&dest.weights, &final_set)?;
    let transfer_after = eval(&dest.weights, &transfer)?;
    let meta = json!({"schema":1,"state_format":"adam-fp32-stream-v1","architecture":"causal-multihead-rms-ffn-v1","curriculum":curriculum_name(lab),
 "vocab":c.vocab,"dim":c.dim,"heads":c.heads,"layers":c.layers,"ff":c.ff,"context":c.context,"parameters":c.parameters(),"seed":2027,"sampler":"lcg404-hi24","steps":steps,"total_steps":offset+steps,"schedule":schedule,"parent":parent,"rate":rate,
 "weights_sha256":digest(&dest.weights)?,"adam_m_sha256":digest(&dest.first)?,"adam_v_sha256":digest(&dest.second)?,
 "training_sha256":hash(&corpus),"merges_sha256":hash(&merges),"labels_sha256":hash(&labels)});
    super::super::super::write_new(&dir.join("merges.json"), &merges)?;
    super::super::super::write_new(&dir.join("labels.json"), &labels)?;
    super::super::super::write_new(
        &dir.join("checkpoint.json"),
        &serde_json::to_vec_pretty(&meta).map_err(|e| e.to_string())?,
    )?;
    if prior.is_none() {
        fs::remove_file(&init).map_err(|e| e.to_string())?;
    }
    let report = json!({"id":id,"parameters":c.parameters(),"architecture":meta,"parity":math,"adam_parity":state_proof,"rows":rows.len(),"train_windows":train.len(),"sampled_windows":seen.iter().filter(|&&x|x).count(),"steps":steps,"total_steps":offset+steps,
 "training":metrics(&trained,&batch),"dev_before":metrics(&before,&dev),"dev_after":metrics(&after,&dev),"final_after":metrics(&final_after,&final_set),"expanded_transfer":metrics(&transfer_after,&transfer),
 "cuda":{"sm":[trained.sm.0,trained.sm.1],"vram_mib":trained.vram_mib,"allocated_mib":trained.allocated_mib,"kernel_ms":trained.kernel_ms,"total_ms":trained.elapsed_ms},
 "streaming":true,"optimizer_saved":true,"elapsed_ms":started.elapsed().as_millis(),"experimental_only":true});
    super::super::super::write_new(
        &dir.join("metrics.json"),
        &serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?,
    )?;
    Ok(report)
}

/// Pilot: free greedy generation with the large model, no answers in the prompt.
pub fn generate_pilot(root: &Path, id: &str) -> Result<Value, String> {
    generate_evaluation(root, id, false)
}
pub fn generate_full(root: &Path, id: &str) -> Result<Value, String> {
    generate_evaluation(root, id, true)
}
fn generate_evaluation(root: &Path, id: &str, full: bool) -> Result<Value, String> {
    if !id
        .strip_prefix("multi-")
        .is_some_and(|s| !s.is_empty() && s.len() <= 30 && s.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("ID inválido".into());
    }
    let rel = Path::new("data/lexical").join(id);
    boddy_reader::plain_path(root, &rel)?;
    let dir = root.join(rel);
    let state = paths(&dir);
    boddy_reader::plain_path(
        root,
        &Path::new("data/lexical").join(id).join("checkpoint.json"),
    )?;
    if fs::metadata(dir.join("checkpoint.json"))
        .map_err(|e| e.to_string())?
        .len()
        > 16384
    {
        return Err("Metadatos excesivos".into());
    }
    let m: Value =
        serde_json::from_slice(&fs::read(dir.join("checkpoint.json")).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let c = cpu::Config {
        vocab: m["vocab"].as_u64().ok_or("vocab")? as usize,
        dim: m["dim"].as_u64().ok_or("dim")? as usize,
        heads: m["heads"].as_u64().ok_or("heads")? as usize,
        layers: m["layers"].as_u64().ok_or("layers")? as usize,
        ff: m["ff"].as_u64().ok_or("ff")? as usize,
        context: m["context"].as_u64().ok_or("context")? as usize,
    };
    c.validate().map_err(str::to_owned)?;
    let lab = is_lab(&m)?;
    let rows = data_rows(lab)?;
    let e = Encoding::new(tokenizer(&rows, 2400)?, &rows);
    let corpus = serde_json::to_vec(
        &rows
            .iter()
            .map(|r| (&r.kind, &r.q, &r.a))
            .collect::<Vec<_>>(),
    )
    .map_err(|e| e.to_string())?;
    boddy_reader::plain_path(
        root,
        &Path::new("data/lexical").join(id).join("weights.f32le"),
    )?;
    if m["state_format"] != "adam-fp32-stream-v1"
        || m["parameters"] != c.parameters()
        || m["weights_sha256"] != digest(&state.weights)?
        || c.vocab != e.config().vocab
        || m["training_sha256"] != hash(&corpus)
        || m["merges_sha256"]
            != hash(&serde_json::to_vec(e.bpe.merges()).map_err(|e| e.to_string())?)
        || m["labels_sha256"] != hash(&serde_json::to_vec(&e.kinds).map_err(|e| e.to_string())?)
    {
        return Err("Checkpoint incompatible".into());
    }
    let old = exam_rows();
    let extra = data_held(lab)?;
    let reserved = final_rows();
    let cases: Vec<_> = if full {
        reserved.iter().chain(extra.iter()).collect()
    } else {
        vec![
            &old[0],
            &old[7],
            &old[12],
            &extra[0],
            &extra[20],
            &extra[extra.len() - 1],
        ]
    };
    let prompts = cases
        .iter()
        .map(|r| {
            let mut p = e.example(r)?.p;
            p.push(e.sep);
            Ok(p[p.len().saturating_sub(c.context)..].to_vec())
        })
        .collect::<Result<Vec<_>, String>>()?;
    let mut generated = Vec::new();
    let mut kernel_ms = 0.0;
    let mut elapsed_ms = 0;
    let mut allocated_mib = 0;
    for batch in prompts.chunks(32) {
        let result = gpu::state::generate_file(root, shape(c), &state.weights, batch, e.eos, 128)?;
        kernel_ms += result.kernel_ms;
        elapsed_ms += result.elapsed_ms;
        allocated_mib = allocated_mib.max(result.allocated_mib);
        generated.extend(result.items);
    }
    let items: Vec<_> = cases.iter().zip(generated).map(|(r,g)| {
        let text = e.bpe.decode(&g.tokens).ok();
        let exact = g.ended && text.as_deref() == Some(&r.a);
        json!({"kind":r.kind,"question":r.q,"expected":r.a,"text":text,"ended":g.ended,"tokens":g.tokens.len(),"unexpected_special":g.unexpected_special,"exact":exact})
    }).collect();
    Ok(
        json!({"id":id,"parameters":c.parameters(),"total":items.len(),"exact":items.iter().filter(|r|r["exact"]==true).count(),"items":items,"kernel_ms":kernel_ms,"elapsed_ms":elapsed_ms,"allocated_mib":allocated_mib,"method":if full {"generacion libre de todas las preguntas reservadas y de transferencia; sin respuestas en el prompt"} else {"generacion libre de seis preguntas de prueba"}}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_are_real_and_bounded() {
        let (small, _) = profile(2131, false);
        let (large, _) = profile(2131, true);
        assert_eq!(small.parameters(), 114_981_888);
        assert_eq!(large.parameters(), 304_320_512);
        assert!(small.validate().is_ok() && large.validate().is_ok());
        assert!(large.parameters() < 350_000_000);
    }
}
