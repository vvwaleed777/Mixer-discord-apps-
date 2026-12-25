use std::collections::HashSet;
use windows::core::{Interface, PWSTR};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Media::Audio::{
    eCommunications, eMultimedia, eRender, IAudioSessionControl2, IAudioSessionManager2,
    IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
};

#[derive(Clone, Copy, Debug, Default)]
pub struct AudioSnapshot {
    pub global_percent: i32,
    pub discord_percent: i32,
    pub discord_running: bool,
}

pub struct AudioService {
    discord_process_name: String,
    balance: f64,
    self_pid: u32,
}

impl AudioService {
    pub fn new(discord_process_name: &str) -> Self {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        Self {
            discord_process_name: normalize_name(discord_process_name),
            balance: 0.0,
            self_pid: std::process::id(),
        }
    }

    pub fn set_discord_process_name(&mut self, name: &str) {
        self.discord_process_name = normalize_name(name);
    }

    pub fn current_balance(&self) -> f64 {
        self.balance
    }

    pub fn apply_balance_preset(&mut self, balance: f64) {
        self.balance = if balance.is_finite() {
            balance.clamp(-100.0, 100.0)
        } else {
            0.0
        };
        self.apply_balance();
    }

    pub fn shift_toward_apps(&mut self, step: f64) {
        self.balance = (self.balance - step.abs()).clamp(-100.0, 100.0);
        self.apply_balance();
    }

    pub fn shift_toward_discord(&mut self, step: f64) {
        self.balance = (self.balance + step.abs()).clamp(-100.0, 100.0);
        self.apply_balance();
    }

    pub fn reset_to_balanced(&mut self) {
        self.balance = 0.0;
        self.apply_balance();
    }

    fn apply_balance(&self) {
        let global_scalar = ((100.0 - self.balance.max(0.0)) / 100.0) as f32;
        let discord_scalar = ((100.0 - (-self.balance).max(0.0)) / 100.0) as f32;
        let target_name = self.discord_process_name.clone();
        let self_pid = self.self_pid;

        for_each_session(self_pid, |proc_name, volume| {
            let is_discord = matches_process_name(proc_name, &target_name);
            let target = if is_discord {
                discord_scalar
            } else {
                global_scalar
            };
            unsafe {
                // Intentionally preserve manual Mute state set by the user in Volume Mixer.
                let _ = volume.SetMasterVolume(target.clamp(0.0, 1.0), std::ptr::null());
            }
        });
    }

    pub fn snapshot(&self) -> AudioSnapshot {
        let mut global_sum = 0.0f64;
        let mut global_count = 0u32;
        let mut discord_sum = 0.0f64;
        let mut discord_count = 0u32;

        let target_name = self.discord_process_name.clone();
        let self_pid = self.self_pid;

        for_each_session(self_pid, |proc_name, volume| {
            let vol = unsafe { volume.GetMasterVolume().unwrap_or(1.0) }.clamp(0.0, 1.0);
            if matches_process_name(proc_name, &target_name) {
                discord_sum += vol as f64;
                discord_count += 1;
            } else {
                global_sum += vol as f64;
                global_count += 1;
            }
        });

        let global_percent = if global_count > 0 {
            ((global_sum / global_count as f64) * 100.0).round() as i32
        } else {
            100
        };
        let discord_running = discord_count > 0;
        let discord_percent = if discord_running {
            ((discord_sum / discord_count as f64) * 100.0).round() as i32
        } else {
            0
        };

        AudioSnapshot {
            global_percent,
            discord_percent,
            discord_running,
        }
    }
}

fn normalize_name(name: &str) -> String {
    let t = name.trim();
    if t.is_empty() {
        "Discord".to_string()
    } else {
        t.to_string()
    }
}

pub fn matches_process_name(process_name: &str, configured_names: &str) -> bool {
    let proc_clean = process_name
        .trim()
        .strip_suffix(".exe")
        .or_else(|| process_name.trim().strip_suffix(".EXE"))
        .unwrap_or(process_name.trim());

    if proc_clean.is_empty() {
        return false;
    }

    let pattern = if configured_names.trim().is_empty() {
        "Discord"
    } else {
        configured_names
    };

    for entry in pattern.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let entry_clean = entry
            .strip_suffix(".exe")
            .or_else(|| entry.strip_suffix(".EXE"))
            .unwrap_or(entry);

        if proc_clean.eq_ignore_ascii_case(entry_clean) {
            return true;
        }
        if entry_clean.eq_ignore_ascii_case("Discord")
            && (proc_clean.eq_ignore_ascii_case("DiscordPTB")
                || proc_clean.eq_ignore_ascii_case("DiscordCanary")
                || proc_clean.eq_ignore_ascii_case("DiscordDevelopment"))
        {
            return true;
        }
    }
    false
}

fn get_target_devices() -> Vec<IMMDevice> {
    let mut devices = Vec::new();
    let mut seen_ids = HashSet::new();

    unsafe {
        let Ok(enumerator): windows::core::Result<IMMDeviceEnumerator> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return devices;
        };

        for role in [eMultimedia, eCommunications] {
            if let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, role) {
                let id_str = device
                    .GetId()
                    .ok()
                    .map(|p| {
                        let s = p.to_string().unwrap_or_default();
                        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
                        s.to_ascii_lowercase()
                    })
                    .unwrap_or_default();

                if !id_str.is_empty() && seen_ids.insert(id_str) {
                    devices.push(device);
                }
            }
        }
    }
    devices
}

fn for_each_session(self_pid: u32, mut f: impl FnMut(&str, &ISimpleAudioVolume)) {
    for device in get_target_devices() {
        unsafe {
            let Ok(manager): windows::core::Result<IAudioSessionManager2> =
                device.Activate(CLSCTX_ALL, None)
            else {
                continue;
            };
            let Ok(enumerator) = manager.GetSessionEnumerator() else {
                continue;
            };
            let Ok(count) = enumerator.GetCount() else {
                continue;
            };

            for i in 0..count {
                let Ok(session) = enumerator.GetSession(i) else {
                    continue;
                };
                let Ok(control2) = session.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                let Ok(pid) = control2.GetProcessId() else {
                    continue;
                };
                if pid == 0 || pid == self_pid {
                    continue;
                }
                let Some(proc_name) = get_process_name(pid) else {
                    continue;
                };
                if let Ok(volume) = session.cast::<ISimpleAudioVolume>() {
                    f(&proc_name, &volume);
                }
            }
        }
    }
}

fn get_process_name(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 260];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);

        if !ok || len == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        let file_name = full.rsplit('\\').next().unwrap_or(&full);
        let stem = file_name
            .strip_suffix(".exe")
            .or_else(|| file_name.strip_suffix(".EXE"))
            .unwrap_or(file_name);
        Some(stem.to_string())
    }
}
