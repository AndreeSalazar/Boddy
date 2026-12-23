//! Sparse CPU inference from the trained review MoE checkpoint; immutable tensor manifest.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};
const LOCK: &str = include_str!("../../../training/review-moe-v1.lock.json");
const WEIGHTS: &str = "data/lab/metacognition-v1/review.safetensors";
const D: usize = 1024;
const H: usize = 2048;
const E: usize = 8;
struct Reader {
    file: File,
    manifest: Value,
    bytes: u64,
    read_bytes: u64,
}
impl Reader {
    fn new(root: &Path) -> Result<Self, String> {
        boddy_reader::plain_path(root, Path::new(WEIGHTS))?;
        let manifest: Value = serde_json::from_str(LOCK).map_err(|e| e.to_string())?;
        let file = File::open(root.join(WEIGHTS)).map_err(|e| e.to_string())?;
        let bytes = file.metadata().map_err(|e| e.to_string())?.len();
        if manifest["schema"] != 1 || manifest["bytes"].as_u64() != Some(bytes) {
            return Err("review checkpoint size mismatch".into());
        }
        Ok(Self {
            file,
            manifest,
            bytes,
            read_bytes: 0,
        })
    }
    fn tensor(&mut self, name: &str, shape: &[usize]) -> Result<Vec<f32>, String> {
        let t = &self.manifest["tensors"][name];
        if t["shape"] != json!(shape) {
            return Err("review tensor shape mismatch".into());
        }
        let bytes = shape.iter().product::<usize>() * 4;
        let off = t["offset"].as_u64().ok_or("missing review offset")?;
        if t["bytes"].as_u64() != Some(bytes as u64)
            || !matches!(off.checked_add(bytes as u64),Some(n) if n<=self.bytes)
        {
            return Err("review tensor outside file".into());
        }
        self.file
            .seek(SeekFrom::Start(off))
            .map_err(|e| e.to_string())?;
        let mut raw = vec![0u8; bytes];
        self.file.read_exact(&mut raw).map_err(|e| e.to_string())?;
        if t["sha256"].as_str() != Some(&format!("{:x}", Sha256::digest(&raw))) {
            return Err("review tensor hash mismatch".into());
        }
        let v: Vec<f32> = raw
            .chunks_exact(4)
            .map(|x| f32::from_le_bytes(x.try_into().unwrap()))
            .collect();
        if v.iter().any(|x| !x.is_finite()) {
            return Err("nonfinite review weight".into());
        }
        self.read_bytes += bytes as u64;
        Ok(v)
    }
    fn linear(&mut self, name: &str, x: &[f32], out: usize) -> Result<Vec<f32>, String> {
        let w = self.tensor(&format!("{name}.weight"), &[out, x.len()])?;
        let bias = self.tensor(&format!("{name}.bias"), &[out])?;
        Ok(w.chunks_exact(x.len())
            .zip(bias)
            .map(|(r, b)| r.iter().zip(x).map(|(a, x)| a * x).sum::<f32>() + b)
            .collect())
    }
}
fn gelu(x: f32) -> f32 {
    let z = x / std::f32::consts::SQRT_2;
    let t = 1.0 / (1.0 + 0.3275911 * z.abs());
    let erf = 1.0
        - (((((1.0614054 * t - 1.4531521) * t) + 1.4214138) * t - 0.28449672) * t + 0.2548296)
            * t
            * (-z * z).exp();
    x * 0.5 * (1.0 + erf.copysign(z))
}
fn softmax(x: &[f32]) -> Vec<f32> {
    let m = x.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mut y: Vec<f32> = x.iter().map(|v| (v - m).exp()).collect();
    let sum = y.iter().sum::<f32>();
    for v in &mut y {
        *v /= sum;
    }
    y
}
fn features(state: [u8; 6], domain: u8) -> Result<Vec<f32>, String> {
    let [b, p, a, u, e, v] = state;
    if [b, p, a, u].iter().any(|n| *n > 1) || e > 3 || v > 2 || domain >= 8 {
        return Err("invalid review input".into());
    }
    let mut x = vec![b as f32, p as f32, a as f32, u as f32];
    x.extend((0..4).map(|n| f32::from(n == e)));
    x.extend((0..3).map(|n| f32::from(n == v)));
    x.extend((0..8).map(|n| f32::from(n == domain)));
    Ok(x)
}
pub fn predict(root: &Path, state: [u8; 6], domain: u8, top: usize) -> Result<Value, String> {
    if !matches!(top, 2 | 4 | 8) {
        return Err("invalid expert budget".into());
    }
    let x = features(state, domain)?;
    let mut reader = Reader::new(root)?;
    let h: Vec<_> = reader
        .linear("encoder", &x, D)?
        .into_iter()
        .map(gelu)
        .collect();
    let route = reader.linear("router", &h, E)?;
    let mut ids: Vec<usize> = (0..E).collect();
    ids.sort_by(|a, b| route[*b].total_cmp(&route[*a]).then(a.cmp(b)));
    ids.truncate(top);
    let gates = softmax(&ids.iter().map(|&i| route[i]).collect::<Vec<_>>());
    let mut output = h.clone();
    for (&i, gate) in ids.iter().zip(gates) {
        let hidden: Vec<_> = reader
            .linear(&format!("experts.{i}.0"), &h, H)?
            .into_iter()
            .map(gelu)
            .collect();
        let expert = reader.linear(&format!("experts.{i}.2"), &hidden, D)?;
        for (a, b) in output.iter_mut().zip(expert) {
            *a += b * gate;
        }
    }
    let logits = reader.linear("head", &output, 7)?;
    if logits.iter().any(|x| !x.is_finite()) {
        return Err("nonfinite review output".into());
    }
    let probs = softmax(&logits);
    let action = (0..7)
        .max_by(|&a, &b| probs[a].total_cmp(&probs[b]))
        .ok_or("no review action")?;
    Ok(
        json!({"action":action,"confidence":probs[action],"experts":ids,"bytes_read":reader.read_bytes,
        "checkpoint_sha256":reader.manifest["checkpoint_sha256"],"active_params":reader.read_bytes/4,
        "backend":"rust-cpu-ssd","advisory":true}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inputs_and_gelu() {
        assert_eq!(features([1, 0, 0, 0, 0, 0], 0).unwrap().len(), 19);
        assert!(features([2, 0, 0, 0, 0, 0], 0).is_err());
        assert!((gelu(1.) - 0.8413447).abs() < 0.00001);
        assert!((gelu(-1.) + 0.1586553).abs() < 0.00001);
    }
}
