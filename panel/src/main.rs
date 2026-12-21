// Hide the console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Emulsion control panel.
//!
//! This app does very little on purpose. The panel (HTML in ../ui) edits
//! %APPDATA%\Emulsion\config.json, and the engine (emulsion.exe) notices the
//! change within a second. The commands below are the only things the page
//! cannot do by itself.

use serde::Serialize;
use tauri::{LogicalSize, Manager};
use std::path::PathBuf;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

const NO_WINDOW: u32 = 0x0800_0000;
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

fn config_path() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("Emulsion").join("config.json")
}

/// The engine sits next to this exe.
fn engine_path() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.join("emulsion.exe"))
}

#[derive(Serialize)]
struct Monitor {
    name: String, // e.g. "DISPLAY1", same key the engine uses
    width: u32,
    height: u32,
    primary: bool,
}

#[tauri::command]
fn read_config() -> String {
    std::fs::read_to_string(config_path()).unwrap_or_else(|_| "{}".into())
}

/// Writes the file in one step so the engine never reads a half-written file.
#[tauri::command]
fn write_config(json: String) -> Result<(), String> {
    serde_json::from_str::<serde_json::Value>(&json).map_err(|e| e.to_string())?;
    let path = config_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_monitors() -> Vec<Monitor> {
    monitors::list()
}

/// Starts the engine if it is not running. It allows only one copy, so
/// starting it twice is harmless.
#[tauri::command]
fn launch_engine() {
    if let Some(p) = engine_path() {
        if p.exists() {
            let _ = std::process::Command::new(p).spawn();
        }
    }
}

fn reg(args: &[&str]) -> bool {
    let mut c = std::process::Command::new("reg");
    c.args(args);
    #[cfg(windows)]
    c.creation_flags(NO_WINDOW);
    c.output().map(|o| o.status.success()).unwrap_or(false)
}

#[tauri::command]
fn get_autostart() -> bool {
    reg(&["query", RUN_KEY, "/v", "Emulsion"])
}

#[tauri::command]
fn set_autostart(on: bool) -> bool {
    if on {
        match engine_path() {
            Some(p) => reg(&["add", RUN_KEY, "/v", "Emulsion", "/t", "REG_SZ", "/d", &format!("\"{}\"", p.display()), "/f"]),
            None => false,
        }
    } else {
        reg(&["delete", RUN_KEY, "/v", "Emulsion", "/f"])
    }
}

#[cfg(windows)]
mod monitors {
    use super::Monitor;
    use std::mem::{size_of, zeroed};
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Graphics::Gdi::*;

    /// Flag Windows sets on the main display (value from the Windows headers).
    const MONITORINFOF_PRIMARY: u32 = 1;

    unsafe extern "system" fn callback(hmon: HMONITOR, _: HDC, _: *mut RECT, lp: LPARAM) -> BOOL {
        let list = &mut *(lp as *mut Vec<Monitor>);
        let mut mi: MONITORINFOEXW = zeroed();
        mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(hmon, &mut mi as *mut MONITORINFOEXW as *mut MONITORINFO) != 0 {
            let r = mi.monitorInfo.rcMonitor;
            let (mut w, mut h) = ((r.right - r.left) as u32, (r.bottom - r.top) as u32);
            // Real pixel size, even if Windows is scaling this app.
            let mut dm: DEVMODEW = zeroed();
            dm.dmSize = size_of::<DEVMODEW>() as u16;
            if EnumDisplaySettingsW(mi.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut dm) != 0 {
                w = dm.dmPelsWidth;
                h = dm.dmPelsHeight;
            }
            let n = mi.szDevice.iter().position(|&c| c == 0).unwrap_or(mi.szDevice.len());
            let name = String::from_utf16_lossy(&mi.szDevice[..n]);
            list.push(Monitor {
                name: name.trim_start_matches(r"\\.\").to_string(),
                width: w,
                height: h,
                primary: mi.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            });
        }
        1
    }

    pub fn list() -> Vec<Monitor> {
        let mut v: Vec<Monitor> = Vec::new();
        unsafe { EnumDisplayMonitors(null_mut(), null(), Some(callback), &mut v as *mut Vec<Monitor> as LPARAM) };
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v
    }
}

#[cfg(not(windows))]
mod monitors {
    use super::Monitor;
    pub fn list() -> Vec<Monitor> {
        Vec::new()
    }
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            // Fit the window to the screen it opens on (small laptop screens, scaled displays).
            if let Some(w) = app.get_webview_window("main") {
                if let Ok(Some(m)) = w.current_monitor() {
                    let scale = m.scale_factor();
                    let (sw, sh) = (m.size().width as f64 / scale, m.size().height as f64 / scale);
                    let _ = w.set_size(LogicalSize::new((sw - 80.0).min(1100.0), (sh - 130.0).min(720.0)));
                    let _ = w.center();
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![read_config, write_config, list_monitors, launch_engine, get_autostart, set_autostart])
        .run(tauri::generate_context!())
        .expect("failed to start the Emulsion panel");
}
