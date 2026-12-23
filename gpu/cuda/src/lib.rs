//! Host seguro Rust para un proceso de entrenamiento CUDA con protocolo binario cerrado.
//! El proceso nativo no recibe texto, rutas de datos ni comandos del modelo.
use std::{
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    time::Instant,
};

pub mod lexical;
pub mod moe;
pub mod multilayer;
pub const FEATURES: usize = 256;
pub const WIDE_FEATURES: usize = 1024;
pub const DIALOGUE_FEATURES: usize = 4096;
pub const VOCAB: usize = 96;
pub const POSITIONS: usize = 12;
pub const EXTENDED_POSITIONS: usize = 32;
pub const PARAMETERS: usize = FEATURES * VOCAB * POSITIONS;
const MAGIC: u32 = 0x42444331;
const VERSION: u32 = 1;
pub fn positions_for_weights(count: usize) -> Option<usize> {
    if count == WIDE_FEATURES * VOCAB * EXTENDED_POSITIONS
        || count == DIALOGUE_FEATURES * VOCAB * EXTENDED_POSITIONS
    {
        Some(EXTENDED_POSITIONS)
    } else {
        [POSITIONS, EXTENDED_POSITIONS]
            .into_iter()
            .find(|p| FEATURES * VOCAB * p == count)
    }
}
pub fn features_for_weights(count: usize) -> Option<usize> {
    positions_for_weights(count).map(|p| count / (VOCAB * p))
}
fn output_size(count: usize) -> usize {
    6 * 4 + count * 4
}
#[cfg(test)]
const OUTPUT: usize = 6 * 4 + PARAMETERS * 4;

pub struct Example<'a> {
    pub features: &'a [usize],
    pub targets: &'a [usize],
}
pub struct Trained {
    pub weights: Vec<f32>,
    pub sm: (u32, u32),
    pub vram_mib: u32,
    pub gpu_kernel_ms: f32,
    pub elapsed_ms: u128,
}

fn encode(initial: &[f32], rows: &[Example<'_>], epochs: u64) -> Result<Vec<u8>, String> {
    let positions = positions_for_weights(initial.len()).ok_or("Forma CUDA incompatible.")?;
    let features = features_for_weights(initial.len()).ok_or("Forma CUDA incompatible.")?;
    if initial.iter().any(|v| !v.is_finite())
        || !(1..=256).contains(&rows.len())
        || !(1..=100).contains(&epochs)
    {
        return Err("Contrato CUDA fuera de límites.".into());
    }
    let mut bytes = Vec::with_capacity(initial.len() * 4 + rows.len() * 1160);
    let mut put = |v: u32| bytes.extend_from_slice(&v.to_le_bytes());
    for value in [
        MAGIC,
        VERSION,
        features as u32,
        VOCAB as u32,
        positions as u32,
        epochs as u32,
        rows.len() as u32,
    ] {
        put(value);
    }
    for row in rows {
        if row.features.is_empty()
            || row.features.len() > features
            || row.targets.is_empty()
            || row.targets.len() > positions
            || row.features.iter().any(|f| *f >= features)
            || row.features.windows(2).any(|p| p[0] >= p[1])
            || row.targets.iter().any(|t| *t >= VOCAB)
        {
            return Err("Ejemplo CUDA incompatible o índices duplicados.".into());
        }
        put(row.features.len() as u32);
        put(row.targets.len() as u32);
        for &f in row.features {
            put(f as u32);
        }
        for &t in row.targets {
            put(t as u32);
        }
    }
    for &w in initial {
        put(w.to_bits());
    }
    Ok(bytes)
}
fn decode(bytes: &[u8], elapsed_ms: u128, count: usize) -> Result<Trained, String> {
    if positions_for_weights(count).is_none() || bytes.len() != output_size(count) {
        return Err("Tamaño de respuesta CUDA incorrecto.".into());
    }
    let words = bytes
        .chunks_exact(4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect::<Vec<_>>();
    let gpu_kernel_ms = f32::from_bits(words[5]);
    if words[0] != MAGIC
        || words[1] != VERSION
        || words[2] < 5
        || words[3] > 9
        || words[4] == 0
        || !gpu_kernel_ms.is_finite()
        || gpu_kernel_ms < 0.0
    {
        return Err("Cabecera CUDA incompatible.".into());
    }
    let weights = words[6..]
        .iter()
        .map(|v| f32::from_bits(*v))
        .collect::<Vec<_>>();
    if weights.iter().any(|v| !v.is_finite()) {
        return Err("CUDA devolvió pesos no finitos.".into());
    }
    Ok(Trained {
        weights,
        sm: (words[2], words[3]),
        vram_mib: words[4],
        gpu_kernel_ms,
        elapsed_ms,
    })
}
pub fn train(
    root: &Path,
    initial: &[f32],
    rows: &[Example<'_>],
    epochs: u64,
) -> Result<Trained, String> {
    let input = encode(initial, rows, epochs)?;
    let output = output_size(initial.len());
    if !cfg!(windows) {
        return Err("El puente CUDA de esta entrega requiere Windows.".into());
    }
    let binary = root.join("target/cuda/boddy-cuda-trainer.exe");
    if !binary.is_file() {
        return Err("Compila primero tools/Build-Cuda.ps1".into());
    }
    let started = Instant::now();
    let mut child = Command::new(&binary)
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| e.to_string())?;
    let outcome = (|| -> Result<Vec<u8>, String> {
        let mut stdin = child.stdin.take().ok_or("Entrada CUDA ausente")?;
        stdin.write_all(&input).map_err(|e| e.to_string())?;
        drop(stdin);
        let mut bytes = Vec::with_capacity(output);
        child
            .stdout
            .take()
            .ok_or("Salida CUDA ausente")?
            .take((output + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() != output {
            return Err("Salida CUDA fuera del tamaño esperado.".into());
        }
        Ok(bytes)
    })();
    if outcome.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let bytes = outcome?;
    if !status.success() {
        return Err(format!("Entrenador CUDA terminó: {status}"));
    }
    decode(&bytes, started.elapsed().as_millis(), initial.len())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_invalid_contract() {
        let w = vec![0.0; PARAMETERS];
        assert!(encode(
            &w,
            &[Example {
                features: &[1, 1],
                targets: &[2]
            }],
            1
        )
        .is_err());
        assert!(encode(
            &w,
            &[Example {
                features: &[FEATURES],
                targets: &[2]
            }],
            1
        )
        .is_err());
        assert!(encode(
            &w,
            &[Example {
                features: &[1],
                targets: &[VOCAB]
            }],
            1
        )
        .is_err());
        assert!(encode(
            &w,
            &[Example {
                features: &[1],
                targets: &[2]
            }],
            101
        )
        .is_err());
        assert!(encode(&[], &[], 1).is_err());
        let data = encode(
            &w,
            &[Example {
                features: &[0, 3],
                targets: &[2, 0],
            }],
            5,
        )
        .unwrap();
        assert_eq!(&data[..4], &MAGIC.to_le_bytes());
        assert_eq!(data.len(), (7 + 2 + 2 + 2 + PARAMETERS) * 4);
    }
    #[test]
    fn accepts_extended_shape_without_breaking_v1() {
        let weights = vec![0.0; FEATURES * VOCAB * EXTENDED_POSITIONS];
        let targets = vec![1; 20];
        let encoded = encode(
            &weights,
            &[Example {
                features: &[0, 1],
                targets: &targets,
            }],
            1,
        )
        .unwrap();
        assert_eq!(u32::from_le_bytes(encoded[16..20].try_into().unwrap()), 32);
        assert!(encode(
            &vec![0.0; PARAMETERS],
            &[Example {
                features: &[0, 1],
                targets: &targets
            }],
            1
        )
        .is_err());
    }
    #[test]
    fn accepts_wide_shape_and_checks_feature_bounds() {
        let n = WIDE_FEATURES * VOCAB * EXTENDED_POSITIONS;
        assert_eq!(features_for_weights(n), Some(1024));
        assert_eq!(positions_for_weights(n), Some(32));
        let weights = vec![0.0; n];
        let buf = encode(
            &weights,
            &[Example {
                features: &[0, 900],
                targets: &[1],
            }],
            1,
        )
        .unwrap();
        assert_eq!(u32::from_le_bytes(buf[8..12].try_into().unwrap()), 1024);
        assert!(encode(
            &weights,
            &[Example {
                features: &[1024],
                targets: &[1]
            }],
            1
        )
        .is_err());
    }
    #[test]
    fn rejects_incorrect_response() {
        assert!(decode(&[], 0, PARAMETERS).is_err());
        let mut bytes = vec![0u8; OUTPUT];
        assert!(decode(&bytes, 0, PARAMETERS).is_err());
        for (i, v) in [MAGIC, VERSION, 8, 6, 12288, 1.0f32.to_bits()]
            .iter()
            .enumerate()
        {
            bytes[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        assert_eq!(
            decode(&bytes, 3, PARAMETERS).unwrap().weights.len(),
            PARAMETERS
        );
        bytes[24..28].copy_from_slice(&f32::NAN.to_bits().to_le_bytes());
        assert!(decode(&bytes, 3, PARAMETERS).is_err());
    }
}
