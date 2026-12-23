//! Autoexamen de desarrollo: los fallos reciben la solución previamente verificada.
//! Los exámenes finales de natural.rs nunca entran en el corpus.
use super::position_student::{load, select_expression};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const SCOPE: &str = "data/distillation";
pub const ROUNDS: usize = 3;
const PROBES: [[(&str, &str); 8]; ROUNDS] = [
    [
        (
            "rust adiciona ambos operandos y devuelve Option si cabe",
            "a.checked_add(b)",
        ),
        (
            "rust sustrae el segundo entero con verificacion de limites",
            "a.checked_sub(b)",
        ),
        (
            "rust cociente entero con divisor nulo controlado",
            "a.checked_div(b)",
        ),
        (
            "rust residuo modulo seguro de dos operandos",
            "a.checked_rem(b)",
        ),
        (
            "rust magnitud positiva con comprobacion de i32 minimo",
            "a.checked_abs()",
        ),
        ("python calcula el divisor comun mas grande", "gcd(a, b)"),
        ("python calcula el multiplo comun mas pequeno", "lcm(a, b)"),
        (
            "python diferencia en magnitud sin importar orden",
            "abs(a - b)",
        ),
    ],
    [
        (
            "rust suma comprobada con detectado desbordamiento",
            "a.checked_add(b)",
        ),
        (
            "rust diferencia a menos b que retorna None si falla",
            "a.checked_sub(b)",
        ),
        (
            "rust producto de enteros comprobando el rango",
            "a.checked_mul(b)",
        ),
        (
            "rust convierte division invalida en None",
            "a.checked_div(b)",
        ),
        (
            "rust residuo sin riesgo de division por cero",
            "a.checked_rem(b)",
        ),
        ("python obtiene el mayor divisor de los dos", "gcd(a, b)"),
        ("python raiz exacta redondeada hacia abajo", "isqrt(a)"),
        ("python potencia con base y exponente enteros", "pow(a, b)"),
    ],
    [
        (
            "rust comprueba si agregar dos i32 es representable",
            "a.checked_add(b)",
        ),
        (
            "rust subtractor seguro de enteros con Option",
            "a.checked_sub(b)",
        ),
        (
            "rust opera multiplicacion con resultado opcional",
            "a.checked_mul(b)",
        ),
        (
            "rust valor absoluto del signed i32 con error None",
            "a.checked_abs()",
        ),
        (
            "python menor multiplo de ambos enteros positivos",
            "lcm(a, b)",
        ),
        ("python calcula magnitud de la resta de a y b", "abs(a - b)"),
        ("python a elevado a dos usando multiplicacion", "a * a"),
        ("python exponente b aplicado al entero a", "pow(a, b)"),
    ],
];

fn scope(root: &Path, id: &str) -> Result<PathBuf, String> {
    if !id
        .strip_prefix("distill4-")
        .is_some_and(|s| !s.is_empty() && s.len() <= 30 && s.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("ID autocorrección inválido".into());
    }
    let rel = Path::new(SCOPE).join(id);
    boddy_reader::plain_path(root, &rel)?;
    Ok(root.join(rel))
}
fn packet(
    base_id: &str,
    base: &Value,
    student_id: &str,
    weights: &[f32],
    round: usize,
) -> Result<Option<Value>, String> {
    let probes = PROBES
        .get(round.checked_sub(1).ok_or("Ronda inválida")?)
        .ok_or("Ronda inválida")?;
    let mut corpus = base["training_text"]
        .as_str()
        .ok_or("Corpus ausente")?
        .to_owned();
    let mut checked = Vec::new();
    let mut corrected = 0;
    for &(prompt, expected) in probes {
        let row = format!("{prompt}: {expected}");
        if super::natural::held().any(|(q, _)| q == prompt)
            || corpus
                .lines()
                .any(|l| l.starts_with(&format!("{prompt}: ")))
        {
            return Err("Pregunta de autocorrección contaminada".into());
        }
        let lang = prompt.split_whitespace().next().ok_or("Idioma ausente")?;
        if !super::natural::candidates(lang).any(|e| e == expected)
            || !corpus.lines().any(|l| {
                l.split_once(": ")
                    .is_some_and(|(_, answer)| answer == expected)
            })
        {
            return Err("Corrección sin evidencia validada".into());
        }
        let candidate = select_expression(weights, prompt)?["candidate"].clone();
        let passed = candidate == expected;
        checked.push(
            json!({"prompt":prompt,"selected":candidate,"expected":expected,"passed":passed}),
        );
        if !passed {
            corpus.push_str(&row);
            corpus.push('\n');
            corrected += 1;
        }
    }
    if corrected == 0 {
        return Ok(None);
    }
    if corpus.lines().count() > 144 {
        return Err("Límite de autocorrecciones alcanzado".into());
    }
    Ok(Some(
        json!({"schema":4,"base_id":base_id,"base_sha256":base["training_sha256"],"teacher_model":base["teacher_model"],
        "student_id":student_id,"round":round,"positions":32,"rows":corpus.lines().count(),
        "training_text":corpus,"training_sha256":format!("{:x}",Sha256::digest(corpus.as_bytes())),
        "corrected":corrected,"development":checked,"teacher_calls":0}),
    ))
}

fn base(root: &Path, id: &str, depth: usize) -> Result<Value, String> {
    if id.starts_with("distill3-") {
        super::natural::read(root, id)
    } else if id.starts_with("distill4-") && depth < ROUNDS {
        read_depth(root, id, depth + 1)
    } else {
        Err("Cadena de autocorrección inválida".into())
    }
}

fn read_depth(root: &Path, id: &str, depth: usize) -> Result<Value, String> {
    let dir = scope(root, id)?;
    boddy_reader::plain_path(root, &Path::new(SCOPE).join(id).join("dataset.json"))?;
    let mut bytes = Vec::new();
    fs::File::open(dir.join("dataset.json"))
        .map_err(|e| e.to_string())?
        .take(65537)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 65536 {
        return Err("Corpus excesivo".into());
    }
    let saved: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let base_id = saved["base_id"].as_str().ok_or("Corpus padre ausente")?;
    let parent = base(root, base_id, depth)?;
    let round = saved["round"]
        .as_u64()
        .filter(|&r| r >= 1 && r <= ROUNDS as u64)
        .ok_or("Ronda inválida")? as usize;
    if parent["round"].as_u64().unwrap_or(0) >= round as u64 {
        return Err("Rondas fuera de orden".into());
    }
    let student = saved["student_id"].as_str().ok_or("Alumno ausente")?;
    let (m, w) = load(root, student)?;
    if m["dataset"] != base_id || m["training_sha256"] != parent["training_sha256"] {
        return Err("Alumno no corresponde al corpus".into());
    }
    if packet(base_id, &parent, student, &w, round)?.as_ref() != Some(&saved) {
        return Err("Autocorrección alterada".into());
    }
    Ok(saved)
}
pub(super) fn read(root: &Path, id: &str) -> Result<Value, String> {
    read_depth(root, id, 0)
}

pub fn prepare(root: &Path, round: usize) -> Result<Option<Value>, String> {
    if !(1..=ROUNDS).contains(&round) {
        return Err("Ronda inválida".into());
    }
    boddy_reader::plain_path(root, Path::new(SCOPE))?;
    let entries = match fs::read_dir(root.join(SCOPE)) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let mut ids = Vec::new();
    for (i, e) in entries.enumerate() {
        if i >= 256 {
            return Err("Inventario excedido".into());
        }
        let e = e.map_err(|e| e.to_string())?;
        if e.file_type().map_err(|e| e.to_string())?.is_dir()
            && e.file_name().to_string_lossy().starts_with("pos-")
        {
            ids.push(e.file_name().to_string_lossy().into_owned());
        }
    }
    ids.sort_by(|a, b| b.cmp(a));
    for student in ids {
        let Ok((m, w)) = load(root, &student) else {
            continue;
        };
        let Some(dataset) = m["dataset"].as_str() else {
            continue;
        };
        if !dataset.starts_with("distill3-") && !dataset.starts_with("distill4-") {
            continue;
        }
        let parent = base(root, dataset, 0)?;
        if parent["round"].as_u64().unwrap_or(0) >= round as u64
            || m["training_sha256"] != parent["training_sha256"]
        {
            continue;
        }
        let Some(data) = packet(dataset, &parent, &student, &w, round)? else {
            return Ok(Some(
                json!({"round":round,"corrected":0,"student":student,"new_corpus":false}),
            ));
        };
        let id = format!(
            "distill4-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|e| e.to_string())?
                .as_nanos()
        );
        let dir = scope(root, &id)?;
        fs::create_dir(&dir).map_err(|e| e.to_string())?;
        super::write_new(
            &dir.join("dataset.json"),
            &serde_json::to_vec_pretty(&data).map_err(|e| e.to_string())?,
        )?;
        return Ok(Some(
            json!({"round":round,"id":id,"corrected":data["corrected"],"rows":data["rows"],"student":student,"training_sha256":data["training_sha256"],"new_corpus":true,"development":data["development"]}),
        ));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn development_is_disjoint_from_final_and_corrections_are_known() {
        let mut seen = std::collections::BTreeSet::new();
        for batch in PROBES {
            for (q, a) in batch {
                assert!(seen.insert(q));
                assert!(!super::super::natural::held().any(|(held, _)| held == q));
                assert!(
                    super::super::natural::candidates(q.split_whitespace().next().unwrap())
                        .any(|e| e == a)
                );
            }
        }
    }
}
