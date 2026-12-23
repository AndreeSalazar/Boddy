//! Decoder léxico autorregresivo con atención de pregunta e historial.
//! Gradiente analítico; no cinta escalar, no texto de salida predefinido.
use alloc::{vec, vec::Vec};

pub const CONTEXT: usize = 64;
pub const HISTORY: usize = 16;
#[derive(Clone, Copy, Debug)]
pub struct LexConfig {
    pub vocab: usize,
    pub dim: usize,
    pub context: usize,
    pub history: usize,
}
impl LexConfig {
    pub fn validate(self) -> Result<Self, &'static str> {
        if (8..=4096).contains(&self.vocab)
            && (8..=128).contains(&self.dim)
            && (16..=256).contains(&self.context)
            && self.history >= 4
            && self.history < self.context
        {
            Ok(self)
        } else {
            Err("Forma léxica inválida")
        }
    }
    fn table(self) -> usize {
        self.vocab * self.dim
    }
    pub fn parameters(self) -> usize {
        5 * self.table() + self.context * self.dim + self.vocab
    }
}
// Banks: query, key, value, residual, vocabulary head, position keys, head bias.
pub fn initialize(c: LexConfig, seed: u32) -> Result<Vec<f32>, &'static str> {
    c.validate()?;
    let mut state = seed;
    let mut w = vec![0.; c.parameters()];
    for x in &mut w[..c.parameters() - c.vocab] {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        *x = ((state >> 8) as f32 / 16777216. - 0.5) * 0.3;
    }
    Ok(w)
}
fn softmax(p: &mut [f32]) {
    let max = p.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mut sum = 0.;
    for v in p.iter_mut() {
        *v = libm::expf(*v - max);
        sum += *v;
    }
    for v in p.iter_mut() {
        *v /= sum;
    }
}
fn check(c: LexConfig, w: &[f32], prompt: &[usize], history: &[usize]) -> Result<(), &'static str> {
    c.validate()?;
    if w.len() != c.parameters()
        || prompt.is_empty()
        || prompt.len() > c.context - c.history
        || history.is_empty()
        || history.len() > c.history
        || prompt.iter().chain(history).any(|&id| id >= c.vocab)
    {
        return Err("Contexto o pesos fuera de contrato");
    }
    Ok(())
}
struct State {
    p: Vec<f32>,
    query: Vec<f32>,
    hidden: Vec<f32>,
    pa: Vec<f32>,
    ha: Vec<f32>,
}
fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}
fn row(w: &[f32], base: usize, id: usize, d: usize) -> &[f32] {
    &w[base + id * d..base + (id + 1) * d]
}
fn add_row(g: &mut [f32], base: usize, id: usize, d: usize, v: &[f32], scale: f32) {
    for (x, y) in g[base + id * d..base + (id + 1) * d].iter_mut().zip(v) {
        *x += scale * y;
    }
}
fn attention(
    c: LexConfig,
    w: &[f32],
    q: &[f32],
    tokens: &[usize],
    pos: usize,
    mix: &mut [f32],
) -> Vec<f32> {
    let d = c.dim;
    let t = c.table();
    let scale = 1. / libm::sqrtf(d as f32);
    let mut a = Vec::with_capacity(tokens.len());
    for (i, &id) in tokens.iter().enumerate() {
        let k = row(w, t, id, d);
        let p = row(w, 5 * t, pos + i, d);
        a.push((dot(q, k) + dot(q, p)) * scale);
    }
    softmax(&mut a);
    for (&weight, &id) in a.iter().zip(tokens) {
        for (m, v) in mix.iter_mut().zip(row(w, 2 * t, id, d)) {
            *m += 0.5 * weight * v;
        }
    }
    a
}
fn forward(c: LexConfig, w: &[f32], prompt: &[usize], history: &[usize]) -> State {
    let d = c.dim;
    let t = c.table();
    let last = *history.last().unwrap();
    let prev = history.iter().rev().nth(1).copied();
    let mut query = row(w, 0, last, d).to_vec();
    let mut mix = row(w, 3 * t, last, d).to_vec();
    // The first input token is the learned semantic intent, retained through decoding.
    for (a, b) in query.iter_mut().zip(row(w, 0, prompt[0], d)) {
        *a += b;
    }
    for (a, b) in mix.iter_mut().zip(row(w, 3 * t, prompt[0], d)) {
        *a += b;
    }
    if let Some(p) = prev {
        for (a, b) in query.iter_mut().zip(row(w, 0, p, d)) {
            *a += 0.5 * b;
        }
        for (a, b) in mix.iter_mut().zip(row(w, 3 * t, p, d)) {
            *a += 0.5 * b;
        }
    }
    let pa = attention(c, w, &query, prompt, 0, &mut mix);
    let ha = attention(c, w, &query, history, c.context - c.history, &mut mix);
    let hidden = mix.into_iter().map(libm::tanhf).collect::<Vec<_>>();
    let mut p = vec![0.; c.vocab];
    for (id, v) in p.iter_mut().enumerate() {
        *v = dot(&hidden, row(w, 4 * t, id, d)) + w[5 * t + c.context * d + id];
    }
    softmax(&mut p);
    State {
        p,
        query,
        hidden,
        pa,
        ha,
    }
}
pub fn probabilities(
    c: LexConfig,
    w: &[f32],
    prompt: &[usize],
    history: &[usize],
) -> Result<Vec<f32>, &'static str> {
    check(c, w, prompt, history)?;
    let p = forward(c, w, prompt, history).p;
    if p.iter().any(|v| !v.is_finite()) {
        return Err("Predicción no finita");
    }
    Ok(p)
}
struct Grad<'a> {
    c: LexConfig,
    w: &'a [f32],
    g: &'a mut [f32],
    q: &'a [f32],
    dh: &'a [f32],
    dq: &'a mut [f32],
}
impl Grad<'_> {
    fn attention(&mut self, tokens: &[usize], a: &[f32], pos: usize) {
        let d = self.c.dim;
        let t = self.c.table();
        let scale = 1. / libm::sqrtf(d as f32);
        let da: Vec<_> = tokens
            .iter()
            .map(|&id| 0.5 * dot(self.dh, row(self.w, 2 * t, id, d)))
            .collect();
        let mean = dot(a, &da);
        for (i, &id) in tokens.iter().enumerate() {
            let ds = a[i] * (da[i] - mean) * scale;
            add_row(self.g, 2 * t, id, d, self.dh, 0.5 * a[i]);
            add_row(self.g, t, id, d, self.q, ds);
            add_row(self.g, 5 * t, pos + i, d, self.q, ds);
            for ((dq, k), p) in
                self.dq
                    .iter_mut()
                    .zip(row(self.w, t, id, d))
                    .zip(row(self.w, 5 * t, pos + i, d))
            {
                *dq += ds * (k + p);
            }
        }
    }
}
/// Calculates the next-word cross entropy and its independent analytic gradient.
pub fn loss_gradient(
    c: LexConfig,
    w: &[f32],
    prompt: &[usize],
    history: &[usize],
    target: usize,
    g: &mut [f32],
) -> Result<f32, &'static str> {
    check(c, w, prompt, history)?;
    if target >= c.vocab || g.len() != w.len() {
        return Err("Objetivo o gradiente inválido");
    }
    g.fill(0.);
    let d = c.dim;
    let t = c.table();
    let s = forward(c, w, prompt, history);
    let loss = -libm::logf(s.p[target].max(1e-20));
    let mut dh = vec![0.; d];
    for (id, &prob) in s.p.iter().enumerate() {
        let delta = prob - f32::from(id == target);
        add_row(g, 4 * t, id, d, &s.hidden, delta);
        g[5 * t + c.context * d + id] = delta;
        for (a, b) in dh.iter_mut().zip(row(w, 4 * t, id, d)) {
            *a += delta * b;
        }
    }
    for (a, b) in dh.iter_mut().zip(&s.hidden) {
        *a *= 1. - b * b;
    }
    let last = *history.last().unwrap();
    let prev = history.iter().rev().nth(1).copied();
    add_row(g, 3 * t, last, d, &dh, 1.);
    add_row(g, 3 * t, prompt[0], d, &dh, 1.);
    if let Some(p) = prev {
        add_row(g, 3 * t, p, d, &dh, 0.5);
    }
    let mut dq = vec![0.; d];
    let mut ctx = Grad {
        c,
        w,
        g,
        q: &s.query,
        dh: &dh,
        dq: &mut dq,
    };
    ctx.attention(prompt, &s.pa, 0);
    ctx.attention(history, &s.ha, c.context - c.history);
    add_row(g, 0, last, d, &dq, 1.);
    add_row(g, 0, prompt[0], d, &dq, 1.);
    if let Some(p) = prev {
        add_row(g, 0, p, d, &dq, 0.5);
    }
    if !loss.is_finite() || g.iter().any(|v| !v.is_finite()) {
        return Err("Gradiente no finito");
    }
    Ok(loss)
}
/// AdaGrad acumulativo: solo modifica entradas con gradiente distinto de cero.
pub fn step(w: &mut [f32], g: &[f32], acc: &mut [f32], rate: f32) -> Result<(), &'static str> {
    if w.len() != g.len() || w.len() != acc.len() || !(0.001..=1.).contains(&rate) {
        return Err("Paso inválido");
    }
    for ((w, g), a) in w.iter_mut().zip(g).zip(acc) {
        if *g != 0. {
            *a += g * g;
            *w -= rate * g / (libm::sqrtf(*a) + 1e-5);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gradient_finite_difference_across_all_banks() {
        let c = LexConfig {
            vocab: 16,
            dim: 8,
            context: CONTEXT,
            history: HISTORY,
        };
        let mut w = initialize(c, 123).unwrap();
        let prompt = [4, 5, 6];
        let history = [2, 7];
        let target = 8;
        let t = c.table();
        let mut g = vec![0.; w.len()];
        loss_gradient(c, &w, &prompt, &history, target, &mut g).unwrap();
        for i in [
            7 * 8,
            4 * 8,
            3 * t + 4 * 8,
            t + 4 * 8,
            2 * t + 5 * 8,
            3 * t + 7 * 8,
            4 * t + 8 * 8,
            5 * t + 8,
            5 * t + CONTEXT * 8 + target,
        ] {
            let old = w[i];
            let eps = 0.002;
            w[i] = old + eps;
            let a = -libm::logf(probabilities(c, &w, &prompt, &history).unwrap()[target]);
            w[i] = old - eps;
            let b = -libm::logf(probabilities(c, &w, &prompt, &history).unwrap()[target]);
            w[i] = old;
            assert!(
                ((a - b) / (2. * eps) - g[i]).abs() < 0.002,
                "{i}: {} vs {}",
                (a - b) / (2. * eps),
                g[i]
            );
        }
    }
    #[test]
    fn trains_and_context_changes_distribution() {
        let c = LexConfig {
            vocab: 16,
            dim: 8,
            context: CONTEXT,
            history: HISTORY,
        };
        let mut w = initialize(c, 42).unwrap();
        let mut p = vec![0.; w.len()];
        let mut g = p.clone();
        let before = probabilities(c, &w, &[4, 5], &[2]).unwrap()[8];
        for _ in 0..50 {
            loss_gradient(c, &w, &[4, 5], &[2], 8, &mut g).unwrap();
            step(&mut w, &g, &mut p, 0.15).unwrap();
        }
        let after = probabilities(c, &w, &[4, 5], &[2]).unwrap()[8];
        assert!(after > before * 2.);
        assert_ne!(
            probabilities(c, &w, &[4, 5], &[2]).unwrap(),
            probabilities(c, &w, &[9, 5], &[2]).unwrap()
        );
        assert!(probabilities(c, &w, &[99], &[2]).is_err());
    }
}
