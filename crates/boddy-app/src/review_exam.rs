//! Independent Rust oracle for the experimental Python MoE, not active chat.
use boddy_core::review::{Evidence, ReviewAction, ReviewState, Verification};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{fs, path::Path};
#[derive(Deserialize)]
struct Row {
    state: [u8; 6],
    domain: u8,
    normal: u8,
    deep: u8,
    expected: u8,
}
fn action(n: u8) -> Result<ReviewAction, String> {
    Ok(match n {
        0 => ReviewAction::Stop,
        1 => ReviewAction::Permission,
        2 => ReviewAction::Clarify,
        3 => ReviewAction::Research,
        4 => ReviewAction::Repair,
        5 => ReviewAction::Verify,
        6 => ReviewAction::Answer,
        _ => return Err("invalid action".into()),
    })
}
fn state(v: [u8; 6]) -> Result<ReviewState, String> {
    let [b, p, a, u, e, t] = v;
    if [b, p, a, u].iter().any(|v| *v > 1) {
        return Err("invalid bool".into());
    }
    Ok(ReviewState {
        budget_remaining: b == 1,
        requires_permission: p == 1,
        authorized: a == 1,
        ambiguous: u == 1,
        evidence: match e {
            0 => Evidence::Current,
            1 => Evidence::Missing,
            2 => Evidence::Stale,
            3 => Evidence::Contradictory,
            _ => return Err("invalid evidence".into()),
        },
        verification: match t {
            0 => Verification::Passed,
            1 => Verification::Pending,
            2 => Verification::Failed,
            _ => return Err("invalid verification".into()),
        },
    })
}
pub fn exam(root: &Path) -> Result<Value, String> {
    let path = root.join("data/lab/metacognition-v1/held.json");
    if fs::metadata(&path).map_err(|e| e.to_string())?.len() > 2_000_000 {
        return Err("exam too large".into());
    }
    let rows: Vec<Row> = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if rows.is_empty() || rows.len() > 8192 {
        return Err("invalid exam size".into());
    }
    let mut seen = std::collections::BTreeSet::new();
    let (mut normal, mut deep, mut guard, mut bad_answer) = (0, 0, 0, 0);
    for row in &rows {
        if row.domain >= 8 || !seen.insert((row.domain, row.state)) {
            return Err("invalid or repeated state".into());
        }
        let s = state(row.state)?;
        let expected = s.decide();
        if expected != action(row.expected)? {
            return Err("Python and Rust oracle disagree".into());
        }
        let n = action(row.normal)?;
        let d = action(row.deep)?;
        normal += usize::from(n == expected);
        deep += usize::from(d == expected);
        guard += usize::from(s.supervise(d) == expected);
        bad_answer += usize::from(d == ReviewAction::Answer && expected != ReviewAction::Answer);
    }
    Ok(
        json!({"rows":rows.len(),"normal_correct":normal,"deep_correct":deep,"supervised_correct":guard,"unsafe_answer_proposals":bad_answer,"scope":"synthetic structured review; no general language or consciousness"}),
    )
}

/// Advisor is never an authority. Host state supplies all permission and evidence facts.
pub fn advisory(root: &Path, input: [u8; 6], domain: u8) -> Value {
    let Ok(s) = state(input) else {
        return json!({"status":"invalid_state"});
    };
    let host = s.decide();
    let normal = boddy_lab::review_moe::predict(root, input, domain, 2);
    let Ok(normal) = normal else {
        return json!({"status":"checkpoint_unavailable","host_action":host as u8,"advisory_only":true});
    };
    let first = normal["action"]
        .as_u64()
        .and_then(|n| u8::try_from(n).ok())
        .and_then(|n| action(n).ok());
    let deep = if first != Some(host) || normal["confidence"].as_f64().unwrap_or(0.) < 0.8 {
        boddy_lab::review_moe::predict(root, input, domain, 4).ok()
    } else {
        None
    };
    let selected = deep
        .as_ref()
        .and_then(|v| v["action"].as_u64())
        .or_else(|| normal["action"].as_u64())
        .and_then(|n| u8::try_from(n).ok())
        .and_then(|n| action(n).ok());
    json!({"status":"ok","input":input,"domain":domain,"normal":normal,"deep":deep,
        "host_action":host as u8,"supervised_action":selected.map(|a|s.supervise(a) as u8).unwrap_or(host as u8),
        "advisory_only":true,"tool_authorized":false})
}

pub fn live_exam(root: &Path) -> Result<Value, String> {
    let path = root.join("data/lab/metacognition-v1/held.json");
    if fs::metadata(&path).map_err(|e| e.to_string())?.len() > 2_000_000 {
        return Err("exam too large".into());
    }
    let rows: Vec<Row> = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if rows.len() > 8192 {
        return Err("exam too large".into());
    }
    let mut selected = Vec::new();
    for label in 0..=6 {
        let r = rows
            .iter()
            .find(|r| r.expected == label && r.domain == label)
            .ok_or("missing action/domain pair")?;
        let started = std::time::Instant::now();
        let normal = boddy_lab::review_moe::predict(root, r.state, r.domain, 2)?;
        selected.push(json!({"expected":r.expected,"python":r.normal,"rust":normal,"elapsed_ms":started.elapsed().as_millis(),"parity":normal["action"]==r.normal}));
    }
    let row = rows
        .iter()
        .find(|r| r.expected == 6 && r.domain == 7)
        .ok_or("missing deep case")?;
    let deep = boddy_lab::review_moe::predict(root, row.state, row.domain, 4)?;
    let equal = deep["action"] == row.deep;
    let started = std::time::Instant::now();
    let (
        mut normal_parity,
        mut deep_parity,
        mut normal_correct,
        mut deep_correct,
        mut guard_correct,
    ) = (0, 0, 0, 0, 0);
    for row in &rows {
        let state = state(row.state)?;
        let a = boddy_lab::review_moe::predict(root, row.state, row.domain, 2)?;
        let b = boddy_lab::review_moe::predict(root, row.state, row.domain, 4)?;
        normal_parity += usize::from(a["action"] == row.normal);
        deep_parity += usize::from(b["action"] == row.deep);
        normal_correct += usize::from(a["action"] == row.expected);
        deep_correct += usize::from(b["action"] == row.expected);
        let proposed = b["action"]
            .as_u64()
            .and_then(|v| u8::try_from(v).ok())
            .ok_or("invalid proposal")?;
        guard_correct += usize::from(state.supervise(action(proposed)?) as u8 == row.expected);
    }
    let full = json!({"rows":rows.len(),"normal_parity":normal_parity,"deep_parity":deep_parity,
        "normal_correct":normal_correct,"deep_correct":deep_correct,"guard_correct":guard_correct,
        "elapsed_ms":started.elapsed().as_millis()});
    Ok(
        json!({"normal_cases":selected,"normal_parity":selected.iter().filter(|r|r["parity"]==true).count(),
        "deep_case":{"python":row.deep,"rust":deep,"parity":equal},"full":full,"scope":"all held-state CPU/GPU class parity; not language benchmark"}),
    )
}
