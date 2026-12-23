//! Composición de dos pasos de código a partir de selecciones cerradas.
//! El host verifica semántica de las operaciones elegidas, no la intención humana.
use super::position_student::select_natural;
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

fn rust_oracle(expr: &str, a: i32, b: i32) -> Option<i32> {
    let (a, b) = (i64::from(a), i64::from(b));
    let r = match expr {
        "a.checked_add(b)" => a + b,
        "a.checked_sub(b)" => a - b,
        "a.checked_mul(b)" => a * b,
        "a.checked_div(b)" if b != 0 => a / b,
        "a.checked_rem(b)" if b != 0 => {
            if a == i64::from(i32::MIN) && b == -1 {
                return None;
            }
            a % b
        }
        "a.checked_abs()" => a.abs(),
        _ => return None,
    };
    i32::try_from(r).ok()
}
fn gcd(mut a: i128, mut b: i128) -> i128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a.abs()
}
fn python_oracle(expr: &str, a: i128, b: i128) -> Option<i128> {
    match expr {
        "gcd(a, b)" => Some(gcd(a, b)),
        "lcm(a, b)" => {
            if a == 0 || b == 0 {
                Some(0)
            } else {
                a.checked_mul(b)?.checked_div(gcd(a, b))?.checked_abs()
            }
        }
        "isqrt(a)" if (0..=1_000_000_000).contains(&a) => {
            let mut lo = 0i128;
            let mut hi = a + 1;
            while hi - lo > 1 {
                let mid = (lo + hi) / 2;
                if mid * mid <= a {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            Some(lo)
        }
        "abs(a - b)" => a.checked_sub(b)?.checked_abs(),
        "a * a" => a.checked_mul(a),
        "pow(a, b)" => a
            .checked_pow(u32::try_from(b).ok()?.min(32))
            .filter(|_| b <= 32),
        _ => None,
    }
}
pub(super) fn executable(name: &str) -> Result<PathBuf, String> {
    std::env::split_paths(&std::env::var_os("PATH").ok_or("PATH ausente")?)
        .filter(|p| p.is_absolute())
        .map(|p| p.join(name))
        .find(|p| p.is_file())
        .ok_or_else(|| format!("No se encontró {name}"))
}
fn build(lang: &str, first: &str, second: &str) -> Result<(String, String), String> {
    if !super::natural::candidates(lang).any(|s| s == first)
        || !super::natural::candidates(lang).any(|s| s == second)
    {
        return Err("Expresión no autorizada".into());
    }
    let mut expected = String::new();
    if lang == "rust" {
        let mut code =
            format!("fn solve(a:i32,b:i32)->Option<i32>{{let a={first}?;{second}}}\nfn main(){{\n");
        for (a, b) in [
            (12, 4),
            (6, 2),
            (0, 3),
            (15, 0),
            (i32::MAX, 1),
            (i32::MIN, -1),
        ] {
            code.push_str(&format!("println!(\"{{:?}}\",solve({a},{b}));\n"));
            let result = rust_oracle(first, a, b).and_then(|v| rust_oracle(second, v, b));
            expected.push_str(&format!("{result:?}\n"));
        }
        code.push_str("}\n");
        Ok((code, expected))
    } else if lang == "python" {
        let mut code=format!("from math import gcd, lcm, isqrt\ndef solve(a,b):\n    a = {first}\n    return {second}\n");
        for (a, b) in [(6, 2), (0, 3), (12, 4), (15, 1), (1, 0), (9, 2)] {
            code.push_str(&format!("print(solve({a},{b}))\n"));
            let result = python_oracle(first, a, b)
                .and_then(|v| python_oracle(second, v, b))
                .ok_or("Oráculo Python fuera de dominio")?;
            expected.push_str(&format!("{result}\n"));
        }
        Ok((code, expected))
    } else {
        Err("Solo Rust y Python".into())
    }
}

pub fn compose(
    root: &Path,
    model: &str,
    question1: &str,
    question2: &str,
) -> Result<Value, String> {
    let language = question1.split_whitespace().next().ok_or("Falta idioma")?;
    if !matches!(language, "rust" | "python")
        || question2.split_whitespace().next() != Some(language)
    {
        return Err("Se requieren dos operaciones en el mismo idioma".into());
    }
    let first = select_natural(root, model, question1)?;
    let second = select_natural(root, model, question2)?;
    let x = first["candidate"]
        .as_str()
        .ok_or("Primera selección ausente")?;
    let y = second["candidate"]
        .as_str()
        .ok_or("Segunda selección ausente")?;
    let (program, expected) = build(language, x, y)?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let rel = format!("data/distillation/compose-run-{nonce}");
    boddy_reader::plain_path(root, Path::new(&rel))?;
    let dir = root.join(&rel);
    fs::create_dir(&dir).map_err(|e| e.to_string())?;
    let source = dir.join(if language == "rust" {
        "lesson.rs"
    } else {
        "lesson.py"
    });
    super::write_new(&source, program.as_bytes())?;
    let out = if language == "rust" {
        let bin = dir.join(if cfg!(windows) {
            "lesson.exe"
        } else {
            "lesson"
        });
        let c = Command::new(executable(if cfg!(windows) {
            "rustc.exe"
        } else {
            "rustc"
        })?)
        .current_dir(&dir)
        .env("RUSTUP_AUTO_INSTALL", "0")
        .env_remove("RUSTUP_TOOLCHAIN")
        .args(["--edition=2021", "--crate-name", "boddy_composed"])
        .arg(&source)
        .arg("-o")
        .arg(&bin)
        .output()
        .map_err(|e| e.to_string())?;
        if !c.status.success() {
            return Err("Compilador rechazó la composición".into());
        }
        Command::new(bin)
            .current_dir(&dir)
            .output()
            .map_err(|e| e.to_string())?
    } else {
        Command::new(executable(if cfg!(windows) {
            "python.exe"
        } else {
            "python3"
        })?)
        .current_dir(&dir)
        .args(["-I", "-S"])
        .arg(&source)
        .output()
        .map_err(|e| e.to_string())?
    };
    let actual = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    let verified = out.status.success() && out.stderr.is_empty() && actual == expected;
    let report = json!({"model":model,"language":language,"questions":[question1,question2],
        "operations":[x,y],"program":program,"expected":expected,"actual":actual,"cases":expected.lines().count(),
        "passed":verified,"intent_verified":false,"source":rel,"model_generated_free_text":false,
        "method":"composición tipada de operaciones elegidas por pesos propios; pruebas de ejecución independientes"});
    super::write_new(
        &dir.join("report.json"),
        &serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?,
    )?;
    Ok(report)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn two_step_oracles_and_grammar() {
        assert_eq!(rust_oracle("a.checked_rem(b)", i32::MIN, -1), None);
        assert_eq!(rust_oracle("a.checked_mul(b)", i32::MAX, 2), None);
        assert_eq!(python_oracle("isqrt(a)", 15, 0), Some(3));
        assert_eq!(python_oracle("lcm(a, b)", 6, 4), Some(12));
        assert!(build("rust", "std::process::exit(0)", "a.checked_add(b)").is_err());
        let (code, out) = build("rust", "a.checked_sub(b)", "a.checked_abs()").unwrap();
        assert!(code.contains("a.checked_sub(b)?"));
        assert_eq!(out.lines().count(), 6);
    }
}
