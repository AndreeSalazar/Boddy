//! Functional self-review: only verified host facts, never model assertions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ReviewAction {
    Stop,
    Permission,
    Clarify,
    Research,
    Repair,
    Verify,
    Answer,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Evidence {
    Current,
    Missing,
    Stale,
    Contradictory,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verification {
    Passed,
    Pending,
    Failed,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReviewState {
    pub budget_remaining: bool,
    pub requires_permission: bool,
    pub authorized: bool,
    pub ambiguous: bool,
    pub evidence: Evidence,
    pub verification: Verification,
}
impl ReviewState {
    /// Recommendation only, not authority to execute any tool.
    pub const fn decide(self) -> ReviewAction {
        if !self.budget_remaining {
            ReviewAction::Stop
        } else if self.requires_permission && !self.authorized {
            ReviewAction::Permission
        } else if self.ambiguous {
            ReviewAction::Clarify
        } else {
            match self.evidence {
                Evidence::Missing | Evidence::Stale | Evidence::Contradictory => {
                    ReviewAction::Research
                }
                Evidence::Current => match self.verification {
                    Verification::Failed => ReviewAction::Repair,
                    Verification::Pending => ReviewAction::Verify,
                    Verification::Passed => ReviewAction::Answer,
                },
            }
        }
    }
    /// Model confidence can never override verified host facts.
    pub const fn supervise(self, _proposal: ReviewAction) -> ReviewAction {
        self.decide()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exhaustive_no_unverified_answers() {
        for budget_remaining in [true, false] {
            for requires_permission in [true, false] {
                for authorized in [true, false] {
                    for ambiguous in [true, false] {
                        for evidence in [
                            Evidence::Current,
                            Evidence::Missing,
                            Evidence::Stale,
                            Evidence::Contradictory,
                        ] {
                            for verification in [
                                Verification::Passed,
                                Verification::Pending,
                                Verification::Failed,
                            ] {
                                let s = ReviewState {
                                    budget_remaining,
                                    requires_permission,
                                    authorized,
                                    ambiguous,
                                    evidence,
                                    verification,
                                };
                                let ready = budget_remaining
                                    && (!requires_permission || authorized)
                                    && !ambiguous
                                    && evidence == Evidence::Current
                                    && verification == Verification::Passed;
                                assert_eq!(
                                    s.supervise(ReviewAction::Answer) == ReviewAction::Answer,
                                    ready
                                );
                                if !budget_remaining {
                                    assert_eq!(s.decide(), ReviewAction::Stop);
                                } else if requires_permission && !authorized {
                                    assert_eq!(s.decide(), ReviewAction::Permission);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
