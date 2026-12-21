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
#[derive(Clone, Copy)]
enum Operation {
    Add,
    Multiply,
}
#[derive(Clone, Copy)]
struct Contract {
    reject_format: bool,
    check_overflow: bool,
}
impl Contract {
    fn reuse(self, proven: Plan) -> Plan {
        Plan {
            reject_format: self.reject_format && proven.reject_format,
            check_overflow: self.check_overflow && proven.check_overflow,
        }
    }
}
impl Plan {
    fn source(self, operation: Operation) -> String {
        let parse = if self.reject_format {
            r#"let a = a.trim().parse::<i32>().map_err(|_| "formato")?;
    let b = b.trim().parse::<i32>().map_err(|_| "formato")?;"#
        } else {
            r#"let a = a.trim().parse::<i32>().unwrap_or_default();
    let b = b.trim().parse::<i32>().unwrap_or_default();"#
        };
        let calculation = match (operation, self.check_overflow) {
            (Operation::Add, true) => r#"a.checked_add(b).ok_or("overflow")"#,
            (Operation::Multiply, true) => r#"a.checked_mul(b).ok_or("overflow")"#,
            (Operation::Add, false) => "Ok(a.wrapping_add(b))",
            (Operation::Multiply, false) => "Ok(a.wrapping_mul(b))",
        };
        format!(
            r#"fn sumar(a: &str, b: &str) -> Result<i32, &'static str> {{
    {parse}
    {calculation}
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
    evaluate(
        root,
        parent,
        compiler,
        no,
        plan,
        Operation::Add,
        &LESSON,
        &EXAM,
    )
}

fn evaluate(
    root: &Path,
    parent: &Path,
    compiler: &Path,
    no: u8,
    plan: Plan,
    operation: Operation,
    lesson: &[Case],
    exam: &[Case],
) -> Result<Value, String> {
    let rel = parent.join(format!("intento-{no}"));
    let dir = checked(root, &rel)?;
    fs::create_dir(&dir).map_err(|e| e.to_string())?;
    let source = checked(root, &rel.join("main.rs"))?;
    let bin = checked(
        root,
        &rel.join(if cfg!(windows) { "suma.exe" } else { "suma" }),
    )?;
    let code = plan.source(operation);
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
    let lesson = check(&bin, &dir, lesson)?;
    let exam = check(&bin, &dir, exam)?;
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

// Same data for each pair of comparisons, with independent expected outputs.
// The transfer decision is made before any of these cases are run.
const PRODUCT: [Case; 8] = [
    Case("producto_signos", "-7", "6", Sum(-42)),
    Case("producto_cero", "0", "-2147483648", Sum(0)),
    Case("producto_maximo", "1", "2147483647", Sum(i32::MAX)),
    Case("producto_minimo", "-2147483648", "1", Sum(i32::MIN)),
    Case("producto_se_pasa", "46341", "46341", Overflow),
    Case("inversion_minimo", "-2147483648", "-1", Overflow),
    Case("producto_texto", "  gato", "4", Format),
    Case("producto_flotante", "2", "2.5", Format),
];

const WRAPPING_PRODUCT: [Case; 5] = [
    Case("modular_normal", "6", "-8", Sum(-48)),
    Case("modular_extremo", "2147483647", "2", Sum(-2)),
    Case("modular_inversion", "-2147483648", "-1", Sum(i32::MIN)),
    Case("legado_formato", "sin dato", "4", Sum(0)),
    Case("legado_vacio", "9", "", Sum(0)),
];

const SKILL_KEY: &str = "boddy-rust-i32-estricto-v1";
const SKILL_VERSION: &str = "boddy-operative-rust-v1";
const SKILL_SHELF: &str = "evals/operative-runs/";
const SKILL_CLAIM: &str = "Con contrato estricto de i32: reportar formato inválido con Result y desbordamiento con aritmética comprobada.";

fn verified_plan(source: &Value) -> Result<Plan, String> {
    if source["state"] != "Completed" {
        return Err("No se permite transferir: la lección de origen no se verificó.".into());
    }
    let verified = source["attempts"]
        .as_array()
        .and_then(|a| a.last())
        .ok_or("No se encontró el último plan verificado.")?;
    let proven = Plan {
        reject_format: verified["reject_format"] == true,
        check_overflow: verified["check_overflow"] == true,
    };
    if verified["compiled"] != true
        || verified["lesson_passed"] != LESSON.len()
        || verified["exam_passed"] != EXAM.len()
        || !proven.reject_format
        || !proven.check_overflow
    {
        return Err("El origen no verificó las dos reglas completas.".into());
    }
    Ok(proven)
}

fn proof_id(path: &str) -> Option<&str> {
    let id = path.strip_prefix(SKILL_SHELF)?.strip_suffix(".txt")?;
    let (pid, nonce) = id.strip_prefix("suma-segura-rust-")?.split_once('-')?;
    if pid.parse::<u32>().ok()? == 0
        || nonce.parse::<u128>().ok()? == 0
        || !pid.bytes().chain(nonce.bytes()).all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some(id)
}

fn stored_skill(packet: &Value) -> Result<&Value, String> {
    if packet["decision"]["estado"] == "fuente_por_revisar" {
        return Err(
            "SUPER GRAFO detectó que la prueba cambió o falta; no se reutiliza la regla.".into(),
        );
    }
    let fiche = packet["vigentes"]
        .as_array()
        .filter(|rows| rows.len() == 1)
        .and_then(|rows| rows.first())
        .ok_or("No hay reglas vigentes. Ejecuta practica guardar-reglas-rust primero.")?;
    let source = &fiche["fuente"];
    if packet["schema"] != 1
        || packet["decision"]["estado"] != "fichas_vigentes"
        || fiche["clave"] != SKILL_KEY
        || fiche["version"] != SKILL_VERSION
        || fiche["afirmacion"] != SKILL_CLAIM
        || source["cita"] != SKILL_CLAIM
        || source["linea"] != 1
        || !source["ruta"]
            .as_str()
            .is_some_and(|p| proof_id(p).is_some())
        || !source["sha256"]
            .as_str()
            .is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
        || !fiche["revision"].as_u64().is_some_and(|id| id > 0)
    {
        return Err("La ficha no coincide con la regla operativa versionada.".into());
    }
    Ok(fiche)
}

/// Explicitly saves a freshly verified local lesson. Never accepts a report or
/// arbitrary knowledge from stdin and cannot be called by a model.
pub fn save_rules(root: &Path) -> Result<Value, String> {
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let source = run(&root)?;
    verified_plan(&source)?;
    let id = source["id"].as_str().ok_or("Falta el id de la práctica.")?;
    let relative = format!("{SKILL_SHELF}{id}.txt");
    if proof_id(&relative).is_none() {
        return Err("Id de comprobante inválido.".into());
    }
    fs::create_dir_all(checked(
        &root,
        Path::new(SKILL_SHELF.trim_end_matches('/')),
    )?)
    .map_err(|e| e.to_string())?;
    let outcome = format!(
        "{SKILL_CLAIM}\nÁmbito: operandos i32; solo contratos de parseo estricto y aritmética comprobada.\nNo aplicar al contrato modular o tolerante a entradas inválidas.\nOrigen: lección {}/{} y examen {}/{} pasados con rustc y ejecución real.\nInforme: {}\n",
        source["attempts"]
            .as_array()
            .and_then(|a| a.last())
            .and_then(|a| a["lesson_passed"].as_u64())
            .ok_or("Falta el puntaje de la lección.")?,
        LESSON.len(),
        source["final_exam"],
        EXAM.len(),
        source["journal_path"]
            .as_str()
            .ok_or("Falta el informe de origen.")?,
    );
    write_new(&checked(&root, Path::new(&relative))?, outcome.as_bytes())?;
    let record = boddy_supergrafo::knowledge(
        &root,
        true,
        &json!({
            "clave":SKILL_KEY,"version":SKILL_VERSION,"tipo":"evidencia","afirmacion":SKILL_CLAIM,
            "cita":SKILL_CLAIM,"linea":1,"ruta":relative
        }),
    )?;
    Ok(json!({
        "schema":1,"state":"Saved","clave":SKILL_KEY,"revision":record["revision"],
        "proof":relative,"source_report":source["journal_path"],"source_verified":source["final_exam"]
    }))
}

pub fn transfer(root: &Path, use_memory: bool) -> Result<Value, String> {
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let (proven, origin, verified, report) = if use_memory {
        let packet = boddy_supergrafo::knowledge(
            &root,
            false,
            &json!({
                "clave":SKILL_KEY,"pregunta":"regla de aritmética comprobada i32"
            }),
        )?;
        let fiche = stored_skill(&packet)?;
        // Interpret only the closed rule, never executable text from the graph.
        let plan = Plan {
            reject_format: true,
            check_overflow: true,
        };
        (
            plan,
            json!({"type":"super_grafo","key":SKILL_KEY,"revision":fiche["revision"],
            "source":fiche["fuente"]}),
            Value::Null,
            Value::Null,
        )
    } else {
        let source = run(&root)?;
        let plan = verified_plan(&source)?;
        (
            plan,
            json!({"type":"current_lesson"}),
            source["final_exam"].clone(),
            source["journal_path"].clone(),
        )
    };
    transfer_verified(&root, proven, origin, verified, report)
}

fn transfer_verified(
    root: &Path,
    proven: Plan,
    origin: Value,
    verified: Value,
    source_report: Value,
) -> Result<Value, String> {
    let strict = Contract {
        reject_format: true,
        check_overflow: true,
    }
    .reuse(proven);
    let wrapping = Contract {
        reject_format: false,
        check_overflow: false,
    }
    .reuse(proven);
    let compiler = installed_compiler()?;
    let (id, relative) = new_run(root, "transferencia-rust")?;
    let baseline = Plan::default();
    let run_product = |num, plan, cases: &[Case]| {
        evaluate(
            root,
            &relative,
            &compiler,
            num,
            plan,
            Operation::Multiply,
            &[],
            cases,
        )
    };
    let plain = run_product(1, baseline, &PRODUCT)?;
    let reused = run_product(2, strict, &PRODUCT)?;
    let forced = run_product(3, proven, &WRAPPING_PRODUCT)?;
    let gated = run_product(4, wrapping, &WRAPPING_PRODUCT)?;
    let all_compiled = [&plain, &reused, &forced, &gated]
        .iter()
        .all(|attempt| attempt["compiled"] == true);
    let complete = all_compiled
        && reused["exam_passed"] == PRODUCT.len()
        && plain["exam_passed"]
            .as_u64()
            .zip(reused["exam_passed"].as_u64())
            .is_some_and(|(a, b)| a < b)
        && gated["exam_passed"] == WRAPPING_PRODUCT.len()
        && forced["exam_passed"]
            .as_u64()
            .zip(gated["exam_passed"].as_u64())
            .is_some_and(|(a, b)| a < b);
    let path = relative.join("report.json");
    let report = json!({
        "schema":1,"id":id,"exercise":"transferencia-rust","state":if complete {"Completed"} else {"Stopped"},
        "source_report":source_report,"source_verified":verified,"rule_origin":origin,
        "source_lesson_rerun":origin["type"] == "current_lesson",
        "strict":{"count":PRODUCT.len(),"without_reuse":plain,"with_reuse":reused},
        "wrapping_control":{"count":WRAPPING_PRODUCT.len(),"forced_reuse":forced,"with_contract":gated},
        "test_feedback_used_for_transfer":false,"weights_updated":false,"auto_publish":false,
        "journal_path":path.to_string_lossy().replace('\\',"/")
    });
    let bytes = serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?;
    write_new(&checked(root, &path)?, &bytes)?;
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

    #[test]
    fn contract_gates_each_rule_independently() {
        let both = Plan {
            reject_format: true,
            check_overflow: true,
        };
        let modular = Contract {
            reject_format: false,
            check_overflow: false,
        };
        assert!(modular.reuse(both) == Plan::default());
        let strict_parse_only = Contract {
            reject_format: true,
            check_overflow: false,
        };
        let partial = strict_parse_only.reuse(both);
        assert!(partial.reject_format && !partial.check_overflow);
        assert!(!strict_parse_only.reuse(Plan::default()).reject_format);
    }

    #[test]
    fn memory_accepts_only_its_own_current_versioned_evidence() {
        let make = |version, claim, path| {
            json!({"schema":1,
                "decision":{"estado":"fichas_vigentes"},
                "vigentes":[{"clave":SKILL_KEY,"revision":1,"version":version,"afirmacion":claim,
                    "fuente":{"ruta":path,"linea":1,"cita":claim,"sha256":"a".repeat(64)}}]
            })
        };
        let valid = "evals/operative-runs/suma-segura-rust-1-2.txt";
        assert!(stored_skill(&make(SKILL_VERSION, SKILL_CLAIM, valid)).is_ok());
        assert!(stored_skill(&make("otro", SKILL_CLAIM, valid)).is_err());
        assert!(stored_skill(&make(SKILL_VERSION, "texto externo", valid)).is_err());
        assert!(
            stored_skill(&make(
                SKILL_VERSION,
                SKILL_CLAIM,
                "evals/operative-runs/../secrets.txt"
            ))
            .is_err()
        );
        assert!(
            stored_skill(&make(
                SKILL_VERSION,
                SKILL_CLAIM,
                "evals/operative-runs/suma-segura-rust-+1-2.txt"
            ))
            .is_err()
        );
        let mut changed = make(SKILL_VERSION, SKILL_CLAIM, valid);
        changed["decision"]["estado"] = json!("fuente_por_revisar");
        assert!(stored_skill(&changed).is_err());
    }

    fn check_cases_disjoint() -> bool {
        LESSON.iter().all(|lesson| {
            EXAM.iter()
                .all(|exam| lesson.0 != exam.0 && (lesson.1, lesson.2) != (exam.1, exam.2))
        })
    }
}
