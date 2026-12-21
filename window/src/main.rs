#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
//! Abre la interfaz nativa si ya está compilada. La anterior queda disponible.
fn main() {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::path::Path;
        use std::process::Command;
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let legacy = std::env::args_os().skip(1).any(|a| a == "--legacy");
        if !legacy {
            for name in [
                "native/target/release/boddy-native.exe",
                "native/target/debug/boddy-native.exe",
            ] {
                let binary = here.join(name);
                if binary.is_file() && Command::new(binary).spawn().is_ok() {
                    return;
                }
            }
        }
        let script = here.join("Start-Boddy.ps1");
        let _ = Command::new("powershell.exe")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-STA", "-File"])
            .arg(script)
            .creation_flags(0x08000000)
            .spawn();
    }
    #[cfg(not(windows))]
    eprintln!("La interfaz de Boddy requiere Windows.");
}
