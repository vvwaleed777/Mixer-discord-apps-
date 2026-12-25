use windows::core::BOOL;
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

#[derive(Clone, Debug)]
pub struct MonitorRect {
    pub index: i32,
    #[allow(dead_code)]
    pub name: String,
    pub is_primary: bool,
    /// Work area in physical pixels (taskbar excluded).
    pub work_left: i32,
    pub work_top: i32,
    pub work_right: i32,
    pub work_bottom: i32,
    pub dpi_scale: f32,
}

impl MonitorRect {
    pub fn work_width(&self) -> i32 {
        self.work_right - self.work_left
    }

    pub fn work_height(&self) -> i32 {
        self.work_bottom - self.work_top
    }
}

pub fn get_monitors() -> Vec<MonitorRect> {
    let mut monitors: Vec<MonitorRect> = Vec::new();
    unsafe {
        let ptr = &mut monitors as *mut Vec<MonitorRect>;
        let _ = EnumDisplayMonitors(None, None, Some(enum_proc), LPARAM(ptr as isize));
    }

    if monitors.is_empty() {
        monitors.push(MonitorRect {
            index: 0,
            name: "Primary".to_string(),
            is_primary: true,
            work_left: 0,
            work_top: 0,
            work_right: 1920,
            work_bottom: 1080,
            dpi_scale: 1.0,
        });
    }
    monitors
}

pub fn target_monitor(screen_index: i32) -> MonitorRect {
    let monitors = get_monitors();
    if screen_index >= 0 {
        if let Some(m) = monitors.iter().find(|m| m.index == screen_index) {
            return m.clone();
        }
    }
    monitors
        .iter()
        .find(|m| m.is_primary)
        .cloned()
        .unwrap_or_else(|| monitors[0].clone())
}

unsafe extern "system" fn enum_proc(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let list = &mut *(lparam.0 as *mut Vec<MonitorRect>);
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;

    if GetMonitorInfoW(hmonitor, &mut info.monitorInfo as *mut _ as *mut _).as_bool() {
        let end = info
            .szDevice
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(info.szDevice.len());
        let name = String::from_utf16_lossy(&info.szDevice[..end]);

        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        let scale = if GetDpiForMonitor(hmonitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_ok()
            && dpi_x > 0
        {
            dpi_x as f32 / 96.0
        } else {
            1.0
        };

        let rc = info.monitorInfo.rcWork;
        let is_primary = (info.monitorInfo.dwFlags & 1) != 0;
        let index = list.len() as i32;
        list.push(MonitorRect {
            index,
            name,
            is_primary,
            work_left: rc.left,
            work_top: rc.top,
            work_right: rc.right,
            work_bottom: rc.bottom,
            dpi_scale: scale,
        });
    }
    BOOL(1)
}
