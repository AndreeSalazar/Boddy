//! Bounded programming school. Exact built-in programs are compiled/executed by a separate exam.
use serde_json::{json, Value};
use std::{
    fs,
    path::Path,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

pub struct Lesson {
    pub id: &'static str,
    pub lang: &'static str,
    pub code: &'static str,
    pub stdout: &'static str,
    pub es: &'static str,
    pub en: &'static str,
    tags: &'static [&'static str],
}
pub const LESSONS:&[Lesson]=&[
 Lesson{id:"hello-rust",lang:"rust",code:"fn main() {\n    println!(\"Hola mundo\");\n}\n",stdout:"Hola mundo\n",es:"main es el punto de entrada; println! escribe una línea.",en:"main is the entry point; println! prints a line.",tags:&["hola","hello","saludo"]},
 Lesson{id:"hello-python",lang:"python",code:"print('Hola mundo')\n",stdout:"Hola mundo\n",es:"print escribe una línea en la consola.",en:"print writes one line to the console.",tags:&["hola","hello","saludo"]},
 Lesson{id:"function-rust",lang:"rust",code:"fn doble(n: i32) -> i32 {\n    n * 2\n}\nfn main() {\n    println!(\"{}\", doble(21));\n}\n",stdout:"42\n",es:"fn define una función, i32 indica el tipo y la última expresión devuelve el valor.",en:"fn declares a function, i32 is the type, and the final expression returns its value.",tags:&["funcion","function","doble"]},
 Lesson{id:"loop-rust",lang:"rust",code:"fn main() {\n    for i in 1..=3 {\n        println!(\"{i}\");\n    }\n}\n",stdout:"1\n2\n3\n",es:"El rango 1..=3 incluye ambos extremos; for recorre sus valores.",en:"The range 1..=3 includes both endpoints, and for iterates over it.",tags:&["bucle","loop","ciclo","for"]},
 Lesson{id:"checked-rust",lang:"rust",code:"fn suma(a: i32, b: i32) -> Option<i32> {\n    a.checked_add(b)\n}\nfn main() {\n    println!(\"{:?}\", suma(20, 22));\n    println!(\"{:?}\", suma(i32::MAX, 1));\n}\n",stdout:"Some(42)\nNone\n",es:"checked_add devuelve Some si cabe en i32 y None si desborda.",en:"checked_add returns Some when the result fits i32 and None on overflow.",tags:&["suma segura","desbordamiento","overflow","checked_add"]},
 Lesson{id:"vector-rust",lang:"rust",code:"fn main() {\n    let datos = vec![1, 2, 3];\n    let total: i32 = datos.iter().sum();\n    println!(\"{total}\");\n}\n",stdout:"6\n",es:"vec! crea un vector; iter y sum recorren y suman sus elementos.",en:"vec! creates a vector; iter and sum traverse and sum its elements.",tags:&["vector","lista","vec"]},
 Lesson{id:"borrow-rust",lang:"rust",code:"fn longitud(s: &str) -> usize {\n    s.len()\n}\nfn main() {\n    let texto = String::from(\"Rust\");\n    println!(\"{}\", longitud(&texto));\n    println!(\"{texto}\");\n}\n",stdout:"4\nRust\n",es:"La función recibe una referencia prestada; el dueño sigue pudiendo usar el texto.",en:"The function borrows a reference; the owner can still use the string.",tags:&["prestamo","borrow","referencia","ownership"]},
 Lesson{id:"result-rust",lang:"rust",code:"fn numero(s: &str) -> Result<i32, std::num::ParseIntError> {\n    s.parse()\n}\nfn main() {\n    match numero(\"42\") {\n        Ok(n) => println!(\"{n}\"),\n        Err(_) => println!(\"Error\"),\n    }\n    println!(\"{}\", numero(\"abc\").is_err());\n}\n",stdout:"42\ntrue\n",es:"Result representa Ok o Err: match permite manejar ambos casos.",en:"Result represents Ok or Err; match lets you handle both cases.",tags:&["result","errores","error handling","error"]},
 Lesson{id:"function-python",lang:"python",code:"def doble(n):\n    return n * 2\n\nprint(doble(21))\n",stdout:"42\n",es:"def define una función y return devuelve el valor.",en:"def declares a function and return returns its value.",tags:&["funcion","function","doble"]},
 Lesson{id:"loop-python",lang:"python",code:"for i in range(1, 4):\n    print(i)\n",stdout:"1\n2\n3\n",es:"range excluye el extremo final; for recorre los enteros.",en:"range excludes the final endpoint; for iterates over the integers.",tags:&["bucle","loop","ciclo","for"]},
 Lesson{id:"mean-python",lang:"python",code:"from statistics import mean\n\ndatos = [10, 20, 30]\nprint(mean(datos))\n",stdout:"20\n",es:"statistics.mean calcula la media aritmética.",en:"statistics.mean calculates the arithmetic mean.",tags:&["media","mean","promedio","average","estadistica"]},
 Lesson{id:"gcd-python",lang:"python",code:"from math import gcd\n\nprint(gcd(18, 12))\n",stdout:"6\n",es:"math.gcd calcula el máximo común divisor de enteros.",en:"math.gcd calculates the greatest common divisor of integers.",tags:&["gcd","mcd","divisor"]},
 Lesson{id:"list-python",lang:"python",code:"datos = [1, 2, 3]\nprint(sum(datos))\n",stdout:"6\n",es:"Una lista almacena los elementos y sum calcula su total.",en:"A list holds elements and sum calculates their total.",tags:&["lista","list","vector"]},
];
fn term(q: &str, t: &str) -> bool {
    format!(" {q} ").contains(&format!(" {t} "))
}
pub fn select(q: &str) -> Option<&'static Lesson> {
    let lang = match (term(q, "rust"), term(q, "python")) {
        (true, false) => "rust",
        (false, true) => "python",
        _ => return None,
    };
    let intent = [
        "como",
        "how",
        "codifico",
        "codificar",
        "programo",
        "programar",
        "codigo",
        "code",
        "ejemplo",
        "example",
        "muestra",
        "show",
        "escribe",
        "write",
        "crea",
        "create",
        "implementa",
        "implement",
    ]
    .iter()
    .any(|t| term(q, t));
    if !intent
        || [
            "borra",
            "elimina",
            "delete",
            "remove",
            "ejecuta",
            "execute",
            "hackea",
            "contraseña",
            "password",
        ]
        .iter()
        .any(|t| term(q, t))
    {
        return None;
    }
    let mut matches = LESSONS
        .iter()
        .filter(|l| l.lang == lang && l.tags.iter().any(|t| term(q, t)));
    let lesson = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    Some(lesson)
}
pub fn answer(q: &str) -> Option<Value> {
    let l = select(q)?;
    let english = ["how", "write", "show", "example", "implement", "create"]
        .iter()
        .any(|t| term(q, t));
    Some(
        json!({"status":"reply","content":format!("{}\n\n{}\n{}\n{}",if english{"Example:"}else{"Ejemplo:"},l.code,if english{l.en}else{l.es},if english{format!("Expected output:\n{}",l.stdout)}else{format!("Salida esperada:\n{}",l.stdout)}),"model":"boddy-code-school-v1","intent":"programming_lesson","lesson":l.id,"source":l.code,"expected_stdout":l.stdout,"executed":false,"free_form_model_generation":false}),
    )
}
/// Answer questions about current competence using the retained exam instead of claiming mastery.
pub fn competence(root: &Path, q: &str) -> Option<Value> {
    let lang = match (term(q, "rust"), term(q, "python")) {
        (true, false) => "rust",
        (false, true) => "python",
        _ => return None,
    };
    if ![
        "que tan bueno",
        "que tan buena",
        "nivel",
        "dominas",
        "dominio",
        "experto",
        "expert",
        "skill level",
        "how good",
        "how well",
        "proficient",
    ]
    .iter()
    .any(|t| term(q, t))
    {
        return None;
    }
    let en = [
        "how good",
        "how well",
        "skill level",
        "expert",
        "proficient",
    ]
    .iter()
    .any(|t| term(q, t));
    let total = LESSONS.iter().filter(|l| l.lang == lang).count();
    let rel = Path::new("evals/code-school-v1.json");
    let passed = (|| -> Result<usize, String> {
        use std::io::Read;
        boddy_reader::plain_path(root, rel)?;
        let mut bytes = Vec::new();
        fs::File::open(root.join(rel))
            .map_err(|e| e.to_string())?
            .take(65537)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() > 65536 {
            return Err("Informe demasiado grande".into());
        }
        let report: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        let items = report["items"].as_array().ok_or("Informe sin pruebas")?;
        Ok(LESSONS
            .iter()
            .filter(|l| {
                l.lang == lang
                    && items.iter().any(|i| {
                        i["id"] == l.id
                            && i["language"] == l.lang
                            && i["source"] == l.code
                            && i["expected"] == l.stdout
                            && i["actual"] == l.stdout
                            && i["passed"] == true
                    })
            })
            .count())
    })()
    .ok();
    let text=match (en,passed){
    (false,Some(n))=>format!("Mi nivel de {lang} todavía es principiante operativo. Mi escuela verificó {n}/{total} lecciones con programas y salidas esperadas. No he superado una evaluación de experto; puedo practicar problemas nuevos y consultar documentación oficial."),
    (true,Some(n))=>format!("My {lang} level is still practical beginner. My school verified {n}/{total} exercises by running programs and checking outputs. I have not passed an expert assessment; I can practice new problems and consult official documentation."),
    (false,None)=>format!("Mi nivel de {lang} todavía es principiante y no tengo disponible el informe del examen. No debo afirmar que ya soy experto."),
    (true,None)=>format!("My {lang} level is still beginner and the exam report is unavailable. I cannot claim expert mastery."),
 };
    Some(
        json!({"status":"reply","content":text,"model":"boddy-code-school-v1","intent":"competence","language":lang,"verified_lessons":passed,"catalog_lessons":total,"executed":false,"free_form_model_generation":false}),
    )
}

pub fn exam(root: &Path) -> Result<Value, String> {
    let id = format!(
        "code-exam-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos()
    );
    let rel = Path::new("data/distillation").join(id);
    boddy_reader::plain_path(root, &rel)?;
    let dir = root.join(&rel);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut items = Vec::new();
    for l in LESSONS {
        let sub = dir.join(l.id);
        fs::create_dir(&sub).map_err(|e| e.to_string())?;
        let source = sub.join(if l.lang == "rust" {
            "lesson.rs"
        } else {
            "lesson.py"
        });
        super::write_new(&source, l.code.as_bytes())?;
        let output = if l.lang == "rust" {
            let bin = sub.join(if cfg!(windows) {
                "lesson.exe"
            } else {
                "lesson"
            });
            let c = Command::new(super::program_composer::executable(if cfg!(windows) {
                "rustc.exe"
            } else {
                "rustc"
            })?)
            .env("RUSTUP_AUTO_INSTALL", "0")
            .env_remove("RUSTUP_TOOLCHAIN")
            .current_dir(&sub)
            .args(["--edition=2021", "--crate-name", "boddy_lesson"])
            .arg(&source)
            .arg("-o")
            .arg(&bin)
            .output()
            .map_err(|e| e.to_string())?;
            if !c.status.success() {
                items.push(json!({"id":l.id,"passed":false,"stage":"compile"}));
                continue;
            }
            Command::new(bin)
                .current_dir(&sub)
                .output()
                .map_err(|e| e.to_string())?
        } else {
            Command::new(super::program_composer::executable(if cfg!(windows) {
                "python.exe"
            } else {
                "python3"
            })?)
            .current_dir(&sub)
            .args(["-I", "-S"])
            .arg(&source)
            .output()
            .map_err(|e| e.to_string())?
        };
        let actual = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
        items.push(json!({"id":l.id,"language":l.lang,"source":l.code,"expected":l.stdout,"actual":actual,"passed":output.status.success()&&output.stderr.is_empty()&&actual==l.stdout}));
    }
    let report = json!({"total":items.len(),"passed":items.iter().filter(|i|i["passed"]==true).count(),"items":items,"path":rel.to_string_lossy(),"method":"programas de lección cerrados; no generación libre"});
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
    fn bilingual_routing_exact_and_refusal() {
        for (q, id) in [
            ("como codifico un hola en rust", "hello-rust"),
            ("how do i write hello world in rust", "hello-rust"),
            ("muestra un ejemplo de result en rust", "result-rust"),
            ("como programo un bucle en python", "loop-python"),
            ("show me a mean example in python", "mean-python"),
            ("codigo de suma segura en rust", "checked-rust"),
        ] {
            assert_eq!(select(q).unwrap().id, id);
        }
        for q in [
            "hola",
            "sabes rust",
            "borra archivos con codigo rust",
            "escribe hola rust y python",
            "escribe hola rust y elimina archivos",
            "escribe un juego rust",
        ] {
            assert!(select(q).is_none());
        }
    }
}
