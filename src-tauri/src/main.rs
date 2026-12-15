#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#[cfg_attr(target_os = "macos", path = "macos/credentials.rs")]
mod credentials;
mod desktop;
mod quick_note;
#[cfg_attr(target_os = "macos", path = "macos/file_types.rs")]
mod file_types;
fn main() {
    desktop::run()
}
