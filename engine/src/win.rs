//! Windows side of the engine: one click-through, always-on-top layered
//! window per monitor, a tray icon, the Alt+G hotkey and settings reload.
//!
//! How the animation works (same idea as the Chrome extension): the grain is
//! drawn once into a bitmap that is larger than the screen. Each frame we
//! only tell Windows to show a different region of that bitmap, so no noise
//! is regenerated and CPU use stays low.

use crate::config::{Config, Grain};
use crate::noise::{self, Params, Rng};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::time::SystemTime;

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_NOREPEAT};
use windows_sys::Win32::UI::Shell::{ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_TRAY: u32 = WM_APP + 1;
const TIMER_POLL: usize = 100;
const TIMER_HOLE: usize = 101;
const HOTKEY_TOGGLE: i32 = 1;
const CMD_TOGGLE: usize = 1;
const CMD_SETTINGS: usize = 2;
const CMD_QUIT: usize = 3;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

// ---------------------------------------------------------------------
// One overlay window (one per monitor)
// ---------------------------------------------------------------------

struct Overlay {
    hwnd: HWND,
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    w: i32,
    h: i32,
    pad: i32,
    animated: bool,
    interval_ms: u32,
    /// Top-left of the window on the virtual screen.
    x: i32,
    y: i32,
    /// Area currently cut out for the Emulsion panel (left, top, right, bottom), window coordinates.
    hole: Cell<Option<[i32; 4]>>,
}

impl Overlay {
    unsafe fn new(rect: RECT, g: &Grain, exclude_capture: bool, rng: &mut Rng) -> Option<Overlay> {
        // Leave a 1 pixel strip uncovered on every edge. Windows needs the mouse to
        // reach the true screen edge to reveal an auto-hide taskbar.
        let rect = RECT { left: rect.left + 1, top: rect.top + 1, right: rect.right - 1, bottom: rect.bottom - 1 };
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        // Spare bitmap margin the animation slides around in.
        let pad = if g.animated { ((g.size * 24.0) as i32).max(64) } else { 0 };
        let (bw, bh) = (w + 2 * pad, h + 2 * pad);

        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let mut bmi: BITMAPINFO = zeroed();
        bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = bw;
        bmi.bmiHeader.biHeight = -bh; // top-down
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;
        let mut bits: *mut c_void = null_mut();
        let bmp = CreateDIBSection(screen, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        ReleaseDC(null_mut(), screen);
        if bmp.is_null() || bits.is_null() {
            DeleteDC(dc);
            return None;
        }
        let old = SelectObject(dc, bmp);

        let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (bw * bh) as usize);
        let params = Params { intensity: g.intensity, size: g.size, contrast: g.contrast, softness: g.softness, mono: g.mono, balance: g.balance, density: g.density, chroma: g.chroma };
        noise::render(pixels, bw as usize, bh as usize, &params, rng);

        let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let class = wide("EmulsionOverlay");
        let hwnd = CreateWindowExW(ex, class.as_ptr(), null(), WS_POPUP, rect.left, rect.top, w, h, null_mut(), null_mut(), GetModuleHandleW(null()), null());
        if hwnd.is_null() {
            SelectObject(dc, old);
            DeleteObject(bmp);
            DeleteDC(dc);
            return None;
        }
        if exclude_capture {
            // WDA_EXCLUDEFROMCAPTURE (Windows 10 2004+). Ignored on older builds.
            SetWindowDisplayAffinity(hwnd, 0x11);
        }
        let o = Overlay { hwnd, dc, bmp, old, w, h, pad, animated: g.animated, interval_ms: 1000 / g.fps.clamp(1, 60), x: rect.left, y: rect.top, hole: Cell::new(None) };
        o.present(pad, pad);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        Some(o)
    }

    /// Shows the (ox, oy) region of the bitmap in the window.
    unsafe fn present(&self, ox: i32, oy: i32) {
        let src = POINT { x: ox, y: oy };
        let size = SIZE { cx: self.w, cy: self.h };
        let blend = BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: 1 };
        UpdateLayeredWindow(self.hwnd, null_mut(), null(), &size, self.dc, &src, 0, &blend, ULW_ALPHA);
    }

    /// Cuts the Emulsion panel window out of the grain so its preview stays clean.
    /// `panel` is the panel's rectangle on the screen, or None when it is closed.
    unsafe fn set_hole(&self, panel: Option<RECT>) {
        let local = panel.and_then(|r| {
            let (l, t) = ((r.left - self.x).max(0), (r.top - self.y).max(0));
            let (rr, b) = ((r.right - self.x).min(self.w), (r.bottom - self.y).min(self.h));
            if rr > l && b > t { Some([l, t, rr, b]) } else { None }
        });
        if local == self.hole.get() {
            return; // nothing moved
        }
        self.hole.set(local);
        match local {
            None => {
                SetWindowRgn(self.hwnd, null_mut(), 1);
            }
            Some([l, t, r, b]) => {
                let full = CreateRectRgn(0, 0, self.w, self.h);
                let cut = CreateRectRgn(l, t, r, b);
                CombineRgn(full, full, cut, RGN_DIFF);
                DeleteObject(cut);
                SetWindowRgn(self.hwnd, full, 1); // Windows owns `full` from here
            }
        }
    }

    unsafe fn jump(&self, rng: &mut Rng) {
        let span = (2 * self.pad + 1) as u32;
        self.present((rng.next_u32() % span) as i32, (rng.next_u32() % span) as i32);
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}

// ---------------------------------------------------------------------
// App state
// ---------------------------------------------------------------------

struct App {
    main: HWND,
    cfg: Config,
    cfg_stamp: Option<SystemTime>,
    paused: bool, // Alt+G / tray toggle, not saved
    overlays: Vec<Overlay>,
    rng: Rng,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `f` on the app state. Skips quietly if the state is already borrowed
/// (can happen when a nested message arrives during a rebuild).
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

unsafe extern "system" fn enum_monitor(hmon: HMONITOR, _: HDC, _: *mut RECT, lp: LPARAM) -> BOOL {
    let list = &mut *(lp as *mut Vec<(String, RECT)>);
    let mut mi: MONITORINFOEXW = zeroed();
    mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(hmon, &mut mi as *mut MONITORINFOEXW as *mut MONITORINFO) != 0 {
        let n = mi.szDevice.iter().position(|&c| c == 0).unwrap_or(mi.szDevice.len());
        let name = String::from_utf16_lossy(&mi.szDevice[..n]);
        list.push((name.trim_start_matches(r"\\.\").to_string(), mi.monitorInfo.rcMonitor));
    }
    1
}

fn monitors() -> Vec<(String, RECT)> {
    let mut list: Vec<(String, RECT)> = Vec::new();
    unsafe { EnumDisplayMonitors(null_mut(), null(), Some(enum_monitor), &mut list as *mut _ as LPARAM) };
    list
}

fn stamp() -> Option<SystemTime> {
    std::fs::metadata(Config::path()).and_then(|m| m.modified()).ok()
}

/// Where the Emulsion panel window is, if it is open and not minimised.
unsafe fn panel_rect() -> Option<RECT> {
    let title = wide("Emulsion");
    let hwnd = FindWindowW(null(), title.as_ptr());
    if hwnd.is_null() || IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
        return None;
    }
    let mut r: RECT = zeroed();
    if GetWindowRect(hwnd, &mut r) == 0 {
        return None;
    }
    Some(r)
}

impl App {
    unsafe fn update_holes(&self) {
        let p = panel_rect();
        for o in &self.overlays {
            o.set_hole(p);
        }
    }

    /// Tears down all overlays and builds them again from the current config.
    unsafe fn rebuild(&mut self) {
        for i in 0..self.overlays.len() {
            KillTimer(self.main, 1 + i);
        }
        self.overlays.clear();
        if !self.cfg.enabled || self.paused {
            return;
        }
        for (name, rect) in monitors() {
            let m = self.cfg.monitor(&name).clone();
            if !m.enabled || m.grain.intensity <= 0.0 {
                continue;
            }
            if let Some(o) = Overlay::new(rect, &m.grain, self.cfg.exclude_from_capture, &mut self.rng) {
                let id = 1 + self.overlays.len();
                if o.animated {
                    SetTimer(self.main, id, o.interval_ms, None);
                }
                self.overlays.push(o);
            }
        }
    }

    unsafe fn reload_if_changed(&mut self) {
        let now = stamp();
        if now != self.cfg_stamp {
            self.cfg_stamp = now;
            self.cfg = Config::load();
            self.rebuild();
        }
        // Keep the grain above the taskbar and other topmost windows.
        for o in &self.overlays {
            SetWindowPos(o.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

// ---------------------------------------------------------------------
// Tray icon and menu
// ---------------------------------------------------------------------

unsafe fn tray_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut nid: NOTIFYICONDATAW = zeroed();
    nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY;
    // The drop icon embedded in this exe (resource 1), at the tray's small size.
    let mut icon = LoadImageW(GetModuleHandleW(null()), 1usize as *const u16, IMAGE_ICON, GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), LR_DEFAULTCOLOR) as HICON;
    if icon.is_null() {
        icon = LoadIconW(null_mut(), IDI_APPLICATION);
    }
    nid.hIcon = icon;
    for (i, c) in "Emulsion".encode_utf16().enumerate() {
        nid.szTip[i] = c;
    }
    nid
}

unsafe fn show_menu(hwnd: HWND) -> usize {
    let paused = with_app(|a| a.paused).unwrap_or(false);
    let menu = CreatePopupMenu();
    AppendMenuW(menu, MF_STRING, CMD_TOGGLE, wide(if paused { "Turn grain on" } else { "Turn grain off" }).as_ptr());
    AppendMenuW(menu, MF_STRING, CMD_SETTINGS, wide("Open settings").as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING, CMD_QUIT, wide("Quit").as_ptr());
    let mut pt: POINT = zeroed();
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd); // needed so the menu closes when clicking elsewhere
    // The app state must NOT be borrowed here: this call runs its own message loop.
    let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, null());
    DestroyMenu(menu);
    cmd as usize
}

unsafe fn run_command(hwnd: HWND, cmd: usize) {
    match cmd {
        CMD_TOGGLE => {
            with_app(|a| {
                a.paused = !a.paused;
                a.rebuild();
            });
        }
        CMD_SETTINGS => {
            // Open the control panel if it sits next to this exe, else the settings file.
            let panel = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("emulsion-panel.exe"))).filter(|p| p.exists());
            let target = panel.unwrap_or_else(Config::path);
            ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(&target.to_string_lossy()).as_ptr(), null(), null(), SW_SHOWNORMAL);
        }
        CMD_QUIT => {
            DestroyWindow(hwnd);
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------
// Window procedures
// ---------------------------------------------------------------------

unsafe extern "system" fn overlay_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    DefWindowProcW(hwnd, msg, wp, lp)
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            if wp == TIMER_POLL {
                with_app(|a| a.reload_if_changed());
            } else if wp == TIMER_HOLE {
                with_app(|a| a.update_holes());
            } else {
                with_app(|a| {
                    if let Some(o) = a.overlays.get(wp - 1) {
                        o.jump(&mut a.rng);
                    }
                });
            }
            0
        }
        WM_HOTKEY => {
            run_command(hwnd, CMD_TOGGLE);
            0
        }
        WM_DISPLAYCHANGE => {
            with_app(|a| a.rebuild());
            0
        }
        WM_TRAY => {
            match (lp & 0xFFFF) as u32 {
                WM_LBUTTONUP => run_command(hwnd, CMD_TOGGLE),
                WM_RBUTTONUP => {
                    let cmd = show_menu(hwnd);
                    run_command(hwnd, cmd);
                }
                _ => {}
            }
            0
        }
        WM_DESTROY => {
            let nid = tray_data(hwnd);
            Shell_NotifyIconW(NIM_DELETE, &nid);
            UnregisterHotKey(hwnd, HOTKEY_TOGGLE);
            // Dropping the overlays destroys their windows.
            with_app(|a| a.overlays.clear());
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

// ---------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------

pub fn run() {
    unsafe {
        // Real pixel coordinates on high-DPI screens (PER_MONITOR_AWARE_V2 = -4).
        SetProcessDpiAwarenessContext(-4isize as *mut c_void);

        // Only one copy at a time.
        let name = wide("Local\\EmulsionEngine");
        let mutex = CreateMutexW(null(), 0, name.as_ptr());
        if mutex.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }

        let hinst = GetModuleHandleW(null());
        let classes: [(&str, WNDPROC); 2] = [("EmulsionMain", Some(main_proc)), ("EmulsionOverlay", Some(overlay_proc))];
        for (class, proc_) in classes {
            let cname = wide(class);
            let mut wc: WNDCLASSW = zeroed();
            wc.lpfnWndProc = proc_;
            wc.hInstance = hinst;
            wc.lpszClassName = cname.as_ptr();
            RegisterClassW(&wc);
        }

        let class = wide("EmulsionMain");
        let main = CreateWindowExW(0, class.as_ptr(), null(), 0, 0, 0, 0, 0, null_mut(), null_mut(), hinst, null());
        if main.is_null() {
            return;
        }

        let seed = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
        let cfg = Config::load();
        APP.with(|a| {
            *a.borrow_mut() = Some(App { main, cfg, cfg_stamp: stamp(), paused: false, overlays: Vec::new(), rng: Rng::new(seed) });
        });
        with_app(|a| a.rebuild());

        let nid = tray_data(main);
        Shell_NotifyIconW(NIM_ADD, &nid);
        RegisterHotKey(main, HOTKEY_TOGGLE, MOD_ALT | MOD_NOREPEAT, 0x47); // Alt+G
        SetTimer(main, TIMER_POLL, 1000, None);
        SetTimer(main, TIMER_HOLE, 80, None);

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
