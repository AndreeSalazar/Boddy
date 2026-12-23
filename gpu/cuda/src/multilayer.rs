//! Rust host contract for a CUDA multi-layer Transformer, no user code execution.
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
pub mod state;
const MAGIC: u32 = 0x42445431;
const VERSION: u32 = 4;
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub vocab: usize,
    pub dim: usize,
    pub heads: usize,
    pub layers: usize,
    pub ff: usize,
    pub context: usize,
}
impl Shape {
    pub fn parameters(self) -> Result<usize, String> {
        if !(8..=4096).contains(&self.vocab)
            || !(8..=1024).contains(&self.dim)
            || self.heads == 0
            || self.dim % self.heads != 0
            || self.heads > 16
            || !(1..=24).contains(&self.layers)
            || self.ff < self.dim
            || self.ff > 4 * self.dim
            || !(4..=128).contains(&self.context)
        {
            return Err("Forma multilayer inválida".into());
        }
        Ok((self.vocab + self.context) * self.dim
            + self.layers * (2 * self.dim + 4 * self.dim * self.dim + 2 * self.dim * self.ff)
            + self.dim)
    }
}
#[derive(Clone, Debug)]
pub struct Sample {
    pub tokens: Vec<usize>,
    pub targets: Vec<i32>,
}
pub struct Output {
    pub weights: Vec<f32>,
    pub gradient: Option<Vec<f32>>,
    pub losses: Vec<f32>,
    pub accuracy: Vec<f32>,
    pub predictions: Vec<i32>,
    pub sm: (u32, u32),
    pub vram_mib: u32,
    pub allocated_mib: u32,
    pub kernel_ms: f32,
    pub elapsed_ms: u128,
}
fn encode(
    c: Shape,
    w: &[f32],
    samples: &[Sample],
    rate: f32,
    grad: bool,
) -> Result<Vec<u8>, String> {
    let count = c.parameters()?;
    if w.len() != count
        || w.iter().any(|x| !x.is_finite())
        || !(1..=20000).contains(&samples.len())
        || !(0.0..=0.01).contains(&rate)
    {
        return Err("Contrato multilayer inválido".into());
    }
    let mut b = Vec::new();
    let mut put = |n: u32| b.extend_from_slice(&n.to_le_bytes());
    for n in [
        MAGIC,
        VERSION,
        c.vocab as u32,
        c.dim as u32,
        c.heads as u32,
        c.layers as u32,
        c.ff as u32,
        c.context as u32,
        samples.len() as u32,
        u32::from(grad),
        rate.to_bits(),
        0,
        samples.len() as u32,
    ] {
        put(n);
    }
    for r in samples {
        if r.tokens.len() != c.context
            || r.targets.len() != c.context
            || r.tokens.iter().any(|x| *x >= c.vocab)
            || r.targets.iter().any(|x| *x < -1 || *x >= c.vocab as i32)
            || !r.targets.iter().any(|x| *x >= 0)
        {
            return Err("Muestra multilayer inválida".into());
        }
        for &t in &r.tokens {
            put(t as u32);
        }
        for &t in &r.targets {
            put(t as u32);
        }
    }
    for &x in w {
        put(x.to_bits());
    }
    Ok(b)
}
fn size(c: Shape, steps: usize, grad: bool) -> Result<usize, String> {
    Ok(40 + 12 * steps + 4 * c.parameters()? * if grad { 2 } else { 1 })
}
fn decode(c: Shape, steps: usize, grad: bool, b: &[u8], elapsed: u128) -> Result<Output, String> {
    if b.len() != size(c, steps, grad)? {
        return Err("Salida multilayer de tamaño inválido".into());
    }
    let u = |i: usize| u32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap());
    let count = c.parameters()?;
    let ms = f32::from_bits(u(9));
    if u(0) != MAGIC
        || u(1) != VERSION
        || u(2) < 5
        || u(3) > 9
        || u(4) == 0
        || u(5) as usize != count
        || u(6) as usize != steps
        || u(8) != u32::from(grad)
        || !ms.is_finite()
        || ms < 0.
    {
        return Err("Cabecera multilayer inválida".into());
    }
    let floats = |start: usize, n: usize| -> Result<Vec<f32>, String> {
        let a: Vec<_> = (start..start + n).map(|i| f32::from_bits(u(i))).collect();
        if a.iter().any(|x| !x.is_finite()) {
            return Err("Valor CUDA no finito".into());
        }
        Ok(a)
    };
    Ok(Output {
        weights: floats(10 + 3 * steps, count)?,
        gradient: if grad {
            Some(floats(10 + 3 * steps + count, count)?)
        } else {
            None
        },
        losses: floats(10, steps)?,
        accuracy: floats(10 + steps, steps)?,
        predictions: (10 + 2 * steps..10 + 3 * steps)
            .map(|i| u(i) as i32)
            .collect(),
        sm: (u(2), u(3)),
        vram_mib: u(4),
        allocated_mib: u(7),
        kernel_ms: ms,
        elapsed_ms: elapsed,
    })
}
// Build script records the installed NVIDIA toolkit path; do not change global PATH.
fn toolkit(root: &Path) -> Result<PathBuf, String> {
    toolkit_for(root, "multilayer-toolkit.txt")
}
fn toolkit_for(root: &Path, filename: &str) -> Result<PathBuf, String> {
    let p = root.join("target/cuda").join(filename);
    let mut b = String::new();
    std::fs::File::open(p)
        .map_err(|e| e.to_string())?
        .take(4097)
        .read_to_string(&mut b)
        .map_err(|e| e.to_string())?;
    if b.len() > 4096 {
        return Err("Ruta CUDA demasiado larga".into());
    }
    let bin = PathBuf::from(b.trim())
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let program =
        PathBuf::from(std::env::var_os("ProgramFiles").ok_or("ProgramFiles no disponible")?)
            .join("NVIDIA GPU Computing Toolkit")
            .join("CUDA")
            .canonicalize()
            .map_err(|e| e.to_string())?;
    if !bin.starts_with(program) || !bin.is_dir() {
        return Err("Ruta de toolkit no válida".into());
    }
    Ok(bin)
}
pub fn train(
    root: &Path,
    c: Shape,
    w: &[f32],
    samples: &[Sample],
    rate: f32,
    grad: bool,
) -> Result<Output, String> {
    let input = encode(c, w, samples, rate, grad)?;
    let bound = size(c, samples.len(), grad)?;
    let (bytes, elapsed) = invoke(root, input, bound)?;
    decode(c, samples.len(), grad, &bytes, elapsed)
}
fn invoke(root: &Path, input: Vec<u8>, bound: usize) -> Result<(Vec<u8>, u128), String> {
    invoke_backend(
        root,
        input,
        bound,
        "boddy-cuda-multilayer.exe",
        "multilayer-toolkit.txt",
    )
}
pub(crate) fn invoke_backend(
    root: &Path,
    input: Vec<u8>,
    bound: usize,
    executable: &str,
    toolkit_file: &str,
) -> Result<(Vec<u8>, u128), String> {
    if !cfg!(windows) {
        return Err("Backend multilayer requiere Windows".into());
    }
    let exe = root.join("target/cuda").join(executable);
    if !exe.is_file() {
        return Err("Compila tools/Build-CudaMultilayer.ps1".into());
    }
    let mut paths = vec![toolkit_for(root, toolkit_file)?];
    if let Some(path) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&path));
    }
    let path = std::env::join_paths(paths).map_err(|e| e.to_string())?;
    let start = Instant::now();
    let mut child = Command::new(exe)
        .env("PATH", path)
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| e.to_string())?;
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Faltan tuberías".into());
    };
    let writer = thread::spawn(move || stdin.write_all(&input));
    let reader = thread::spawn(move || {
        let mut b = Vec::with_capacity(bound);
        stdout
            .take((bound + 1) as u64)
            .read_to_end(&mut b)
            .map(|_| b)
    });
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        if start.elapsed() > Duration::from_secs(600) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("CUDA multilayer excedió diez minutos".into());
        }
        thread::sleep(Duration::from_millis(20));
    };
    writer
        .join()
        .map_err(|_| "Escritura abortada")?
        .map_err(|e| e.to_string())?;
    let bytes = reader
        .join()
        .map_err(|_| "Lectura abortada")?
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("CUDA multilayer {status}"));
    }
    Ok((bytes, start.elapsed().as_millis()))
}
pub struct Generated {
    pub tokens: Vec<u32>,
    pub ended: bool,
    pub unexpected_special: bool,
}
pub struct Generation {
    pub items: Vec<Generated>,
    pub elapsed_ms: u128,
    pub kernel_ms: f32,
    pub allocated_mib: u32,
}
pub fn generate(
    root: &Path,
    c: Shape,
    w: &[f32],
    prompts: &[Vec<usize>],
    eos: usize,
    limit: usize,
) -> Result<Generation, String> {
    let count = c.parameters()?;
    if w.len() != count
        || w.iter().any(|x| !x.is_finite())
        || !(1..=32).contains(&prompts.len())
        || !(1..=256).contains(&limit)
        || eos < 256
        || eos >= c.vocab
    {
        return Err("Contrato de generación inválido".into());
    }
    let mut input = Vec::new();
    let mut put = |n: u32| input.extend_from_slice(&n.to_le_bytes());
    for n in [
        0x42444731,
        1,
        c.vocab as u32,
        c.dim as u32,
        c.heads as u32,
        c.layers as u32,
        c.ff as u32,
        c.context as u32,
        prompts.len() as u32,
        limit as u32,
        eos as u32,
    ] {
        put(n);
    }
    for p in prompts {
        if p.is_empty() || p.len() > c.context || p.iter().any(|x| *x >= c.vocab) {
            return Err("Prompt fuera de contexto".into());
        }
        put(p.len() as u32);
        for i in 0..c.context {
            put(p.get(i).copied().unwrap_or(0) as u32);
        }
    }
    for &x in w {
        put(x.to_bits());
    }
    let bound = 36 + 4 * prompts.len() * (2 + limit);
    let (b, elapsed) = invoke(root, input, bound)?;
    if b.len() != bound {
        return Err("Salida de generación incorrecta".into());
    }
    let u = |i: usize| u32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap());
    let ms = f32::from_bits(u(8));
    if u(0) != 0x42444731
        || u(1) != 1
        || u(4) as usize != count
        || u(5) as usize != prompts.len()
        || u(6) as usize != limit
        || !ms.is_finite()
        || ms < 0.
    {
        return Err("Cabecera de generación inválida".into());
    }
    let mut items = Vec::new();
    for i in 0..prompts.len() {
        let start = 9 + i * (2 + limit);
        let n = u(start) as usize;
        let status = u(start + 1);
        if n > limit || status > 2 {
            return Err("Secuencia inválida".into());
        }
        let tokens: Vec<_> = (start + 2..start + 2 + n).map(u).collect();
        if tokens.iter().any(|&t| t as usize >= eos) {
            return Err("Token de generación fuera del vocabulario".into());
        }
        items.push(Generated {
            tokens,
            ended: status == 1,
            unexpected_special: status == 2,
        });
    }
    Ok(Generation {
        items,
        elapsed_ms: elapsed,
        kernel_ms: ms,
        allocated_mib: u(7),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_masks_and_shapes() {
        let c = Shape {
            vocab: 16,
            dim: 8,
            heads: 2,
            layers: 2,
            ff: 16,
            context: 4,
        };
        let w = vec![0.; c.parameters().unwrap()];
        let r = Sample {
            tokens: vec![1, 2, 3, 4],
            targets: vec![-1, 3, 4, -1],
        };
        assert!(encode(c, &w, std::slice::from_ref(&r), 0.001, true).is_ok());
        assert!(encode(
            c,
            &w,
            &[Sample {
                targets: vec![-1; 4],
                ..r
            }],
            0.001,
            true
        )
        .is_err());
    }
}
