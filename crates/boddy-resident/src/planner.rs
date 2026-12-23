//! Estado de aprendizaje persistente y selección de una sola acción por ciclo.
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Memory {
    pub attempted_missing: bool,
    pub attempted_revision: Option<u64>,
    pub verified_revision: Option<u64>,
    pub web_retry_at: u64,
    pub web_refresh_at: u64,
    pub web_cursor: usize,
    #[serde(default)]
    pub attempted_corpora: Vec<String>,
    #[serde(default)]
    pub correction_round: usize,
    #[serde(default)]
    pub pc_project: usize,
    #[serde(default)]
    pub pc_after: [usize; 3],
    #[serde(default)]
    pub pc_review_at: [u64; 3],
}
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Learn,
    Transfer(u64),
    Review,
    Idle,
}

pub fn choose(plan: &Value, m: &Memory) -> Result<Action, String> {
    match plan["next"].as_str() {
        Some("learn") if !m.attempted_missing => Ok(Action::Learn),
        Some("learn") => Ok(Action::Idle),
        Some("transfer") => {
            let revision = plan["revision"]
                .as_u64()
                .filter(|r| *r > 0)
                .ok_or("Revisión inválida")?;
            if m.verified_revision == Some(revision) || m.attempted_revision == Some(revision) {
                Ok(Action::Idle)
            } else {
                Ok(Action::Transfer(revision))
            }
        }
        Some("review") => Ok(Action::Review),
        _ => Err("Plan de escuela inválido".into()),
    }
}
pub fn record_attempt(memory: &mut Memory, action: &Action) {
    match action {
        Action::Learn => memory.attempted_missing = true,
        Action::Transfer(r) => memory.attempted_revision = Some(*r),
        _ => {}
    }
}
pub fn verified(result: &Value) -> Option<u64> {
    if result["state"] != "Completed" {
        return None;
    }
    let exam = result["steps"].as_array()?.last()?.get("result")?;
    if exam["state"] != "Completed"
        || exam["strict"]["with_reuse"]["exam_passed"] != 8
        || exam["wrapping_control"]["with_contract"]["exam_passed"] != 5
    {
        return None;
    }
    exam["rule_origin"]["revision"].as_u64().filter(|r| *r > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn refuses_relearning_same_revision_and_uncertain_evidence() {
        let mut m = Memory::default();
        assert_eq!(choose(&json!({"next":"learn"}), &m).unwrap(), Action::Learn);
        record_attempt(&mut m, &Action::Learn);
        assert_eq!(choose(&json!({"next":"learn"}), &m).unwrap(), Action::Idle);
        assert_eq!(
            choose(&json!({"next":"transfer","revision":2}), &m).unwrap(),
            Action::Transfer(2)
        );
        record_attempt(&mut m, &Action::Transfer(2));
        assert_eq!(
            choose(&json!({"next":"transfer","revision":2}), &m).unwrap(),
            Action::Idle
        );
        m.verified_revision = Some(2);
        assert_eq!(
            choose(&json!({"next":"transfer","revision":3}), &m).unwrap(),
            Action::Transfer(3)
        );
        assert_eq!(
            choose(&json!({"next":"review"}), &m).unwrap(),
            Action::Review
        );
        assert!(choose(&json!({"next":"transfer","revision":0}), &m).is_err());
    }
    #[test]
    fn incomplete_results_do_not_become_mastery() {
        assert_eq!(verified(&json!({"state":"Completed","steps":[]})), None);
        assert_eq!(verified(&json!({"state":"Stopped"})), None);
        assert_eq!(
            verified(
                &json!({"state":"Completed","steps":[{"result":{"state":"Completed","strict":{"with_reuse":{"exam_passed":8}},"wrapping_control":{"with_contract":{"exam_passed":5}},"rule_origin":{"revision":2}}}]})
            ),
            Some(2)
        );
    }
}
