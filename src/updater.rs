use std::ffi::c_void;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use crate::settings::{json_get_i64, json_get_string};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_CONTENT_LENGTH,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL};

pub const REPO_OWNER: &str = "vvwaleed777";
pub const REPO_NAME: &str = "Mixer-discord-apps-";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_URL: &str = "https://github.com/vvwaleed777/Mixer-discord-apps-/releases/latest";

pub const WM_APP_UPDATE_STATUS: u32 = 0x8010;
pub const WM_APP_UPDATE_APPLY: u32 = 0x8011;

#[derive(Clone, Debug)]
pub enum UpdateStatus {
    Idle,
    Checking,
    UpToDate(String),
    Available {
        tag: String,
        #[allow(dead_code)]
        version: (u32, u32, u32),
        url: String,
        asset_name: Option<String>,
        asset_url: Option<String>,
        #[allow(dead_code)]
        asset_size: u64,
    },
    Downloading(i32),
    Error(String),
}

pub fn parse_semver(tag: &str) -> Option<(u32, u32, u32)> {
    let clean = tag.trim().trim_start_matches(['v', 'V']);
    let core = clean.split('-').next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    Some((major, minor, patch))
}

pub fn current_semver() -> (u32, u32, u32) {
    parse_semver(CURRENT_VERSION).unwrap_or((2, 0, 0))
}

pub fn open_url(url: &str) {
    let wide: Vec<u16> = format!("{url}\0").encode_utf16().collect();
    let op: Vec<u16> = "open\0".encode_utf16().collect();
    unsafe {
        let _ = ShellExecuteW(
            None,
            PCWSTR(op.as_ptr()),
            PCWSTR(wide.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}

pub fn spawn_check(hwnd: HWND, shared: Arc<Mutex<UpdateStatus>>) {
    {
        if let Ok(mut st) = shared.lock() {
            *st = UpdateStatus::Checking;
        }
    }
    let hwnd_raw = hwnd.0 as isize;
    thread::spawn(move || {
        let result = check_latest_release();
        if let Ok(mut st) = shared.lock() {
            *st = result;
        }
        unsafe {
            let _ = PostMessageW(
                Some(HWND(hwnd_raw as *mut _)),
                WM_APP_UPDATE_STATUS,
                WPARAM(0),
                LPARAM(0),
            );
        }
    });
}

fn check_latest_release() -> UpdateStatus {
    let path = format!("/repos/{REPO_OWNER}/{REPO_NAME}/releases/latest");
    let body = match https_get_bytes("api.github.com", &path, None::<&mut dyn FnMut(i32)>) {
        Ok(b) => b,
        Err(e) => return UpdateStatus::Error(e),
    };
    let json = String::from_utf8_lossy(&body);
    let tag = json_get_string(&json, "tag_name").unwrap_or_default();
    let html_url = json_get_string(&json, "html_url").unwrap_or_else(|| RELEASES_URL.to_string());
    let Some(latest) = parse_semver(&tag) else {
        return UpdateStatus::UpToDate(CURRENT_VERSION.to_string());
    };
    if latest <= current_semver() {
        return UpdateStatus::UpToDate(CURRENT_VERSION.to_string());
    }

    let (asset_name, asset_url, asset_size) = pick_best_asset(&json);
    UpdateStatus::Available {
        tag,
        version: latest,
        url: html_url,
        asset_name,
        asset_url,
        asset_size,
    }
}

pub fn pick_best_asset(json: &str) -> (Option<String>, Option<String>, u64) {
    let mut best_exe: Option<(String, String, u64)> = None;
    let mut best_zip: Option<(String, String, u64)> = None;

    let Some(assets_pos) = json.find("\"assets\"") else {
        return (None, None, 0);
    };
    let slice = &json[assets_pos..];
    let Some(arr_start) = slice.find('[') else {
        return (None, None, 0);
    };
    let mut rest = &slice[arr_start + 1..];

    while let Some(obj_start) = rest.find('{') {
        let candidate = &rest[obj_start..];
        let Some(obj_end) = find_matching_brace(candidate) else {
            break;
        };
        let obj = &candidate[..=obj_end];
        if let (Some(name), Some(url)) = (
            json_get_string(obj, "name"),
            json_get_string(obj, "browser_download_url"),
        ) {
            let size = json_get_i64(obj, "size").unwrap_or(0).max(0) as u64;
            let lower = name.to_ascii_lowercase();
            if lower.ends_with(".exe") && best_exe.is_none() {
                best_exe = Some((name, url, size));
            } else if lower.ends_with(".zip") && best_zip.is_none() {
                best_zip = Some((name, url, size));
            }
        }
        rest = &candidate[obj_end + 1..];
        if rest.trim_start().starts_with(']') {
            break;
        }
    }

    if let Some((n, u, s)) = best_exe.or(best_zip) {
        (Some(n), Some(u), s)
    } else {
        (None, None, 0)
    }
}

fn find_matching_brace(s: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut in_str = false;
    let mut escaped = false;
    for (i, ch) in s.char_indices() {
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
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

pub fn spawn_download_and_apply(
    hwnd: HWND,
    shared: Arc<Mutex<UpdateStatus>>,
    asset_name: String,
    asset_url: String,
    fallback_url: String,
) {
    {
        if let Ok(mut st) = shared.lock() {
            *st = UpdateStatus::Downloading(0);
        }
    }
    let hwnd_raw = hwnd.0 as isize;
    thread::spawn(move || {
        match download_and_launch_updater(&asset_name, &asset_url, hwnd_raw, &shared) {
            Ok(()) => unsafe {
                let _ = PostMessageW(
                    Some(HWND(hwnd_raw as *mut _)),
                    WM_APP_UPDATE_APPLY,
                    WPARAM(0),
                    LPARAM(0),
                );
            },
            Err(e) => {
                if let Ok(mut st) = shared.lock() {
                    *st = UpdateStatus::Error(e);
                }
                open_url(&fallback_url);
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(hwnd_raw as *mut _)),
                        WM_APP_UPDATE_STATUS,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
        }
    });
}

fn download_and_launch_updater(
    asset_name: &str,
    asset_url: &str,
    hwnd_raw: isize,
    shared: &Arc<Mutex<UpdateStatus>>,
) -> Result<(), String> {
    let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let (host, path) = split_https_url(asset_url)?;

    let temp_dir = std::env::temp_dir().join(format!("WindowsAudioBalancer-upd-{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).map_err(|e| e.to_string())?;
    let dl_path = temp_dir.join(asset_name);

    let mut last_pct = -1i32;
    let mut on_progress = |pct: i32| {
        if pct != last_pct {
            last_pct = pct;
            if let Ok(mut st) = shared.lock() {
                *st = UpdateStatus::Downloading(pct);
            }
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(hwnd_raw as *mut _)),
                    WM_APP_UPDATE_STATUS,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    };

    let bytes = https_get_bytes(&host, &path, Some(&mut on_progress))?;
    fs::write(&dl_path, &bytes).map_err(|e| e.to_string())?;

    let new_exe: PathBuf = if asset_name.to_ascii_lowercase().ends_with(".zip") {
        let extract_dir = temp_dir.join("extracted");
        fs::create_dir_all(&extract_dir).map_err(|e| e.to_string())?;
        let status = Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                &format!(
                    "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
                    dl_path.display(),
                    extract_dir.display()
                ),
            ])
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() {
            return Err("Failed to extract update archive".into());
        }
        find_exe(&extract_dir).ok_or_else(|| "No executable found inside archive".to_string())?
    } else {
        dl_path.clone()
    };

    if !is_valid_pe(&new_exe) {
        return Err("Downloaded file is not a valid Windows executable".into());
    }

    let script_path = temp_dir.join("apply_update.cmd");
    let pid = std::process::id();
    let script = format!(
        "@echo off\r\n\
         setlocal\r\n\
         set \"PID={pid}\"\r\n\
         set \"SRC={src}\"\r\n\
         set \"DST={dst}\"\r\n\
         set \"TMPDIR={tmp}\"\r\n\
         :waitloop\r\n\
         tasklist /FI \"PID eq %PID%\" 2>NUL | find /I \"%PID%\" >NUL\r\n\
         if not errorlevel 1 (\r\n\
             timeout /t 1 /nobreak >NUL\r\n\
             goto waitloop\r\n\
         )\r\n\
         set /a TRIES=0\r\n\
         :copyloop\r\n\
         copy /Y \"%SRC%\" \"%DST%\" >NUL 2>&1\r\n\
         if errorlevel 1 (\r\n\
             set /a TRIES+=1\r\n\
             if %TRIES% GEQ 10 goto done\r\n\
             timeout /t 1 /nobreak >NUL\r\n\
             goto copyloop\r\n\
         )\r\n\
         start \"\" \"%DST%\"\r\n\
         :done\r\n\
         rmdir /S /Q \"%TMPDIR%\" >NUL 2>&1\r\n\
         exit /b 0\r\n",
        src = new_exe.display(),
        dst = current_exe.display(),
        tmp = temp_dir.display(),
    );
    let mut f = File::create(&script_path).map_err(|e| e.to_string())?;
    f.write_all(script.as_bytes()).map_err(|e| e.to_string())?;

    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    Command::new("cmd.exe")
        .args(["/C", &script_path.to_string_lossy()])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| e.to_string())?;

    Ok(())
}

fn find_exe(dir: &PathBuf) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    let mut fallback = None;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if let Some(found) = find_exe(&p) {
                return Some(found);
            }
        } else if p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("exe"))
            .unwrap_or(false)
        {
            if p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.eq_ignore_ascii_case("WindowsAudioBalancer.exe"))
                .unwrap_or(false)
            {
                return Some(p);
            }
            fallback = Some(p);
        }
    }
    fallback
}

fn is_valid_pe(path: &PathBuf) -> bool {
    let Ok(mut f) = File::open(path) else {
        return false;
    };
    let Ok(meta) = f.metadata() else {
        return false;
    };
    if meta.len() < 1024 {
        return false;
    }
    let mut header = [0u8; 2];
    f.read_exact(&mut header).is_ok() && header == [b'M', b'Z']
}

fn split_https_url(url: &str) -> Result<(String, String), String> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| "Only HTTPS URLs are supported".to_string())?;
    let (host, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    Ok((host.to_string(), path.to_string()))
}

fn https_get_bytes(
    host: &str,
    path: &str,
    mut on_progress: Option<&mut dyn FnMut(i32)>,
) -> Result<Vec<u8>, String> {
    let ua: Vec<u16> = format!("WindowsAudioBalancer/{CURRENT_VERSION}\0")
        .encode_utf16()
        .collect();
    let host_w: Vec<u16> = format!("{host}\0").encode_utf16().collect();
    let verb_w: Vec<u16> = "GET\0".encode_utf16().collect();
    let path_w: Vec<u16> = format!("{path}\0").encode_utf16().collect();
    let headers_w: Vec<u16> = "Accept: application/vnd.github+json\r\n\0"
        .encode_utf16()
        .collect();

    unsafe {
        let session = WinHttpOpen(
            PCWSTR(ua.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            None,
            None,
            0,
        );
        if session.is_null() {
            return Err("WinHttpOpen failed".into());
        }

        let connect = WinHttpConnect(session, PCWSTR(host_w.as_ptr()), 443, 0);
        if connect.is_null() {
            let _ = WinHttpCloseHandle(session);
            return Err("WinHttpConnect failed".into());
        }

        let request = WinHttpOpenRequest(
            connect,
            PCWSTR(verb_w.as_ptr()),
            PCWSTR(path_w.as_ptr()),
            None,
            None,
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if request.is_null() {
            let _ = WinHttpCloseHandle(connect);
            let _ = WinHttpCloseHandle(session);
            return Err("WinHttpOpenRequest failed".into());
        }

        let sent = WinHttpSendRequest(
            request,
            Some(&headers_w[..headers_w.len() - 1]),
            None,
            0,
            0,
            0,
        );
        if sent.is_err() || WinHttpReceiveResponse(request, std::ptr::null_mut()).is_err() {
            let _ = WinHttpCloseHandle(request);
            let _ = WinHttpCloseHandle(connect);
            let _ = WinHttpCloseHandle(session);
            return Err("Network request failed".into());
        }

        let mut status_code = 0u32;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        let _ = WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            None,
            Some(&mut status_code as *mut _ as *mut c_void),
            &mut status_len,
            std::ptr::null_mut(),
        );
        if status_code >= 400 {
            let _ = WinHttpCloseHandle(request);
            let _ = WinHttpCloseHandle(connect);
            let _ = WinHttpCloseHandle(session);
            return Err(format!("HTTP {status_code}"));
        }

        let mut content_len = 0u32;
        let mut cl_len = std::mem::size_of::<u32>() as u32;
        let _ = WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER,
            None,
            Some(&mut content_len as *mut _ as *mut c_void),
            &mut cl_len,
            std::ptr::null_mut(),
        );

        let mut out = Vec::new();
        let mut buf = vec![0u8; 65536];
        loop {
            let mut avail = 0u32;
            if WinHttpQueryDataAvailable(request, &mut avail).is_err() || avail == 0 {
                break;
            }
            let to_read = (avail as usize).min(buf.len()) as u32;
            let mut read = 0u32;
            if WinHttpReadData(
                request,
                buf.as_mut_ptr() as *mut c_void,
                to_read,
                &mut read,
            )
            .is_err()
                || read == 0
            {
                break;
            }
            out.extend_from_slice(&buf[..read as usize]);
            if content_len > 0 {
                if let Some(cb) = on_progress.as_deref_mut() {
                    let pct = ((out.len() as u64 * 100) / content_len as u64).min(100) as i32;
                    cb(pct);
                }
            }
        }

        let _ = WinHttpCloseHandle(request);
        let _ = WinHttpCloseHandle(connect);
        let _ = WinHttpCloseHandle(session);
        Ok(out)
    }
}
