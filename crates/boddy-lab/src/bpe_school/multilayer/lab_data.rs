//! Versioned Python-authored curriculum; Rust owns tokenization and training.
use super::{curriculum, exam_rows, extra_rows, final_rows};
use crate::bpe_school::Row;
use std::collections::BTreeSet;
pub const NAME: &str = "python-lab-v1";
const TRAIN: &str = include_str!("../../../../../training/corpora/boddy-python-lab-v1.jsonl");
const HELD: &str = include_str!("../../../../../training/corpora/boddy-python-lab-held-v1.jsonl");
pub fn rows() -> Result<Vec<Row>, String> {
    let mut rows = curriculum(true)?;
    rows.extend(extra_rows(TRAIN)?);
    let known: BTreeSet<_> = rows.iter().map(|r| (&r.kind, &r.q)).collect();
    let held = held_rows()?;
    if held
        .iter()
        .chain(exam_rows().iter())
        .chain(final_rows().iter())
        .any(|r| known.contains(&(&r.kind, &r.q)))
    {
        return Err("Python lab exam contaminated".into());
    }
    Ok(rows)
}
pub fn held_rows() -> Result<Vec<Row>, String> {
    extra_rows(HELD)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn python_lab_preserves_legacy_and_disjoint_exam() {
        let old = curriculum(true).unwrap();
        let new = rows().unwrap();
        let hold = held_rows().unwrap();
        assert_eq!(old.len(), 959);
        assert_eq!(new.len(), 2707);
        assert_eq!(hold.len(), 260);
        for (a, b) in old.iter().zip(&new) {
            assert_eq!((&a.kind, &a.q, &a.a), (&b.kind, &b.q, &b.a));
        }
        assert_eq!(new.len() - old.len(), 1748);
    }
}
