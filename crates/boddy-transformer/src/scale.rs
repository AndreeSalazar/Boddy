//! Non-allocating parameter and memory budget for a planned decoder-only Transformer.
//! This estimates architecture sizes; it does not instantiate or train these models.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub vocabulary: u64,
    pub dimension: u64,
    pub heads: u64,
    pub layers: u64,
    pub feed_forward: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    pub parameters: u64,
    pub fp32_weights_bytes: u64,
    pub fp16_weights_bytes: u64,
    pub q4_weights_lower_bound_bytes: u64,
    pub fp32_adagrad_bytes: u64,
    pub fp32_adam_bytes: u64,
}
impl Plan {
    pub fn budget(self) -> Result<Budget, &'static str> {
        let d = self.dimension;
        let f = self.feed_forward;
        if !(256..=262144).contains(&self.vocabulary)
            || !(16..=16384).contains(&d)
            || self.heads == 0
            || d % self.heads != 0
            || !(1..=128).contains(&self.layers)
            || f < d
            || f > 8 * d
        {
            return Err("Plan fuera de contrato");
        }
        // Tied embeddings, Q/K/V/O projections, 2 conventional FFN matrices,
        // 2 learned normalization scales per block, final normalization, no biases.
        let count = self.vocabulary * d + self.layers * (4 * d * d + 2 * d * f + 2 * d) + d;
        Ok(Budget {
            parameters: count,
            fp32_weights_bytes: 4 * count,
            fp16_weights_bytes: 2 * count,
            q4_weights_lower_bound_bytes: count.div_ceil(2),
            fp32_adagrad_bytes: 12 * count,
            fp32_adam_bytes: 16 * count,
        })
    }
}
pub const STAGES: [Plan; 4] = [
    Plan {
        vocabulary: 4096,
        dimension: 128,
        heads: 4,
        layers: 4,
        feed_forward: 512,
    },
    Plan {
        vocabulary: 8192,
        dimension: 384,
        heads: 6,
        layers: 6,
        feed_forward: 1536,
    },
    Plan {
        vocabulary: 16384,
        dimension: 768,
        heads: 12,
        layers: 12,
        feed_forward: 3072,
    },
    Plan {
        vocabulary: 32000,
        dimension: 2048,
        heads: 16,
        layers: 28,
        feed_forward: 8192,
    },
];
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn budgets_are_monotonic_and_last_does_not_fit_full_training_in_12gb() {
        let p = STAGES.map(|x| x.budget().unwrap());
        assert!(p.windows(2).all(|a| a[0].parameters < a[1].parameters));
        assert_eq!(p[3].parameters, 1_474_938_880);
        assert!(p[3].fp32_adagrad_bytes > 12 * 1024 * 1024 * 1024);
        assert!(Plan {
            heads: 13,
            ..STAGES[3]
        }
        .budget()
        .is_err());
    }
}
