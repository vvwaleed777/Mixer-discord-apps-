use std::sync::{Mutex, OnceLock};
use crate::settings::HotkeySpec;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, PostMessageW, SetWindowsHookExW, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT,
    WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN,
};

pub const WM_APP_HOTKEY_APPS: u32 = 0x8001;
pub const WM_APP_HOTKEY_DISCORD: u32 = 0x8002;

struct HookState {
    target_hwnd: isize,
    apps_hotkey: HotkeySpec,
    discord_hotkey: HotkeySpec,
    hook_raw: isize,
}

static STATE: OnceLock<Mutex<HookState>> = OnceLock::new();

fn state() -> &'static Mutex<HookState> {
    STATE.get_or_init(|| {
        Mutex::new(HookState {
            target_hwnd: 0,
            apps_hotkey: HotkeySpec::default_apps(),
            discord_hotkey: HotkeySpec::default_discord(),
            hook_raw: 0,
        })
    })
}

pub struct HotkeyService {
    hook: Option<HHOOK>,
}

impl HotkeyService {
    pub fn start(hwnd: HWND, apps_hotkey: HotkeySpec, discord_hotkey: HotkeySpec) -> Result<Self, String> {
        {
            let mut st = state().lock().unwrap();
            st.target_hwnd = hwnd.0 as isize;
            st.apps_hotkey = apps_hotkey;
            st.discord_hotkey = discord_hotkey;
        }

        unsafe {
            let hmod = GetModuleHandleW(None).unwrap_or_default();
            let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), Some(hmod.into()), 0)
                .map_err(|e| format!("Failed to register global keyboard hook: {e}"))?;

            state().lock().unwrap().hook_raw = hook.0 as isize;
            Ok(Self { hook: Some(hook) })
        }
    }

    pub fn update_hotkeys(&self, apps_hotkey: HotkeySpec, discord_hotkey: HotkeySpec) {
        let mut st = state().lock().unwrap();
        st.apps_hotkey = apps_hotkey;
        st.discord_hotkey = discord_hotkey;
    }

    pub fn stop(&mut self) {
        if let Some(hook) = self.hook.take() {
            unsafe {
                let _ = UnhookWindowsHookEx(hook);
            }
            if let Ok(mut st) = state().lock() {
                st.hook_raw = 0;
            }
        }
    }
}

impl Drop for HotkeyService {
    fn drop(&mut self) {
        self.stop();
    }
}

fn is_vk_down(vk: i32) -> bool {
    unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let mut hook_raw = 0isize;
    if let Ok(st) = state().lock() {
        hook_raw = st.hook_raw;
        if code >= 0
            && lparam.0 != 0
            && (wparam.0 as u32 == WM_KEYDOWN || wparam.0 as u32 == WM_SYSKEYDOWN)
        {
            let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            let vk = info.vkCode;
            let ctrl = is_vk_down(VK_CONTROL.0 as i32);
            let alt = is_vk_down(VK_MENU.0 as i32);
            let shift = is_vk_down(VK_SHIFT.0 as i32);
            let win = is_vk_down(VK_LWIN.0 as i32) || is_vk_down(VK_RWIN.0 as i32);

            if st.target_hwnd != 0 {
                let hwnd = HWND(st.target_hwnd as *mut _);
                if st.apps_hotkey.matches(vk, ctrl, alt, shift, win) {
                    let _ = PostMessageW(Some(hwnd), WM_APP_HOTKEY_APPS, WPARAM(0), LPARAM(0));
                } else if st.discord_hotkey.matches(vk, ctrl, alt, shift, win) {
                    let _ = PostMessageW(Some(hwnd), WM_APP_HOTKEY_DISCORD, WPARAM(0), LPARAM(0));
                }
            }
        }
    }

    let hhook = HHOOK(hook_raw as *mut _);
    CallNextHookEx(Some(hhook), code, wparam, lparam)
}
