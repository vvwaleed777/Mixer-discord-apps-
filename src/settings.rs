use std::fs;
use std::path::PathBuf;
use windows::core::PCWSTR;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_SZ,
};

pub const ALLOWED_STEP_SIZES: [f64; 4] = [2.0, 5.0, 10.0, 20.0];
pub const DEFAULT_APPS_COLOR: &str = "#FF34C759";
pub const DEFAULT_DISCORD_COLOR: &str = "#FF5865F2";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayPosition {
    Top,
    Left,
    Right,
}

impl OverlayPosition {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Top => "Top",
            Self::Left => "Left",
            Self::Right => "Right",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "left" => Self::Left,
            "right" => Self::Right,
            _ => Self::Top,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HotkeySpec {
    pub vk: u32,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

impl HotkeySpec {
    pub fn new(vk: u32, ctrl: bool, alt: bool, shift: bool, win: bool) -> Self {
        Self {
            vk,
            ctrl,
            alt,
            shift,
            win,
        }
    }

    pub fn default_apps() -> Self {
        Self::new(0x21, false, false, false, false) // VK_PRIOR (Page Up)
    }

    pub fn default_discord() -> Self {
        Self::new(0x22, false, false, false, false) // VK_NEXT (Page Down)
    }

    pub fn matches(&self, vk: u32, ctrl: bool, alt: bool, shift: bool, win: bool) -> bool {
        self.vk == vk
            && self.ctrl == ctrl
            && self.alt == alt
            && self.shift == shift
            && self.win == win
    }

    pub fn display(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl".to_string());
        }
        if self.alt {
            parts.push("Alt".to_string());
        }
        if self.shift {
            parts.push("Shift".to_string());
        }
        if self.win {
            parts.push("Win".to_string());
        }
        parts.push(vk_display_name(self.vk));
        parts.join(" + ")
    }
}

pub fn vk_display_name(vk: u32) -> String {
    match vk {
        0x21 => "Page Up".into(),
        0x22 => "Page Down".into(),
        0x23 => "End".into(),
        0x24 => "Home".into(),
        0x25 => "Left".into(),
        0x26 => "Up".into(),
        0x27 => "Right".into(),
        0x28 => "Down".into(),
        0x2D => "Insert".into(),
        0x2E => "Delete".into(),
        0x20 => "Space".into(),
        0x09 => "Tab".into(),
        0x0D => "Enter".into(),
        0x08 => "Backspace".into(),
        0xC0 => "~".into(),
        0xBD => "-".into(),
        0xBB => "=".into(),
        0xDB => "[".into(),
        0xDD => "]".into(),
        0xBA => ";".into(),
        0xDE => "'".into(),
        0xBC => ",".into(),
        0xBE => ".".into(),
        0xBF => "/".into(),
        0x6A => "Num *".into(),
        0x6B => "Num +".into(),
        0x6D => "Num -".into(),
        0x6E => "Num .".into(),
        0x6F => "Num /".into(),
        0x60..=0x69 => format!("Num {}", vk - 0x60),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        0xA6 => "Browser Back".into(),
        0xA7 => "Browser Forward".into(),
        0xB0 => "Media Next".into(),
        0xB1 => "Media Prev".into(),
        0xB2 => "Media Stop".into(),
        0xB3 => "Play/Pause".into(),
        _ => format!("Key 0x{vk:02X}"),
    }
}

#[derive(Clone, Debug)]
pub struct AppSettings {
    pub step_size_percent: f64,
    pub apps_hotkey: HotkeySpec,
    pub discord_hotkey: HotkeySpec,
    pub discord_process_name: String,
    pub start_minimized_to_tray: bool,
    pub run_at_windows_startup: bool,
    pub show_volume_overlay: bool,
    pub hide_overlay_from_capture: bool,
    pub island_apps_color: String,
    pub island_discord_color: String,
    pub overlay_position: OverlayPosition,
    pub overlay_screen_index: i32,
    pub last_balance: f64,
    pub is_dark_theme: bool,
    pub use_english: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            step_size_percent: 10.0,
            apps_hotkey: HotkeySpec::default_apps(),
            discord_hotkey: HotkeySpec::default_discord(),
            discord_process_name: "Discord".to_string(),
            start_minimized_to_tray: true,
            run_at_windows_startup: false,
            show_volume_overlay: true,
            hide_overlay_from_capture: false,
            island_apps_color: DEFAULT_APPS_COLOR.to_string(),
            island_discord_color: DEFAULT_DISCORD_COLOR.to_string(),
            overlay_position: OverlayPosition::Top,
            overlay_screen_index: -1,
            last_balance: 0.0,
            is_dark_theme: true,
            use_english: false,
        }
    }
}

impl AppSettings {
    pub fn normalize(&mut self) {
        if !ALLOWED_STEP_SIZES
            .iter()
            .any(|v| (*v - self.step_size_percent).abs() < 0.01)
        {
            self.step_size_percent = 10.0;
        }
        if !self.last_balance.is_finite() {
            self.last_balance = 0.0;
        } else {
            self.last_balance = self.last_balance.clamp(-100.0, 100.0);
        }
        let trimmed = self.discord_process_name.trim();
        self.discord_process_name = if trimmed.is_empty() {
            "Discord".to_string()
        } else {
            trimmed.to_string()
        };
        if self.overlay_screen_index < -1 {
            self.overlay_screen_index = -1;
        }
        if parse_hex_color(&self.island_apps_color).is_none() {
            self.island_apps_color = DEFAULT_APPS_COLOR.to_string();
        }
        if parse_hex_color(&self.island_discord_color).is_none() {
            self.island_discord_color = DEFAULT_DISCORD_COLOR.to_string();
        }
    }

    pub fn to_json(&self) -> String {
        format!(
            concat!(
                "{{\n",
                "  \"stepSizePercent\": {},\n",
                "  \"appsHotkey\": {{ \"vk\": {}, \"ctrl\": {}, \"alt\": {}, \"shift\": {}, \"win\": {} }},\n",
                "  \"discordHotkey\": {{ \"vk\": {}, \"ctrl\": {}, \"alt\": {}, \"shift\": {}, \"win\": {} }},\n",
                "  \"discordProcessName\": \"{}\",\n",
                "  \"startMinimizedToTray\": {},\n",
                "  \"runAtWindowsStartup\": {},\n",
                "  \"showVolumeOverlay\": {},\n",
                "  \"hideOverlayFromCapture\": {},\n",
                "  \"islandAppsColor\": \"{}\",\n",
                "  \"islandDiscordColor\": \"{}\",\n",
                "  \"overlayPosition\": \"{}\",\n",
                "  \"overlayScreenIndex\": {},\n",
                "  \"lastBalance\": {},\n",
                "  \"isDarkTheme\": {},\n",
                "  \"useEnglish\": {}\n",
                "}}\n"
            ),
            self.step_size_percent,
            self.apps_hotkey.vk,
            self.apps_hotkey.ctrl,
            self.apps_hotkey.alt,
            self.apps_hotkey.shift,
            self.apps_hotkey.win,
            self.discord_hotkey.vk,
            self.discord_hotkey.ctrl,
            self.discord_hotkey.alt,
            self.discord_hotkey.shift,
            self.discord_hotkey.win,
            escape_json(&self.discord_process_name),
            self.start_minimized_to_tray,
            self.run_at_windows_startup,
            self.show_volume_overlay,
            self.hide_overlay_from_capture,
            escape_json(&self.island_apps_color),
            escape_json(&self.island_discord_color),
            self.overlay_position.as_str(),
            self.overlay_screen_index,
            self.last_balance,
            self.is_dark_theme,
            self.use_english,
        )
    }

    pub fn from_json(src: &str) -> Self {
        let mut s = Self::default();
        if let Some(v) = json_get_f64(src, "stepSizePercent") {
            s.step_size_percent = v;
        }
        if let Some(obj) = json_get_object(src, "appsHotkey") {
            s.apps_hotkey = parse_hotkey_obj(obj, s.apps_hotkey);
        }
        if let Some(obj) = json_get_object(src, "discordHotkey") {
            s.discord_hotkey = parse_hotkey_obj(obj, s.discord_hotkey);
        }
        if let Some(v) = json_get_string(src, "discordProcessName") {
            s.discord_process_name = v;
        }
        if let Some(v) = json_get_bool(src, "startMinimizedToTray") {
            s.start_minimized_to_tray = v;
        }
        if let Some(v) = json_get_bool(src, "runAtWindowsStartup") {
            s.run_at_windows_startup = v;
        }
        if let Some(v) = json_get_bool(src, "showVolumeOverlay") {
            s.show_volume_overlay = v;
        }
        if let Some(v) = json_get_bool(src, "hideOverlayFromCapture") {
            s.hide_overlay_from_capture = v;
        }
        if let Some(v) = json_get_string(src, "islandAppsColor") {
            s.island_apps_color = v;
        }
        if let Some(v) = json_get_string(src, "islandDiscordColor") {
            s.island_discord_color = v;
        }
        if let Some(v) = json_get_string(src, "overlayPosition") {
            s.overlay_position = OverlayPosition::from_str_lossy(&v);
        }
        if let Some(v) = json_get_i64(src, "overlayScreenIndex") {
            s.overlay_screen_index = v as i32;
        }
        if let Some(v) = json_get_f64(src, "lastBalance") {
            s.last_balance = v;
        }
        if let Some(v) = json_get_bool(src, "isDarkTheme") {
            s.is_dark_theme = v;
        }
        if let Some(v) = json_get_bool(src, "useEnglish") {
            s.use_english = v;
        }
        s.normalize();
        s
    }
}

pub struct SettingsStore {
    last_startup: Option<bool>,
}

impl SettingsStore {
    pub fn new() -> Self {
        Self { last_startup: None }
    }

    pub fn settings_dir() -> PathBuf {
        let appdata = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        appdata.join("WindowsAudioBalancer")
    }

    pub fn settings_path() -> PathBuf {
        Self::settings_dir().join("settings-rust.json")
    }

    pub fn load(&mut self) -> AppSettings {
        let path = Self::settings_path();
        if let Ok(content) = fs::read_to_string(&path) {
            let s = AppSettings::from_json(&content);
            self.last_startup = Some(s.run_at_windows_startup);
            return s;
        }
        let mut defaults = AppSettings::default();
        defaults.normalize();
        defaults
    }

    pub fn save(&mut self, settings: &mut AppSettings) {
        settings.normalize();
        let dir = Self::settings_dir();
        if fs::create_dir_all(&dir).is_ok() {
            let path = Self::settings_path();
            let tmp = dir.join("settings-rust.json.tmp");
            if fs::write(&tmp, settings.to_json()).is_ok() {
                let _ = fs::rename(&tmp, &path);
            }
        }
        if self.last_startup != Some(settings.run_at_windows_startup) {
            apply_startup_registration(settings.run_at_windows_startup);
            self.last_startup = Some(settings.run_at_windows_startup);
        }
    }
}

fn apply_startup_registration(enabled: bool) {
    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
        .encode_utf16()
        .collect();
    let name: Vec<u16> = "WindowsAudioBalancer\0".encode_utf16().collect();

    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            Some(0),
            KEY_SET_VALUE,
            &mut hkey,
        )
        .is_err()
        {
            return;
        }

        if enabled {
            if let Ok(exe) = std::env::current_exe() {
                let cmd = format!("\"{}\" --minimized\0", exe.display());
                let wide: Vec<u16> = cmd.encode_utf16().collect();
                let bytes = std::slice::from_raw_parts(
                    wide.as_ptr() as *const u8,
                    wide.len() * std::mem::size_of::<u16>(),
                );
                let _ = RegSetValueExW(
                    hkey,
                    PCWSTR(name.as_ptr()),
                    Some(0),
                    REG_SZ,
                    Some(bytes),
                );
            }
        } else {
            let _ = RegDeleteValueW(hkey, PCWSTR(name.as_ptr()));
        }
        let _ = RegCloseKey(hkey);
    }
}

pub fn parse_hex_color(input: &str) -> Option<(f32, f32, f32, f32)> {
    let s = input.trim().trim_start_matches('#');
    let (a, r, g, b) = match s.len() {
        3 => {
            let chars: Vec<char> = s.chars().collect();
            let r = u8::from_str_radix(&format!("{}{}", chars[0], chars[0]), 16).ok()?;
            let g = u8::from_str_radix(&format!("{}{}", chars[1], chars[1]), 16).ok()?;
            let b = u8::from_str_radix(&format!("{}{}", chars[2], chars[2]), 16).ok()?;
            (255u8, r, g, b)
        }
        6 => {
            let r = u8::from_str_radix(&s[0..2], 16).ok()?;
            let g = u8::from_str_radix(&s[2..4], 16).ok()?;
            let b = u8::from_str_radix(&s[4..6], 16).ok()?;
            (255u8, r, g, b)
        }
        8 => {
            let a = u8::from_str_radix(&s[0..2], 16).ok()?;
            let r = u8::from_str_radix(&s[2..4], 16).ok()?;
            let g = u8::from_str_radix(&s[4..6], 16).ok()?;
            let b = u8::from_str_radix(&s[6..8], 16).ok()?;
            (a, r, g, b)
        }
        _ => return None,
    };
    Some((
        r as f32 / 255.0,
        g as f32 / 255.0,
        b as f32 / 255.0,
        a as f32 / 255.0,
    ))
}

fn parse_hotkey_obj(obj: &str, fallback: HotkeySpec) -> HotkeySpec {
    HotkeySpec {
        vk: json_get_i64(obj, "vk")
            .map(|v| v as u32)
            .unwrap_or(fallback.vk),
        ctrl: json_get_bool(obj, "ctrl").unwrap_or(fallback.ctrl),
        alt: json_get_bool(obj, "alt").unwrap_or(fallback.alt),
        shift: json_get_bool(obj, "shift").unwrap_or(fallback.shift),
        win: json_get_bool(obj, "win").unwrap_or(fallback.win),
    }
}

pub fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

pub fn json_find_value<'a>(src: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\"");
    let mut search = src;
    while let Some(pos) = search.find(&needle) {
        let after = search[pos + needle.len()..].trim_start();
        if let Some(rest) = after.strip_prefix(':') {
            return Some(rest.trim_start());
        }
        search = &search[pos + needle.len()..];
    }
    None
}

pub fn json_get_string(src: &str, key: &str) -> Option<String> {
    let v = json_find_value(src, key)?;
    let rest = v.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '/' => out.push('/'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    if let Ok(code) = u32::from_str_radix(&hex, 16) {
                        if let Some(c) = char::from_u32(code) {
                            out.push(c);
                        }
                    }
                }
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

pub fn json_get_bool(src: &str, key: &str) -> Option<bool> {
    let v = json_find_value(src, key)?;
    if v.starts_with("true") {
        Some(true)
    } else if v.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

pub fn json_get_i64(src: &str, key: &str) -> Option<i64> {
    let v = json_find_value(src, key)?;
    let end = v
        .find(|c: char| !(c.is_ascii_digit() || c == '-'))
        .unwrap_or(v.len());
    v[..end].parse::<i64>().ok()
}

pub fn json_get_f64(src: &str, key: &str) -> Option<f64> {
    let v = json_find_value(src, key)?;
    let end = v
        .find(|c: char| !(c.is_ascii_digit() || c == '-' || c == '.' || c == 'e' || c == 'E' || c == '+'))
        .unwrap_or(v.len());
    v[..end].parse::<f64>().ok()
}

fn json_get_object<'a>(src: &'a str, key: &str) -> Option<&'a str> {
    let v = json_find_value(src, key)?;
    if !v.starts_with('{') {
        return None;
    }
    let mut depth = 0usize;
    let mut in_str = false;
    let mut escaped = false;
    for (i, ch) in v.char_indices() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&v[..=i]);
                }
            }
            _ => {}
        }
    }
    None
}
