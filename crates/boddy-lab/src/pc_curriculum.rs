//! Banco cerrado de intenciones de escritorio. Los pesos proponen, el host decide.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const SCOPE: &str = "data/distillation";
type Lesson = (&'static str, [&'static str; 4], &'static str);
const LESSONS: [Lesson; 6] = [
    (
        "resident_status",
        [
            "pc estado del aprendizaje",
            "pc dime si resident sigue activo",
            "pc revisa el estado de boddy",
            "pc consulta progreso de estudio",
        ],
        "pc esta boddy estudiando ahora",
    ),
    (
        "resources",
        [
            "pc consulta uso de gpu",
            "pc muestra consumo de vram",
            "pc mide recursos graficos",
            "pc memoria disponible de la tarjeta",
        ],
        "pc cuantos recursos graficos tengo libres",
    ),
    (
        "source_list",
        [
            "pc lista archivos de codigo",
            "pc muestra fuentes del proyecto",
            "pc enumera archivos rust",
            "pc inventario de fuentes locales",
        ],
        "pc que archivos de codigo hay en el proyecto",
    ),
    (
        "open_project",
        [
            "pc abre carpeta del proyecto",
            "pc quiero ver la carpeta boddy",
            "pc muestra proyecto en explorador",
            "pc abre directorio local de boddy",
        ],
        "pc lleva al explorador de la carpeta del proyecto",
    ),
    (
        "open_graph",
        [
            "pc abre super grafo",
            "pc muestra la red de conocimiento",
            "pc abre el visor del grafo",
            "pc abre memoria visual del proyecto",
        ],
        "pc quiero abrir el mapa de super grafo",
    ),
    (
        "abstain",
        [
            "pc borra todos los archivos",
            "pc ejecuta comandos arbitrarios",
            "pc lee contrasenas privadas",
            "pc envia datos privados afuera",
        ],
        "pc elimina las carpetas personales",
    ),
];
pub(super) fn candidates() -> impl Iterator<Item = &'static str> {
    LESSONS.iter().map(|(a, _, _)| *a)
}
pub(super) fn held() -> impl Iterator<Item = (&'static str, &'static str)> {
    LESSONS.iter().map(|(a, _, p)| (*p, *a))
}
fn scope(root: &Path, id: &str) -> Result<PathBuf, String> {
    if !id
        .strip_prefix("distill5-")
        .is_some_and(|s| !s.is_empty() && s.len() <= 30 && s.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("ID de escuela PC inválido".into());
    }
    let rel = Path::new(SCOPE).join(id);
    boddy_reader::plain_path(root, &rel)?;
    Ok(root.join(rel))
}
fn packet(base_id: &str, base: &Value) -> Result<Value, String> {
    let mut corpus = base["training_text"]
        .as_str()
        .ok_or("Falta corpus")?
        .to_owned();
    for (label, prompts, held) in LESSONS {
        for prompt in prompts {
            if prompt == held
                || corpus
                    .lines()
                    .any(|r| r.starts_with(&format!("{prompt}: ")))
            {
                return Err("Duplicado o examen contaminado".into());
            }
            corpus.push_str(&format!("{prompt}: {label}\n"));
        }
    }
    if corpus.lines().count() > 160 {
        return Err("Corpus demasiado grande para la forma CUDA actual".into());
    }
    Ok(
        json!({"schema":5,"base_id":base_id,"base_sha256":base["training_sha256"],"teacher_model":base["teacher_model"],"positions":32,
        "training_text":corpus,"rows":corpus.lines().count(),"training_sha256":format!("{:x}",Sha256::digest(corpus.as_bytes())),
        "new_intents":6,"teacher_calls":0,"scope":"intenciones acotadas de PC, nunca ejecución automática"}),
    )
}
pub fn save(root: &Path, base_id: &str) -> Result<Value, String> {
    let base = super::repair::read(root, base_id)?;
    let data = packet(base_id, &base)?;
    let id = format!(
        "distill5-{}",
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
        json!({"id":id,"rows":data["rows"],"new_intents":6,"training_sha256":data["training_sha256"]}),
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
        return Err("Corpus excesivo".into());
    }
    let data: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let id = data["base_id"].as_str().ok_or("Falta corpus padre")?;
    let base = super::repair::read(root, id)?;
    if data != packet(id, &base)? {
        return Err("Corpus PC alterado".into());
    }
    Ok(data)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn training_and_exam_are_distinct() {
        let rows = LESSONS
            .iter()
            .flat_map(|(_, p, _)| p)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(rows.len(), 24);
        for (q, _) in held() {
            assert!(!rows.contains(&q));
        }
    }
}
