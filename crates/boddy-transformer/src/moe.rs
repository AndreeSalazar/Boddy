//! Sparse mixture of feed-forward experts. Scalar oracle for future CUDA routing.
//! Top-k selection is discrete; gradients are exact within a fixed selection.
//! The auxiliary loss uses detached batch assignment fractions.
pub mod dispatch;
pub mod effort;
use alloc::{vec, vec::Vec};

#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub dim: usize,
    pub hidden: usize,
    pub experts: usize,
    pub top: usize,
}
impl Config {
    pub fn validate(self) -> Result<(), &'static str> {
        if !(2..=1024).contains(&self.dim)
            || !(2..=4096).contains(&self.hidden)
            || !(2..=32).contains(&self.experts)
            || !(2..=self.experts).contains(&self.top)
        {
            return Err("Invalid MoE shape");
        }
        Ok(())
    }
    pub fn router(self) -> usize {
        self.experts * self.dim
    }
    pub fn bank(self) -> usize {
        2 * self.dim * self.hidden
    }
    pub fn parameters(self) -> usize {
        self.router() + self.experts * self.bank()
    }
    pub fn active(self) -> usize {
        self.router() + self.top * self.bank()
    }
    fn expert(self, id: usize) -> usize {
        self.router() + self.bank() * id
    }
}

/// Parameter-only budget for a hypothetical causal decoder with a sparse FFN
/// in every block. Token embeddings are tied; no bias matrices are assumed.
/// Active count includes all shared tensors (an upper bound, embeddings gather).
#[derive(Clone, Copy, Debug)]
pub struct DecoderBudget {
    pub total: u64,
    pub active_per_token_upper_bound: u64,
}
pub fn decoder_budget(
    c: Config,
    vocab: usize,
    context: usize,
    layers: usize,
) -> Result<DecoderBudget, &'static str> {
    c.validate()?;
    if !(8..=65536).contains(&vocab)
        || !(4..=16384).contains(&context)
        || !(1..=128).contains(&layers)
    {
        return Err("Invalid decoder budget");
    }
    let d = c.dim as u64;
    let shared = (vocab as u64 + context as u64) * d + d;
    let attention = 2 * d + 4 * d * d;
    Ok(DecoderBudget {
        total: shared + layers as u64 * (attention + c.parameters() as u64),
        active_per_token_upper_bound: shared + layers as u64 * (attention + c.active() as u64),
    })
}
pub struct Forward {
    pub output: Vec<f32>,
    pub selected: Vec<usize>,
    pub gate: Vec<f32>,
    pub probabilities: Vec<f32>,
    hidden: Vec<Vec<f32>>,
    expert_output: Vec<Vec<f32>>,
}
fn softmax(x: &[f32]) -> Vec<f32> {
    let max = x.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mut p: Vec<_> = x.iter().map(|v| libm::expf(v - max)).collect();
    let sum = p.iter().sum::<f32>();
    for v in &mut p {
        *v /= sum;
    }
    p
}
fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
pub fn forward(c: Config, weights: &[f32], x: &[f32]) -> Result<Forward, &'static str> {
    c.validate()?;
    if weights.len() != c.parameters()
        || x.len() != c.dim
        || x.iter().chain(weights).any(|v| !v.is_finite())
    {
        return Err("Invalid MoE tensors");
    }
    let logits: Vec<_> = weights[..c.router()]
        .chunks_exact(c.dim)
        .map(|w| dot(w, x))
        .collect();
    if logits.iter().any(|v| !v.is_finite()) {
        return Err("Router overflow");
    }
    let probabilities = softmax(&logits);
    let mut selected: Vec<_> = (0..c.experts).collect();
    selected.sort_by(|&i, &j| logits[j].total_cmp(&logits[i]).then(i.cmp(&j)));
    selected.truncate(c.top);
    let gate = softmax(&selected.iter().map(|&i| logits[i]).collect::<Vec<_>>());
    let mut output = vec![0.; c.dim];
    let mut hidden = Vec::new();
    let mut expert_output = Vec::new();
    for (&id, &g) in selected.iter().zip(&gate) {
        let base = c.expert(id);
        let mid = base + c.dim * c.hidden;
        let h: Vec<_> = weights[base..mid]
            .chunks_exact(c.dim)
            .map(|w| libm::tanhf(dot(w, x)))
            .collect();
        let y: Vec<_> = weights[mid..base + c.bank()]
            .chunks_exact(c.hidden)
            .map(|w| dot(w, &h))
            .collect();
        for (out, v) in output.iter_mut().zip(&y) {
            *out += g * v;
        }
        hidden.push(h);
        expert_output.push(y);
    }
    if output.iter().any(|v| !v.is_finite()) {
        return Err("Expert overflow");
    }
    Ok(Forward {
        output,
        selected,
        gate,
        probabilities,
        hidden,
        expert_output,
    })
}
/// Backprop from external output gradient; detached load fractions sum to one
/// over selected slots in the batch, not over all available experts.
pub fn backward(
    c: Config,
    w: &[f32],
    x: &[f32],
    dy: &[f32],
    load: &[f32],
    alpha: f32,
) -> Result<(Vec<f32>, Vec<f32>), &'static str> {
    let f = forward(c, w, x)?;
    if dy.len() != c.dim
        || load.len() != c.experts
        || !alpha.is_finite()
        || alpha < 0.
        || dy.iter().chain(load).any(|v| !v.is_finite())
        || load.iter().any(|v| *v < 0.)
        || (load.iter().sum::<f32>() - 1.).abs() > 0.0001
    {
        return Err("Invalid MoE backward inputs");
    }
    let mut dw = vec![0.; c.parameters()];
    let mut dx = vec![0.; c.dim];
    let mean = dot(&f.probabilities, load);
    let mut dz: Vec<_> = f
        .probabilities
        .iter()
        .zip(load)
        .map(|(p, l)| alpha * c.experts as f32 * p * (l - mean))
        .collect();
    let aggregate = dot(dy, &f.output);
    for (slot, &id) in f.selected.iter().enumerate() {
        let g = f.gate[slot];
        let h = &f.hidden[slot];
        let y = &f.expert_output[slot];
        dz[id] += g * (dot(dy, y) - aggregate);
        let base = c.expert(id);
        let mid = base + c.dim * c.hidden;
        let mut dh = vec![0.; c.hidden];
        for j in 0..c.dim {
            for k in 0..c.hidden {
                dw[mid + j * c.hidden + k] = g * dy[j] * h[k];
                dh[k] += g * dy[j] * w[mid + j * c.hidden + k];
            }
        }
        for k in 0..c.hidden {
            let d = dh[k] * (1. - h[k] * h[k]);
            for j in 0..c.dim {
                dw[base + k * c.dim + j] = d * x[j];
                dx[j] += d * w[base + k * c.dim + j];
            }
        }
    }
    for i in 0..c.experts {
        for j in 0..c.dim {
            dw[i * c.dim + j] = dz[i] * x[j];
            dx[j] += dz[i] * w[i * c.dim + j];
        }
    }
    if dw.iter().chain(&dx).any(|v| !v.is_finite()) {
        return Err("Gradient overflow");
    }
    Ok((dw, dx))
}
pub fn initialize(c: Config, mut seed: u32) -> Result<Vec<f32>, &'static str> {
    c.validate()?;
    Ok((0..c.parameters())
        .map(|_| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            ((seed >> 8) as f32 / 16777216. - 0.5) * 0.5
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    const C: Config = Config {
        dim: 4,
        hidden: 6,
        experts: 4,
        top: 2,
    };
    #[test]
    fn sparse_gradients_and_router_match_finite_difference() {
        let mut w = initialize(C, 9).unwrap();
        let mut x = [0.3, -0.7, 0.2, 0.9];
        let dy = [0.1, 0.4, -0.7, 0.3];
        let load = [0.4, 0.3, 0.2, 0.1];
        let alpha = 0.05;
        let f = forward(C, &w, &x).unwrap();
        assert_eq!(f.selected.len(), 2);
        assert!(C.active() < C.parameters());
        let (dw, dx) = backward(C, &w, &x, &dy, &load, alpha).unwrap();
        let loss = |w: &[f32], x: &[f32]| {
            let y = forward(C, w, x).unwrap();
            assert_eq!(f.selected, y.selected);
            dot(&y.output, &dy) + alpha * C.experts as f32 * dot(&y.probabilities, &load)
        };
        for id in 0..C.experts {
            if !f.selected.contains(&id) {
                assert!(dw[C.expert(id)..C.expert(id) + C.bank()]
                    .iter()
                    .all(|&g| g == 0.));
            }
        }
        let eps = 0.001;
        for i in 0..w.len() {
            let a = w[i];
            w[i] = a + eps;
            let p = loss(&w, &x);
            w[i] = a - eps;
            let m = loss(&w, &x);
            w[i] = a;
            assert!(((p - m) / (2. * eps) - dw[i]).abs() < 0.0001, "weight {i}");
        }
        for i in 0..x.len() {
            let a = x[i];
            x[i] = a + eps;
            let p = loss(&w, &x);
            x[i] = a - eps;
            let m = loss(&w, &x);
            x[i] = a;
            assert!(((p - m) / (2. * eps) - dx[i]).abs() < 0.0001, "input {i}");
        }
        assert!(dw[..C.router()].iter().any(|v| v.abs() > 1e-5));
    }
    #[test]
    fn target_profile_is_a_budget_not_trained_parameters() {
        let b = decoder_budget(
            Config {
                dim: 1024,
                hidden: 3584,
                experts: 8,
                top: 2,
            },
            2131,
            96,
            24,
        )
        .unwrap();
        assert_eq!(b.total, 1_512_476_672);
        assert_eq!(b.active_per_token_upper_bound, 455_512_064);
    }
    #[test]
    fn invalid_shapes_and_tensors_are_rejected() {
        assert!(Config { top: 1, ..C }.validate().is_err());
        assert!(forward(C, &[], &[0.; 4]).is_err());
        let w = initialize(C, 1).unwrap();
        assert!(forward(C, &w, &[f32::NAN; 4]).is_err());
        assert!(backward(C, &w, &[0.; 4], &[1.; 4], &[0.; 4], 0.1).is_err());
    }
    fn dataset(scales: &[f32]) -> Vec<([f32; 4], [f32; 4])> {
        let mut data = Vec::new();
        for domain in 0..4 {
            for &scale in scales {
                let mut x = [0.; 4];
                x[domain] = scale;
                let mut y = [0.; 4];
                y[(domain + 1) % 4] = libm::tanhf(2. * scale);
                y[(domain + 2) % 4] = -libm::tanhf(scale);
                data.push((x, y));
            }
        }
        data
    }
    fn measure(c: Config, w: &[f32], rows: &[([f32; 4], [f32; 4])]) -> (f32, Vec<usize>) {
        let mut loss = 0.;
        let mut hits = vec![0; c.experts];
        for (x, y) in rows {
            let f = forward(c, w, x).unwrap();
            for id in f.selected {
                hits[id] += 1;
            }
            loss += f
                .output
                .iter()
                .zip(y)
                .map(|(a, b)| (a - b) * (a - b))
                .sum::<f32>()
                / 2.;
        }
        (loss / rows.len() as f32, hits)
    }
    fn exercise(c: Config) -> (f32, f32, Vec<usize>) {
        let mut w = initialize(c, 2027).unwrap();
        let train = dataset(&[0.5, 0.8, 1.1, 1.4]);
        let held = dataset(&[0.65, 0.95, 1.25]);
        let (before, _) = measure(c, &w, &held);
        for _ in 0..1500 {
            let (_, hits) = measure(c, &w, &train);
            let load: Vec<_> = hits
                .iter()
                .map(|&n| n as f32 / (train.len() * c.top) as f32)
                .collect();
            let mut batch_gradient = vec![0.; c.parameters()];
            for (x, y) in &train {
                let f = forward(c, &w, x).unwrap();
                let dy: Vec<_> = f.output.iter().zip(y).map(|(a, b)| a - b).collect();
                let (g, _) = backward(c, &w, x, &dy, &load, 0.02).unwrap();
                for (a, b) in batch_gradient.iter_mut().zip(g) {
                    *a += b;
                }
            }
            for (a, b) in w.iter_mut().zip(batch_gradient) {
                *a -= 0.15 * b / train.len() as f32;
            }
        }
        let (after, hits) = measure(c, &w, &held);
        (before, after, hits)
    }
    #[test]
    fn trains_sparse_experts_on_held_inputs_and_compares_dense_control() {
        extern crate std;
        let sparse = exercise(C);
        let all = exercise(Config {
            top: C.experts,
            ..C
        });
        std::println!("sparse top2: before={} after={} routes={:?} active={}/{}; all4 before={} after={} routes={:?}",sparse.0,sparse.1,sparse.2,C.active(),C.parameters(),all.0,all.1,all.2);
        assert!(sparse.1 < sparse.0 * 0.10);
        assert!(all.1 < all.0 * 0.10);
        assert!(sparse.2.iter().all(|&n| n > 0));
        assert_eq!(sparse.2.iter().sum::<usize>(), 12 * C.top);
    }
}
