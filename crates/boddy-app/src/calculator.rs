//! Bounded integer calculator. Never executes source code or shell commands.
pub fn evaluate(question: &str) -> Option<Result<i64, &'static str>> {
    let q = question
        .trim()
        .trim_matches(|c: char| matches!(c, '¿' | '?' | '¡' | '!'))
        .trim()
        .to_lowercase();
    let body = [
        "cuánto es ",
        "cuanto es ",
        "sabes ",
        "calcula ",
        "resuelve ",
        "what is ",
        "calculate ",
        "solve ",
        "do you know ",
    ]
    .iter()
    .find_map(|prefix| q.strip_prefix(prefix))
    .unwrap_or(&q)
    .trim();
    if body.len() > 120
        || body.is_empty()
        || !body
            .bytes()
            .all(|b| b.is_ascii_digit() || b.is_ascii_whitespace() || b"+-*/()".contains(&b))
        || !body.bytes().any(|b| b"+-*/".contains(&b))
    {
        return None;
    }
    let compact: Vec<_> = body.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    // Whitespace may surround tokens but may not silently join distinct numbers.
    if body
        .split_whitespace()
        .collect::<Vec<_>>()
        .windows(2)
        .any(|w| {
            w[0].ends_with(|c: char| c.is_ascii_digit())
                && w[1].starts_with(|c: char| c.is_ascii_digit())
        })
    {
        return Some(Err("Expresión inválida"));
    }
    let mut p = Parser {
        bytes: &compact,
        i: 0,
    };
    Some(p.expr(0).and_then(|n| {
        if p.i == p.bytes.len() {
            Ok(n)
        } else {
            Err("Expresión inválida")
        }
    }))
}
struct Parser<'a> {
    bytes: &'a [u8],
    i: usize,
}
impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.i).copied()
    }
    fn take(&mut self, b: u8) -> bool {
        if self.peek() == Some(b) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn expr(&mut self, d: usize) -> Result<i64, &'static str> {
        let mut v = self.term(d)?;
        loop {
            if self.take(b'+') {
                v = v.checked_add(self.term(d)?).ok_or("Desbordamiento")?;
            } else if self.take(b'-') {
                v = v.checked_sub(self.term(d)?).ok_or("Desbordamiento")?;
            } else {
                return Ok(v);
            }
        }
    }
    fn term(&mut self, d: usize) -> Result<i64, &'static str> {
        let mut v = self.atom(d)?;
        loop {
            if self.take(b'*') {
                v = v.checked_mul(self.atom(d)?).ok_or("Desbordamiento")?;
            } else if self.take(b'/') {
                let rhs = self.atom(d)?;
                if rhs == 0 {
                    return Err("División entre cero");
                }
                if v.checked_rem(rhs).ok_or("Desbordamiento")? != 0 {
                    return Err("Por ahora solo calculo divisiones enteras exactas");
                }
                v = v.checked_div(rhs).ok_or("Desbordamiento")?;
            } else {
                return Ok(v);
            }
        }
    }
    fn atom(&mut self, d: usize) -> Result<i64, &'static str> {
        if d > 12 {
            return Err("Expresión demasiado anidada");
        }
        if self.take(b'-') {
            return self.atom(d + 1)?.checked_neg().ok_or("Desbordamiento");
        }
        if self.take(b'+') {
            return self.atom(d + 1);
        }
        if self.take(b'(') {
            let v = self.expr(d + 1)?;
            if !self.take(b')') {
                return Err("Falta paréntesis");
            }
            return Ok(v);
        }
        let mut v = 0i64;
        let start = self.i;
        while let Some(b) = self.peek().filter(|b| b.is_ascii_digit()) {
            self.i += 1;
            v = v
                .checked_mul(10)
                .and_then(|n| n.checked_add((b - b'0') as i64))
                .ok_or("Desbordamiento")?;
        }
        if start == self.i {
            Err("Falta número")
        } else {
            Ok(v)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::evaluate;
    #[test]
    fn exact_arithmetic_and_rejection() {
        for (q, n) in [
            ("¿Sabes 2 + 2?", 4),
            ("What is 7*8?", 56),
            ("calcula (8+4)*3-5", 31),
            ("17-2*8", 1),
            ("(-8+2)/3", -2),
            ("3--5", 8),
        ] {
            assert_eq!(evaluate(q), Some(Ok(n)));
        }
        assert!(evaluate("1/0").unwrap().is_err());
        assert!(evaluate("5/2").unwrap().is_err());
        assert!(evaluate("999999999999999999999+1").unwrap().is_err());
        assert!(evaluate("1 2+3").unwrap().is_err());
        assert!(evaluate("2 + 2; calc").is_none());
        assert!(evaluate("hola").is_none());
    }
}
