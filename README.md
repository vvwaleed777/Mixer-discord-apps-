<div align="center">

# Windows Audio Balancer (موازن الصوت)

**Separate & balance audio between Discord and all other Windows apps in real time.**  
**مكسر صوت لويندوز للفصل بين الديسكورد وباقي التطبيقات باختصارات عالمية وجزيرة ديناميكية.**

[![Latest Release](https://img.shields.io/github/v/release/vvwaleed777/Mixer-discord-apps-?style=flat-square&color=34C759)](https://github.com/vvwaleed777/Mixer-discord-apps-/releases/latest)
[![Build & Release](https://img.shields.io/github/actions/workflow/status/vvwaleed777/Mixer-discord-apps-/build.yml?branch=main&style=flat-square)](https://github.com/vvwaleed777/Mixer-discord-apps-/actions)
[![Downloads](https://img.shields.io/github/downloads/vvwaleed777/Mixer-discord-apps-/total?style=flat-square&color=5865F2)](https://github.com/vvwaleed777/Mixer-discord-apps-/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg?style=flat-square)](LICENSE)
![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11%20(x64)-0078D6?style=flat-square)
![.NET](https://img.shields.io/badge/.NET-8.0-512BD4?style=flat-square)

### [⬇️ Download Latest Release / تحميل آخر نسخة](https://github.com/vvwaleed777/Mixer-discord-apps-/releases/latest)

</div>

---

## Screenshots / صور التطبيق

<p align="center">
  <img width="380" alt="Dynamic Island Overlay" src="https://github.com/user-attachments/assets/dd0cb4ac-ccc7-415f-a52d-1467da53422f" />
  <br />
  <img width="420" alt="Main Control Panel" src="https://github.com/user-attachments/assets/d7eaa788-b6e1-472e-aff6-83d67c0e131c" />
</p>

---

## Features / المزايا

| Feature | الوصف |
|---|---|
| **Independent WASAPI Audio Groups** | يفصل صوت **Discord** عن باقي التطبيقات (**Apps**) عبر جلسات الصوت بدون لمس الصوت الرئيسي للويندوز |
| **Headset / Communications Device Support** | يدعم `Role.Communications` بجانب `Role.Multimedia` (حتى لو سماعة المكالمات منفصلة عن صوت الألعاب) |
| **Discord Variants & Multi-Process** | يتعرّف تلقائياً على `Discord`, `DiscordPTB`, `DiscordCanary`, `DiscordDevelopment` أو أي قائمة مفصولة بفواصل مثل `Discord, Teams` |
| **Global Hotkeys (Works in Games)** | اختصارات كيبورد عالمية (`WH_KEYBOARD_LL`) تعمل داخل الألعاب بملء الشاشة، مع `Page Up` و`Page Down` افتراضياً |
| **Dynamic Island Overlay** | جزيرة ديناميكية بأوضاع **أعلى / يسار / يمين**، تمرير النقرات (**Click-Through**)، دعم تعدد الشاشات وDPI، ألوان مخصّصة، وخيار **إخفاء عن البث والتصوير (OBS)** |
| **In-App Auto Updater** | زر **«تحديث / Update»** داخل البرنامج مربوط مباشرة بـ GitHub Releases للتحميل والتحديث وإعادة التشغيل بضغطة واحدة |
| **Arabic & English + Dark/Light Themes** | واجهة ثنائية اللغة (عربي / إنجليزي) وثيم داكن وفاتح |
| **Quick Modes & Presets** | أوضاع سريعة: متوازن (`0`)، مكالمة (`65`)، لعب ومشاهدة (`-65`) |
| **Safe & Lightweight** | حفظ ذري لـ `settings.json`، حماية من التشغيل المزدوج، أيقونة في شريط المهام، والحفاظ على الكتم اليدوي (`Mute`) |

---

## Quick Start / طريقة التشغيل

1. Download **`WindowsAudioBalancer.exe`** from [Releases](https://github.com/vvwaleed777/Mixer-discord-apps-/releases/latest) (no installer or .NET runtime required).
2. Double-click `WindowsAudioBalancer.exe`.
3. Use the balance slider, quick modes, or press `Page Up` / `Page Down` (customizable inside the app).
4. If Windows SmartScreen warns about an unsigned app, click **More info → Run anyway** (أكثر من المعلومات → تشغيل على أي حال).
5. To check for newer versions later, click the **Update / تحديث** button in the top bar.

Settings are stored in: `%APPDATA%\WindowsAudioBalancer\settings.json`.

---

## How to Publish Future Updates / كيف تنشر تحديثاً جديداً مستقبلاً

This repo includes automatic CI/CD builds via GitHub Actions. Whenever you finish a new update:

1. Bump `<Version>`, `<AssemblyVersion>`, and `<FileVersion>` in `WindowsAudioBalancer/WindowsAudioBalancer.csproj`.
2. Commit & push your changes to `main`.
3. Push a version tag (example: `v1.2.0`):
   ```bash
   git tag v1.2.0
   git push origin v1.2.0
   ```
4. GitHub Actions automatically builds, tests, and publishes `WindowsAudioBalancer.exe` + `AudioSplitter-By.waleed.zip` to Releases.
5. Every user who clicks **Update / تحديث** inside the app will automatically see and install `v1.2.0`!

---

## Build From Source / البناء من الكود المصدري

Requirements: **Windows 10/11** and **.NET 8 SDK**.

```powershell
dotnet restore WindowsAudioBalancer.sln
dotnet build WindowsAudioBalancer.sln -c Release
dotnet test WindowsAudioBalancer.sln -c Release
```

Publish a compressed single-file executable:

```powershell
dotnet publish WindowsAudioBalancer/WindowsAudioBalancer.csproj `
  -c Release -r win-x64 --self-contained true `
  -p:PublishSingleFile=true `
  -p:EnableCompressionInSingleFile=true `
  -p:IncludeNativeLibrariesForSelfExtract=true `
  -p:DebugType=none `
  -o publish
```

---

## Project Structure / هيكل المشروع

```text
WindowsAudioBalancer.sln
├── .github/workflows/build.yml        # Auto build, test & release on v* tags
├── WindowsAudioBalancer/
│   ├── Helpers/
│   │   ├── ColorHelper.cs             # Hex color parsing & validation
│   │   ├── DisplayHelper.cs           # DPI-aware multi-monitor detection
│   │   └── NativeMethods.cs           # Win32 API imports
│   ├── Models/
│   │   ├── AppSettings.cs             # Settings model & validation
│   │   └── HotkeyBinding.cs           # Hotkey representation & matching
│   ├── Services/
│   │   ├── AudioService.cs            # WASAPI per-session audio controller
│   │   ├── HotkeyService.cs           # Global low-level keyboard hook
│   │   ├── SettingsService.cs         # Atomic JSON persistence & startup entry
│   │   └── UpdateService.cs           # GitHub Releases updater
│   ├── Themes/
│   │   ├── DarkTheme.xaml
│   │   └── LightTheme.xaml
│   ├── App.xaml(.cs)
│   ├── MainWindow.xaml(.cs)
│   └── OverlayWindow.xaml(.cs)
└── WindowsAudioBalancer.Tests/        # xUnit unit tests
```

## License

Released under the [MIT License](LICENSE).
