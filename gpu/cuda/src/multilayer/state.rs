//! Bounded streaming file transport for large tensors. No giant host byte vectors.
use super::{toolkit, Sample, Shape, MAGIC, VERSION};
use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
#[derive(Clone, Debug)]
pub struct StateFiles {
    pub weights: PathBuf,
    pub first: PathBuf,
    pub second: PathBuf,
}
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub rate: f32,
    pub offset: usize,
    pub schedule: usize,
}
pub struct Report {
    pub losses: Vec<f32>,
    pub accuracy: Vec<f32>,
    pub sm: (u32, u32),
    pub vram_mib: u32,
    pub allocated_mib: u32,
    pub kernel_ms: f32,
    pub elapsed_ms: u128,
}
fn header(c: Shape, rows: &[Sample], options: Options, flags: u32) -> Result<Vec<u8>, String> {
    c.parameters()?;
    if !(1..=20000).contains(&rows.len())
        || !(0.0..=0.01).contains(&options.rate)
        || options.schedule > 2_000_000
        || options
            .offset
            .checked_add(rows.len())
            .map_or(true, |n| n > options.schedule)
    {
        return Err("Contrato de estado inválido".into());
    }
    let mut out = Vec::new();
    let mut put = |n: u32| out.extend_from_slice(&n.to_le_bytes());
    for n in [
        MAGIC,
        VERSION,
        c.vocab as u32,
        c.dim as u32,
        c.heads as u32,
        c.layers as u32,
        c.ff as u32,
        c.context as u32,
        rows.len() as u32,
        flags,
        options.rate.to_bits(),
        options.offset as u32,
        options.schedule as u32,
    ] {
        put(n)
    }
    for r in rows {
        if r.tokens.len() != c.context
            || r.targets.len() != c.context
            || r.tokens.iter().any(|&x| x >= c.vocab)
            || r.targets.iter().any(|&x| x < -1 || x >= c.vocab as i32)
            || !r.targets.iter().any(|&x| x >= 0)
        {
            return Err("Muestra inválida".into());
        }
        for &x in &r.tokens {
            put(x as u32)
        }
        for &x in &r.targets {
            put(x as u32)
        }
    }
    Ok(out)
}
fn input(root: &Path, p: &Path, n: u64) -> Result<File, String> {
    let target = p.canonicalize().map_err(|e| e.to_string())?;
    if !target.starts_with(root) {
        return Err("Tensor fuera de Boddy".into());
    }
    let f = File::open(target).map_err(|e| e.to_string())?;
    if f.metadata().map_err(|e| e.to_string())?.len() != n {
        return Err("Tamaño de tensor incorrecto".into());
    }
    Ok(f)
}
fn output(root: &Path, p: &Path) -> Result<File, String> {
    let parent = p
        .parent()
        .ok_or("Ruta sin directorio")?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if !parent.starts_with(root) {
        return Err("Salida fuera de Boddy".into());
    }
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(parent.join(p.file_name().ok_or("Ruta sin nombre")?))
        .map_err(|e| e.to_string())
}
fn receive_tensor(reader: &mut impl Read, mut dest: File, n: u64) -> Result<(), String> {
    let count = io::copy(&mut reader.take(n), &mut dest).map_err(|e| e.to_string())?;
    if count != n {
        return Err("Tensor CUDA truncado".into());
    }
    dest.sync_all().map_err(|e| e.to_string())
}
fn parse(c: Shape, steps: usize, flags: u32, b: &[u8], elapsed: u128) -> Result<Report, String> {
    if b.len() != 40 + steps * 12 {
        return Err("Cabecera truncada".into());
    }
    let u = |i: usize| u32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap());
    let ms = f32::from_bits(u(9));
    if u(0) != MAGIC
        || u(1) != VERSION
        || u(2) < 5
        || u(4) == 0
        || u(5) as usize != c.parameters()?
        || u(6) as usize != steps
        || u(8) != flags
        || !ms.is_finite()
        || ms < 0.
    {
        return Err("Cabecera streaming inválida".into());
    }
    let losses: Vec<_> = (10..10 + steps).map(|i| f32::from_bits(u(i))).collect();
    let accuracy: Vec<_> = (10 + steps..10 + 2 * steps)
        .map(|i| f32::from_bits(u(i)))
        .collect();
    if losses.iter().any(|x| !x.is_finite() || *x < 0.)
        || accuracy.iter().any(|x| !(0.0..=1.0001).contains(x))
    {
        return Err("Métricas CUDA inválidas".into());
    }
    Ok(Report {
        losses,
        accuracy,
        sm: (u(2), u(3)),
        vram_mib: u(4),
        allocated_mib: u(7),
        kernel_ms: ms,
        elapsed_ms: elapsed,
    })
}
/// Stream a weight file plus optional Adam moments, and receive all three new tensors.
pub fn run(
    root: &Path,
    c: Shape,
    weights: &Path,
    resume: Option<&StateFiles>,
    rows: &[Sample],
    options: Options,
    dest: Option<&StateFiles>,
) -> Result<Report, String> {
    let count = c.parameters()?;
    let n = (count as u64) * 4;
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    if (options.offset > 0) != resume.is_some() || (options.rate > 0.) != dest.is_some() {
        return Err("Estado Adam incoherente".into());
    }
    let flags = (if dest.is_some() { 2 } else { 4 }) | (if resume.is_some() { 8 } else { 0 });
    let head = header(c, rows, options, flags)?;
    let mut sources = vec![input(&root, weights, n)?];
    if let Some(s) = resume {
        sources.push(input(&root, &s.first, n)?);
        sources.push(input(&root, &s.second, n)?);
    }
    let mut outputs = Vec::new();
    if let Some(s) = dest {
        for p in [&s.weights, &s.first, &s.second] {
            outputs.push(output(&root, p)?);
        }
    }
    let bin = root.join("target/cuda/boddy-cuda-multilayer.exe");
    if !bin.is_file() {
        return Err("Compila Build-CudaMultilayer.ps1".into());
    }
    let mut paths = vec![toolkit(&root)?];
    if let Some(path) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&path));
    }
    let path = std::env::join_paths(paths).map_err(|e| e.to_string())?;
    let start = Instant::now();
    let mut child = Command::new(bin)
        .env("PATH", path)
        .current_dir(&root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| e.to_string())?;
    let (Some(mut stdin), Some(mut stdout)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Tuberías ausentes".into());
    };
    let writer = thread::spawn(move || -> Result<(), String> {
        stdin.write_all(&head).map_err(|e| e.to_string())?;
        for mut source in sources {
            if io::copy(&mut source, &mut stdin).map_err(|e| e.to_string())? != n {
                return Err("Lectura parcial de pesos".into());
            }
        }
        Ok(())
    });
    let steps = rows.len();
    let reader = thread::spawn(move || -> Result<Vec<u8>, String> {
        let mut b = vec![0u8; 40 + steps * 12];
        stdout.read_exact(&mut b).map_err(|e| e.to_string())?;
        // Validate the header before accepting the large tensor streams.
        let _ = parse(c, steps, flags, &b, 0)?;
        for f in outputs {
            receive_tensor(&mut stdout, f, n)?;
        }
        let mut extra = [0u8; 1];
        if stdout.read(&mut extra).map_err(|e| e.to_string())? != 0 {
            return Err("Bytes adicionales de salida".into());
        }
        Ok(b)
    });
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        if start.elapsed() > Duration::from_secs(600) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = writer.join();
            let _ = reader.join();
            return Err("Entrenamiento excedió 10 minutos".into());
        }
        thread::sleep(Duration::from_millis(25));
    };
    let sent = writer.join().map_err(|_| "Escritura abortada")?;
    let got = reader.join().map_err(|_| "Lectura abortada")?;
    if !status.success() {
        return Err(format!("CUDA streaming terminó {status}"));
    }
    sent?;
    parse(c, steps, flags, &got?, start.elapsed().as_millis())
}
/// Same persistent CUDA inference path, but the weight file is streamed by chunks.
pub fn generate_file(
    root: &Path,
    c: Shape,
    weights: &Path,
    prompts: &[Vec<usize>],
    eos: usize,
    limit: usize,
) -> Result<super::Generation, String> {
    let count = c.parameters()?;
    if !(1..=32).contains(&prompts.len())
        || !(1..=256).contains(&limit)
        || eos < 256
        || eos >= c.vocab
    {
        return Err("Contrato de generación inválido".into());
    }
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let n = count as u64 * 4;
    let mut source = input(&root, weights, n)?;
    let mut head = Vec::new();
    let mut put = |x: u32| head.extend_from_slice(&x.to_le_bytes());
    for x in [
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
        put(x);
    }
    for p in prompts {
        if p.is_empty() || p.len() > c.context || p.iter().any(|x| *x >= c.vocab) {
            return Err("Prompt inválido".into());
        }
        put(p.len() as u32);
        for i in 0..c.context {
            put(p.get(i).copied().unwrap_or(0) as u32);
        }
    }
    let bin = root.join("target/cuda/boddy-cuda-multilayer.exe");
    let mut paths = vec![toolkit(&root)?];
    if let Some(p) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&p));
    }
    let path = std::env::join_paths(paths).map_err(|e| e.to_string())?;
    let start = Instant::now();
    let mut child = Command::new(bin)
        .env("PATH", path)
        .current_dir(&root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| e.to_string())?;
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Tuberías ausentes".into());
    };
    let writer = thread::spawn(move || -> Result<(), String> {
        stdin.write_all(&head).map_err(|e| e.to_string())?;
        if io::copy(&mut source, &mut stdin).map_err(|e| e.to_string())? != n {
            return Err("Peso truncado".into());
        }
        Ok(())
    });
    let bound = 36 + 4 * prompts.len() * (2 + limit);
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
            let _ = writer.join();
            let _ = reader.join();
            return Err("Generación excedió 10 minutos".into());
        }
        thread::sleep(Duration::from_millis(25));
    };
    let sent = writer.join().map_err(|_| "Escritura abortada")?;
    let got = reader.join().map_err(|_| "Lectura abortada")?;
    if !status.success() {
        return Err(format!("CUDA generación: {status}"));
    }
    sent?;
    let b = got.map_err(|e| e.to_string())?;
    if b.len() != bound {
        return Err("Respuesta de generación truncada".into());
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
        return Err("Cabecera inválida".into());
    }
    let mut items = Vec::new();
    for i in 0..prompts.len() {
        let s = 9 + i * (2 + limit);
        let n = u(s) as usize;
        let status = u(s + 1);
        if n > limit || status > 2 {
            return Err("Secuencia inválida".into());
        }
        let tokens: Vec<_> = (s + 2..s + 2 + n).map(u).collect();
        if tokens.iter().any(|&t| t as usize >= eos) {
            return Err("Token inválido".into());
        }
        items.push(super::Generated {
            tokens,
            ended: status == 1,
            unexpected_special: status == 2,
        });
    }
    Ok(super::Generation {
        items,
        elapsed_ms: start.elapsed().as_millis(),
        kernel_ms: ms,
        allocated_mib: u(7),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schedule_guard() {
        let c = Shape {
            vocab: 16,
            dim: 8,
            heads: 2,
            layers: 2,
            ff: 16,
            context: 4,
        };
        let row = Sample {
            tokens: vec![1, 2, 3, 4],
            targets: vec![-1, 3, 4, -1],
        };
        assert!(header(
            c,
            std::slice::from_ref(&row),
            Options {
                rate: 0.001,
                offset: 1,
                schedule: 2
            },
            10
        )
        .is_ok());
        assert!(header(
            c,
            &[row],
            Options {
                rate: 0.001,
                offset: 2,
                schedule: 2
            },
            10
        )
        .is_err());
    }
}
