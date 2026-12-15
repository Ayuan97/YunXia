#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod credentials;
mod desktop;
mod quick_note;
#[cfg(windows)]
mod file_types;
fn main() {
    desktop::run()
}
