//! BPE experiment: lossless byte/subword encoding for mixed bilingual prose and code.
use super::{code_school, write_new};
use boddy_neural::Rng;
use boddy_transformer::{
    bpe::Bpe,
    lexical::{self, LexConfig},
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

const SHORT: &[&str] = &[
    include_str!("../../../training/corpora/boddy-lexical-v1.tsv"),
    include_str!("../../../training/corpora/boddy-lexical-facts-v1.tsv"),
    include_str!("../../../training/corpora/boddy-lexical-bilingual-v1.tsv"),
    include_str!("../../../training/corpora/boddy-lexical-creativa-v1.tsv"),
];
const PARAGRAPHS: &str = include_str!("../../../training/corpora/boddy-paragraph-v1.tsv");
const HELD: &str = include_str!("../../../training/corpora/boddy-paragraph-held-v1.tsv");
const CONTEXT: usize = 256;
const HISTORY: usize = 128;
const DIM: usize = 128;
const MERGES: usize = 1280;

#[derive(Clone, Debug)]
struct Row {
    kind: String,
    q: String,
    a: String,
}
fn row(kind: &str, q: &str, a: &str) -> Row {
    Row {
        kind: kind.to_owned(),
        q: q.to_owned(),
        a: a.to_owned(),
    }
}
fn lines(s: &str) -> impl Iterator<Item = Vec<&str>> {
    s.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.split('\t').collect())
}
fn train_rows() -> Vec<Row> {
    let mut ret = Vec::new();
    for corpus in SHORT {
        for r in lines(corpus) {
            ret.push(row(r[0], r[1], r[2]));
        }
    }
    for r in lines(PARAGRAPHS) {
        ret.push(row(
            if r[0] == "es" {
                "paragraph_es"
            } else {
                "paragraph_en"
            },
            r[1],
            r[2],
        ));
    }
    for lesson in code_school::LESSONS {
        let keyword = lesson.id.split('-').next().unwrap();
        let spanish = match keyword {
            "hello" => "hola mundo",
            "function" => "función",
            "loop" => "bucle",
            "checked" => "suma segura",
            "vector" => "vector",
            "borrow" => "préstamo",
            "result" => "result",
            "mean" => "media",
            "gcd" => "mcd",
            "list" => "lista",
            _ => keyword,
        };
        let kind = if lesson.lang == "rust" {
            "code_rust"
        } else {
            "code_python"
        };
        for q in [
            format!("escribe un ejemplo de {spanish} en {}", lesson.lang),
            format!("show a {} {keyword} example", lesson.lang),
            format!("código de {spanish} para {}", lesson.lang),
        ] {
            ret.push(row(kind, &q, lesson.code));
        }
    }
    ret
}
// The word-level exam was lowercased. Restore the original corpus's sentence
// and named-character capitalization for the case-sensitive byte model.
fn canonical_paragraph(s: &str) -> String {
    let s = s.replace("lía", "Lía").replace("lia ", "Lia ");
    let mut out = String::new();
    let mut first = true;
    for c in s.chars() {
        if first && c.is_alphabetic() {
            out.extend(c.to_uppercase());
            first = false;
        } else {
            out.push(c);
            if c == '.' {
                first = true;
            } else if !c.is_whitespace() {
                first = false;
            }
        }
    }
    out
}
fn exam_rows() -> Vec<Row> {
    let mut ret: Vec<_> = lines(HELD)
        .map(|r| {
            row(
                if r[0] == "es" {
                    "paragraph_es"
                } else {
                    "paragraph_en"
                },
                r[1],
                &canonical_paragraph(r[2]),
            )
        })
        .collect();
    let queries = [
        ("hello-rust", "¿cómo codifico un hola en rust?"),
        ("hello-python", "how do i print hello world in python?"),
        ("function-rust", "cómo defino una función rust"),
        ("loop-rust", "write a loop in rust"),
        ("checked-rust", "rust sumar sin overflow"),
        ("vector-rust", "muéstrame un vector en rust"),
        ("borrow-rust", "cómo paso una referencia en rust"),
        ("result-rust", "handle errors with result in rust"),
        ("function-python", "cómo programo una función en python"),
        ("loop-python", "how do i use a loop in python"),
        ("mean-python", "how do I calculate average in python"),
        ("gcd-python", "python máximo común divisor ejemplo"),
        ("list-python", "python sum a list example"),
    ];
    for (id, q) in queries {
        let l = code_school::LESSONS.iter().find(|l| l.id == id).unwrap();
        ret.push(row(
            if l.lang == "rust" {
                "code_rust"
            } else {
                "code_python"
            },
            q,
            l.code,
        ));
    }
    ret
}
fn hash(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
fn tokenizer(rows: &[Row], limit: usize) -> Result<Bpe, String> {
    let texts: Vec<_> = rows
        .iter()
        .flat_map(|r| [r.q.as_str(), r.a.as_str()])
        .collect();
    Bpe::train(&texts, limit).map_err(str::to_owned)
}
struct Encoding {
    bpe: Bpe,
    kinds: BTreeMap<String, usize>,
    eos: usize,
    sep: usize,
}
impl Encoding {
    fn new(bpe: Bpe, data: &[Row]) -> Self {
        let labels: BTreeSet<_> = data.iter().map(|r| r.kind.clone()).collect();
        let eos = bpe.vocab();
        let sep = eos + 1;
        let kinds = labels
            .into_iter()
            .enumerate()
            .map(|(i, k)| (k, sep + 1 + i))
            .collect();
        Self {
            bpe,
            kinds,
            eos,
            sep,
        }
    }
    fn config(&self) -> LexConfig {
        LexConfig {
            vocab: self.sep + 1 + self.kinds.len(),
            dim: DIM,
            context: CONTEXT,
            history: HISTORY,
        }
    }
    fn example(&self, r: &Row) -> Result<Example, String> {
        let mut p = vec![*self.kinds.get(&r.kind).ok_or("Intención ausente")?];
        p.extend(
            self.bpe
                .encode(&r.q)
                .map_err(str::to_owned)?
                .into_iter()
                .map(|t| t as usize),
        );
        let mut a: Vec<_> = self
            .bpe
            .encode(&r.a)
            .map_err(str::to_owned)?
            .into_iter()
            .map(|t| t as usize)
            .collect();
        if p.len() > CONTEXT - HISTORY || a.len() > 192 {
            return Err("Lección fuera de contexto".into());
        }
        a.push(self.eos);
        Ok(Example { p, a })
    }
    fn history(&self, a: &[usize], i: usize) -> Vec<usize> {
        if i < HISTORY {
            let mut v = vec![self.sep];
            v.extend_from_slice(&a[..i]);
            v
        } else {
            a[i - HISTORY..i].to_vec()
        }
    }
    fn generation(&self, w: &[f32], p: &[usize]) -> Result<(Option<String>, usize, bool), String> {
        let mut v = Vec::new();
        let mut ended = false;
        for i in 0..192 {
            let probs = lexical::probabilities(self.config(), w, p, &self.history(&v, i))
                .map_err(str::to_owned)?;
            let id = probs
                .iter()
                .take(self.eos + 1)
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .ok_or("Sin token")?
                .0;
            if id == self.eos {
                ended = true;
                break;
            }
            v.push(id);
        }
        let text = self
            .bpe
            .decode(&v.iter().map(|i| *i as u32).collect::<Vec<_>>())
            .ok();
        Ok((text, v.len(), ended))
    }
}
struct Example {
    p: Vec<usize>,
    a: Vec<usize>,
}
fn loss(e: &Encoding, w: &[f32], data: &[Example]) -> Result<f32, String> {
    let (mut n, mut sum) = (0, 0.);
    for r in data {
        for (i, &a) in r.a.iter().enumerate() {
            let p = lexical::probabilities(e.config(), w, &r.p, &e.history(&r.a, i))
                .map_err(str::to_owned)?;
            sum -= p[a].max(1e-20).ln();
            n += 1;
        }
    }
    Ok(sum / n as f32)
}
fn eval(e: &Encoding, w: &[f32], held: &[Row]) -> Result<Value, String> {
    let mut items = Vec::new();
    for r in held {
        let ex = e.example(r)?;
        let (text, tokens, ended) = e.generation(w, &ex.p)?;
        let exact = ended && text.as_deref() == Some(&r.a);
        items.push(json!({"kind":r.kind,"question":r.q,"target":r.a,"text":text,"tokens":tokens,"ended":ended,"exact":exact}));
    }
    Ok(
        json!({"total":items.len(),"exact":items.iter().filter(|r|r["exact"]==true).count(),
 "paragraph_exact":items.iter().filter(|r|r["exact"]==true&&r["kind"].as_str().unwrap_or("").starts_with("paragraph")).count(),
 "code_exact":items.iter().filter(|r|r["exact"]==true&&r["kind"].as_str().unwrap_or("").starts_with("code")).count(),
 "items":items}),
    )
}
fn tokenizer_eval(bpe: &Bpe) -> Result<Value, String> {
    let mut items = Vec::new();
    for (kind, s) in [
        ("es", "¿Cómo codifico un saludo en Rust? ¡Hola, Eddi!"),
        ("en", "Write a paragraph about a gardener and a lighthouse."),
        (
            "rust",
            "fn main() {\n    println!(\"¡Hola, Lía! 🦀\");\n}\n",
        ),
        (
            "python",
            "def cubo(n):\n    return n ** 3\n\nprint(cubo(7))\n",
        ),
        ("utf8", "漢字 — café 🐈\r\n\t"),
    ] {
        let ids = bpe.encode(s).map_err(str::to_owned)?;
        let decoded = bpe.decode(&ids).map_err(str::to_owned)?;
        if decoded != s {
            return Err("Tokenización no reversible".into());
        }
        items.push(json!({"kind":kind,"source":s,"bytes":s.len(),"tokens":ids.len(),"roundtrip":decoded==s}));
    }
    Ok(json!({"vocab":bpe.vocab(),"all_roundtrip":true,"items":items}))
}
pub fn scale_report() -> Result<Value, String> {
    let mut stages = Vec::new();
    for plan in boddy_transformer::scale::STAGES {
        let b = plan.budget().map_err(str::to_owned)?;
        stages.push(json!({"vocab":plan.vocabulary,"dimensions":plan.dimension,"heads":plan.heads,"layers":plan.layers,"ffn":plan.feed_forward,
            "parameters":b.parameters,"fp32_weights_bytes":b.fp32_weights_bytes,"fp16_weights_bytes":b.fp16_weights_bytes,
            "q4_weights_lower_bound_bytes":b.q4_weights_lower_bound_bytes,"adagrad_fp32_min_bytes":b.fp32_adagrad_bytes,
            "adam_fp32_min_bytes":b.fp32_adam_bytes,"fits_12g_full_adagrad_before_activations":b.fp32_adagrad_bytes<=12*1024*1024*1024u64}));
    }
    Ok(
        json!({"planned_only":true,"stages":stages,"note":"Presupuesto sin activaciones, buffers, cuantización real ni modelo entrenado. Pesos compartidos, Q/K/V/O y FFN convencional."}),
    )
}
pub fn inspect_tokenizer() -> Result<Value, String> {
    let data = train_rows();
    let bpe = tokenizer(&data, MERGES)?;
    Ok(json!({"rows":data.len(),"merges":bpe.merges(),"evaluation":tokenizer_eval(&bpe)?}))
}

pub fn train(root: &Path, steps: u64) -> Result<Value, String> {
    if !(1..=150000).contains(&steps) {
        return Err("Pasos 1..150000".into());
    }
    let started = Instant::now();
    let rows = train_rows();
    let held = exam_rows();
    let seen_questions: BTreeSet<_> = rows.iter().map(|r| (&r.kind, &r.q)).collect();
    if held
        .iter()
        .any(|r| seen_questions.contains(&(&r.kind, &r.q)))
    {
        return Err("Examen contaminado".into());
    }
    let bpe = tokenizer(&rows, MERGES)?;
    let tokenizer_report = tokenizer_eval(&bpe)?;
    let e = Encoding::new(bpe, &rows);
    let c = e.config();
    let train = rows
        .iter()
        .map(|r| e.example(r))
        .collect::<Result<Vec<_>, _>>()?;
    let valid = held
        .iter()
        .map(|r| e.example(r))
        .collect::<Result<Vec<_>, _>>()?;
    let mut w = lexical::initialize(c, 512).map_err(str::to_owned)?;
    let mut g = vec![0.; w.len()];
    let mut acc = g.clone();
    let mut rng = Rng(63);
    let before = loss(&e, &w, &valid)?;
    let mut sampled = vec![false; train.len()];
    for i in 0..steps {
        let ri = (rng.next_u32() >> 8) as usize % train.len();
        sampled[ri] = true;
        let r = &train[ri];
        let pos = (rng.next_u32() >> 8) as usize % r.a.len();
        lexical::loss_gradient(c, &w, &r.p, &e.history(&r.a, pos), r.a[pos], &mut g)
            .map_err(str::to_owned)?;
        lexical::step(&mut w, &g, &mut acc, 0.07).map_err(str::to_owned)?;
        if i % 4000 == 3999 && w.iter().any(|a| !a.is_finite()) {
            return Err("Pesos no finitos".into());
        }
    }
    let after = loss(&e, &w, &valid)?;
    let exam = eval(&e, &w, &held)?;
    let id = format!(
        "bpe-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos()
    );
    let rel = Path::new("data/lexical").join(&id);
    boddy_reader::plain_path(root, &rel)?;
    let dir = root.join(rel);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let weights: Vec<_> = w.iter().flat_map(|x| x.to_le_bytes()).collect();
    let merges = serde_json::to_vec(e.bpe.merges()).map_err(|err| err.to_string())?;
    let labels = serde_json::to_vec(&e.kinds).map_err(|err| err.to_string())?;
    let corpus_bytes = serde_json::to_vec(
        &rows
            .iter()
            .map(|r| (&r.kind, &r.q, &r.a))
            .collect::<Vec<_>>(),
    )
    .map_err(|err| err.to_string())?;
    let meta = json!({"schema":1,"architecture":"dual-attention-bpe-v1","parameters":c.parameters(),"vocab":c.vocab,"context":CONTEXT,"history":HISTORY,"dim":DIM,"weights_sha256":hash(&weights),"merges_sha256":hash(&merges),"labels_sha256":hash(&labels),"training_sha256":hash(&corpus_bytes)});
    write_new(&dir.join("weights.f32le"), &weights)?;
    write_new(&dir.join("merges.json"), &merges)?;
    write_new(&dir.join("labels.json"), &labels)?;
    write_new(
        &dir.join("checkpoint.json"),
        &serde_json::to_vec_pretty(&meta).map_err(|err| err.to_string())?,
    )?;
    let stored_bytes = fs::read(dir.join("weights.f32le")).map_err(|err| err.to_string())?;
    let stored_merges = fs::read(dir.join("merges.json")).map_err(|err| err.to_string())?;
    let restored =
        Bpe::from_merges(serde_json::from_slice(&stored_merges).map_err(|err| err.to_string())?)
            .map_err(str::to_owned)?;
    if stored_bytes != weights || restored != e.bpe {
        return Err("Checkpoint no reversible".into());
    }
    let report = json!({"id":id,"parameters":c.parameters(),"vocab":c.vocab,"rows":rows.len(),"sampled_rows":sampled.iter().filter(|x|**x).count(),"steps":steps,"loss":{"before":before,"after":after},"tokenizer":tokenizer_report,"exam":exam,"checkpoint_hashes":meta,"checkpoint_roundtrip":true,"elapsed_ms":started.elapsed().as_millis(),"experimental_only":true,"llm_calls":0});
    write_new(
        &dir.join("metrics.json"),
        &serde_json::to_vec_pretty(&report).map_err(|err| err.to_string())?,
    )?;
    Ok(report)
}
fn read_checkpoint(root: &Path, id: &str, name: &str, max: usize) -> Result<Vec<u8>, String> {
    use std::io::Read;
    if !id
        .strip_prefix("bpe-")
        .is_some_and(|s| !s.is_empty() && s.len() <= 30 && s.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("ID BPE inválido".into());
    }
    let rel = Path::new("data/lexical").join(id).join(name);
    boddy_reader::plain_path(root, &rel)?;
    let mut out = Vec::new();
    fs::File::open(root.join(rel))
        .map_err(|e| e.to_string())?
        .take(max as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|e| e.to_string())?;
    if out.len() > max {
        return Err("Archivo BPE demasiado grande".into());
    }
    Ok(out)
}
pub fn evaluate_model(root: &Path, id: &str) -> Result<Value, String> {
    let meta: Value = serde_json::from_slice(&read_checkpoint(root, id, "checkpoint.json", 4096)?)
        .map_err(|e| e.to_string())?;
    let merge_bytes = read_checkpoint(root, id, "merges.json", 128 * 1024)?;
    let labels = read_checkpoint(root, id, "labels.json", 4096)?;
    let rows = train_rows();
    let e = Encoding::new(
        Bpe::from_merges(serde_json::from_slice(&merge_bytes).map_err(|e| e.to_string())?)
            .map_err(str::to_owned)?,
        &rows,
    );
    let c = e.config();
    c.validate().map_err(str::to_owned)?;
    let corpus = serde_json::to_vec(
        &rows
            .iter()
            .map(|r| (&r.kind, &r.q, &r.a))
            .collect::<Vec<_>>(),
    )
    .map_err(|e| e.to_string())?;
    if meta["schema"] != 1
        || meta["architecture"] != "dual-attention-bpe-v1"
        || meta["parameters"] != c.parameters()
        || meta["merges_sha256"] != hash(&merge_bytes)
        || meta["labels_sha256"] != hash(&labels)
        || meta["training_sha256"] != hash(&corpus)
        || labels != serde_json::to_vec(&e.kinds).map_err(|e| e.to_string())?
    {
        return Err("Checkpoint BPE incompatible".into());
    }
    let bytes = read_checkpoint(root, id, "weights.f32le", c.parameters() * 4)?;
    if bytes.len() != c.parameters() * 4 || meta["weights_sha256"] != hash(&bytes) {
        return Err("Pesos BPE corruptos".into());
    }
    let w: Vec<_> = bytes
        .chunks_exact(4)
        .map(|a| f32::from_le_bytes(a.try_into().unwrap()))
        .collect();
    if w.iter().any(|v| !v.is_finite()) {
        return Err("Pesos BPE no finitos".into());
    }
    Ok(
        json!({"id":id,"parameters":c.parameters(),"exam":eval(&e,&w,&exam_rows())?,"tokenizer":tokenizer_eval(&e.bpe)?}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn training_and_holdout_prompts_do_not_overlap() {
        let data = train_rows();
        let held = exam_rows();
        let known: BTreeSet<_> = data.iter().map(|r| (&r.kind, &r.q)).collect();
        assert!(held.iter().all(|r| !known.contains(&(&r.kind, &r.q))));
        assert_eq!(held.len(), 25);
    }
}
