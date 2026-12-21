//! Práctica local: distinguir error de formato y desbordamiento con Result.
//! Los planes son cerrados y los argumentos solo se pasan al verificador.
use crate::operative_practice::{checked, new_run, write_new};
use crate::operative_variant::installed_compiler;
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

const EXERCISE: &str = "suma-segura-rust";

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Plan {
    reject_format: bool,
    check_overflow: bool,
}
impl Plan {
    fn source(self) -> String {
        let parse = if self.reject_format {
            r#"let a = a.trim().parse::<i32>().map_err(|_| "formato")?;
    let b = b.trim().parse::<i32>().map_err(|_| "formato")?;"#
        } else {
            r#"let a = a.trim().parse::<i32>().unwrap_or_default();
    let b = b.trim().parse::<i32>().unwrap_or_default();"#
        };
        let add = if self.check_overflow {
            r#"a.checked_add(b).ok_or("overflow")"#
        } else {
            "Ok(a.wrapping_add(b))"
        };
        format!(
            r#"fn sumar(a: &str, b: &str) -> Result<i32, &'static str> {{
    {parse}
    {add}
}}
fn main() {{
    let mut args = std::env::args().skip(1);
    let a = args.next().unwrap_or_default();
    let b = args.next().unwrap_or_default();
    match sumar(&a, &b) {{
        Ok(n) => println!("ok:{{n}}"),
        Err(cause) => {{
            println!("error:{{cause}}");
            std::process::exit(2);
        }}
    }}
}}
"#
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Expected {
    Sum(i32),
    Format,
    Overflow,
}
impl Expected {
    fn output(self) -> (i32, String) {
        match self {
            Self::Sum(n) => (0, format!("ok:{n}\n")),
            Self::Format => (2, "error:formato\n".into()),
            Self::Overflow => (2, "error:overflow\n".into()),
        }
    }
}

#[derive(Clone, Copy)]
struct Case(&'static str, &'static str, &'static str, Expected);

use Expected::{Format, Overflow, Sum};

const LESSON: [Case; 4] = [
    Case("positivo", "7", "12", Sum(19)),
    Case("signos", "-8", "11", Sum(3)),
    Case("formato", "mal", "12", Format),
    Case("overflow", "2147483647", "1", Overflow),
];

const EXAM: [Case; 10] = [
    Case("espacios", "  -12 ", " +4 ", Sum(-8)),
    Case("menos_menos", "-9", "-10", Sum(-19)),
    Case("cero", "-1", "1", Sum(0)),
    Case("maximo_valido", "2147483646", "1", Sum(i32::MAX)),
    Case("minimo_valido", "-2147483647", "-1", Sum(i32::MIN)),
    Case("overflow_negativo", "-2147483648", "-1", Overflow),
    Case("overflow_positivo", "16", "2147483640", Overflow),
    Case("segundo_mal", "7", "1.5", Format),
    Case("vacio", "   ", "5", Format),
    Case("operando_fuera_de_i32", "2147483648", "-1", Format),
];

fn check(program: &Path, dir: &Path, cases: &[Case]) -> Result<Vec<Value>, String> {
    cases
        .iter()
        .map(|Case(id, a, b, expected)| {
            let run = Command::new(program)
                .current_dir(dir)
                .args([a, b])
                .output()
                .map_err(|e| e.to_string())?;
            let text = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
            let (code, reference) = expected.output();
            let passed =
                run.status.code() == Some(code) && run.stderr.is_empty() && text == reference;
            Ok(
                json!({"id":id,"passed":passed,"expected":reference,"actual":text,
                "expected_exit":code,"exit":run.status.code()}),
            )
        })
        .collect()
}

fn correct(mut plan: Plan, feedback: &[Value]) -> Plan {
    for row in feedback.iter().filter(|r| r["passed"] == false) {
        match row["id"].as_str() {
            Some("formato") => plan.reject_format = true,
            Some("overflow") => plan.check_overflow = true,
            _ => {}
        }
    }
    plan
}

fn attempt(
    root: &Path,
    parent: &Path,
    compiler: &Path,
    no: u8,
    plan: Plan,
) -> Result<Value, String> {
    let rel = parent.join(format!("intento-{no}"));
    let dir = checked(root, &rel)?;
    fs::create_dir(&dir).map_err(|e| e.to_string())?;
    let source = checked(root, &rel.join("main.rs"))?;
    let bin = checked(
        root,
        &rel.join(if cfg!(windows) { "suma.exe" } else { "suma" }),
    )?;
    let code = plan.source();
    write_new(&source, code.as_bytes())?;
    if fs::read(&source).map_err(|err| err.to_string())? != code.as_bytes() {
        return Err("El programa no coincide con el plan cerrado.".into());
    }
    let compile = Command::new(compiler)
        .current_dir(&dir)
        .env("RUSTUP_AUTO_INSTALL", "0")
        .env_remove("RUSTUP_TOOLCHAIN")
        .args(["--edition=2021", "--crate-name", "boddy_suma"])
        .arg(&source)
        .arg("-o")
        .arg(&bin)
        .output()
        .map_err(|e| e.to_string())?;
    if !compile.status.success() {
        let error: String = String::from_utf8_lossy(&compile.stderr)
            .chars()
            .take(500)
            .collect();
        return Ok(json!({"compiled":false,"diagnostic":error,
            "lesson":[],"exam":[],"lesson_passed":0,"exam_passed":0}));
    }
    let lesson = check(&bin, &dir, &LESSON)?;
    let exam = check(&bin, &dir, &EXAM)?;
    let score = |rows: &[Value]| rows.iter().filter(|row| row["passed"] == true).count();
    Ok(json!({"compiled":true,"reject_format":plan.reject_format,
        "check_overflow":plan.check_overflow,"lesson_passed":score(&lesson),
        "exam_passed":score(&exam),"lesson":lesson,"exam":exam}))
}

pub fn run(root: &Path) -> Result<Value, String> {
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let compiler = installed_compiler()?;
    let (id, relative) = new_run(&root, EXERCISE)?;
    let initial = Plan::default();
    let first = attempt(&root, &relative, &compiler, 1, initial)?;
    let mut attempts = vec![first];
    if let Some(feedback) = attempts[0]["lesson"].as_array() {
        let revised = correct(initial, feedback); // No recibe el examen.
        if revised != initial {
            attempts.push(attempt(&root, &relative, &compiler, 2, revised)?);
        }
    }
    let last = attempts.last().ok_or("Falta un intento.")?;
    let complete = last["compiled"] == true
        && last["lesson_passed"] == LESSON.len()
        && last["exam_passed"] == EXAM.len();
    let path = relative.join("report.json");
    let report = json!({
        "schema":1,"id":id,"exercise":EXERCISE,"state":if complete {"Completed"} else {"Stopped"},
        "lesson_count":LESSON.len(),"exam_count":EXAM.len(),
        "baseline_exam":attempts[0]["exam_passed"],"final_exam":last["exam_passed"],
        "max_attempts":2,"attempts":attempts,"journal_path":path.to_string_lossy().replace('\\',"/"),
        "weights_updated":false,"auto_publish":false,
        "method":"planes_cerrados; examen separado de la corrección; compilación y ejecución verificadas"
    });
    let data = serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?;
    write_new(&checked(&root, &path)?, &data)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_lesson_failures_can_change_the_plan() {
        let plan = Plan::default();
        let row = |id, passed| json!({"id":id,"passed":passed});
        let updated = correct(plan, &[row("formato", false), row("overflow", true)]);
        assert!(updated.reject_format && !updated.check_overflow);
        assert!(correct(plan, &[row("overflow", false)]).check_overflow);
        assert!(correct(plan, &[row("overflow_positivo", false)]) == plan);
        assert!(check_cases_disjoint());
    }

    fn check_cases_disjoint() -> bool {
        LESSON.iter().all(|lesson| {
            EXAM.iter()
                .all(|exam| lesson.0 != exam.0 && (lesson.1, lesson.2) != (exam.1, exam.2))
        })
    }
}
