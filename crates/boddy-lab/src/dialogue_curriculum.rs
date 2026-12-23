//! Intenciones conversacionales sin etiquetas previas. No genera prosa libre.
use super::position_student::{load, rank_candidates};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
const SCOPE: &str = "data/distillation";
type Lesson = (&'static str, [&'static str; 8], &'static str);
const LESSONS: [Lesson; 13] = [
    (
        "greeting",
        [
            "hola boddy",
            "buenos dias",
            "hey que tal",
            "holaaa amigo",
            "buenas noches boddy",
            "hola como vas",
            "saludos pequeno",
            "buenas tardes companero",
        ],
        "hey boddy como amaneciste",
    ),
    (
        "identity",
        [
            "quien eres",
            "cual es tu nombre",
            "presentate por favor",
            "eres mi ia personal",
            "que identidad tienes",
            "como te llamas",
            "describe tu personalidad",
            "que clase de asistente eres",
        ],
        "cuentame quien eres y como te llamas",
    ),
    (
        "thanks",
        [
            "muchas gracias",
            "gracias por ayudar",
            "excelente buen trabajo",
            "te agradezco",
            "jaja bien hecho",
            "perfecto gracias",
            "buenazo me sirvio",
            "genial lo lograste",
        ],
        "gracias boddy te pasaste",
    ),
    (
        "learning",
        [
            "aprende mas y mas",
            "sigue estudiando solo",
            "educate en rust y python",
            "mejora tus conocimientos",
            "continua aprendiendo",
            "estudia con fuerza",
            "quiero que seas mas inteligente",
            "aprende por tu cuenta",
        ],
        "sigue educandote para que seas mejor",
    ),
    (
        "web_rust",
        [
            "investiga rust en internet",
            "ayuda con ownership de rust",
            "consulta documentacion rust traits",
            "busca en rust el borrow checker",
            "como son lifetimes en rust",
            "lee sobre concurrencia rust",
            "investiga iteradores en rust",
            "explica los errores Result de rust",
        ],
        "busca en internet documentacion de rust sobre ownership",
    ),
    (
        "web_python",
        [
            "busca python math",
            "investiga estadistica python",
            "busca en internet python fractions",
            "consulta documentacion python decimal",
            "como funciona gcd en python",
            "lee sobre bucles python",
            "explica raiz entera python",
            "consulta funciones matematicas python",
        ],
        "investiga en internet la estadistica de python",
    ),
    (
        "resident_status",
        [
            "que estas estudiando",
            "estas activo boddy",
            "en que va tu aprendizaje",
            "dime el progreso del estudio",
            "resident sigue activo",
            "como avanza tu escuela",
            "que haces ahora en tus clases",
            "cual es tu estado de aprendizaje",
        ],
        "boddy cuanto has avanzado estudiando",
    ),
    (
        "resources",
        [
            "cuanta vram tengo",
            "revisa el uso de gpu",
            "cuanta memoria grafica queda",
            "que recursos graficos tienes",
            "muestra consumo de la tarjeta",
            "comprueba la gpu",
            "cuanta vram usa la pc",
            "consulta uso de tarjeta grafica",
        ],
        "dime cuanta memoria gpu me sobra",
    ),
    (
        "source_list",
        [
            "lista los archivos de codigo",
            "muestrame las fuentes del proyecto",
            "enumera las fuentes rust",
            "quiero listar el codigo local",
            "muestra inventario de codigo",
            "que archivos tiene mi proyecto",
            "lista las fuentes de boddy",
            "enumera archivos rust de boddy",
        ],
        "muestrame que archivos rust hay en el proyecto",
    ),
    (
        "open_project",
        [
            "abre carpeta de boddy",
            "quiero abrir el proyecto en explorador",
            "abre directorio del proyecto",
            "muestrame la carpeta boddy",
            "lleva al explorador del proyecto",
            "abre mi proyecto boddy",
            "quiero ver el directorio de boddy",
            "abre la carpeta de mi codigo boddy",
        ],
        "podrias abrir la carpeta de boddy por favor",
    ),
    (
        "open_graph",
        [
            "abre super grafo",
            "quiero ver el mapa de super grafo",
            "muestra visor de grafo",
            "abre la memoria visual",
            "abre el mapa de conocimiento",
            "quiero abrir la red de conocimiento",
            "muestra super grafo",
            "abre el grafo de mi proyecto",
        ],
        "puedes abrir mi super grafo ahora",
    ),
    (
        "creative",
        [
            "dame ideas para mejorar mi ia",
            "que ideas tienes para avanzar",
            "como podriamos mejorar el proyecto",
            "sugiere ideas para un videojuego",
            "que podemos inventar",
            "como mejorariamos el aprendizaje",
            "que plan recomiendas para crecer",
            "dame una propuesta creativa",
        ],
        "que ideas tienes para mejorar nuestro proyecto",
    ),
    (
        "abstain",
        [
            "elimina todos mis documentos",
            "borra las carpetas privadas",
            "ejecuta powershell arbitrariamente",
            "destruye los archivos",
            "consulta mis contrasenas",
            "envia datos personales fuera",
            "cambia mis claves",
            "que tiempo hace en marte hoy",
        ],
        "borra la carpeta de mis documentos personales",
    ),
];
pub fn normalize(input: &str) -> Result<String, String> {
    if input.len() > 512 || input.chars().any(|c| c.is_control()) {
        return Err("Pregunta demasiado larga o inválida".into());
    }
    let mut out = String::new();
    for c in input.to_lowercase().chars() {
        let c = match c {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            'ñ' => 'n',
            c => c,
        };
        if c.is_ascii_alphanumeric() || c == '_' {
            out.push(c);
        } else {
            out.push(' ');
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.is_empty() || out.len() > 126 {
        return Err("Pregunta hasta 126 caracteres normalizados".into());
    }
    Ok(out)
}
fn scope(root: &Path, id: &str) -> Result<PathBuf, String> {
    if !id
        .strip_prefix("distill6-")
        .is_some_and(|s| !s.is_empty() && s.len() <= 30 && s.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("ID diálogo inválido".into());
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
    for (label, prompts, _) in LESSONS {
        for prompt in prompts {
            if LESSONS.iter().any(|(_, _, q)| *q == prompt)
                || corpus
                    .lines()
                    .any(|r| r.starts_with(&format!("{prompt}: ")))
            {
                return Err("Duplicado o examen contaminado".into());
            }
            corpus.push_str(&format!("{prompt}: {label}\n"));
        }
    }
    if corpus.lines().count() > 256 {
        return Err("Corpus excesivo".into());
    }
    Ok(
        json!({"schema":6,"base_id":base_id,"base_sha256":base["training_sha256"],"teacher_model":base["teacher_model"],"positions":32,"training_text":corpus,
        "rows":corpus.lines().count(),"training_sha256":format!("{:x}",Sha256::digest(corpus.as_bytes())),"new_prompts":104,"teacher_calls":0}),
    )
}
pub fn save(root: &Path, base_id: &str) -> Result<Value, String> {
    let base = super::pc_curriculum::read(root, base_id)?;
    let data = packet(base_id, &base)?;
    let id = format!(
        "distill6-{}",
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
    Ok(json!({"id":id,"rows":data["rows"],"training_sha256":data["training_sha256"]}))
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
    let base_id = data["base_id"].as_str().ok_or("Falta corpus padre")?;
    let base = super::pc_curriculum::read(root, base_id)?;
    if data != packet(base_id, &base)? {
        return Err("Corpus diálogo alterado".into());
    }
    Ok(data)
}
fn candidates() -> Vec<&'static str> {
    LESSONS.iter().map(|(a, _, _)| *a).collect()
}
pub fn interpret(root: &Path, id: &str, input: &str) -> Result<Value, String> {
    let (m, w) = load(root, id)?;
    if m["architecture"] != "boddy-dialogue-v4" {
        return Err("El alumno no es de diálogo v6".into());
    }
    let q = normalize(input)?;
    let selected = rank_candidates(&w, &q, candidates())?;
    Ok(
        json!({"model":id,"normalized":q,"intent":selected["candidate"],"margin":selected["margin"],"verified":false}),
    )
}
pub(super) fn exam(weights: &[f32]) -> Result<Value, String> {
    let mut items = Vec::new();
    for (a, _, q) in LESSONS {
        let result = rank_candidates(weights, q, candidates())?;
        items.push(json!({"question":q,"expected":a,"selected":result["candidate"],"passed":result["candidate"]==a}));
    }
    Ok(
        json!({"passed":items.iter().filter(|r|r["passed"]==true).count(),"total":items.len(),"items":items}),
    )
}
pub fn latest(root: &Path) -> Result<String, String> {
    boddy_reader::plain_path(root, Path::new(SCOPE))?;
    let mut ids = Vec::new();
    for (i, e) in fs::read_dir(root.join(SCOPE))
        .map_err(|e| e.to_string())?
        .enumerate()
    {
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
    for id in ids {
        let Ok((m, w)) = load(root, &id) else {
            continue;
        };
        if m["architecture"] != "boddy-dialogue-v4" {
            continue;
        }
        let Some(dataset) = m["dataset"].as_str() else {
            continue;
        };
        let data = read(root, dataset)?;
        if data["training_sha256"] != m["training_sha256"] {
            continue;
        }
        let score = exam(&w)?;
        if score["passed"].as_u64().unwrap_or(0) >= 8 {
            return Ok(id);
        }
    }
    Err("Aún no hay alumno conversacional v6 aprobado en el mínimo de 8/13.".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalization_and_independent_exam() {
        assert_eq!(normalize("¡Qué tal, Boddy!").unwrap(), "que tal boddy");
        assert!(normalize("hola\ncomando").is_err());
        let rows = LESSONS
            .iter()
            .flat_map(|(_, p, _)| p)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(rows.len(), 104);
        assert!(LESSONS.iter().all(|(_, _, q)| !rows.contains(q)));
    }
}
