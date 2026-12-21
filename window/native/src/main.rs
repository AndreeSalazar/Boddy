#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(windows)]
mod host;
#[cfg(windows)]
mod studio;

#[cfg(windows)]
fn main() {
    studio::launch();
}
#[cfg(not(windows))]
fn main() {
    eprintln!("La primera versión nativa de Boddy usa el backend Windows.");
}
