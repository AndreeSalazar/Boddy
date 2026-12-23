//! Closed binary bridge to the CUDA lexical next-token trainer.
use std::{
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
const MAGIC: u32 = 0x42444c31;
const VERSION: u32 = 2;
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub vocab: usize,
    pub dim: usize,
    pub context: usize,
    pub history: usize,
}
impl Shape {
    pub fn parameters(self) -> Result<usize, String> {
        if !(8..=4096).contains(&self.vocab)
            || !(8..=128).contains(&self.dim)
            || !(16..=256).contains(&self.context)
            || self.history < 4
            || self.history >= self.context
        {
            return Err("Forma CUDA léxica inválida".into());
        }
        Ok(5 * self.vocab * self.dim + self.context * self.dim + self.vocab)
    }
}
#[derive(Clone)]
pub struct Sample {
    pub prompt: Vec<usize>,
    pub history: Vec<usize>,
    pub target: usize,
}
pub struct Trained {
    pub weights: Vec<f32>,
    pub losses: Vec<f32>,
    pub gradient: Option<Vec<f32>>,
    pub accumulator: Option<Vec<f32>>,
    pub sm: (u32, u32),
    pub vram_mib: u32,
    pub allocated_mib: u32,
    pub kernel_ms: f32,
    pub elapsed_ms: u128,
}
fn encode(
    c: Shape,
    w: &[f32],
    rows: &[Sample],
    rate: f32,
    grad: bool,
    initial_acc: Option<&[f32]>,
) -> Result<Vec<u8>, String> {
    let count = c.parameters()?;
    if w.len() != count
        || w.iter().any(|x| !x.is_finite())
        || initial_acc
            .is_some_and(|a| a.len() != count || a.iter().any(|x| !x.is_finite() || *x < 0.0))
        || !(1..=150000).contains(&rows.len())
        || !(0.001..=1.).contains(&rate)
    {
        return Err("Contrato CUDA inválido".into());
    }
    let mut b = Vec::new();
    let mut put = |v: u32| b.extend_from_slice(&v.to_le_bytes());
    for n in [
        MAGIC,
        VERSION,
        c.vocab as u32,
        c.dim as u32,
        c.context as u32,
        c.history as u32,
        rows.len() as u32,
        u32::from(grad),
        u32::from(initial_acc.is_some()),
        rate.to_bits(),
    ] {
        put(n);
    }
    for sample in rows {
        if sample.prompt.is_empty()
            || sample.prompt.len() > c.context - c.history
            || sample.history.is_empty()
            || sample.history.len() > c.history
            || sample.target >= c.vocab
            || sample
                .prompt
                .iter()
                .chain(&sample.history)
                .any(|t| *t >= c.vocab)
        {
            return Err("Ejemplo CUDA léxico inválido".into());
        }
        for n in [sample.prompt.len(), sample.history.len(), sample.target] {
            put(n as u32);
        }
        for &t in sample.prompt.iter().chain(&sample.history) {
            put(t as u32);
        }
    }
    for &x in w {
        put(x.to_bits());
    }
    if let Some(a) = initial_acc {
        for &x in a {
            put(x.to_bits());
        }
    }
    Ok(b)
}
fn size(c: Shape, steps: usize, grad: bool) -> Result<usize, String> {
    Ok(40 + 4 * steps + 4 * c.parameters()? * (if grad { 3 } else { 1 }))
}
fn decode(
    c: Shape,
    rows: usize,
    grad: bool,
    bytes: &[u8],
    elapsed: u128,
) -> Result<Trained, String> {
    if bytes.len() != size(c, rows, grad)? {
        return Err("Tamaño de CUDA léxico incorrecto".into());
    }
    let u = |i: usize| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap());
    let count = c.parameters()?;
    let ms = f32::from_bits(u(9));
    if u(0) != MAGIC
        || u(1) != VERSION
        || u(2) < 5
        || u(3) > 9
        || u(4) == 0
        || u(5) as usize != count
        || u(6) as usize != rows
        || u(8) != u32::from(grad)
        || !ms.is_finite()
        || ms < 0.
    {
        return Err("Cabecera CUDA léxica inválida".into());
    }
    let read = |start: usize, n: usize| -> Result<Vec<f32>, String> {
        let a: Vec<_> = (start..start + n).map(|i| f32::from_bits(u(i))).collect();
        if a.iter().any(|x| !x.is_finite()) {
            return Err("Resultado CUDA no finito".into());
        }
        Ok(a)
    };
    let losses = read(10, rows)?;
    if losses.iter().any(|x| *x < 0.) {
        return Err("Pérdida negativa".into());
    }
    let start = 10 + rows;
    let weights = read(start, count)?;
    let gradient = if grad {
        Some(read(start + count, count)?)
    } else {
        None
    };
    let accumulator = if grad {
        let a = read(start + 2 * count, count)?;
        if a.iter().any(|x| *x < 0.) {
            return Err("Acumulador negativo".into());
        }
        Some(a)
    } else {
        None
    };
    Ok(Trained {
        weights,
        losses,
        gradient,
        accumulator,
        sm: (u(2), u(3)),
        vram_mib: u(4),
        allocated_mib: u(7),
        kernel_ms: ms,
        elapsed_ms: elapsed,
    })
}
pub fn train(
    root: &Path,
    c: Shape,
    w: &[f32],
    rows: &[Sample],
    rate: f32,
    grad: bool,
) -> Result<Trained, String> {
    train_resume(root, c, w, rows, rate, grad, None)
}
pub fn train_resume(
    root: &Path,
    c: Shape,
    w: &[f32],
    rows: &[Sample],
    rate: f32,
    grad: bool,
    initial_acc: Option<&[f32]>,
) -> Result<Trained, String> {
    let input = encode(c, w, rows, rate, grad, initial_acc)?;
    let bound = size(c, rows.len(), grad)?;
    if !cfg!(windows) {
        return Err("Puente CUDA léxico Windows".into());
    }
    let bin = root.join("target/cuda/boddy-cuda-lexical.exe");
    if !bin.is_file() {
        return Err("Compila tools/Build-CudaLexical.ps1".into());
    }
    let started = Instant::now();
    let mut child = Command::new(bin)
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| e.to_string())?;
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Faltan tuberías CUDA".into());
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
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if started.elapsed() > Duration::from_secs(600) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("CUDA excedió límite de 10 minutos".into());
        }
        thread::sleep(Duration::from_millis(20));
    };
    writer
        .join()
        .map_err(|_| "Escritura CUDA abortada")?
        .map_err(|e| e.to_string())?;
    let bytes = reader
        .join()
        .map_err(|_| "Lectura CUDA abortada")?
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("CUDA terminó {status}"));
    }
    decode(c, rows.len(), grad, &bytes, started.elapsed().as_millis())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn closed_shape_and_bounds() {
        let c = Shape {
            vocab: 16,
            dim: 8,
            context: 32,
            history: 8,
        };
        let w = vec![0.; c.parameters().unwrap()];
        let sample = Sample {
            prompt: vec![1, 2],
            history: vec![3, 3],
            target: 5,
        };
        assert!(encode(c, &w, std::slice::from_ref(&sample), 0.1, true, None).is_ok());
        let invalid = Sample {
            target: 16,
            ..sample
        };
        assert!(encode(c, &w, &[invalid], 0.1, false, None).is_err());
        assert!(encode(c, &w, &[], 0.1, false, None).is_err());
        assert!(decode(c, 1, false, &[], 0).is_err());
    }
}
