//! Human-readable, deliberately controlled propositional notation.
//! Quoted atoms separate semantics from the grammar; never calls a model.
use serde_json::{json, Value};
struct Parser<'a> {
    s: &'a str,
    atoms: Vec<String>,
    nodes: usize,
}
impl<'a> Parser<'a> {
    fn take(&mut self, token: &str) -> bool {
        self.s = self.s.trim_start();
        let Some(rest) = self.s.strip_prefix(token) else {
            return false;
        };
        if token.chars().last().is_some_and(char::is_alphanumeric)
            && rest.chars().next().is_some_and(char::is_alphanumeric)
        {
            return false;
        }
        self.s = rest;
        true
    }
    fn one(&mut self, depth: usize) -> Result<Value, String> {
        self.nodes += 1;
        if depth > 10 || self.nodes > 80 {
            return Err("limite de complejidad".into());
        }
        if self.take("no") || self.take("not") {
            return Ok(json!(["not", self.one(depth + 1)?]));
        }
        if self.take("si") || self.take("if") {
            let a = self.expression(depth + 1)?;
            if !(self.take("entonces") || self.take("then")) {
                return Err("falta entonces/then".into());
            }
            let b = self.expression(depth + 1)?;
            return Ok(json!(["implies", a, b]));
        }
        if self.take("(") {
            let x = self.expression(depth + 1)?;
            if !self.take(")") {
                return Err("falta parentesis".into());
            }
            return Ok(x);
        }
        self.s = self.s.trim_start();
        let rest = self
            .s
            .strip_prefix('"')
            .ok_or("cada proposicion va entre comillas dobles")?;
        let end = rest.find('"').ok_or("comillas sin cerrar")?;
        let atom = &rest[..end];
        if atom.is_empty() || atom.len() > 120 || atom.chars().any(|c| c.is_control() || c == '\\')
        {
            return Err("proposicion invalida".into());
        }
        self.s = &rest[end + 1..];
        let i = if let Some(i) = self.atoms.iter().position(|s| s == atom) {
            i
        } else {
            if self.atoms.len() >= 12 {
                return Err("demasiadas proposiciones".into());
            }
            let i = self.atoms.len();
            self.atoms.push(atom.into());
            i
        };
        Ok(json!(char::from(b'A' + i as u8).to_string()))
    }
    fn expression(&mut self, depth: usize) -> Result<Value, String> {
        let a = self.one(depth)?;
        // At most one binary operation per branch. Parentheses are required to
        // disambiguate compound expressions; do not invent precedence.
        let op = if self.take("si y solo si") || self.take("iff") {
            "iff"
        } else if self.take("y") || self.take("and") {
            "and"
        } else if self.take("xor") {
            "xor"
        } else if self.take("o") || self.take("or") {
            "or"
        } else {
            return Ok(a);
        };
        Ok(json!([op, a, self.one(depth + 1)?]))
    }
}
pub(super) fn parse(input: &str) -> Result<Value, String> {
    if input.len() > 1500 {
        return Err("entrada demasiado larga".into());
    }
    let normalized = input.trim().trim_end_matches('?');
    let mut p = Parser {
        s: normalized,
        atoms: Vec::new(),
        nodes: 0,
    };
    let mut premises = Vec::new();
    loop {
        // Semicolons delimit explicit premises; the last starts with ? or ¿.
        if p.take("¿") || p.take("?") {
            let conclusion = p.expression(0)?;
            if !p.s.trim().is_empty() {
                return Err("texto sobrante en conclusion".into());
            }
            return Ok(json!({"atoms":p.atoms,"premises":premises,"conclusion":conclusion}));
        }
        if premises.len() >= 12 {
            return Err("demasiadas premisas".into());
        }
        premises.push(p.expression(0)?);
        if !p.take(";") {
            return Err("separa premisas con ; y comienza la conclusion con ¿ o ?".into());
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bilingual() {
        for (s, want) in [
            (
                r#"si "llueve" entonces "mojado"; "mojado"; ¿"llueve"?"#,
                "undetermined",
            ),
            (
                r#"if "sensor" then "light"; not "light"; ?not "sensor""#,
                "entailed",
            ),
            (r#""p" y no "p"; ¿"q"?"#, "inconsistent"),
            (r#""red" xor "blue"; "red"; ?"blue""#, "refuted"),
            (r#"si ("a" o "b") entonces "c"; "b"; ¿"c"?"#, "entailed"),
            (r#""x" iff "y"; "y" iff "z"; ?"x" iff "z""#, "entailed"),
        ] {
            let f = parse(s).unwrap();
            assert_eq!(
                super::super::solve(&f.to_string())["proof"]["verdict"],
                want
            );
        }
    }
    #[test]
    fn ambiguity_and_limits() {
        for bad in [
            r#""a" y "b" o "c"; ?"d""#,
            r#"si "a" "b"; ?"c""#,
            r#""a"; "b""#,
            r#""a"; ?"b" extra"#,
        ] {
            assert!(parse(bad).is_err())
        }
    }
}
