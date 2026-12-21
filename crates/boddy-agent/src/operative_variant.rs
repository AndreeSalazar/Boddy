//! Ejecuta solo programas producidos por dos planes de saludo cerrados.
//! El verificador elige los argumentos; el plan no lee las pruebas.
use crate::operative_practice::{checked, new_run, write_new};
use serde_json::{json, Value};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

const EXERCISE: &str = "saludo-rust";
const SHELF: &str = "evals/operative-runs";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Plan {
    NombreObligatorio,
    SaludoPorDefecto,
}
impl Plan {
    fn id(self) -> &'static str {
        match self {
            Self::NombreObligatorio => "nombre_obligatorio",
            Self::SaludoPorDefecto => "saludo_por_defecto",
        }
    }
    fn render(self) -> String {
        let branch = match self {
            Self::NombreObligatorio => {
                "    if let Some(nombre) = nombre {\n        println!(\"Hola, {nombre}\");\n    }\n"
            }
            Self::SaludoPorDefecto => {
                "    match nombre.filter(|n| !n.trim().is_empty()) {\n        Some(nombre) => println!(\"Hola, {nombre}\"),\n        None => println!(\"Hola mundo\"),\n    }\n"
            }
        };
        format!("fn main() {{\n    let nombre = std::env::args().nth(1);\n{branch}}}\n")
    }
}

struct Case {
    id: &'static str,
    arg: Option<&'static str>,
    expected: &'static str,
}

const CASES: [Case; 4] = [
    Case {
        id: "tilde",
        arg: Some("Lucía"),
        expected: "Hola, Lucía\n",
    },
    Case {
        id: "espacios",
        arg: Some("Ana María Ruiz"),
        expected: "Hola, Ana María Ruiz\n",
    },
    Case {
        id: "sin_nombre",
        arg: None,
        expected: "Hola mundo\n",
    },
    Case {
        id: "solo_espacios",
        arg: Some("   "),
        expected: "Hola mundo\n",
    },
];

pub(super) fn installed_compiler() -> Result<PathBuf, String> {
    let path = env::var_os("PATH").ok_or("PATH no está disponible")?;
    let executable = if cfg!(windows) { "rustc.exe" } else { "rustc" };
    env::split_paths(&path)
        .filter(|p| p.is_absolute())
        .map(|p| p.join(executable))
        .find(|f| f.is_file())
        .ok_or_else(|| "No se encontró rustc en una ruta absoluta de PATH".into())
}

fn attempt(
    root: &Path,
    parent: &Path,
    n: u8,
    compiler: &Path,
    plan: Plan,
) -> Result<Value, String> {
    let path = parent.join(format!("intento-{n}"));
    let dir = checked(root, &path)?;
    fs::create_dir(&dir).map_err(|e| e.to_string())?;
    let source = checked(root, &path.join("main.rs"))?;
    let binary = checked(
        root,
        &path.join(if cfg!(windows) {
            "saludo.exe"
        } else {
            "saludo"
        }),
    )?;
    let code = plan.render();
    write_new(&source, code.as_bytes())?;
    if fs::read(&source).map_err(|e| e.to_string())? != code.as_bytes() {
        return Err("El programa no coincide con el plan permitido".into());
    }
    let compile = Command::new(compiler)
        .current_dir(&dir)
        .env("RUSTUP_AUTO_INSTALL", "0")
        .env_remove("RUSTUP_TOOLCHAIN")
        .args(["--edition=2021", "--crate-name", "boddy_saludo"])
        .arg(&source)
        .arg("-o")
        .arg(&binary)
        .output()
        .map_err(|e| e.to_string())?;
    if !compile.status.success() {
        let diagnostic = String::from_utf8_lossy(&compile.stderr);
        return Ok(
            json!({"plan":plan.id(),"compiled":false,"passed":0,"tests":[],
            "diagnostic":diagnostic.chars().take(600).collect::<String>()}),
        );
    }
    let mut tests = Vec::new();
    for case in &CASES {
        let mut process = Command::new(&binary);
        process.current_dir(&dir);
        if let Some(arg) = case.arg {
            process.arg(arg);
        }
        let result = process.output().map_err(|e| e.to_string())?;
        let actual = String::from_utf8_lossy(&result.stdout).replace("\r\n", "\n");
        let passed = result.status.success() && result.stderr.is_empty() && actual == case.expected;
        tests.push(
            json!({"id":case.id,"passed":passed,"code":result.status.code(),
            "expected_stdout":case.expected,"actual_stdout":actual}),
        );
    }
    let passed = tests.iter().filter(|t| t["passed"] == true).count();
    Ok(json!({"plan":plan.id(),"compiled":true,"passed":passed,"tests":tests}))
}

fn correction(first: &Value) -> Option<Plan> {
    // Solamente actúa ante una discrepancia observada en la política de ausencia.
    if first["plan"] != Plan::NombreObligatorio.id() || first["compiled"] != true {
        return None;
    }
    first["tests"]
        .as_array()?
        .iter()
        .any(|t| t["id"] == "sin_nombre" && t["passed"] == false)
        .then_some(Plan::SaludoPorDefecto)
}

pub fn run(root: &Path, register: bool) -> Result<Value, String> {
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let compiler = installed_compiler()?;
    let (id, relative) = new_run(&root, EXERCISE)?;
    let first = attempt(&root, &relative, 1, &compiler, Plan::NombreObligatorio)?;
    let corrected = correction(&first);
    let mut attempts = vec![first];
    if let Some(plan) = corrected {
        attempts.push(attempt(&root, &relative, 2, &compiler, plan)?);
    }
    let last = attempts.last().ok_or("Falta el resultado de práctica")?;
    let passed = last["passed"].as_u64().ok_or("Falta el total verificado")?;
    let completed = passed == CASES.len() as u64;
    let state = if completed { "Completed" } else { "Stopped" };
    let first_passed = attempts[0]["passed"].as_u64().unwrap_or(0);
    let rel = format!("data/rust-school/operative/{id}");
    let mut sg = json!({"requested":register,"registered":false});
    if register && completed {
        // Se registra evidencia en revisión, nunca se autoaprueba conocimiento.
        let result = (|| -> Result<Value, String> {
            let shelf = Path::new(SHELF);
            fs::create_dir_all(checked(&root, shelf)?).map_err(|e| e.to_string())?;
            let receipt = format!("{SHELF}/{id}.txt");
            let line = format!("Práctica saludo Rust: primer intento {first_passed}/{}; corrección {passed}/{} pruebas.", CASES.len(), CASES.len());
            let proof = format!("{line}\nCorrección aplicada: saludo por defecto cuando falta el nombre o solo hay espacios.\nInforme técnico: {rel}/report.json\n");
            write_new(&checked(&root, Path::new(&receipt))?, proof.as_bytes())?;
            boddy_supergrafo::review_findings(
                &root,
                &json!({"action":"proponer",
                "afirmacion":line,"ruta":receipt,"linea":1,"cita":line}),
            )
        })();
        sg = match result {
            Ok(note) => json!({"requested":true,"registered":true,"proposal":note}),
            Err(error) => json!({"requested":true,"registered":false,"error":error}),
        };
    }
    let result = json!({"schema":1,"id":id,"exercise":EXERCISE,"state":state,"folder":rel,
        "journal_path":format!("{rel}/report.json"), "attempts":attempts,
        "correction_reason":corrected.map(|_|"El caso sin nombre no produjo el saludo requerido"),
        "test_count":CASES.len(),"first_passed":first_passed,"final_passed":passed,"super_grafo":sg,
        "weights_updated":false,"max_attempts":2,"method":"planes_rust_cerrados_v1"});
    let record = serde_json::to_vec_pretty(&result).map_err(|e| e.to_string())?;
    write_new(&checked(&root, &relative.join("report.json"))?, &record)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn solo_corrige_el_fallo_observado_y_nunca_incluye_entradas_en_el_codigo() {
        let result = |id, passed| json!({"plan":"nombre_obligatorio","compiled":true,"tests":[{"id":id,"passed":passed}]});
        assert_eq!(
            correction(&result("sin_nombre", false)),
            Some(Plan::SaludoPorDefecto)
        );
        assert_eq!(correction(&result("sin_nombre", true)), None);
        assert_eq!(correction(&result("tilde", false)), None);
        for case in &CASES {
            if let Some(arg) = case.arg.filter(|a| !a.trim().is_empty()) {
                assert!(!Plan::SaludoPorDefecto.render().contains(arg));
            }
        }
    }
}
