//! Deterministic retrieval of a literal sentence from supplied evidence.
//! A matching sentence is not an exact answer or semantic proof.
use std::collections::{BTreeMap, BTreeSet};
const STOP:&str="que quien quienes cual cuales cuanto cuantos cuanta cuantas cuando donde como por para con sin del las los una uno unos unas el la de en es son se al fue eran what which where who when how why the a an of in on to is are was were did does do for and or from by with as";
fn terms(s: &str) -> BTreeSet<String> {
    let folded: String = s
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            'ñ' => 'n',
            _ => c,
        })
        .collect();
    folded
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| w.chars().count() >= 3 && !STOP.split_whitespace().any(|x| x == *w))
        .map(str::to_owned)
        .collect()
}
fn sentences(s: &str) -> Vec<&str> {
    let mut result = Vec::new();
    let mut start = 0;
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        let end = i + c.len_utf8();
        if c == '\n'
            || (matches!(c, '.' | '!' | '?') && it.peek().map_or(true, |(_, n)| n.is_whitespace()))
        {
            let sentence = s[start..end].trim();
            if !sentence.is_empty() {
                result.push(sentence)
            }
            start = end;
        }
    }
    if start < s.len() {
        let x = s[start..].trim();
        if !x.is_empty() {
            result.push(x)
        }
    }
    result
}
pub fn select<'a>(q: &str, context: &'a str) -> Option<&'a str> {
    let ss = sentences(context);
    let words = terms(q);
    if words.is_empty() || ss.len() > 128 {
        return None;
    }
    let mut df = BTreeMap::<String, usize>::new();
    let docs: Vec<_> = ss.iter().map(|s| terms(s)).collect();
    for doc in &docs {
        for w in doc {
            *df.entry(w.clone()).or_default() += 1;
        }
    }
    let mut best = None::<(f64, usize, usize)>;
    for (i, doc) in docs.iter().enumerate() {
        let overlaps: Vec<_> = words.intersection(doc).collect();
        if overlaps.is_empty() {
            continue;
        }
        let score = overlaps
            .iter()
            .map(|w| 1.0 + ((1 + docs.len()) as f64 / (1 + df[*w]) as f64).ln())
            .sum::<f64>()
            / (1.0 + 0.015 * doc.len() as f64);
        if best.map_or(true, |(r, n, _)| {
            score > r || (score == r && overlaps.len() > n)
        }) {
            best = Some((score, overlaps.len(), i));
        }
    }
    best.map(|(_, _, i)| ss[i])
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn literal_and_abstention() {
        assert_eq!(
            select(
                "¿De qué material es el casco?",
                "El casco es de cobre. La puerta es de madera."
            ),
            Some("El casco es de cobre.")
        );
        assert_eq!(
            select(
                "Where is the archive?",
                "The archive is in Lima. The switch is green."
            ),
            Some("The archive is in Lima.")
        );
        assert_eq!(select("¿Cuál es la fecha?", "El casco es de cobre."), None);
    }
}
