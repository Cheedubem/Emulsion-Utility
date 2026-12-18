// Hide the console window on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod config;
mod noise;
#[cfg(windows)]
mod win;

#[cfg(windows)]
fn main() {
    win::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Emulsion only runs on Windows.");
}
