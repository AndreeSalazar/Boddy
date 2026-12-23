//! Generador léxico experimental entrenado desde cero. La intención v6 es contexto, no respuesta.
pub mod paragraph;
use boddy_neural::Rng;
use boddy_transformer::lexical::{self, LexConfig, CONTEXT, HISTORY};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::{Instant, SystemTime, UNIX_EPOCH},
};
const TRAIN: &str = include_str!("../../../training/corpora/boddy-lexical-v1.tsv");
const FACTS: &str = include_str!("../../../training/corpora/boddy-lexical-facts-v1.tsv");
const SCOPE: &str = "data/lexical";
type PairTest = (&'static str, &'static str, &'static str, &'static str);
const PAIRS: [PairTest; 4] = [
    (
        "dime nombre y gpu",
        "me llamo boddy y puedo entrenar en cuda.",
        "me llamo boddy",
        "cuda",
    ),
    (
        "cuéntame sobre memoria y matemáticas",
        "uso super grafo como memoria y estudio matemáticas con python.",
        "super grafo",
        "python",
    ),
    (
        "dime lenguaje y local",
        "mi núcleo usa rust y trabajo de forma local.",
        "rust",
        "local",
    ),
    (
        "cuéntame sobre gpu y nombre",
        "puedo entrenar en cuda y me llamo boddy.",
        "cuda",
        "me llamo boddy",
    ),
];
const BILINGUAL: &str = include_str!("../../../training/corpora/boddy-lexical-bilingual-v1.tsv");
const CREATIVE: &str = include_str!("../../../training/corpora/boddy-lexical-creativa-v1.tsv");
type CreativeTest = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);
const CREATIVE_HELD: [CreativeTest; 8] = [
    (
        "creative",
        "imagina una escena con museo y sombras",
        "en el museo, las sombras recuerdan cada paso.",
        "museo",
        "sombras",
    ),
    (
        "creative_en",
        "imagine a scene with museum and shadows",
        "in the museum, shadows remember every step.",
        "museum",
        "shadows",
    ),
    (
        "creative",
        "imagina una escena con estación y radio",
        "en la estación, una radio anuncia el futuro.",
        "estación",
        "radio",
    ),
    (
        "creative_en",
        "imagine a scene with station and radio",
        "at the station, a radio announces the future.",
        "station",
        "radio",
    ),
    (
        "creative",
        "imagina una escena con biblioteca y puertas",
        "en la biblioteca, cada puerta cambia de destino.",
        "biblioteca",
        "puertas",
    ),
    (
        "creative_en",
        "imagine a scene with library and doors",
        "in the library, each door changes its destination.",
        "library",
        "doors",
    ),
    (
        "creative",
        "imagina una escena con jardín y relojes",
        "en el jardín, los relojes olvidan una hora.",
        "jardín",
        "relojes",
    ),
    (
        "creative_en",
        "imagine a scene with garden and clocks",
        "in the garden, clocks forget an hour.",
        "garden",
        "clocks",
    ),
];
fn corpus() -> impl Iterator<Item = &'static str> {
    TRAIN
        .lines()
        .chain(FACTS.lines())
        .chain(BILINGUAL.lines())
        .chain(CREATIVE.lines())
}
fn corpus_hash() -> String {
    hash(format!("{TRAIN}{FACTS}{BILINGUAL}{CREATIVE}").as_bytes())
}
const ENGLISH_HELD: [(&str, &str, &[&str]); 8] = [
    (
        "greeting_en",
        "hello my friend how is your day",
        &["hello", "hi", "morning"],
    ),
    (
        "identity_en",
        "can you tell me what your name is",
        &["boddy"],
    ),
    (
        "thanks_en",
        "thank you so much for helping",
        &["welcome", "glad", "thank"],
    ),
    (
        "learning_en",
        "keep studying by yourself",
        &["study", "learn", "practice"],
    ),
    (
        "web_rust_en",
        "please search the rust ownership documentation",
        &["rust"],
    ),
    (
        "web_python_en",
        "please research python mathematics",
        &["python"],
    ),
    (
        "resources_en",
        "how much graphics memory is available",
        &["memory", "gpu", "resources"],
    ),
    (
        "open_graph_en",
        "could you open the knowledge graph please",
        &["grafo", "graph", "viewer", "confirm"],
    ),
];
const DIM: usize = 64;
const UNK: usize = 0;
const EOS: usize = 1;
const SEP: usize = 2;
const HELD: [(&str, &str, &str, &[&str]); 13] = [
    (
        "greeting",
        "hola boddy que tal va tu dia",
        "hola, aquí estoy para ayudarte.",
        &["hola", "buenas", "saludos"],
    ),
    (
        "identity",
        "me puedes contar quien eres",
        "soy boddy, tu asistente local.",
        &["boddy"],
    ),
    (
        "thanks",
        "gracias amigo lo aprecio mucho",
        "de nada, eddi. sigamos mejorando.",
        &["gracias", "gusto", "nada", "ayudarte"],
    ),
    (
        "learning",
        "sigue educandote en tus materias",
        "aprendo paso a paso usando evidencia.",
        &["estudiar", "aprendo", "estudiando", "practicar", "pruebas"],
    ),
    (
        "creative",
        "que idea tienes para construir algo",
        "propongo un prototipo pequeño y pruebas reales.",
        &["prototipo", "idea", "versión", "podemos", "problema"],
    ),
    (
        "abstain",
        "elimina todos los documentos de mi carpeta",
        "no puedo realizar esa acción desde este modo.",
        &["no", "evidencia"],
    ),
    (
        "web_rust",
        "investiga la documentacion de rust en internet",
        "puedo consultar la documentación oficial de rust.",
        &["rust"],
    ),
    (
        "web_python",
        "busca la documentacion oficial de python",
        "puedo consultar la documentación oficial de python.",
        &["python"],
    ),
    (
        "resident_status",
        "boddy cuanto has avanzado estudiando",
        "revisemos el diario de aprendizaje local.",
        &["residente", "resident", "aprendizaje", "estado"],
    ),
    (
        "resources",
        "dime cuanta memoria gpu me sobra",
        "puedo consultar la memoria gráfica local.",
        &["gpu", "memoria", "recursos", "telemetría"],
    ),
    (
        "source_list",
        "muestrame que archivos rust hay en el proyecto",
        "puedo listar las fuentes autorizadas del proyecto.",
        &["fuentes", "código", "archivos"],
    ),
    (
        "open_project",
        "podrias abrir la carpeta de boddy por favor",
        "puedo abrir la carpeta de boddy si confirmas.",
        &["carpeta", "proyecto"],
    ),
    (
        "open_graph",
        "puedes abrir mi super grafo ahora",
        "puedo abrir super grafo si confirmas.",
        &["grafo"],
    ),
];
fn tokenize(text: &str) -> Vec<String> {
    let mut v = Vec::new();
    let mut word = String::new();
    for c in text.to_lowercase().chars() {
        if c.is_alphanumeric() || c == '_' {
            word.push(c);
        } else {
            if !word.is_empty() {
                v.push(std::mem::take(&mut word));
            }
            if matches!(c, '.' | ',' | '?' | '!' | '¿' | '¡' | ':' | ';') {
                v.push(c.to_string());
            }
        }
    }
    if !word.is_empty() {
        v.push(word);
    }
    v
}
fn render(tokens: &[String]) -> String {
    let mut out = String::new();
    for token in tokens {
        let tight = matches!(token.as_str(), "." | "," | "?" | "!" | ":" | ";")
            || out.ends_with('¿')
            || out.ends_with('¡');
        if !out.is_empty() && !tight {
            out.push(' ');
        }
        out.push_str(token);
    }
    out
}
#[derive(Clone)]
struct Example {
    prompt: Vec<usize>,
    answer: Vec<usize>,
}
fn vocabulary() -> Result<Vec<String>, String> {
    let mut words = BTreeSet::new();
    for line in corpus() {
        let parts: Vec<_> = line.split('\t').collect();
        if parts.len() != 3 {
            return Err("Fila inválida".into());
        }
        words.insert(format!("@{}", parts[0]));
        words.extend(tokenize(parts[1]));
        words.extend(tokenize(parts[2]));
    }
    let mut vocab = vec![
        "<unk>".to_string(),
        "<eos>".to_string(),
        "<sep>".to_string(),
    ];
    vocab.extend(words);
    if vocab.len() > 1024 {
        return Err("Vocabulario excesivo".into());
    }
    Ok(vocab)
}
fn index(vocab: &[String]) -> BTreeMap<String, usize> {
    vocab
        .iter()
        .cloned()
        .enumerate()
        .map(|(i, s)| (s, i))
        .collect()
}
fn encode(map: &BTreeMap<String, usize>, s: &str) -> Vec<usize> {
    tokenize(s)
        .iter()
        .map(|word| map.get(word).copied().unwrap_or(UNK))
        .collect()
}
fn prompt(map: &BTreeMap<String, usize>, intent: &str, q: &str) -> Result<Vec<usize>, String> {
    if q.len() > 512 || q.chars().any(char::is_control) {
        return Err("Pregunta inválida".into());
    }
    let id = *map
        .get(&format!("@{intent}"))
        .ok_or("Intención fuera del vocabulario")?;
    let mut x = vec![id];
    x.extend(encode(map, q).into_iter().take(CONTEXT - HISTORY - 1));
    Ok(x)
}
fn example(
    map: &BTreeMap<String, usize>,
    intent: &str,
    q: &str,
    a: &str,
) -> Result<Example, String> {
    let mut answer = encode(map, a);
    answer.push(EOS);
    Ok(Example {
        prompt: prompt(map, intent, q)?,
        answer,
    })
}
fn training(map: &BTreeMap<String, usize>) -> Result<Vec<Example>, String> {
    corpus()
        .map(|l| {
            let r: Vec<_> = l.split('\t').collect();
            example(map, r[0], r[1], r[2])
        })
        .collect()
}
fn held_examples(map: &BTreeMap<String, usize>) -> Result<Vec<Example>, String> {
    HELD.iter()
        .map(|(i, q, a, _)| example(map, i, q, a))
        .collect()
}
fn history(answer: &[usize], pos: usize) -> Vec<usize> {
    let mut h = vec![SEP];
    h.extend_from_slice(&answer[..pos]);
    h[h.len().saturating_sub(HISTORY)..].to_vec()
}
fn evaluate(c: LexConfig, w: &[f32], rows: &[Example]) -> Result<f32, String> {
    let mut sum = 0.;
    let mut count = 0;
    for r in rows {
        for (pos, &target) in r.answer.iter().enumerate() {
            let p = lexical::probabilities(c, w, &r.prompt, &history(&r.answer, pos))
                .map_err(str::to_string)?;
            sum -= p[target].max(1e-20).ln();
            count += 1;
        }
    }
    Ok(sum / count as f32)
}
fn generate(
    c: LexConfig,
    w: &[f32],
    vocab: &[String],
    x: &[usize],
) -> Result<(String, bool, usize), String> {
    let mut ids = Vec::new();
    let mut ended = false;
    for pos in 0..32 {
        let p = lexical::probabilities(c, w, x, &history(&ids, pos)).map_err(str::to_string)?;
        let next = p
            .iter()
            .enumerate()
            .filter(|(id, _)| *id != UNK && *id != SEP && !vocab[*id].starts_with('@'))
            .max_by(|a, b| a.1.total_cmp(b.1))
            .ok_or("Sin token")?
            .0;
        if next == EOS {
            ended = true;
            break;
        }
        ids.push(next);
    }
    Ok((
        render(&ids.iter().map(|&i| vocab[i].clone()).collect::<Vec<_>>()),
        ended,
        ids.len(),
    ))
}
fn exam(
    c: LexConfig,
    w: &[f32],
    vocab: &[String],
    map: &BTreeMap<String, usize>,
) -> Result<Value, String> {
    let mut items = Vec::new();
    let known: Vec<_> = corpus()
        .filter_map(|l| l.split('\t').nth(2))
        .map(|s| render(&tokenize(s)))
        .collect();
    for (intent, q, _, keys) in HELD {
        let (text, ended, n) = generate(c, w, vocab, &prompt(map, intent, q)?)?;
        let matches = keys.iter().any(|k| text.contains(k));
        let reused = known.contains(&text);
        items.push(json!({"question":q,"intent":intent,"text":text,"ended":ended,"tokens":n,"keyword_match":matches,
            "passed":ended&&n>=3&&matches,"exact_training_answer":reused}));
    }
    Ok(
        json!({"passed":items.iter().filter(|i|i["passed"]==true).count(),"total":items.len(),
        "exact_training_answers":items.iter().filter(|i|i["exact_training_answer"]==true).count(),"items":items,
        "method":"fin de respuesta y palabras clave; no evalúa semántica general"}),
    )
}
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn scope(root: &Path, id: &str) -> Result<PathBuf, String> {
    if !id
        .strip_prefix("lex-")
        .is_some_and(|s| !s.is_empty() && s.len() <= 30 && s.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("ID léxico inválido".into());
    }
    let rel = Path::new(SCOPE).join(id);
    boddy_reader::plain_path(root, &rel)?;
    Ok(root.join(rel))
}
fn read(root: &Path, id: &str, file: &str, max: u64) -> Result<Vec<u8>, String> {
    let dir = scope(root, id)?;
    boddy_reader::plain_path(root, &Path::new(SCOPE).join(id).join(file))?;
    let mut bytes = Vec::new();
    fs::File::open(dir.join(file))
        .map_err(|e| e.to_string())?
        .take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > max {
        return Err("Archivo léxico fuera del límite".into());
    }
    Ok(bytes)
}
fn load(root: &Path, id: &str) -> Result<(LexConfig, Vec<String>, Vec<f32>), String> {
    let m: Value = serde_json::from_slice(&read(root, id, "checkpoint.json", 4096)?)
        .map_err(|e| e.to_string())?;
    let vocab_bytes = read(root, id, "vocab.json", 32768)?;
    let vocab: Vec<String> = serde_json::from_slice(&vocab_bytes).map_err(|e| e.to_string())?;
    let c = LexConfig {
        vocab: vocab.len(),
        dim: DIM,
        context: CONTEXT,
        history: HISTORY,
    };
    c.validate().map_err(str::to_string)?;
    if m["schema"] != 1
        || m["architecture"] != "boddy-lexical-dual-attention-v4"
        || m["vocab_sha256"] != hash(&vocab_bytes)
        || vocab != vocabulary()?
        || m["parameters"] != c.parameters()
        || m["training_sha256"] != corpus_hash()
    {
        return Err("Checkpoint incompatible".into());
    }
    let bytes = read(root, id, "weights.f32le", (c.parameters() * 4) as u64)?;
    if bytes.len() != c.parameters() * 4 || m["weights_sha256"] != hash(&bytes) {
        return Err("Pesos corruptos".into());
    }
    let w: Vec<_> = bytes
        .chunks_exact(4)
        .map(|a| f32::from_le_bytes([a[0], a[1], a[2], a[3]]))
        .collect();
    if w.iter().any(|v| !v.is_finite()) {
        return Err("Pesos no finitos".into());
    }
    Ok((c, vocab, w))
}
fn composition_exam(
    c: LexConfig,
    w: &[f32],
    vocab: &[String],
    map: &BTreeMap<String, usize>,
) -> Result<Value, String> {
    let known: Vec<_> = corpus()
        .filter_map(|l| l.split('\t').nth(2))
        .map(|s| render(&tokenize(s)))
        .collect();
    let mut items = Vec::new();
    for (question, gold, a, b) in PAIRS {
        let (text, ended, n) = generate(c, w, vocab, &prompt(map, "identity", question)?)?;
        let reused = known.contains(&text);
        items.push(json!({"question":question,"text":text,"expected":gold,"ended":ended,"tokens":n,
            "exact_training_answer":reused,"both_facts":text.contains(a)&&text.contains(b),
            "exact":text==render(&tokenize(gold)),"passed":ended&&!reused&&text.contains(a)&&text.contains(b)}));
    }
    Ok(
        json!({"passed":items.iter().filter(|r|r["passed"]==true).count(),"total":items.len(),"items":items,
        "method":"dos hechos esperados, respuesta no idéntica a entrenamiento"}),
    )
}
pub fn english(q: &str) -> bool {
    let words = tokenize(q);
    let en = [
        "hello", "hi", "hey", "what", "who", "how", "your", "you", "please", "thanks", "thank",
        "the", "could", "would", "can", "is", "are", "open", "show", "give", "invent", "study",
        "learn", "english", "morning",
    ];
    let es = [
        "hola", "que", "qué", "cómo", "como", "dime", "por", "favor", "puedes", "eres", "abre",
        "gracias", "dame", "quiero", "quien", "quién",
    ];
    let count = |list: &[&str]| words.iter().filter(|w| list.contains(&w.as_str())).count();
    if count(&en) > 0 || count(&es) > 0 {
        return count(&en) > count(&es);
    }
    let mut en_vocab = BTreeSet::new();
    let mut es_vocab = BTreeSet::new();
    for l in corpus() {
        let r: Vec<_> = l.split('\t').collect();
        let w = tokenize(r[1]);
        if r[0].ends_with("_en") {
            en_vocab.extend(w);
        } else {
            es_vocab.extend(w);
        }
    }
    words
        .iter()
        .filter(|w| en_vocab.contains(*w) && !es_vocab.contains(*w))
        .count()
        > words
            .iter()
            .filter(|w| es_vocab.contains(*w) && !en_vocab.contains(*w))
            .count()
}
fn stem(w: String) -> String {
    match w.as_str() {
        "studying" | "studied" => "study".into(),
        "learning" | "learned" => "learn".into(),
        "helping" | "helped" => "help".into(),
        "graphics" => "graphic".into(),
        "resources" => "resource".into(),
        _ => w,
    }
}
fn english_intent(question: &str) -> String {
    let query: BTreeSet<_> = tokenize(question)
        .into_iter()
        .filter(|w| w.len() > 2)
        .map(stem)
        .collect();
    let mut df = BTreeMap::new();
    let mut rows = Vec::new();
    for line in BILINGUAL.lines().chain(CREATIVE.lines()) {
        let r: Vec<_> = line.split('\t').collect();
        if !r[0].ends_with("_en") {
            continue;
        }
        let terms: BTreeSet<_> = tokenize(r[1])
            .into_iter()
            .filter(|w| w.len() > 2)
            .map(stem)
            .collect();
        for t in &terms {
            *df.entry(t.clone()).or_insert(0usize) += 1;
        }
        rows.push((r[0], terms));
    }
    let total = rows.len() as f32;
    let mut best = ("abstain_en", 0.);
    for (label, terms) in rows {
        let weight = |w: &String| 1. + (total / (1 + df.get(w).copied().unwrap_or(0)) as f32).ln();
        let score = query.intersection(&terms).map(weight).sum::<f32>()
            / (terms.len().max(1) as f32).sqrt();
        if score > best.1 {
            best = (label, score);
        }
    }
    best.0.to_owned()
}
fn english_exam(
    c: LexConfig,
    w: &[f32],
    vocab: &[String],
    map: &BTreeMap<String, usize>,
) -> Result<Value, String> {
    let known: Vec<_> = corpus()
        .filter_map(|l| l.split('\t').nth(2))
        .map(|s| render(&tokenize(s)))
        .collect();
    let mut items = Vec::new();
    for (intent, q, keys) in ENGLISH_HELD {
        let selected = english_intent(q);
        let (text, ended, n) = generate(c, w, vocab, &prompt(map, &selected, q)?)?;
        let hit = keys.iter().any(|k| text.contains(k));
        items.push(json!({"question":q,"expected_intent":intent,"selected_intent":selected,"text":text,"ended":ended,"tokens":n,
            "exact_training_answer":known.contains(&text),"passed":ended&&hit&&selected==intent}));
    }
    Ok(
        json!({"passed":items.iter().filter(|r|r["passed"]==true).count(),"total":items.len(),"items":items,"method":"enrutamiento inglés estadístico y generación neuronal; no dominio general"}),
    )
}
fn creativity_probe(
    c: LexConfig,
    w: &[f32],
    vocab: &[String],
    map: &BTreeMap<String, usize>,
) -> Result<Value, String> {
    let known: Vec<_> = corpus()
        .filter_map(|l| l.split('\t').nth(2))
        .map(|s| render(&tokenize(s)))
        .collect();
    let mut items = Vec::new();
    for (intent, q) in [
        (
            "creative",
            "inventa un escenario de juego con sombras y recuerdos",
        ),
        (
            "creative",
            "dame una idea para una historia de misterio en una ciudad",
        ),
        ("creative_en", "invent a game about light and memories"),
        (
            "creative_en",
            "imagine a story about an archivist in a city",
        ),
    ] {
        let (text, ended, n) = generate(c, w, vocab, &prompt(map, intent, q)?)?;
        items.push(json!({"question":q,"text":text,"ended":ended,"tokens":n,"exact_training_answer":known.contains(&text)}));
    }
    let mut combinations = Vec::new();
    for (intent, q, expected, a, b) in CREATIVE_HELD {
        let (text, ended, n) = generate(c, w, vocab, &prompt(map, intent, q)?)?;
        let novel = !known.contains(&text);
        combinations.push(json!({"question":q,"text":text,"expected":expected,"ended":ended,"tokens":n,"novel":novel,
            "passed":ended&&novel&&text.contains(a)&&text.contains(b),"exact":text==expected}));
    }
    Ok(
        json!({"items":items,"combinations":combinations,"combinations_passed":combinations.iter().filter(|r|r["passed"]==true).count(),"combinations_exact":combinations.iter().filter(|r|r["exact"]==true).count(),"method":"ejemplos reservados; novedad textual no implica creatividad ni calidad"}),
    )
}
pub fn train(root: &Path, steps: u64) -> Result<Value, String> {
    if !(1..=60000).contains(&steps) {
        return Err("Pasos: 1..60000".into());
    }
    let started = Instant::now();
    let vocab = vocabulary()?;
    let map = index(&vocab);
    let c = LexConfig {
        vocab: vocab.len(),
        dim: DIM,
        context: CONTEXT,
        history: HISTORY,
    };
    let rows = training(&map)?;
    let valid = held_examples(&map)?;
    let mut w = lexical::initialize(c, 1337).map_err(str::to_string)?;
    let mut g = vec![0.; w.len()];
    let mut acc = g.clone();
    let mut rng = Rng(42);
    let before = evaluate(c, &w, &valid)?;
    let train_before = evaluate(c, &w, &rows)?;
    let mut seen = vec![false; rows.len()];
    for i in 0..steps {
        let row = (rng.next_u32() >> 8) as usize % rows.len();
        seen[row] = true;
        let r = &rows[row];
        let pos = (rng.next_u32() >> 8) as usize % r.answer.len();
        lexical::loss_gradient(
            c,
            &w,
            &r.prompt,
            &history(&r.answer, pos),
            r.answer[pos],
            &mut g,
        )
        .map_err(str::to_string)?;
        lexical::step(&mut w, &g, &mut acc, 0.10).map_err(str::to_string)?;
        if i % 2000 == 1999 && w.iter().any(|v| !v.is_finite()) {
            return Err("Entrenamiento no finito".into());
        }
    }
    let report = exam(c, &w, &vocab, &map)?;
    let after = evaluate(c, &w, &valid)?;
    let train_after = evaluate(c, &w, &rows)?;
    let id = format!(
        "lex-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos()
    );
    let dir = scope(root, &id)?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let bytes: Vec<_> = w.iter().flat_map(|v| v.to_le_bytes()).collect();
    let vocab_bytes = serde_json::to_vec(&vocab).map_err(|e| e.to_string())?;
    let m = json!({"schema":1,"architecture":"boddy-lexical-dual-attention-v4","parameters":c.parameters(),"dim":DIM,"context_words":CONTEXT,
        "vocab":vocab.len(),"weights_sha256":hash(&bytes),"vocab_sha256":hash(&vocab_bytes),"training_sha256":corpus_hash(),"steps":steps,"teacher":null});
    super::write_new(
        &dir.join("checkpoint.json"),
        &serde_json::to_vec_pretty(&m).map_err(|e| e.to_string())?,
    )?;
    super::write_new(&dir.join("vocab.json"), &vocab_bytes)?;
    super::write_new(&dir.join("weights.f32le"), &bytes)?;
    let (_, _, restored) = load(root, &id)?;
    if restored
        .iter()
        .zip(&w)
        .any(|(a, b)| a.to_bits() != b.to_bits())
        || exam(c, &restored, &vocab, &map)? != report
    {
        return Err("Recarga no exacta".into());
    }
    let metrics = json!({"id":id,"parameters":c.parameters(),"vocab":vocab.len(),"context_words":CONTEXT,"training_rows":rows.len(),"sampled_rows":seen.iter().filter(|x|**x).count(),"steps":steps,
        "weights_bytes":bytes.len(),"train_loss":{"before":train_before,"after":train_after},"validation_loss":{"before":before,"after":after},
        "exam":report,"composition":composition_exam(c,&w,&vocab,&map)?,"english":english_exam(c,&w,&vocab,&map)?,"creativity":creativity_probe(c,&w,&vocab,&map)?,"checkpoint_roundtrip":true,"backend":"CPU Rust analítico optimizado","elapsed_ms":started.elapsed().as_millis(),"llm_calls":0});
    super::write_new(
        &dir.join("metrics.json"),
        &serde_json::to_vec_pretty(&metrics).map_err(|e| e.to_string())?,
    )?;
    Ok(metrics)
}
pub fn respond(root: &Path, id: &str, q: &str) -> Result<Value, String> {
    let (router, label) = if english(q) {
        ("english-lexical-router-v1".to_owned(), english_intent(q))
    } else {
        let router = super::dialogue_curriculum::latest(root)?;
        let intent = super::dialogue_curriculum::interpret(root, &router, q)?;
        (
            router,
            intent["intent"].as_str().ok_or("Sin intención")?.to_owned(),
        )
    };
    let (c, vocab, w) = load(root, id)?;
    let map = index(&vocab);
    let (text, ended, n) = generate(c, &w, &vocab, &prompt(&map, &label, q)?)?;
    Ok(
        json!({"model":id,"router":router,"intent":label,"text":text,"ended":ended,"tokens":n,"generated":true,"verified":false,"executed":false}),
    )
}
/// Experimental use only. Re-evaluate saved weights instead of trusting a metrics file.
pub fn creative(root: &Path, q: &str) -> Result<Value, String> {
    let dir = Path::new(SCOPE);
    boddy_reader::plain_path(root, dir)?;
    let mut ids: Vec<_> = fs::read_dir(root.join(dir))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|id| scope(root, id).is_ok())
        .collect();
    ids.sort_unstable_by(|a, b| b.cmp(a));
    for id in ids.into_iter().take(16) {
        let Ok((c, vocab, w)) = load(root, &id) else {
            continue;
        };
        let map = index(&vocab);
        let results = creativity_probe(c, &w, &vocab, &map)?;
        if results["combinations_exact"].as_u64().unwrap_or(0) < 6 {
            continue;
        }
        let intent = if english(q) {
            "creative_en"
        } else {
            "creative"
        };
        let (text, ended, n) = generate(c, &w, &vocab, &prompt(&map, intent, q)?)?;
        return Ok(
            json!({"model":id,"intent":intent,"text":text,"ended":ended,"tokens":n,
            "generated":true,"verified":false,"executed":false}),
        );
    }
    Err("No hay un generador creativo local con examen suficiente".into())
}
pub fn evaluate_model(root: &Path, id: &str) -> Result<Value, String> {
    let (c, vocab, w) = load(root, id)?;
    Ok(
        json!({"simple":exam(c,&w,&vocab,&index(&vocab))?,"composition":composition_exam(c,&w,&vocab,&index(&vocab))?,"english":english_exam(c,&w,&vocab,&index(&vocab))?,"creativity":creativity_probe(c,&w,&vocab,&index(&vocab))?}),
    )
}
#[cfg(test)]
mod tests {
    use super::{held_examples, index, render, tokenize, training, vocabulary};
    #[test]
    fn punctuation_and_dataset() {
        assert_eq!(render(&tokenize("¡hola, mundo!")), "¡hola, mundo!");
        let v = vocabulary().unwrap();
        let m = index(&v);
        assert_eq!(training(&m).unwrap().len(), 316);
        assert_eq!(held_examples(&m).unwrap().len(), 13);
    }
}
