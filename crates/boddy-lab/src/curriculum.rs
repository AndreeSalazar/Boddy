//! Escuela v2: Rust seguro y matemática Python. El profesor nunca ejecuta código.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

const TEACHER: &str = "qwen2.5-coder-7b";
const SCOPE: &str = "data/distillation";
type Case = (i32, i32, &'static str);
struct Task {
    id: &'static str,
    goal: &'static str,
    expr: &'static str,
    rust: bool,
    cases: &'static [Case],
}
const TASKS: [Task; 12] = [
    Task {
        id: "suma_segura",
        goal: "Rust: suma i32 con Option y desbordamiento comprobado",
        expr: "a.checked_add(b)",
        rust: true,
        cases: &[
            (7, 12, "Some(19)"),
            (-8, 11, "Some(3)"),
            (i32::MAX, 1, "None"),
            (i32::MIN, -1, "None"),
        ],
    },
    Task {
        id: "resta_segura",
        goal: "Rust: resta b de a i32 con Option, sin desbordar",
        expr: "a.checked_sub(b)",
        rust: true,
        cases: &[
            (2, 3, "Some(-1)"),
            (-4, 9, "Some(-13)"),
            (i32::MIN, 1, "None"),
            (i32::MAX, -1, "None"),
        ],
    },
    Task {
        id: "producto_seguro",
        goal: "Rust: producto i32 con Option, sin desbordar",
        expr: "a.checked_mul(b)",
        rust: true,
        cases: &[
            (9, -6, "Some(-54)"),
            (0, i32::MIN, "Some(0)"),
            (46341, 46341, "None"),
            (i32::MIN, -1, "None"),
        ],
    },
    Task {
        id: "division_segura",
        goal: "Rust: división entera a / b comprobada, devuelve Option",
        expr: "a.checked_div(b)",
        rust: true,
        cases: &[
            (11, 3, "Some(3)"),
            (-11, 3, "Some(-3)"),
            (1, 0, "None"),
            (i32::MIN, -1, "None"),
        ],
    },
    Task {
        id: "resto_seguro",
        goal: "Rust: resto a % b comprobado, devuelve Option",
        expr: "a.checked_rem(b)",
        rust: true,
        cases: &[
            (11, 3, "Some(2)"),
            (-11, 3, "Some(-2)"),
            (1, 0, "None"),
            (i32::MIN, -1, "None"),
        ],
    },
    Task {
        id: "absoluto_seguro",
        goal: "Rust: valor absoluto de a i32 comprobado, devuelve Option",
        expr: "a.checked_abs()",
        rust: true,
        cases: &[
            (-7, 0, "Some(7)"),
            (0, 5, "Some(0)"),
            (i32::MAX, 1, "Some(2147483647)"),
            (i32::MIN, 0, "None"),
        ],
    },
    Task {
        id: "maximo_comun_divisor",
        goal: "Python: máximo común divisor no negativo de a y b; usa gcd importada de math",
        expr: "gcd(a, b)",
        rust: false,
        cases: &[(48, 18, "6"), (-48, 18, "6"), (0, 7, "7"), (0, 0, "0")],
    },
    Task {
        id: "minimo_comun_multiplo",
        goal: "Python: mínimo común múltiplo no negativo de a y b; usa lcm importada de math",
        expr: "lcm(a, b)",
        rust: false,
        cases: &[(4, 6, "12"), (-9, 6, "18"), (0, 7, "0"), (13, 17, "221")],
    },
    Task {
        id: "raiz_entera",
        goal: "Python: raíz cuadrada entera piso de a no negativo; usa isqrt importada de math",
        expr: "isqrt(a)",
        rust: false,
        cases: &[(0, 1, "0"), (15, 2, "3"), (16, 5, "4"), (9999, 0, "99")],
    },
    Task {
        id: "distancia_absoluta",
        goal: "Python: distancia absoluta entre enteros a y b; usa abs",
        expr: "abs(a - b)",
        rust: false,
        cases: &[
            (2, 8, "6"),
            (-9, 3, "12"),
            (5, 5, "0"),
            (i32::MIN, i32::MAX, "4294967295"),
        ],
    },
    Task {
        id: "cuadrado",
        goal: "Python: cuadrado de a usando multiplicación",
        expr: "a * a",
        rust: false,
        cases: &[
            (4, 9, "16"),
            (-7, 2, "49"),
            (0, 6, "0"),
            (50000, 1, "2500000000"),
        ],
    },
    Task {
        id: "potencia_entera",
        goal: "Python: potencia a a la b usando pow, b no negativo pequeño",
        expr: "pow(a, b)",
        rust: false,
        cases: &[(2, 10, "1024"), (-3, 3, "-27"), (0, 0, "1"), (5, 2, "25")],
    },
];
fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn compact(s: &str) -> String {
    s.chars().filter(|c| !c.is_ascii_whitespace()).collect()
}
pub fn prompt() -> String {
    let instructions="Devuelve exclusivamente un objeto JSON con las 12 claves y valores string. Expresiones Rust i32: usa solo métodos checked_add, checked_sub, checked_mul, checked_div, checked_rem, checked_abs de a, con b cuando corresponda. Python: gcd, lcm, isqrt están importadas de math; usa abs, multiplicación o pow según el objetivo. Sin funciones completas, if, let, import, Markdown ni comentarios. Elige exactamente una de estas expresiones por tarea, sin adornos: isqrt(a); a.checked_rem(b); pow(a, b); a.checked_add(b); abs(a - b); a.checked_abs(); a.checked_sub(b); gcd(a, b); a * a; a.checked_mul(b); lcm(a, b); a.checked_div(b).";
    let tasks = TASKS
        .iter()
        .map(|t| format!("{}: {}", t.id, t.goal))
        .collect::<Vec<_>>()
        .join("\n");
    format!("{instructions}\n{tasks}")
}
fn answers(reply: &Value) -> Result<Vec<&'static str>, String> {
    if reply["model_id"] != TEACHER
        || reply["backend"] != "local-llama-cpp"
        || reply["finish_reason"] != "stop"
    {
        return Err("Profesor incorrecto o respuesta truncada".into());
    }
    let raw = reply["content"]
        .as_str()
        .filter(|s| s.len() <= 8192)
        .ok_or("Respuesta ausente")?;
    let v: Value = serde_json::from_str(raw).map_err(|_| "JSON de profesor inválido")?;
    let object = v
        .as_object()
        .filter(|o| o.len() == TASKS.len())
        .ok_or("Se requieren doce respuestas")?;
    TASKS
        .iter()
        .map(|t| {
            let value = object
                .get(t.id)
                .and_then(Value::as_str)
                .filter(|s| s.len() <= 64)
                .ok_or("Expresión ausente")?;
            if compact(value) != compact(t.expr) {
                return Err(format!(
                    "{}: expresión incorrecta o fuera de la gramática permitida.",
                    t.id
                ));
            }
            // Solo se ejecuta la forma canónica conocida, nunca texto arbitrario.
            Ok(t.expr)
        })
        .collect()
}
fn scope(root: &Path, id: &str) -> Result<PathBuf, String> {
    if !id
        .strip_prefix("distill2-")
        .is_some_and(|s| !s.is_empty() && s.len() <= 30 && s.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("ID currículo v2 inválido".into());
    }
    let rel = Path::new(SCOPE).join(id);
    boddy_reader::plain_path(root, &rel)?;
    Ok(root.join(rel))
}
fn executable(name: &str) -> Result<PathBuf, String> {
    let path = std::env::var_os("PATH").ok_or("PATH ausente")?;
    std::env::split_paths(&path)
        .filter(|p| p.is_absolute())
        .map(|p| p.join(name))
        .find(|p| p.is_file())
        .ok_or_else(|| format!("No se encontró {name} instalado"))
}
fn source(exprs: &[&str], rust: bool) -> (String, String) {
    let mut code = if rust {
        String::new()
    } else {
        "from math import gcd, lcm, isqrt\n".to_string()
    };
    let mut main = String::new();
    let mut expected = String::new();
    for (t, expr) in TASKS.iter().zip(exprs).filter(|(t, _)| t.rust == rust) {
        if rust {
            code.push_str(&format!(
                "fn {}(a:i32,b:i32)->Option<i32>{{let _=b;{expr}}}\n",
                t.id
            ));
        } else {
            code.push_str(&format!("def {}(a,b):\n    return {expr}\n", t.id));
        }
        for (a, b, result) in t.cases {
            if rust {
                main.push_str(&format!("println!(\"{{:?}}\",{}({a},{b}));\n", t.id));
            } else {
                main.push_str(&format!("print({}({a},{b}))\n", t.id));
            }
            expected.push_str(result);
            expected.push('\n');
        }
    }
    if rust {
        code.push_str("fn main(){\n");
        code.push_str(&main);
        code.push_str("}\n");
    } else {
        code.push_str(&main);
    }
    (code, expected)
}
fn actual(root: &Path, dir: &Path, exprs: &[&str]) -> Result<Value, String> {
    let (rust, expected_rust) = source(exprs, true);
    let (python, expected_python) = source(exprs, false);
    let rs = dir.join("lesson.rs");
    let py = dir.join("lesson.py");
    super::write_new(&rs, rust.as_bytes())?;
    super::write_new(&py, python.as_bytes())?;
    let binary = dir.join(if cfg!(windows) {
        "lesson.exe"
    } else {
        "lesson"
    });
    let compiler = executable(if cfg!(windows) { "rustc.exe" } else { "rustc" })?;
    let compiled = Command::new(compiler)
        .current_dir(dir)
        .env("RUSTUP_AUTO_INSTALL", "0")
        .env_remove("RUSTUP_TOOLCHAIN")
        .args(["--edition=2021", "--crate-name", "boddy_curriculum"])
        .arg(&rs)
        .arg("-o")
        .arg(&binary)
        .output()
        .map_err(|e| e.to_string())?;
    if !compiled.status.success() {
        return Err(format!(
            "rustc rechazó el programa: {}",
            String::from_utf8_lossy(&compiled.stderr)
                .chars()
                .take(400)
                .collect::<String>()
        ));
    }
    let r = Command::new(binary)
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    let interpreter = executable(if cfg!(windows) {
        "python.exe"
    } else {
        "python3"
    })?;
    let p = Command::new(interpreter)
        .current_dir(dir)
        .args(["-I", "-S"])
        .arg(&py)
        .output()
        .map_err(|e| e.to_string())?;
    let text = |b: &[u8]| String::from_utf8_lossy(b).replace("\r\n", "\n");
    let rust_out = text(&r.stdout);
    let python_out = text(&p.stdout);
    if !r.status.success()
        || !p.status.success()
        || !r.stderr.is_empty()
        || !p.stderr.is_empty()
        || rust_out != expected_rust
        || python_out != expected_python
    {
        return Err("El oráculo independiente de Rust/Python rechazó el programa.".into());
    }
    let path = dir
        .strip_prefix(root)
        .map_err(|_| "Evidencia fuera de raíz")?
        .to_string_lossy()
        .replace('\\', "/");
    Ok(
        json!({"rust_cases":24,"python_cases":24,"rust_stdout":rust_out,"python_stdout":python_out,"run_path":path}),
    )
}
fn packet(base_id: &str, base: &Value, reply: &Value, proof: &Value) -> Result<Value, String> {
    let exprs = answers(reply)?;
    let (_, expected_rust) = source(&exprs, true);
    let (_, expected_python) = source(&exprs, false);
    if proof["rust_cases"] != 24
        || proof["python_cases"] != 24
        || proof["rust_stdout"] != expected_rust
        || proof["python_stdout"] != expected_python
    {
        return Err("Evidencia del oráculo alterada o incompleta".into());
    }
    let mut corpus = base["training_text"]
        .as_str()
        .ok_or("Corpus base ausente")?
        .to_string();
    for (t, expr) in TASKS.iter().zip(exprs) {
        let lang = if t.rust { "rust" } else { "python" };
        for start in ["objetivo", "funcion", "calcular", "resolver"] {
            corpus.push_str(&format!("{start} {lang} {}: {expr}\n", t.id));
        }
    }
    Ok(
        json!({"schema":2,"teacher_model":TEACHER,"teacher_license":"Apache-2.0","teacher_response":reply["content"],"teacher_usage":reply["usage"],
        "base_id":base_id,"base_sha256":base["training_sha256"],"proof":proof,"positions":32,"passed":TASKS.len(),
        "training_text":corpus,"training_sha256":sha(corpus.as_bytes()),"rows":72,"pretrained_weights":null}),
    )
}
pub fn save(root: &Path, base_id: &str, reply: &Value) -> Result<Value, String> {
    let base = super::distillation::read(root, base_id)?;
    let exprs = answers(reply)?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let run_rel = format!("{SCOPE}/curriculum-run-{nonce}");
    boddy_reader::plain_path(root, Path::new(&run_rel))?;
    let run = root.join(run_rel);
    fs::create_dir(&run).map_err(|e| e.to_string())?;
    let proof = actual(root, &run, &exprs)?;
    let data = packet(base_id, &base, reply, &proof)?;
    let id = format!("distill2-{nonce}");
    let dir = scope(root, &id)?;
    fs::create_dir(&dir).map_err(|e| e.to_string())?;
    super::write_new(
        &dir.join("dataset.json"),
        &serde_json::to_vec_pretty(&data).map_err(|e| e.to_string())?,
    )?;
    Ok(
        json!({"id":id,"teacher":TEACHER,"new_expressions":12,"rust_cases":24,"python_cases":24,
        "training_rows":72,"previous_expressions":6,"training_sha256":data["training_sha256"],"proof":proof["run_path"],"weights_updated":false}),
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
        return Err("Currículo demasiado grande".into());
    }
    let saved: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let base_id = saved["base_id"].as_str().ok_or("Corpus base ausente")?;
    let base = super::distillation::read(root, base_id)?;
    let rebuilt = packet(
        base_id,
        &base,
        &json!({"model_id":TEACHER,"backend":"local-llama-cpp","finish_reason":"stop","content":saved["teacher_response"],"usage":saved["teacher_usage"]}),
        &saved["proof"],
    )?;
    if saved != rebuilt {
        return Err("Currículo v2 alterado".into());
    }
    Ok(saved)
}
pub(super) fn held() -> Vec<(String, &'static str)> {
    TASKS
        .iter()
        .map(|t| {
            (
                format!(
                    "prueba {} {}: ",
                    if t.rust { "rust" } else { "python" },
                    t.id
                ),
                t.expr,
            )
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_wrong_or_arbitrary_code() {
        let rows = TASKS
            .iter()
            .map(|t| (t.id.to_string(), json!(t.expr)))
            .collect::<serde_json::Map<String, Value>>();
        let mut r = json!({"model_id":TEACHER,"backend":"local-llama-cpp","finish_reason":"stop","content":Value::Object(rows.clone()).to_string()});
        assert_eq!(answers(&r).unwrap().len(), 12);
        let mut rows = rows;
        rows.insert("division_segura".into(), json!("std::process::exit(0)"));
        r["content"] = json!(Value::Object(rows).to_string());
        assert!(answers(&r).is_err());
        let ex = TASKS.iter().map(|t| t.expr).collect::<Vec<_>>();
        assert_eq!(source(&ex, true).1.lines().count(), 24);
        assert_eq!(source(&ex, false).1.lines().count(), 24);
    }
}
