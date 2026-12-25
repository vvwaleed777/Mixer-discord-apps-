#![windows_subsystem = "windows"]

mod audio;
mod display;
mod hotkey;
mod overlay;
mod renderer;
mod settings;
mod updater;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use audio::{AudioService, AudioSnapshot};
use display::get_monitors;
use hotkey::{HotkeyService, WM_APP_HOTKEY_APPS, WM_APP_HOTKEY_DISCORD};
use overlay::DynamicIsland;
use renderer::{DrawCtx, GlassPanel, GlassRenderer, TextAlign, TextWeight};
use settings::{
    parse_hex_color, AppSettings, HotkeySpec, OverlayPosition, SettingsStore, ALLOWED_STEP_SIZES,
};
use updater::{UpdateStatus, CURRENT_VERSION, RELEASES_URL, WM_APP_UPDATE_APPLY, WM_APP_UPDATE_STATUS};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, ReleaseCapture, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetClientRect, GetCursorPos, LoadIconW, PeekMessageW, PostQuitMessage,
    RegisterClassW, SendMessageW, SetForegroundWindow, SetTimer, ShowWindow,
    TrackPopupMenu, TranslateMessage, CREATESTRUCTW, GWL_USERDATA, HTCAPTION, IDI_APPLICATION,
    MF_SEPARATOR, MF_STRING, MSG, PM_REMOVE, SW_HIDE, SW_MINIMIZE, SW_RESTORE, SW_SHOW,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, WM_CHAR, WM_CLOSE, WM_DESTROY, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCLBUTTONDOWN, WM_QUIT, WM_RBUTTONUP, WM_SIZE,
    WM_SYSKEYDOWN, WM_TIMER, WNDCLASSW, WS_EX_APPWINDOW, WS_MINIMIZEBOX, WS_POPUP, WS_VISIBLE,
};

const WM_APP_TRAY: u32 = 0x8020;
const TIMER_FRAME: usize = 1;
const TIMER_AUDIO: usize = 2;
const TIMER_SAVE: usize = 3;

const BASE_W: f32 = 780.0;
const BASE_H: f32 = 620.0;

const APPS_SWATCHES: [&str; 6] = [
    "#FF34C759",
    "#FF00C7BE",
    "#FF30B0FF",
    "#FFFF9F0A",
    "#FFFF453A",
    "#FFBF5AF2",
];
const DISCORD_SWATCHES: [&str; 6] = [
    "#FF5865F2",
    "#FF7B61FF",
    "#FF0A84FF",
    "#FFFF375F",
    "#FF32D74B",
    "#FFFFD60A",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Mixer,
    OverlayAndKeys,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CaptureTarget {
    None,
    AppsHotkey,
    DiscordHotkey,
}

#[derive(Clone, Copy)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Rect {
    const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ControlId {
    HeaderDrag,
    BtnUpdate,
    BtnLang,
    BtnTheme,
    BtnMin,
    BtnClose,
    TabMixer,
    TabOverlay,
    TabSettings,
    BalanceSlider,
    ModeBalanced,
    ModeCall,
    ModeGaming,
    AppsMinus,
    AppsPlus,
    DiscordMinus,
    DiscordPlus,
    BtnShowIsland,
    BtnCenterIsland,
    CaptureAppsKey,
    CaptureDiscordKey,
    Step(usize),
    PosTop,
    PosLeft,
    PosRight,
    BtnPrevScreen,
    BtnNextScreen,
    ToggleShowOverlay,
    ToggleHideCapture,
    AppsSwatch(usize),
    DiscordSwatch(usize),
    ProcessInput,
    ToggleStartMin,
    ToggleRunStartup,
    BtnResetSettings,
    BtnCheckUpdatesSettings,
    BtnOpenGitHub,
}

struct HitBox {
    id: ControlId,
    rect: Rect,
}

struct AppState {
    hwnd: HWND,
    settings_store: SettingsStore,
    settings: AppSettings,
    audio: AudioService,
    hotkeys: Option<HotkeyService>,
    island: DynamicIsland,
    renderer: GlassRenderer,
    update_status: Arc<Mutex<UpdateStatus>>,
    snapshot: AudioSnapshot,
    start_time: Instant,

    tab: Tab,
    capture: CaptureTarget,
    editing_process: bool,
    dragging_slider: bool,
    mouse_x: f32,
    mouse_y: f32,
    hits: Vec<HitBox>,
    status_hint: String,
    hint_until: Option<Instant>,
    save_pending: bool,
    window_visible: bool,
    tray_added: bool,
    _mutex: HANDLE,
}

impl AppState {
    fn is_en(&self) -> bool {
        self.settings.use_english
    }

    fn tr<'a>(&self, ar: &'a str, en: &'a str) -> &'a str {
        if self.is_en() { en } else { ar }
    }

    fn set_hint(&mut self, msg: impl Into<String>) {
        self.status_hint = msg.into();
        self.hint_until = Some(Instant::now() + Duration::from_secs(3));
    }

    fn schedule_save(&mut self) {
        self.save_pending = true;
        unsafe {
            SetTimer(Some(self.hwnd), TIMER_SAVE, 350, None);
        }
    }

    fn flush_save(&mut self) {
        if self.save_pending {
            self.save_pending = false;
            self.settings.last_balance = self.audio.current_balance();
            self.settings_store.save(&mut self.settings);
        }
    }

    fn apply_balance(&mut self, balance: f64, show_island: bool) {
        self.audio.apply_balance_preset(balance);
        self.settings.last_balance = self.audio.current_balance();
        self.snapshot = self.audio.snapshot();
        self.schedule_save();
        if show_island {
            self.show_island();
        }
    }

    fn shift_balance(&mut self, toward_discord: bool) {
        let step = self.settings.step_size_percent;
        if toward_discord {
            self.audio.shift_toward_discord(step);
        } else {
            self.audio.shift_toward_apps(step);
        }
        self.settings.last_balance = self.audio.current_balance();
        self.snapshot = self.audio.snapshot();
        self.schedule_save();
        self.show_island();
    }

    fn show_island(&mut self) {
        if !self.settings.show_volume_overlay {
            self.island.hide_immediately();
            return;
        }
        self.island.show(
            self.snapshot.global_percent,
            self.snapshot.discord_percent,
            self.snapshot.discord_running,
            self.settings.overlay_position,
            self.settings.overlay_screen_index,
            &self.settings.island_apps_color,
            &self.settings.island_discord_color,
            self.settings.hide_overlay_from_capture,
        );
    }

    fn trigger_update_button(&mut self) {
        let st = self.update_status.lock().unwrap().clone();
        match st {
            UpdateStatus::Checking | UpdateStatus::Downloading(_) => {}
            UpdateStatus::Available {
                asset_name,
                asset_url,
                url,
                ..
            } => {
                if let (Some(name), Some(dl)) = (asset_name, asset_url) {
                    self.set_hint(self.tr("جارٍ تحميل التحديث...", "Downloading update..."));
                    updater::spawn_download_and_apply(
                        self.hwnd,
                        self.update_status.clone(),
                        name,
                        dl,
                        url,
                    );
                } else {
                    updater::open_url(&url);
                }
            }
            _ => {
                self.set_hint(self.tr("جارٍ البحث عن تحديثات...", "Checking for updates..."));
                updater::spawn_check(self.hwnd, self.update_status.clone());
            }
        }
    }

    fn logical_size(&self) -> (f32, f32) {
        (
            self.renderer.width as f32 / self.renderer.dpi_scale,
            self.renderer.height as f32 / self.renderer.dpi_scale,
        )
    }

    fn build_and_render(&mut self) {
        if !self.window_visible {
            return;
        }
        if let Some(until) = self.hint_until {
            if Instant::now() >= until {
                self.status_hint.clear();
                self.hint_until = None;
            }
        }

        let (w, h) = self.logical_size();
        let dark = self.settings.is_dark_theme;
        let en = self.is_en();
        let rtl = !en;
        let mx = self.mouse_x;
        let my = self.mouse_y;

        let apps_rgb = parse_hex_color(&self.settings.island_apps_color).unwrap_or((0.204, 0.780, 0.349, 1.0));
        let disc_rgb = parse_hex_color(&self.settings.island_discord_color).unwrap_or((0.345, 0.396, 0.949, 1.0));

        let text_primary = if dark { (0.96, 0.97, 0.99, 1.0) } else { (0.10, 0.11, 0.14, 1.0) };
        let text_secondary = if dark { (0.76, 0.79, 0.85, 0.90) } else { (0.28, 0.31, 0.37, 0.92) };
        let text_muted = if dark { (0.58, 0.62, 0.70, 0.85) } else { (0.42, 0.46, 0.52, 0.88) };
        let neutral_pill = if dark { [1.0, 1.0, 1.0, 0.11] } else { [1.0, 1.0, 1.0, 0.48] };
        let active_pill = [disc_rgb.0, disc_rgb.1, disc_rgb.2, if dark { 0.46 } else { 0.34 }];
        let apps_pill = [apps_rgb.0, apps_rgb.1, apps_rgb.2, if dark { 0.42 } else { 0.30 }];
        let danger_pill = [0.95, 0.28, 0.28, if dark { 0.32 } else { 0.22 }];

        let upd_state = self.update_status.lock().unwrap().clone();
        let update_label = match &upd_state {
            UpdateStatus::Checking => self.tr("فحص...", "...").to_string(),
            UpdateStatus::Downloading(p) => format!("{p}%"),
            UpdateStatus::Available { tag, .. } => {
                if en { format!("Install {tag}") } else { format!("تثبيت {tag}") }
            }
            _ => self.tr("تحديث", "Update").to_string(),
        };
        let update_tint = match upd_state {
            UpdateStatus::Available { .. } => apps_pill,
            _ => neutral_pill,
        };

        self.hits.clear();
        let mut panels: Vec<GlassPanel> = Vec::with_capacity(24);
        let pad = 20.0;

        // Header bar
        let header_h = 54.0;
        let header_rect = Rect::new(pad, 14.0, w - pad * 2.0, header_h);
        panels.push(GlassPanel::card(header_rect.x, header_rect.y, header_rect.w, header_rect.h, 27.0, dark));
        self.hits.push(HitBox { id: ControlId::HeaderDrag, rect: header_rect });

        // Header action buttons (always anchored cleanly on the visual right)
        let bx_close = header_rect.x + header_rect.w - 42.0;
        let bx_min = bx_close - 36.0;
        let bx_theme = bx_min - 36.0;
        let bx_lang = bx_theme - 42.0;
        let bx_upd = bx_lang - 102.0;
        let by = header_rect.y + 11.0;

        let r_close = Rect::new(bx_close, by, 30.0, 32.0);
        let r_min = Rect::new(bx_min, by, 30.0, 32.0);
        let r_theme = Rect::new(bx_theme, by, 30.0, 32.0);
        let r_lang = Rect::new(bx_lang, by, 36.0, 32.0);
        let r_upd = Rect::new(bx_upd, by, 96.0, 32.0);

        for (id, r, t) in [
            (ControlId::BtnUpdate, r_upd, update_tint),
            (ControlId::BtnLang, r_lang, neutral_pill),
            (ControlId::BtnTheme, r_theme, neutral_pill),
            (ControlId::BtnMin, r_min, neutral_pill),
            (ControlId::BtnClose, r_close, if r_close.contains(mx, my) { danger_pill } else { neutral_pill }),
        ] {
            panels.push(GlassPanel::pill(r.x, r.y, r.w, r.h, t, dark, r.contains(mx, my)).with_touch(mx, my, r.contains(mx, my)));
            self.hits.push(HitBox { id, rect: r });
        }

        // Floating Liquid Glass Tab Bar
        let tab_bar_w = 460.0f32.min(w - pad * 2.0);
        let tab_bar_x = (w - tab_bar_w) * 0.5;
        let tab_bar_y = 82.0;
        let tab_bar_h = 44.0;
        panels.push(GlassPanel::card(tab_bar_x, tab_bar_y, tab_bar_w, tab_bar_h, 22.0, dark));

        let tw = (tab_bar_w - 12.0) / 3.0;
        let r_tab1 = Rect::new(tab_bar_x + 4.0, tab_bar_y + 4.0, tw, 36.0);
        let r_tab2 = Rect::new(tab_bar_x + 6.0 + tw, tab_bar_y + 4.0, tw, 36.0);
        let r_tab3 = Rect::new(tab_bar_x + 8.0 + tw * 2.0, tab_bar_y + 4.0, tw, 36.0);

        for (id, r, active) in [
            (ControlId::TabMixer, r_tab1, self.tab == Tab::Mixer),
            (ControlId::TabOverlay, r_tab2, self.tab == Tab::OverlayAndKeys),
            (ControlId::TabSettings, r_tab3, self.tab == Tab::Settings),
        ] {
            let t = if active { active_pill } else { [1.0, 1.0, 1.0, if dark { 0.02 } else { 0.14 }] };
            panels.push(GlassPanel::pill(r.x, r.y, r.w, r.h, t, dark, active || r.contains(mx, my)).with_touch(mx, my, r.contains(mx, my)));
            self.hits.push(HitBox { id, rect: r });
        }

        let content_y = 142.0;
        let content_w = w - pad * 2.0;
        let balance = self.audio.current_balance();
        let apps_target = (100.0 - balance.max(0.0)).round() as i32;
        let disc_target = (100.0 - (-balance).max(0.0)).round() as i32;

        // Precompute dynamic hitboxes per tab
        let mut r_slider = Rect::new(0.0, 0.0, 0.0, 0.0);
        let mut r_modes = [Rect::new(0.0, 0.0, 0.0, 0.0); 3];
        let mut r_cards = [Rect::new(0.0, 0.0, 0.0, 0.0); 2];
        let mut r_nudge = [Rect::new(0.0, 0.0, 0.0, 0.0); 4];
        let mut r_preview = Rect::new(0.0, 0.0, 0.0, 0.0);
        let mut r_show_isl = Rect::new(0.0, 0.0, 0.0, 0.0);
        let mut r_center_isl = Rect::new(0.0, 0.0, 0.0, 0.0);

        let mut r_cap_apps = Rect::new(0.0, 0.0, 0.0, 0.0);
        let mut r_cap_disc = Rect::new(0.0, 0.0, 0.0, 0.0);
        let mut r_steps = [Rect::new(0.0, 0.0, 0.0, 0.0); 4];
        let mut r_pos = [Rect::new(0.0, 0.0, 0.0, 0.0); 3];
        let mut r_prev_scr = Rect::new(0.0, 0.0, 0.0, 0.0);
        let mut r_next_scr = Rect::new(0.0, 0.0, 0.0, 0.0);
        let mut r_tog_show = Rect::new(0.0, 0.0, 0.0, 0.0);
        let mut r_tog_obs = Rect::new(0.0, 0.0, 0.0, 0.0);
        let mut r_apps_sw = [Rect::new(0.0, 0.0, 0.0, 0.0); 6];
        let mut r_disc_sw = [Rect::new(0.0, 0.0, 0.0, 0.0); 6];

        let mut r_proc_box = Rect::new(0.0, 0.0, 0.0, 0.0);
        let mut r_tog_min = Rect::new(0.0, 0.0, 0.0, 0.0);
        let mut r_tog_run = Rect::new(0.0, 0.0, 0.0, 0.0);
        let mut r_reset = Rect::new(0.0, 0.0, 0.0, 0.0);
        let mut r_chk_upd = Rect::new(0.0, 0.0, 0.0, 0.0);
        let mut r_github = Rect::new(0.0, 0.0, 0.0, 0.0);

        match self.tab {
            Tab::Mixer => {
                // Hero balance card
                let hero = Rect::new(pad, content_y, content_w, 178.0);
                panels.push(GlassPanel::card(hero.x, hero.y, hero.w, hero.h, 24.0, dark).with_touch(mx, my, hero.contains(mx, my)));

                r_slider = Rect::new(hero.x + 112.0, hero.y + 74.0, hero.w - 224.0, 34.0);
                self.hits.push(HitBox { id: ControlId::BalanceSlider, rect: r_slider });

                // Interactive Liquid Glass slider thumb
                let norm = ((balance + 100.0) / 200.0).clamp(0.0, 1.0) as f32;
                let thumb_w = 46.0;
                let thumb_h = 28.0;
                let thumb_x = r_slider.x + norm * (r_slider.w - thumb_w);
                let thumb_y = r_slider.y + (r_slider.h - thumb_h) * 0.5;
                panels.push(
                    GlassPanel::pill(
                        thumb_x,
                        thumb_y,
                        thumb_w,
                        thumb_h,
                        [1.0, 1.0, 1.0, if self.dragging_slider { 0.42 } else { 0.30 }],
                        dark,
                        self.dragging_slider || r_slider.contains(mx, my),
                    ),
                );

                // Quick mode buttons
                let mw = 136.0;
                let mgap = 12.0;
                let start_mx = hero.x + (hero.w - (mw * 3.0 + mgap * 2.0)) * 0.5;
                let mode_y = hero.y + 126.0;
                let modes = [
                    (ControlId::ModeBalanced, (balance - 0.0).abs() < 0.5, neutral_pill),
                    (ControlId::ModeCall, (balance - 65.0).abs() < 0.5, active_pill),
                    (ControlId::ModeGaming, (balance + 65.0).abs() < 0.5, apps_pill),
                ];
                for (i, (id, active, t_act)) in modes.iter().enumerate() {
                    let r = Rect::new(start_mx + i as f32 * (mw + mgap), mode_y, mw, 36.0);
                    r_modes[i] = r;
                    panels.push(GlassPanel::pill(r.x, r.y, r.w, r.h, if *active { *t_act } else { neutral_pill }, dark, r.contains(mx, my)));
                    self.hits.push(HitBox { id: *id, rect: r });
                }

                // Two side-by-side level cards
                let card_y = content_y + 194.0;
                let gap = 16.0;
                let cw = (content_w - gap) * 0.5;
                r_cards[0] = Rect::new(pad, card_y, cw, 134.0);
                r_cards[1] = Rect::new(pad + cw + gap, card_y, cw, 134.0);
                panels.push(GlassPanel::card(r_cards[0].x, r_cards[0].y, cw, 134.0, 22.0, dark).with_touch(mx, my, r_cards[0].contains(mx, my)));
                panels.push(GlassPanel::card(r_cards[1].x, r_cards[1].y, cw, 134.0, 22.0, dark).with_touch(mx, my, r_cards[1].contains(mx, my)));

                r_nudge[0] = Rect::new(r_cards[0].x + 18.0, r_cards[0].y + 88.0, 42.0, 32.0);
                r_nudge[1] = Rect::new(r_cards[0].x + cw - 60.0, r_cards[0].y + 88.0, 42.0, 32.0);
                r_nudge[2] = Rect::new(r_cards[1].x + 18.0, r_cards[1].y + 88.0, 42.0, 32.0);
                r_nudge[3] = Rect::new(r_cards[1].x + cw - 60.0, r_cards[1].y + 88.0, 42.0, 32.0);
                for (i, id) in [ControlId::AppsMinus, ControlId::AppsPlus, ControlId::DiscordMinus, ControlId::DiscordPlus].iter().enumerate() {
                    let r = r_nudge[i];
                    panels.push(GlassPanel::pill(r.x, r.y, r.w, r.h, neutral_pill, dark, r.contains(mx, my)));
                    self.hits.push(HitBox { id: *id, rect: r });
                }

                // Dynamic Island preview bar
                r_preview = Rect::new(pad, card_y + 150.0, content_w, 72.0);
                panels.push(GlassPanel::card(r_preview.x, r_preview.y, r_preview.w, r_preview.h, 22.0, dark));
                r_center_isl = Rect::new(r_preview.x + r_preview.w - 118.0, r_preview.y + 19.0, 100.0, 34.0);
                r_show_isl = Rect::new(r_center_isl.x - 108.0, r_preview.y + 19.0, 100.0, 34.0);
                panels.push(GlassPanel::pill(r_show_isl.x, r_show_isl.y, r_show_isl.w, r_show_isl.h, apps_pill, dark, r_show_isl.contains(mx, my)));
                panels.push(GlassPanel::pill(r_center_isl.x, r_center_isl.y, r_center_isl.w, r_center_isl.h, neutral_pill, dark, r_center_isl.contains(mx, my)));
                self.hits.push(HitBox { id: ControlId::BtnShowIsland, rect: r_show_isl });
                self.hits.push(HitBox { id: ControlId::BtnCenterIsland, rect: r_center_isl });
            }
            Tab::OverlayAndKeys => {
                let c1 = Rect::new(pad, content_y, content_w, 168.0);
                let c2 = Rect::new(pad, content_y + 184.0, content_w, 232.0);
                panels.push(GlassPanel::card(c1.x, c1.y, c1.w, c1.h, 24.0, dark));
                panels.push(GlassPanel::card(c2.x, c2.y, c2.w, c2.h, 24.0, dark));

                r_cap_apps = Rect::new(c1.x + 22.0, c1.y + 62.0, (c1.w - 64.0) * 0.5, 40.0);
                r_cap_disc = Rect::new(c1.x + 42.0 + (c1.w - 64.0) * 0.5, c1.y + 62.0, (c1.w - 64.0) * 0.5, 40.0);
                panels.push(GlassPanel::pill(r_cap_apps.x, r_cap_apps.y, r_cap_apps.w, r_cap_apps.h, if self.capture == CaptureTarget::AppsHotkey { apps_pill } else { neutral_pill }, dark, r_cap_apps.contains(mx, my)));
                panels.push(GlassPanel::pill(r_cap_disc.x, r_cap_disc.y, r_cap_disc.w, r_cap_disc.h, if self.capture == CaptureTarget::DiscordHotkey { active_pill } else { neutral_pill }, dark, r_cap_disc.contains(mx, my)));
                self.hits.push(HitBox { id: ControlId::CaptureAppsKey, rect: r_cap_apps });
                self.hits.push(HitBox { id: ControlId::CaptureDiscordKey, rect: r_cap_disc });

                let sw = 68.0;
                for i in 0..4 {
                    let r = Rect::new(c1.x + 150.0 + i as f32 * (sw + 10.0), c1.y + 118.0, sw, 34.0);
                    r_steps[i] = r;
                    let active = (self.settings.step_size_percent - ALLOWED_STEP_SIZES[i]).abs() < 0.1;
                    panels.push(GlassPanel::pill(r.x, r.y, r.w, r.h, if active { active_pill } else { neutral_pill }, dark, r.contains(mx, my)));
                    self.hits.push(HitBox { id: ControlId::Step(i), rect: r });
                }

                // Island position pills
                let pw = 90.0;
                for (i, (id, pos)) in [(ControlId::PosTop, OverlayPosition::Top), (ControlId::PosLeft, OverlayPosition::Left), (ControlId::PosRight, OverlayPosition::Right)].iter().enumerate() {
                    let r = Rect::new(c2.x + 148.0 + i as f32 * (pw + 8.0), c2.y + 44.0, pw, 34.0);
                    r_pos[i] = r;
                    let active = self.settings.overlay_position == *pos;
                    panels.push(GlassPanel::pill(r.x, r.y, r.w, r.h, if active { active_pill } else { neutral_pill }, dark, r.contains(mx, my)));
                    self.hits.push(HitBox { id: *id, rect: r });
                }

                // Monitor selector
                r_prev_scr = Rect::new(c2.x + c2.w - 220.0, c2.y + 44.0, 34.0, 34.0);
                r_next_scr = Rect::new(c2.x + c2.w - 56.0, c2.y + 44.0, 34.0, 34.0);
                panels.push(GlassPanel::pill(r_prev_scr.x, r_prev_scr.y, r_prev_scr.w, r_prev_scr.h, neutral_pill, dark, r_prev_scr.contains(mx, my)));
                panels.push(GlassPanel::pill(r_next_scr.x, r_next_scr.y, r_next_scr.w, r_next_scr.h, neutral_pill, dark, r_next_scr.contains(mx, my)));
                self.hits.push(HitBox { id: ControlId::BtnPrevScreen, rect: r_prev_scr });
                self.hits.push(HitBox { id: ControlId::BtnNextScreen, rect: r_next_scr });

                // Color swatches
                for i in 0..6 {
                    let ra = Rect::new(c2.x + 148.0 + i as f32 * 34.0, c2.y + 98.0, 26.0, 26.0);
                    let rd = Rect::new(c2.x + c2.w - 226.0 + i as f32 * 34.0, c2.y + 98.0, 26.0, 26.0);
                    r_apps_sw[i] = ra;
                    r_disc_sw[i] = rd;
                    self.hits.push(HitBox { id: ControlId::AppsSwatch(i), rect: ra });
                    self.hits.push(HitBox { id: ControlId::DiscordSwatch(i), rect: rd });
                }

                // Toggles
                r_tog_show = Rect::new(c2.x + 22.0, c2.y + 144.0, c2.w - 44.0, 34.0);
                r_tog_obs = Rect::new(c2.x + 22.0, c2.y + 184.0, c2.w - 44.0, 34.0);
                self.hits.push(HitBox { id: ControlId::ToggleShowOverlay, rect: r_tog_show });
                self.hits.push(HitBox { id: ControlId::ToggleHideCapture, rect: r_tog_obs });
            }
            Tab::Settings => {
                let c1 = Rect::new(pad, content_y, content_w, 210.0);
                let c2 = Rect::new(pad, content_y + 226.0, content_w, 190.0);
                panels.push(GlassPanel::card(c1.x, c1.y, c1.w, c1.h, 24.0, dark));
                panels.push(GlassPanel::card(c2.x, c2.y, c2.w, c2.h, 24.0, dark));

                r_proc_box = Rect::new(c1.x + 22.0, c1.y + 62.0, c1.w - 44.0, 38.0);
                panels.push(GlassPanel::pill(r_proc_box.x, r_proc_box.y, r_proc_box.w, r_proc_box.h, neutral_pill, dark, self.editing_process || r_proc_box.contains(mx, my)));
                self.hits.push(HitBox { id: ControlId::ProcessInput, rect: r_proc_box });

                r_tog_min = Rect::new(c1.x + 22.0, c1.y + 114.0, c1.w - 44.0, 34.0);
                r_tog_run = Rect::new(c1.x + 22.0, c1.y + 154.0, c1.w - 44.0, 34.0);
                self.hits.push(HitBox { id: ControlId::ToggleStartMin, rect: r_tog_min });
                self.hits.push(HitBox { id: ControlId::ToggleRunStartup, rect: r_tog_run });

                r_chk_upd = Rect::new(c2.x + 22.0, c2.y + 56.0, 175.0, 38.0);
                r_github = Rect::new(c2.x + 209.0, c2.y + 56.0, 150.0, 38.0);
                r_reset = Rect::new(c2.x + c2.w - 172.0, c2.y + 56.0, 150.0, 38.0);
                panels.push(GlassPanel::pill(r_chk_upd.x, r_chk_upd.y, r_chk_upd.w, r_chk_upd.h, update_tint, dark, r_chk_upd.contains(mx, my)));
                panels.push(GlassPanel::pill(r_github.x, r_github.y, r_github.w, r_github.h, neutral_pill, dark, r_github.contains(mx, my)));
                panels.push(GlassPanel::pill(r_reset.x, r_reset.y, r_reset.w, r_reset.h, danger_pill, dark, r_reset.contains(mx, my)));
                self.hits.push(HitBox { id: ControlId::BtnCheckUpdatesSettings, rect: r_chk_upd });
                self.hits.push(HitBox { id: ControlId::BtnOpenGitHub, rect: r_github });
                self.hits.push(HitBox { id: ControlId::BtnResetSettings, rect: r_reset });
            }
        }

        let monitors = get_monitors();
        let active_mon_label = monitors
            .iter()
            .find(|m| m.index == self.settings.overlay_screen_index)
            .or_else(|| monitors.iter().find(|m| m.is_primary))
            .map(|m| format!("#{}", m.index + 1))
            .unwrap_or_else(|| "#1".to_string());

        let time_sec = self.start_time.elapsed().as_secs_f32();
        let snap = self.snapshot;
        let tab = self.tab;
        let capture = self.capture;
        let editing_proc = self.editing_process;
        let proc_name = self.settings.discord_process_name.clone();
        let apps_key_txt = self.settings.apps_hotkey.display();
        let disc_key_txt = self.settings.discord_hotkey.display();
        let apps_hex = self.settings.island_apps_color.clone();
        let disc_hex = self.settings.island_discord_color.clone();
        let show_ov = self.settings.show_volume_overlay;
        let hide_obs = self.settings.hide_overlay_from_capture;
        let start_min = self.settings.start_minimized_to_tray;
        let run_start = self.settings.run_at_windows_startup;
        let hint = self.status_hint.clone();

        self.renderer.render_frame(time_sec, dark, &panels, |ctx: &DrawCtx<'_>| {
            // Header text
            let title = if en { "Audio Balancer" } else { "موازن الصوت" };
            ctx.draw_text(title, header_rect.x + 22.0, header_rect.y, 180.0, header_rect.h, 18.0, TextWeight::Bold, TextAlign::Start, rtl, false, text_primary);

            let dot_col = if snap.discord_running { apps_rgb } else { text_muted };
            ctx.fill_circle(header_rect.x + 195.0, header_rect.y + header_rect.h * 0.5, 4.5, dot_col);
            let badge = if snap.discord_running {
                if en { "Discord live" } else { "ديسكورد متصل" }
            } else if en {
                "Discord idle"
            } else {
                "ديسكورد مغلق"
            };
            ctx.draw_text(badge, header_rect.x + 206.0, header_rect.y, 130.0, header_rect.h, 12.0, TextWeight::SemiBold, TextAlign::Start, rtl, false, text_secondary);

            // Header button labels
            ctx.draw_text(&update_label, r_upd.x, r_upd.y, r_upd.w, r_upd.h, 12.0, TextWeight::SemiBold, TextAlign::Center, rtl, false, text_primary);
            ctx.draw_text(if en { "ع" } else { "EN" }, r_lang.x, r_lang.y, r_lang.w, r_lang.h, 12.0, TextWeight::Bold, TextAlign::Center, false, false, text_primary);
            ctx.draw_text(if dark { "☀" } else { "☾" }, r_theme.x, r_theme.y, r_theme.w, r_theme.h, 14.0, TextWeight::Normal, TextAlign::Center, false, false, text_primary);
            ctx.draw_text("−", r_min.x, r_min.y, r_min.w, r_min.h, 15.0, TextWeight::Bold, TextAlign::Center, false, false, text_primary);
            ctx.draw_text("×", r_close.x, r_close.y, r_close.w, r_close.h, 15.0, TextWeight::Bold, TextAlign::Center, false, false, text_primary);

            // Tabs
            let tab_labels = [
                (r_tab1, if en { "Mixer" } else { "التوازن" }, tab == Tab::Mixer),
                (r_tab2, if en { "Island & Keys" } else { "الجزيرة والاختصارات" }, tab == Tab::OverlayAndKeys),
                (r_tab3, if en { "Settings" } else { "الإعدادات" }, tab == Tab::Settings),
            ];
            for (r, lbl, active) in tab_labels {
                ctx.draw_text(lbl, r.x, r.y, r.w, r.h, 13.0, if active { TextWeight::Bold } else { TextWeight::SemiBold }, TextAlign::Center, rtl, false, if active { text_primary } else { text_secondary });
            }

            match tab {
                Tab::Mixer => {
                    let hero = Rect::new(pad, content_y, content_w, 178.0);
                    ctx.draw_text(
                        if en { "Balance Apps vs Discord" } else { "نقطة التوازن بين Apps و Discord" },
                        hero.x + 22.0, hero.y + 14.0, hero.w - 44.0, 26.0, 15.0, TextWeight::Bold, TextAlign::Center, rtl, false, text_primary,
                    );
                    ctx.draw_text(
                        if en { "Drag the liquid slider or pick a quick preset" } else { "اسحب السلايدر أو اختر وضعاً سريعاً" },
                        hero.x + 22.0, hero.y + 38.0, hero.w - 44.0, 20.0, 12.0, TextWeight::Normal, TextAlign::Center, rtl, false, text_muted,
                    );

                    // Left / Right labels
                    ctx.draw_text("Apps", hero.x + 20.0, hero.y + 68.0, 82.0, 20.0, 12.0, TextWeight::Bold, TextAlign::Center, false, false, apps_rgb);
                    ctx.draw_text(&format!("{apps_target}%"), hero.x + 20.0, hero.y + 84.0, 82.0, 28.0, 22.0, TextWeight::Bold, TextAlign::Center, false, false, text_primary);

                    ctx.draw_text("Discord", hero.x + hero.w - 102.0, hero.y + 68.0, 82.0, 20.0, 12.0, TextWeight::Bold, TextAlign::Center, false, false, disc_rgb);
                    ctx.draw_text(&format!("{disc_target}%"), hero.x + hero.w - 102.0, hero.y + 84.0, 82.0, 28.0, 22.0, TextWeight::Bold, TextAlign::Center, false, false, text_primary);

                    // Slider track
                    let track_y = r_slider.y + r_slider.h * 0.5 - 4.0;
                    ctx.fill_rounded(r_slider.x, track_y, r_slider.w, 8.0, 4.0, if dark { (1.0, 1.0, 1.0, 0.14) } else { (0.0, 0.0, 0.0, 0.12) });
                    let norm = ((balance + 100.0) / 200.0).clamp(0.0, 1.0) as f32;
                    let mid_x = r_slider.x + r_slider.w * 0.5;
                    let cur_x = r_slider.x + r_slider.w * norm;
                    if cur_x < mid_x {
                        ctx.fill_rounded(cur_x, track_y, mid_x - cur_x, 8.0, 4.0, (apps_rgb.0, apps_rgb.1, apps_rgb.2, 0.85));
                    } else if cur_x > mid_x {
                        ctx.fill_rounded(mid_x, track_y, cur_x - mid_x, 8.0, 4.0, (disc_rgb.0, disc_rgb.1, disc_rgb.2, 0.85));
                    }
                    ctx.draw_line(mid_x, track_y - 4.0, mid_x, track_y + 12.0, 2.0, text_muted);

                    // Quick mode text
                    let mode_txts = [
                        if en { "Balanced" } else { "متوازن" },
                        if en { "Call Focus" } else { "مكالمة" },
                        if en { "Gaming" } else { "لعب ومشاهدة" },
                    ];
                    for (i, lbl) in mode_txts.iter().enumerate() {
                        let r = r_modes[i];
                        ctx.draw_text(lbl, r.x, r.y, r.w, r.h, 13.0, TextWeight::SemiBold, TextAlign::Center, rtl, false, text_primary);
                    }

                    // Apps card
                    let c0 = r_cards[0];
                    ctx.draw_text("Apps", c0.x + 20.0, c0.y + 14.0, 120.0, 22.0, 14.0, TextWeight::Bold, TextAlign::Start, false, false, apps_rgb);
                    ctx.draw_text(&format!("{}%", snap.global_percent), c0.x + c0.w - 110.0, c0.y + 12.0, 90.0, 32.0, 24.0, TextWeight::Bold, TextAlign::End, false, false, text_primary);
                    draw_progress(ctx, c0.x + 20.0, c0.y + 56.0, c0.w - 40.0, 10.0, snap.global_percent as f32 / 100.0, apps_rgb, dark);
                    ctx.draw_text("−", r_nudge[0].x, r_nudge[0].y, r_nudge[0].w, r_nudge[0].h, 18.0, TextWeight::Bold, TextAlign::Center, false, false, text_primary);
                    ctx.draw_text("+", r_nudge[1].x, r_nudge[1].y, r_nudge[1].w, r_nudge[1].h, 18.0, TextWeight::Bold, TextAlign::Center, false, false, text_primary);
                    ctx.draw_text(if en { "Adjust" } else { "تعديل" }, c0.x + 68.0, c0.y + 88.0, c0.w - 136.0, 32.0, 12.0, TextWeight::SemiBold, TextAlign::Center, rtl, false, text_secondary);

                    // Discord card
                    let c1 = r_cards[1];
                    ctx.draw_text("Discord", c1.x + 20.0, c1.y + 14.0, 120.0, 22.0, 14.0, TextWeight::Bold, TextAlign::Start, false, false, disc_rgb);
                    let d_txt = if snap.discord_running { format!("{}%", snap.discord_percent) } else { "—".to_string() };
                    ctx.draw_text(&d_txt, c1.x + c1.w - 110.0, c1.y + 12.0, 90.0, 32.0, 24.0, TextWeight::Bold, TextAlign::End, false, false, text_primary);
                    let d_fill = if snap.discord_running { snap.discord_percent as f32 / 100.0 } else { 0.0 };
                    draw_progress(ctx, c1.x + 20.0, c1.y + 56.0, c1.w - 40.0, 10.0, d_fill, disc_rgb, dark);
                    ctx.draw_text("−", r_nudge[2].x, r_nudge[2].y, r_nudge[2].w, r_nudge[2].h, 18.0, TextWeight::Bold, TextAlign::Center, false, false, text_primary);
                    ctx.draw_text("+", r_nudge[3].x, r_nudge[3].y, r_nudge[3].w, r_nudge[3].h, 18.0, TextWeight::Bold, TextAlign::Center, false, false, text_primary);
                    ctx.draw_text(if en { "Adjust" } else { "تعديل" }, c1.x + 68.0, c1.y + 88.0, c1.w - 136.0, 32.0, 12.0, TextWeight::SemiBold, TextAlign::Center, rtl, false, text_secondary);

                    // Island preview bar
                    ctx.draw_text(
                        if en { "Dynamic Island" } else { "الجزيرة الديناميكية" },
                        r_preview.x + 22.0, r_preview.y + 10.0, 200.0, 22.0, 14.0, TextWeight::Bold, TextAlign::Start, rtl, false, text_primary,
                    );
                    ctx.draw_text(
                        if en { "Click-through • OBS-ready • Multi-monitor" } else { "تمرير النقرات • دعم OBS • تعدد الشاشات" },
                        r_preview.x + 22.0, r_preview.y + 34.0, 320.0, 24.0, 11.5, TextWeight::Normal, TextAlign::Start, rtl, false, text_muted,
                    );
                    ctx.draw_text(if en { "Show" } else { "عرض" }, r_show_isl.x, r_show_isl.y, r_show_isl.w, r_show_isl.h, 13.0, TextWeight::SemiBold, TextAlign::Center, rtl, false, text_primary);
                    ctx.draw_text(if en { "Center" } else { "توسيط" }, r_center_isl.x, r_center_isl.y, r_center_isl.w, r_center_isl.h, 13.0, TextWeight::SemiBold, TextAlign::Center, rtl, false, text_primary);
                }
                Tab::OverlayAndKeys => {
                    let c1 = Rect::new(pad, content_y, content_w, 168.0);
                    let c2 = Rect::new(pad, content_y + 184.0, content_w, 232.0);
                    ctx.draw_text(if en { "Global Hotkeys" } else { "الاختصارات العالمية" }, c1.x + 22.0, c1.y + 14.0, c1.w - 44.0, 24.0, 15.0, TextWeight::Bold, TextAlign::Start, rtl, false, text_primary);
                    ctx.draw_text(if en { "Apps + shortcut" } else { "اختصار Apps" }, r_cap_apps.x, r_cap_apps.y - 22.0, r_cap_apps.w, 20.0, 12.0, TextWeight::SemiBold, TextAlign::Start, rtl, false, apps_rgb);
                    ctx.draw_text(if en { "Discord + shortcut" } else { "اختصار Discord" }, r_cap_disc.x, r_cap_disc.y - 22.0, r_cap_disc.w, 20.0, 12.0, TextWeight::SemiBold, TextAlign::Start, rtl, false, disc_rgb);

                    let cap_a = if capture == CaptureTarget::AppsHotkey { if en { "Press key (Esc)..." } else { "اضغط مفتاحاً (Esc)..." } } else { &apps_key_txt };
                    let cap_d = if capture == CaptureTarget::DiscordHotkey { if en { "Press key (Esc)..." } else { "اضغط مفتاحاً (Esc)..." } } else { &disc_key_txt };
                    ctx.draw_text(cap_a, r_cap_apps.x, r_cap_apps.y, r_cap_apps.w, r_cap_apps.h, 13.0, TextWeight::Bold, TextAlign::Center, false, false, text_primary);
                    ctx.draw_text(cap_d, r_cap_disc.x, r_cap_disc.y, r_cap_disc.w, r_cap_disc.h, 13.0, TextWeight::Bold, TextAlign::Center, false, false, text_primary);

                    ctx.draw_text(if en { "Step size" } else { "حجم الخطوة" }, c1.x + 22.0, c1.y + 118.0, 120.0, 34.0, 13.0, TextWeight::SemiBold, TextAlign::Start, rtl, false, text_secondary);
                    for (i, sz) in ALLOWED_STEP_SIZES.iter().enumerate() {
                        let r = r_steps[i];
                        ctx.draw_text(&format!("{}%", *sz as i32), r.x, r.y, r.w, r.h, 13.0, TextWeight::SemiBold, TextAlign::Center, false, false, text_primary);
                    }

                    ctx.draw_text(if en { "Dynamic Island Appearance" } else { "إعدادات ومظهر الجزيرة" }, c2.x + 22.0, c2.y + 12.0, c2.w - 44.0, 24.0, 15.0, TextWeight::Bold, TextAlign::Start, rtl, false, text_primary);
                    ctx.draw_text(if en { "Position" } else { "الموضع" }, c2.x + 22.0, c2.y + 44.0, 118.0, 34.0, 13.0, TextWeight::SemiBold, TextAlign::Start, rtl, false, text_secondary);
                    for (i, lbl) in [if en { "Top" } else { "أعلى" }, if en { "Left" } else { "يسار" }, if en { "Right" } else { "يمين" }].iter().enumerate() {
                        ctx.draw_text(lbl, r_pos[i].x, r_pos[i].y, r_pos[i].w, r_pos[i].h, 12.5, TextWeight::SemiBold, TextAlign::Center, rtl, false, text_primary);
                    }

                    ctx.draw_text("‹", r_prev_scr.x, r_prev_scr.y, r_prev_scr.w, r_prev_scr.h, 18.0, TextWeight::Bold, TextAlign::Center, false, false, text_primary);
                    ctx.draw_text(&active_mon_label, r_prev_scr.x + 36.0, r_prev_scr.y, 124.0, r_prev_scr.h, 13.0, TextWeight::Bold, TextAlign::Center, false, false, text_primary);
                    ctx.draw_text("›", r_next_scr.x, r_next_scr.y, r_next_scr.w, r_next_scr.h, 18.0, TextWeight::Bold, TextAlign::Center, false, false, text_primary);

                    ctx.draw_text(if en { "Apps color" } else { "لون Apps" }, c2.x + 22.0, c2.y + 98.0, 118.0, 26.0, 13.0, TextWeight::SemiBold, TextAlign::Start, rtl, false, text_secondary);
                    for (i, hex) in APPS_SWATCHES.iter().enumerate() {
                        let r = r_apps_sw[i];
                        let col = parse_hex_color(hex).unwrap_or(apps_rgb);
                        ctx.fill_circle(r.x + 13.0, r.y + 13.0, 11.0, col);
                        if apps_hex.eq_ignore_ascii_case(hex) {
                            ctx.stroke_circle(r.x + 13.0, r.y + 13.0, 13.5, 2.0, text_primary);
                        }
                    }

                    ctx.draw_text(if en { "Discord color" } else { "لون Discord" }, c2.x + c2.w - 348.0, c2.y + 98.0, 114.0, 26.0, 13.0, TextWeight::SemiBold, TextAlign::End, rtl, false, text_secondary);
                    for (i, hex) in DISCORD_SWATCHES.iter().enumerate() {
                        let r = r_disc_sw[i];
                        let col = parse_hex_color(hex).unwrap_or(disc_rgb);
                        ctx.fill_circle(r.x + 13.0, r.y + 13.0, 11.0, col);
                        if disc_hex.eq_ignore_ascii_case(hex) {
                            ctx.stroke_circle(r.x + 13.0, r.y + 13.0, 13.5, 2.0, text_primary);
                        }
                    }

                    draw_toggle_row(ctx, r_tog_show, if en { "Show island when adjusting volume" } else { "إظهار الجزيرة عند تعديل الصوت" }, show_ov, apps_rgb, text_primary, rtl, dark);
                    draw_toggle_row(ctx, r_tog_obs, if en { "Hide island from OBS / screen capture" } else { "إخفاء الجزيرة عن البث والتصوير (OBS)" }, hide_obs, disc_rgb, text_primary, rtl, dark);
                }
                Tab::Settings => {
                    let c1 = Rect::new(pad, content_y, content_w, 210.0);
                    let c2 = Rect::new(pad, content_y + 226.0, content_w, 190.0);

                    ctx.draw_text(if en { "Discord & System" } else { "Discord والنظام" }, c1.x + 22.0, c1.y + 14.0, c1.w - 44.0, 24.0, 15.0, TextWeight::Bold, TextAlign::Start, rtl, false, text_primary);
                    ctx.draw_text(if en { "Process name(s) — comma-separated supported:" } else { "اسم عملية Discord (يدعم أكثر من اسم مفصولة بفاصلة):" }, c1.x + 22.0, c1.y + 40.0, c1.w - 44.0, 18.0, 12.0, TextWeight::Normal, TextAlign::Start, rtl, false, text_muted);
                    let box_txt = if editing_proc { format!("{proc_name}|") } else { proc_name.clone() };
                    ctx.draw_text(&box_txt, r_proc_box.x + 16.0, r_proc_box.y, r_proc_box.w - 32.0, r_proc_box.h, 13.5, TextWeight::SemiBold, TextAlign::Start, false, false, text_primary);
                    if editing_proc {
                        ctx.stroke_rounded(r_proc_box.x, r_proc_box.y, r_proc_box.w, r_proc_box.h, r_proc_box.h * 0.5, 1.8, disc_rgb);
                    }

                    draw_toggle_row(ctx, r_tog_min, if en { "Keep running in system tray on close / startup" } else { "الإبقاء بالخلفية بجانب الساعة عند الإغلاق" }, start_min, apps_rgb, text_primary, rtl, dark);
                    draw_toggle_row(ctx, r_tog_run, if en { "Launch automatically with Windows" } else { "تشغيل تلقائي مع Windows" }, run_start, disc_rgb, text_primary, rtl, dark);

                    ctx.draw_text(
                        if en { "Updates & Quick Guide" } else { "التحديثات ودليل الاستخدام" },
                        c2.x + 22.0, c2.y + 14.0, c2.w - 44.0, 24.0, 15.0, TextWeight::Bold, TextAlign::Start, rtl, false, text_primary,
                    );
                    ctx.draw_text(
                        &format!("v{CURRENT_VERSION} • Rust + Liquid Glass"),
                        c2.x + 22.0, c2.y + 34.0, c2.w - 44.0, 18.0, 11.5, TextWeight::Normal, TextAlign::Start, false, false, text_muted,
                    );

                    ctx.draw_text(
                        if en { "Check for updates" } else { "التحقق من التحديثات" },
                        r_chk_upd.x, r_chk_upd.y, r_chk_upd.w, r_chk_upd.h, 13.0, TextWeight::SemiBold, TextAlign::Center, rtl, false, text_primary,
                    );
                    ctx.draw_text("GitHub", r_github.x, r_github.y, r_github.w, r_github.h, 13.0, TextWeight::SemiBold, TextAlign::Center, false, false, text_primary);
                    ctx.draw_text(if en { "Reset settings" } else { "إعادة ضبط" }, r_reset.x, r_reset.y, r_reset.w, r_reset.h, 13.0, TextWeight::SemiBold, TextAlign::Center, rtl, false, text_primary);

                    let guide = if en {
                        "1. Open Discord first, then drag the slider or press Page Up / Page Down anytime in-game.\n2. Change hotkeys & Dynamic Island style in the middle tab.\n3. Future updates install directly from GitHub via the Update button."
                    } else {
                        "1. افتح Discord أولاً ثم حرّك السلايدر أو اضغط Page Up / Page Down حتى داخل الألعاب.\n2. خصّص الاختصارات وموضع وألوان الجزيرة من التبويب الأوسط.\n3. أي تحديث مستقبلي ينزل تلقائياً من GitHub عبر زر «تحديث»."
                    };
                    ctx.draw_text(guide, c2.x + 22.0, c2.y + 106.0, c2.w - 44.0, 74.0, 12.0, TextWeight::Normal, TextAlign::Start, rtl, true, text_secondary);
                }
            }

            // Footer hint & version
            let footer_y = h - 30.0;
            let footer_msg = if !hint.is_empty() {
                hint.as_str()
            } else if en {
                "Windows Audio Balancer • Liquid Glass Rust Edition"
            } else {
                "موازن الصوت • نسخة Rust بتصميم Liquid Glass"
            };
            ctx.draw_text(footer_msg, pad, footer_y, w - pad * 2.0, 22.0, 11.5, TextWeight::Normal, TextAlign::Center, rtl, false, text_muted);
        });
    }

    fn handle_click(&mut self, lx: f32, ly: f32) {
        let mut clicked = None;
        for hb in self.hits.iter().rev() {
            if hb.rect.contains(lx, ly) {
                clicked = Some((hb.id, hb.rect));
                break;
            }
        }
        let Some((id, rect)) = clicked else {
            self.editing_process = false;
            return;
        };

        if !matches!(id, ControlId::ProcessInput) {
            self.editing_process = false;
        }

        match id {
            ControlId::HeaderDrag => unsafe {
                let _ = ReleaseCapture();
                SendMessageW(
                    self.hwnd,
                    WM_NCLBUTTONDOWN,
                    Some(WPARAM(HTCAPTION as usize)),
                    Some(LPARAM(0)),
                );
            },
            ControlId::BtnUpdate | ControlId::BtnCheckUpdatesSettings => self.trigger_update_button(),
            ControlId::BtnOpenGitHub => updater::open_url(RELEASES_URL),
            ControlId::BtnLang => {
                self.settings.use_english = !self.settings.use_english;
                self.schedule_save();
                self.set_hint(self.tr("تم التبديل للعربية ✓", "Switched to English ✓"));
            }
            ControlId::BtnTheme => {
                self.settings.is_dark_theme = !self.settings.is_dark_theme;
                self.schedule_save();
            }
            ControlId::BtnMin => unsafe {
                let _ = ShowWindow(self.hwnd, SW_MINIMIZE);
            },
            ControlId::BtnClose => {
                self.flush_save();
                if self.settings.start_minimized_to_tray {
                    self.window_visible = false;
                    unsafe {
                        let _ = ShowWindow(self.hwnd, SW_HIDE);
                    }
                } else {
                    unsafe { PostQuitMessage(0); }
                }
            }
            ControlId::TabMixer => {
                self.tab = Tab::Mixer;
                self.capture = CaptureTarget::None;
            }
            ControlId::TabOverlay => {
                self.tab = Tab::OverlayAndKeys;
            }
            ControlId::TabSettings => {
                self.tab = Tab::Settings;
                self.capture = CaptureTarget::None;
            }
            ControlId::BalanceSlider => {
                self.dragging_slider = true;
                self.update_slider_from_x(lx, rect);
            }
            ControlId::ModeBalanced => self.apply_balance(0.0, true),
            ControlId::ModeCall => self.apply_balance(65.0, true),
            ControlId::ModeGaming => self.apply_balance(-65.0, true),
            ControlId::AppsMinus => self.shift_balance(true),
            ControlId::AppsPlus => self.shift_balance(false),
            ControlId::DiscordMinus => self.shift_balance(false),
            ControlId::DiscordPlus => self.shift_balance(true),
            ControlId::BtnShowIsland => self.show_island(),
            ControlId::BtnCenterIsland => {
                self.settings.overlay_position = OverlayPosition::Top;
                self.schedule_save();
                self.show_island();
                self.set_hint(self.tr("تم توسيط الجزيرة ✓", "Island centered ✓"));
            }
            ControlId::CaptureAppsKey => {
                self.capture = CaptureTarget::AppsHotkey;
            }
            ControlId::CaptureDiscordKey => {
                self.capture = CaptureTarget::DiscordHotkey;
            }
            ControlId::Step(i) => {
                self.settings.step_size_percent = ALLOWED_STEP_SIZES[i];
                self.schedule_save();
                self.set_hint(self.tr("تم تحديث حجم الخطوة ✓", "Step size updated ✓"));
            }
            ControlId::PosTop => {
                self.settings.overlay_position = OverlayPosition::Top;
                self.schedule_save();
                self.show_island();
            }
            ControlId::PosLeft => {
                self.settings.overlay_position = OverlayPosition::Left;
                self.schedule_save();
                self.show_island();
            }
            ControlId::PosRight => {
                self.settings.overlay_position = OverlayPosition::Right;
                self.schedule_save();
                self.show_island();
            }
            ControlId::BtnPrevScreen | ControlId::BtnNextScreen => {
                let monitors = get_monitors();
                let count = monitors.len() as i32;
                if count > 0 {
                    let cur = if self.settings.overlay_screen_index < 0 { 0 } else { self.settings.overlay_screen_index };
                    let delta = if matches!(id, ControlId::BtnNextScreen) { 1 } else { -1 };
                    self.settings.overlay_screen_index = (cur + delta).rem_euclid(count);
                    self.schedule_save();
                    self.show_island();
                }
            }
            ControlId::ToggleShowOverlay => {
                self.settings.show_volume_overlay = !self.settings.show_volume_overlay;
                if !self.settings.show_volume_overlay {
                    self.island.hide_immediately();
                }
                self.schedule_save();
            }
            ControlId::ToggleHideCapture => {
                self.settings.hide_overlay_from_capture = !self.settings.hide_overlay_from_capture;
                self.island.set_capture_hidden(self.settings.hide_overlay_from_capture);
                self.schedule_save();
            }
            ControlId::AppsSwatch(i) => {
                self.settings.island_apps_color = APPS_SWATCHES[i].to_string();
                self.schedule_save();
                self.show_island();
            }
            ControlId::DiscordSwatch(i) => {
                self.settings.island_discord_color = DISCORD_SWATCHES[i].to_string();
                self.schedule_save();
                self.show_island();
            }
            ControlId::ProcessInput => {
                self.editing_process = true;
            }
            ControlId::ToggleStartMin => {
                self.settings.start_minimized_to_tray = !self.settings.start_minimized_to_tray;
                self.schedule_save();
            }
            ControlId::ToggleRunStartup => {
                self.settings.run_at_windows_startup = !self.settings.run_at_windows_startup;
                self.schedule_save();
            }
            ControlId::BtnResetSettings => {
                let dark = self.settings.is_dark_theme;
                let en = self.settings.use_english;
                self.settings = AppSettings {
                    is_dark_theme: dark,
                    use_english: en,
                    ..AppSettings::default()
                };
                self.audio.set_discord_process_name(&self.settings.discord_process_name);
                self.audio.reset_to_balanced();
                self.snapshot = self.audio.snapshot();
                if let Some(ref hk) = self.hotkeys {
                    hk.update_hotkeys(self.settings.apps_hotkey.clone(), self.settings.discord_hotkey.clone());
                }
                self.settings_store.save(&mut self.settings);
                self.save_pending = false;
                self.set_hint(self.tr("تمت إعادة ضبط الإعدادات ✓", "Settings reset ✓"));
            }
        }
    }

    fn update_slider_from_x(&mut self, lx: f32, r: Rect) {
        let norm = ((lx - r.x) / r.w.max(1.0)).clamp(0.0, 1.0) as f64;
        let val = norm * 200.0 - 100.0;
        let snapped = if val.abs() < 3.0 { 0.0 } else { val.round() };
        self.apply_balance(snapped, true);
    }

    fn handle_keydown(&mut self, vk: u32) -> bool {
        if self.capture != CaptureTarget::None {
            if vk == 0x1B {
                // Escape cancels
                self.capture = CaptureTarget::None;
                return true;
            }
            if matches!(vk, 0x10 | 0x11 | 0x12 | 0x5B | 0x5C | 0xA0 | 0xA1 | 0xA2 | 0xA3 | 0xA4 | 0xA5) {
                return true;
            }
            let ctrl = is_down(VK_CONTROL.0 as i32);
            let alt = is_down(VK_MENU.0 as i32);
            let shift = is_down(VK_SHIFT.0 as i32);
            let win = is_down(VK_LWIN.0 as i32) || is_down(VK_RWIN.0 as i32);
            let spec = HotkeySpec::new(vk, ctrl, alt, shift, win);
            match self.capture {
                CaptureTarget::AppsHotkey => self.settings.apps_hotkey = spec,
                CaptureTarget::DiscordHotkey => self.settings.discord_hotkey = spec,
                CaptureTarget::None => {}
            }
            if let Some(ref hk) = self.hotkeys {
                hk.update_hotkeys(self.settings.apps_hotkey.clone(), self.settings.discord_hotkey.clone());
            }
            self.capture = CaptureTarget::None;
            self.schedule_save();
            self.set_hint(self.tr("تم حفظ الاختصار ✓", "Shortcut saved ✓"));
            return true;
        }
        false
    }

    fn handle_char(&mut self, ch: char) {
        if !self.editing_process {
            return;
        }
        match ch {
            '\u{08}' => {
                self.settings.discord_process_name.pop();
            }
            '\r' | '\n' | '\u{1B}' => {
                self.editing_process = false;
                if self.settings.discord_process_name.trim().is_empty() {
                    self.settings.discord_process_name = "Discord".to_string();
                }
            }
            c if !c.is_control() && self.settings.discord_process_name.len() < 80 => {
                self.settings.discord_process_name.push(c);
            }
            _ => return,
        }
        self.audio.set_discord_process_name(&self.settings.discord_process_name);
        self.snapshot = self.audio.snapshot();
        self.schedule_save();
    }

    fn add_tray_icon(&mut self) {
        unsafe {
            let mut nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: 1,
                uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
                uCallbackMessage: WM_APP_TRAY,
                hIcon: LoadIconW(None, IDI_APPLICATION).unwrap_or_default(),
                ..Default::default()
            };
            let tip: Vec<u16> = "Windows Audio Balancer".encode_utf16().collect();
            let len = tip.len().min(nid.szTip.len() - 1);
            nid.szTip[..len].copy_from_slice(&tip[..len]);
            let _ = Shell_NotifyIconW(NIM_ADD, &nid);
            self.tray_added = true;
        }
    }

    fn remove_tray_icon(&mut self) {
        if !self.tray_added {
            return;
        }
        unsafe {
            let nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: 1,
                ..Default::default()
            };
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            self.tray_added = false;
        }
    }
}

fn draw_progress(
    ctx: &DrawCtx<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    frac: f32,
    color: (f32, f32, f32, f32),
    dark: bool,
) {
    ctx.fill_rounded(x, y, w, h, h * 0.5, if dark { (1.0, 1.0, 1.0, 0.12) } else { (0.0, 0.0, 0.0, 0.10) });
    let fw = (w * frac.clamp(0.0, 1.0)).max(0.0);
    if fw > 2.0 {
        ctx.fill_rounded(x, y, fw, h, h * 0.5, (color.0, color.1, color.2, 0.92));
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_toggle_row(
    ctx: &DrawCtx<'_>,
    r: Rect,
    label: &str,
    on: bool,
    accent: (f32, f32, f32, f32),
    text_col: (f32, f32, f32, f32),
    rtl: bool,
    dark: bool,
) {
    let sw_w = 46.0;
    let sw_h = 26.0;
    let sw_x = r.x + r.w - sw_w;
    let sw_y = r.y + (r.h - sw_h) * 0.5;
    ctx.draw_text(label, r.x, r.y, r.w - sw_w - 14.0, r.h, 13.0, TextWeight::SemiBold, TextAlign::Start, rtl, false, text_col);
    let track = if on {
        (accent.0, accent.1, accent.2, 0.92)
    } else if dark {
        (1.0, 1.0, 1.0, 0.16)
    } else {
        (0.0, 0.0, 0.0, 0.16)
    };
    ctx.fill_rounded(sw_x, sw_y, sw_w, sw_h, sw_h * 0.5, track);
    let kx = if on { sw_x + sw_w - 23.0 } else { sw_x + 3.0 };
    ctx.fill_circle(kx + 10.0, sw_y + 13.0, 10.0, (1.0, 1.0, 1.0, 0.98));
}

fn is_down(vk: i32) -> bool {
    unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == windows::Win32::UI::WindowsAndMessaging::WM_NCCREATE {
        let cs = &*(lparam.0 as *const CREATESTRUCTW);
        windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
            hwnd,
            GWL_USERDATA,
            cs.lpCreateParams as isize,
        );
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWL_USERDATA)
        as *mut AppState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;

    match msg {
        WM_SIZE => {
            let mut rc = Default::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let dpi = (GetDpiForWindow(hwnd) as f32 / 96.0).max(1.0);
            let _ = st.renderer.resize((rc.right - rc.left) as u32, (rc.bottom - rc.top) as u32, dpi);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let px = (lparam.0 & 0xFFFF) as i16 as f32;
            let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            st.mouse_x = px / st.renderer.dpi_scale;
            st.mouse_y = py / st.renderer.dpi_scale;
            if st.dragging_slider {
                if let Some(hb) = st.hits.iter().find(|h| h.id == ControlId::BalanceSlider) {
                    let r = hb.rect;
                    st.update_slider_from_x(st.mouse_x, r);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let px = (lparam.0 & 0xFFFF) as i16 as f32;
            let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            st.handle_click(px / st.renderer.dpi_scale, py / st.renderer.dpi_scale);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            st.dragging_slider = false;
            LRESULT(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if st.handle_keydown(wparam.0 as u32) {
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam.0 as u32) {
                st.handle_char(ch);
            }
            LRESULT(0)
        }
        WM_APP_HOTKEY_APPS => {
            st.shift_balance(false);
            LRESULT(0)
        }
        WM_APP_HOTKEY_DISCORD => {
            st.shift_balance(true);
            LRESULT(0)
        }
        WM_APP_UPDATE_STATUS => {
            let status = st.update_status.lock().unwrap().clone();
            match status {
                UpdateStatus::UpToDate(v) => {
                    st.set_hint(if st.is_en() {
                        format!("Up to date (v{v}) ✓")
                    } else {
                        format!("أنت على أحدث إصدار (v{v}) ✓")
                    });
                }
                UpdateStatus::Available { tag, .. } => {
                    st.set_hint(if st.is_en() {
                        format!("Update {tag} available — click to install!")
                    } else {
                        format!("تحديث {tag} متاح — اضغط للتثبيت!")
                    });
                }
                UpdateStatus::Error(e) => {
                    st.set_hint(if st.is_en() {
                        format!("Update error: {e}")
                    } else {
                        format!("خطأ في التحديث: {e}")
                    });
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_APP_UPDATE_APPLY => {
            st.flush_save();
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_APP_TRAY => {
            let ev = lparam.0 as u32;
            if ev == WM_LBUTTONUP {
                st.window_visible = true;
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            } else if ev == WM_RBUTTONUP {
                let Ok(menu) = CreatePopupMenu() else {
                    return LRESULT(0);
                };
                let open_lbl: Vec<u16> = format!("{}\0", st.tr("فتح", "Open")).encode_utf16().collect();
                let exit_lbl: Vec<u16> = format!("{}\0", st.tr("خروج", "Exit")).encode_utf16().collect();
                let _ = AppendMenuW(menu, MF_STRING, 1, PCWSTR(open_lbl.as_ptr()));
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
                let _ = AppendMenuW(menu, MF_STRING, 2, PCWSTR(exit_lbl.as_ptr()));
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                let _ = SetForegroundWindow(hwnd);
                let cmd = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD, pt.x, pt.y, None, hwnd, None);
                let _ = DestroyMenu(menu);
                if cmd.0 == 1 {
                    st.window_visible = true;
                    let _ = ShowWindow(hwnd, SW_SHOW);
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                    let _ = SetForegroundWindow(hwnd);
                } else if cmd.0 == 2 {
                    st.flush_save();
                    PostQuitMessage(0);
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            match wparam.0 {
                TIMER_FRAME => {
                    st.island.tick();
                    st.build_and_render();
                }
                TIMER_AUDIO => {
                    st.snapshot = st.audio.snapshot();
                }
                TIMER_SAVE => {
                    let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(Some(hwnd), TIMER_SAVE);
                    st.flush_save();
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            st.flush_save();
            if st.settings.start_minimized_to_tray {
                st.window_visible = false;
                let _ = ShowWindow(hwnd, SW_HIDE);
            } else {
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            st.flush_save();
            st.remove_tray_icon();
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        // Single-instance guard
        let mutex_name: Vec<u16> = "Local\\WindowsAudioBalancer_Rust_SingleInstance\0"
            .encode_utf16()
            .collect();
        let mutex = CreateMutexW(None, true, PCWSTR(mutex_name.as_ptr())).unwrap_or_default();
        if windows::Win32::Foundation::GetLastError()
            == windows::Win32::Foundation::ERROR_ALREADY_EXISTS
        {
            return;
        }

        let mut store = SettingsStore::new();
        let settings = store.load();
        let mut audio = AudioService::new(&settings.discord_process_name);
        audio.apply_balance_preset(settings.last_balance);
        let snapshot = audio.snapshot();

        let args: Vec<String> = std::env::args().collect();
        let start_minimized = settings.start_minimized_to_tray
            && args.iter().any(|a| a.eq_ignore_ascii_case("--minimized"));

        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let class_name: Vec<u16> = "WAB_LiquidGlassMain\0".encode_utf16().collect();
        let title: Vec<u16> = "Windows Audio Balancer\0".encode_utf16().collect();

        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst.into(),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            hIcon: LoadIconW(None, IDI_APPLICATION).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let mon = display::target_monitor(-1);
        let scale = mon.dpi_scale.max(1.0);
        let win_w = (BASE_W * scale).round() as i32;
        let win_h = (BASE_H * scale).round() as i32;
        let wx = mon.work_left + (mon.work_width() - win_w) / 2;
        let wy = mon.work_top + (mon.work_height() - win_h) / 2;

        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            PCWSTR(class_name.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_POPUP | WS_MINIMIZEBOX | if start_minimized { Default::default() } else { WS_VISIBLE },
            wx,
            wy,
            win_w,
            win_h,
            None,
            None,
            Some(hinst.into()),
            None,
        )
        .expect("Failed to create main window");

        // Enable native Windows 11 rounded corners
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const _,
            std::mem::size_of_val(&corner) as u32,
        );

        let renderer = GlassRenderer::new(hwnd, win_w as u32, win_h as u32, scale)
            .expect("Failed to initialize Liquid Glass renderer");
        let island = DynamicIsland::new().expect("Failed to create Dynamic Island overlay");
        let hotkeys = HotkeyService::start(
            hwnd,
            settings.apps_hotkey.clone(),
            settings.discord_hotkey.clone(),
        )
        .ok();

        let state = Box::new(AppState {
            hwnd,
            settings_store: store,
            settings,
            audio,
            hotkeys,
            island,
            renderer,
            update_status: Arc::new(Mutex::new(UpdateStatus::Idle)),
            snapshot,
            start_time: Instant::now(),
            tab: Tab::Mixer,
            capture: CaptureTarget::None,
            editing_process: false,
            dragging_slider: false,
            mouse_x: -1.0,
            mouse_y: -1.0,
            hits: Vec::new(),
            status_hint: String::new(),
            hint_until: None,
            save_pending: false,
            window_visible: !start_minimized,
            tray_added: false,
            _mutex: mutex,
        });
        let state_ptr = Box::into_raw(state);
        windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
            hwnd,
            GWL_USERDATA,
            state_ptr as isize,
        );

        (*state_ptr).add_tray_icon();
        (*state_ptr).build_and_render();

        SetTimer(Some(hwnd), TIMER_FRAME, 16, None); // ~60 fps liquid refraction
        SetTimer(Some(hwnd), TIMER_AUDIO, 700, None);

        let mut msg = MSG::default();
        loop {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    let _ = DestroyWindow(hwnd);
                    let _ = Box::from_raw(state_ptr);
                    return;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            std::thread::sleep(Duration::from_millis(4));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_process_matching() {
        assert!(audio::matches_process_name("Discord", "Discord"));
        assert!(audio::matches_process_name("discord.exe", "Discord"));
        assert!(audio::matches_process_name("DiscordPTB", "Discord"));
        assert!(audio::matches_process_name("DiscordCanary", "Discord"));
        assert!(!audio::matches_process_name("BetterDiscordInstaller", "Discord"));
        assert!(audio::matches_process_name("Teams", "Discord, Teams"));
        assert!(!audio::matches_process_name("Spotify", "Discord, Teams"));
    }

    #[test]
    fn test_settings_json_roundtrip() {
        let mut s = AppSettings::default();
        s.step_size_percent = 5.0;
        s.last_balance = -45.0;
        s.overlay_position = OverlayPosition::Left;
        s.use_english = true;
        s.discord_process_name = "Discord, Teams".into();
        let json = s.to_json();
        let loaded = AppSettings::from_json(&json);
        assert_eq!(loaded.step_size_percent, 5.0);
        assert_eq!(loaded.last_balance, -45.0);
        assert_eq!(loaded.overlay_position, OverlayPosition::Left);
        assert!(loaded.use_english);
        assert_eq!(loaded.discord_process_name, "Discord, Teams");
    }

    #[test]
    fn test_hex_color_parsing() {
        let c = parse_hex_color("#34C759").unwrap();
        assert!((c.0 - 52.0 / 255.0).abs() < 0.01);
        assert!((c.1 - 199.0 / 255.0).abs() < 0.01);
        assert!((c.2 - 89.0 / 255.0).abs() < 0.01);
        assert!(parse_hex_color("#12345").is_none());
    }

    #[test]
    fn test_updater_semver_and_asset_selection() {
        assert_eq!(updater::parse_semver("v2.1.3"), Some((2, 1, 3)));
        assert_eq!(updater::parse_semver("V1.2.0-beta.1"), Some((1, 2, 0)));
        assert_eq!(updater::parse_semver("Discord"), None);

        let sample = r#"{"assets":[{"name":"app.zip","browser_download_url":"https://x/app.zip","size":10},{"name":"WindowsAudioBalancer.exe","browser_download_url":"https://x/app.exe","size":20}]}"#;
        let (name, url, size) = updater::pick_best_asset(sample);
        assert_eq!(name.as_deref(), Some("WindowsAudioBalancer.exe"));
        assert_eq!(url.as_deref(), Some("https://x/app.exe"));
        assert_eq!(size, 20);
    }
}
