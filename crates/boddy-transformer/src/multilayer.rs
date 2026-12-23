//! Reference Transformer: independent multi-head causal blocks, RMSNorm,
//! learned positional embeddings, tied token embeddings and FFN.
//! Scalar forward is a verification oracle, not the GPU trainer.
use alloc::{vec, vec::Vec};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub vocab: usize,
    pub dim: usize,
    pub heads: usize,
    pub layers: usize,
    pub ff: usize,
    pub context: usize,
}
#[derive(Clone, Copy, Debug)]
pub struct Layer {
    pub n1: usize,
    pub q: usize,
    pub k: usize,
    pub v: usize,
    pub o: usize,
    pub n2: usize,
    pub f1: usize,
    pub f2: usize,
}
impl Config {
    pub fn validate(self) -> Result<(), &'static str> {
        if !(8..=4096).contains(&self.vocab)
            || !(8..=1024).contains(&self.dim)
            || self.heads == 0
            || self.dim % self.heads != 0
            || self.heads > 16
            || !(1..=24).contains(&self.layers)
            || self.ff < self.dim
            || self.ff > 4 * self.dim
            || !(4..=128).contains(&self.context)
        {
            return Err("Forma Transformer inválida");
        }
        Ok(())
    }
    pub fn layer_stride(self) -> usize {
        2 * self.dim + 4 * self.dim * self.dim + 2 * self.dim * self.ff
    }
    pub fn layer(self, i: usize) -> Layer {
        let d = self.dim;
        let base = self.vocab * d + self.context * d + i * self.layer_stride();
        let n1 = base;
        let q = n1 + d;
        let k = q + d * d;
        let v = k + d * d;
        let o = v + d * d;
        let n2 = o + d * d;
        let f1 = n2 + d;
        let f2 = f1 + d * self.ff;
        Layer {
            n1,
            q,
            k,
            v,
            o,
            n2,
            f1,
            f2,
        }
    }
    pub fn final_norm(self) -> usize {
        (self.vocab + self.context) * self.dim + self.layers * self.layer_stride()
    }
    pub fn parameters(self) -> usize {
        self.final_norm() + self.dim
    }
}
pub fn initialize(c: Config, seed: u32) -> Result<Vec<f32>, &'static str> {
    c.validate()?;
    let mut rng = seed;
    let scale = (1.0 / libm::sqrtf(c.dim as f32)) * 0.9;
    let mut w = vec![0.; c.parameters()];
    for x in &mut w {
        rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
        *x = ((rng >> 8) as f32 / 16777216. - 0.5) * 2. * scale;
    }
    for i in 0..c.layers {
        let l = c.layer(i);
        w[l.n1..l.n1 + c.dim].fill(1.);
        w[l.n2..l.n2 + c.dim].fill(1.);
    }
    w[c.final_norm()..].fill(1.);
    Ok(w)
}
/// Initialize in bounded chunks without allocating a model-sized host vector.
/// Identical seed, layout and RNG progression to initialize().
pub fn initialize_chunks<E>(
    c: Config,
    seed: u32,
    mut sink: impl FnMut(&[f32]) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<&'static str>,
{
    c.validate().map_err(E::from)?;
    let mut ranges = Vec::with_capacity(c.layers * 2 + 1);
    for i in 0..c.layers {
        let l = c.layer(i);
        ranges.push((l.n1, l.n1 + c.dim));
        ranges.push((l.n2, l.n2 + c.dim));
    }
    ranges.push((c.final_norm(), c.parameters()));
    let mut rng = seed;
    let mut r = 0usize;
    let scale = (1.0 / libm::sqrtf(c.dim as f32)) * 0.9;
    let mut chunk = Vec::with_capacity(65536);
    for i in 0..c.parameters() {
        rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
        while r < ranges.len() && i >= ranges[r].1 {
            r += 1;
        }
        let v = if r < ranges.len() && i >= ranges[r].0 {
            1.0
        } else {
            ((rng >> 8) as f32 / 16777216. - 0.5) * 2. * scale
        };
        chunk.push(v);
        if chunk.len() == 65536 {
            sink(&chunk)?;
            chunk.clear();
        }
    }
    if !chunk.is_empty() {
        sink(&chunk)?;
    }
    Ok(())
}
fn norm(x: &[f32], gain: &[f32], d: usize) -> Vec<f32> {
    let mut y = Vec::with_capacity(x.len());
    for row in x.chunks_exact(d) {
        let inv = 1. / libm::sqrtf(row.iter().map(|a| a * a).sum::<f32>() / d as f32 + 1e-5);
        y.extend(row.iter().zip(gain).map(|(a, g)| a * inv * g));
    }
    y
}
fn mat(x: &[f32], w: &[f32], d: usize, out: usize) -> Vec<f32> {
    let mut y = Vec::with_capacity(x.len() / d * out);
    for row in x.chunks_exact(d) {
        for weight in w.chunks_exact(d) {
            y.push(row.iter().zip(weight).map(|(a, b)| a * b).sum());
        }
    }
    y
}
fn add(mut x: Vec<f32>, y: &[f32]) -> Vec<f32> {
    for (a, b) in x.iter_mut().zip(y) {
        *a += b;
    }
    x
}
fn causal(c: Config, q: &[f32], k: &[f32], v: &[f32], t: usize) -> Vec<f32> {
    let d = c.dim;
    let dh = d / c.heads;
    let scale = 1. / libm::sqrtf(dh as f32);
    let mut out = vec![0.; t * d];
    for i in 0..t {
        for head in 0..c.heads {
            let h = head * dh;
            let mut scores = Vec::with_capacity(i + 1);
            for j in 0..=i {
                scores.push(
                    q[i * d + h..i * d + h + dh]
                        .iter()
                        .zip(&k[j * d + h..j * d + h + dh])
                        .map(|(a, b)| a * b)
                        .sum::<f32>()
                        * scale,
                );
            }
            let max = scores.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            for a in &mut scores {
                *a = libm::expf(*a - max);
            }
            let sum = scores.iter().sum::<f32>();
            for j in 0..=i {
                for a in 0..dh {
                    out[i * d + h + a] += scores[j] / sum * v[j * d + h + a];
                }
            }
        }
    }
    out
}
/// All logits over the sequence; the causal mask forbids reading later tokens.
pub fn forward(c: Config, w: &[f32], tokens: &[usize]) -> Result<Vec<f32>, &'static str> {
    c.validate()?;
    if w.len() != c.parameters()
        || w.iter().any(|x| !x.is_finite())
        || tokens.is_empty()
        || tokens.len() > c.context
        || tokens.iter().any(|x| *x >= c.vocab)
    {
        return Err("Entrada inválida");
    }
    let d = c.dim;
    let t = tokens.len();
    let f = c.ff;
    let mut x = Vec::with_capacity(t * d);
    for (i, &id) in tokens.iter().enumerate() {
        for j in 0..d {
            x.push(w[id * d + j] + w[(c.vocab + i) * d + j]);
        }
    }
    for i in 0..c.layers {
        let l = c.layer(i);
        let n = norm(&x, &w[l.n1..l.n1 + d], d);
        let q = mat(&n, &w[l.q..l.q + d * d], d, d);
        let k = mat(&n, &w[l.k..l.k + d * d], d, d);
        let v = mat(&n, &w[l.v..l.v + d * d], d, d);
        let m = causal(c, &q, &k, &v, t);
        let o = mat(&m, &w[l.o..l.o + d * d], d, d);
        let r = add(x, &o);
        let n = norm(&r, &w[l.n2..l.n2 + d], d);
        let mut ff = mat(&n, &w[l.f1..l.f1 + d * f], d, f);
        for a in &mut ff {
            *a = libm::tanhf(*a);
        }
        x = add(r, &mat(&ff, &w[l.f2..l.f2 + d * f], f, d));
    }
    let n = norm(&x, &w[c.final_norm()..], d);
    let logits = mat(&n, &w[..c.vocab * d], d, c.vocab);
    if logits.iter().any(|x| !x.is_finite()) {
        return Err("Logits no finitos");
    }
    Ok(logits)
}
/// Negative targets are masked. Average cross-entropy over real target positions.
pub fn loss(c: Config, w: &[f32], tokens: &[usize], targets: &[i32]) -> Result<f32, &'static str> {
    if targets.len() != tokens.len() || targets.iter().any(|t| *t < -1 || *t >= c.vocab as i32) {
        return Err("Objetivos inválidos");
    }
    let logits = forward(c, w, tokens)?;
    let (mut sum, mut n) = (0., 0);
    for (r, &target) in logits.chunks_exact(c.vocab).zip(targets) {
        if target < 0 {
            continue;
        }
        let max = r.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let z = r.iter().map(|x| libm::expf(*x - max)).sum::<f32>();
        sum += max + libm::logf(z) - r[target as usize];
        n += 1;
    }
    if n == 0 {
        return Err("No hay objetivos");
    }
    Ok(sum / n as f32)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn streamed_initializer_matches_exactly() {
        let c = Config {
            vocab: 19,
            dim: 16,
            heads: 4,
            layers: 3,
            ff: 64,
            context: 8,
        };
        let expected = initialize(c, 17).unwrap();
        let mut online = Vec::new();
        initialize_chunks::<&str>(c, 17, |x| {
            online.extend_from_slice(x);
            Ok(())
        })
        .unwrap();
        assert_eq!(expected, online);
    }
    #[test]
    fn multiple_blocks_and_strict_causality() {
        let c = Config {
            vocab: 16,
            dim: 8,
            heads: 2,
            layers: 3,
            ff: 16,
            context: 8,
        };
        let w = initialize(c, 7).unwrap();
        let a = forward(c, &w, &[1, 2, 3, 4]).unwrap();
        let b = forward(c, &w, &[1, 2, 12, 13]).unwrap();
        assert_eq!(&a[..2 * c.vocab], &b[..2 * c.vocab]);
        assert_ne!(&a[2 * c.vocab..], &b[2 * c.vocab..]);
        let mut other = w.clone();
        other[c.layer(1).v] += 0.3;
        assert_ne!(forward(c, &other, &[1, 2, 3, 4]).unwrap(), a);
        assert!(loss(c, &w, &[1, 2, 3, 4], &[-1, 2, 3, 4])
            .unwrap()
            .is_finite());
        assert!(loss(c, &w, &[1, 2], &[-1, -1]).is_err());
    }
}
