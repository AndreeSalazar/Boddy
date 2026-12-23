#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(windows)]
mod companion;
#[cfg(windows)]
mod host;
#[cfg(windows)]
mod studio;
#[cfg(windows)]
mod voice;

#[cfg(windows)]
fn main() {
    if std::env::args().any(|a| a == "--companion") {
        companion::launch();
    } else {
        studio::launch();
    }
}
#[cfg(not(windows))]
fn main() {
    eprintln!("La primera versión nativa de Boddy usa el backend Windows.");
}
