//! Lossless byte BPE. Deterministic learned pair merges; UTF-8 fallback is always available.
use alloc::{collections::BTreeMap, string::String, vec::Vec};

pub const BASE: u32 = 256;
pub const MAX_MERGES: usize = 8192;
const MAX_DOC: usize = 256 * 1024;
const MAX_CORPUS: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bpe {
    merges: Vec<(u32, u32)>,
    ranks: BTreeMap<(u32, u32), u32>,
    lengths: Vec<usize>,
}
impl Bpe {
    pub fn from_merges(merges: Vec<(u32, u32)>) -> Result<Self, &'static str> {
        if merges.len() > MAX_MERGES {
            return Err("Demasiadas fusiones");
        }
        let mut ranks = BTreeMap::new();
        let mut lengths = alloc::vec![1;BASE as usize];
        for (i, &(a, b)) in merges.iter().enumerate() {
            let id = BASE + i as u32;
            if a >= id || b >= id || ranks.insert((a, b), id).is_some() {
                return Err("Fusión inválida");
            }
            let len = lengths[a as usize] + lengths[b as usize];
            if len > MAX_DOC {
                return Err("Token demasiado largo");
            }
            lengths.push(len);
        }
        Ok(Self {
            merges,
            ranks,
            lengths,
        })
    }
    pub fn vocab(&self) -> usize {
        BASE as usize + self.merges.len()
    }
    pub fn merges(&self) -> &[(u32, u32)] {
        &self.merges
    }
    pub fn train(texts: &[&str], limit: usize) -> Result<Self, &'static str> {
        if limit > MAX_MERGES
            || texts.is_empty()
            || texts.iter().any(|t| t.len() > MAX_DOC)
            || !texts
                .iter()
                .try_fold(0usize, |n, t| n.checked_add(t.len()))
                .is_some_and(|n| n <= MAX_CORPUS)
        {
            return Err("Corpus fuera de presupuesto");
        }
        // Count identical segments once. Do not merge across a word, digit,
        // whitespace or punctuation boundary (small corpora otherwise memorize sentences).
        let mut docs = BTreeMap::<Vec<u32>, usize>::new();
        for text in texts {
            for seg in segments(text) {
                let bytes = seg.bytes().map(u32::from).collect();
                *docs.entry(bytes).or_default() += 1;
            }
        }
        let mut merges = Vec::new();
        for _ in 0..limit {
            let mut counts = BTreeMap::<(u32, u32), usize>::new();
            for (doc, frequency) in &docs {
                for pair in doc.windows(2) {
                    *counts.entry((pair[0], pair[1])).or_default() += frequency;
                }
            }
            let Some((&pair, &count)) = counts
                .iter()
                .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
            else {
                break;
            };
            if count < 2 {
                break;
            }
            let id = BASE + merges.len() as u32;
            merges.push(pair);
            let mut next = BTreeMap::new();
            for (doc, frequency) in docs {
                *next.entry(merge(&doc, pair, id)).or_default() += frequency;
            }
            docs = next;
        }
        Self::from_merges(merges)
    }
    pub fn encode(&self, text: &str) -> Result<Vec<u32>, &'static str> {
        if text.len() > MAX_DOC {
            return Err("Texto fuera de presupuesto");
        }
        let mut all = Vec::new();
        for seg in segments(text) {
            let mut ids: Vec<u32> = seg.bytes().map(u32::from).collect();
            loop {
                let best = ids
                    .windows(2)
                    .filter_map(|p| self.ranks.get(&(p[0], p[1])).map(|id| ((p[0], p[1]), *id)))
                    .min_by_key(|x| x.1);
                let Some((pair, id)) = best else {
                    break;
                };
                ids = merge(&ids, pair, id);
            }
            all.extend(ids);
        }
        Ok(all)
    }
    pub fn decode(&self, ids: &[u32]) -> Result<String, &'static str> {
        let mut size = 0usize;
        for &id in ids {
            size = size
                .checked_add(
                    *self
                        .lengths
                        .get(id as usize)
                        .ok_or("Token fuera del vocabulario")?,
                )
                .ok_or("Salida excesiva")?;
            if size > MAX_DOC {
                return Err("Salida excesiva");
            }
        }
        let mut out = Vec::with_capacity(size);
        let mut stack = Vec::new();
        for &id in ids {
            stack.push(id);
            while let Some(t) = stack.pop() {
                if t < BASE {
                    out.push(t as u8);
                } else {
                    let (a, b) = self.merges[(t - BASE) as usize];
                    stack.push(b);
                    stack.push(a);
                }
            }
        }
        String::from_utf8(out).map_err(|_| "UTF-8 inválido")
    }
}
fn segments(text: &str) -> Vec<&str> {
    let class = |c: char| {
        if c.is_whitespace() {
            0
        } else if c.is_alphabetic() || c == '_' {
            1
        } else if c.is_numeric() {
            2
        } else {
            3
        }
    };
    let mut ret = Vec::new();
    let mut start = 0;
    let mut prev = None;
    for (i, c) in text.char_indices() {
        let k = class(c);
        if prev.is_some_and(|p| p != k) {
            ret.push(&text[start..i]);
            start = i;
        }
        prev = Some(k);
    }
    if start < text.len() {
        ret.push(&text[start..]);
    }
    ret
}
fn merge(ids: &[u32], pair: (u32, u32), id: u32) -> Vec<u32> {
    let mut out = Vec::with_capacity(ids.len());
    let mut i = 0;
    while i < ids.len() {
        if i + 1 < ids.len() && (ids[i], ids[i + 1]) == pair {
            out.push(id);
            i += 2;
        } else {
            out.push(ids[i]);
            i += 1;
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_reversible_unseen_utf8_and_code() {
        let a = Bpe::train(
            &[
                "hola mundo hola mundo",
                "hello world hello world",
                "fn main() { println!(\"Hola mundo\"); }",
            ],
            64,
        )
        .unwrap();
        let b = Bpe::train(
            &[
                "hola mundo hola mundo",
                "hello world hello world",
                "fn main() { println!(\"Hola mundo\"); }",
            ],
            64,
        )
        .unwrap();
        assert_eq!(a, b);
        assert_eq!(Bpe::from_merges(a.merges().to_vec()).unwrap(), a);
        for s in [
            "",
            "你好 🦀 música\r\n",
            "¿Cómo estás?",
            "fn main() {\n    println!(\"Hola, Lía\");\n}",
            "print('¡Hola!')",
        ] {
            assert_eq!(a.decode(&a.encode(s).unwrap()).unwrap(), s);
        }
        assert!(a.encode("hola mundo").unwrap().len() < 10);
        assert!(Bpe::from_merges(alloc::vec![(256, 0)]).is_err());
        assert!(a.decode(&[99999]).is_err());
        assert!(a.decode(&[255]).is_err());
    }
    #[test]
    fn boundaries_and_repeated_pairs() {
        let a = Bpe::train(&["aaaa", "bbbb"], 1).unwrap();
        assert_eq!(a.merges(), &[(97, 97)]);
        assert_eq!(a.encode("aaaa").unwrap(), alloc::vec![256, 256]);
        assert_eq!(a.decode(&[256, 256]).unwrap(), "aaaa");
        let a = Bpe::train(&["a", "b"], 10).unwrap();
        assert_eq!(a.vocab(), 256);
    }
}
