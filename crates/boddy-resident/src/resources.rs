//! Guardas conservadoras de recursos antes de estudiar: no se inspeccionan documentos.
use serde_json::{json, Value};
#[cfg(windows)]
use std::{
    io::Read,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[cfg(windows)]
fn host() -> Option<Value> {
    let system = std::path::PathBuf::from(std::env::var_os("SystemRoot")?);
    let program = system.join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let script = r#"$ErrorActionPreference='Stop'; $cpu=(Get-CimInstance Win32_Processor | Measure-Object LoadPercentage -Maximum).Maximum; $ram=(Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory; $busy=@(Get-Process -Name blender,llama-server,plusd-vulkan,UnrealEditor,Godot,cyberpunk2077,dota2,Warframe.x64 -ErrorAction SilentlyContinue).Count -gt 0; if($null -eq $cpu -or $null -eq $ram){throw 'no measurement'}; @{cpu=[int]$cpu;free_ram_mib=[long]($ram/1024);busy=$busy}|ConvertTo-Json -Compress"#;
    let mut command = Command::new(program);
    use std::os::windows::process::CommandExt;
    command.creation_flags(0x08000000);
    let mut child = command
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None) if start.elapsed() < Duration::from_secs(8) => {
                std::thread::sleep(Duration::from_millis(50))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut raw = String::new();
    child
        .stdout
        .take()?
        .take(4097)
        .read_to_string(&mut raw)
        .ok()?;
    if raw.len() > 4096 {
        return None;
    }
    serde_json::from_str(&raw).ok()
}
#[cfg(not(windows))]
fn host() -> Option<Value> {
    None
}

fn allowed(host: &Value, gpu: &Value) -> bool {
    host["cpu"].as_u64().is_some_and(|n| n < 75)
        && host["free_ram_mib"].as_u64().is_some_and(|n| n >= 2048)
        && host["busy"] == false
        && (gpu["available"] != true
            || (gpu["utilization_percent"].as_u64().is_some_and(|n| n < 70)
                && gpu["free_mib"].as_u64().is_some_and(|n| n >= 2048)))
}
pub fn sample() -> Value {
    let host = host().unwrap_or(Value::Null);
    let gpu = boddy_telemetry::snapshot();
    let gpu_allowed = allowed(&host, &gpu)
        && gpu["available"] == true
        && gpu["utilization_percent"].as_u64().is_some_and(|n| n < 30)
        && gpu["free_mib"].as_u64().is_some_and(|n| n >= 4096);
    json!({"host":host,"gpu":gpu,"allow_light_study":allowed(&host,&gpu),"allow_gpu_training":gpu_allowed,
        "scope":"muestra instantánea; no se cierran procesos ni se reserva VRAM por adelantado"})
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn busy_low_memory_or_unknown_cpu_blocks() {
        let good = json!({"cpu":25,"free_ram_mib":4000,"busy":false});
        let gpu = json!({"available":true,"utilization_percent":10,"free_mib":7000});
        assert!(allowed(&good, &gpu));
        for (key, value) in [
            ("busy", json!(true)),
            ("cpu", json!(90)),
            ("free_ram_mib", json!(1000)),
        ] {
            let mut bad = good.clone();
            bad[key] = value;
            assert!(!allowed(&bad, &gpu));
        }
        assert!(!allowed(&Value::Null, &gpu));
        let mut busy = gpu;
        busy["utilization_percent"] = json!(90);
        assert!(!allowed(&good, &busy));
    }
}
