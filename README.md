<p align="center">
  <img src="assets/logo/emulsion-logo-dark.svg#gh-dark-mode-only" alt="Emulsion" height="72">
  <img src="assets/logo/emulsion-logo-light.svg#gh-light-mode-only" alt="Emulsion" height="72">
</p>

# Emulsion

System-wide film grain for Windows. Emulsion lays adjustable grain over your whole screen to hide **colour banding** on old or low-quality displays. It is the desktop successor to the Fine Grain Chrome extension (kept in `extension-legacy/`).

<!-- Add a before/after screenshot here: ![Before and after](docs/before-after.png) -->

## Why it exists

Some monitors, especially older ones running over VGA, show visible steps in gradients. Noise dithers those steps so the eye stops seeing hard edges. The Chrome extension did this for web pages only. Emulsion does it for everything on screen.

## Features

- Grain on every display, with separate settings per monitor
- Intensity, grain size, softness, contrast, density, dark/light balance and colour amount, with fine-adjust buttons and typed values
- Still or moving grain, grey or coloured, speed up to 60 fps
- Gamma, dimmer and warmth controls
- Presets, plus a before/after banding preview in the control panel
- Tray icon and an `Alt+G` hotkey to switch grain on and off
- The Emulsion window itself is kept clear of grain, so its before/after preview stays accurate
- Auto-hide taskbar keeps working
- Installer, or a portable zip
- Optional: keep the grain out of screenshots and screen recordings

## Project layout

```
engine/             Rust app: overlay windows, tray icon, hotkey, settings reload
  src/noise.rs      Grain generator (no dependencies, unit tested)
  src/config.rs     Settings file shared with the control panel
  src/win.rs        Windows code: overlay windows, tray, timers
ui/                 Control panel page (HTML, CSS, JS)
panel/              Tauri app that shows the panel and reads/writes the settings file
installer/          Inno Setup script for Emulsion-Setup.exe
assets/             Logo files and the script that generates them (make_logo.py)
extension-legacy/   The original Chrome extension
```

Settings live in `%APPDATA%\Emulsion\config.json`. The control panel writes the file and the engine picks up changes within a second.

## Build (Windows)

```
cd engine
cargo test
cargo build --release     # engine/target/release/emulsion.exe
```

Pushing to GitHub builds everything: see `.github/workflows/build.yml`. Each run has two downloads under **Artifacts**:

- `emulsion-installer`: `Emulsion-Setup.exe`. Installs for the current user (no administrator prompt), adds a Start menu entry, an uninstaller and an optional start with Windows. Windows SmartScreen may warn about an unsigned installer: choose **More info**, then **Run anyway**.
- `emulsion-portable`: a zip with `emulsion.exe` (the engine) and `emulsion-panel.exe` (the control panel). Keep them in the same folder.

To build the panel yourself: `cargo build --release --features custom-protocol --manifest-path panel/Cargo.toml`.

## How it works

- One click-through, always-on-top window per monitor.
- The grain is drawn once into a bitmap larger than the screen. Each animation frame only changes which part of the bitmap is shown, so no noise is regenerated and CPU use stays low.
- Windows cannot blend an overlay with the desktop the way CSS `soft-light` does. Emulsion draws light and dark specks with varying transparency instead, which brightens and darkens evenly and breaks up banding the same way.

## Current status

- [x] Grain generator (tested)
- [x] Overlay per monitor, tray icon, `Alt+G`, settings reload (written, first Windows build pending)
- [x] Control panel design
- [x] Connect the control panel to the engine with Tauri (written, first build pending)
- [ ] Gamma, dimmer, warmth and schedule in the engine (the panel already saves them)
- [x] Start with Windows switch, installer and portable zip (written, first build pending)
- [x] Panel in three tabs that fit a 1366 x 768 screen
- [x] Grain skips the Emulsion window, 1 pixel edge gap for the auto-hide taskbar, icon in the exe and tray (written, first build pending)
- [ ] First tested release (`emulsion.exe`)

## Optimization plan

Right now the goal is only to prove that everything runs. Once the first release works, this is the order for making it lean. Nothing here is implemented yet, so changes can be committed one at a time.

1. **Measure first.** Record CPU, memory and GPU use per monitor in still and moving modes, on the VGA monitor and on a newer one, so every change has a before and after number.
2. **Cut memory.** Shrink the margin bitmap the animation slides around in, and reuse one bitmap across monitors with the same settings.
3. **Cut wake-ups.** Skip the one-second settings check when nothing changed, and stop the animation timers while the screen is off or the session is locked.
4. **Stop work nobody sees.** Pause the grain on minimised or locked sessions, and lower the animation speed on battery.
5. **Faster regeneration.** Make slider changes feel instant by rebuilding the grain only when its settings actually change, and keep the old frame until the new one is ready.
6. **GPU animation.** If moving grain still costs too much CPU, move it to a DirectComposition shader so the CPU does almost nothing per frame.
7. **Smaller download.** Check the release build size and trim unused code.

## Roadmap

The four features planned after the first release, in priority order.

- [ ] **Banding wizard.** Shows a gradient on each screen and raises the grain until the bands vanish, then saves the value for that monitor, so a new screen needs no guesswork
- [ ] **Auto-pause by app.** Turns the grain off for chosen programs such as games or colour-critical tools, and back on when you leave them
- [ ] **Profiles with hotkeys.** For example Work, Movie and Night, each switching grain, dimming and warmth together with one key press
- [ ] **Blue-noise grain.** A smoother grain type that hides banding just as well at lower intensity

Have an idea? Open an issue.

## Known limits

- Exclusive-fullscreen games and the Windows UAC prompt screen hide the overlay.
- The taskbar, Start menu, search and quick-settings panels are not covered. Windows draws them above any normal app. Covering them would need a signed exe with UIAccess permission.
- Hiding grain from screenshots needs Windows 10 version 2004 or newer.

## Built with

Rust (`windows-sys`), HTML, CSS and JavaScript. Tauri is planned for the control panel.

## License

MIT
