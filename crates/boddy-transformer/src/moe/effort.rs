//! Explicit effort budget, not an intelligence score or learned halting policy.
//! Shared attention counts stay constant; only expert activation changes.
use super::{decoder_budget, Config, DecoderBudget};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effort {
    Normal,
    Deep,
    Ultra,
}
impl Effort {
    pub fn top(self, experts: usize) -> Result<usize, &'static str> {
        if !(8..=32).contains(&experts) {
            return Err("SUPER MoE requires 8..=32 experts");
        }
        Ok(match self {
            Self::Normal => 2,
            Self::Deep => 4,
            Self::Ultra => 8,
        })
    }
    pub fn budget(
        self,
        c: Config,
        vocab: usize,
        context: usize,
        layers: usize,
    ) -> Result<DecoderBudget, &'static str> {
        decoder_budget(
            Config {
                top: self.top(c.experts)?,
                ..c
            },
            vocab,
            context,
            layers,
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn effort_changes_active_not_total() {
        let c = Config {
            dim: 1024,
            hidden: 3584,
            experts: 8,
            top: 2,
        };
        let b = |m: Effort| m.budget(c, 2131, 96, 24).unwrap();
        let normal = b(Effort::Normal);
        let deep = b(Effort::Deep);
        let ultra = b(Effort::Ultra);
        assert_eq!(normal.total, deep.total);
        assert_eq!(deep.total, ultra.total);
        assert!(normal.active_per_token_upper_bound < deep.active_per_token_upper_bound);
        assert!(deep.active_per_token_upper_bound < ultra.active_per_token_upper_bound);
        assert_eq!(ultra.active_per_token_upper_bound, ultra.total);
        assert!(Effort::Ultra.top(4).is_err());
    }
}
