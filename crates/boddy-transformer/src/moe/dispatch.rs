//! Stable token-to-expert dispatch plan for grouped GEMM.
//! This is a CPU oracle; GPU dispatch must match it before activation.
use super::Config;
use alloc::{vec, vec::Vec};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub token: usize,
    pub gate: f32,
}
#[derive(Debug)]
pub struct Dispatch {
    pub offsets: Vec<usize>,
    pub slots: Vec<Slot>,
    pub tokens: usize,
}
impl Dispatch {
    /// Input layout: token-major top-k expert IDs and gates.
    pub fn new(
        c: Config,
        tokens: usize,
        ids: &[usize],
        gates: &[f32],
    ) -> Result<Self, &'static str> {
        c.validate()?;
        if !(1..=16384).contains(&tokens) || ids.len() != tokens * c.top || gates.len() != ids.len()
        {
            return Err("Invalid dispatch shape");
        }
        let mut offsets = vec![0; c.experts + 1];
        for (route, weights) in ids.chunks_exact(c.top).zip(gates.chunks_exact(c.top)) {
            if route.iter().any(|&i| i >= c.experts)
                || weights.iter().any(|v| !v.is_finite() || *v < 0.)
                || (weights.iter().sum::<f32>() - 1.).abs() > 0.0001
            {
                return Err("Invalid dispatch route");
            }
            for (j, &id) in route.iter().enumerate() {
                if route[..j].contains(&id) {
                    return Err("Duplicate expert");
                }
                offsets[id + 1] += 1;
            }
        }
        for i in 1..offsets.len() {
            offsets[i] += offsets[i - 1];
        }
        let mut cursor = offsets[..c.experts].to_vec();
        let mut slots = vec![Slot { token: 0, gate: 0. }; ids.len()];
        for (i, (&id, &gate)) in ids.iter().zip(gates).enumerate() {
            slots[cursor[id]] = Slot {
                token: i / c.top,
                gate,
            };
            cursor[id] += 1;
        }
        Ok(Self {
            offsets,
            slots,
            tokens,
        })
    }
    pub fn load(&self) -> Vec<usize> {
        self.offsets.windows(2).map(|p| p[1] - p[0]).collect()
    }
    pub fn gather(&self, dim: usize, input: &[f32]) -> Result<Vec<f32>, &'static str> {
        if !(1..=1024).contains(&dim) || input.len() != self.tokens * dim {
            return Err("Invalid gather shape");
        }
        let mut out = Vec::with_capacity(self.slots.len() * dim);
        for slot in &self.slots {
            out.extend_from_slice(&input[slot.token * dim..(slot.token + 1) * dim]);
        }
        Ok(out)
    }
    /// Reduce packed expert outputs to token order using the learned gates.
    pub fn combine(&self, dim: usize, output: &[f32]) -> Result<Vec<f32>, &'static str> {
        if !(1..=1024).contains(&dim) || output.len() != self.slots.len() * dim {
            return Err("Invalid combine shape");
        }
        let mut out = vec![0.; self.tokens * dim];
        for (slot, row) in self.slots.iter().zip(output.chunks_exact(dim)) {
            for (dst, value) in out[slot.token * dim..(slot.token + 1) * dim]
                .iter_mut()
                .zip(row)
            {
                *dst += slot.gate * value;
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const C: Config = Config {
        dim: 2,
        hidden: 4,
        experts: 4,
        top: 2,
    };
    #[test]
    fn dispatch_preserves_token_order_and_combines_selected_experts() {
        let plan = Dispatch::new(
            C,
            3,
            &[2, 0, 1, 2, 3, 0],
            &[0.75, 0.25, 0.5, 0.5, 0.25, 0.75],
        )
        .unwrap();
        assert_eq!(plan.load(), [2, 1, 2, 1]);
        assert_eq!(
            plan.slots.iter().map(|s| s.token).collect::<Vec<_>>(),
            [0, 2, 1, 0, 1, 2]
        );
        let input = [1., 2., 3., 4., 5., 6.];
        let mut packed = plan.gather(2, &input).unwrap();
        for (id, r) in plan.offsets.windows(2).enumerate() {
            for v in &mut packed[r[0] * 2..r[1] * 2] {
                *v *= id as f32 + 1.;
            }
        }
        let result = plan.combine(2, &packed).unwrap();
        assert_eq!(result, [2.5, 5., 7.5, 10., 8.75, 10.5]);
        assert!(Dispatch::new(C, 1, &[0, 0], &[0.5, 0.5]).is_err());
        assert!(Dispatch::new(C, 1, &[0, 1], &[0.5, 0.9]).is_err());
    }
}
