//! Second generation: bilingual paragraphs, separate verified checkpoint and held-out exam.
use super::{
    encode, fs, hash, index, json, lexical, render, tokenize, BTreeMap, BTreeSet, Example, Instant,
    LexConfig, Path, PathBuf, Read, Rng, SystemTime, Value, EOS, SEP, UNIX_EPOCH, UNK,
};

const TRAIN: &str = include_str!("../../../../training/corpora/boddy-paragraph-v1.tsv");
const HELD: &str = include_str!("../../../../training/corpora/boddy-paragraph-held-v1.tsv");
const DIR: &str = "data/lexical/paragraphs";
const DIM: usize = 128;
const CONTEXT: usize = 128;
const HISTORY: usize = 64;

fn rows(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.split('\t').collect())
}
fn vocab() -> Result<Vec<String>, String> {
    let mut words = BTreeSet::new();
    for row in rows(TRAIN) {
        if row.len() != 3 || !matches!(row[0], "es" | "en") {
            return Err("Fila párrafo inválida".into());
        }
        words.extend(tokenize(row[1]));
        words.extend(tokenize(row[2]));
    }
    let mut ret = vec![
        "<unk>".to_owned(),
        "<eos>".to_owned(),
        "<sep>".to_owned(),
        "@es".to_owned(),
        "@en".to_owned(),
    ];
    ret.extend(words);
    Ok(ret)
}
fn config(v: &[String]) -> LexConfig {
    LexConfig {
        vocab: v.len(),
        dim: DIM,
        context: CONTEXT,
        history: HISTORY,
    }
}
fn prompt(m: &BTreeMap<String, usize>, lang: &str, q: &str) -> Result<Vec<usize>, String> {
    if q.len() > 512 || q.chars().any(char::is_control) {
        return Err("Consulta de párrafo inválida".into());
    }
    let mut p = vec![*m.get(&format!("@{lang}")).ok_or("Idioma inválido")?];
    p.extend(encode(m, q).into_iter().take(CONTEXT - HISTORY - 1));
    Ok(p)
}
fn history(answer: &[usize], pos: usize) -> Vec<usize> {
    let start = pos.saturating_sub(HISTORY);
    if pos < HISTORY {
        let mut h = vec![SEP];
        h.extend_from_slice(&answer[..pos]);
        h
    } else {
        answer[start..pos].to_vec()
    }
}
fn examples(m: &BTreeMap<String, usize>, data: &str) -> Result<Vec<Example>, String> {
    rows(data)
        .map(|r| {
            if r.len() < 3 {
                return Err("Fila inválida".into());
            }
            let mut answer = encode(m, r[2]);
            if answer.contains(&UNK) || answer.len() > 76 {
                return Err("Respuesta no representable".into());
            }
            answer.push(EOS);
            Ok(Example {
                prompt: prompt(m, r[0], r[1])?,
                answer,
            })
        })
        .collect()
}
fn generate(
    c: LexConfig,
    w: &[f32],
    v: &[String],
    p: &[usize],
) -> Result<(String, bool, usize), String> {
    let mut ids = Vec::new();
    let mut end = false;
    for i in 0..80 {
        let probabilities =
            lexical::probabilities(c, w, p, &history(&ids, i)).map_err(str::to_owned)?;
        let next = probabilities
            .iter()
            .enumerate()
            .filter(|(id, _)| *id != UNK && *id != SEP && !v[*id].starts_with('@'))
            .max_by(|a, b| a.1.total_cmp(b.1))
            .ok_or("Sin token")?
            .0;
        if next == EOS {
            end = true;
            break;
        }
        ids.push(next);
    }
    Ok((
        render(&ids.iter().map(|&i| v[i].clone()).collect::<Vec<_>>()),
        end,
        ids.len(),
    ))
}
fn loss(c: LexConfig, w: &[f32], data: &[Example]) -> Result<f32, String> {
    let (mut sum, mut n) = (0., 0);
    for r in data {
        for (i, &target) in r.answer.iter().enumerate() {
            let p = lexical::probabilities(c, w, &r.prompt, &history(&r.answer, i))
                .map_err(str::to_owned)?;
            sum -= p[target].max(1e-20).ln();
            n += 1;
        }
    }
    Ok(sum / n as f32)
}
fn exam(c: LexConfig, w: &[f32], v: &[String]) -> Result<Value, String> {
    let m = index(v);
    let known: BTreeSet<_> = rows(TRAIN).map(|r| render(&tokenize(r[2]))).collect();
    let mut items = Vec::new();
    for r in rows(HELD) {
        if r.len() != 5 {
            return Err("Examen inválido".into());
        }
        let (text, ended, tokens) = generate(c, w, v, &prompt(&m, r[0], r[1])?)?;
        let exact = text == render(&tokenize(r[2]));
        let novel = !known.contains(&text);
        let consistent = ended
            && novel
            && text.matches('.').count() == 3
            && text.contains(r[3])
            && text.contains(r[4]);
        items.push(json!({"lang":r[0],"question":r[1],"expected":r[2],"text":text,"tokens":tokens,"ended":ended,"novel":novel,"structural":consistent,"exact":exact&&novel&&ended}));
    }
    Ok(
        json!({"total":items.len(),"exact":items.iter().filter(|r|r["exact"]==true).count(),"structural":items.iter().filter(|r|r["structural"]==true).count(),"items":items,"method":"combinaciones de trama reservadas; exactitud estructural no demuestra creatividad abierta"}),
    )
}
fn scope(root: &Path, id: &str) -> Result<PathBuf, String> {
    if !id
        .strip_prefix("para-")
        .is_some_and(|s| !s.is_empty() && s.len() <= 30 && s.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("ID párrafo inválido".into());
    }
    let path = Path::new(DIR).join(id);
    boddy_reader::plain_path(root, &path)?;
    Ok(root.join(path))
}
fn read(root: &Path, id: &str, file: &str, max: usize) -> Result<Vec<u8>, String> {
    let path = scope(root, id)?.join(file);
    boddy_reader::plain_path(root, &Path::new(DIR).join(id).join(file))?;
    let mut b = Vec::new();
    fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(max as u64 + 1)
        .read_to_end(&mut b)
        .map_err(|e| e.to_string())?;
    if b.len() > max {
        return Err("Archivo demasiado grande".into());
    }
    Ok(b)
}
fn load(root: &Path, id: &str) -> Result<(LexConfig, Vec<String>, Vec<f32>), String> {
    let meta: Value = serde_json::from_slice(&read(root, id, "checkpoint.json", 4096)?)
        .map_err(|e| e.to_string())?;
    let v = vocab()?;
    let c = config(&v);
    c.validate().map_err(str::to_owned)?;
    if meta["schema"] != 1
        || meta["architecture"] != "paragraph-dual-v1"
        || meta["training_sha256"] != hash(TRAIN.as_bytes())
        || meta["parameters"] != c.parameters()
        || meta["vocab_sha256"] != hash(&serde_json::to_vec(&v).map_err(|e| e.to_string())?)
    {
        return Err("Checkpoint incompatible".into());
    }
    let b = read(root, id, "weights.f32le", c.parameters() * 4)?;
    if b.len() != c.parameters() * 4 || meta["weights_sha256"] != hash(&b) {
        return Err("Pesos corruptos".into());
    }
    let w: Vec<_> = b
        .chunks_exact(4)
        .map(|a| f32::from_le_bytes(a.try_into().unwrap()))
        .collect();
    if w.iter().any(|x| !x.is_finite()) {
        return Err("Pesos no finitos".into());
    }
    Ok((c, v, w))
}
pub fn train(root: &Path, steps: u64) -> Result<Value, String> {
    if !(1..=200000).contains(&steps) {
        return Err("Pasos 1..200000".into());
    }
    let started = Instant::now();
    let v = vocab()?;
    let m = index(&v);
    let c = config(&v);
    let train = examples(&m, TRAIN)?;
    let held = examples(&m, HELD)?;
    let mut w = lexical::initialize(c, 2026).map_err(str::to_owned)?;
    let mut g = vec![0.; w.len()];
    let mut acc = g.clone();
    let mut rng = Rng(71);
    let before = loss(c, &w, &held)?;
    let mut seen = vec![false; train.len()];
    for i in 0..steps {
        let rindex = (rng.next_u32() >> 8) as usize % train.len();
        seen[rindex] = true;
        let r = &train[rindex];
        let p = (rng.next_u32() >> 8) as usize % r.answer.len();
        lexical::loss_gradient(
            c,
            &w,
            &r.prompt,
            &history(&r.answer, p),
            r.answer[p],
            &mut g,
        )
        .map_err(str::to_owned)?;
        lexical::step(&mut w, &g, &mut acc, 0.08).map_err(str::to_owned)?;
        if i % 5000 == 4999 && w.iter().any(|a| !a.is_finite()) {
            return Err("Gradiente no finito".into());
        }
    }
    let report = exam(c, &w, &v)?;
    let after = loss(c, &w, &held)?;
    let id = format!(
        "para-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos()
    );
    let dir = scope(root, &id)?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let bytes: Vec<_> = w.iter().flat_map(|a| a.to_le_bytes()).collect();
    let meta = json!({"schema":1,"architecture":"paragraph-dual-v1","training_sha256":hash(TRAIN.as_bytes()),"weights_sha256":hash(&bytes),"vocab_sha256":hash(&serde_json::to_vec(&v).map_err(|e|e.to_string())?),"parameters":c.parameters(),"context":CONTEXT,"history":HISTORY,"dim":DIM,"steps":steps});
    super::super::write_new(
        &dir.join("checkpoint.json"),
        &serde_json::to_vec_pretty(&meta).map_err(|e| e.to_string())?,
    )?;
    super::super::write_new(&dir.join("weights.f32le"), &bytes)?;
    let (restored_c, restored_v, restored) = load(root, &id)?;
    if restored
        .iter()
        .zip(&w)
        .any(|(a, b)| a.to_bits() != b.to_bits())
        || exam(restored_c, &restored, &restored_v)? != report
    {
        return Err("No conserva el checkpoint".into());
    }
    let metrics = json!({"id":id,"parameters":c.parameters(),"vocab":v.len(),"context":CONTEXT,"history":HISTORY,"rows":train.len(),"sampled_rows":seen.iter().filter(|x|**x).count(),"steps":steps,"held_loss":{"before":before,"after":after},"exam":report,"checkpoint_roundtrip":true,"elapsed_ms":started.elapsed().as_millis(),"llm_calls":0,"backend":"Rust CPU"});
    super::super::write_new(
        &dir.join("metrics.json"),
        &serde_json::to_vec_pretty(&metrics).map_err(|e| e.to_string())?,
    )?;
    Ok(metrics)
}
pub fn evaluate_model(root: &Path, id: &str) -> Result<Value, String> {
    let (c, v, w) = load(root, id)?;
    let m = index(&v);
    let known: BTreeSet<_> = rows(TRAIN).map(|r| render(&tokenize(r[2]))).collect();
    let mut open = Vec::new();
    for (lang, q) in [
        ("es", "inventa una historia de un robot perdido en un faro"),
        ("es", "narra la amistad de una exploradora y un detective"),
        ("en", "invent a story about a robot lost in a lighthouse"),
        ("en", "tell a story about a detective who finds a plant"),
    ] {
        let (text, ended, tokens) = generate(c, &w, &v, &prompt(&m, lang, q)?)?;
        open.push(json!({"question":q,"text":text,"ended":ended,"tokens":tokens,"exact_training_answer":known.contains(&text)}));
    }
    Ok(json!({"exam":exam(c,&w,&v)?,"open_probes":open}))
}
fn ready(root: &Path) -> Result<(String, LexConfig, Vec<String>, Vec<f32>), String> {
    boddy_reader::plain_path(root, Path::new(DIR))?;
    let mut ids: Vec<_> = fs::read_dir(root.join(DIR))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink()))
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    ids.sort_unstable_by(|a, b| b.cmp(a));
    for id in ids.into_iter().take(12) {
        let Ok((c, v, w)) = load(root, &id) else {
            continue;
        };
        if exam(c, &w, &v)?["exact"].as_u64().unwrap_or(0) >= 8 {
            return Ok((id, c, v, w));
        }
    }
    Err("Ningún modelo de párrafos supera el examen 8/12".into())
}
/// Reject copied paragraphs unless the prompt is an exact known matching exercise.
fn appropriate(lang: &str, q: &str, text: &str, ended: bool) -> bool {
    if !ended || text.matches('.').count() < 2 {
        return false;
    }
    let normalized = render(&tokenize(q));
    let matching: Vec<_> = rows(TRAIN)
        .filter(|r| r[0] == lang && render(&tokenize(r[1])) == normalized)
        .map(|r| render(&tokenize(r[2])))
        .collect();
    let copied = rows(TRAIN).any(|r| render(&tokenize(r[2])) == text);
    if copied {
        return matching.iter().any(|t| t == text);
    }
    true
}
pub fn respond(root: &Path, q: &str, english: bool) -> Result<Value, String> {
    let (id, c, v, w) = ready(root)?;
    let (text, ended, tokens) = generate(
        c,
        &w,
        &v,
        &prompt(&index(&v), if english { "en" } else { "es" }, q)?,
    )?;
    if !appropriate(if english { "en" } else { "es" }, q, &text, ended) {
        return Err(
            "El borrador repitió material de entrenamiento ajeno a la solicitud o quedó incompleto"
                .into(),
        );
    }
    Ok(
        json!({"model":id,"text":text,"tokens":tokens,"ended":ended,"generated":true,"verified":false,"executed":false}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copied_unrelated_story_is_not_published() {
        let row = rows(TRAIN).next().unwrap();
        let answer = render(&tokenize(row[2]));
        assert!(appropriate(row[0], row[1], &answer, true));
        assert!(!appropriate(
            row[0],
            "inventa una historia de un robot perdido en un faro",
            &answer,
            true
        ));
        assert!(!appropriate(row[0], row[1], &answer, false));
        let r = rows(HELD).next().unwrap();
        assert!(appropriate(r[0], r[1], &render(&tokenize(r[2])), true));
    }
    #[test]
    fn held_disjoint_and_long_context() {
        let v = vocab().unwrap();
        let m = index(&v);
        let c = config(&v);
        assert!(c.validate().is_ok());
        let train = examples(&m, TRAIN).unwrap();
        let held = examples(&m, HELD).unwrap();
        assert_eq!(train.len(), 136);
        assert_eq!(held.len(), 12);
        assert!(held.iter().all(|r| r.answer.len() > 30));
        let known: BTreeSet<_> = train.iter().map(|r| r.answer.clone()).collect();
        assert!(held.iter().all(|r| !known.contains(&r.answer)));
        assert_eq!(history(&vec![0; 80], 75).len(), 64);
    }
}
