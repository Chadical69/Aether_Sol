#[cfg(target_os = "android")]
extern crate self as aether;
#[cfg(target_os = "android")]
#[path = "main.rs"]
mod shell;
#[cfg(target_os = "android")]
#[tauri::mobile_entry_point]
pub fn run() { shell::main(); }

pub mod audio;
pub mod database;
pub mod decoder;
pub mod dsp;
pub mod library;
pub mod lyrics;
pub mod metadata;
pub mod playlist;

