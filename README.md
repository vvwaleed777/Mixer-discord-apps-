<div align="center">

# Windows Audio Balancer (موازن الصوت)

**Ultra-lightweight Rust audio mixer & volume balancer with real Liquid Glass optics (Direct3D 11 + HLSL).**  
**مكسر صوت ديسكورد لويندوز بلغة Rust وتصميم Liquid Glass حقيقي بحجم 452 KB فقط وبدون أي اعتماديات.**

[![Latest Release](https://img.shields.io/github/v/release/vvwaleed777/Mixer-discord-apps-?style=flat-square&color=34C759)](https://github.com/vvwaleed777/Mixer-discord-apps-/releases/latest)
[![Build & Release](https://img.shields.io/github/actions/workflow/status/vvwaleed777/Mixer-discord-apps-/build.yml?branch=main&style=flat-square)](https://github.com/vvwaleed777/Mixer-discord-apps-/actions)
[![Downloads](https://img.shields.io/github/downloads/vvwaleed777/Mixer-discord-apps-/total?style=flat-square&color=5865F2)](https://github.com/vvwaleed777/Mixer-discord-apps-/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg?style=flat-square)](LICENSE)
![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11%20(x64)-0078D6?style=flat-square)
![Rust](https://img.shields.io/badge/Rust-D3D11%20%2B%20HLSL-orange?style=flat-square)
![Size](https://img.shields.io/badge/Size-452%20KB-success?style=flat-square)

### [⬇️ Download Latest Release / تحميل آخر نسخة (v2.0.0)](https://github.com/vvwaleed777/Mixer-discord-apps-/releases/latest)

</div>

---

## ✨ What's New in v2.0.0 (Rust + Liquid Glass)

- **Rewritten in Pure Rust (`452 KB` standalone `.exe`):** Down from `74.6 MB` (.NET 8) — **169× smaller**, zero runtime dependencies, instant startup.
- **Real GPU Liquid Glass (`Direct3D 11` + `HLSL`):** Ported from the measured iOS 26 optical model in `liquidglass-1.0.0`:
  - Signed distance field (`sdRoundRect`) with wide-epsilon gradient (`axisFade`).
  - Exact Snell refraction (`IOR = 1.5`, superellipse bevel `p = 2.0`) & C1 interior blend.
  - RGB chromatic dispersion (`0.018`), 19-tap rotated disc blur, mirrored edge band echo.
  - Two-sided bevel lighting (`(-0.35, -0.94)`), Schlick Fresnel (`F0 = 0.04`), and hover/press Gaussian glow & magnifier.
- **Organized 3-Tab Interface (Arabic RTL & English LTR + Dark/Light Glass):**
  1. **التوازن / Mixer:** Liquid slider, 3 quick modes (**Balanced / Call / Gaming**), live Apps & Discord level cards with `−`/`+`, and Dynamic Island controls.
  2. **الجزيرة والاختصارات / Island & Keys:** Press-to-capture global hotkeys (`Esc` cancels, `Win` supported), step size (`2% / 5% / 10% / 20%`), island position (**Top / Left / Right**), multi-monitor picker, color swatches, and OBS capture-hide toggle.
  3. **الإعدادات / Settings:** Discord process name(s) (supports `DiscordPTB`, `DiscordCanary`, `DiscordDevelopment`, or comma-separated lists like `Discord, Teams`), start minimized, run with Windows, reset, and **in-app GitHub updater**.
- **Click-Through Dynamic Island Overlay:** True `WS_EX_TRANSPARENT` layered window, DPI-aware multi-monitor positioning, smooth slide animations on Top/Left/Right edges, and optional `WDA_EXCLUDEFROMCAPTURE` hiding from OBS/screen capture.
- **Headset-Ready WASAPI Engine:** Controls both `Role.Multimedia` and `Role.Communications` endpoints and preserves manual `Mute` states.
- **In-App Auto-Updater (WinHTTP):** Click **Update / تحديث** to check, download, and apply new GitHub Releases automatically.

---

## Quick Start / طريقة التشغيل

1. Download **`WindowsAudioBalancer.exe`** from [Releases](https://github.com/vvwaleed777/Mixer-discord-apps-/releases/latest) (only ~452 KB, no installer needed).
2. Open Discord, then run `WindowsAudioBalancer.exe`.
3. Drag the slider, pick a quick mode, or press **`Page Up` / `Page Down`** anytime (even inside fullscreen games).
4. Click **Update / تحديث** in the top bar anytime to check for future releases.

> Note: The previous C# / WPF version is preserved under the [`v1.1.0` tag](https://github.com/vvwaleed777/Mixer-discord-apps-/releases/tag/v1.1.0).

---

## Build From Source / البناء من الكود المصدري

Requirements: **Windows 10/11** and **Rust stable** (`cargo`).

```powershell
cargo test --locked
cargo build --release --locked
```

Output binary: `target/release/windows-audio-balancer.exe`.

---

## How to Publish Future Updates

1. Bump `version` in `Cargo.toml`.
2. Commit and push to `main`.
3. Push a version tag (e.g., `v2.1.0`):
   ```bash
   git tag v2.1.0
   git push origin v2.1.0
   ```
4. GitHub Actions automatically tests, builds, and publishes `WindowsAudioBalancer.exe` + `AudioSplitter-By.waleed.zip` to Releases. Users update directly from inside the app!

---

## Project Structure

```text
├── .github/workflows/build.yml   # Automated Rust test, build & release on v* tags
├── assets/app.ico                # Application icon
├── src/
│   ├── main.rs                   # Win32 shell, tray icon, 3-tab Liquid Glass UI & tests
│   ├── glass_shader.hlsl         # D3D11 HLSL Liquid Glass optical shader (SM 4.0)
│   ├── renderer.rs               # Direct3D 11 + Direct2D + DirectWrite renderer
│   ├── overlay.rs                # Click-through Dynamic Island overlay
│   ├── audio.rs                  # WASAPI session controller (Multimedia + Communications)
│   ├── hotkey.rs                 # Global WH_KEYBOARD_LL hook
│   ├── display.rs                # DPI-aware multi-monitor detection
│   ├── settings.rs               # Atomic JSON settings + Windows startup registration
│   └── updater.rs                # WinHTTP GitHub Releases self-updater
├── Cargo.toml
└── Cargo.lock
```

## License

Released under the [MIT License](LICENSE).
