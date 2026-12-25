use std::time::Instant;
use crate::display::target_monitor;
use crate::settings::{parse_hex_color, OverlayPosition};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SetWindowDisplayAffinity,
    SetWindowPos, ShowWindow, UpdateLayeredWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP,
};

const WDA_NONE_VAL: u32 = 0x0000_0000;
const WDA_EXCLUDEFROMCAPTURE_VAL: u32 = 0x0000_0011;
const LONG_SIDE: i32 = 360;
const SHORT_SIDE: i32 = 54;
const SHOW_DURATION_MS: u128 = 2600;
const ANIM_DURATION_MS: f32 = 280.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Hidden,
    Showing,
    Visible,
    Hiding,
}

pub struct DynamicIsland {
    hwnd: HWND,
    phase: Phase,
    phase_start: Instant,
    position: OverlayPosition,
    screen_index: i32,
    apps_pct: i32,
    discord_pct: i32,
    discord_running: bool,
    apps_color: (f32, f32, f32, f32),
    discord_color: (f32, f32, f32, f32),
    hide_from_capture: bool,
}

impl DynamicIsland {
    pub fn new() -> Result<Self, String> {
        let class_name: Vec<u16> = "WAB_LiquidIsland\0".encode_utf16().collect();
        unsafe {
            let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
            let wc = WNDCLASSW {
                lpfnWndProc: Some(island_wndproc),
                hInstance: hinst,
                lpszClassName: PCWSTR(class_name.as_ptr()),
                ..Default::default()
            };
            RegisterClassW(&wc);

            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                PCWSTR(class_name.as_ptr()),
                PCWSTR(class_name.as_ptr()),
                WS_POPUP,
                0,
                0,
                LONG_SIDE,
                SHORT_SIDE,
                None,
                None,
                Some(hinst),
                None,
            )
            .map_err(|e| format!("Failed to create overlay window: {e}"))?;

            Ok(Self {
                hwnd,
                phase: Phase::Hidden,
                phase_start: Instant::now(),
                position: OverlayPosition::Top,
                screen_index: -1,
                apps_pct: 100,
                discord_pct: 0,
                discord_running: false,
                apps_color: (0.204, 0.780, 0.349, 1.0),
                discord_color: (0.345, 0.396, 0.949, 1.0),
                hide_from_capture: false,
            })
        }
    }

    pub fn set_capture_hidden(&mut self, hidden: bool) {
        self.hide_from_capture = hidden;
        unsafe {
            let flag = if hidden {
                WDA_EXCLUDEFROMCAPTURE_VAL
            } else {
                WDA_NONE_VAL
            };
            let _ = SetWindowDisplayAffinity(
                self.hwnd,
                windows::Win32::UI::WindowsAndMessaging::WINDOW_DISPLAY_AFFINITY(flag),
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        apps_pct: i32,
        discord_pct: i32,
        discord_running: bool,
        position: OverlayPosition,
        screen_index: i32,
        apps_hex: &str,
        discord_hex: &str,
        hide_from_capture: bool,
    ) {
        self.apps_pct = apps_pct.clamp(0, 100);
        self.discord_pct = if discord_running {
            discord_pct.clamp(0, 100)
        } else {
            0
        };
        self.discord_running = discord_running;
        self.position = position;
        self.screen_index = screen_index;
        self.apps_color = parse_hex_color(apps_hex).unwrap_or((0.204, 0.780, 0.349, 1.0));
        self.discord_color = parse_hex_color(discord_hex).unwrap_or((0.345, 0.396, 0.949, 1.0));
        self.set_capture_hidden(hide_from_capture);

        let now = Instant::now();
        match self.phase {
            Phase::Hidden | Phase::Hiding => {
                self.phase = Phase::Showing;
                self.phase_start = now;
            }
            Phase::Showing | Phase::Visible => {
                self.phase = Phase::Visible;
                self.phase_start = now;
            }
        }

        self.render_and_present(self.current_progress(now));
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
    }

    pub fn hide_immediately(&mut self) {
        self.phase = Phase::Hidden;
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    #[allow(dead_code)]
    pub fn is_active(&self) -> bool {
        self.phase != Phase::Hidden
    }

    pub fn tick(&mut self) {
        if self.phase == Phase::Hidden {
            return;
        }
        let now = Instant::now();
        let elapsed_ms = now.duration_since(self.phase_start).as_secs_f32() * 1000.0;

        match self.phase {
            Phase::Showing => {
                if elapsed_ms >= ANIM_DURATION_MS {
                    self.phase = Phase::Visible;
                    self.phase_start = now;
                }
            }
            Phase::Visible => {
                if now.duration_since(self.phase_start).as_millis() >= SHOW_DURATION_MS {
                    self.phase = Phase::Hiding;
                    self.phase_start = now;
                }
            }
            Phase::Hiding => {
                if elapsed_ms >= ANIM_DURATION_MS {
                    self.hide_immediately();
                    return;
                }
            }
            Phase::Hidden => return,
        }

        self.render_and_present(self.current_progress(now));
    }

    fn current_progress(&self, now: Instant) -> f32 {
        let elapsed_ms = now.duration_since(self.phase_start).as_secs_f32() * 1000.0;
        let t = (elapsed_ms / ANIM_DURATION_MS).clamp(0.0, 1.0);
        match self.phase {
            Phase::Hidden => 0.0,
            Phase::Showing => 1.0 - (1.0 - t).powi(3), // ease-out cubic
            Phase::Visible => 1.0,
            Phase::Hiding => 1.0 - t.powi(3), // ease-in cubic
        }
    }

    fn render_and_present(&self, progress: f32) {
        let mon = target_monitor(self.screen_index);
        let scale = mon.dpi_scale.max(1.0);
        let long_px = (LONG_SIDE as f32 * scale).round() as i32;
        let short_px = (SHORT_SIDE as f32 * scale).round() as i32;

        let (win_w, win_h) = match self.position {
            OverlayPosition::Top => (long_px, short_px),
            OverlayPosition::Left | OverlayPosition::Right => (short_px, long_px),
        };

        let (x, y) = match self.position {
            OverlayPosition::Top => {
                let tx = mon.work_left + (mon.work_width() - win_w) / 2;
                let off_y = mon.work_top - win_h;
                let ty = (off_y as f32 + (mon.work_top - off_y) as f32 * progress).round() as i32;
                (tx, ty)
            }
            OverlayPosition::Left => {
                let off_x = mon.work_left - win_w;
                let tx = (off_x as f32 + (mon.work_left - off_x) as f32 * progress).round() as i32;
                let ty = mon.work_top + (mon.work_height() - win_h) / 2;
                (tx, ty)
            }
            OverlayPosition::Right => {
                let target_x = mon.work_right - win_w;
                let off_x = mon.work_right;
                let tx = (off_x as f32 + (target_x - off_x) as f32 * progress).round() as i32;
                let ty = mon.work_top + (mon.work_height() - win_h) / 2;
                (tx, ty)
            }
        };

        let pixels = self.rasterize_liquid_island(win_w, win_h, scale);

        unsafe {
            let mem_dc = CreateCompatibleDC(None);
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: win_w,
                    biHeight: -win_h, // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let Ok(hbm) = CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                let _ = DeleteDC(mem_dc);
                return;
            };
            if !bits.is_null() {
                std::ptr::copy_nonoverlapping(
                    pixels.as_ptr() as *const u8,
                    bits as *mut u8,
                    pixels.len() * 4,
                );
            }
            let old = SelectObject(mem_dc, hbm.into());

            let dst_pt = POINT { x, y };
            let size = SIZE { cx: win_w, cy: win_h };
            let src_pt = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };

            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                x,
                y,
                win_w,
                win_h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&dst_pt),
                Some(&size),
                Some(mem_dc),
                Some(&src_pt),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );

            SelectObject(mem_dc, old);
            let _ = DeleteObject(hbm.into());
            let _ = DeleteDC(mem_dc);
        }
    }

    /// Software Liquid Glass pill renderer (exact SDF + 2-sided specular rim + glowing 8x3 bars).
    fn rasterize_liquid_island(&self, win_w: i32, win_h: i32, scale: f32) -> Vec<u32> {
        let mut buf = vec![0u32; (win_w * win_h) as usize];
        let vertical = matches!(self.position, OverlayPosition::Left | OverlayPosition::Right);

        // Canonical local space: horizontal 360x54 pill, flat on top edge (y=0), rounded bottom.
        let lw = LONG_SIDE as f32 * scale;
        let lh = SHORT_SIDE as f32 * scale;
        let pad_top = 0.0f32;
        let pill_r = 22.0 * scale;

        let apps_lit = ((self.apps_pct as f32 / 100.0) * 24.0).round() as i32;
        let discord_lit = if self.discord_running {
            ((self.discord_pct as f32 / 100.0) * 24.0).round() as i32
        } else {
            0
        };

        let light_x = -0.35f32;
        let light_y = -0.94f32;
        let l_len = (light_x * light_x + light_y * light_y).sqrt();
        let lx = light_x / l_len;
        let ly = light_y / l_len;

        for py in 0..win_h {
            for px in 0..win_w {
                // Map window pixel to canonical horizontal island coordinates.
                let (u, v) = match self.position {
                    OverlayPosition::Top => (px as f32 + 0.5, py as f32 + 0.5),
                    OverlayPosition::Left => (py as f32 + 0.5, px as f32 + 0.5), // flat edge on left
                    OverlayPosition::Right => {
                        (py as f32 + 0.5, (win_w - 1 - px) as f32 + 0.5) // flat edge on right
                    }
                };
                let _ = (vertical, pad_top);

                // SDF of pill flat on v=0, rounded at bottom corners.
                let hx = lw * 0.5 - 2.0 * scale;
                let cx = u - lw * 0.5;
                let r = if v > lh * 0.35 { pill_r } else { 2.0 * scale };
                let d = sd_bottom_round_rect(cx, v - lh * 0.5, hx, lh * 0.5 - 2.0 * scale, r);
                let cov = (1.0 - smoothstep(-0.8, 0.8, d)).clamp(0.0, 1.0);
                if cov <= 0.002 {
                    continue;
                }

                let depth = (-d).max(0.0);
                // Normal via small central diff
                let e = 2.0 * scale;
                let gx = sd_bottom_round_rect(cx + e, v - lh * 0.5, hx, lh * 0.5 - 2.0 * scale, r)
                    - sd_bottom_round_rect(cx - e, v - lh * 0.5, hx, lh * 0.5 - 2.0 * scale, r);
                let gy = sd_bottom_round_rect(cx, v + e - lh * 0.5, hx, lh * 0.5 - 2.0 * scale, r)
                    - sd_bottom_round_rect(cx, v - e - lh * 0.5, hx, lh * 0.5 - 2.0 * scale, r);
                let gn = (gx * gx + gy * gy).sqrt().max(1e-4);
                let (nx, ny) = (gx / gn, gy / gn);

                // Obsidian Liquid Glass base + vertical sheen
                let sheen = (1.0 - (v / lh).clamp(0.0, 1.0)) * 0.08;
                let mut cr = 0.04 + sheen;
                let mut cg = 0.045 + sheen;
                let mut cb = 0.065 + sheen * 1.15;
                let mut ca = 0.90;

                // Two-sided specular bevel & Fresnel edge from liquidglass-1.0.0
                let facing = nx * lx + ny * ly;
                let bevel = smoothstep(5.0 * scale, 0.0, depth);
                let key = facing.max(0.0).powf(5.0) * bevel;
                let counter = (-facing).max(0.0).powf(8.0) * bevel * 0.35;
                let edge = smoothstep(2.0 * scale, 0.0, depth);
                let spec = (key + counter + edge * (0.14 + 0.42 * facing.max(0.0))) * 0.62;
                cr += spec;
                cg += spec;
                cb += spec * 1.05;

                // Center divider
                let div_w = 1.2 * scale;
                if cx.abs() < div_w && (v - lh * 0.5).abs() < 15.0 * scale {
                    cr = cr * 0.35 + 0.65;
                    cg = cg * 0.35 + 0.65;
                    cb = cb * 0.35 + 0.68;
                    ca = 0.96;
                }

                // Segmented 8x3 glowing level bars on each side
                let mid_y = lh * 0.5;
                let pitch_x = 12.0 * scale;
                let pitch_y = 9.0 * scale;
                let block_r = 3.2 * scale;

                // Apps side (left of center, fills inward-out from center)
                for col in 0..8i32 {
                    let bx = lw * 0.5 - (16.0 * scale) - col as f32 * pitch_x;
                    for row in 0..3i32 {
                        let by = mid_y + (1 - row) as f32 * pitch_y;
                        let idx = col * 3 + row;
                        let dx = u - bx;
                        let dy = v - by;
                        let ad = dx.abs().max(dy.abs());
                        let lit = idx < apps_lit;
                        if ad <= block_r {
                            if lit {
                                cr = self.apps_color.0;
                                cg = self.apps_color.1;
                                cb = self.apps_color.2;
                                ca = 1.0;
                            } else {
                                cr = 0.14;
                                cg = 0.15;
                                cb = 0.17;
                                ca = 0.92;
                            }
                        } else if lit && dx * dx + dy * dy < (block_r * 2.1).powi(2) {
                            let glow = (-(dx * dx + dy * dy) / (block_r * block_r * 2.6)).exp() * 0.28;
                            cr += self.apps_color.0 * glow;
                            cg += self.apps_color.1 * glow;
                            cb += self.apps_color.2 * glow;
                        }
                    }
                }

                // Discord side (right of center)
                for col in 0..8i32 {
                    let bx = lw * 0.5 + (16.0 * scale) + col as f32 * pitch_x;
                    for row in 0..3i32 {
                        let by = mid_y + (1 - row) as f32 * pitch_y;
                        let idx = col * 3 + row;
                        let dx = u - bx;
                        let dy = v - by;
                        let ad = dx.abs().max(dy.abs());
                        let lit = idx < discord_lit;
                        if ad <= block_r {
                            if lit {
                                cr = self.discord_color.0;
                                cg = self.discord_color.1;
                                cb = self.discord_color.2;
                                ca = 1.0;
                            } else {
                                let dim = if self.discord_running { 0.15 } else { 0.08 };
                                cr = dim;
                                cg = dim;
                                cb = dim + 0.02;
                                ca = 0.90;
                            }
                        } else if lit && dx * dx + dy * dy < (block_r * 2.1).powi(2) {
                            let glow = (-(dx * dx + dy * dy) / (block_r * block_r * 2.6)).exp() * 0.28;
                            cr += self.discord_color.0 * glow;
                            cg += self.discord_color.1 * glow;
                            cb += self.discord_color.2 * glow;
                        }
                    }
                }

                // Minimalist glowing dot indicators on far edges (Apps dot on left, Discord dot on right)
                let dot_r = 6.0 * scale;
                let left_dot = ((u - 28.0 * scale).powi(2) + (v - mid_y).powi(2)).sqrt();
                if left_dot <= dot_r {
                    cr = self.apps_color.0;
                    cg = self.apps_color.1;
                    cb = self.apps_color.2;
                    ca = 1.0;
                }
                let right_dot = ((u - (lw - 28.0 * scale)).powi(2) + (v - mid_y).powi(2)).sqrt();
                if right_dot <= dot_r {
                    let f = if self.discord_running { 1.0 } else { 0.35 };
                    cr = cr * (1.0 - f) + self.discord_color.0 * f;
                    cg = cg * (1.0 - f) + self.discord_color.1 * f;
                    cb = cb * (1.0 - f) + self.discord_color.2 * f;
                    ca = 1.0;
                }

                let a = (ca * cov).clamp(0.0, 1.0);
                let pr = (cr.clamp(0.0, 1.0) * a * 255.0).round() as u32;
                let pg = (cg.clamp(0.0, 1.0) * a * 255.0).round() as u32;
                let pb = (cb.clamp(0.0, 1.0) * a * 255.0).round() as u32;
                let pa = (a * 255.0).round() as u32;
                buf[(py * win_w + px) as usize] = (pa << 24) | (pr << 16) | (pg << 8) | pb;
            }
        }
        buf
    }
}

impl Drop for DynamicIsland {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn sd_bottom_round_rect(px: f32, py: f32, hx: f32, hy: f32, bottom_r: f32) -> f32 {
    let r = if py > 0.0 {
        bottom_r.min(hx).min(hy)
    } else {
        2.0
    };
    let qx = px.abs() - hx + r;
    let qy = py.abs() - hy + r;
    qx.max(qy).min(0.0) + (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() - r
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

unsafe extern "system" fn island_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
