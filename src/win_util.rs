use crate::model::{DockEdge, DockMonitorPref};
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{BOOL, HANDLE, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, EnumDisplayMonitors, GetDC, GetMonitorInfoW,
    MonitorFromWindow, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HDC,
    HMONITOR, MONITORINFO, MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Threading::{
    AttachThreadInput, CreateMutexW, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, EnumWindows, GetForegroundWindow, GetSystemMetrics, GetWindowLongW,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    LoadImageW, SetForegroundWindow, ShowWindow, SystemParametersInfoW, GWL_EXSTYLE, HICON,
    ICONINFO, IMAGE_ICON, LR_DEFAULTCOLOR, SM_CXICON, SM_CXSMICON, SM_CYICON, SM_CYSMICON,
    SPI_GETCLIENTAREAANIMATION, SW_RESTORE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WS_EX_TOOLWINDOW,
};

const MONITORINFOF_PRIMARY: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FxSide {
    Left,
    Right,
}

#[derive(Debug, Clone)]
pub struct MonitorInfoData {
    pub device_name: String,
    pub monitor_rect: RECT,
    pub work: RECT,
    pub is_primary: bool,
    pub dpi: u32,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub struct SidebarPlacement {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub dpi: u32,
    pub eff_dpi: f32,
    pub is_secondary: bool,
}

fn utf16_nul_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

unsafe extern "system" fn enum_monitors_proc(
    hmon: HMONITOR,
    _hdc: HDC,
    _rc: *mut RECT,
    data: LPARAM,
) -> BOOL {
    let list = &mut *(data.0 as *mut Vec<MonitorInfoData>);
    let mut mi = MONITORINFOEXW::default();
    mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(hmon, &mut mi.monitorInfo as *mut MONITORINFO).as_bool() {
        let mut dpi_x: u32 = 96;
        let mut dpi_y: u32 = 96;
        let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
        let device_name = utf16_nul_to_string(&mi.szDevice);
        list.push(MonitorInfoData {
            device_name,
            monitor_rect: mi.monitorInfo.rcMonitor,
            work: mi.monitorInfo.rcWork,
            is_primary: (mi.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0,
            dpi: dpi_x.max(96),
        });
    }
    BOOL(1)
}

pub fn list_monitors() -> Vec<MonitorInfoData> {
    let mut list: Vec<MonitorInfoData> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(enum_monitors_proc),
            LPARAM(&mut list as *mut _ as isize),
        );
    }
    list
}

#[allow(dead_code)]
pub fn has_secondary_monitor() -> bool {
    list_monitors().iter().any(|m| !m.is_primary)
}

pub fn resolve_dock_monitor_from_list(
    monitors: &[MonitorInfoData],
    pref: DockMonitorPref,
    device_hint: Option<&str>,
) -> MonitorInfoData {
    let want_primary = pref == DockMonitorPref::Primary;
    if let Some(dev) = device_hint.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(found) = monitors
            .iter()
            .find(|m| m.is_primary == want_primary && m.device_name.eq_ignore_ascii_case(dev))
        {
            return found.clone();
        }
    }
    let chosen = match pref {
        DockMonitorPref::Secondary => monitors
            .iter()
            .find(|m| !m.is_primary)
            .or_else(|| monitors.iter().find(|m| m.is_primary))
            .or_else(|| monitors.first()),
        DockMonitorPref::Primary => monitors
            .iter()
            .find(|m| m.is_primary)
            .or_else(|| monitors.first()),
    };
    chosen.cloned().unwrap_or_else(|| MonitorInfoData {
        device_name: r"\\.\DISPLAY1".to_string(),
        monitor_rect: RECT {
            left: 0,
            top: 0,
            right: 1112,
            bottom: 834,
        },
        work: RECT {
            left: 0,
            top: 0,
            right: 1112,
            bottom: 786,
        },
        is_primary: true,
        dpi: 96,
    })
}

pub fn resolve_dock_monitor(pref: DockMonitorPref, device_hint: Option<&str>) -> MonitorInfoData {
    let monitors = list_monitors();
    resolve_dock_monitor_from_list(&monitors, pref, device_hint)
}

#[allow(dead_code)]
pub fn target_dock_monitor(prefer_secondary: bool) -> MonitorInfoData {
    let pref = if prefer_secondary {
        DockMonitorPref::Secondary
    } else {
        DockMonitorPref::Primary
    };
    resolve_dock_monitor(pref, None)
}

pub fn monitor_has_top_seam(mon: &MonitorInfoData, all: &[MonitorInfoData]) -> bool {
    all.iter().any(|other| {
        if other.device_name == mon.device_name && other.monitor_rect == mon.monitor_rect {
            return false;
        }
        let gap = (other.monitor_rect.bottom - mon.monitor_rect.top).abs();
        let overlap = other.monitor_rect.right.min(mon.monitor_rect.right)
            - other.monitor_rect.left.max(mon.monitor_rect.left);
        gap <= 12 && overlap >= 40
    })
}

pub fn monitor_short_label(mon: &MonitorInfoData, all: &[MonitorInfoData]) -> String {
    if mon.is_primary {
        return "M1".to_string();
    }
    let mut secondaries: Vec<&MonitorInfoData> = all.iter().filter(|m| !m.is_primary).collect();
    secondaries.sort_by(|a, b| {
        (a.monitor_rect.top, a.monitor_rect.left, &a.device_name).cmp(&(
            b.monitor_rect.top,
            b.monitor_rect.left,
            &b.device_name,
        ))
    });
    if let Some(idx) = secondaries
        .iter()
        .position(|m| m.device_name == mon.device_name && m.monitor_rect == mon.monitor_rect)
    {
        format!("M{}", idx + 2)
    } else {
        "M2".to_string()
    }
}

pub fn compute_docked_shell_rect(
    work: RECT,
    eff_dpi: f32,
    edge: DockEdge,
    offset_dip: Option<f32>,
    shell_w_dip: f32,
    shell_h_dip: f32,
) -> (RECT, FxSide) {
    let scale = (eff_dpi.max(96.0)) / 96.0;
    let work_w = (work.right - work.left).max(1);
    let work_h = (work.bottom - work.top).max(1);
    let w_px = ((shell_w_dip * scale).round().max(1.0) as i32).min(work_w);
    let h_px = ((shell_h_dip * scale).round().max(1.0) as i32).min(work_h);

    match edge {
        DockEdge::Right => {
            let right = work.right;
            let left = right - w_px;
            let raw_top = work.top + (offset_dip.unwrap_or(164.0) * scale).round() as i32;
            let max_top = (work.bottom - h_px).max(work.top);
            let top = raw_top.clamp(work.top, max_top);
            let bottom = (top + h_px).min(work.bottom);
            (
                RECT {
                    left,
                    top,
                    right,
                    bottom,
                },
                FxSide::Right,
            )
        }
        DockEdge::Left => {
            let left = work.left;
            let right = left + w_px;
            let raw_top = work.top + (offset_dip.unwrap_or(164.0) * scale).round() as i32;
            let max_top = (work.bottom - h_px).max(work.top);
            let top = raw_top.clamp(work.top, max_top);
            let bottom = (top + h_px).min(work.bottom);
            (
                RECT {
                    left,
                    top,
                    right,
                    bottom,
                },
                FxSide::Left,
            )
        }
        DockEdge::Top => {
            let top = work.top;
            let bottom = top + h_px;
            let raw_right = work.right - (offset_dip.unwrap_or(24.0) * scale).round() as i32;
            let min_right = (work.left + w_px).min(work.right);
            let right = raw_right.clamp(min_right, work.right);
            let left = (right - w_px).max(work.left);
            let fx_side = if (left + right) < (work.left + work.right) {
                FxSide::Left
            } else {
                FxSide::Right
            };
            (
                RECT {
                    left,
                    top,
                    right,
                    bottom,
                },
                fx_side,
            )
        }
        DockEdge::Bottom => {
            let bottom = work.bottom;
            let top = bottom - h_px;
            let raw_right = work.right - (offset_dip.unwrap_or(24.0) * scale).round() as i32;
            let min_right = (work.left + w_px).min(work.right);
            let right = raw_right.clamp(min_right, work.right);
            let left = (right - w_px).max(work.left);
            let fx_side = if (left + right) < (work.left + work.right) {
                FxSide::Left
            } else {
                FxSide::Right
            };
            (
                RECT {
                    left,
                    top,
                    right,
                    bottom,
                },
                fx_side,
            )
        }
    }
}

pub fn max_standby_offset_dip(
    work: RECT,
    eff_dpi: f32,
    edge: DockEdge,
    standby_w_dip: f32,
    standby_h_dip: f32,
) -> f32 {
    let scale = (eff_dpi.max(96.0)) / 96.0;
    if edge.is_horizontal() {
        let work_w_dip = (work.right - work.left).max(1) as f32 / scale;
        (work_w_dip - standby_w_dip).max(0.0)
    } else {
        let work_h_dip = (work.bottom - work.top).max(1) as f32 / scale;
        (work_h_dip - standby_h_dip).max(0.0)
    }
}

pub fn standby_offset_dip_from_leading_dip(
    work: RECT,
    eff_dpi: f32,
    edge: DockEdge,
    leading_dip: f32,
    standby_w_dip: f32,
    standby_h_dip: f32,
) -> f32 {
    let max_off = max_standby_offset_dip(work, eff_dpi, edge, standby_w_dip, standby_h_dip);
    if edge.is_horizontal() {
        (max_off - leading_dip).clamp(0.0, max_off)
    } else {
        leading_dip.clamp(0.0, max_off)
    }
}

pub fn leading_dip_from_standby_offset_dip(
    work: RECT,
    eff_dpi: f32,
    edge: DockEdge,
    offset_dip: Option<f32>,
    standby_w_dip: f32,
    standby_h_dip: f32,
) -> f32 {
    let max_off = max_standby_offset_dip(work, eff_dpi, edge, standby_w_dip, standby_h_dip);
    let raw_off = offset_dip.unwrap_or(if edge.is_horizontal() { 24.0 } else { 164.0 });
    let clamped = raw_off.clamp(0.0, max_off);
    if edge.is_horizontal() {
        (max_off - clamped).clamp(0.0, max_off)
    } else {
        clamped
    }
}

pub fn compute_layered_window_rect(
    shell_rc: RECT,
    work: RECT,
    edge: DockEdge,
    pad_px: i32,
) -> (RECT, i32, i32) {
    let p = pad_px.max(0);
    let (pl, pt, pr, pb) = match edge {
        DockEdge::Right => (p, p, 0, p),
        DockEdge::Left => (0, p, p, p),
        DockEdge::Top => (p, 0, p, p),
        DockEdge::Bottom => (p, p, p, 0),
    };
    let win_rc = RECT {
        left: (shell_rc.left - pl).max(work.left),
        top: (shell_rc.top - pt).max(work.top),
        right: (shell_rc.right + pr).min(work.right),
        bottom: (shell_rc.bottom + pb).min(work.bottom),
    };
    let off_x = shell_rc.left - win_rc.left;
    let off_y = shell_rc.top - win_rc.top;
    (win_rc, off_x, off_y)
}

pub fn system_animations_enabled() -> bool {
    let mut enabled: i32 = 1;
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut enabled as *mut _ as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
    };
    if ok {
        enabled != 0
    } else {
        true
    }
}

#[allow(dead_code)]
pub fn is_rect_on_secondary_monitor(x: i32, y: i32, w: i32, h: i32) -> bool {
    let monitors = list_monitors();
    let right = x + w;
    let bottom = y + h;
    let mut best_area: i64 = 0;
    let mut best_is_primary = true;
    for m in monitors {
        let ow = (right.min(m.work.right) - x.max(m.work.left)).max(0) as i64;
        let oh = (bottom.min(m.work.bottom) - y.max(m.work.top)).max(0) as i64;
        let area = ow * oh;
        if area > best_area {
            best_area = area;
            best_is_primary = m.is_primary;
        }
    }
    best_area > 0 && !best_is_primary
}

pub fn compute_effective_dpi_for_monitor(work: RECT, os_dpi: u32) -> f32 {
    let os_scale = (os_dpi.max(96) as f32) / 96.0;
    let work_h = (work.bottom - work.top).max(400) as f32;
    let work_h_dip = work_h / os_scale;
    let height_boost = ((work_h_dip / 786.0).sqrt() * 1.08).clamp(1.0, 1.38);
    (96.0 * os_scale * height_boost).clamp(96.0, 240.0)
}

#[allow(dead_code)]
pub fn effective_dpi_for_window(hwnd: HWND) -> f32 {
    unsafe {
        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if !hmon.0.is_null() {
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                let mut dpi_x: u32 = 96;
                let mut dpi_y: u32 = 96;
                let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
                return compute_effective_dpi_for_monitor(mi.rcWork, dpi_x);
            }
        }
    }
    96.0 * 1.08
}

#[allow(dead_code)]
pub fn clamp_rect_to_nearest_monitor_with_min_h(
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    min_h: i32,
) -> Option<(i32, i32, i32, i32)> {
    let monitors = list_monitors();
    clamp_rect_against_monitors(&monitors, x, y, w, h, min_h)
}

#[allow(dead_code)]
fn clamp_rect_against_monitors(
    monitors: &[MonitorInfoData],
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    min_h: i32,
) -> Option<(i32, i32, i32, i32)> {
    if monitors.is_empty() {
        return None;
    }
    let right = x + w;
    let bottom = y + h;
    let mut best = monitors[0].clone();
    let mut best_area: i64 = -1;
    for m in monitors {
        let ow = (right.min(m.work.right) - x.max(m.work.left)).max(0) as i64;
        let oh = (bottom.min(m.work.bottom) - y.max(m.work.top)).max(0) as i64;
        let area = ow * oh;
        if area > best_area || (area == best_area && m.is_primary) {
            best_area = area;
            best = m.clone();
        }
    }
    let work_w = (best.work.right - best.work.left).max(200);
    let work_h = (best.work.bottom - best.work.top).max(min_h.max(40));
    let nw = w.min(work_w).max(160.min(work_w));
    let nh = h.min(work_h).max(min_h.min(work_h));
    let nx = x.clamp(best.work.left, (best.work.right - nw).max(best.work.left));
    let ny = y.clamp(best.work.top, (best.work.bottom - nh).max(best.work.top));
    if (nx, ny, nw, nh) != (x, y, w, h) {
        Some((nx, ny, nw, nh))
    } else {
        None
    }
}

#[allow(dead_code)]
pub fn default_secondary_right_rect() -> SidebarPlacement {
    let monitors = list_monitors();
    let chosen = monitors
        .iter()
        .find(|m| !m.is_primary)
        .or_else(|| monitors.first())
        .cloned();

    let Some(m) = chosen else {
        return SidebarPlacement {
            x: 100,
            y: 100,
            width: 290,
            height: 700,
            dpi: 96,
            eff_dpi: 96.0 * 1.08,
            is_secondary: false,
        };
    };

    let work_w = (m.work.right - m.work.left).max(400);
    let work_h = (m.work.bottom - m.work.top).max(400);
    let eff_dpi = compute_effective_dpi_for_monitor(m.work, m.dpi);
    let eff_scale = eff_dpi / 96.0;
    let desired_w = (290.0 * eff_scale).round() as i32;
    let max_w = ((work_w as f32) * 0.28).round() as i32;
    let min_w = (240.0 * eff_scale).round() as i32;
    let width = desired_w.min(max_w).max(min_w.min(work_w));
    let margin = (8.0 * eff_scale).round() as i32;
    let x = m.work.right - width - margin;
    let y = m.work.top + margin;
    let height = (work_h - 2 * margin).max(300);

    SidebarPlacement {
        x,
        y,
        width,
        height,
        dpi: m.dpi,
        eff_dpi,
        is_secondary: !m.is_primary,
    }
}

#[allow(dead_code)]
pub fn rect_intersects_any_monitor(x: i32, y: i32, w: i32, h: i32) -> bool {
    let monitors = list_monitors();
    if monitors.is_empty() {
        return true;
    }
    let right = x + w;
    let bottom = y + h;
    let min_w = w.min(80).max(24);
    let min_h = h.min(80).max(24);
    for m in monitors {
        let overlap_w = right.min(m.work.right) - x.max(m.work.left);
        let overlap_h = bottom.min(m.work.bottom) - y.max(m.work.top);
        if overlap_w >= min_w && overlap_h >= min_h {
            return true;
        }
    }
    false
}

#[derive(Debug, Clone)]
pub(crate) struct WindowCandidate {
    pub hwnd: HWND,
    pub title: String,
}

struct EnumWindowsCtx {
    candidates: Vec<WindowCandidate>,
}

fn process_image_name_is_antigravity(pid: u32) -> bool {
    unsafe {
        let Ok(proc_handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            proc_handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = windows::Win32::Foundation::CloseHandle(proc_handle);
        if !ok {
            return false;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let exe = path.rsplit('\\').next().unwrap_or(&path);
        exe.eq_ignore_ascii_case("Antigravity.exe")
    }
}

unsafe extern "system" fn enum_agy_windows(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if !IsWindowVisible(hwnd).as_bool() {
        return BOOL(1);
    }
    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
        return BOOL(1);
    }
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 || !process_image_name_is_antigravity(pid) {
        return BOOL(1);
    }
    let title_len = GetWindowTextLengthW(hwnd);
    if title_len <= 0 {
        return BOOL(1);
    }
    let mut title_buf = vec![0u16; (title_len + 1) as usize];
    let copied = GetWindowTextW(hwnd, &mut title_buf);
    let title = String::from_utf16_lossy(&title_buf[..copied.max(0) as usize]);

    let ctx = &mut *(lparam.0 as *mut EnumWindowsCtx);
    ctx.candidates.push(WindowCandidate { hwnd, title });
    BOOL(1)
}

static JUMP_SEQ: AtomicU64 = AtomicU64::new(0);

pub fn sanitize_jump_query(raw: &str) -> Option<String> {
    let replaced: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let collapsed = replaced.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim();
    if trimmed.is_empty() {
        return None;
    }
    let capped: String = trimmed.chars().take(48).collect();
    let final_s = capped.trim();
    if final_s.is_empty() {
        None
    } else {
        Some(final_s.to_string())
    }
}

pub(crate) fn get_window_title(hwnd: HWND) -> String {
    if hwnd.0.is_null() {
        return String::new();
    }
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let copied = GetWindowTextW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..copied.max(0) as usize])
    }
}

pub(crate) fn list_antigravity_windows() -> Vec<WindowCandidate> {
    let mut ctx = EnumWindowsCtx {
        candidates: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_agy_windows),
            LPARAM(&mut ctx as *mut _ as isize),
        );
    }
    ctx.candidates
}

pub(crate) fn select_antigravity_window<'a>(
    candidates: &'a [WindowCandidate],
    conversation_hint: Option<&str>,
) -> &'a WindowCandidate {
    if let Some(hint) = conversation_hint.filter(|s| !s.is_empty()) {
        let hint_lower = hint.to_lowercase();
        candidates
            .iter()
            .find(|c| c.title.to_lowercase().contains(&hint_lower))
            .unwrap_or(&candidates[0])
    } else {
        &candidates[0]
    }
}

pub(crate) fn bring_window_to_foreground(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let fg = GetForegroundWindow();
        if fg == hwnd {
            return true;
        }
        if SetForegroundWindow(hwnd).as_bool() {
            return true;
        }
        let fg_tid = if !fg.0.is_null() {
            GetWindowThreadProcessId(fg, None)
        } else {
            0
        };
        let cur_tid = GetCurrentThreadId();
        if fg_tid != 0 && fg_tid != cur_tid {
            let _ = AttachThreadInput(cur_tid, fg_tid, true);
            let ok = SetForegroundWindow(hwnd).as_bool();
            let _ = AttachThreadInput(cur_tid, fg_tid, false);
            if ok {
                return true;
            }
        }
    }
    false
}

#[allow(dead_code)]
pub fn focus_antigravity_window(conversation_hint: Option<&str>) -> Option<HWND> {
    let candidates = list_antigravity_windows();
    if candidates.is_empty() {
        return None;
    }

    let chosen = select_antigravity_window(&candidates, conversation_hint);

    if bring_window_to_foreground(chosen.hwnd) {
        Some(chosen.hwnd)
    } else {
        None
    }
}

pub fn jump_to_antigravity_conversation(
    conversation_id: Option<&str>,
    conversation_hint: Option<&str>,
    auto_jump: bool,
    search_timeout_ms: u64,
) -> bool {
    let candidates = list_antigravity_windows();
    if candidates.is_empty() {
        return false;
    }
    let best = select_antigravity_window(&candidates, conversation_hint);
    let focused = bring_window_to_foreground(best.hwnd);
    if !auto_jump {
        return focused;
    }

    let target = crate::uia_jump::JumpTarget {
        conversation_id: conversation_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned),
        conversation_hint: conversation_hint
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned),
    };
    let max_timeout_ms = search_timeout_ms.clamp(300, 3000);
    let seq = JUMP_SEQ.fetch_add(1, Ordering::AcqRel) + 1;

    thread::spawn(move || {
        if JUMP_SEQ.load(Ordering::Acquire) != seq {
            return;
        }
        let is_cancelled = || JUMP_SEQ.load(Ordering::Acquire) != seq;
        let _ = crate::uia_jump::execute_jump_sync(&target, max_timeout_ms, &is_cancelled);
    });

    true
}

pub fn copy_to_clipboard(hwnd: HWND, text: &str) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let byte_len = wide.len() * std::mem::size_of::<u16>();

    unsafe {
        if OpenClipboard(hwnd).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, byte_len) else {
            let _ = CloseClipboard();
            return false;
        };
        let ptr = GlobalLock(hmem);
        if ptr.is_null() {
            let _ = CloseClipboard();
            return false;
        }
        ptr::copy_nonoverlapping(wide.as_ptr() as *const u8, ptr as *mut u8, byte_len);
        let _ = GlobalUnlock(hmem);
        const CF_UNICODETEXT_VAL: u32 = 13;
        let ok = SetClipboardData(CF_UNICODETEXT_VAL, HANDLE(hmem.0)).is_ok();
        let _ = CloseClipboard();
        ok
    }
}

pub fn acquire_single_instance_mutex() -> Option<HANDLE> {
    let name: Vec<u16> = "Local\\AgyNotifBarSingleInstance"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let handle = CreateMutexW(None, false, PCWSTR(name.as_ptr())).ok()?;
        let err = windows::Win32::Foundation::GetLastError();
        if err == windows::Win32::Foundation::ERROR_ALREADY_EXISTS {
            let _ = windows::Win32::Foundation::CloseHandle(handle);
            return None;
        }
        Some(handle)
    }
}

const APP_ICON_RES_ID: usize = 1;
const TRAY_UNREAD_RES_ID: usize = 2;
const TRAY_STANDBY_RES_ID: usize = 3;

fn load_embedded_icon(res_id: usize, cx: i32, cy: i32) -> Option<HICON> {
    unsafe {
        let hinstance = GetModuleHandleW(None).ok()?;
        let handle = LoadImageW(
            hinstance,
            PCWSTR(res_id as *const u16),
            IMAGE_ICON,
            cx.max(16),
            cy.max(16),
            LR_DEFAULTCOLOR,
        )
        .ok()?;
        if handle.0.is_null() {
            return None;
        }
        Some(HICON(handle.0))
    }
}

/// Loads the large application window icon from the embedded `pats.ico` resource (ID 1).
pub fn load_app_icon() -> Option<HICON> {
    unsafe {
        let cx = GetSystemMetrics(SM_CXICON);
        let cy = GetSystemMetrics(SM_CYICON);
        load_embedded_icon(APP_ICON_RES_ID, cx, cy)
    }
}

fn point_in_poly(px: f32, py: f32, poly: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        if ((yi > py) != (yj > py)) && (px < ((xj - xi) * (py - yi)) / (yj - yi) + xi) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Loads the small system tray icon for the requested `ShellTone` from embedded multi-size `.ico` resources:
/// - `Caution` -> ID 1 (`pats.ico`, yellow diamond)
/// - `Unread`  -> ID 2 (`pats-unread.ico`, cyan-blue diamond)
/// - `Standby` -> ID 3 (`pats-standby.ico`, no diamond)
/// Falls back to a procedural 32x32 S1 icon when no resource is linked (e.g. unit tests).
pub fn create_tray_icon_for_tone(tone: crate::anim::ShellTone) -> Option<HICON> {
    let res_id = match tone {
        crate::anim::ShellTone::Caution => APP_ICON_RES_ID,
        crate::anim::ShellTone::Unread => TRAY_UNREAD_RES_ID,
        crate::anim::ShellTone::Standby => TRAY_STANDBY_RES_ID,
    };
    unsafe {
        let cx = GetSystemMetrics(SM_CXSMICON);
        let cy = GetSystemMetrics(SM_CYSMICON);
        if let Some(icon) = load_embedded_icon(res_id, cx, cy) {
            return Some(icon);
        }
    }

    const SIZE: i32 = 32;
    let mut pixels = vec![0u32; (SIZE * SIZE) as usize];

    const ARCH_POLY: [(f32, f32); 9] = [
        (22.0, 6.0),
        (42.0, 6.0),
        (62.0, 58.0),
        (53.0, 58.0),
        (47.0, 41.0),
        (32.0, 33.0),
        (17.0, 41.0),
        (11.0, 58.0),
        (2.0, 58.0),
    ];
    const YELLOW_POLY: [(f32, f32); 4] = [(18.0, 0.0), (64.0, 0.0), (64.0, 35.0), (12.0, 18.0)];
    const DIA_FRONT: [(f32, f32); 4] = [(32.0, 40.8), (40.4, 49.2), (32.0, 57.6), (23.6, 49.2)];
    const DIA_BACK: [(f32, f32); 4] = [(32.0, 42.8), (40.4, 51.2), (32.0, 59.6), (23.6, 51.2)];

    const COL_BACK: u32 = 0xFF1E2630;
    const COL_BLUE: u32 = 0xFF0098DC;
    const COL_CYAN: u32 = 0xFF2BC0FF;
    const COL_YELLOW: u32 = 0xFFFFD802;

    let dia_color = match tone {
        crate::anim::ShellTone::Caution => Some(COL_YELLOW),
        crate::anim::ShellTone::Unread => Some(COL_CYAN),
        crate::anim::ShellTone::Standby => None,
    };

    for y in 0..SIZE {
        for x in 0..SIZE {
            let vx = (x as f32 + 0.5) * 64.0 / (SIZE as f32);
            let vy = (y as f32 + 0.5) * 64.0 / (SIZE as f32);
            let mut col = 0u32;
            let lx = vx;
            let ly_back = vy - 1.5;
            if point_in_poly(lx, ly_back, &ARCH_POLY) {
                col = COL_BACK;
            }
            let ly = vy + 1.5;
            if point_in_poly(lx, ly, &ARCH_POLY) {
                col = if point_in_poly(lx, ly, &YELLOW_POLY) {
                    COL_YELLOW
                } else {
                    COL_BLUE
                };
            }
            if let Some(dc) = dia_color {
                if point_in_poly(vx, vy, &DIA_BACK) {
                    col = COL_BACK;
                }
                if point_in_poly(vx, vy, &DIA_FRONT) {
                    col = dc;
                }
            }
            pixels[(y * SIZE + x) as usize] = col;
        }
    }

    unsafe {
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: SIZE,
                biHeight: -SIZE, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let hdc = GetDC(HWND::default());
        let mut bits: *mut c_void = ptr::null_mut();
        let Ok(hbm_color) = CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
            ReleaseDC(HWND::default(), hdc);
            return None;
        };
        ReleaseDC(HWND::default(), hdc);

        if !bits.is_null() {
            ptr::copy_nonoverlapping(
                pixels.as_ptr() as *const u8,
                bits as *mut u8,
                pixels.len() * 4,
            );
        }

        let mask_bytes = vec![0u8; ((SIZE * SIZE) / 8) as usize];
        let hbm_mask = CreateBitmap(SIZE, SIZE, 1, 1, Some(mask_bytes.as_ptr() as *const c_void));

        let ii = ICONINFO {
            fIcon: BOOL(1),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };
        let icon = CreateIconIndirect(&ii).ok();
        let _ = DeleteObject(hbm_color);
        let _ = DeleteObject(hbm_mask);
        icon
    }
}

#[allow(dead_code)]
pub fn create_tray_icon() -> Option<HICON> {
    create_tray_icon_for_tone(crate::anim::ShellTone::Caution)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effective_dpi_scales_by_os_dpi_and_height() {
        let sec = RECT {
            left: 168,
            top: 1440,
            right: 1280,
            bottom: 1440 + 786,
        };
        let eff_sec = compute_effective_dpi_for_monitor(sec, 96);
        assert!(
            (eff_sec - 103.68).abs() < 0.5,
            "expected ~103.7 on secondary, got {eff_sec}"
        );

        let pri = RECT {
            left: 0,
            top: 0,
            right: 2560,
            bottom: 1380,
        };
        let eff_pri = compute_effective_dpi_for_monitor(pri, 120);
        assert!(
            eff_pri > 140.0 && eff_pri < 170.0,
            "expected ~153.6 on 2K 125%, got {eff_pri}"
        );

        let uhd = RECT {
            left: 0,
            top: 0,
            right: 3840,
            bottom: 2100,
        };
        let eff_4k = compute_effective_dpi_for_monitor(uhd, 144);
        assert!(
            (96.0..=240.0).contains(&eff_4k) && eff_4k > eff_pri,
            "expected > primary and clamped <= 240 on 4K 150%, got {eff_4k}"
        );
    }

    #[test]
    fn sanitize_jump_query_strips_controls_and_caps_len() {
        assert_eq!(sanitize_jump_query("  \n\t  "), None);
        assert_eq!(
            sanitize_jump_query("  Hello\n\tWorld\r\n  "),
            Some("Hello World".to_string())
        );
        let long = "一二三四五六七八九十".repeat(6);
        let res = sanitize_jump_query(&long).unwrap();
        assert_eq!(res.chars().count(), 48);
    }

    #[test]
    fn clamp_with_collapsed_min_h_preserves_compact_height() {
        let monitors = vec![MonitorInfoData {
            device_name: r"\\.\DISPLAY1".to_string(),
            monitor_rect: RECT {
                left: 0,
                top: 0,
                right: 1112,
                bottom: 834,
            },
            work: RECT {
                left: 0,
                top: 0,
                right: 1112,
                bottom: 786,
            },
            is_primary: true,
            dpi: 96,
        }];
        assert_eq!(
            clamp_rect_against_monitors(&monitors, 820, 10, 264, 62, 62),
            None
        );
        assert_eq!(
            clamp_rect_against_monitors(&monitors, 900, 10, 264, 62, 62),
            Some((848, 10, 264, 62))
        );
        assert_eq!(
            clamp_rect_against_monitors(&monitors, 820, 10, 264, 62, 200),
            Some((820, 10, 264, 200))
        );
    }

    #[test]
    fn docked_shell_rect_anchors_all_four_edges() {
        let work = RECT {
            left: 168,
            top: 1440,
            right: 1280,
            bottom: 2226, // 1112 x 786
        };

        // Right edge flush to work.right
        let (rc_r, fx_r) =
            compute_docked_shell_rect(work, 96.0, DockEdge::Right, None, 288.0, 372.0);
        assert_eq!(rc_r.right, work.right);
        assert_eq!(rc_r.left, work.right - 288);
        assert_eq!(rc_r.top, work.top + 164);
        assert_eq!(fx_r, FxSide::Right);

        // Left edge flush to work.left
        let (rc_l, fx_l) =
            compute_docked_shell_rect(work, 96.0, DockEdge::Left, None, 32.0, 122.0);
        assert_eq!(rc_l.left, work.left);
        assert_eq!(rc_l.right, work.left + 32);
        assert_eq!(fx_l, FxSide::Left);

        // Top edge flush to work.top, right-aligned with 24px inset
        let (rc_t, fx_t) =
            compute_docked_shell_rect(work, 96.0, DockEdge::Top, None, 78.0, 10.0);
        assert_eq!(rc_t.top, work.top);
        assert_eq!(rc_t.right, work.right - 24);
        assert_eq!(fx_t, FxSide::Right);

        // Top edge shifted to left half flips fx_side to Left
        let (rc_tl, fx_tl) =
            compute_docked_shell_rect(work, 96.0, DockEdge::Top, Some(900.0), 78.0, 10.0);
        assert_eq!(rc_tl.right, work.right - 900);
        assert_eq!(fx_tl, FxSide::Left);

        // Bottom edge flush against rcWork.bottom (taskbar top)
        let (rc_b, fx_b) =
            compute_docked_shell_rect(work, 96.0, DockEdge::Bottom, None, 300.0, 364.0);
        assert_eq!(rc_b.bottom, work.bottom);
        assert_eq!(rc_b.top, work.bottom - 364);
        assert_eq!(rc_b.right, work.right - 24);
        assert_eq!(fx_b, FxSide::Right);
    }

    #[test]
    fn full_edge_free_dock_allows_bottom_and_left_corners_while_clamping_expanded() {
        let work = RECT {
            left: 0,
            top: 0,
            right: 1112,
            bottom: 786,
        };
        // Standby can park all the way at the bottom edge (offset = 786 - 122 = 664)
        let (sb_r, _) =
            compute_docked_shell_rect(work, 96.0, DockEdge::Right, Some(664.0), 32.0, 122.0);
        assert_eq!(sb_r.bottom, 786);
        assert_eq!(sb_r.top, 664);

        // Expanded panel temporarily clamps inside work area without mutating persisted offset
        let (exp_r, _) =
            compute_docked_shell_rect(work, 96.0, DockEdge::Right, Some(664.0), 288.0, 372.0);
        assert_eq!(exp_r.bottom, 786);
        assert_eq!(exp_r.top, 786 - 372);

        // Horizontal offset conversion round-trips cleanly
        let lead = leading_dip_from_standby_offset_dip(
            work,
            96.0,
            DockEdge::Top,
            Some(924.0),
            188.0,
            28.0,
        );
        assert!((lead - 0.0).abs() < 0.01);
        let back = standby_offset_dip_from_leading_dip(work, 96.0, DockEdge::Top, lead, 188.0, 28.0);
        assert!((back - 924.0).abs() < 0.01);
    }

    #[test]
    fn resolve_dock_monitor_handles_hotplug_fallback_and_return() {
        let primary = MonitorInfoData {
            device_name: r"\\.\DISPLAY1".to_string(),
            monitor_rect: RECT {
                left: 0,
                top: 0,
                right: 2560,
                bottom: 1440,
            },
            work: RECT {
                left: 0,
                top: 0,
                right: 2560,
                bottom: 1380,
            },
            is_primary: true,
            dpi: 120,
        };
        let secondary = MonitorInfoData {
            device_name: r"\\.\DISPLAY2".to_string(),
            monitor_rect: RECT {
                left: 724,
                top: 1440,
                right: 1836,
                bottom: 2274,
            },
            work: RECT {
                left: 724,
                top: 1440,
                right: 1836,
                bottom: 2226,
            },
            is_primary: false,
            dpi: 96,
        };
        let both = vec![primary.clone(), secondary.clone()];
        let single = vec![primary.clone()];

        // Secondary present -> resolves to secondary
        let m1 = resolve_dock_monitor_from_list(
            &both,
            DockMonitorPref::Secondary,
            Some(r"\\.\DISPLAY2"),
        );
        assert_eq!(m1.device_name, r"\\.\DISPLAY2");

        // Secondary unplugged -> falls back to primary
        let m2 = resolve_dock_monitor_from_list(
            &single,
            DockMonitorPref::Secondary,
            Some(r"\\.\DISPLAY2"),
        );
        assert_eq!(m2.device_name, r"\\.\DISPLAY1");

        // Secondary reconnected -> automatically returns to secondary
        let m3 = resolve_dock_monitor_from_list(
            &both,
            DockMonitorPref::Secondary,
            Some(r"\\.\DISPLAY2"),
        );
        assert_eq!(m3.device_name, r"\\.\DISPLAY2");

        // User explicitly docked to primary -> stays on primary even with secondary connected
        let m4 = resolve_dock_monitor_from_list(
            &both,
            DockMonitorPref::Primary,
            Some(r"\\.\DISPLAY1"),
        );
        assert_eq!(m4.device_name, r"\\.\DISPLAY1");
    }

    #[test]
    fn monitor_has_top_seam_detects_y1440_secondary_only() {
        let primary = MonitorInfoData {
            device_name: r"\\.\DISPLAY1".to_string(),
            monitor_rect: RECT {
                left: 0,
                top: 0,
                right: 2560,
                bottom: 1440,
            },
            work: RECT {
                left: 0,
                top: 0,
                right: 2560,
                bottom: 1380,
            },
            is_primary: true,
            dpi: 120,
        };
        let secondary = MonitorInfoData {
            device_name: r"\\.\DISPLAY2".to_string(),
            monitor_rect: RECT {
                left: 724,
                top: 1440,
                right: 1836,
                bottom: 2274,
            },
            work: RECT {
                left: 724,
                top: 1440,
                right: 1836,
                bottom: 2226,
            },
            is_primary: false,
            dpi: 96,
        };
        let all = vec![primary.clone(), secondary.clone()];
        assert!(!monitor_has_top_seam(&primary, &all));
        assert!(monitor_has_top_seam(&secondary, &all));
        assert_eq!(monitor_short_label(&primary, &all), "M1");
        assert_eq!(monitor_short_label(&secondary, &all), "M2");
    }

    #[test]
    fn layered_window_rect_has_zero_pad_on_docked_wall() {
        let work = RECT {
            left: 168,
            top: 1440,
            right: 1280,
            bottom: 2226,
        };
        let (sr, _) = compute_docked_shell_rect(work, 96.0, DockEdge::Right, None, 288.0, 372.0);
        let (wr, ox, oy) = compute_layered_window_rect(sr, work, DockEdge::Right, 48);
        assert_eq!(wr.right, work.right);
        assert_eq!(wr.right - sr.right, 0);
        assert_eq!(ox, 48);
        assert_eq!(oy, 48);

        let (st, _) = compute_docked_shell_rect(work, 96.0, DockEdge::Top, None, 78.0, 10.0);
        let (wt, _, oyt) = compute_layered_window_rect(st, work, DockEdge::Top, 48);
        assert_eq!(wt.top, work.top);
        assert_eq!(oyt, 0);

        let (sb, _) = compute_docked_shell_rect(work, 96.0, DockEdge::Bottom, None, 300.0, 364.0);
        let (wb, _, _) = compute_layered_window_rect(sb, work, DockEdge::Bottom, 48);
        assert_eq!(wb.bottom, work.bottom);
        assert_eq!(wb.bottom - sb.bottom, 0);

        let (sl, _) = compute_docked_shell_rect(work, 96.0, DockEdge::Left, None, 32.0, 122.0);
        let (wl, oxl, _) = compute_layered_window_rect(sl, work, DockEdge::Left, 48);
        assert_eq!(wl.left, work.left);
        assert_eq!(oxl, 0);
    }

    #[test]
    fn create_tray_icon_returns_valid_icon() {
        for tone in [
            crate::anim::ShellTone::Caution,
            crate::anim::ShellTone::Unread,
            crate::anim::ShellTone::Standby,
        ] {
            let icon = create_tray_icon_for_tone(tone).expect("tray icon should succeed");
            assert!(!icon.0.is_null());
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::DestroyIcon(icon);
            }
        }
    }
}
