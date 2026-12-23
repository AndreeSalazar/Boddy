//! First full causal multilayer training experiment on the BPE school corpus.
mod lab_data;
pub mod state;
use super::{exam_rows, final_rows, hash, tokenizer, train_rows, Encoding, MERGES};
use boddy_cuda::multilayer as gpu;
use boddy_neural::Rng;
use boddy_transformer::multilayer as cpu;
use serde_json::{json, Value};
use std::{
    fs,
    path::Path,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
fn shape(c: cpu::Config) -> gpu::Shape {
    gpu::Shape {
        vocab: c.vocab,
        dim: c.dim,
        heads: c.heads,
        layers: c.layers,
        ff: c.ff,
        context: c.context,
    }
}

pub fn parity(root: &Path) -> Result<Value, String> {
    let c = cpu::Config {
        vocab: 19,
        dim: 8,
        heads: 2,
        layers: 3,
        ff: 16,
        context: 8,
    };
    let mut w = cpu::initialize(c, 718).map_err(str::to_owned)?;
    let a = gpu::Sample {
        tokens: vec![2, 3, 5, 2, 7, 8, 5, 6],
        targets: vec![-1, -1, 2, 7, 8, 5, 6, 4],
    };
    let oracle = cpu::loss(c, &w, &a.tokens, &a.targets).map_err(str::to_owned)?;
    let gpu = gpu::train(root, shape(c), &w, std::slice::from_ref(&a), 0., true)?;
    let loss_error = (oracle - gpu.losses[0]).abs();
    let gradient = gpu.gradient.ok_or("Falta gradiente multilayer")?;
    let d = c.dim;
    let mut banks = vec![
        ("embedding".to_owned(), 0, c.vocab * d),
        (
            "position".to_owned(),
            c.vocab * d,
            c.final_norm().min((c.vocab + c.context) * d),
        ),
    ];
    for i in 0..c.layers {
        let l = c.layer(i);
        for (label, start, end) in [
            ("norm1", l.n1, l.q),
            ("q", l.q, l.k),
            ("k", l.k, l.v),
            ("v", l.v, l.o),
            ("o", l.o, l.n2),
            ("norm2", l.n2, l.f1),
            ("ff1", l.f1, l.f2),
            ("ff2", l.f2, l.f2 + d * c.ff),
        ] {
            banks.push((format!("layer{i}.{label}"), start, end));
        }
    }
    banks.push(("final_norm".to_owned(), c.final_norm(), c.parameters()));
    let mut gradients = Vec::new();
    // Choose the non-zero maximum magnitude in each bank. Compare independent
    // two-sided scalar forward at the same weight; do not merely compare two GPUs.
    for (name, start, end) in banks {
        let index = (start..end)
            .max_by(|a, b| gradient[*a].abs().total_cmp(&gradient[*b].abs()))
            .ok_or("Banco vacío")?;
        let x = w[index];
        let eps = 0.002;
        w[index] = x + eps;
        let plus = cpu::loss(c, &w, &a.tokens, &a.targets).map_err(str::to_owned)?;
        w[index] = x - eps;
        let minus = cpu::loss(c, &w, &a.tokens, &a.targets).map_err(str::to_owned)?;
        w[index] = x;
        let numerical = (plus - minus) / (2. * eps);
        let actual = gradient[index];
        let err = (numerical - actual).abs();
        gradients.push(json!({"bank":name,"index":index,"cpu_finite_difference":numerical,"cuda_gradient":actual,"abs_error":err,"passed":err<0.0015+0.01*actual.abs()&&actual.abs()>1e-6}));
    }
    let prefix = gpu::Sample {
        tokens: vec![1, 2, 3, 4, 5, 6, 7, 8],
        targets: vec![-1, 3, -1, -1, -1, -1, -1, -1],
    };
    let future = gpu::Sample {
        tokens: vec![1, 2, 8, 7, 6, 5, 4, 3],
        targets: prefix.targets.clone(),
    };
    let contrast = gpu::train(root, shape(c), &w, &[prefix, future], 0., false)?;
    let causal_error = (contrast.losses[0] - contrast.losses[1]).abs();
    // Exercise the strided normalizations and embedding gradients above 256 dimensions.
    let wide = cpu::Config {
        vocab: 19,
        dim: 384,
        heads: 8,
        layers: 2,
        ff: 768,
        context: 4,
    };
    let mut ww = cpu::initialize(wide, 89).map_err(str::to_owned)?;
    let ws = gpu::Sample {
        tokens: vec![1, 2, 3, 4],
        targets: vec![-1, 3, 4, 5],
    };
    let wo = gpu::train(root, shape(wide), &ww, std::slice::from_ref(&ws), 0., true)?;
    let wl = cpu::loss(wide, &ww, &ws.tokens, &ws.targets).map_err(str::to_owned)?;
    let wg = wo.gradient.ok_or("Falta gradiente ancho")?;
    let positions = [
        wide.layer(0).n1 + 300,
        wide.layer(1).n2 + 350,
        wide.final_norm() + 383,
        wide.dim + 300,
    ];
    let mut wide_max = 0.0f32;
    for i in positions {
        let x = ww[i];
        let eps = 0.002;
        ww[i] = x + eps;
        let p = cpu::loss(wide, &ww, &ws.tokens, &ws.targets).map_err(str::to_owned)?;
        ww[i] = x - eps;
        let m = cpu::loss(wide, &ww, &ws.tokens, &ws.targets).map_err(str::to_owned)?;
        ww[i] = x;
        wide_max = wide_max.max(((p - m) / (2. * eps) - wg[i]).abs());
    }
    let wide_loss = (wl - wo.losses[0]).abs();
    let wide_pass = wide_loss < 0.001 && wide_max < 0.002;
    let large = cpu::Config {
        vocab: 19,
        dim: 768,
        heads: 12,
        layers: 1,
        ff: 1536,
        context: 4,
    };
    let mut lw = cpu::initialize(large, 109).map_err(str::to_owned)?;
    let ls = gpu::Sample {
        tokens: vec![1, 2, 3, 4],
        targets: vec![-1, 3, 4, 5],
    };
    let lo = gpu::train(root, shape(large), &lw, std::slice::from_ref(&ls), 0., true)?;
    let ll = cpu::loss(large, &lw, &ls.tokens, &ls.targets).map_err(str::to_owned)?;
    let lg = lo.gradient.ok_or("Falta gradiente 768")?;
    let mut large_error = 0.0f32;
    for i in [large.layer(0).n1 + 700, large.final_norm() + 700] {
        let x = lw[i];
        let eps = 0.002;
        lw[i] = x + eps;
        let p = cpu::loss(large, &lw, &ls.tokens, &ls.targets).map_err(str::to_owned)?;
        lw[i] = x - eps;
        let m = cpu::loss(large, &lw, &ls.tokens, &ls.targets).map_err(str::to_owned)?;
        lw[i] = x;
        large_error = large_error.max(((p - m) / (2. * eps) - lg[i]).abs());
    }
    let large_loss = (ll - lo.losses[0]).abs();
    let large_pass = large_loss < 0.001 && large_error < 0.002;
    let max_width = cpu::Config {
        vocab: 19,
        dim: 1024,
        heads: 16,
        layers: 1,
        ff: 4096,
        context: 4,
    };
    let mut lw = cpu::initialize(max_width, 109).map_err(str::to_owned)?;
    let ls = gpu::Sample {
        tokens: vec![1, 2, 3, 4],
        targets: vec![-1, 3, 4, 5],
    };
    let lo = gpu::train(
        root,
        shape(max_width),
        &lw,
        std::slice::from_ref(&ls),
        0.,
        true,
    )?;
    let ll = cpu::loss(max_width, &lw, &ls.tokens, &ls.targets).map_err(str::to_owned)?;
    let lg = lo.gradient.ok_or("Falta gradiente 1024")?;
    let mut max_width_error = 0.0f32;
    for i in [max_width.layer(0).n1 + 1000, max_width.final_norm() + 1000] {
        let x = lw[i];
        let eps = 0.002;
        lw[i] = x + eps;
        let p = cpu::loss(max_width, &lw, &ls.tokens, &ls.targets).map_err(str::to_owned)?;
        lw[i] = x - eps;
        let m = cpu::loss(max_width, &lw, &ls.tokens, &ls.targets).map_err(str::to_owned)?;
        lw[i] = x;
        max_width_error = max_width_error.max(((p - m) / (2. * eps) - lg[i]).abs());
    }
    let max_width_loss = (ll - lo.losses[0]).abs();
    let max_width_pass = max_width_loss < 0.001 && max_width_error < 0.002;
    let identical = gpu.weights == w;
    Ok(
        json!({"shape":{"parameters":c.parameters(),"layers":c.layers,"heads":c.heads,"dim":c.dim},"loss_cpu":oracle,"loss_cuda":gpu.losses[0],"loss_abs_error":loss_error,
 "causal_future_error":causal_error,"rate_zero_unchanged":identical,"gradients":gradients,"wide_strided":{"passed":wide_pass,"dimension":384,"loss_abs_error":wide_loss,"gradient_max_abs":wide_max},"large_strided":{"passed":large_pass,"dimension":768,"loss_abs_error":large_loss,"gradient_max_abs":large_error},"max_width":{"passed":max_width_pass,"dimension":1024,"loss_abs_error":max_width_loss,"gradient_max_abs":max_width_error},"passed":max_width_pass&&large_pass&&wide_pass&&loss_error<0.0001&&causal_error<0.000001&&identical&&gradients.iter().all(|g|g["passed"]==true),"sm":[gpu.sm.0,gpu.sm.1]}),
    )
}
/// Convert full prompt + completion into overlapping causal windows; mask prompt
/// and previously supervised positions, and never score padded positions.
fn windows(e: &Encoding, row: &super::Row, t: usize) -> Result<Vec<gpu::Sample>, String> {
    let ex = e.example(row)?;
    let mut seq = ex.p;
    seq.push(e.sep);
    let first = seq.len() - 1;
    seq.extend_from_slice(&ex.a);
    let mut target = first;
    let mut ret = Vec::new();
    while target < seq.len() - 1 {
        let start = target.saturating_sub(t / 2);
        let end = (start + t).min(seq.len() - 1);
        if end <= target {
            return Err("Ventana causal sin avance".into());
        }
        let mut tokens = vec![0; t];
        let mut targets = vec![-1; t];
        for i in start..end {
            tokens[i - start] = seq[i];
            if i >= target {
                targets[i - start] = seq[i + 1] as i32;
            }
        }
        ret.push(gpu::Sample { tokens, targets });
        target = end;
    }
    Ok(ret)
}
fn metrics(out: &gpu::Output, samples: &[gpu::Sample]) -> Value {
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
const EXPANDED_TRAIN: &str =
    include_str!("../../../../training/corpora/boddy-multilayer-expanded-v1.jsonl");
const EXPANDED_HELD: &str =
    include_str!("../../../../training/corpora/boddy-multilayer-expanded-held-v1.jsonl");
fn extra_rows(text: &str) -> Result<Vec<super::Row>, String> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| {
            let v: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
            let kind = v["kind"].as_str().ok_or("Falta clase")?;
            let q = v["q"].as_str().ok_or("Falta pregunta")?;
            let a = v["a"].as_str().ok_or("Falta respuesta")?;
            if !matches!(
                kind,
                "code_rust"
                    | "code_python"
                    | "paragraph_es"
                    | "paragraph_en"
                    | "learning"
                    | "learning_en"
            ) || q.len() > 512
                || a.len() > 1024
                || q.is_empty()
                || a.is_empty()
            {
                return Err("Dato expandido inválido".into());
            }
            Ok(super::row(kind, q, a))
        })
        .collect()
}
fn curriculum(expanded: bool) -> Result<Vec<super::Row>, String> {
    let mut rows = train_rows();
    if expanded {
        rows.extend(extra_rows(EXPANDED_TRAIN)?);
        let known: std::collections::BTreeSet<_> = rows.iter().map(|r| (&r.kind, &r.q)).collect();
        if extra_rows(EXPANDED_HELD)?
            .iter()
            .any(|r| known.contains(&(&r.kind, &r.q)))
        {
            return Err("Examen expandido contaminado".into());
        }
    }
    Ok(rows)
}
pub fn train(root: &Path, steps: usize) -> Result<Value, String> {
    train_profile(root, steps, 0)
}
pub fn train_wide(root: &Path, steps: usize) -> Result<Value, String> {
    train_profile(root, steps, 1)
}
pub fn train_expanded(root: &Path, steps: usize) -> Result<Value, String> {
    train_profile(root, steps, 2)
}
pub fn train_xl(root: &Path, steps: usize) -> Result<Value, String> {
    train_profile(root, steps, 3)
}
fn train_profile(root: &Path, steps: usize, profile: u8) -> Result<Value, String> {
    let wide = profile >= 1;
    let expanded = profile >= 2;
    let xl = profile == 3;
    if !(1..=20000).contains(&steps) {
        return Err("Pasos multilayer: 1..20000".into());
    }
    let started = Instant::now();
    let proof = parity(root)?;
    if proof["passed"] != true {
        return Err(format!("Paridad no superada: {proof}"));
    }
    let rows = curriculum(expanded)?;
    let bpe = tokenizer(&rows, if expanded { 2400 } else { MERGES })?;
    let e = Encoding::new(bpe, &rows);
    let c = cpu::Config {
        vocab: e.config().vocab,
        dim: if xl {
            512
        } else if wide {
            384
        } else {
            192
        },
        heads: if wide { 8 } else { 6 },
        layers: if xl {
            12
        } else if wide {
            6
        } else {
            4
        },
        ff: if xl {
            2048
        } else if wide {
            1536
        } else {
            768
        },
        context: 96,
    };
    let initial = cpu::initialize(c, 2027).map_err(str::to_owned)?;
    let mut samples = Vec::new();
    for r in &rows {
        samples.extend(windows(&e, r, c.context)?);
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
    if expanded {
        for r in extra_rows(EXPANDED_HELD)? {
            transfer.extend(windows(&e, &r, c.context)?);
        }
    }
    let rate = if xl {
        0.0002
    } else if expanded {
        0.0003
    } else {
        0.001
    };
    let start_dev = gpu::train(root, shape(c), &initial, &dev, 0., false)?;
    let mut rng = Rng(404);
    let mut seen = vec![false; samples.len()];
    let mut schedule = Vec::with_capacity(steps);
    for _ in 0..steps {
        let i = (rng.next_u32() >> 8) as usize % samples.len();
        seen[i] = true;
        schedule.push(samples[i].clone());
    }
    let trained = gpu::train(root, shape(c), &initial, &schedule, rate, false)?;
    let dev_after = gpu::train(root, shape(c), &trained.weights, &dev, 0., false)?;
    let final_after = gpu::train(root, shape(c), &trained.weights, &final_set, 0., false)?;
    let transfer_after = if expanded {
        metrics(
            &gpu::train(root, shape(c), &trained.weights, &transfer, 0., false)?,
            &transfer,
        )
    } else {
        Value::Null
    };
    let id = format!(
        "multi-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos()
    );
    let rel = Path::new("data/lexical").join(&id);
    boddy_reader::plain_path(root, &rel)?;
    let dir = root.join(rel);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let weights: Vec<_> = trained
        .weights
        .iter()
        .flat_map(|w| w.to_le_bytes())
        .collect();
    let corpus = serde_json::to_vec(
        &rows
            .iter()
            .map(|r| (&r.kind, &r.q, &r.a))
            .collect::<Vec<_>>(),
    )
    .map_err(|e| e.to_string())?;
    let merges = serde_json::to_vec(e.bpe.merges()).map_err(|e| e.to_string())?;
    let labels = serde_json::to_vec(&e.kinds).map_err(|e| e.to_string())?;
    let meta = json!({"schema":1,"curriculum":if expanded{"expanded-v1"}else{"original"},"optimizer":"Adam clip1 warmup cosine","rate":rate,"architecture":"causal-multihead-rms-ffn-v1","vocab":c.vocab,"dim":c.dim,"heads":c.heads,"layers":c.layers,"ff":c.ff,"context":c.context,"parameters":c.parameters(),"seed":2027,"steps":steps,"weights_sha256":hash(&weights),"training_sha256":hash(&corpus),"merges_sha256":hash(&merges),"labels_sha256":hash(&labels)});
    super::super::write_new(&dir.join("weights.f32le"), &weights)?;
    super::super::write_new(&dir.join("merges.json"), &merges)?;
    super::super::write_new(&dir.join("labels.json"), &labels)?;
    super::super::write_new(
        &dir.join("checkpoint.json"),
        &serde_json::to_vec_pretty(&meta).map_err(|e| e.to_string())?,
    )?;
    let stored = fs::read(dir.join("weights.f32le")).map_err(|e| e.to_string())?;
    if stored != weights {
        return Err("Pesos no reversibles".into());
    }
    let restored: Vec<_> = stored
        .chunks_exact(4)
        .map(|a| f32::from_le_bytes(a.try_into().unwrap()))
        .collect();
    let reload = gpu::train(root, shape(c), &restored, &dev, 0., false)?;
    if reload.losses != dev_after.losses || reload.accuracy != dev_after.accuracy {
        return Err("Recarga reproduce resultados distintos".into());
    }
    let report = json!({"id":id,"parameters":c.parameters(),"architecture":meta,"parity":proof,"rows":rows.len(),"train_windows":samples.len(),"sampled_windows":seen.iter().filter(|x|**x).count(),
 "steps":steps,"training":metrics(&trained,&schedule),"dev_before":metrics(&start_dev,&dev),"dev_after":metrics(&dev_after,&dev),"final_after":metrics(&final_after,&final_set),"expanded_transfer":transfer_after,
 "cuda":{"sm":[trained.sm.0,trained.sm.1],"vram_mib":trained.vram_mib,"allocated_mib":trained.allocated_mib,"kernel_ms":trained.kernel_ms,"total_ms":trained.elapsed_ms},"checkpoint_roundtrip":true,"elapsed_ms":started.elapsed().as_millis(),"experimental_only":true,"note":"precisión con teacher forcing; no es creatividad libre ni examen de respuestas completas"});
    super::super::write_new(
        &dir.join("metrics.json"),
        &serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?,
    )?;
    Ok(report)
}
fn loaded(root: &Path, id: &str) -> Result<(cpu::Config, Encoding, Vec<f32>, bool), String> {
    use std::io::Read;
    if !id
        .strip_prefix("multi-")
        .is_some_and(|s| !s.is_empty() && s.len() <= 30 && s.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("ID Transformer inválido".into());
    }
    let read = |name: &str, max: usize| -> Result<Vec<u8>, String> {
        let rel = Path::new("data/lexical").join(id).join(name);
        boddy_reader::plain_path(root, &rel)?;
        let mut b = Vec::new();
        fs::File::open(root.join(rel))
            .map_err(|e| e.to_string())?
            .take(max as u64 + 1)
            .read_to_end(&mut b)
            .map_err(|e| e.to_string())?;
        if b.len() > max {
            return Err("Archivo Transformer fuera de límite".into());
        }
        Ok(b)
    };
    let meta: Value =
        serde_json::from_slice(&read("checkpoint.json", 4096)?).map_err(|e| e.to_string())?;
    let get = |s: &str| {
        meta[s]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .ok_or("Configuración incompleta")
    };
    let c = cpu::Config {
        vocab: get("vocab")?,
        dim: get("dim")?,
        heads: get("heads")?,
        layers: get("layers")?,
        ff: get("ff")?,
        context: get("context")?,
    };
    c.validate().map_err(str::to_owned)?;
    let rows = curriculum(meta["curriculum"] == "expanded-v1")?;
    let merge = read("merges.json", 128 * 1024)?;
    let labels = read("labels.json", 4096)?;
    let bpe = boddy_transformer::bpe::Bpe::from_merges(
        serde_json::from_slice(&merge).map_err(|e| e.to_string())?,
    )
    .map_err(str::to_owned)?;
    let e = Encoding::new(bpe, &rows);
    let corpus = serde_json::to_vec(
        &rows
            .iter()
            .map(|r| (&r.kind, &r.q, &r.a))
            .collect::<Vec<_>>(),
    )
    .map_err(|e| e.to_string())?;
    let bytes = read("weights.f32le", c.parameters() * 4)?;
    if meta["schema"] != 1
        || meta["architecture"] != "causal-multihead-rms-ffn-v1"
        || c.vocab != e.config().vocab
        || meta["parameters"] != c.parameters()
        || meta["weights_sha256"] != hash(&bytes)
        || bytes.len() != c.parameters() * 4
        || meta["training_sha256"] != hash(&corpus)
        || meta["merges_sha256"] != hash(&merge)
        || meta["labels_sha256"] != hash(&labels)
        || labels != serde_json::to_vec(&e.kinds).map_err(|e| e.to_string())?
    {
        return Err("Checkpoint Transformer incompatible".into());
    }
    let w: Vec<_> = bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect();
    if w.iter().any(|x| !x.is_finite()) {
        return Err("Pesos no finitos".into());
    }
    Ok((c, e, w, meta["curriculum"] == "expanded-v1"))
}
fn generate_rows(
    root: &Path,
    c: cpu::Config,
    e: &Encoding,
    w: &[f32],
    cases: &[super::Row],
) -> Result<Value, String> {
    let mut items = Vec::new();
    let start = Instant::now();
    let mut gpu_ms = 0.;
    for chunk in cases.chunks(16) {
        let mut prompts = Vec::new();
        for r in chunk {
            let mut p = e.example(r)?.p;
            p.push(e.sep);
            prompts.push(p[p.len().saturating_sub(c.context)..].to_vec());
        }
        let generated = gpu::generate(root, shape(c), w, &prompts, e.eos, 128)?;
        gpu_ms += generated.kernel_ms;
        for (r, g) in chunk.iter().zip(generated.items) {
            let text = e.bpe.decode(&g.tokens).ok();
            let exact = g.ended && text.as_deref() == Some(&r.a);
            items.push(json!({"kind":r.kind,"question":r.q,"text":text,"expected":r.a,"tokens":g.tokens.len(),"ended":g.ended,"unexpected_special":g.unexpected_special,"exact":exact}));
        }
    }
    Ok(
        json!({"total":items.len(),"exact":items.iter().filter(|r|r["exact"]==true).count(),"items":items,
     "cuda_kernel_ms":gpu_ms,"elapsed_ms":start.elapsed().as_millis(),"method":"autoregresivo CUDA con pesos residentes, sin respuestas objetivo en el prompt"}),
    )
}
pub fn generate_exam(root: &Path, id: &str) -> Result<Value, String> {
    let (c, e, w, expanded) = loaded(root, id)?;
    let _ = expanded;
    let cases = exam_rows();
    let result = generate_rows(root, c, &e, &w, &cases)?;
    Ok(json!({"id":id,"parameters":c.parameters(),"exam":result}))
}
pub fn generate_final(root: &Path, id: &str) -> Result<Value, String> {
    let (c, e, w, expanded) = loaded(root, id)?;
    let cases = final_rows();
    let final_exam = generate_rows(root, c, &e, &w, &cases)?;
    let expanded = if expanded {
        generate_rows(root, c, &e, &w, &extra_rows(EXPANDED_HELD)?)?
    } else {
        Value::Null
    };
    Ok(json!({"id":id,"parameters":c.parameters(),"final":final_exam,"expanded":expanded}))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn expanded_curriculum_is_distinct() {
        assert_eq!(extra_rows(EXPANDED_TRAIN).unwrap().len(), 468);
        assert_eq!(extra_rows(EXPANDED_HELD).unwrap().len(), 76);
        assert_eq!(curriculum(true).unwrap().len(), 959);
    }
    #[test]
    fn causal_windows_mask_prompt_and_padding() {
        let data = train_rows();
        let e = Encoding::new(
            boddy_transformer::bpe::Bpe::from_merges(Vec::new()).unwrap(),
            &data,
        );
        let r = super::super::row(
            "paragraph_es",
            "pregunta",
            "Esta es una respuesta larga que no cabe en una ventana de ocho palabras.",
        );
        let expected = e.example(&r).unwrap().a.len();
        let out = windows(&e, &r, 16).unwrap();
        assert_eq!(
            out.iter()
                .flat_map(|s| s.targets.iter())
                .filter(|x| **x >= 0)
                .count(),
            expected
        );
        assert_eq!(
            out.last().unwrap().targets.iter().rfind(|x| **x >= 0),
            Some(&(e.eos as i32))
        );
    }
}
