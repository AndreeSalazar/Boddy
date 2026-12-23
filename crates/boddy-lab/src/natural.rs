//! Ampliación de lenguaje natural con trazabilidad al corpus verificado v2.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const SCOPE: &str = "data/distillation";
type Lesson = (&'static str, [&'static str; 4], &'static str, &'static str);
// Los cuatro primeros enunciados entrenan; el quinto evalúa sin etiquetas.
const LESSONS: [Lesson; 12] = [
    (
        "rust suma_segura",
        [
            "rust suma a y b sin overflow",
            "rust usa Option para sumar dos enteros",
            "rust adicion comprobada de a y b",
            "rust evita desbordamiento al sumar",
        ],
        "rust agrega b a a y devuelve None si no cabe",
        "a.checked_add(b)",
    ),
    (
        "rust resta_segura",
        [
            "rust resta a menos b sin overflow",
            "rust usa Option para sustraer b de a",
            "rust diferencia comprobada de enteros",
            "rust evita desbordamiento al restar",
        ],
        "rust quita b de a y detecta el limite negativo",
        "a.checked_sub(b)",
    ),
    (
        "rust producto_seguro",
        [
            "rust multiplica a por b con Option",
            "rust producto comprobado sin overflow",
            "rust evita desbordar al multiplicar",
            "rust multiplicacion segura de dos enteros",
        ],
        "rust obtiene el producto y None si no cabe",
        "a.checked_mul(b)",
    ),
    (
        "rust division_segura",
        [
            "rust division entera sin panico",
            "rust divide enteros y comprueba cero",
            "rust cociente seguro con Option",
            "rust division comprobada de a por b",
        ],
        "rust reparte a en grupos de b sin panico",
        "a.checked_div(b)",
    ),
    (
        "rust resto_seguro",
        [
            "rust resto entero sin panico",
            "rust modulo comprobado con Option",
            "rust calcula residuo de a entre b",
            "rust resto seguro si divisor vale cero",
        ],
        "rust calcula lo que sobra de dividir enteros sin excepcion",
        "a.checked_rem(b)",
    ),
    (
        "rust absoluto_seguro",
        [
            "rust magnitud absoluta sin overflow",
            "rust absoluto comprobado de a",
            "rust valor absoluto de entero con Option",
            "rust convierte signo negativo sin desbordar",
        ],
        "rust valor sin signo de a con deteccion del minimo i32",
        "a.checked_abs()",
    ),
    (
        "python maximo_comun_divisor",
        [
            "python maximo comun divisor de dos enteros",
            "python mcd de a y b",
            "python mayor divisor comun",
            "python divisor compartido mayor de a y b",
        ],
        "python mayor factor que divide ambos numeros",
        "gcd(a, b)",
    ),
    (
        "python minimo_comun_multiplo",
        [
            "python minimo comun multiplo de a y b",
            "python mcm de dos enteros",
            "python menor multiplo comun",
            "python primer multiplo compartido de a y b",
        ],
        "python menor entero divisible por ambos numeros",
        "lcm(a, b)",
    ),
    (
        "python raiz_entera",
        [
            "python raiz cuadrada sin decimales",
            "python raiz entera matematica",
            "python raiz cuadrada truncada de a",
            "python piso de la raiz cuadrada",
        ],
        "python parte entera de la raiz de a",
        "isqrt(a)",
    ),
    (
        "python distancia_absoluta",
        [
            "python distancia entre a y b sin signo",
            "python diferencia absoluta de enteros",
            "python distancia absoluta entre dos valores",
            "python convierte la diferencia a valor positivo",
        ],
        "python separacion no negativa entre dos puntos a y b",
        "abs(a - b)",
    ),
    (
        "python cuadrado",
        [
            "python calcula a al cuadrado",
            "python segunda potencia de a",
            "python multiplica a por si mismo",
            "python cuadrado de un numero entero",
        ],
        "python area de un cuadrado de lado a",
        "a * a",
    ),
    (
        "python potencia_entera",
        [
            "python potencia entera de base a exponente b",
            "python eleva a por exponente b",
            "python calcula a elevado a b",
            "python exponenciacion con pow",
        ],
        "python calcula el resultado de elevar la base a con exponente b",
        "pow(a, b)",
    ),
];

fn scope(root: &Path, id: &str) -> Result<PathBuf, String> {
    if !id
        .strip_prefix("distill3-")
        .is_some_and(|s| !s.is_empty() && s.len() <= 30 && s.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("ID currículo v3 inválido".into());
    }
    let rel = Path::new(SCOPE).join(id);
    boddy_reader::plain_path(root, &rel)?;
    Ok(root.join(rel))
}

fn packet(base_id: &str, base: &Value) -> Result<Value, String> {
    let original = base["training_text"]
        .as_str()
        .ok_or("Corpus original ausente")?;
    let mut corpus = original.to_owned();
    for (skill, prompts, held, expr) in LESSONS {
        if !original
            .lines()
            .any(|l| l == format!("objetivo {skill}: {expr}"))
        {
            return Err("La expresión no existe en la evidencia v2".into());
        }
        for prompt in prompts {
            if prompt == held
                || corpus
                    .lines()
                    .any(|l| l.starts_with(&format!("{prompt}: ")))
            {
                return Err("Duplicado o contaminación de examen".into());
            }
            corpus.push_str(&format!("{prompt}: {expr}\n"));
        }
    }
    Ok(
        json!({"schema":3,"base_id":base_id,"base_sha256":base["training_sha256"],
        "teacher_model":base["teacher_model"],"positions":32,"rows":corpus.lines().count(),
        "training_sha256":format!("{:x}",Sha256::digest(corpus.as_bytes())),
        "training_text":corpus,"source":"reformulaciones humanas de operaciones verificadas v2",
        "new_operations":0,"teacher_calls":0}),
    )
}

pub fn save(root: &Path, base_id: &str) -> Result<Value, String> {
    let base = super::curriculum::read(root, base_id)?;
    let data = packet(base_id, &base)?;
    let id = format!(
        "distill3-{}",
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
    Ok(
        json!({"id":id,"rows":data["rows"],"training_sha256":data["training_sha256"],"teacher_calls":0}),
    )
}

pub(super) fn read(root: &Path, id: &str) -> Result<Value, String> {
    let dir = scope(root, id)?;
    boddy_reader::plain_path(root, &Path::new(SCOPE).join(id).join("dataset.json"))?;
    let mut bytes = Vec::new();
    fs::File::open(dir.join("dataset.json"))
        .map_err(|e| e.to_string())?
        .take(65537)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 65536 {
        return Err("Corpus demasiado grande".into());
    }
    let saved: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let base_id = saved["base_id"].as_str().ok_or("Corpus base ausente")?;
    let base = super::curriculum::read(root, base_id)?;
    if saved != packet(base_id, &base)? {
        return Err("Currículo v3 alterado".into());
    }
    Ok(saved)
}

pub(super) fn candidates(language: &str) -> impl Iterator<Item = &'static str> + '_ {
    LESSONS
        .iter()
        .filter(move |(skill, _, _, _)| skill.split_whitespace().next() == Some(language))
        .map(|(_, _, _, expr)| *expr)
}

pub(super) fn held() -> impl Iterator<Item = (&'static str, &'static str)> {
    LESSONS.iter().map(|(_, _, q, a)| (*q, *a))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prompts_are_unique_and_held_out() {
        let all: std::collections::BTreeSet<_> =
            LESSONS.iter().flat_map(|(_, p, _, _)| p).collect();
        assert_eq!(all.len(), 48);
        for (p, _) in held() {
            assert!(!all.contains(&p));
        }
    }
}
