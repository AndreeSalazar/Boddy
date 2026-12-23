//! Binary interface for the resident CUDA sparse expert block.
use std::path::Path;
const MAGIC: u32 = 0x42444d31;
const VERSION: u32 = 1;
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub dim: usize,
    pub hidden: usize,
    pub experts: usize,
    pub top: usize,
    pub tokens: usize,
}
impl Shape {
    pub fn count(self) -> Result<usize, String> {
        if !(2..=1024).contains(&self.dim)
            || !(2..=4096).contains(&self.hidden)
            || !(2..=32).contains(&self.experts)
            || !(2..=self.experts).contains(&self.top)
            || !(1..=1024).contains(&self.tokens)
        {
            return Err("Invalid MoE shape".into());
        }
        let n = self.experts * self.dim * (1 + 2 * self.hidden);
        if n > 32_000_000 {
            return Err("MoE parameter budget".into());
        }
        Ok(n)
    }
}
#[derive(Clone, Copy)]
pub struct Options {
    pub steps: usize,
    pub rate: f32,
    pub alpha: f32,
}
pub struct Output {
    pub initial: Vec<f32>,
    pub output: Vec<f32>,
    pub dx: Vec<f32>,
    pub weights: Vec<f32>,
    pub gradient: Vec<f32>,
    pub ids: Vec<usize>,
    pub gates: Vec<f32>,
    pub counts: Vec<usize>,
    pub sm: (u32, u32),
    pub allocated_kib: u32,
    pub gpu_ms: f32,
    pub elapsed_ms: u128,
}
fn encode(
    c: Shape,
    w: &[f32],
    x: &[f32],
    target: &[f32],
    opts: Options,
) -> Result<Vec<u8>, String> {
    let p = c.count()?;
    let n = c.dim * c.tokens;
    if w.len() != p
        || x.len() != n
        || target.len() != n
        || w.iter().chain(x).chain(target).any(|v| !v.is_finite())
        || opts.steps > 5000
        || !(0.0..=0.5).contains(&opts.rate)
        || !(0.0..=1.).contains(&opts.alpha)
        || (opts.steps == 0 && opts.rate != 0.)
    {
        return Err("Invalid MoE contract".into());
    }
    let mut b = Vec::with_capacity(40 + 4 * (p + 2 * n));
    for i in [
        MAGIC,
        VERSION,
        c.dim as u32,
        c.hidden as u32,
        c.experts as u32,
        c.top as u32,
        c.tokens as u32,
        opts.steps as u32,
        opts.rate.to_bits(),
        opts.alpha.to_bits(),
    ] {
        b.extend_from_slice(&i.to_le_bytes());
    }
    for f in w.iter().chain(x).chain(target) {
        b.extend_from_slice(&f.to_le_bytes());
    }
    Ok(b)
}
fn bound(c: Shape) -> Result<usize, String> {
    Ok(4 * (8 + 3 * c.dim * c.tokens + 2 * c.count()? + 2 * c.tokens * c.top + c.experts))
}
fn decode(c: Shape, steps: usize, b: &[u8], elapsed_ms: u128) -> Result<Output, String> {
    if b.len() != bound(c)? {
        return Err("Invalid MoE output length".into());
    }
    let u = |i: usize| u32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap());
    let gpu_ms = f32::from_bits(u(7));
    if u(0) != MAGIC
        || u(1) != VERSION
        || u(2) < 5
        || u(2) > 20
        || u(3) > 9
        || u(4) == 0
        || u(5) as usize != c.count()?
        || u(6) as usize != steps
        || !gpu_ms.is_finite()
        || gpu_ms < 0.
    {
        return Err("Invalid MoE output header".into());
    }
    let mut at = 8usize;
    let mut floats = |count| -> Result<Vec<f32>, String> {
        let v: Vec<_> = (at..at + count).map(|i| f32::from_bits(u(i))).collect();
        at += count;
        if v.iter().any(|v| !v.is_finite()) {
            return Err("Nonfinite MoE result".into());
        }
        Ok(v)
    };
    let n = c.dim * c.tokens;
    let p = c.count()?;
    let slots = c.tokens * c.top;
    let initial = floats(n)?;
    let output = floats(n)?;
    let dx = floats(n)?;
    let weights = floats(p)?;
    let gradient = floats(p)?;
    let ids: Vec<_> = (at..at + slots).map(|i| u(i) as usize).collect();
    at += slots;
    let gates: Vec<_> = (at..at + slots).map(|i| f32::from_bits(u(i))).collect();
    at += slots;
    let counts: Vec<_> = (at..at + c.experts).map(|i| u(i) as usize).collect();
    let mut actual = vec![0; c.experts];
    for (row, gate) in ids.chunks_exact(c.top).zip(gates.chunks_exact(c.top)) {
        if gate.iter().any(|g| !g.is_finite() || *g < 0.)
            || (gate.iter().sum::<f32>() - 1.).abs() > 0.0001
        {
            return Err("Invalid MoE gates".into());
        }
        for (i, &id) in row.iter().enumerate() {
            if id >= c.experts || row[..i].contains(&id) {
                return Err("Invalid MoE expert IDs".into());
            }
            actual[id] += 1;
        }
    }
    if actual != counts {
        return Err("Invalid MoE counts".into());
    }
    Ok(Output {
        initial,
        output,
        dx,
        weights,
        gradient,
        ids,
        gates,
        counts,
        sm: (u(2), u(3)),
        allocated_kib: u(4),
        gpu_ms,
        elapsed_ms,
    })
}
/// When steps=0, target contains external output gradients; otherwise it
/// contains regression targets for resident batched SGD.
pub fn run(
    root: &Path,
    c: Shape,
    w: &[f32],
    x: &[f32],
    target: &[f32],
    opts: Options,
) -> Result<Output, String> {
    let input = encode(c, w, x, target, opts)?;
    let (result, elapsed) = super::multilayer::invoke_backend(
        root,
        input,
        bound(c)?,
        "boddy-cuda-moe.exe",
        "moe-toolkit.txt",
    )?;
    decode(c, opts.steps, &result, elapsed)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_invalid_wire_contract() {
        let c = Shape {
            dim: 4,
            hidden: 6,
            experts: 4,
            top: 2,
            tokens: 1,
        };
        let opts = Options {
            steps: 0,
            rate: 0.,
            alpha: 0.02,
        };
        assert!(encode(c, &[], &[0.; 4], &[0.; 4], opts).is_err());
        let w = vec![0.; c.count().unwrap()];
        assert!(encode(c, &w, &[f32::NAN; 4], &[0.; 4], opts).is_err());
        assert!(decode(c, 0, &[], 0).is_err());
        assert_eq!(
            encode(c, &w, &[0.; 4], &[0.; 4], opts).unwrap().len(),
            40 + 4 * (w.len() + 8)
        );
    }
}
