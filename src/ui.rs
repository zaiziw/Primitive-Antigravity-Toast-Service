use crate::anim::{
    border_dip, canonical_origin, compute_shutter_sweep, dims_for_edge, inner_body_insets,
    inner_chamfer, lerp, lerp_rgb, outer_chamfer_for_state, outer_chamfer_offset,
    sample_outline_pulse, shadow_offset_for_state, FloatAnim, OutlinePulseProfile,
    OutlinePulseSample, ShellTone, ShutterSweep, ViewState, EASE_EMPH, EASE_OP, EASE_STANDARD,
    PEEK_PULSE_PROFILE, STANDBY_PULSE_PROFILE,
};
use crate::drag::{DragCommit, DragController, DragPhase};
use crate::model::{
    format_relative_time, save_config, save_history, AppConfig, DockEdge, DragStyle, NotifItem,
    NotifKind,
};
use crate::win_util::{
    compute_docked_shell_rect, compute_effective_dpi_for_monitor, compute_layered_window_rect,
    copy_to_clipboard, create_tray_icon_for_tone, jump_to_antigravity_conversation, load_app_icon,
    resolve_dock_monitor, system_animations_enabled, FxSide, MonitorInfoData,
};
use crate::wpn::{SharedState, WM_APP_NOTIFS_UPDATED};
use chrono::Utc;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP,
    D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1Layer, ID2D1PathGeometry,
    ID2D1SolidColorBrush, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2,
    D2D1_LAYER_OPTIONS_NONE, D2D1_LAYER_PARAMETERS, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT,
    D2D1_RENDER_TARGET_USAGE_NONE, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection, IDWriteTextFormat,
    IDWriteTextLayout, DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_BLACK,
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_EXTRA_BOLD, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TEXT_METRICS, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING, DWRITE_WORD_WRAPPING_EMERGENCY_BREAK, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, ValidateRect,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetDoubleClickTime, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE,
    TRACKMOUSEEVENT, VK_ESCAPE,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CheckMenuRadioItem, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, KillTimer,
    LoadCursorW, PostQuitMessage, RegisterClassW, SetCursor, SetForegroundWindow, SetTimer,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, TrackPopupMenu, TranslateMessage,
    UpdateLayeredWindow, GWLP_USERDATA, HICON, HWND_NOTOPMOST, HWND_TOPMOST, IDC_ARROW, IDC_HAND,
    IDC_SIZEALL, MA_ACTIVATE, MA_NOACTIVATE, MF_BYCOMMAND, MF_CHECKED, MF_POPUP, MF_SEPARATOR,
    MF_STRING, MF_UNCHECKED, MSG, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SW_SHOWNOACTIVATE, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON, ULW_ALPHA,
    WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_CAPTURECHANGED, WM_COMMAND, WM_DESTROY, WM_DISPLAYCHANGE,
    WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR,
    WM_SETTINGCHANGE, WM_TIMER, WNDCLASSW, WS_CLIPCHILDREN, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

pub const WINDOW_CLASS_NAME: PCWSTR = w!("AgyNotifBarWindow");
pub const WM_APP_SHOW_WINDOW: u32 = WM_APP + 2;
const WM_TRAY_ICON: u32 = WM_APP + 10;

const TIMER_REFRESH_TIME: usize = 1;
const TIMER_HIDE_TOAST: usize = 2;
const TIMER_DISPLAY_CHANGE: usize = 3;
const TIMER_ANIM: usize = 4;

const TRAY_ID: u32 = 1;
const CMD_TOGGLE_VISIBLE: usize = 1001;
const CMD_TOGGLE_TOPMOST: usize = 1006;
const CMD_QUIT: usize = 1015;
const CMD_DRAG_STYLE_MORPH: usize = 1016;
const CMD_DRAG_STYLE_PLATEN: usize = 1017;
const CMD_DRAG_STYLE_BEACON: usize = 1018;

// Exact prototype constants (DIPs)
const EXP_HEADER_H: f32 = 48.0;
const EXP_TOOLBAR_H: f32 = 30.0;
const EXP_FOOTER_H: f32 = 22.0;
const EXP_LIST_PAD: f32 = 8.0;
const CARD_GAP: f32 = 8.0;
const PEEK_META_H: f32 = 30.0;
const PEEK_ACTIONS_H: f32 = 28.0;
const PEEK_PROGRESS_H: f32 = 4.0;
const PEEK_DURATION_MS: f32 = 6000.0;
const SILENT_RETURN_GRACE_MS: f32 = 380.0;
const LAYERED_MARGIN_DIP: f32 = 48.0;
const PEEK_PULSE_MARGIN_DIP: f32 = 24.0;
const STANDBY_PULSE_MARGIN_DIP: f32 = 18.0;

// AK/UI Light-Paper Palette
pub(crate) const COL_CANVAS: u32 = 0xE9EBE7;
pub(crate) const COL_PAPER: u32 = 0xF3F4EF;
pub(crate) const COL_PAPER_BRIGHT: u32 = 0xF6F7F3;
pub(crate) const COL_PAPER_CAUTION: u32 = 0xFFF9DC;
const COL_PAPER_CAUTION_META: u32 = 0xFFF5C2;
pub(crate) const COL_RECESSED: u32 = 0xE1E4DF;
const COL_FOOTER_BG: u32 = 0xDADED8;
const COL_READ_BG: u32 = 0xE2E5E0;
const COL_READ_TEXT: u32 = 0x61696F;
pub(crate) const COL_GRAPHITE: u32 = 0x1D2126;
pub(crate) const COL_INK: u32 = 0x111315;
pub(crate) const COL_OUTLINE: u32 = 0x262C33;
pub(crate) const COL_HAIRLINE: u32 = 0xAEB4AF;
const COL_HAIRLINE_SOFT: u32 = 0xC3C8C3;
pub(crate) const COL_TEXT: u32 = 0x171A1D;
const COL_BODY: u32 = 0x41494E;
pub(crate) const COL_META: u32 = 0x525B61;
pub(crate) const COL_YELLOW: u32 = 0xFFD802;
const COL_YELLOW_BORDER: u32 = 0xB89000;
pub(crate) const COL_YELLOW_TEXT: u32 = 0x7A6300;
pub(crate) const COL_BLUE: u32 = 0x0098DC;
pub(crate) const COL_BLUE_PAPER: u32 = 0x0073A1;
const COL_BLUE_BRIGHT: u32 = 0x22BBFF;
pub(crate) const COL_ORANGE: u32 = 0xF6540E;
const COL_GREEN: u32 = 0x3DB870;
pub(crate) const COL_GRAY: u32 = 0x8C949A;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChamferCorner {
    TopLeft,
    TopRight,
    BottomLeft,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToolbarBtn {
    AutoJump,
    PeekAutoHide,
    MarkAllRead,
    ClearRead,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HitTarget {
    None,
    Silent,
    Standby,
    PeekBody,
    PeekClose,
    PeekRead,
    PeekExpand,
    ExpHeader,
    Toolbar(ToolbarBtn),
    CardBody(usize),
    CardDismiss(usize),
    CardToggleRead(usize),
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct RectF {
    pub(crate) l: f32,
    pub(crate) t: f32,
    pub(crate) r: f32,
    pub(crate) b: f32,
}

impl RectF {
    pub(crate) fn new(l: f32, t: f32, r: f32, b: f32) -> Self {
        Self { l, t, r, b }
    }
    pub(crate) fn w(&self) -> f32 {
        (self.r - self.l).max(0.0)
    }
    pub(crate) fn h(&self) -> f32 {
        (self.b - self.t).max(0.0)
    }
    fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.l && x <= self.r && y >= self.t && y <= self.b
    }
    pub(crate) fn inset(&self, dx: f32, dy: f32) -> Self {
        Self {
            l: self.l + dx,
            t: self.t + dy,
            r: (self.r - dx).max(self.l + dx),
            b: (self.b - dy).max(self.t + dy),
        }
    }
    pub(crate) fn offset(&self, dx: f32, dy: f32) -> Self {
        Self {
            l: self.l + dx,
            t: self.t + dy,
            r: self.r + dx,
            b: self.b + dy,
        }
    }
    pub(crate) fn to_d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.l,
            top: self.t,
            right: self.r,
            bottom: self.b,
        }
    }
}

#[derive(Debug, Clone)]
struct CardHit {
    key: String,
    kind: NotifKind,
    body: String,
    arrival_unix_secs: i64,
    conversation_id: Option<String>,
    conversation_hint: Option<String>,
    copy_text: String,
    rect: RectF,
    dismiss_rect: RectF,
    toggle_read_rect: RectF,
}

#[derive(Debug, Clone)]
struct ToolbarHit {
    btn: ToolbarBtn,
    rect: RectF,
}

#[derive(Debug, Clone, Copy)]
enum DismissPhase {
    None,
    SlideOut(Instant),
    CollapseGap(Instant, f32),
}

#[derive(Debug, Clone)]
struct CardAnimState {
    hover_t: f32,
    toggle_read_hover_t: f32,
    read_t: f32,
    sheen_start: Option<Instant>,
    stagger_start: Option<Instant>,
    stagger_delay_ms: f32,
    slot_reveal_start: Option<Instant>,
    dismiss_phase: DismissPhase,
    jump_target: bool,
    jump_retract_start: Option<Instant>,
}

impl CardAnimState {
    fn new(read: bool) -> Self {
        Self {
            hover_t: 0.0,
            toggle_read_hover_t: 0.0,
            read_t: if read { 1.0 } else { 0.0 },
            sheen_start: None,
            stagger_start: None,
            stagger_delay_ms: 0.0,
            slot_reveal_start: None,
            dismiss_phase: DismissPhase::None,
            jump_target: false,
            jump_retract_start: None,
        }
    }
}

#[derive(Debug, Clone)]
struct PendingAction {
    due: Instant,
    kind: PendingActionKind,
}

#[derive(Debug, Clone)]
enum PendingActionKind {
    CollapseStage2 {
        target: ViewState,
    },
    CollapseReveal {
        target: ViewState,
    },
    StandbyToSilentStage2,
    StandbyToSilentReveal,
    FinishPeekJump,
    FinishPeekJumpRetract,
    FinishPeekDisappear {
        mode: PeekDisappearMode,
        key: String,
    },
    FinishExpandedJump {
        key: String,
    },
    FinishExpandedJumpRetract,
    StartCardCollapseGap {
        key: String,
        card_h: f32,
    },
    FinalizeCardDismiss {
        key: String,
    },
    StartClearCardSlide {
        key: String,
    },
    FinalizeClearRead,
    PostDropRetractToSilent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PeekDisappearMode {
    Read,
    Close,
    Timeout,
    SyncedRead,
}

fn peek_disappear_ribbon(mode: PeekDisappearMode) -> Option<(&'static str, u32, f32)> {
    match mode {
        PeekDisappearMode::Close | PeekDisappearMode::Timeout => None,
        PeekDisappearMode::Read => Some(("✓ READ // 已标为已读", COL_BLUE_BRIGHT, 180.0)),
        PeekDisappearMode::SyncedRead => Some(("✓ READ // 已同步已读", COL_BLUE_BRIGHT, 140.0)),
    }
}

fn apply_peek_disappear_to_history(
    history: &mut crate::model::HistoryStore,
    mode: PeekDisappearMode,
    key: &str,
) -> bool {
    match mode {
        PeekDisappearMode::Read => history.mark_read_single(key),
        PeekDisappearMode::Close | PeekDisappearMode::Timeout | PeekDisappearMode::SyncedRead => {
            false
        }
    }
}

fn should_auto_hide_synced_peek(items: &[NotifItem], peek_item_key: Option<&str>) -> bool {
    let Some(pk) = peek_item_key else {
        return false;
    };
    match items.iter().find(|i| i.key == pk) {
        Some(item) => item.read,
        None => true,
    }
}

pub(crate) struct LayeredSurface {
    pub(crate) mem_dc: HDC,
    hbm: HBITMAP,
    old_hbm: HGDIOBJ,
    cap_w: i32,
    cap_h: i32,
}

impl LayeredSurface {
    pub(crate) fn new() -> Self {
        let mem_dc = unsafe { CreateCompatibleDC(HDC::default()) };
        Self {
            mem_dc,
            hbm: HBITMAP::default(),
            old_hbm: HGDIOBJ::default(),
            cap_w: 0,
            cap_h: 0,
        }
    }

    pub(crate) fn ensure_size(&mut self, w_px: i32, h_px: i32) -> bool {
        let w = w_px.max(1);
        let h = h_px.max(1);
        // Non-shrinking top-down DIB: reuse existing buffer with zero reallocation during morphs.
        if w <= self.cap_w && h <= self.cap_h && !self.hbm.0.is_null() {
            return true;
        }
        let alloc_w = w.max(self.cap_w);
        let alloc_h = h.max(self.cap_h);
        unsafe {
            if !self.old_hbm.0.is_null() {
                let _ = SelectObject(self.mem_dc, self.old_hbm);
                self.old_hbm = HGDIOBJ::default();
            }
            if !self.hbm.0.is_null() {
                let _ = DeleteObject(self.hbm);
                self.hbm = HBITMAP::default();
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: alloc_w,
                    biHeight: -alloc_h, // top-down 32bpp premultiplied BGRA
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = ptr::null_mut();
            let Ok(hbm) = CreateDIBSection(self.mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                self.cap_w = 0;
                self.cap_h = 0;
                return false;
            };
            self.old_hbm = SelectObject(self.mem_dc, hbm);
            self.hbm = hbm;
            self.cap_w = alloc_w;
            self.cap_h = alloc_h;
            true
        }
    }
}

impl Drop for LayeredSurface {
    fn drop(&mut self) {
        unsafe {
            if !self.old_hbm.0.is_null() {
                let _ = SelectObject(self.mem_dc, self.old_hbm);
            }
            if !self.hbm.0.is_null() {
                let _ = DeleteObject(self.hbm);
            }
            if !self.mem_dc.0.is_null() {
                let _ = DeleteDC(self.mem_dc);
            }
        }
    }
}

#[derive(Debug, Clone)]
struct RibbonState {
    text: String,
    text_rgb: u32,
    start: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReticleKind {
    Expand,
    JumpLock,
    DropPulse,
}

#[derive(Debug, Clone, Copy)]
struct ReticleAnim {
    start: Instant,
    kind: ReticleKind,
}

struct CachedCardLayout {
    width_key: i32,
    kind: NotifKind,
    title: String,
    body: String,
    base_height: f32,
    title_layout: Option<IDWriteTextLayout>,
    body_layout: Option<IDWriteTextLayout>,
}

struct AppState {
    hwnd: HWND,
    eff_dpi: f32,
    monitor_work: RECT,
    current_monitor: MonitorInfoData,
    fx_side: FxSide,
    reduced_motion: bool,
    config: AppConfig,
    drag: DragController,
    drag_settle_anim: Option<FloatAnim>,
    suppress_next_rbutton_up: bool,
    in_render: bool,
    shared: Arc<Mutex<SharedState>>,
    cached_items: Vec<NotifItem>,
    card_layout_cache: HashMap<String, CachedCardLayout>,
    stop_flag: Arc<AtomicBool>,
    tray_icon_caution: Option<HICON>,
    tray_icon_unread: Option<HICON>,
    tray_icon_standby: Option<HICON>,
    tray_tone: ShellTone,
    app_icon: Option<HICON>,

    d2d_factory: ID2D1Factory,
    dwrite_factory: IDWriteFactory,
    dc_rt: ID2D1DCRenderTarget,
    solid_brush: ID2D1SolidColorBrush,
    shell_layer: ID2D1Layer,
    aux_layer: ID2D1Layer,
    surface: LayeredSurface,

    // Text formats (all micro-labels/timestamps/footer >= 9.5 DIP)
    fmt_command_title: IDWriteTextFormat,
    fmt_mono_kicker: IDWriteTextFormat,
    fmt_mono_kicker_r: IDWriteTextFormat,
    fmt_mono_kicker_c: IDWriteTextFormat,
    fmt_bay_num: IDWriteTextFormat,
    fmt_bay_label: IDWriteTextFormat,
    fmt_standby_v_count: IDWriteTextFormat,
    fmt_standby_h_count: IDWriteTextFormat,
    fmt_standby_code: IDWriteTextFormat,
    fmt_chevron: IDWriteTextFormat,
    fmt_chevron_sm: IDWriteTextFormat,
    fmt_btn: IDWriteTextFormat,
    fmt_mono_btn: IDWriteTextFormat,
    fmt_mono_code: IDWriteTextFormat,
    fmt_mono_code_r: IDWriteTextFormat,
    fmt_time: IDWriteTextFormat,
    fmt_time_l: IDWriteTextFormat,
    fmt_card_title: IDWriteTextFormat,
    fmt_card_body: IDWriteTextFormat,
    fmt_cmd_strip: IDWriteTextFormat,
    fmt_peek_title: IDWriteTextFormat,
    fmt_peek_body: IDWriteTextFormat,
    fmt_peek_timer: IDWriteTextFormat,
    fmt_close: IDWriteTextFormat,
    fmt_footer_l: IDWriteTextFormat,
    fmt_footer_r: IDWriteTextFormat,
    fmt_watermark: IDWriteTextFormat,
    fmt_empty_code: IDWriteTextFormat,
    fmt_empty_sub: IDWriteTextFormat,
    fmt_ribbon: IDWriteTextFormat,
    fmt_ribbon_r: IDWriteTextFormat,
    fmt_toast: IDWriteTextFormat,

    // Core 4-state shell
    view: ViewState,
    peek_item_key: Option<String>,
    peek_temp_offset_dip: Option<f32>,
    peek_offset_anim: Option<FloatAnim>,
    peek_dblclick_guard: Option<PeekDblClickGuard>,
    peek_dblclick_armed_down: Option<POINT>,
    peek_remaining_ms: f32,
    peek_hover_hold: bool,
    peek_locked_label: Option<&'static str>,
    peek_ribbon: Option<RibbonState>,
    peek_body_retract_start: Option<Instant>,
    outline_pulse_start: Option<Instant>,
    outline_pulse_tone: Option<ShellTone>,
    peek_cached_height_dip: f32,
    known_visible_keys: HashSet<String>,

    // Morphing geometry & FX state
    shell_w_anim: FloatAnim,
    shell_h_anim: FloatAnim,
    cut_anim: FloatAnim,
    sh_off_anim: FloatAnim,
    shell_w_cur: f32,
    shell_h_cur: f32,
    last_expand_origin: Option<(f32, f32)>,
    shutter: Option<ShutterSweep>,
    signal_wipe_start: Option<Instant>,
    reticles: Option<ReticleAnim>,
    wake_start: Option<Instant>,
    retreat_view: Option<ViewState>,
    retreat_start: Option<Instant>,
    standby_wake_start: Option<Instant>,
    standby_retract_start: Option<Instant>,
    pending_reveal: Option<ViewState>,
    count_anim: Option<FloatAnim>,
    last_displayed_count: usize,

    // Dwell & idle grace timers
    dwell_start: Option<Instant>,
    silent_grace_until: Option<Instant>,
    busy_lock: bool,
    pending_actions: Vec<PendingAction>,
    last_frame_ts: Instant,
    anim_timer_active: bool,

    // Interaction state
    pointer_inside_shell: bool,
    hover_x: f32, // relative to current shell_rc top-left in DIPs
    hover_y: f32,
    last_hover_target: HitTarget,
    pressed_target: HitTarget,
    last_shell_win_off: (i32, i32), // offset of shell_rc inside layered window (px)
    last_win_rc: RECT,
    last_shell_rc: RECT,
    menu_open: bool,
    last_blank_collapse_at: Option<Instant>,

    // Control hover/sheen smooth values
    exp_header_hover_t: f32,
    exp_header_sheen: Option<Instant>,
    peek_body_hover_t: f32,
    peek_body_sheen: Option<Instant>,
    peek_close_hover_t: f32,
    peek_close_sheen: Option<Instant>,
    peek_read_hover_t: f32,
    peek_expand_hover_t: f32,
    standby_hover_t: f32,
    standby_sheen: Option<Instant>,
    silent_hover_t: f32,
    toolbar_hover_t: [f32; 4],

    // List scroll, toast, per-card animations & hit boxes
    scroll_y: f32,
    scroll_target_y: f32,
    max_scroll_y: f32,
    toast_text: Option<String>,
    card_anims: HashMap<String, CardAnimState>,
    list_is_jumping: bool,

    peek_body_hit: RectF,
    peek_close_hit: RectF,
    peek_read_hit: RectF,
    peek_expand_hit: RectF,
    exp_header_hit: RectF,
    toolbar_hits: Vec<ToolbarHit>,
    card_hits: Vec<CardHit>,
}

pub(crate) fn color_hex(rgb: u32, alpha: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((rgb >> 16) & 0xFF) as f32 / 255.0,
        g: ((rgb >> 8) & 0xFF) as f32 / 255.0,
        b: (rgb & 0xFF) as f32 / 255.0,
        a: alpha,
    }
}

fn pick_command_font_family(dw: &IDWriteFactory) -> PCWSTR {
    unsafe {
        let mut coll: Option<IDWriteFontCollection> = None;
        if dw.GetSystemFontCollection(&mut coll, false).is_ok() {
            if let Some(c) = coll {
                for &candidate in &[w!("Noto Serif SC"), w!("Source Han Serif SC")] {
                    let mut idx = 0u32;
                    let mut exists = windows::Win32::Foundation::BOOL(0);
                    if c.FindFamilyName(candidate, &mut idx, &mut exists).is_ok()
                        && exists.as_bool()
                    {
                        return candidate;
                    }
                }
            }
        }
    }
    w!("Microsoft YaHei UI")
}

pub(crate) fn make_text_format(
    dw: &IDWriteFactory,
    family: PCWSTR,
    size: f32,
    weight: DWRITE_FONT_WEIGHT,
    align: DWRITE_TEXT_ALIGNMENT,
    valign: DWRITE_PARAGRAPH_ALIGNMENT,
    ellipsis: bool,
    wrapping: DWRITE_WORD_WRAPPING,
) -> IDWriteTextFormat {
    unsafe {
        let fmt = dw
            .CreateTextFormat(
                family,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("zh-CN"),
            )
            .expect("create text format");
        let _ = fmt.SetTextAlignment(align);
        let _ = fmt.SetParagraphAlignment(valign);
        let _ = fmt.SetWordWrapping(wrapping);
        if ellipsis {
            let trimming = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                delimiter: 0,
                delimiterCount: 0,
            };
            if let Ok(sign) = dw.CreateEllipsisTrimmingSign(&fmt) {
                let _ = fmt.SetTrimming(&trimming, &sign);
            }
        }
        fmt
    }
}

pub(crate) fn create_single_chamfer_geo(
    factory: &ID2D1Factory,
    rect: RectF,
    corner: ChamferCorner,
    cut: f32,
) -> Option<ID2D1PathGeometry> {
    let w = rect.w();
    let h = rect.h();
    if w <= 0.1 || h <= 0.1 {
        return None;
    }
    let c = cut.min(w * 0.48).min(h * 0.48).max(0.0);
    unsafe {
        let geo = factory.CreatePathGeometry().ok()?;
        let sink = geo.Open().ok()?;
        match corner {
            ChamferCorner::TopLeft => {
                sink.BeginFigure(
                    D2D_POINT_2F {
                        x: rect.l + c,
                        y: rect.t,
                    },
                    D2D1_FIGURE_BEGIN_FILLED,
                );
                sink.AddLines(&[
                    D2D_POINT_2F {
                        x: rect.r,
                        y: rect.t,
                    },
                    D2D_POINT_2F {
                        x: rect.r,
                        y: rect.b,
                    },
                    D2D_POINT_2F {
                        x: rect.l,
                        y: rect.b,
                    },
                    D2D_POINT_2F {
                        x: rect.l,
                        y: rect.t + c,
                    },
                ]);
            }
            ChamferCorner::TopRight => {
                sink.BeginFigure(
                    D2D_POINT_2F {
                        x: rect.l,
                        y: rect.t,
                    },
                    D2D1_FIGURE_BEGIN_FILLED,
                );
                sink.AddLines(&[
                    D2D_POINT_2F {
                        x: rect.r - c,
                        y: rect.t,
                    },
                    D2D_POINT_2F {
                        x: rect.r,
                        y: rect.t + c,
                    },
                    D2D_POINT_2F {
                        x: rect.r,
                        y: rect.b,
                    },
                    D2D_POINT_2F {
                        x: rect.l,
                        y: rect.b,
                    },
                ]);
            }
            ChamferCorner::BottomLeft => {
                sink.BeginFigure(
                    D2D_POINT_2F {
                        x: rect.l,
                        y: rect.t,
                    },
                    D2D1_FIGURE_BEGIN_FILLED,
                );
                sink.AddLines(&[
                    D2D_POINT_2F {
                        x: rect.r,
                        y: rect.t,
                    },
                    D2D_POINT_2F {
                        x: rect.r,
                        y: rect.b,
                    },
                    D2D_POINT_2F {
                        x: rect.l + c,
                        y: rect.b,
                    },
                    D2D_POINT_2F {
                        x: rect.l,
                        y: rect.b - c,
                    },
                ]);
            }
        }
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        let _ = sink.Close();
        Some(geo)
    }
}

pub(crate) fn create_polygon_geo(factory: &ID2D1Factory, pts: &[D2D_POINT_2F]) -> Option<ID2D1PathGeometry> {
    if pts.len() < 3 {
        return None;
    }
    unsafe {
        let geo = factory.CreatePathGeometry().ok()?;
        let sink = geo.Open().ok()?;
        sink.BeginFigure(pts[0], D2D1_FIGURE_BEGIN_FILLED);
        sink.AddLines(&pts[1..]);
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        let _ = sink.Close();
        Some(geo)
    }
}

/// Open 3-sided chamfered outline pinned flush to the docked screen edge.
fn create_open_chamfer_outline_geo(
    factory: &ID2D1Factory,
    shell_rect: RectF,
    edge: DockEdge,
    base_cut: f32,
    outset: f32,
) -> Option<ID2D1PathGeometry> {
    let d = outset.max(0.0);
    let (l, t, r, b) = match edge {
        DockEdge::Right => (shell_rect.l - d, shell_rect.t - d, shell_rect.r, shell_rect.b + d),
        DockEdge::Left => (shell_rect.l, shell_rect.t - d, shell_rect.r + d, shell_rect.b + d),
        DockEdge::Top => (shell_rect.l - d, shell_rect.t, shell_rect.r + d, shell_rect.b + d),
        DockEdge::Bottom => (shell_rect.l - d, shell_rect.t - d, shell_rect.r + d, shell_rect.b),
    };
    let w = r - l;
    let h = b - t;
    if w <= 0.1 || h <= 0.1 {
        return None;
    }
    let c = outer_chamfer_offset(base_cut, d)
        .min(w * 0.48)
        .min(h * 0.48)
        .max(0.0);
    let pts: [D2D_POINT_2F; 5] = match edge {
        DockEdge::Right => [
            D2D_POINT_2F { x: r, y: t },
            D2D_POINT_2F { x: l + c, y: t },
            D2D_POINT_2F { x: l, y: t + c },
            D2D_POINT_2F { x: l, y: b },
            D2D_POINT_2F { x: r, y: b },
        ],
        DockEdge::Left => [
            D2D_POINT_2F { x: l, y: t },
            D2D_POINT_2F { x: r - c, y: t },
            D2D_POINT_2F { x: r, y: t + c },
            D2D_POINT_2F { x: r, y: b },
            D2D_POINT_2F { x: l, y: b },
        ],
        DockEdge::Top => [
            D2D_POINT_2F { x: l, y: t },
            D2D_POINT_2F { x: l, y: b - c },
            D2D_POINT_2F { x: l + c, y: b },
            D2D_POINT_2F { x: r, y: b },
            D2D_POINT_2F { x: r, y: t },
        ],
        DockEdge::Bottom => [
            D2D_POINT_2F { x: l, y: b },
            D2D_POINT_2F { x: l, y: t + c },
            D2D_POINT_2F { x: l + c, y: t },
            D2D_POINT_2F { x: r, y: t },
            D2D_POINT_2F { x: r, y: b },
        ],
    };
    unsafe {
        let geo = factory.CreatePathGeometry().ok()?;
        let sink = geo.Open().ok()?;
        sink.BeginFigure(pts[0], D2D1_FIGURE_BEGIN_HOLLOW);
        sink.AddLines(&pts[1..]);
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        let _ = sink.Close();
        Some(geo)
    }
}

/// Push a geometry-masked layer safely, immediately dropping the `ManuallyDrop` COM ref.
pub(crate) unsafe fn push_geo_layer(
    rt: &ID2D1DCRenderTarget,
    layer: &ID2D1Layer,
    bounds: RectF,
    geo: &ID2D1PathGeometry,
    opacity: f32,
) {
    let mut params = D2D1_LAYER_PARAMETERS {
        contentBounds: bounds.to_d2d(),
        geometricMask: ManuallyDrop::new(Some(geo.clone().into())),
        maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        maskTransform: Matrix3x2::identity(),
        opacity: opacity.clamp(0.0, 1.0),
        opacityBrush: ManuallyDrop::new(None),
        layerOptions: D2D1_LAYER_OPTIONS_NONE,
    };
    rt.PushLayer(&params, layer);
    ManuallyDrop::drop(&mut params.geometricMask);
    ManuallyDrop::drop(&mut params.opacityBrush);
}

pub(crate) fn shell_chamfer_corner(edge: DockEdge) -> ChamferCorner {
    match edge {
        DockEdge::Right | DockEdge::Bottom => ChamferCorner::TopLeft,
        DockEdge::Left => ChamferCorner::TopRight,
        DockEdge::Top => ChamferCorner::BottomLeft,
    }
}

pub(crate) fn draw_grid_bg(rt: &ID2D1DCRenderTarget, brush: &ID2D1SolidColorBrush, rect: RectF, step: f32) {
    unsafe {
        brush.SetColor(&color_hex(COL_INK, 0.068));
        let mut x = rect.l + step;
        while x < rect.r {
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: x,
                    top: rect.t,
                    right: x + 1.0,
                    bottom: rect.b,
                },
                brush,
            );
            x += step;
        }
        let mut y = rect.t + step;
        while y < rect.b {
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: rect.l,
                    top: y,
                    right: rect.r,
                    bottom: y + 1.0,
                },
                brush,
            );
            y += step;
        }
    }
}

pub(crate) fn draw_dashed_hline(
    rt: &ID2D1DCRenderTarget,
    brush: &ID2D1SolidColorBrush,
    l: f32,
    r: f32,
    y: f32,
    dash: f32,
    gap: f32,
) {
    unsafe {
        let mut x = l;
        while x < r {
            let x2 = (x + dash).min(r);
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x2,
                    bottom: y + 1.0,
                },
                brush,
            );
            x += dash + gap;
        }
    }
}

fn draw_dashed_rect(
    rt: &ID2D1DCRenderTarget,
    brush: &ID2D1SolidColorBrush,
    rect: RectF,
    dash: f32,
    gap: f32,
) {
    draw_dashed_hline(rt, brush, rect.l, rect.r, rect.t, dash, gap);
    draw_dashed_hline(rt, brush, rect.l, rect.r, rect.b - 1.0, dash, gap);
    unsafe {
        let mut y = rect.t;
        while y < rect.b {
            let y2 = (y + dash).min(rect.b);
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: rect.l,
                    top: y,
                    right: rect.l + 1.0,
                    bottom: y2,
                },
                brush,
            );
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: rect.r - 1.0,
                    top: y,
                    right: rect.r,
                    bottom: y2,
                },
                brush,
            );
            y += dash + gap;
        }
    }
}

/// Crisp 4px/4px diagonal hazard stripes with optional scroll offset (DIP).
/// Single batched PathGeometry + axis-aligned clip (zero software ID2D1Layer).
pub(crate) fn draw_hazard_stripes_scrolled(
    factory: &ID2D1Factory,
    rt: &ID2D1DCRenderTarget,
    brush: &ID2D1SolidColorBrush,
    bounds: RectF,
    tone: ShellTone,
    mirrored_left: bool,
    scroll_offset_dip: f32,
) {
    let (stripe_fg, stripe_bg) = match tone {
        ShellTone::Caution => (COL_YELLOW, COL_INK),
        ShellTone::Unread => (COL_BLUE, 0x1B2229),
        ShellTone::Standby => (0x8B9398, 0x242A30),
    };
    unsafe {
        rt.PushAxisAlignedClip(&bounds.to_d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);

        brush.SetColor(&color_hex(stripe_bg, 1.0));
        rt.FillRectangle(&bounds.to_d2d(), brush);

        if let Ok(geo) = factory.CreatePathGeometry() {
            if let Ok(sink) = geo.Open() {
                let diag_span = bounds.w() + bounds.h();
                let stripe_w = 4.0 * std::f32::consts::SQRT_2; // 4px perpendicular stripe width
                let period = stripe_w * 2.0; // 4px fg + 4px bg = 8px perpendicular period
                let phase = scroll_offset_dip.rem_euclid(period);
                let mut s = -bounds.h() - period * 2.0 + phase;
                while s < diag_span + period {
                    if mirrored_left {
                        sink.BeginFigure(
                            D2D_POINT_2F { x: bounds.l + s, y: bounds.t },
                            D2D1_FIGURE_BEGIN_FILLED,
                        );
                        sink.AddLines(&[
                            D2D_POINT_2F { x: bounds.l + s + stripe_w, y: bounds.t },
                            D2D_POINT_2F { x: bounds.l + s + stripe_w + bounds.h(), y: bounds.b },
                            D2D_POINT_2F { x: bounds.l + s + bounds.h(), y: bounds.b },
                        ]);
                    } else {
                        sink.BeginFigure(
                            D2D_POINT_2F { x: bounds.l + s, y: bounds.t },
                            D2D1_FIGURE_BEGIN_FILLED,
                        );
                        sink.AddLines(&[
                            D2D_POINT_2F { x: bounds.l + s + stripe_w, y: bounds.t },
                            D2D_POINT_2F { x: bounds.l + s + stripe_w - bounds.h(), y: bounds.b },
                            D2D_POINT_2F { x: bounds.l + s - bounds.h(), y: bounds.b },
                        ]);
                    }
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    s += period;
                }
                let _ = sink.Close();
                brush.SetColor(&color_hex(stripe_fg, 1.0));
                rt.FillGeometry(&geo, brush, None);
            }
        }

        rt.PopAxisAlignedClip();
    }
}

/// Static crisp 4px/4px diagonal hazard stripes (no hover scroll/skew).
fn draw_hazard_stripes(
    factory: &ID2D1Factory,
    rt: &ID2D1DCRenderTarget,
    brush: &ID2D1SolidColorBrush,
    bounds: RectF,
    tone: ShellTone,
    mirrored_left: bool,
) {
    draw_hazard_stripes_scrolled(factory, rt, brush, bounds, tone, mirrored_left, 0.0);
}

#[derive(Clone)]
pub(crate) struct StandbyOwnedFormats {
    pub(crate) v_count: IDWriteTextFormat,
    pub(crate) h_count: IDWriteTextFormat,
    pub(crate) code: IDWriteTextFormat,
    pub(crate) kicker: IDWriteTextFormat,
    pub(crate) chevron: IDWriteTextFormat,
    pub(crate) chevron_sm: IDWriteTextFormat,
}

pub(crate) struct StandbyTextFormats<'a> {
    pub(crate) v_count: &'a IDWriteTextFormat,
    pub(crate) h_count: &'a IDWriteTextFormat,
    pub(crate) code: &'a IDWriteTextFormat,
    pub(crate) kicker: &'a IDWriteTextFormat,
    pub(crate) chevron: &'a IDWriteTextFormat,
    pub(crate) chevron_sm: &'a IDWriteTextFormat,
}

impl StandbyOwnedFormats {
    pub(crate) fn as_refs(&self) -> StandbyTextFormats<'_> {
        StandbyTextFormats {
            v_count: &self.v_count,
            h_count: &self.h_count,
            code: &self.code,
            kicker: &self.kicker,
            chevron: &self.chevron,
            chevron_sm: &self.chevron_sm,
        }
    }
}

pub(crate) fn standby_caution_label(items: &[NotifItem]) -> &'static str {
    let has_appr = items
        .iter()
        .any(|i| !i.read && i.kind == NotifKind::Approval);
    let has_q = items
        .iter()
        .any(|i| !i.read && i.kind == NotifKind::Question);
    match (has_appr, has_q) {
        (true, false) => "CAUTION // 待审批",
        (false, true) => "CAUTION // 待回答",
        _ => "CAUTION // 待处理",
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_standby_content(
    factory: &ID2D1Factory,
    rt: &ID2D1DCRenderTarget,
    brush: &ID2D1SolidColorBrush,
    fmts: &StandbyTextFormats<'_>,
    rect: RectF,
    edge: DockEdge,
    unread: usize,
    tone: ShellTone,
    caution_label: &str,
    rail_thick: f32,
    chev_shift: f32,
    sheen_p: Option<f32>,
) {
    unsafe {
        let bg = if tone == ShellTone::Caution {
            COL_PAPER_CAUTION
        } else {
            COL_PAPER
        };
        brush.SetColor(&color_hex(bg, 1.0));
        rt.FillRectangle(&rect.to_d2d(), brush);

        let count_str = format!("{:02}", unread.min(99));
        let count_rgb = if tone == ShellTone::Standby {
            0xD9DFE4
        } else {
            tone.signal_rgb()
        };

        if edge.is_horizontal() {
            // Horizontal standby (184x26)
            let rail = if edge == DockEdge::Top {
                RectF::new(rect.l, rect.b - rail_thick, rect.r, rect.b)
            } else {
                RectF::new(rect.l, rect.t, rect.r, rect.t + rail_thick)
            };
            brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
            rt.FillRectangle(&rail.to_d2d(), brush);

            let bay_rect = RectF::new(rect.r - 62.0, rect.t, rect.r, rect.b);
            let bay_pts = [
                D2D_POINT_2F { x: bay_rect.l + 9.0, y: bay_rect.t },
                D2D_POINT_2F { x: bay_rect.r, y: bay_rect.t },
                D2D_POINT_2F { x: bay_rect.r, y: bay_rect.b },
                D2D_POINT_2F { x: bay_rect.l, y: bay_rect.b },
            ];
            if let Some(bg_geo) = create_polygon_geo(factory, &bay_pts) {
                brush.SetColor(&color_hex(COL_GRAPHITE, 1.0));
                rt.FillGeometry(&bg_geo, brush, None);
                if let Some(sp) = sheen_p {
                    if let Ok(layer) = rt.CreateLayer(None) {
                        push_geo_layer(rt, &layer, bay_rect, &bg_geo, 1.0);
                        draw_sheen_105(rt, bay_rect, sp, 0.28);
                        rt.PopLayer();
                    }
                }
            }

            // 10px static hazard strip on right edge
            let hz_rect = RectF::new(rect.r - 10.0, rect.t, rect.r, rect.b);
            draw_hazard_stripes(factory, rt, brush, hz_rect, tone, false);

            // Count + chevron inside dark bay
            let cw: Vec<u16> = count_str.encode_utf16().collect();
            brush.SetColor(&color_hex(count_rgb, 1.0));
            rt.DrawText(
                &cw,
                fmts.h_count,
                &D2D_RECT_F {
                    left: bay_rect.l + 9.0,
                    top: bay_rect.t,
                    right: bay_rect.r - 24.0,
                    bottom: bay_rect.b,
                },
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
            let dy = if edge == DockEdge::Top {
                chev_shift * 1.0
            } else {
                -chev_shift * 1.0
            };
            let ch_w: Vec<u16> = edge.open_chevron().encode_utf16().collect();
            brush.SetColor(&color_hex(COL_PAPER, 1.0));
            rt.DrawText(
                &ch_w,
                fmts.chevron_sm,
                &D2D_RECT_F {
                    left: bay_rect.r - 24.0,
                    top: bay_rect.t + dy,
                    right: bay_rect.r - 11.0,
                    bottom: bay_rect.b + dy,
                },
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );

            // Left label area
            let main_t = if edge == DockEdge::Bottom {
                rect.t + 3.0
            } else {
                rect.t
            };
            let main_b = if edge == DockEdge::Top {
                rect.b - 3.0
            } else {
                rect.b
            };
            let dot_y = (main_t + main_b) * 0.5 - 3.0;
            brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: rect.l + 9.0,
                    top: dot_y,
                    right: rect.l + 15.0,
                    bottom: dot_y + 6.0,
                },
                brush,
            );
            let label = match tone {
                ShellTone::Caution => caution_label,
                ShellTone::Unread => "UNREAD // 新完成",
                ShellTone::Standby => "STANDBY // 待机",
            };
            let lw: Vec<u16> = label.encode_utf16().collect();
            brush.SetColor(&color_hex(tone.signal_text_rgb(), 1.0));
            rt.DrawText(
                &lw,
                fmts.kicker,
                &D2D_RECT_F {
                    left: rect.l + 20.0,
                    top: main_t,
                    right: bay_rect.l - 2.0,
                    bottom: main_b,
                },
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        } else {
            // Vertical standby (30x118)
            let is_left = edge == DockEdge::Left;
            let rail = if is_left {
                RectF::new(rect.r - rail_thick, rect.t, rect.r, rect.b)
            } else {
                RectF::new(rect.l, rect.t, rect.l + rail_thick, rect.b)
            };
            brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
            rt.FillRectangle(&rail.to_d2d(), brush);

            // 14px hazard header
            let hz_rect = RectF::new(rect.l, rect.t, rect.r, rect.t + 14.0);
            draw_hazard_stripes(factory, rt, brush, hz_rect, tone, is_left);

            // 46px beveled dark count bay
            let bay_rect = RectF::new(rect.l, rect.t + 14.0, rect.r, rect.t + 60.0);
            let bay_pts = [
                D2D_POINT_2F { x: bay_rect.l, y: bay_rect.t },
                D2D_POINT_2F { x: bay_rect.r, y: bay_rect.t },
                D2D_POINT_2F { x: bay_rect.r, y: bay_rect.b - 7.0 },
                D2D_POINT_2F { x: bay_rect.l, y: bay_rect.b },
            ];
            if let Some(bg_geo) = create_polygon_geo(factory, &bay_pts) {
                brush.SetColor(&color_hex(COL_GRAPHITE, 1.0));
                rt.FillGeometry(&bg_geo, brush, None);
                if let Some(sp) = sheen_p {
                    if let Ok(layer) = rt.CreateLayer(None) {
                        push_geo_layer(rt, &layer, bay_rect, &bg_geo, 1.0);
                        draw_sheen_105(rt, bay_rect, sp, 0.28);
                        rt.PopLayer();
                    }
                }
            }
            let dot_x = (rect.l + rect.r) * 0.5 - 3.0;
            brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: dot_x,
                    top: bay_rect.t + 10.0,
                    right: dot_x + 6.0,
                    bottom: bay_rect.t + 16.0,
                },
                brush,
            );
            let cw: Vec<u16> = count_str.encode_utf16().collect();
            brush.SetColor(&color_hex(count_rgb, 1.0));
            rt.DrawText(
                &cw,
                fmts.v_count,
                &D2D_RECT_F {
                    left: bay_rect.l,
                    top: bay_rect.t + 19.0,
                    right: bay_rect.r,
                    bottom: bay_rect.b - 5.0,
                },
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );

            // Bottom code + chevron
            let pad_l = if is_left { 0.0 } else { 3.0 };
            let pad_r = if is_left { 3.0 } else { 0.0 };
            let code_v = match tone {
                ShellTone::Caution => "CAU",
                ShellTone::Unread => "NEW",
                ShellTone::Standby => "RDY",
            };
            let cvw: Vec<u16> = code_v.encode_utf16().collect();
            brush.SetColor(&color_hex(tone.signal_text_rgb(), 1.0));
            rt.DrawText(
                &cvw,
                fmts.code,
                &D2D_RECT_F {
                    left: rect.l + pad_l,
                    top: bay_rect.b + 6.0,
                    right: rect.r - pad_r,
                    bottom: bay_rect.b + 22.0,
                },
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
            let dx = if is_left {
                chev_shift * 2.0
            } else {
                -chev_shift * 2.0
            };
            let chw: Vec<u16> = edge.open_chevron().encode_utf16().collect();
            brush.SetColor(&color_hex(COL_TEXT, 1.0));
            rt.DrawText(
                &chw,
                fmts.chevron,
                &D2D_RECT_F {
                    left: rect.l + pad_l + dx,
                    top: rect.b - 28.0,
                    right: rect.r - pad_r + dx,
                    bottom: rect.b - 6.0,
                },
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
}

/// 4-corner L-bracket reticles strictly inside `rect` (or scaled outward around center).
pub(crate) fn draw_reticles_4corner(
    rt: &ID2D1DCRenderTarget,
    brush: &ID2D1SolidColorBrush,
    rect: RectF,
    arm: f32,
    stroke: f32,
    scale: f32,
    opacity: f32,
    color_rgb: u32,
) {
    if opacity <= 0.01 {
        return;
    }
    let cx = (rect.l + rect.r) * 0.5;
    let cy = (rect.t + rect.b) * 0.5;
    let hw = rect.w() * 0.5 * scale;
    let hh = rect.h() * 0.5 * scale;
    let l = cx - hw;
    let t = cy - hh;
    let r = cx + hw;
    let b = cy + hh;
    unsafe {
        brush.SetColor(&color_hex(color_rgb, opacity));
        // Top-left
        rt.FillRectangle(&D2D_RECT_F { left: l, top: t, right: l + arm, bottom: t + stroke }, brush);
        rt.FillRectangle(&D2D_RECT_F { left: l, top: t, right: l + stroke, bottom: t + arm }, brush);
        // Top-right
        rt.FillRectangle(&D2D_RECT_F { left: r - arm, top: t, right: r, bottom: t + stroke }, brush);
        rt.FillRectangle(&D2D_RECT_F { left: r - stroke, top: t, right: r, bottom: t + arm }, brush);
        // Bottom-left
        rt.FillRectangle(&D2D_RECT_F { left: l, top: b - stroke, right: l + arm, bottom: b }, brush);
        rt.FillRectangle(&D2D_RECT_F { left: l, top: b - arm, right: l + stroke, bottom: b }, brush);
        // Bottom-right
        rt.FillRectangle(&D2D_RECT_F { left: r - arm, top: b - stroke, right: r, bottom: b }, brush);
        rt.FillRectangle(&D2D_RECT_F { left: r - stroke, top: b - arm, right: r, bottom: b }, brush);
    }
}

/// 105° angled white sheen sweep across `rect` (`progress` in 0.0..=1.0).
pub(crate) fn draw_sheen_105(
    rt: &ID2D1DCRenderTarget,
    rect: RectF,
    progress: f32,
    peak_alpha: f32,
) {
    if progress <= 0.0 || progress >= 1.0 || rect.w() <= 1.0 || rect.h() <= 1.0 {
        return;
    }
    let band_w = rect.w() * 0.42;
    let x_center = lerp(rect.r + band_w * 0.5, rect.l - band_w * 0.5, progress);
    let skew = rect.h() * 0.268; // tan(15°) ≈ 105° from horizontal
    let stops = [
        D2D1_GRADIENT_STOP {
            position: 0.0,
            color: color_hex(0xFFFFFF, 0.0),
        },
        D2D1_GRADIENT_STOP {
            position: 0.5,
            color: color_hex(0xFFFFFF, peak_alpha),
        },
        D2D1_GRADIENT_STOP {
            position: 1.0,
            color: color_hex(0xFFFFFF, 0.0),
        },
    ];
    unsafe {
        let Ok(sc) = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
        else {
            return;
        };
        let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: D2D_POINT_2F {
                x: x_center - band_w * 0.5 + skew * 0.5,
                y: rect.t,
            },
            endPoint: D2D_POINT_2F {
                x: x_center + band_w * 0.5 - skew * 0.5,
                y: rect.b,
            },
        };
        if let Ok(lg) = rt.CreateLinearGradientBrush(&props, None, &sc) {
            rt.PushAxisAlignedClip(&rect.to_d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            rt.FillRectangle(&rect.to_d2d(), &lg);
            rt.PopAxisAlignedClip();
        }
    }
}

fn draw_jump_ribbon(
    factory: &ID2D1Factory,
    rt: &ID2D1DCRenderTarget,
    brush: &ID2D1SolidColorBrush,
    fmt: &IDWriteTextFormat,
    area: RectF,
    progress: f32,
    mirrored_left: bool,
    text: &str,
    text_rgb: u32,
) {
    if progress <= 0.01 {
        return;
    }
    let e = EASE_OP.eval(progress.clamp(0.0, 1.0));
    let target_w = (area.w() * 0.88).min(216.0);
    let cur_w = target_w * e;
    let slant = (14.0 * e).min(cur_w);
    let pts = if mirrored_left {
        [
            D2D_POINT_2F {
                x: area.r - cur_w + slant,
                y: area.t,
            },
            D2D_POINT_2F {
                x: area.r,
                y: area.t,
            },
            D2D_POINT_2F {
                x: area.r,
                y: area.b,
            },
            D2D_POINT_2F {
                x: area.r - cur_w,
                y: area.b,
            },
        ]
    } else {
        [
            D2D_POINT_2F {
                x: area.l,
                y: area.t,
            },
            D2D_POINT_2F {
                x: area.l + cur_w,
                y: area.t,
            },
            D2D_POINT_2F {
                x: area.l + cur_w - slant,
                y: area.b,
            },
            D2D_POINT_2F {
                x: area.l,
                y: area.b,
            },
        ]
    };
    unsafe {
        if let Some(poly) = create_polygon_geo(factory, &pts) {
            brush.SetColor(&color_hex(COL_INK, 1.0));
            rt.FillGeometry(&poly, brush, None);
            if let Ok(layer) = rt.CreateLayer(None) {
                push_geo_layer(rt, &layer, area, &poly, 1.0);
                let text_rect = if mirrored_left {
                    RectF::new(area.r - target_w + 18.0, area.t, area.r - 10.0, area.b)
                } else {
                    RectF::new(area.l + 10.0, area.t, area.l + target_w - 18.0, area.b)
                };
                let tw: Vec<u16> = text.encode_utf16().collect();
                brush.SetColor(&color_hex(text_rgb, 1.0));
                rt.DrawText(
                    &tw,
                    fmt,
                    &text_rect.to_d2d(),
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
                rt.PopLayer();
            }
        }
    }
}

fn draw_shutter_blade(
    rt: &ID2D1DCRenderTarget,
    brush: &ID2D1SolidColorBrush,
    stage: RectF,
    sweep: &ShutterSweep,
    now: Instant,
) {
    let Some((cx, cy, rot_deg, bw, opacity)) = sweep.sample(now) else {
        return;
    };
    if opacity <= 0.01 {
        return;
    }
    let (stroke_rgb, keyline_rgb, keyline_a, tint_rgb, tint_a) = sweep.tone.shutter_palette();
    let blade_h = 680.0;
    let half_w = bw * 0.5;
    let half_h = blade_h * 0.5;
    let edge_w = if sweep.is_close { 2.0 } else { 3.0 };

    unsafe {
        let mut prev_tx = Matrix3x2::identity();
        rt.GetTransform(&mut prev_tx);
        let rot = Matrix3x2::rotation(rot_deg, stage.l + cx, stage.t + cy);
        rt.SetTransform(&(rot * prev_tx));

        let l = stage.l + cx - half_w;
        let r = stage.l + cx + half_w;
        let t = stage.t + cy - half_h;
        let b = stage.t + cy + half_h;

        // Translucent white fill blade
        brush.SetColor(&color_hex(0xFFFFFF, 0.93 * opacity));
        rt.FillRectangle(&D2D_RECT_F { left: l, top: t, right: r, bottom: b }, brush);

        // Subtle inner semantic tint along edges
        brush.SetColor(&color_hex(tint_rgb, tint_a * opacity));
        rt.FillRectangle(&D2D_RECT_F { left: l + edge_w, top: t, right: l + edge_w + 10.0, bottom: b }, brush);
        rt.FillRectangle(&D2D_RECT_F { left: r - edge_w - 10.0, top: t, right: r - edge_w, bottom: b }, brush);

        // Solid semantic double-sided border strokes
        brush.SetColor(&color_hex(stroke_rgb, opacity));
        rt.FillRectangle(&D2D_RECT_F { left: l, top: t, right: l + edge_w, bottom: b }, brush);
        rt.FillRectangle(&D2D_RECT_F { left: r - edge_w, top: t, right: r, bottom: b }, brush);

        // Outer 1px crisp keylines
        brush.SetColor(&color_hex(keyline_rgb, keyline_a * opacity));
        rt.FillRectangle(&D2D_RECT_F { left: l - 1.0, top: t, right: l, bottom: b }, brush);
        rt.FillRectangle(&D2D_RECT_F { left: r, top: t, right: r + 1.0, bottom: b }, brush);

        rt.SetTransform(&prev_tx);
    }
}

fn anim_progress(start: Option<Instant>, delay_ms: f32, dur_ms: f32, now: Instant) -> Option<f32> {
    let s = start?;
    let elapsed = now.saturating_duration_since(s).as_secs_f32() * 1000.0;
    if elapsed < delay_ms {
        return Some(0.0);
    }
    let t = (elapsed - delay_ms) / dur_ms.max(1.0);
    if t >= 1.0 {
        None
    } else {
        Some(t)
    }
}

pub(crate) fn clip_rect_for_wipe(rect: RectF, edge: DockEdge, progress: f32) -> RectF {
    let e = EASE_OP.eval(progress.clamp(0.0, 1.0));
    match edge {
        DockEdge::Right => RectF::new(rect.r - rect.w() * e, rect.t, rect.r, rect.b),
        DockEdge::Left => RectF::new(rect.l, rect.t, rect.l + rect.w() * e, rect.b),
        DockEdge::Top => RectF::new(rect.l, rect.t, rect.r, rect.t + rect.h() * e),
        DockEdge::Bottom => RectF::new(rect.l, rect.b - rect.h() * e, rect.r, rect.b),
    }
}

fn clip_rect_for_retract(rect: RectF, edge: DockEdge, progress: f32) -> RectF {
    let rem = (1.0 - EASE_STANDARD.eval(progress.clamp(0.0, 1.0))).max(0.0);
    match edge {
        DockEdge::Right => RectF::new(rect.r - rect.w() * rem, rect.t, rect.r, rect.b),
        DockEdge::Left => RectF::new(rect.l, rect.t, rect.l + rect.w() * rem, rect.b),
        DockEdge::Top => RectF::new(rect.l, rect.t, rect.r, rect.t + rect.h() * rem),
        DockEdge::Bottom => RectF::new(rect.l, rect.b - rect.h() * rem, rect.r, rect.b),
    }
}

fn compute_scrollbar_thumb(
    list_top: f32,
    list_h: f32,
    content_h: f32,
    scroll_y: f32,
    max_scroll_y: f32,
    bottom_anchored: bool,
) -> Option<(f32, f32)> {
    if !list_h.is_finite()
        || !content_h.is_finite()
        || !max_scroll_y.is_finite()
        || !scroll_y.is_finite()
        || max_scroll_y <= 1.0
        || content_h <= 0.0
        || list_h <= 12.0
    {
        return None;
    }
    let track_h = (list_h - 8.0).max(4.0);
    let min_thumb = 24.0_f32.min(track_h);
    let thumb_h = (track_h * (list_h / content_h)).clamp(min_thumb, track_h);
    let raw_ratio = (scroll_y / max_scroll_y).clamp(0.0, 1.0);
    let ratio = if bottom_anchored {
        1.0 - raw_ratio
    } else {
        raw_ratio
    };
    let thumb_top = list_top + 4.0 + ratio * (track_h - thumb_h);
    Some((thumb_top, thumb_h))
}

fn single_unread_item(items: &[NotifItem]) -> Option<&NotifItem> {
    let mut found: Option<&NotifItem> = None;
    for item in items {
        if !item.read {
            if found.is_some() {
                return None;
            }
            found = Some(item);
        }
    }
    found
}

fn compute_aligned_peek_offset_dip(
    edge: DockEdge,
    work_h_dip: f32,
    base_offset_dip: f32,
    peek_h_dip: f32,
    body_top_rel_dip: f32,
    body_bot_rel_dip: f32,
    click_y_dip: f32,
) -> Option<f32> {
    if edge.is_horizontal() {
        return None;
    }
    let max_top = (work_h_dip - peek_h_dip).max(0.0);
    let default_top = base_offset_dip.clamp(0.0, max_top);
    let margin = ((body_bot_rel_dip - body_top_rel_dip) * 0.2).clamp(4.0, 10.0);
    let rel_click = click_y_dip - default_top;
    if rel_click >= body_top_rel_dip + margin && rel_click <= body_bot_rel_dip - margin {
        return None;
    }
    let body_center_rel = 0.5 * (body_top_rel_dip + body_bot_rel_dip);
    let target = (click_y_dip - body_center_rel).clamp(0.0, max_top);
    if (target - default_top).abs() < 1.0 {
        None
    } else {
        Some(target)
    }
}

#[derive(Debug, Clone, Copy)]
struct PeekDblClickGuard {
    opened_at: Instant,
    origin_screen: POINT,
    window_ms: u32,
}

fn point_within_dip(a: POINT, b: POINT, max_dip: f32, eff_dpi: f32) -> bool {
    let scale = (eff_dpi / 96.0).max(1.0);
    let dx = (a.x - b.x) as f32 / scale;
    let dy = (a.y - b.y) as f32 / scale;
    (dx * dx + dy * dy).sqrt() <= max_dip
}

fn peek_dblclick_guard_active(
    guard: Option<PeekDblClickGuard>,
    now: Instant,
    cursor_screen: POINT,
    eff_dpi: f32,
) -> bool {
    let Some(g) = guard else {
        return false;
    };
    let elapsed_ms = now.saturating_duration_since(g.opened_at).as_secs_f32() * 1000.0;
    if elapsed_ms > g.window_ms as f32 {
        return false;
    }
    point_within_dip(cursor_screen, g.origin_screen, 6.0, eff_dpi)
}

fn query_double_click_window_ms() -> u32 {
    let raw = unsafe { GetDoubleClickTime() };
    if raw == 0 {
        500
    } else {
        raw.clamp(300, 800)
    }
}

fn click_targets_match(pressed: HitTarget, released: HitTarget) -> bool {
    if pressed == HitTarget::None || released == HitTarget::None {
        return false;
    }
    if pressed == released {
        return true;
    }
    matches!(
        (pressed, released),
        (HitTarget::Silent, HitTarget::Standby) | (HitTarget::Standby, HitTarget::Silent)
    )
}

fn compute_peek_action_rects(act_rect: RectF, is_left: bool) -> (RectF, RectF, f32) {
    let top = act_rect.t + 1.0;
    let bot = act_rect.b;
    let mid_x = ((act_rect.l + act_rect.r) * 0.5).round();
    let left_half = RectF::new(act_rect.l, top, mid_x, bot);
    let right_half = RectF::new(mid_x, top, act_rect.r, bot);
    if is_left {
        (right_half, left_half, mid_x)
    } else {
        (left_half, right_half, mid_x)
    }
}

fn format_card_foot_conv_label(conversation_id: Option<&str>) -> String {
    let Some(raw) = conversation_id.map(str::trim).filter(|s| !s.is_empty()) else {
        return "/c/--".to_string();
    };
    if raw.chars().count() <= 12 {
        return format!("/c/{raw}");
    }
    if let Some(seg) = raw.split('-').next() {
        if !seg.is_empty() && seg.chars().count() <= 12 {
            return format!("/c/{seg}");
        }
    }
    let end = raw
        .char_indices()
        .nth(8)
        .map(|(i, _)| i)
        .unwrap_or(raw.len());
    format!("/c/{}", &raw[..end])
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_dark_wipe_rect_button(
    rt: &ID2D1DCRenderTarget,
    brush: &ID2D1SolidColorBrush,
    fmt: &IDWriteTextFormat,
    rect: RectF,
    label: &str,
    hov_e: f32,
    rest_fg_rgb: u32,
    hover_fg_rgb: u32,
    wipe_bg_rgb: u32,
    opacity: f32,
) {
    let lw: Vec<u16> = label.encode_utf16().collect();
    let t = hov_e.clamp(0.0, 1.0);
    let d2d_rect = rect.to_d2d();
    if t <= 0.005 {
        brush.SetColor(&color_hex(rest_fg_rgb, opacity));
        rt.DrawText(
            &lw,
            fmt,
            &d2d_rect,
            brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
            DWRITE_MEASURING_MODE_NATURAL,
        );
    } else if t >= 0.995 {
        brush.SetColor(&color_hex(wipe_bg_rgb, opacity));
        rt.FillRectangle(&d2d_rect, brush);
        brush.SetColor(&color_hex(hover_fg_rgb, opacity));
        rt.DrawText(
            &lw,
            fmt,
            &d2d_rect,
            brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
            DWRITE_MEASURING_MODE_NATURAL,
        );
    } else {
        brush.SetColor(&color_hex(rest_fg_rgb, opacity));
        rt.DrawText(
            &lw,
            fmt,
            &d2d_rect,
            brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
            DWRITE_MEASURING_MODE_NATURAL,
        );
        let wipe_r = RectF::new(rect.l, rect.t, rect.l + rect.w() * t, rect.b);
        rt.PushAxisAlignedClip(&wipe_r.to_d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        brush.SetColor(&color_hex(wipe_bg_rgb, opacity));
        rt.FillRectangle(&d2d_rect, brush);
        brush.SetColor(&color_hex(hover_fg_rgb, opacity));
        rt.DrawText(
            &lw,
            fmt,
            &d2d_rect,
            brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
            DWRITE_MEASURING_MODE_NATURAL,
        );
        rt.PopAxisAlignedClip();
    }
}

impl AppState {
    fn new(
        hwnd: HWND,
        config: AppConfig,
        shared: Arc<Mutex<SharedState>>,
        stop_flag: Arc<AtomicBool>,
        tray_icon_caution: Option<HICON>,
        tray_icon_unread: Option<HICON>,
        tray_icon_standby: Option<HICON>,
        app_icon: Option<HICON>,
    ) -> Self {
        let d2d_factory: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }
                .expect("create d2d factory");
        let dwrite_factory: IDWriteFactory =
            unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
                .expect("create dwrite factory");

        let dc_props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            ..Default::default()
        };
        let dc_rt = unsafe { d2d_factory.CreateDCRenderTarget(&dc_props) }
            .expect("create dc render target");
        let (solid_brush, shell_layer, aux_layer) = unsafe {
            // CRITICAL: Grayscale antialiasing preserves premultiplied per-pixel alpha!
            dc_rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let b = dc_rt
                .CreateSolidColorBrush(&color_hex(COL_INK, 1.0), None)
                .expect("create solid brush");
            let l1 = dc_rt.CreateLayer(None).expect("create shell layer");
            let l2 = dc_rt.CreateLayer(None).expect("create aux layer");
            (b, l1, l2)
        };

        let yahei = w!("Microsoft YaHei UI");
        let consolas = w!("Consolas");
        let cmd_font = pick_command_font_family(&dwrite_factory);

        let fmt_command_title = make_text_format(
            &dwrite_factory,
            cmd_font,
            15.0,
            DWRITE_FONT_WEIGHT_BLACK,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            true,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_mono_kicker = make_text_format(
            &dwrite_factory,
            consolas,
            9.5,
            DWRITE_FONT_WEIGHT_EXTRA_BOLD,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            true,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_mono_kicker_r = make_text_format(
            &dwrite_factory,
            consolas,
            9.5,
            DWRITE_FONT_WEIGHT_EXTRA_BOLD,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            true,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_mono_kicker_c = make_text_format(
            &dwrite_factory,
            consolas,
            9.5,
            DWRITE_FONT_WEIGHT_EXTRA_BOLD,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_bay_num = make_text_format(
            &dwrite_factory,
            consolas,
            21.0,
            DWRITE_FONT_WEIGHT_EXTRA_BOLD,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_bay_label = make_text_format(
            &dwrite_factory,
            consolas,
            9.5,
            DWRITE_FONT_WEIGHT_EXTRA_BOLD,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_standby_v_count = make_text_format(
            &dwrite_factory,
            consolas,
            14.0,
            DWRITE_FONT_WEIGHT_EXTRA_BOLD,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_standby_h_count = make_text_format(
            &dwrite_factory,
            consolas,
            12.0,
            DWRITE_FONT_WEIGHT_EXTRA_BOLD,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_standby_code = make_text_format(
            &dwrite_factory,
            consolas,
            9.5,
            DWRITE_FONT_WEIGHT_EXTRA_BOLD,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_chevron = make_text_format(
            &dwrite_factory,
            consolas,
            14.0,
            DWRITE_FONT_WEIGHT_EXTRA_BOLD,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_chevron_sm = make_text_format(
            &dwrite_factory,
            consolas,
            12.0,
            DWRITE_FONT_WEIGHT_EXTRA_BOLD,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_btn = make_text_format(
            &dwrite_factory,
            yahei,
            10.0,
            DWRITE_FONT_WEIGHT_BOLD,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_mono_btn = make_text_format(
            &dwrite_factory,
            consolas,
            10.5,
            DWRITE_FONT_WEIGHT_BOLD,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_mono_code = make_text_format(
            &dwrite_factory,
            consolas,
            9.5,
            DWRITE_FONT_WEIGHT_EXTRA_BOLD,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            true,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_mono_code_r = make_text_format(
            &dwrite_factory,
            consolas,
            9.5,
            DWRITE_FONT_WEIGHT_EXTRA_BOLD,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            true,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_time = make_text_format(
            &dwrite_factory,
            consolas,
            9.5,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_time_l = make_text_format(
            &dwrite_factory,
            consolas,
            9.5,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_card_title = make_text_format(
            &dwrite_factory,
            yahei,
            12.5,
            DWRITE_FONT_WEIGHT_EXTRA_BOLD,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            true,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_card_body = make_text_format(
            &dwrite_factory,
            yahei,
            11.0,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            true,
            DWRITE_WORD_WRAPPING_WRAP,
        );
        let fmt_cmd_strip = make_text_format(
            &dwrite_factory,
            consolas,
            10.5,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            true,
            DWRITE_WORD_WRAPPING_EMERGENCY_BREAK,
        );
        let fmt_peek_title = make_text_format(
            &dwrite_factory,
            yahei,
            13.0,
            DWRITE_FONT_WEIGHT_EXTRA_BOLD,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            true,
            DWRITE_WORD_WRAPPING_WRAP,
        );
        let fmt_peek_body = make_text_format(
            &dwrite_factory,
            yahei,
            11.5,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            true,
            DWRITE_WORD_WRAPPING_WRAP,
        );
        let fmt_peek_timer = make_text_format(
            &dwrite_factory,
            consolas,
            10.0,
            DWRITE_FONT_WEIGHT_BOLD,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_close = make_text_format(
            &dwrite_factory,
            consolas,
            12.0,
            DWRITE_FONT_WEIGHT_BOLD,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_footer_l = make_text_format(
            &dwrite_factory,
            consolas,
            9.5,
            DWRITE_FONT_WEIGHT_BOLD,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_footer_r = make_text_format(
            &dwrite_factory,
            consolas,
            9.5,
            DWRITE_FONT_WEIGHT_BOLD,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_watermark = make_text_format(
            &dwrite_factory,
            consolas,
            46.0,
            DWRITE_FONT_WEIGHT_BLACK,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_empty_code = make_text_format(
            &dwrite_factory,
            consolas,
            10.0,
            DWRITE_FONT_WEIGHT_EXTRA_BOLD,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_empty_sub = make_text_format(
            &dwrite_factory,
            yahei,
            11.0,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
            DWRITE_WORD_WRAPPING_WRAP,
        );
        let fmt_ribbon = make_text_format(
            &dwrite_factory,
            consolas,
            9.5,
            DWRITE_FONT_WEIGHT_EXTRA_BOLD,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            true,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_ribbon_r = make_text_format(
            &dwrite_factory,
            consolas,
            9.5,
            DWRITE_FONT_WEIGHT_EXTRA_BOLD,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            true,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );
        let fmt_toast = make_text_format(
            &dwrite_factory,
            yahei,
            10.0,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            false,
            DWRITE_WORD_WRAPPING_NO_WRAP,
        );

        let mon = resolve_dock_monitor(
            config.dock_monitor,
            config.dock_monitor_device.as_deref(),
        );
        let eff_dpi = compute_effective_dpi_for_monitor(mon.work, mon.dpi);
        let standby_fmts = StandbyOwnedFormats {
            v_count: fmt_standby_v_count.clone(),
            h_count: fmt_standby_h_count.clone(),
            code: fmt_standby_code.clone(),
            kicker: fmt_mono_kicker.clone(),
            chevron: fmt_chevron.clone(),
            chevron_sm: fmt_chevron_sm.clone(),
        };
        let drag = DragController::new(&d2d_factory, &dwrite_factory, standby_fmts, config.drag_style);
        let dims = dims_for_edge(config.dock_edge);
        let items: Vec<NotifItem> = shared
            .lock()
            .ok()
            .map(|g| {
                g.history
                    .items
                    .iter()
                    .filter(|i| i.is_antigravity())
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let unread_count = items.iter().filter(|i| !i.read).count();
        let initial_view = if unread_count > 0 {
            ViewState::Standby
        } else {
            ViewState::Silent
        };
        let (init_w, init_h) = match initial_view {
            ViewState::Silent => (dims.silent_w, dims.silent_h),
            _ => (dims.standby_w, dims.standby_h),
        };
        let init_cut = outer_chamfer_for_state(initial_view);
        let init_sh = shadow_offset_for_state(initial_view);
        let now = Instant::now();
        let known_visible_keys: HashSet<String> = items.iter().map(|i| i.key.clone()).collect();
        let mut card_anims = HashMap::new();
        for item in &items {
            card_anims.insert(item.key.clone(), CardAnimState::new(item.read));
        }

        let (_, fx_side) = compute_docked_shell_rect(
            mon.work,
            eff_dpi,
            config.dock_edge,
            config.dock_offset_dip,
            init_w,
            init_h,
        );

        let mut this = Self {
            hwnd,
            eff_dpi,
            monitor_work: mon.work,
            current_monitor: mon,
            fx_side,
            reduced_motion: !system_animations_enabled(),
            config,
            drag,
            drag_settle_anim: None,
            suppress_next_rbutton_up: false,
            in_render: false,
            shared,
            cached_items: items.clone(),
            card_layout_cache: HashMap::new(),
            stop_flag,
            tray_icon_caution,
            tray_icon_unread,
            tray_icon_standby,
            tray_tone: tray_tone_for_items(&items),
            app_icon,
            d2d_factory,
            dwrite_factory,
            dc_rt,
            solid_brush,
            shell_layer,
            aux_layer,
            surface: LayeredSurface::new(),
            fmt_command_title,
            fmt_mono_kicker,
            fmt_mono_kicker_r,
            fmt_mono_kicker_c,
            fmt_bay_num,
            fmt_bay_label,
            fmt_standby_v_count,
            fmt_standby_h_count,
            fmt_standby_code,
            fmt_chevron,
            fmt_chevron_sm,
            fmt_btn,
            fmt_mono_btn,
            fmt_mono_code,
            fmt_mono_code_r,
            fmt_time,
            fmt_time_l,
            fmt_card_title,
            fmt_card_body,
            fmt_cmd_strip,
            fmt_peek_title,
            fmt_peek_body,
            fmt_peek_timer,
            fmt_close,
            fmt_footer_l,
            fmt_footer_r,
            fmt_watermark,
            fmt_empty_code,
            fmt_empty_sub,
            fmt_ribbon,
            fmt_ribbon_r,
            fmt_toast,
            view: initial_view,
            peek_item_key: items.iter().find(|i| !i.read).map(|i| i.key.clone()),
            peek_temp_offset_dip: None,
            peek_offset_anim: None,
            peek_dblclick_guard: None,
            peek_dblclick_armed_down: None,
            peek_remaining_ms: PEEK_DURATION_MS,
            peek_hover_hold: false,
            peek_locked_label: None,
            peek_ribbon: None,
            peek_body_retract_start: None,
            outline_pulse_start: None,
            outline_pulse_tone: None,
            peek_cached_height_dip: 118.0,
            known_visible_keys,
            shell_w_anim: FloatAnim::new(init_w, init_w, now, 0.0, 1.0, EASE_OP),
            shell_h_anim: FloatAnim::new(init_h, init_h, now, 0.0, 1.0, EASE_OP),
            cut_anim: FloatAnim::new(init_cut, init_cut, now, 0.0, 1.0, EASE_OP),
            sh_off_anim: FloatAnim::new(init_sh, init_sh, now, 0.0, 1.0, EASE_OP),
            shell_w_cur: init_w,
            shell_h_cur: init_h,
            last_expand_origin: None,
            shutter: None,
            signal_wipe_start: None,
            reticles: None,
            wake_start: None,
            retreat_view: None,
            retreat_start: None,
            standby_wake_start: None,
            standby_retract_start: None,
            pending_reveal: None,
            count_anim: None,
            last_displayed_count: unread_count,
            dwell_start: None,
            silent_grace_until: None,
            busy_lock: false,
            pending_actions: Vec::new(),
            last_frame_ts: now,
            anim_timer_active: false,
            pointer_inside_shell: false,
            hover_x: -100.0,
            hover_y: -100.0,
            last_hover_target: HitTarget::None,
            pressed_target: HitTarget::None,
            last_shell_win_off: (0, 0),
            last_win_rc: RECT::default(),
            last_shell_rc: RECT::default(),
            menu_open: false,
            last_blank_collapse_at: None,
            exp_header_hover_t: 0.0,
            exp_header_sheen: None,
            peek_body_hover_t: 0.0,
            peek_body_sheen: None,
            peek_close_hover_t: 0.0,
            peek_close_sheen: None,
            peek_read_hover_t: 0.0,
            peek_expand_hover_t: 0.0,
            standby_hover_t: 0.0,
            standby_sheen: None,
            silent_hover_t: 0.0,
            toolbar_hover_t: [0.0; 4],
            scroll_y: 0.0,
            scroll_target_y: 0.0,
            max_scroll_y: 0.0,
            toast_text: None,
            card_anims,
            list_is_jumping: false,
            peek_body_hit: RectF::new(0.0, 0.0, 0.0, 0.0),
            peek_close_hit: RectF::new(0.0, 0.0, 0.0, 0.0),
            peek_read_hit: RectF::new(0.0, 0.0, 0.0, 0.0),
            peek_expand_hit: RectF::new(0.0, 0.0, 0.0, 0.0),
            exp_header_hit: RectF::new(0.0, 0.0, 0.0, 0.0),
            toolbar_hits: Vec::new(),
            card_hits: Vec::new(),
        };
        this.peek_cached_height_dip = this.measure_peek_height(&items);
        this
    }

    fn reload_items_cache(&mut self) {
        let items: Vec<NotifItem> = self
            .shared
            .lock()
            .ok()
            .map(|guard| {
                guard
                    .history
                    .items
                    .iter()
                    .filter(|i| i.is_antigravity())
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let alive: HashSet<&str> = items.iter().map(|i| i.key.as_str()).collect();
        self.card_layout_cache
            .retain(|k, _| alive.contains(k.as_str()));
        self.cached_items = items;
    }

    fn reload_items_cache_and_take_silent_keys(&mut self) -> HashSet<String> {
        let (items, silent_keys): (Vec<NotifItem>, HashSet<String>) = self
            .shared
            .lock()
            .ok()
            .map(|mut guard| {
                let items = guard
                    .history
                    .items
                    .iter()
                    .filter(|i| i.is_antigravity())
                    .cloned()
                    .collect();
                let silent = std::mem::take(&mut guard.silent_keys);
                (items, silent)
            })
            .unwrap_or_default();
        let alive: HashSet<&str> = items.iter().map(|i| i.key.as_str()).collect();
        self.card_layout_cache
            .retain(|k, _| alive.contains(k.as_str()));
        self.cached_items = items;
        silent_keys
    }

    fn visible_items(&self) -> Vec<NotifItem> {
        self.cached_items.clone()
    }

    fn shell_tone(&self, items: &[NotifItem]) -> ShellTone {
        if self.view == ViewState::Peek {
            if let Some(pk) = self.peek_item_key.as_deref() {
                if let Some(item) = items.iter().find(|i| i.key == pk) {
                    return if item.kind.is_action_required() {
                        ShellTone::Caution
                    } else {
                        ShellTone::Unread
                    };
                }
            }
        }
        let has_unread = items.iter().any(|i| !i.read);
        if !has_unread {
            return ShellTone::Standby;
        }
        if items.iter().any(|i| !i.read && i.kind.is_action_required()) {
            ShellTone::Caution
        } else {
            ShellTone::Unread
        }
    }

    fn rest_state(&self, items: &[NotifItem]) -> ViewState {
        if items.iter().any(|i| !i.read) {
            ViewState::Standby
        } else {
            ViewState::Silent
        }
    }

    fn target_dims(&self, view: ViewState, items: &[NotifItem]) -> (f32, f32) {
        let d = dims_for_edge(self.config.dock_edge);
        match view {
            ViewState::Silent => (d.silent_w, d.silent_h),
            ViewState::Standby => (d.standby_w, d.standby_h),
            ViewState::Peek => (d.peek_w, self.measure_peek_height(items)),
            ViewState::Expanded => (d.expanded_w, d.expanded_h),
        }
    }

    fn make_layout(
        &self,
        text: &str,
        fmt: &IDWriteTextFormat,
        max_w: f32,
        max_h: f32,
    ) -> Option<(IDWriteTextLayout, f32)> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let layout = unsafe {
            self.dwrite_factory
                .CreateTextLayout(&wide, fmt, max_w.max(10.0), max_h.max(10.0))
                .ok()?
        };
        let mut metrics = DWRITE_TEXT_METRICS::default();
        unsafe {
            let _ = layout.GetMetrics(&mut metrics);
        }
        Some((layout, metrics.height))
    }

    fn measure_peek_height(&self, items: &[NotifItem]) -> f32 {
        let d = dims_for_edge(self.config.dock_edge);
        let b_dip = border_dip(self.eff_dpi);
        let (il, it, ir, ib) = inner_body_insets(self.config.dock_edge, b_dip);
        let inner_w = (d.peek_w - il - ir).max(160.0);
        // 5px rail + body padding (10+7) + peek-body-content padding (6+6)
        let text_w = (inner_w - 5.0 - 17.0 - 12.0).max(100.0);

        let item = self
            .peek_item_key
            .as_deref()
            .and_then(|k| items.iter().find(|i| i.key == k))
            .or_else(|| items.iter().find(|i| !i.read))
            .or_else(|| items.first());

        let Some(item) = item else {
            return 112.0;
        };

        let title_h = self
            .make_layout(&item.title, &self.fmt_peek_title, text_w, 38.0)
            .map(|(_, h)| h.clamp(17.0, 38.0))
            .unwrap_or(18.0);
        let body_h = if item.body.is_empty() {
            0.0
        } else if item.kind == NotifKind::Approval {
            self.make_layout(&item.body, &self.fmt_cmd_strip, text_w - 14.0, 32.0)
                .map(|(_, h)| h.clamp(14.0, 32.0) + 6.0)
                .unwrap_or(20.0)
        } else {
            self.make_layout(&item.body, &self.fmt_peek_body, text_w, 34.0)
                .map(|(_, h)| h.clamp(15.0, 34.0))
                .unwrap_or(16.0)
        };
        let body_content_h = 8.0 + title_h + if body_h > 0.0 { 4.0 + body_h } else { 0.0 };
        let body_box_h = (body_content_h + 11.0).max(52.0);
        let total = it + PEEK_META_H + body_box_h + PEEK_ACTIONS_H + PEEK_PROGRESS_H + ib;
        total.clamp(96.0, 164.0).ceil()
    }

    fn sync_card_anims(&mut self, items: &[NotifItem]) {
        let alive: HashSet<&str> = items.iter().map(|i| i.key.as_str()).collect();
        self.card_anims.retain(|k, _| alive.contains(k.as_str()));
        for item in items {
            self.card_anims
                .entry(item.key.clone())
                .or_insert_with(|| CardAnimState::new(item.read));
        }
    }

    fn clear_pending_transitions(&mut self) {
        self.pending_actions.clear();
        self.busy_lock = false;
        self.retreat_view = None;
        self.retreat_start = None;
        self.pending_reveal = None;
        self.standby_wake_start = None;
        self.standby_retract_start = None;
        self.peek_body_retract_start = None;
        self.peek_dblclick_guard = None;
        self.peek_dblclick_armed_down = None;
        self.reset_outline_pulse();
        self.peek_ribbon = None;
        self.peek_locked_label = None;
        self.list_is_jumping = false;
        self.reticles = None;
        self.count_anim = None;
        for anim in self.card_anims.values_mut() {
            anim.jump_target = false;
            anim.jump_retract_start = None;
        }
    }

    fn schedule_action(&mut self, delay_ms: f32, kind: PendingActionKind) {
        let due = Instant::now() + Duration::from_secs_f32((delay_ms / 1000.0).max(0.0));
        self.pending_actions.push(PendingAction { due, kind });
    }

    fn capture_click_in_target_stage(
        &self,
        cursor_screen: Option<POINT>,
        target_w: f32,
        target_h: f32,
    ) -> (f32, f32) {
        let Some(pt) = cursor_screen else {
            return canonical_origin(self.config.dock_edge, target_w, target_h);
        };
        let scale = (self.eff_dpi / 96.0).max(1.0);
        let (cx, cy) = match self.config.dock_edge {
            DockEdge::Right | DockEdge::Top => (
                target_w - (self.last_shell_rc.right - pt.x) as f32 / scale,
                (pt.y - self.last_shell_rc.top) as f32 / scale,
            ),
            DockEdge::Left => (
                (pt.x - self.last_shell_rc.left) as f32 / scale,
                (pt.y - self.last_shell_rc.top) as f32 / scale,
            ),
            DockEdge::Bottom => (
                target_w - (self.last_shell_rc.right - pt.x) as f32 / scale,
                target_h - (self.last_shell_rc.bottom - pt.y) as f32 / scale,
            ),
        };
        (cx.clamp(0.0, target_w), cy.clamp(0.0, target_h))
    }

    fn start_morph_to(&mut self, target_w: f32, target_h: f32, target_cut: f32, target_sh: f32, dur_ms: f32) {
        let now = Instant::now();
        let d = if self.reduced_motion { 1.0 } else { dur_ms.max(1.0) };
        let cur_w = self.shell_w_anim.value(now);
        let cur_h = self.shell_h_anim.value(now);
        let cur_cut = self.cut_anim.value(now);
        let cur_sh = self.sh_off_anim.value(now);
        self.shell_w_anim = FloatAnim::new(cur_w, target_w, now, 0.0, d, EASE_OP);
        self.shell_h_anim = FloatAnim::new(cur_h, target_h, now, 0.0, d, EASE_OP);
        self.cut_anim = FloatAnim::new(cur_cut, target_cut, now, 0.0, d, EASE_OP);
        self.sh_off_anim = FloatAnim::new(cur_sh, target_sh, now, 0.0, d, EASE_OP);
        if self.reduced_motion {
            self.shell_w_cur = target_w;
            self.shell_h_cur = target_h;
        }
    }

    fn play_expand_fx(&mut self, target_view: ViewState, origin: Option<(f32, f32)>, items: &[NotifItem]) {
        if self.reduced_motion {
            return;
        }
        let now = Instant::now();
        let (tw, th) = self.target_dims(target_view, items);
        let b_dip = border_dip(self.eff_dpi);
        let (il, it, ir, ib) = inner_body_insets(self.config.dock_edge, b_dip);
        let stage_w = (tw - il - ir).max(1.0);
        let stage_h = (th - it - ib).max(1.0);
        let tone = self.shell_tone(items);
        self.shutter = Some(compute_shutter_sweep(
            self.config.dock_edge,
            self.fx_side,
            stage_w,
            stage_h,
            origin,
            false,
            target_view == ViewState::Peek,
            tone,
            now,
        ));
        self.signal_wipe_start = Some(now);
        self.reticles = Some(ReticleAnim {
            start: now,
            kind: ReticleKind::Expand,
        });
        self.wake_start = Some(now);

        if target_view == ViewState::Expanded {
            let target_unread = items.iter().filter(|i| !i.read).count();
            self.count_anim = Some(FloatAnim::new(
                0.0,
                target_unread as f32,
                now,
                200.0,
                300.0,
                EASE_OP,
            ));
            for (idx, item) in items.iter().enumerate() {
                let anim = self
                    .card_anims
                    .entry(item.key.clone())
                    .or_insert_with(|| CardAnimState::new(item.read));
                anim.stagger_start = Some(now);
                anim.stagger_delay_ms = 150.0 + (idx.min(5) as f32) * 55.0;
                anim.slot_reveal_start = None;
            }
        }
    }

    fn play_close_blade(&mut self, source_view: ViewState, items: &[NotifItem]) {
        if self.reduced_motion {
            return;
        }
        let now = Instant::now();
        let (tw, th) = self.target_dims(source_view, items);
        let b_dip = border_dip(self.eff_dpi);
        let (il, it, ir, ib) = inner_body_insets(self.config.dock_edge, b_dip);
        let stage_w = (tw - il - ir).max(1.0);
        let stage_h = (th - it - ib).max(1.0);
        let tone = self.shell_tone(items);
        self.shutter = Some(compute_shutter_sweep(
            self.config.dock_edge,
            self.fx_side,
            stage_w,
            stage_h,
            self.last_expand_origin,
            true,
            source_view == ViewState::Peek,
            tone,
            now,
        ));
    }

    fn reset_outline_pulse(&mut self) {
        self.outline_pulse_start = None;
        self.outline_pulse_tone = None;
    }

    fn outline_pulse_profile(
        &self,
        items: &[NotifItem],
        now: Instant,
    ) -> Option<OutlinePulseProfile> {
        if self.busy_lock
            || self.drag.is_active()
            || self.drag_settle_anim.is_some()
            || self.retreat_view.is_some()
            || self.retreat_start.is_some()
            || self.pending_reveal.is_some()
            || !self.shell_w_anim.is_done(now)
            || !self.shell_h_anim.is_done(now)
        {
            return None;
        }
        match self.view {
            ViewState::Peek => {
                if self.reticles.is_none()
                    && self.shutter.is_none()
                    && anim_progress(self.wake_start, 0.0, 560.0, now).is_none()
                {
                    Some(PEEK_PULSE_PROFILE)
                } else {
                    None
                }
            }
            ViewState::Standby => {
                let has_unread = items.iter().any(|i| !i.read);
                if has_unread
                    && self.shutter.is_none()
                    && self.standby_retract_start.is_none()
                    && anim_progress(self.standby_wake_start, 0.0, 190.0, now).is_none()
                {
                    Some(STANDBY_PULSE_PROFILE)
                } else {
                    None
                }
            }
            ViewState::Silent | ViewState::Expanded => None,
        }
    }

    fn base_vertical_offset_dip(&self, target_h_dip: f32) -> f32 {
        let d = dims_for_edge(self.config.dock_edge);
        let (rc, _) = compute_docked_shell_rect(
            self.monitor_work,
            self.eff_dpi,
            self.config.dock_edge,
            self.config.dock_offset_dip,
            d.standby_w,
            target_h_dip,
        );
        let scale = (self.eff_dpi / 96.0).max(1.0);
        (rc.top - self.monitor_work.top) as f32 / scale
    }

    fn current_vertical_offset_dip(&self, now: Instant) -> f32 {
        if let Some(pa) = self.peek_offset_anim {
            pa.value(now)
        } else if let Some(temp) = self.peek_temp_offset_dip {
            temp
        } else {
            let scale = (self.eff_dpi / 96.0).max(1.0);
            (self.last_shell_rc.top - self.monitor_work.top) as f32 / scale
        }
    }

    fn is_peek_dblclick_guard_active_now(&self) -> bool {
        if self.view != ViewState::Peek || self.busy_lock || self.peek_dblclick_guard.is_none() {
            return false;
        }
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_err() {
            return false;
        }
        peek_dblclick_guard_active(self.peek_dblclick_guard, Instant::now(), pt, self.eff_dpi)
    }

    fn open_single_unread_peek(&mut self, item_key: String, click_pt: POINT) {
        let now = Instant::now();
        let scale = (self.eff_dpi / 96.0).max(1.0);
        let prev_top_dip = (self.last_shell_rc.top - self.monitor_work.top) as f32 / scale;
        self.peek_item_key = Some(item_key);
        let items = self.visible_items();
        let peek_h = self.measure_peek_height(&items);
        let b_dip = border_dip(self.eff_dpi);
        let (_, it, _, ib) = inner_body_insets(self.config.dock_edge, b_dip);
        let body_top_rel = it + PEEK_META_H;
        let body_bot_rel = (peek_h - ib - PEEK_PROGRESS_H - PEEK_ACTIONS_H).max(body_top_rel + 16.0);
        let work_h_dip = (self.monitor_work.bottom - self.monitor_work.top).max(1) as f32 / scale;
        let base_off = self.config.dock_offset_dip.unwrap_or(164.0);
        let click_y_dip = (click_pt.y - self.monitor_work.top) as f32 / scale;
        let aligned = compute_aligned_peek_offset_dip(
            self.config.dock_edge,
            work_h_dip,
            base_off,
            peek_h,
            body_top_rel,
            body_bot_rel,
            click_y_dip,
        );
        self.peek_temp_offset_dip = aligned;
        self.peek_offset_anim = aligned.and_then(|target| {
            if self.reduced_motion {
                None
            } else {
                Some(FloatAnim::new(prev_top_dip, target, now, 0.0, 260.0, EASE_OP))
            }
        });
        self.transition_to(ViewState::Peek, false, true, Some(click_pt));
        self.peek_dblclick_guard = Some(PeekDblClickGuard {
            opened_at: Instant::now(),
            origin_screen: click_pt,
            window_ms: query_double_click_window_ms(),
        });
        self.peek_dblclick_armed_down = None;
        self.verify_pointer_still_inside();
        self.sync_anim_timer();
        self.render_and_present();
    }

    fn transition_to(
        &mut self,
        next_view: ViewState,
        no_morph: bool,
        play_fx: bool,
        cursor_screen: Option<POINT>,
    ) {
        self.clear_pending_transitions();
        self.reset_outline_pulse();
        self.dwell_start = None;
        self.silent_grace_until = None;
        let items = self.visible_items();
        self.sync_card_anims(&items);

        let prev = self.view;
        let is_waking = prev == ViewState::Silent && next_view == ViewState::Standby;
        let is_collapsing = (prev == ViewState::Expanded && next_view != ViewState::Expanded)
            || (prev == ViewState::Peek
                && matches!(next_view, ViewState::Standby | ViewState::Silent))
            || (prev == ViewState::Standby && next_view == ViewState::Silent);

        let mut actual_next = next_view;
        if actual_next == ViewState::Peek {
            let valid = self
                .peek_item_key
                .as_deref()
                .map(|k| items.iter().any(|i| i.key == k))
                .unwrap_or(false);
            if !valid {
                self.peek_item_key = items
                    .iter()
                    .find(|i| !i.read)
                    .or_else(|| items.first())
                    .map(|i| i.key.clone());
            }
            if self.peek_item_key.is_none() {
                actual_next = ViewState::Silent;
            } else {
                self.peek_remaining_ms = PEEK_DURATION_MS;
                self.peek_hover_hold = self.pointer_inside_shell;
            }
        }

        let (tw, th) = self.target_dims(actual_next, &items);
        let origin = if matches!(actual_next, ViewState::Expanded | ViewState::Peek) {
            let b_dip = border_dip(self.eff_dpi);
            let (il, it, ir, ib) = inner_body_insets(self.config.dock_edge, b_dip);
            let pt = self.capture_click_in_target_stage(
                cursor_screen,
                (tw - il - ir).max(1.0),
                (th - it - ib).max(1.0),
            );
            self.last_expand_origin = Some(pt);
            Some(pt)
        } else {
            None
        };

        self.view = actual_next;
        if actual_next != prev {
            self.peek_read_hover_t = 0.0;
            self.peek_expand_hover_t = 0.0;
            if prev == ViewState::Expanded || actual_next == ViewState::Expanded {
                for anim in self.card_anims.values_mut() {
                    anim.toggle_read_hover_t = 0.0;
                }
            }
        }
        let cut = outer_chamfer_for_state(actual_next);
        let sh = shadow_offset_for_state(actual_next);

        let dur = if is_waking {
            250.0
        } else if is_collapsing {
            230.0
        } else {
            360.0
        };
        if actual_next != ViewState::Peek {
            if prev == ViewState::Peek
                && (self.peek_temp_offset_dip.is_some() || self.peek_offset_anim.is_some())
            {
                let cur_off = self.current_vertical_offset_dip(Instant::now());
                self.peek_temp_offset_dip = None;
                if no_morph || self.reduced_motion || self.config.dock_edge.is_horizontal() {
                    self.peek_offset_anim = None;
                } else {
                    let target_off = self.base_vertical_offset_dip(th);
                    self.peek_offset_anim = Some(FloatAnim::new(
                        cur_off,
                        target_off,
                        Instant::now(),
                        0.0,
                        dur,
                        EASE_OP,
                    ));
                }
            } else {
                self.peek_temp_offset_dip = None;
                self.peek_offset_anim = None;
            }
        }
        if no_morph || self.reduced_motion {
            let now = Instant::now();
            self.shell_w_anim = FloatAnim::new(tw, tw, now, 0.0, 1.0, EASE_OP);
            self.shell_h_anim = FloatAnim::new(th, th, now, 0.0, 1.0, EASE_OP);
            self.cut_anim = FloatAnim::new(cut, cut, now, 0.0, 1.0, EASE_OP);
            self.sh_off_anim = FloatAnim::new(sh, sh, now, 0.0, 1.0, EASE_OP);
            self.shell_w_cur = tw;
            self.shell_h_cur = th;
        } else {
            self.start_morph_to(tw, th, cut, sh, dur);
        }

        if play_fx && !self.reduced_motion {
            if matches!(actual_next, ViewState::Expanded | ViewState::Peek) {
                self.play_expand_fx(actual_next, origin, &items);
            } else if is_waking {
                self.standby_wake_start = Some(Instant::now());
            }
        }

        if actual_next == ViewState::Expanded {
            let _ = unsafe { SetForegroundWindow(self.hwnd) };
            self.scroll_y = 0.0;
            self.scroll_target_y = 0.0;
        }

        self.render_and_present();
        self.sync_anim_timer();
    }

    /// Zero-double-flash collapse choreography matching `docs/dock-prototype.html`.
    fn collapse_to_rest(&mut self) {
        if self.busy_lock {
            return;
        }
        let items = self.visible_items();
        let target = self.rest_state(&items);
        if self.view == target {
            return;
        }
        if self.reduced_motion {
            self.transition_to(target, true, false, None);
            return;
        }

        self.busy_lock = true;
        self.reset_outline_pulse();
        self.retreat_view = Some(self.view);
        self.retreat_start = Some(Instant::now());
        self.play_close_blade(self.view, &items);
        self.schedule_action(80.0, PendingActionKind::CollapseStage2 { target });
        self.sync_anim_timer();
        self.render_and_present();
    }

    fn collapse_standby_to_silent(&mut self) {
        if self.busy_lock || self.view != ViewState::Standby {
            return;
        }
        if self.reduced_motion {
            self.transition_to(ViewState::Silent, true, false, None);
            return;
        }
        self.busy_lock = true;
        self.reset_outline_pulse();
        self.standby_wake_start = None;
        self.standby_retract_start = Some(Instant::now());
        self.schedule_action(45.0, PendingActionKind::StandbyToSilentStage2);
        self.sync_anim_timer();
        self.render_and_present();
    }

    fn trigger_header_count_tick(&mut self, from: usize, to: usize) {
        self.last_displayed_count = to;
        if self.reduced_motion {
            self.count_anim = None;
        } else {
            self.count_anim = Some(FloatAnim::new(
                from as f32,
                to as f32,
                Instant::now(),
                0.0,
                260.0,
                EASE_OP,
            ));
        }
    }

    fn trigger_peek_jump(&mut self) {
        if self.busy_lock || self.view != ViewState::Peek {
            return;
        }
        let items = self.visible_items();
        let Some(key) = self.peek_item_key.clone() else {
            return;
        };
        let Some(item) = items.iter().find(|i| i.key == key).cloned() else {
            return;
        };
        self.busy_lock = true;
        self.peek_dblclick_guard = None;
        self.peek_dblclick_armed_down = None;
        self.reset_outline_pulse();
        self.peek_hover_hold = true;
        self.peek_locked_label = Some("LOCK");
        let now = Instant::now();
        self.peek_ribbon = Some(RibbonState {
            text: "↵ DIRECT // 正在跳转".to_string(),
            text_rgb: if item.kind.is_action_required() {
                COL_YELLOW
            } else {
                COL_BLUE_BRIGHT
            },
            start: now,
        });
        if !self.reduced_motion {
            self.reticles = Some(ReticleAnim {
                start: now,
                kind: ReticleKind::JumpLock,
            });
            self.peek_body_sheen = Some(now);
        }
        self.launch_jump_now(
            &item.key,
            item.kind,
            &item.body,
            item.arrival_unix_secs,
            item.conversation_id,
            item.conversation_hint,
        );
        let hold_ms = if self.reduced_motion { 90.0 } else { 330.0 };
        self.schedule_action(hold_ms, PendingActionKind::FinishPeekJump);
        self.sync_anim_timer();
        self.render_and_present();
    }

    fn trigger_peek_disappear(&mut self, mode: PeekDisappearMode) {
        if self.busy_lock || self.view != ViewState::Peek {
            return;
        }
        let Some(key) = self.peek_item_key.clone() else {
            return;
        };
        self.peek_dblclick_guard = None;
        self.peek_dblclick_armed_down = None;
        self.reset_outline_pulse();
        self.peek_hover_hold = true;
        let Some((text, rgb, delay)) = peek_disappear_ribbon(mode) else {
            self.peek_ribbon = None;
            self.collapse_to_rest();
            return;
        };
        self.busy_lock = true;
        self.peek_ribbon = Some(RibbonState {
            text: text.to_string(),
            text_rgb: rgb,
            start: Instant::now(),
        });
        let actual_delay = if self.reduced_motion { 0.0 } else { delay };
        self.schedule_action(actual_delay, PendingActionKind::FinishPeekDisappear { mode, key });
        self.sync_anim_timer();
        self.render_and_present();
    }

    fn trigger_expanded_card_jump(&mut self, card: CardHit) {
        if self.busy_lock || self.view != ViewState::Expanded {
            return;
        }
        self.busy_lock = true;
        self.list_is_jumping = true;
        let now = Instant::now();
        if let Some(anim) = self.card_anims.get_mut(&card.key) {
            anim.jump_target = true;
            if !self.reduced_motion {
                anim.sheen_start = Some(now);
            }
        }
        self.peek_ribbon = Some(RibbonState {
            text: "↵ DIRECT // 正在跳转".to_string(),
            text_rgb: if card.kind.is_action_required() {
                COL_YELLOW
            } else {
                COL_BLUE_BRIGHT
            },
            start: now,
        });
        if !self.reduced_motion {
            self.reticles = Some(ReticleAnim {
                start: now,
                kind: ReticleKind::JumpLock,
            });
        }
        self.launch_jump_now(
            &card.key,
            card.kind,
            &card.body,
            card.arrival_unix_secs,
            card.conversation_id,
            card.conversation_hint,
        );
        let lock_ms = if self.reduced_motion { 90.0 } else { 340.0 };
        self.schedule_action(
            lock_ms,
            PendingActionKind::FinishExpandedJump { key: card.key },
        );
        self.sync_anim_timer();
        self.render_and_present();
    }

    fn dismiss_card_with_fx(&mut self, card: CardHit) {
        if self.busy_lock {
            return;
        }
        let prev_unread = self.visible_items().iter().filter(|i| !i.read).count();
        if self.reduced_motion {
            if let Ok(mut guard) = self.shared.lock() {
                if guard.history.dismiss(&card.key) {
                    save_history(&guard.history);
                }
            }
            self.reload_items_cache();
            let next_unread = self.cached_items.iter().filter(|i| !i.read).count();
            self.trigger_header_count_tick(prev_unread, next_unread);
            self.render_and_present();
            return;
        }
        if let Some(anim) = self.card_anims.get_mut(&card.key) {
            if !matches!(anim.dismiss_phase, DismissPhase::None) {
                return;
            }
            anim.dismiss_phase = DismissPhase::SlideOut(Instant::now());
        }
        self.schedule_action(
            150.0,
            PendingActionKind::StartCardCollapseGap {
                key: card.key,
                card_h: card.rect.h(),
            },
        );
        self.sync_anim_timer();
        self.render_and_present();
    }

    fn clear_read_with_fx(&mut self) {
        if self.busy_lock {
            return;
        }
        let items = self.visible_items();
        let read_keys: Vec<String> = items
            .iter()
            .filter(|i| i.read)
            .map(|i| i.key.clone())
            .collect();
        if read_keys.is_empty() {
            if !items.is_empty() && self.view == ViewState::Expanded {
                self.show_toast("没有可清空的已读通知");
            }
            return;
        }
        if self.reduced_motion || self.view != ViewState::Expanded {
            if let Ok(mut guard) = self.shared.lock() {
                if guard.history.clear_read() > 0 {
                    save_history(&guard.history);
                }
            }
            self.reload_items_cache();
            let surviving = self.cached_items.clone();
            self.sync_card_anims(&surviving);
            if self.cached_items.is_empty() {
                self.scroll_y = 0.0;
                self.scroll_target_y = 0.0;
            }
            self.sync_known_visible_keys();
            self.sync_anim_timer();
            self.render_and_present();
            return;
        }
        self.busy_lock = true;
        for (idx, key) in read_keys.iter().enumerate() {
            self.schedule_action(
                (idx.min(8) as f32) * 35.0,
                PendingActionKind::StartClearCardSlide { key: key.clone() },
            );
        }
        let max_delay = (read_keys.len().saturating_sub(1).min(8) as f32) * 35.0 + 165.0;
        self.schedule_action(max_delay, PendingActionKind::FinalizeClearRead);
        self.sync_anim_timer();
    }

    fn sync_known_visible_keys(&mut self) {
        self.known_visible_keys = self
            .visible_items()
            .into_iter()
            .map(|i| i.key)
            .collect();
    }

    fn show_toast(&mut self, text: &str) {
        self.toast_text = Some(text.to_string());
        unsafe {
            let _ = SetTimer(self.hwnd, TIMER_HIDE_TOAST, 1500, None);
        }
        self.render_and_present();
    }

    fn launch_jump_now(
        &mut self,
        key: &str,
        kind: NotifKind,
        body: &str,
        arrival: i64,
        conv_id: Option<String>,
        hint: Option<String>,
    ) {
        if let Ok(mut guard) = self.shared.lock() {
            if guard.history.mark_read_single(key) {
                save_history(&guard.history);
            }
        }
        let mut resolved_id = conv_id.filter(|s| !s.trim().is_empty());
        let mut resolved_hint = hint.filter(|s| !s.trim().is_empty());
        if (resolved_id.is_none() || resolved_hint.is_none()) && kind == NotifKind::Approval {
            if let Some(m) = crate::transcript::resolve_approval_match(body, arrival) {
                if let Ok(mut guard) = self.shared.lock() {
                    if guard.history.set_conversation_info(
                        key,
                        Some(m.conversation_id.clone()),
                        Some(m.hint.clone()),
                    ) {
                        save_history(&guard.history);
                    }
                }
                if resolved_id.is_none() {
                    resolved_id = Some(m.conversation_id);
                }
                if resolved_hint.is_none() {
                    resolved_hint = Some(m.hint);
                }
            }
        } else if (resolved_id.is_none() || resolved_hint.is_none())
            && kind == NotifKind::Question
        {
            if let Some(m) = crate::transcript::resolve_question_match(body, arrival) {
                if let Ok(mut guard) = self.shared.lock() {
                    if guard.history.set_conversation_info(
                        key,
                        Some(m.conversation_id.clone()),
                        Some(m.hint.clone()),
                    ) {
                        save_history(&guard.history);
                    }
                }
                if resolved_id.is_none() {
                    resolved_id = Some(m.conversation_id);
                }
                if resolved_hint.is_none() {
                    resolved_hint = Some(m.hint);
                }
            }
        } else if resolved_id.is_none() && kind == NotifKind::Finished {
            if let Some(title) = resolved_hint.as_deref() {
                if let Some(cid) =
                    crate::transcript::resolve_finished_conversation_id(title, arrival)
                {
                    if let Ok(mut guard) = self.shared.lock() {
                        if guard
                            .history
                            .set_conversation_info(key, Some(cid.clone()), None)
                        {
                            save_history(&guard.history);
                        }
                    }
                    resolved_id = Some(cid);
                }
            }
        } else if (resolved_id.is_none() || resolved_hint.is_none()) && kind == NotifKind::Other {
            if let Some(m) = crate::transcript::resolve_other_match(body, arrival) {
                if let Ok(mut guard) = self.shared.lock() {
                    if guard.history.set_conversation_info(
                        key,
                        Some(m.conversation_id.clone()),
                        Some(m.hint.clone()),
                    ) {
                        save_history(&guard.history);
                    }
                }
                if resolved_id.is_none() {
                    resolved_id = Some(m.conversation_id);
                }
                if resolved_hint.is_none() {
                    resolved_hint = Some(m.hint);
                }
            }
        }
        let _ = jump_to_antigravity_conversation(
            resolved_id.as_deref(),
            resolved_hint.as_deref(),
            self.config.auto_jump_conversation,
            self.config.jump_search_timeout_ms,
        );
    }

    fn refresh_monitor(&mut self) {
        let mon = resolve_dock_monitor(
            self.config.dock_monitor,
            self.config.dock_monitor_device.as_deref(),
        );
        self.monitor_work = mon.work;
        self.eff_dpi = compute_effective_dpi_for_monitor(mon.work, mon.dpi);
        self.current_monitor = mon;
    }

    fn begin_active_drag(&mut self, pt: POINT) {
        self.clear_pending_transitions();
        self.peek_temp_offset_dip = None;
        self.peek_offset_anim = None;
        self.drag_settle_anim = None;
        self.dwell_start = None;
        self.silent_grace_until = None;
        self.exp_header_hover_t = 0.0;
        self.exp_header_sheen = None;
        self.reset_outline_pulse();
        let dims = dims_for_edge(self.config.dock_edge);
        let now = Instant::now();
        self.view = ViewState::Standby;
        self.shell_w_anim = FloatAnim::new(dims.standby_w, dims.standby_w, now, 0.0, 1.0, EASE_OP);
        self.shell_h_anim = FloatAnim::new(dims.standby_h, dims.standby_h, now, 0.0, 1.0, EASE_OP);
        self.cut_anim = FloatAnim::new(
            outer_chamfer_for_state(ViewState::Standby),
            outer_chamfer_for_state(ViewState::Standby),
            now,
            0.0,
            1.0,
            EASE_OP,
        );
        self.sh_off_anim = FloatAnim::new(
            shadow_offset_for_state(ViewState::Standby),
            shadow_offset_for_state(ViewState::Standby),
            now,
            0.0,
            1.0,
            EASE_OP,
        );
        self.shell_w_cur = dims.standby_w;
        self.shell_h_cur = dims.standby_h;
        self.drag.activate(pt, self.last_shell_rc, self.reduced_motion);
        unsafe {
            if let Ok(cur) = LoadCursorW(None, IDC_SIZEALL) {
                let _ = SetCursor(cur);
            }
        }
        let items = self.visible_items();
        let unread = items.iter().filter(|i| !i.read).count();
        let tone = self.shell_tone(&items);
        self.drag.tick_and_render(
            self.hwnd,
            16.67,
            now,
            self.reduced_motion,
            unread,
            tone,
            self.config.top_dwell_ms,
        );
        self.render_and_present();
        self.sync_anim_timer();
    }

    fn restore_expanded_after_drag(&mut self, prev_scroll: f32) {
        let dims = dims_for_edge(self.config.dock_edge);
        let (_, fx_side) = compute_docked_shell_rect(
            self.monitor_work,
            self.eff_dpi,
            self.config.dock_edge,
            self.config.dock_offset_dip,
            dims.expanded_w,
            dims.expanded_h,
        );
        self.fx_side = fx_side;
        self.transition_to(ViewState::Expanded, false, true, None);
        if prev_scroll > 0.5 {
            self.scroll_y = prev_scroll;
            self.scroll_target_y = prev_scroll;
            self.render_and_present();
        }
    }

    fn cancel_active_drag(&mut self) {
        if !self.drag.is_active() {
            return;
        }
        let was_rail = self.drag.phase() == DragPhase::Rail;
        let from_off = self.drag.rail_offset_dip();
        let to_off = self.drag.orig_offset_dip();
        let from_expanded = self.drag.from_expanded();
        let prev_scroll = self.scroll_y;
        self.drag.cancel();
        if was_rail && !self.reduced_motion && (from_off - to_off).abs() > 0.5 {
            self.drag_settle_anim = Some(FloatAnim::new(
                from_off,
                to_off,
                Instant::now(),
                0.0,
                180.0,
                EASE_OP,
            ));
        } else {
            self.drag_settle_anim = None;
        }
        if from_expanded {
            self.restore_expanded_after_drag(prev_scroll);
        } else {
            let items = self.visible_items();
            let rest = self.rest_state(&items);
            self.transition_to(rest, true, false, None);
        }
        self.verify_pointer_still_inside();
        self.sync_anim_timer();
    }

    fn apply_drag_commit(&mut self, commit: DragCommit) {
        self.drag_settle_anim = None;
        let prev_device = self.current_monitor.device_name.clone();
        self.config.dock_edge = commit.edge;
        self.config.dock_offset_dip = Some(commit.offset_dip);
        self.config.dock_monitor = commit.monitor_pref;
        self.config.dock_monitor_device = commit.monitor_device;
        save_config(&self.config);
        self.refresh_monitor();
        if self.current_monitor.device_name != prev_device {
            self.apply_topmost();
        }

        let items = self.visible_items();
        let has_unread = items.iter().any(|i| !i.read);
        let now = Instant::now();
        self.view = ViewState::Standby;
        let dims = dims_for_edge(self.config.dock_edge);
        self.shell_w_anim = FloatAnim::new(dims.standby_w, dims.standby_w, now, 0.0, 1.0, EASE_OP);
        self.shell_h_anim = FloatAnim::new(dims.standby_h, dims.standby_h, now, 0.0, 1.0, EASE_OP);
        self.cut_anim = FloatAnim::new(
            outer_chamfer_for_state(ViewState::Standby),
            outer_chamfer_for_state(ViewState::Standby),
            now,
            0.0,
            1.0,
            EASE_OP,
        );
        self.sh_off_anim = FloatAnim::new(
            shadow_offset_for_state(ViewState::Standby),
            shadow_offset_for_state(ViewState::Standby),
            now,
            0.0,
            1.0,
            EASE_OP,
        );
        self.shell_w_cur = dims.standby_w;
        self.shell_h_cur = dims.standby_h;
        if commit.from_expanded {
            let prev_scroll = self.scroll_y;
            self.restore_expanded_after_drag(prev_scroll);
            self.verify_pointer_still_inside();
            self.sync_anim_timer();
            return;
        }
        if !self.reduced_motion {
            if commit.switched_edge {
                self.standby_wake_start = Some(now);
                self.standby_sheen = Some(now);
            }
            self.reticles = Some(ReticleAnim {
                start: now,
                kind: ReticleKind::DropPulse,
            });
        }
        if !has_unread {
            self.schedule_action(800.0, PendingActionKind::PostDropRetractToSilent);
        }
        self.render_and_present();
        self.verify_pointer_still_inside();
        self.sync_anim_timer();
    }

    fn apply_topmost(&self) {
        unsafe {
            let after = if self.config.topmost {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            };
            let _ = SetWindowPos(
                self.hwnd,
                after,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }

    fn verify_pointer_still_inside(&mut self) {
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt).is_err() } {
            return;
        }
        let inside = pt.x >= self.last_shell_rc.left
            && pt.x < self.last_shell_rc.right
            && pt.y >= self.last_shell_rc.top
            && pt.y < self.last_shell_rc.bottom;
        if inside {
            let scale = (self.eff_dpi / 96.0).max(1.0);
            self.pointer_inside_shell = true;
            self.hover_x = (pt.x - self.last_shell_rc.left) as f32 / scale;
            self.hover_y = (pt.y - self.last_shell_rc.top) as f32 / scale;
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.hwnd,
                dwHoverTime: 0,
            };
            unsafe {
                let _ = TrackMouseEvent(&mut tme);
            }
        } else {
            self.pointer_inside_shell = false;
            self.hover_x = -100.0;
            self.hover_y = -100.0;
            self.last_hover_target = HitTarget::None;
            if self.view == ViewState::Peek && !self.busy_lock {
                self.peek_hover_hold = false;
            }
        }
    }

    fn needs_anim_tick(&self, now: Instant) -> bool {
        if self.drag.is_active() {
            return true;
        }
        if self.drag_settle_anim.map(|a| !a.is_done(now)).unwrap_or(false) {
            return true;
        }
        if self.peek_offset_anim.map(|a| !a.is_done(now)).unwrap_or(false) {
            return true;
        }
        if self.peek_dblclick_guard.is_some() {
            return true;
        }
        if !self.pending_actions.is_empty() {
            return true;
        }
        if self.view == ViewState::Peek
            && self.config.peek_auto_hide
            && !self.peek_hover_hold
            && !self.busy_lock
        {
            return true;
        }
        let pulse_wants_tick = !self.reduced_motion
            && !self.busy_lock
            && self.retreat_start.is_none()
            && self.pending_reveal.is_none()
            && (self.view == ViewState::Peek
                || (self.view == ViewState::Standby
                    && self.standby_retract_start.is_none()
                    && self.cached_items.iter().any(|i| !i.read)));
        if pulse_wants_tick {
            return true;
        }
        if self.dwell_start.is_some() || self.silent_grace_until.is_some() {
            return true;
        }
        if (self.scroll_target_y - self.scroll_y).abs() > 0.35 {
            return true;
        }
        if !self.shell_w_anim.is_done(now)
            || !self.shell_h_anim.is_done(now)
            || !self.cut_anim.is_done(now)
            || !self.sh_off_anim.is_done(now)
        {
            return true;
        }
        if self.shutter.as_ref().map(|s| !s.is_done(now)).unwrap_or(false) {
            return true;
        }
        if anim_progress(self.signal_wipe_start, 200.0, 380.0, now).is_some() {
            return true;
        }
        if let Some(r) = self.reticles {
            match r.kind {
                ReticleKind::JumpLock | ReticleKind::DropPulse => {
                    if anim_progress(Some(r.start), 0.0, 260.0, now).is_some() {
                        return true;
                    }
                }
                ReticleKind::Expand => {
                    if anim_progress(Some(r.start), 80.0, 520.0, now).is_some() {
                        return true;
                    }
                }
            }
        }
        if anim_progress(self.wake_start, 0.0, 560.0, now).is_some() {
            return true;
        }
        if anim_progress(self.retreat_start, 0.0, 140.0, now).is_some() {
            return true;
        }
        if anim_progress(self.standby_wake_start, 0.0, 190.0, now).is_some() {
            return true;
        }
        if anim_progress(self.standby_retract_start, 0.0, 170.0, now).is_some() {
            return true;
        }
        if anim_progress(self.peek_body_retract_start, 0.0, 120.0, now).is_some() {
            return true;
        }
        if self.count_anim.map(|a| !a.is_done(now)).unwrap_or(false) {
            return true;
        }
        if anim_progress(self.exp_header_sheen, 0.0, 420.0, now).is_some()
            || anim_progress(self.peek_body_sheen, 0.0, 420.0, now).is_some()
            || anim_progress(self.peek_close_sheen, 0.0, 380.0, now).is_some()
            || anim_progress(self.standby_sheen, 0.0, 420.0, now).is_some()
        {
            return true;
        }
        let peek_hit = if self.pointer_inside_shell && self.view == ViewState::Peek && !self.busy_lock {
            self.hit_test_dip(self.hover_x, self.hover_y)
        } else {
            HitTarget::None
        };
        if self.hover_needs_step(self.exp_header_hover_t, self.pointer_inside_shell && self.exp_header_hit.contains(self.hover_x, self.hover_y))
            || self.hover_needs_step(self.peek_body_hover_t, self.pointer_inside_shell && self.peek_body_hit.contains(self.hover_x, self.hover_y))
            || self.hover_needs_step(self.peek_close_hover_t, self.pointer_inside_shell && self.peek_close_hit.contains(self.hover_x, self.hover_y))
            || self.hover_needs_step(self.peek_read_hover_t, peek_hit == HitTarget::PeekRead)
            || self.hover_needs_step(self.peek_expand_hover_t, peek_hit == HitTarget::PeekExpand)
            || self.hover_needs_step(self.standby_hover_t, self.pointer_inside_shell && self.view == ViewState::Standby)
            || self.hover_needs_step(self.silent_hover_t, self.pointer_inside_shell && self.view == ViewState::Silent)
        {
            return true;
        }
        for (i, hit) in self.toolbar_hits.iter().enumerate() {
            if i < 4
                && self.hover_needs_step(
                    self.toolbar_hover_t[i],
                    self.pointer_inside_shell && hit.rect.contains(self.hover_x, self.hover_y),
                )
            {
                return true;
            }
        }
        for item in &self.cached_items {
            if let Some(a) = self.card_anims.get(&item.key) {
                let target_read = if item.read { 1.0 } else { 0.0 };
                if (a.read_t - target_read).abs() > 0.01 {
                    return true;
                }
                let target_hover = if self.pointer_inside_shell
                    && self
                        .card_hits
                        .iter()
                        .any(|c| c.key == item.key && c.rect.contains(self.hover_x, self.hover_y))
                {
                    1.0
                } else {
                    0.0
                };
                if self.hover_needs_step(a.hover_t, target_hover > 0.5) {
                    return true;
                }
                let target_toggle_hover = self.pointer_inside_shell
                    && self.view == ViewState::Expanded
                    && !self.busy_lock
                    && self.card_hits.iter().any(|c| {
                        c.key == item.key && c.toggle_read_rect.contains(self.hover_x, self.hover_y)
                    });
                if self.hover_needs_step(a.toggle_read_hover_t, target_toggle_hover) {
                    return true;
                }
                if anim_progress(a.sheen_start, 0.0, 420.0, now).is_some()
                    || anim_progress(a.stagger_start, a.stagger_delay_ms, 380.0, now).is_some()
                    || anim_progress(a.slot_reveal_start, 0.0, 400.0, now).is_some()
                    || anim_progress(a.jump_retract_start, 0.0, 120.0, now).is_some()
                {
                    return true;
                }
                if !matches!(a.dismiss_phase, DismissPhase::None) {
                    return true;
                }
            }
        }
        false
    }

    fn hover_needs_step(&self, cur: f32, want: bool) -> bool {
        if self.reduced_motion {
            return false;
        }
        let target = if want { 1.0 } else { 0.0 };
        (cur - target).abs() > 0.01
    }

    fn step_hover(cur: &mut f32, want: bool, dt_ms: f32, reduced: bool) {
        let target = if want { 1.0 } else { 0.0 };
        if reduced {
            *cur = target;
            return;
        }
        let speed = if want { 1.0 / 160.0 } else { 1.0 / 180.0 };
        if *cur < target {
            *cur = (*cur + dt_ms * speed).min(target);
        } else {
            *cur = (*cur - dt_ms * speed).max(target);
        }
    }

    fn sync_anim_timer(&mut self) {
        let want = self.needs_anim_tick(Instant::now());
        if want && !self.anim_timer_active {
            self.last_frame_ts = Instant::now();
            unsafe {
                // 10ms aligns to 1 Windows default clock tick (~15.625ms ≈ 64fps) instead of 2 ticks (~32fps).
                let _ = SetTimer(self.hwnd, TIMER_ANIM, 10, None);
            }
            self.anim_timer_active = true;
        } else if !want && self.anim_timer_active {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_ANIM);
            }
            self.anim_timer_active = false;
        }
    }

    /// Returns `true` if the caller should call `ReleaseCapture()` after releasing `&mut self`.
    fn tick_animations(&mut self) -> bool {
        let now = Instant::now();
        let dt_ms = (now.saturating_duration_since(self.last_frame_ts).as_secs_f32() * 1000.0)
            .clamp(1.0, 100.0);
        self.last_frame_ts = now;

        if self.drag.is_active() {
            let esc_down = unsafe { (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0 };
            if esc_down {
                self.pressed_target = HitTarget::None;
                self.cancel_active_drag();
                return true;
            }
            let mut pt = POINT::default();
            if unsafe { GetCursorPos(&mut pt) }.is_ok() {
                self.drag.update_cursor(pt, self.last_shell_rc, self.reduced_motion);
            }
            let items = self.visible_items();
            let unread = items.iter().filter(|i| !i.read).count();
            let tone = self.shell_tone(&items);
            self.drag.tick_and_render(
                self.hwnd,
                dt_ms,
                now,
                self.reduced_motion,
                unread,
                tone,
                self.config.top_dwell_ms,
            );
            self.render_and_present();
            self.sync_anim_timer();
            return false;
        }

        if let Some(sa) = self.drag_settle_anim {
            if sa.is_done(now) {
                self.drag_settle_anim = None;
            }
        }
        if let Some(pa) = self.peek_offset_anim {
            if pa.is_done(now) {
                self.peek_offset_anim = None;
            }
        }
        if let Some(g) = self.peek_dblclick_guard {
            let elapsed_ms = now.saturating_duration_since(g.opened_at).as_secs_f32() * 1000.0;
            if elapsed_ms > g.window_ms as f32 {
                self.peek_dblclick_guard = None;
            }
        }

        // 1. Due scheduled actions
        let mut due_actions = Vec::new();
        self.pending_actions.retain(|a| {
            if now >= a.due {
                due_actions.push(a.kind.clone());
                false
            } else {
                true
            }
        });
        for action in due_actions {
            self.execute_pending_action(action);
        }

        // 2. Top-edge dwell charge
        if let Some(ds) = self.dwell_start {
            let dwell = self.config.top_dwell_ms as f32;
            let elapsed = now.saturating_duration_since(ds).as_secs_f32() * 1000.0;
            if dwell <= 0.0 || elapsed >= dwell {
                self.dwell_start = None;
                self.transition_to(ViewState::Standby, false, true, None);
                return false;
            }
        }

        // 3. Grace timer for 0-unread hover-woken standby -> silent
        if let Some(until) = self.silent_grace_until {
            if now >= until {
                self.silent_grace_until = None;
                let items = self.visible_items();
                if self.view == ViewState::Standby
                    && !items.iter().any(|i| !i.read)
                    && !self.pointer_inside_shell
                    && !self.busy_lock
                {
                    self.collapse_standby_to_silent();
                    return false;
                }
            }
        }

        // 4. Peek countdown
        if self.view == ViewState::Peek
            && self.config.peek_auto_hide
            && !self.peek_hover_hold
            && !self.busy_lock
        {
            self.peek_remaining_ms = (self.peek_remaining_ms - dt_ms).max(0.0);
            if self.peek_remaining_ms <= 0.0 {
                self.trigger_peek_disappear(PeekDisappearMode::Timeout);
                return false;
            }
        }

        // 4b. Smooth exponential wheel scroll damping
        let sdiff = self.scroll_target_y - self.scroll_y;
        if sdiff.abs() > 0.35 {
            if self.reduced_motion {
                self.scroll_y = self.scroll_target_y;
            } else {
                let factor = 1.0 - (-dt_ms / 55.0).exp();
                self.scroll_y += sdiff * factor;
            }
        } else if sdiff != 0.0 {
            self.scroll_y = self.scroll_target_y;
        }

        // 5. Smooth hover & read transitions
        let exp_h_want = self.pointer_inside_shell
            && self.view == ViewState::Expanded
            && self.exp_header_hit.contains(self.hover_x, self.hover_y);
        if exp_h_want && self.exp_header_hover_t < 0.02 && !self.reduced_motion {
            self.exp_header_sheen = Some(now);
        }
        Self::step_hover(&mut self.exp_header_hover_t, exp_h_want, dt_ms, self.reduced_motion);

        let guard_active = self.is_peek_dblclick_guard_active_now();
        let peek_b_want = self.pointer_inside_shell
            && self.view == ViewState::Peek
            && (guard_active || self.peek_body_hit.contains(self.hover_x, self.hover_y));
        if peek_b_want && self.peek_body_hover_t < 0.02 && !self.reduced_motion {
            self.peek_body_sheen = Some(now);
        }
        Self::step_hover(&mut self.peek_body_hover_t, peek_b_want, dt_ms, self.reduced_motion);

        let peek_c_want = self.pointer_inside_shell
            && self.view == ViewState::Peek
            && !guard_active
            && self.peek_close_hit.contains(self.hover_x, self.hover_y);
        if peek_c_want && self.peek_close_hover_t < 0.02 && !self.reduced_motion {
            self.peek_close_sheen = Some(now);
        }
        Self::step_hover(&mut self.peek_close_hover_t, peek_c_want, dt_ms, self.reduced_motion);

        let peek_hit = if self.pointer_inside_shell && self.view == ViewState::Peek && !self.busy_lock {
            if guard_active {
                HitTarget::PeekBody
            } else {
                self.hit_test_dip(self.hover_x, self.hover_y)
            }
        } else {
            HitTarget::None
        };
        Self::step_hover(
            &mut self.peek_read_hover_t,
            peek_hit == HitTarget::PeekRead,
            dt_ms,
            self.reduced_motion,
        );
        Self::step_hover(
            &mut self.peek_expand_hover_t,
            peek_hit == HitTarget::PeekExpand,
            dt_ms,
            self.reduced_motion,
        );

        let standby_want = self.pointer_inside_shell && self.view == ViewState::Standby;
        if standby_want && self.standby_hover_t < 0.02 && !self.reduced_motion {
            self.standby_sheen = Some(now);
        }
        Self::step_hover(&mut self.standby_hover_t, standby_want, dt_ms, self.reduced_motion);

        let silent_want = self.pointer_inside_shell && self.view == ViewState::Silent;
        Self::step_hover(&mut self.silent_hover_t, silent_want, dt_ms, self.reduced_motion);

        for (i, hit) in self.toolbar_hits.iter().enumerate() {
            if i < 4 {
                let want = self.pointer_inside_shell && hit.rect.contains(self.hover_x, self.hover_y);
                Self::step_hover(&mut self.toolbar_hover_t[i], want, dt_ms, self.reduced_motion);
            }
        }

        let items = self.visible_items();
        for item in &items {
            let want_hover = self.pointer_inside_shell
                && self.view == ViewState::Expanded
                && self
                    .card_hits
                    .iter()
                    .any(|c| c.key == item.key && c.rect.contains(self.hover_x, self.hover_y));
            let want_toggle_hover = self.pointer_inside_shell
                && self.view == ViewState::Expanded
                && !self.busy_lock
                && self.card_hits.iter().any(|c| {
                    c.key == item.key && c.toggle_read_rect.contains(self.hover_x, self.hover_y)
                });
            let anim = self
                .card_anims
                .entry(item.key.clone())
                .or_insert_with(|| CardAnimState::new(item.read));
            if want_hover && anim.hover_t < 0.02 && !self.reduced_motion {
                anim.sheen_start = Some(now);
            }
            Self::step_hover(&mut anim.hover_t, want_hover, dt_ms, self.reduced_motion);
            Self::step_hover(
                &mut anim.toggle_read_hover_t,
                want_toggle_hover,
                dt_ms,
                self.reduced_motion,
            );
            let target_read = if item.read { 1.0 } else { 0.0 };
            if self.reduced_motion {
                anim.read_t = target_read;
            } else {
                let rstep = dt_ms / 200.0;
                if anim.read_t < target_read {
                    anim.read_t = (anim.read_t + rstep).min(target_read);
                } else {
                    anim.read_t = (anim.read_t - rstep).max(target_read);
                }
            }
        }

        // Cleanup finished one-shot animations
        if self.shutter.as_ref().map(|s| s.is_done(now)).unwrap_or(false) {
            self.shutter = None;
        }
        if self.count_anim.map(|a| a.is_done(now)).unwrap_or(false) {
            self.last_displayed_count = items.iter().filter(|i| !i.read).count();
            self.count_anim = None;
        }
        if anim_progress(self.signal_wipe_start, 200.0, 380.0, now).is_none() {
            self.signal_wipe_start = None;
        }
        if anim_progress(self.wake_start, 0.0, 560.0, now).is_none() {
            self.wake_start = None;
        }
        if anim_progress(self.standby_wake_start, 0.0, 190.0, now).is_none() {
            self.standby_wake_start = None;
        }
        if anim_progress(self.exp_header_sheen, 0.0, 420.0, now).is_none() {
            self.exp_header_sheen = None;
        }
        if anim_progress(self.peek_body_sheen, 0.0, 420.0, now).is_none() {
            self.peek_body_sheen = None;
        }
        if anim_progress(self.peek_close_sheen, 0.0, 380.0, now).is_none() {
            self.peek_close_sheen = None;
        }
        if anim_progress(self.standby_sheen, 0.0, 420.0, now).is_none() {
            self.standby_sheen = None;
        }
        for anim in self.card_anims.values_mut() {
            if anim_progress(anim.sheen_start, 0.0, 420.0, now).is_none() {
                anim.sheen_start = None;
            }
            if anim_progress(anim.stagger_start, anim.stagger_delay_ms, 380.0, now).is_none() {
                anim.stagger_start = None;
            }
            if anim_progress(anim.slot_reveal_start, 0.0, 400.0, now).is_none() {
                anim.slot_reveal_start = None;
            }
        }
        if let Some(r) = self.reticles {
            let (delay, dur) = match r.kind {
                ReticleKind::JumpLock | ReticleKind::DropPulse => (0.0, 260.0),
                ReticleKind::Expand => (80.0, 520.0),
            };
            if anim_progress(Some(r.start), delay, dur, now).is_none() && !self.busy_lock {
                self.reticles = None;
            }
        }
        let tone = self.shell_tone(&items);
        if self.outline_pulse_profile(&items, now).is_some() && !self.reduced_motion {
            if self.outline_pulse_start.is_none() || self.outline_pulse_tone != Some(tone) {
                self.outline_pulse_start = Some(now);
                self.outline_pulse_tone = Some(tone);
            }
        } else {
            self.reset_outline_pulse();
        }

        self.render_and_present();
        self.sync_anim_timer();
        false
    }

    fn execute_pending_action(&mut self, action: PendingActionKind) {
        let now = Instant::now();
        match action {
            PendingActionKind::CollapseStage2 { target } => {
                self.retreat_view = None;
                self.retreat_start = None;
                self.pending_reveal = Some(target);
                self.view = target;
                let items = self.visible_items();
                let (tw, th) = self.target_dims(target, &items);
                if self.peek_temp_offset_dip.is_some() || self.peek_offset_anim.is_some() {
                    let cur_off = self.current_vertical_offset_dip(now);
                    self.peek_temp_offset_dip = None;
                    if self.reduced_motion || self.config.dock_edge.is_horizontal() {
                        self.peek_offset_anim = None;
                    } else {
                        let target_off = self.base_vertical_offset_dip(th);
                        self.peek_offset_anim = Some(FloatAnim::new(
                            cur_off,
                            target_off,
                            now,
                            0.0,
                            230.0,
                            EASE_OP,
                        ));
                    }
                }
                self.start_morph_to(
                    tw,
                    th,
                    outer_chamfer_for_state(target),
                    shadow_offset_for_state(target),
                    230.0,
                );
                self.schedule_action(115.0, PendingActionKind::CollapseReveal { target });
            }
            PendingActionKind::CollapseReveal { target } => {
                self.pending_reveal = None;
                if target == ViewState::Standby && self.view == ViewState::Standby {
                    self.standby_wake_start = Some(now);
                }
                self.busy_lock = false;
                self.verify_pointer_still_inside();
            }
            PendingActionKind::StandbyToSilentStage2 => {
                self.standby_retract_start = None;
                self.pending_reveal = Some(ViewState::Silent);
                self.view = ViewState::Silent;
                let items = self.visible_items();
                let (tw, th) = self.target_dims(ViewState::Silent, &items);
                self.start_morph_to(
                    tw,
                    th,
                    outer_chamfer_for_state(ViewState::Silent),
                    shadow_offset_for_state(ViewState::Silent),
                    230.0,
                );
                self.schedule_action(95.0, PendingActionKind::StandbyToSilentReveal);
            }
            PendingActionKind::StandbyToSilentReveal => {
                self.pending_reveal = None;
                self.busy_lock = false;
                self.verify_pointer_still_inside();
            }
            PendingActionKind::FinishPeekJump => {
                self.reload_items_cache();
                if self.reduced_motion {
                    self.peek_ribbon = None;
                    self.peek_locked_label = None;
                    self.reticles = None;
                    self.busy_lock = false;
                    self.collapse_to_rest();
                } else {
                    self.peek_body_retract_start = Some(now);
                    self.schedule_action(110.0, PendingActionKind::FinishPeekJumpRetract);
                }
            }
            PendingActionKind::FinishPeekJumpRetract => {
                self.peek_body_retract_start = None;
                self.peek_ribbon = None;
                self.peek_locked_label = None;
                self.reticles = None;
                self.busy_lock = false;
                self.collapse_to_rest();
            }
            PendingActionKind::FinishPeekDisappear { mode, key } => {
                match mode {
                    PeekDisappearMode::Read => {
                        if let Ok(mut guard) = self.shared.lock() {
                            if apply_peek_disappear_to_history(&mut guard.history, mode, &key) {
                                save_history(&guard.history);
                            }
                        }
                        self.reload_items_cache();
                    }
                    PeekDisappearMode::Close
                    | PeekDisappearMode::Timeout
                    | PeekDisappearMode::SyncedRead => {}
                }
                self.peek_ribbon = None;
                self.busy_lock = false;
                self.collapse_to_rest();
            }
            PendingActionKind::FinishExpandedJump { key } => {
                self.reload_items_cache();
                if self.reduced_motion {
                    self.list_is_jumping = false;
                    self.reticles = None;
                    self.peek_ribbon = None;
                    if let Some(a) = self.card_anims.get_mut(&key) {
                        a.jump_target = false;
                    }
                    self.busy_lock = false;
                    self.collapse_to_rest();
                } else {
                    if let Some(a) = self.card_anims.get_mut(&key) {
                        a.jump_retract_start = Some(now);
                    }
                    self.schedule_action(120.0, PendingActionKind::FinishExpandedJumpRetract);
                }
            }
            PendingActionKind::FinishExpandedJumpRetract => {
                self.list_is_jumping = false;
                self.reticles = None;
                self.peek_ribbon = None;
                for a in self.card_anims.values_mut() {
                    a.jump_target = false;
                    a.jump_retract_start = None;
                }
                self.busy_lock = false;
                self.collapse_to_rest();
            }
            PendingActionKind::StartCardCollapseGap { key, card_h } => {
                if let Some(a) = self.card_anims.get_mut(&key) {
                    a.dismiss_phase = DismissPhase::CollapseGap(now, card_h);
                }
                self.schedule_action(155.0, PendingActionKind::FinalizeCardDismiss { key });
            }
            PendingActionKind::FinalizeCardDismiss { key } => {
                let prev_unread = self.cached_items.iter().filter(|i| !i.read).count();
                if let Ok(mut guard) = self.shared.lock() {
                    if guard.history.dismiss(&key) {
                        save_history(&guard.history);
                    }
                }
                self.reload_items_cache();
                self.card_anims.remove(&key);
                let next_unread = self.cached_items.iter().filter(|i| !i.read).count();
                self.trigger_header_count_tick(prev_unread, next_unread);
            }
            PendingActionKind::StartClearCardSlide { key } => {
                if let Some(a) = self.card_anims.get_mut(&key) {
                    a.dismiss_phase = DismissPhase::SlideOut(now);
                }
            }
            PendingActionKind::FinalizeClearRead => {
                if let Ok(mut guard) = self.shared.lock() {
                    if guard.history.clear_read() > 0 {
                        save_history(&guard.history);
                    }
                }
                self.reload_items_cache();
                let alive: HashSet<&str> = self.cached_items.iter().map(|i| i.key.as_str()).collect();
                self.card_anims.retain(|k, _| alive.contains(k.as_str()));
                if self.cached_items.is_empty() {
                    self.scroll_y = 0.0;
                    self.scroll_target_y = 0.0;
                }
                self.busy_lock = false;
                self.sync_known_visible_keys();
                self.sync_anim_timer();
                self.render_and_present();
            }
            PendingActionKind::PostDropRetractToSilent => {
                if !self.drag.is_active()
                    && !self.busy_lock
                    && self.view == ViewState::Standby
                    && !self.pointer_inside_shell
                    && !self.cached_items.iter().any(|i| !i.read)
                {
                    self.collapse_standby_to_silent();
                }
            }
        }
    }

    fn render_and_present(&mut self) {
        let now = Instant::now();
        let items = self.visible_items();
        self.sync_tray_icon(&items);
        self.sync_card_anims(&items);
        let scale = (self.eff_dpi / 96.0).max(1.0);

        let cur_w_dip = self.shell_w_anim.value(now).max(4.0);
        let cur_h_dip = self.shell_h_anim.value(now).max(4.0);
        self.shell_w_cur = cur_w_dip;
        self.shell_h_cur = cur_h_dip;
        let cur_cut = self.cut_anim.value(now).max(0.0);
        let cur_sh_off = self.sh_off_anim.value(now).max(0.0);

        let tone = self.shell_tone(&items);
        let pulse_profile = self.outline_pulse_profile(&items, now);
        if pulse_profile.is_some() && !self.reduced_motion {
            if self.outline_pulse_start.is_none() || self.outline_pulse_tone != Some(tone) {
                self.outline_pulse_start = Some(now);
                self.outline_pulse_tone = Some(tone);
            }
        } else {
            self.reset_outline_pulse();
        }
        let outline_pulse: Option<OutlinePulseSample> = if let Some(profile) = pulse_profile {
            if self.reduced_motion {
                // Reduced-motion static fallback (no infinite animation loop)
                let (static_outset, static_stroke) = if self.view == ViewState::Standby {
                    (3.5, 1.4)
                } else {
                    (4.0, 1.5)
                };
                Some(OutlinePulseSample {
                    outset_dip: static_outset,
                    stroke_dip: static_stroke,
                    alpha: 0.52,
                    rim_boost: 0.35,
                })
            } else {
                self.outline_pulse_start.and_then(|st| {
                    let elapsed_ms = now.saturating_duration_since(st).as_secs_f32() * 1000.0;
                    sample_outline_pulse(elapsed_ms, profile)
                })
            }
        } else {
            None
        };

        let is_detached_drag = self.drag.phase() == DragPhase::Detached;
        let is_rail_drag = self.drag.phase() == DragPhase::Rail;
        let rail_pull_dip = if is_rail_drag && !self.reduced_motion {
            self.drag.rail_pull_dip()
        } else {
            0.0
        };
        let active_offset_dip = if is_rail_drag {
            Some(self.drag.rail_offset_dip())
        } else if let Some(sa) = self.drag_settle_anim {
            Some(sa.value(now))
        } else if let Some(pa) = self.peek_offset_anim {
            Some(pa.value(now))
        } else if self.peek_temp_offset_dip.is_some()
            && (self.view == ViewState::Peek || self.retreat_view == Some(ViewState::Peek))
        {
            self.peek_temp_offset_dip
        } else {
            self.config.dock_offset_dip
        };

        let dims = dims_for_edge(self.config.dock_edge);
        let (shell_rc, fx_side) = compute_docked_shell_rect(
            self.monitor_work,
            self.eff_dpi,
            self.config.dock_edge,
            active_offset_dip,
            cur_w_dip,
            cur_h_dip,
        );
        self.fx_side = fx_side;
        // Shrink transparent margin when outset lock reticles are not active to cut upload area 45-85%.
        let margin_dip = if is_rail_drag {
            (rail_pull_dip.ceil() + cur_sh_off + 8.0).max(16.0)
        } else if self.reticles.is_some() {
            LAYERED_MARGIN_DIP
        } else if self.view == ViewState::Peek
            && !self.busy_lock
            && self.retreat_start.is_none()
            && self.pending_reveal.is_none()
        {
            PEEK_PULSE_MARGIN_DIP
        } else if self.view == ViewState::Standby
            && !self.busy_lock
            && self.retreat_start.is_none()
            && self.pending_reveal.is_none()
            && self.standby_retract_start.is_none()
            && items.iter().any(|i| !i.read)
        {
            STANDBY_PULSE_MARGIN_DIP
        } else {
            (cur_sh_off + 2.0).ceil().max(4.0)
        };
        let pad_px = (margin_dip * scale).round() as i32;
        let (win_rc, shell_off_x_px, shell_off_y_px) =
            compute_layered_window_rect(shell_rc, self.monitor_work, self.config.dock_edge, pad_px);
        let win_w_px = (win_rc.right - win_rc.left).max(1);
        let win_h_px = (win_rc.bottom - win_rc.top).max(1);

        if !self.surface.ensure_size(win_w_px, win_h_px) {
            return;
        }
        self.last_win_rc = win_rc;
        self.last_shell_rc = shell_rc;
        self.last_shell_win_off = (shell_off_x_px, shell_off_y_px);

        let (pull_dx, pull_dy) = match self.config.dock_edge {
            DockEdge::Right => (-rail_pull_dip, 0.0),
            DockEdge::Left => (rail_pull_dip, 0.0),
            DockEdge::Top => (0.0, rail_pull_dip),
            DockEdge::Bottom => (0.0, -rail_pull_dip),
        };
        let shell_rect = RectF::new(
            shell_off_x_px as f32 / scale,
            shell_off_y_px as f32 / scale,
            (shell_off_x_px + (shell_rc.right - shell_rc.left)) as f32 / scale,
            (shell_off_y_px + (shell_rc.bottom - shell_rc.top)) as f32 / scale,
        )
        .offset(pull_dx, pull_dy);

        let bind_rc = RECT {
            left: 0,
            top: 0,
            right: win_w_px,
            bottom: win_h_px,
        };
        if unsafe { self.dc_rt.BindDC(self.surface.mem_dc, &bind_rc) }.is_err() {
            return;
        }

        let b_dip = border_dip(self.eff_dpi);
        let (il, it, ir, ib) = inner_body_insets(self.config.dock_edge, b_dip);
        let inner_rect = RectF::new(
            shell_rect.l + il,
            shell_rect.t + it,
            shell_rect.r - ir,
            shell_rect.b - ib,
        );
        let corner = shell_chamfer_corner(self.config.dock_edge);
        let inner_cut = inner_chamfer(cur_cut, b_dip);
        let shell_alpha = if self.view == ViewState::Silent && self.pending_reveal.is_none() {
            lerp(0.84, 1.0, self.silent_hover_t)
        } else {
            1.0
        };

        let dc_rt = self.dc_rt.clone();
        let factory = self.d2d_factory.clone();
        let brush = self.solid_brush.clone();
        let shell_layer = self.shell_layer.clone();
        let aux_layer = self.aux_layer.clone();

        let hr = unsafe {
            dc_rt.SetDpi(self.eff_dpi, self.eff_dpi);
            dc_rt.BeginDraw();
            dc_rt.Clear(Some(&color_hex(0x000000, 0.0)));

            if is_detached_drag {
                dc_rt.EndDraw(None, None)
            } else {
            // LAYER 1: Docked-edge-flush 0-blur hard offset shadow
            let sh_rect = match self.config.dock_edge {
                DockEdge::Right => RectF::new(
                    shell_rect.l - cur_sh_off,
                    shell_rect.t + cur_sh_off,
                    shell_rect.r,
                    shell_rect.b + cur_sh_off,
                ),
                DockEdge::Left => RectF::new(
                    shell_rect.l,
                    shell_rect.t + cur_sh_off,
                    shell_rect.r + cur_sh_off,
                    shell_rect.b + cur_sh_off,
                ),
                DockEdge::Top => RectF::new(
                    shell_rect.l - cur_sh_off * 0.85,
                    shell_rect.t,
                    shell_rect.r - cur_sh_off * 0.85,
                    shell_rect.b + cur_sh_off,
                ),
                DockEdge::Bottom => RectF::new(
                    shell_rect.l - cur_sh_off * 0.85,
                    shell_rect.t - cur_sh_off,
                    shell_rect.r - cur_sh_off * 0.85,
                    shell_rect.b,
                ),
            };
            if let Some(sh_geo) = create_single_chamfer_geo(&factory, sh_rect, corner, cur_cut) {
                brush.SetColor(&color_hex(COL_INK, 0.28 * shell_alpha));
                dc_rt.FillGeometry(&sh_geo, &brush, None);
            }

            // LAYER 2: Outer 2px crisp border polygon
            if let Some(border_geo) =
                create_single_chamfer_geo(&factory, shell_rect, corner, cur_cut)
            {
                let border_rgb = if is_rail_drag {
                    COL_INK
                } else if let Some(ps) = outline_pulse {
                    lerp_rgb(tone.outline_rgb(), tone.pulse_rim_rgb(), ps.rim_boost * 0.85)
                } else {
                    tone.outline_rgb()
                };
                brush.SetColor(&color_hex(border_rgb, shell_alpha));
                dc_rt.FillGeometry(&border_geo, &brush, None);
            }

            // LAYER 3: Inner body clip layer (reuses persistent shell_layer)
            if let Some(body_geo) =
                create_single_chamfer_geo(&factory, inner_rect, corner, inner_cut)
            {
                push_geo_layer(&dc_rt, &shell_layer, inner_rect, &body_geo, shell_alpha);
                brush.SetColor(&color_hex(COL_CANVAS, 1.0));
                dc_rt.FillRectangle(&inner_rect.to_d2d(), &brush);

                let render_view = self.retreat_view.unwrap_or(self.view);
                let hidden_by_pending = self.pending_reveal == Some(render_view);
                if !hidden_by_pending {
                    let retreat_t = anim_progress(self.retreat_start, 0.0, 125.0, now);
                    let (rx, ry, rop) = if let Some(rt_p) = retreat_t {
                        let e = EASE_STANDARD.eval(rt_p);
                        let (dx, dy) = match self.config.dock_edge {
                            DockEdge::Right => (18.0 * e, 0.0),
                            DockEdge::Left => (-18.0 * e, 0.0),
                            DockEdge::Top => (0.0, -16.0 * e),
                            DockEdge::Bottom => (0.0, 16.0 * e),
                        };
                        (dx, dy, (1.0 - e).clamp(0.0, 1.0))
                    } else {
                        (0.0, 0.0, 1.0)
                    };

                    let pushed_view_layer = rop < 0.999;
                    if pushed_view_layer {
                        let mut params = D2D1_LAYER_PARAMETERS {
                            contentBounds: inner_rect.to_d2d(),
                            geometricMask: ManuallyDrop::new(None),
                            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                            maskTransform: Matrix3x2::identity(),
                            opacity: rop,
                            opacityBrush: ManuallyDrop::new(None),
                            layerOptions: D2D1_LAYER_OPTIONS_NONE,
                        };
                        dc_rt.PushLayer(&params, &aux_layer);
                        ManuallyDrop::drop(&mut params.geometricMask);
                        ManuallyDrop::drop(&mut params.opacityBrush);
                    }

                    // View rect anchored to docked wall at inner_rect (content stays un-squashed during morph)
                    let shifted = inner_rect.offset(rx, ry);
                    match render_view {
                        ViewState::Silent => {
                            self.draw_silent_view(&dc_rt, &brush, shifted, now);
                        }
                        ViewState::Standby => {
                            let (sw, sh) = self.target_dims(ViewState::Standby, &items);
                            let full_inner = self.anchor_view_rect(
                                shifted,
                                (sw - il - ir).max(1.0),
                                (sh - it - ib).max(1.0),
                            );
                            self.draw_standby_view(
                                &factory,
                                &dc_rt,
                                &brush,
                                full_inner,
                                &items,
                                tone,
                                now,
                            );
                        }
                        ViewState::Peek => {
                            let (pw, ph) = self.target_dims(ViewState::Peek, &items);
                            let full_inner = self.anchor_view_rect(
                                shifted,
                                (pw - il - ir).max(1.0),
                                (ph - it - ib).max(1.0),
                            );
                            self.draw_peek_view(
                                &factory,
                                &dc_rt,
                                &brush,
                                full_inner,
                                shell_rect,
                                &items,
                                tone,
                                now,
                            );
                        }
                        ViewState::Expanded => {
                            let (ew, eh) = self.target_dims(ViewState::Expanded, &items);
                            let full_inner = self.anchor_view_rect(
                                shifted,
                                (ew - il - ir).max(1.0),
                                (eh - it - ib).max(1.0),
                            );
                            self.draw_expanded_view(
                                &factory,
                                &dc_rt,
                                &brush,
                                full_inner,
                                shell_rect,
                                &items,
                                tone,
                                now,
                            );
                        }
                    }

                    if pushed_view_layer {
                        dc_rt.PopLayer();
                    }
                }

                // Shutter blade overlay pinned to docked corner
                if let Some(sweep) = &self.shutter {
                    let stage = self.anchor_view_rect(inner_rect, sweep.stage_w, sweep.stage_h);
                    draw_shutter_blade(&dc_rt, &brush, stage, sweep, now);
                }

                // 3px horizontal signal wipe line (unified data-fx-side)
                if let Some(sp) = anim_progress(self.signal_wipe_start, 200.0, 380.0, now) {
                    let e = EASE_EMPH.eval((sp / 0.68).clamp(0.0, 1.0));
                    let alpha = if sp > 0.68 {
                        ((1.0 - sp) / 0.32).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    let y_top = if self.config.dock_edge == DockEdge::Bottom {
                        inner_rect.b - 3.0
                    } else {
                        inner_rect.t
                    };
                    let ww = inner_rect.w() * e;
                    let xl = if self.fx_side == FxSide::Left {
                        inner_rect.l
                    } else {
                        inner_rect.r - ww
                    };
                    brush.SetColor(&color_hex(tone.signal_rgb(), alpha));
                    dc_rt.FillRectangle(
                        &D2D_RECT_F {
                            left: xl,
                            top: y_top,
                            right: xl + ww,
                            bottom: y_top + 3.0,
                        },
                        &brush,
                    );
                }

                dc_rt.PopLayer();
            }

            // LAYER 3.5: Continuous cyclic AK/UI outward outline pulse on Peek & unread Standby
            if let Some(ps) = outline_pulse {
                if ps.alpha > 0.01 {
                    if let Some(pulse_geo) = create_open_chamfer_outline_geo(
                        &factory,
                        shell_rect,
                        self.config.dock_edge,
                        cur_cut,
                        ps.outset_dip,
                    ) {
                        brush.SetColor(&color_hex(tone.pulse_rgb(), ps.alpha * shell_alpha));
                        dc_rt.DrawGeometry(&pulse_geo, &brush, ps.stroke_dip, None);
                    }
                }
            }

            // LAYER 4: Outset calibration lock reticles (inset: -7px)
            if let Some(ret) = self.reticles {
                let outer = shell_rect.inset(-7.0, -7.0);
                match ret.kind {
                    ReticleKind::JumpLock => {
                        let p = anim_progress(Some(ret.start), 0.0, 260.0, now).unwrap_or(1.0);
                        let e = EASE_OP.eval(p);
                        let s = lerp(1.22, 1.0, e);
                        draw_reticles_4corner(
                            &dc_rt,
                            &brush,
                            outer,
                            12.0,
                            2.0,
                            s,
                            e,
                            tone.signal_rgb(),
                        );
                        brush.SetColor(&color_hex(tone.signal_rgb(), 0.48 * e));
                        let cx = (outer.l + outer.r) * 0.5;
                        let cy = (outer.t + outer.b) * 0.5;
                        let sr = RectF::new(
                            cx - outer.w() * 0.5 * s,
                            cy - outer.h() * 0.5 * s,
                            cx + outer.w() * 0.5 * s,
                            cy + outer.h() * 0.5 * s,
                        );
                        dc_rt.DrawRectangle(&sr.to_d2d(), &brush, 1.0, None);
                    }
                    ReticleKind::DropPulse => {
                        if let Some(p) = anim_progress(Some(ret.start), 0.0, 260.0, now) {
                            let (op, s) = if p < 0.45 {
                                let e = EASE_OP.eval(p / 0.45);
                                (e, lerp(1.22, 1.0, e))
                            } else {
                                (((1.0 - p) / 0.55).clamp(0.0, 1.0), 1.0)
                            };
                            draw_reticles_4corner(
                                &dc_rt,
                                &brush,
                                outer,
                                12.0,
                                2.0,
                                s,
                                op,
                                tone.signal_rgb(),
                            );
                            brush.SetColor(&color_hex(tone.signal_rgb(), 0.48 * op));
                            let cx = (outer.l + outer.r) * 0.5;
                            let cy = (outer.t + outer.b) * 0.5;
                            let sr = RectF::new(
                                cx - outer.w() * 0.5 * s,
                                cy - outer.h() * 0.5 * s,
                                cx + outer.w() * 0.5 * s,
                                cy + outer.h() * 0.5 * s,
                            );
                            dc_rt.DrawRectangle(&sr.to_d2d(), &brush, 1.0, None);
                        }
                    }
                    ReticleKind::Expand => {
                        if let Some(p) = anim_progress(Some(ret.start), 80.0, 520.0, now) {
                            let (op, s) = if p < 0.42 {
                                let e = EASE_OP.eval(p / 0.42);
                                (e, lerp(1.24, 1.0, e))
                            } else if p < 0.78 {
                                (1.0, 1.0)
                            } else {
                                (((1.0 - p) / 0.22).clamp(0.0, 1.0), 1.0)
                            };
                            draw_reticles_4corner(
                                &dc_rt,
                                &brush,
                                outer,
                                12.0,
                                2.0,
                                s,
                                op,
                                tone.signal_rgb(),
                            );
                            brush.SetColor(&color_hex(tone.signal_rgb(), 0.48 * op));
                            let cx = (outer.l + outer.r) * 0.5;
                            let cy = (outer.t + outer.b) * 0.5;
                            let sr = RectF::new(
                                cx - outer.w() * 0.5 * s,
                                cy - outer.h() * 0.5 * s,
                                cx + outer.w() * 0.5 * s,
                                cy + outer.h() * 0.5 * s,
                            );
                            dc_rt.DrawRectangle(&sr.to_d2d(), &brush, 1.0, None);
                        }
                    }
                }
            }

            // LAYER 3.6: Persisted standby anchor tick when Expanded panel is temporarily clamped
            if self.view == ViewState::Expanded {
                let (sb_rc, _) = compute_docked_shell_rect(
                    self.monitor_work,
                    self.eff_dpi,
                    self.config.dock_edge,
                    self.config.dock_offset_dip,
                    dims.standby_w,
                    dims.standby_h,
                );
                let delta_px = if self.config.dock_edge.is_horizontal() {
                    (sb_rc.right - shell_rc.right).abs()
                } else {
                    (sb_rc.top - shell_rc.top).abs()
                };
                if delta_px > 2 {
                    let tick = match self.config.dock_edge {
                        DockEdge::Right => {
                            let cy = ((sb_rc.top + sb_rc.bottom) as f32 * 0.5 - shell_rc.top as f32) / scale;
                            let ty = (shell_rect.t + cy - 9.0).clamp(shell_rect.t + 4.0, shell_rect.b - 22.0);
                            RectF::new(shell_rect.r - 4.0, ty, shell_rect.r, ty + 18.0)
                        }
                        DockEdge::Left => {
                            let cy = ((sb_rc.top + sb_rc.bottom) as f32 * 0.5 - shell_rc.top as f32) / scale;
                            let ty = (shell_rect.t + cy - 9.0).clamp(shell_rect.t + 4.0, shell_rect.b - 22.0);
                            RectF::new(shell_rect.l, ty, shell_rect.l + 4.0, ty + 18.0)
                        }
                        DockEdge::Top => {
                            let cx = ((sb_rc.left + sb_rc.right) as f32 * 0.5 - shell_rc.left as f32) / scale;
                            let tx = (shell_rect.l + cx - 11.0).clamp(shell_rect.l + 4.0, shell_rect.r - 26.0);
                            RectF::new(tx, shell_rect.t, tx + 22.0, shell_rect.t + 4.0)
                        }
                        DockEdge::Bottom => {
                            let cx = ((sb_rc.left + sb_rc.right) as f32 * 0.5 - shell_rc.left as f32) / scale;
                            let tx = (shell_rect.l + cx - 11.0).clamp(shell_rect.l + 4.0, shell_rect.r - 26.0);
                            RectF::new(tx, shell_rect.b - 4.0, tx + 22.0, shell_rect.b)
                        }
                    };
                    brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
                    dc_rt.FillRectangle(&tick.to_d2d(), &brush);
                    brush.SetColor(&color_hex(COL_INK, 1.0));
                    dc_rt.DrawRectangle(&tick.inset(0.5, 0.5).to_d2d(), &brush, 1.0, None);
                }
            }

            dc_rt.EndDraw(None, None)
            }
        };

        if hr.is_ok() {
            let pt_dst = POINT {
                x: win_rc.left,
                y: win_rc.top,
            };
            let size = SIZE {
                cx: win_w_px,
                cy: win_h_px,
            };
            let pt_src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: 0, // AC_SRC_OVER
                BlendFlags: 0,
                SourceConstantAlpha: if is_detached_drag { 0 } else { 255 },
                AlphaFormat: 1, // AC_SRC_ALPHA
            };
            self.in_render = true;
            unsafe {
                let _ = UpdateLayeredWindow(
                    self.hwnd,
                    HDC::default(),
                    Some(&pt_dst),
                    Some(&size),
                    self.surface.mem_dc,
                    Some(&pt_src),
                    windows::Win32::Foundation::COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                );
            }
            self.in_render = false;
        }
    }

    fn anchor_view_rect(&self, inner: RectF, view_w: f32, view_h: f32) -> RectF {
        match self.config.dock_edge {
            DockEdge::Right => RectF::new(inner.r - view_w, inner.t, inner.r, inner.t + view_h),
            DockEdge::Left => RectF::new(inner.l, inner.t, inner.l + view_w, inner.t + view_h),
            DockEdge::Top => RectF::new(inner.r - view_w, inner.t, inner.r, inner.t + view_h),
            DockEdge::Bottom => RectF::new(inner.r - view_w, inner.b - view_h, inner.r, inner.b),
        }
    }

    fn draw_silent_view(
        &self,
        rt: &ID2D1DCRenderTarget,
        brush: &ID2D1SolidColorBrush,
        rect: RectF,
        now: Instant,
    ) {
        unsafe {
            brush.SetColor(&color_hex(COL_PAPER, 1.0));
            rt.FillRectangle(&rect.to_d2d(), brush);

            // 3px dark spine bolted to docked wall
            brush.SetColor(&color_hex(COL_GRAPHITE, 1.0));
            let spine = match self.config.dock_edge {
                DockEdge::Right => RectF::new(rect.r - 3.0, rect.t, rect.r, rect.b),
                DockEdge::Left => RectF::new(rect.l, rect.t, rect.l + 3.0, rect.b),
                DockEdge::Top => RectF::new(rect.l, rect.t, rect.r, rect.t + 3.0),
                DockEdge::Bottom => RectF::new(rect.l, rect.b - 3.0, rect.r, rect.b),
            };
            rt.FillRectangle(&spine.to_d2d(), brush);

            // 3 centered ticks
            brush.SetColor(&color_hex(COL_OUTLINE, 0.65));
            let cx = (rect.l + rect.r) * 0.5;
            let cy = (rect.t + rect.b) * 0.5;
            if self.config.dock_edge.is_horizontal() {
                let ty = if self.config.dock_edge == DockEdge::Top {
                    cy + 1.0
                } else {
                    cy - 2.0
                };
                for dx in [-12.0f32, 0.0, 12.0] {
                    rt.FillRectangle(
                        &D2D_RECT_F {
                            left: cx + dx - 4.0,
                            top: ty,
                            right: cx + dx + 4.0,
                            bottom: ty + 2.0,
                        },
                        brush,
                    );
                }
            } else {
                let tx = if self.config.dock_edge == DockEdge::Right {
                    cx - 2.0
                } else {
                    cx + 0.5
                };
                for dy in [-11.0f32, 0.0, 11.0] {
                    rt.FillRectangle(
                        &D2D_RECT_F {
                            left: tx,
                            top: cy + dy - 3.5,
                            right: tx + 2.0,
                            bottom: cy + dy + 3.5,
                        },
                        brush,
                    );
                }
            }

            // Top-edge anti-cross-screen dwell charge bar
            if self.config.dock_edge == DockEdge::Top {
                if let Some(ds) = self.dwell_start {
                    let dur = (self.config.top_dwell_ms as f32).max(1.0);
                    let ratio = (now.saturating_duration_since(ds).as_secs_f32() * 1000.0 / dur)
                        .clamp(0.0, 1.0);
                    brush.SetColor(&color_hex(COL_YELLOW, 1.0));
                    rt.FillRectangle(
                        &D2D_RECT_F {
                            left: rect.l,
                            top: rect.b - 2.0,
                            right: rect.l + rect.w() * ratio,
                            bottom: rect.b,
                        },
                        brush,
                    );
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_standby_view(
        &self,
        factory: &ID2D1Factory,
        rt: &ID2D1DCRenderTarget,
        brush: &ID2D1SolidColorBrush,
        rect: RectF,
        items: &[NotifItem],
        tone: ShellTone,
        now: Instant,
    ) {
        let clip_r = if let Some(p) = anim_progress(self.standby_retract_start, 0.0, 160.0, now) {
            Some(clip_rect_for_retract(rect, self.config.dock_edge, p))
        } else {
            anim_progress(self.standby_wake_start, 0.0, 180.0, now)
                .map(|p| clip_rect_for_wipe(rect, self.config.dock_edge, p))
        };

        let unread = items.iter().filter(|i| !i.read).count();
        let chev_shift = EASE_EMPH.eval(self.standby_hover_t);
        let sheen_p = anim_progress(self.standby_sheen, 0.0, 420.0, now);
        let rail_thick = if self.drag.phase() == DragPhase::Rail {
            5.0
        } else {
            3.0
        };
        let fmts = StandbyTextFormats {
            v_count: &self.fmt_standby_v_count,
            h_count: &self.fmt_standby_h_count,
            code: &self.fmt_standby_code,
            kicker: &self.fmt_mono_kicker,
            chevron: &self.fmt_chevron,
            chevron_sm: &self.fmt_chevron_sm,
        };

        unsafe {
            if let Some(cr) = clip_r {
                rt.PushAxisAlignedClip(&cr.to_d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }
            draw_standby_content(
                factory,
                rt,
                brush,
                &fmts,
                rect,
                self.config.dock_edge,
                unread,
                tone,
                standby_caution_label(items),
                rail_thick,
                chev_shift,
                sheen_p,
            );
            if clip_r.is_some() {
                rt.PopAxisAlignedClip();
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_peek_view(
        &mut self,
        factory: &ID2D1Factory,
        rt: &ID2D1DCRenderTarget,
        brush: &ID2D1SolidColorBrush,
        rect: RectF,
        shell_rect: RectF,
        items: &[NotifItem],
        tone: ShellTone,
        now: Instant,
    ) {
        let is_left = self.config.dock_edge == DockEdge::Left;
        let to_hit = |r: RectF| r.offset(-shell_rect.l, -shell_rect.t);

        let item = self
            .peek_item_key
            .as_deref()
            .and_then(|k| items.iter().find(|i| i.key == k))
            .or_else(|| items.iter().find(|i| !i.read))
            .or_else(|| items.first());
        let Some(item) = item else {
            return;
        };

        let bg = if tone == ShellTone::Caution {
            COL_PAPER_CAUTION
        } else {
            COL_PAPER_BRIGHT
        };
        let meta_bg = if tone == ShellTone::Caution {
            COL_PAPER_CAUTION_META
        } else {
            COL_PAPER
        };

        let wake_hz = anim_progress(self.wake_start, 100.0, 280.0, now);
        let wake_body = anim_progress(self.wake_start, 130.0, 340.0, now);
        let wake_prog = anim_progress(self.wake_start, 200.0, 400.0, now);

        unsafe {
            brush.SetColor(&color_hex(bg, 1.0));
            rt.FillRectangle(&rect.to_d2d(), brush);
            draw_grid_bg(rt, brush, rect, 20.0);

            // 5px semantic rail
            let rail = if is_left {
                RectF::new(rect.r - 5.0, rect.t, rect.r, rect.b)
            } else {
                RectF::new(rect.l, rect.t, rect.l + 5.0, rect.b)
            };
            brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
            rt.FillRectangle(&rail.to_d2d(), brush);

            // Meta bar (30px)
            let meta_rect = RectF::new(rect.l, rect.t, rect.r, rect.t + PEEK_META_H);
            brush.SetColor(&color_hex(meta_bg, 1.0));
            rt.FillRectangle(&meta_rect.to_d2d(), brush);
            brush.SetColor(&color_hex(COL_HAIRLINE_SOFT, 1.0));
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: meta_rect.l,
                    top: meta_rect.b - 1.0,
                    right: meta_rect.r,
                    bottom: meta_rect.b,
                },
                brush,
            );

            // Unified slanted dark control bay (110px): draw hazard first, then opaque metric trapezoid on top (0 ID2D1Layer)
            let bay_w = 110.0;
            let bay_rect = if is_left {
                RectF::new(meta_rect.l, meta_rect.t, meta_rect.l + bay_w, meta_rect.b)
            } else {
                RectF::new(meta_rect.r - bay_w, meta_rect.t, meta_rect.r, meta_rect.b)
            };
            let hz_rect = if is_left {
                RectF::new(bay_rect.l, bay_rect.t, bay_rect.l + 30.0, bay_rect.b)
            } else {
                RectF::new(bay_rect.r - 30.0, bay_rect.t, bay_rect.r, bay_rect.b)
            };
            let hz_wipe = wake_hz.map(|p| clip_rect_for_wipe(hz_rect, if self.fx_side == FxSide::Left { DockEdge::Left } else { DockEdge::Right }, p));
            if let Some(hw) = hz_wipe {
                rt.PushAxisAlignedClip(&hw.to_d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }
            draw_hazard_stripes(factory, rt, brush, hz_rect, tone, is_left);
            if hz_wipe.is_some() {
                rt.PopAxisAlignedClip();
            }

            let tc_pts = if is_left {
                [
                    D2D_POINT_2F { x: bay_rect.l + 20.0, y: bay_rect.t },
                    D2D_POINT_2F { x: bay_rect.r - 10.0, y: bay_rect.t },
                    D2D_POINT_2F { x: bay_rect.r, y: bay_rect.b },
                    D2D_POINT_2F { x: bay_rect.l + 30.0, y: bay_rect.b },
                ]
            } else {
                [
                    D2D_POINT_2F { x: bay_rect.l + 10.0, y: bay_rect.t },
                    D2D_POINT_2F { x: bay_rect.r - 20.0, y: bay_rect.t },
                    D2D_POINT_2F { x: bay_rect.r - 30.0, y: bay_rect.b },
                    D2D_POINT_2F { x: bay_rect.l, y: bay_rect.b },
                ]
            };
            if let Some(bgeo) = create_polygon_geo(factory, &tc_pts) {
                brush.SetColor(&color_hex(COL_GRAPHITE, 1.0));
                rt.FillGeometry(&bgeo, brush, None);
            }

            // Merged timer + close button (80px)
            let tc_rect = if is_left {
                RectF::new(bay_rect.l + 30.0, bay_rect.t, bay_rect.r, bay_rect.b)
            } else {
                RectF::new(bay_rect.l, bay_rect.t, bay_rect.r - 30.0, bay_rect.b)
            };
            self.peek_close_hit = to_hit(tc_rect);
            let is_locked = self.peek_locked_label == Some("LOCK");
            let is_hold = !is_locked && self.peek_hover_hold && self.config.peek_auto_hide;
            let is_pinned = !is_locked && !self.config.peek_auto_hide;
            let close_h = if is_locked { 0.0 } else { self.peek_close_hover_t };

            if is_locked {
                if let Some(bgeo) = create_polygon_geo(factory, &tc_pts) {
                    brush.SetColor(&color_hex(COL_YELLOW, 1.0));
                    rt.FillGeometry(&bgeo, brush, None);
                }
            } else if close_h > 0.01 {
                if let Some(bgeo) = create_polygon_geo(factory, &tc_pts) {
                    brush.SetColor(&color_hex(COL_INK, close_h));
                    rt.FillGeometry(&bgeo, brush, None);
                }
                if let Some(sp) = anim_progress(self.peek_close_sheen, 0.0, 380.0, now) {
                    draw_sheen_105(rt, tc_rect, sp, 0.24);
                }
            }
            if is_hold || close_h > 0.01 {
                let bar_scale = if is_hold { 1.0 } else { EASE_EMPH.eval(close_h) };
                let bar_rgb = if is_hold { COL_YELLOW } else { tone.signal_rgb() };
                let bw = tc_rect.w() * bar_scale;
                let bl = if is_left { tc_rect.r - bw } else { tc_rect.l };
                brush.SetColor(&color_hex(bar_rgb, 1.0));
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: bl,
                        top: tc_rect.b - 2.0,
                        right: bl + bw,
                        bottom: tc_rect.b,
                    },
                    brush,
                );
            }

            let tc_label = if is_locked {
                "LOCK".to_string()
            } else if close_h > 0.45 {
                "× 关闭".to_string()
            } else if is_pinned {
                "PIN · ×".to_string()
            } else if is_hold {
                "HOLD · ×".to_string()
            } else {
                format!("{:.1}s · ×", self.peek_remaining_ms / 1000.0)
            };
            let tc_fg = if is_locked {
                COL_INK
            } else if close_h > 0.45 {
                tone.signal_rgb()
            } else if is_hold {
                COL_YELLOW
            } else if is_pinned {
                if tone == ShellTone::Caution {
                    COL_YELLOW
                } else {
                    COL_BLUE_BRIGHT
                }
            } else {
                COL_PAPER
            };
            let tcw: Vec<u16> = tc_label.encode_utf16().collect();
            brush.SetColor(&color_hex(tc_fg, 1.0));
            rt.DrawText(
                &tcw,
                &self.fmt_peek_timer,
                &tc_rect.to_d2d(),
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );

            // Dot + Code + Time
            let code_txt = match item.kind {
                NotifKind::Approval => "CAUTION // 待审批",
                NotifKind::Question => "CAUTION // 待回答",
                NotifKind::Finished => "RI // 已完成",
                NotifKind::ManualUnread => "RI // 标为未读",
                NotifKind::Other => "RI // 通知",
            };
            let rel = format_relative_time(item.arrival_unix_secs, Utc::now().timestamp());
            let rel_w: Vec<u16> = rel.encode_utf16().collect();
            let code_w: Vec<u16> = code_txt.encode_utf16().collect();
            let dot_y = (meta_rect.t + meta_rect.b) * 0.5 - 3.0;
            if is_left {
                brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: meta_rect.r - 17.0,
                        top: dot_y,
                        right: meta_rect.r - 11.0,
                        bottom: dot_y + 6.0,
                    },
                    brush,
                );
                brush.SetColor(&color_hex(tone.signal_text_rgb(), 1.0));
                rt.DrawText(
                    &code_w,
                    &self.fmt_mono_code_r,
                    &D2D_RECT_F {
                        left: bay_rect.r + 48.0,
                        top: meta_rect.t,
                        right: meta_rect.r - 22.0,
                        bottom: meta_rect.b,
                    },
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
                brush.SetColor(&color_hex(COL_META, 1.0));
                rt.DrawText(
                    &rel_w,
                    &self.fmt_time_l,
                    &D2D_RECT_F {
                        left: bay_rect.r + 4.0,
                        top: meta_rect.t,
                        right: bay_rect.r + 48.0,
                        bottom: meta_rect.b,
                    },
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            } else {
                brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: meta_rect.l + 11.0,
                        top: dot_y,
                        right: meta_rect.l + 17.0,
                        bottom: dot_y + 6.0,
                    },
                    brush,
                );
                brush.SetColor(&color_hex(tone.signal_text_rgb(), 1.0));
                rt.DrawText(
                    &code_w,
                    &self.fmt_mono_code,
                    &D2D_RECT_F {
                        left: meta_rect.l + 22.0,
                        top: meta_rect.t,
                        right: bay_rect.l - 48.0,
                        bottom: meta_rect.b,
                    },
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
                brush.SetColor(&color_hex(COL_META, 1.0));
                rt.DrawText(
                    &rel_w,
                    &self.fmt_time,
                    &D2D_RECT_F {
                        left: bay_rect.l - 48.0,
                        top: meta_rect.t,
                        right: bay_rect.l - 4.0,
                        bottom: meta_rect.b,
                    },
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }

            // Body area
            let body_top = meta_rect.b;
            let actions_top = rect.b - PEEK_PROGRESS_H - PEEK_ACTIONS_H;
            let body_rect = RectF::new(rect.l, body_top, rect.r, actions_top);
            self.peek_body_hit = to_hit(body_rect);

            let body_retract = anim_progress(self.peek_body_retract_start, 0.0, 110.0, now);
            let br_clip = body_retract.map(|p| clip_rect_for_retract(body_rect, self.config.dock_edge, p));
            if let Some(bc) = br_clip {
                rt.PushAxisAlignedClip(&bc.to_d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }

            let content_pad_l = if is_left { 7.0 } else { 10.0 };
            let content_pad_r = if is_left { 10.0 } else { 7.0 };
            let content_rect = RectF::new(
                body_rect.l + content_pad_l,
                body_rect.t + 5.0,
                body_rect.r - content_pad_r,
                body_rect.b - 6.0,
            );
            let (wx_off, wy_op) = if let Some(wp) = wake_body {
                let e = EASE_OP.eval(wp);
                let dx = if self.fx_side == FxSide::Left { -22.0 } else { 22.0 } * (1.0 - e);
                (dx, e)
            } else {
                (0.0, 1.0)
            };
            let text_box = content_rect.inset(6.0, 4.0).offset(wx_off, 0.0);

            if let Some((tl, th)) = self.make_layout(&item.title, &self.fmt_peek_title, text_box.w(), 38.0) {
                brush.SetColor(&color_hex(COL_TEXT, wy_op));
                rt.DrawTextLayout(
                    D2D_POINT_2F { x: text_box.l, y: text_box.t },
                    &tl,
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                );
                let ty_end = text_box.t + th.clamp(17.0, 38.0) + 4.0;
                if !item.body.is_empty() {
                    if item.kind == NotifKind::Approval {
                        let strip_h = (text_box.b - ty_end).max(16.0);
                        let strip_r = RectF::new(text_box.l, ty_end, text_box.r, ty_end + strip_h);
                        brush.SetColor(&color_hex(COL_INK, 0.06 * wy_op));
                        rt.FillRectangle(&strip_r.to_d2d(), brush);
                        brush.SetColor(&color_hex(0x202428, wy_op));
                        let bar = if is_left {
                            RectF::new(strip_r.r - 2.0, strip_r.t, strip_r.r, strip_r.b)
                        } else {
                            RectF::new(strip_r.l, strip_r.t, strip_r.l + 2.0, strip_r.b)
                        };
                        rt.FillRectangle(&bar.to_d2d(), brush);
                        if let Some((bl, _)) = self.make_layout(
                            &item.body,
                            &self.fmt_cmd_strip,
                            (strip_r.w() - 12.0).max(40.0),
                            (strip_r.h() - 4.0).max(12.0),
                        ) {
                            brush.SetColor(&color_hex(0x283037, wy_op));
                            rt.DrawTextLayout(
                                D2D_POINT_2F {
                                    x: strip_r.l + 6.0,
                                    y: strip_r.t + 3.0,
                                },
                                &bl,
                                brush,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            );
                        }
                    } else if let Some((bl, _)) = self.make_layout(
                        &item.body,
                        &self.fmt_peek_body,
                        text_box.w(),
                        (text_box.b - ty_end).max(14.0),
                    ) {
                        brush.SetColor(&color_hex(COL_BODY, wy_op));
                        rt.DrawTextLayout(
                            D2D_POINT_2F { x: text_box.l, y: ty_end },
                            &bl,
                            brush,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        );
                    }
                }
            }

            // 7x7px 4-corner hover reticles strictly inside .peek-body-content
            if self.peek_body_hover_t > 0.01 {
                let re = EASE_EMPH.eval(self.peek_body_hover_t);
                draw_reticles_4corner(
                    rt,
                    brush,
                    content_rect,
                    7.0,
                    1.5,
                    lerp(0.92, 1.0, re),
                    0.9 * re,
                    COL_INK,
                );
                // Hover chip: ↵ 直达
                let chip_w = 56.0;
                let chip = if is_left {
                    RectF::new(body_rect.l + 8.0, body_rect.b - 21.0, body_rect.l + 8.0 + chip_w, body_rect.b - 6.0)
                } else {
                    RectF::new(body_rect.r - 8.0 - chip_w, body_rect.b - 21.0, body_rect.r - 8.0, body_rect.b - 6.0)
                };
                brush.SetColor(&color_hex(COL_PAPER, re));
                rt.FillRectangle(&chip.to_d2d(), brush);
                brush.SetColor(&color_hex(COL_HAIRLINE, re));
                rt.DrawRectangle(&chip.to_d2d(), brush, 1.0, None);
                let hw: Vec<u16> = "↵ 直达".encode_utf16().collect();
                brush.SetColor(&color_hex(tone.signal_text_rgb(), re));
                rt.DrawText(
                    &hw,
                    &self.fmt_mono_kicker_c,
                    &chip.to_d2d(),
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }
            if let Some(sp) = anim_progress(self.peek_body_sheen, 0.0, 420.0, now) {
                draw_sheen_105(rt, body_rect, sp, 0.6);
            }
            if br_clip.is_some() {
                rt.PopAxisAlignedClip();
            }

            // Actions bar (28px)
            let act_rect = RectF::new(rect.l, actions_top, rect.r, actions_top + PEEK_ACTIONS_H);
            brush.SetColor(&color_hex(COL_RECESSED, 1.0));
            rt.FillRectangle(&act_rect.to_d2d(), brush);
            brush.SetColor(&color_hex(COL_HAIRLINE_SOFT, 1.0));
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: act_rect.l,
                    top: act_rect.t,
                    right: act_rect.r,
                    bottom: act_rect.t + 1.0,
                },
                brush,
            );

            let exp_label = format!("展开全部 ({}) ▸", items.len());
            let (read_btn_r, exp_btn_r, div_x) = compute_peek_action_rects(act_rect, is_left);
            self.peek_read_hit = to_hit(read_btn_r);
            self.peek_expand_hit = to_hit(exp_btn_r);

            // 1px vertical center divider drawn before wipes so dark hover overtakes it cleanly
            brush.SetColor(&color_hex(COL_HAIRLINE_SOFT, 1.0));
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: div_x - 0.5,
                    top: act_rect.t + 1.0,
                    right: div_x + 0.5,
                    bottom: act_rect.b,
                },
                brush,
            );

            let guard_active = self.is_peek_dblclick_guard_active_now();
            let peek_hit_now = if self.pointer_inside_shell && !self.busy_lock {
                if guard_active {
                    HitTarget::PeekBody
                } else {
                    self.hit_test_dip(self.hover_x, self.hover_y)
                }
            } else {
                HitTarget::None
            };
            let read_hov_e = if self.reduced_motion {
                if peek_hit_now == HitTarget::PeekRead { 1.0 } else { 0.0 }
            } else {
                EASE_EMPH.eval(self.peek_read_hover_t)
            };
            let exp_hov_e = if self.reduced_motion {
                if peek_hit_now == HitTarget::PeekExpand { 1.0 } else { 0.0 }
            } else {
                EASE_EMPH.eval(self.peek_expand_hover_t)
            };

            draw_dark_wipe_rect_button(
                rt,
                brush,
                &self.fmt_mono_btn,
                read_btn_r,
                "✓ 已读",
                read_hov_e,
                COL_TEXT,
                COL_PAPER,
                COL_INK,
                1.0,
            );

            let exp_hover_fg = match tone {
                ShellTone::Caution => COL_YELLOW,
                ShellTone::Unread => COL_BLUE_BRIGHT,
                ShellTone::Standby => COL_PAPER,
            };
            draw_dark_wipe_rect_button(
                rt,
                brush,
                &self.fmt_mono_btn,
                exp_btn_r,
                &exp_label,
                exp_hov_e,
                tone.signal_text_rgb(),
                exp_hover_fg,
                COL_INK,
                1.0,
            );

            // Overlay confirmation ribbon on peek actions bar
            if let Some(rib) = &self.peek_ribbon {
                let p = if self.reduced_motion {
                    1.0
                } else {
                    (now.saturating_duration_since(rib.start).as_secs_f32() * 1000.0 / 220.0)
                        .clamp(0.0, 1.0)
                };
                let rfmt = if is_left { &self.fmt_ribbon_r } else { &self.fmt_ribbon };
                draw_jump_ribbon(factory, rt, brush, rfmt, act_rect, p, is_left, &rib.text, rib.text_rgb);
            }

            // 4px segmented progress track
            let prog_rect = RectF::new(rect.l, rect.b - PEEK_PROGRESS_H, rect.r, rect.b);
            let pw_clip = wake_prog.map(|p| clip_rect_for_wipe(prog_rect, if self.fx_side == FxSide::Left { DockEdge::Left } else { DockEdge::Right }, p));
            if let Some(pw) = pw_clip {
                rt.PushAxisAlignedClip(&pw.to_d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }
            brush.SetColor(&color_hex(COL_INK, 0.16));
            rt.FillRectangle(&prog_rect.to_d2d(), brush);
            let ratio = if !self.config.peek_auto_hide {
                1.0
            } else {
                (self.peek_remaining_ms / PEEK_DURATION_MS).clamp(0.0, 1.0)
            };
            let fill_w = prog_rect.w() * ratio;
            let fill_rect = if is_left {
                RectF::new(prog_rect.r - fill_w, prog_rect.t, prog_rect.r, prog_rect.b)
            } else {
                RectF::new(prog_rect.l, prog_rect.t, prog_rect.l + fill_w, prog_rect.b)
            };
            let fill_rgb = if is_hold || is_locked {
                COL_YELLOW
            } else {
                tone.signal_rgb()
            };
            brush.SetColor(&color_hex(fill_rgb, 1.0));
            rt.FillRectangle(&fill_rect.to_d2d(), brush);

            // Segmented dividers (16px solid, 2px dark gap)
            brush.SetColor(&color_hex(COL_INK, 0.48));
            let mut sx = prog_rect.l + 16.0;
            while sx < prog_rect.r {
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: sx,
                        top: prog_rect.t,
                        right: (sx + 2.0).min(prog_rect.r),
                        bottom: prog_rect.b,
                    },
                    brush,
                );
                sx += 18.0;
            }
            if pw_clip.is_some() {
                rt.PopAxisAlignedClip();
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_expanded_view(
        &mut self,
        factory: &ID2D1Factory,
        rt: &ID2D1DCRenderTarget,
        brush: &ID2D1SolidColorBrush,
        rect: RectF,
        shell_rect: RectF,
        items: &[NotifItem],
        tone: ShellTone,
        now: Instant,
    ) {
        let is_left = self.config.dock_edge == DockEdge::Left;
        let is_bottom = self.config.dock_edge == DockEdge::Bottom;
        let to_hit = |r: RectF| r.offset(-shell_rect.l, -shell_rect.t);

        // Layout order reversed on Bottom dock so header stays bolted to taskbar edge!
        let (header_r, list_wrap_r, toolbar_r, footer_r) = if is_bottom {
            let f = RectF::new(rect.l, rect.t, rect.r, rect.t + EXP_FOOTER_H);
            let t = RectF::new(rect.l, f.b, rect.r, f.b + EXP_TOOLBAR_H);
            let h = RectF::new(rect.l, rect.b - EXP_HEADER_H, rect.r, rect.b);
            let l = RectF::new(rect.l, t.b, rect.r, h.t);
            (h, l, t, f)
        } else {
            let h = RectF::new(rect.l, rect.t, rect.r, rect.t + EXP_HEADER_H);
            let f = RectF::new(rect.l, rect.b - EXP_FOOTER_H, rect.r, rect.b);
            let t = RectF::new(rect.l, f.t - EXP_TOOLBAR_H, rect.r, f.t);
            let l = RectF::new(rect.l, h.b, rect.r, t.t);
            (h, l, t, f)
        };

        self.exp_header_hit = to_hit(header_r);
        let fx_edge = if self.fx_side == FxSide::Left {
            DockEdge::Left
        } else {
            DockEdge::Right
        };
        let wake_bay = anim_progress(self.wake_start, 100.0, 280.0, now);
        let wake_title = anim_progress(self.wake_start, 130.0, 340.0, now);
        let wake_toolbar = anim_progress(self.wake_start, 110.0, 320.0, now);
        let wake_footer = anim_progress(self.wake_start, 130.0, 340.0, now);

        unsafe {
            // === Band 1: Whole-Header Collapse Trigger (48px) ===
            let hh = EASE_EMPH.eval(self.exp_header_hover_t);
            let header_bg = if tone == ShellTone::Caution {
                lerp_rgb(COL_PAPER_CAUTION, 0xFFF4BE, hh)
            } else {
                lerp_rgb(COL_PAPER, 0xFAFBF8, hh)
            };
            brush.SetColor(&color_hex(header_bg, 1.0));
            rt.FillRectangle(&header_r.to_d2d(), brush);

            // Widening left/right semantic rail (4px -> 7px on hover)
            let rail_w = lerp(4.0, 7.0, hh);
            let rail_r = if is_left {
                RectF::new(header_r.r - rail_w, header_r.t, header_r.r, header_r.b)
            } else {
                RectF::new(header_r.l, header_r.t, header_r.l + rail_w, header_r.b)
            };
            brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
            rt.FillRectangle(&rail_r.to_d2d(), brush);

            // Title wrap
            let bay_w = 112.0;
            let title_wrap_r = if is_left {
                RectF::new(header_r.l + bay_w, header_r.t, header_r.r - rail_w, header_r.b)
            } else {
                RectF::new(header_r.l + rail_w, header_r.t, header_r.r - bay_w, header_r.b)
            };
            if let Some(sp) = anim_progress(self.exp_header_sheen, 0.0, 420.0, now) {
                draw_sheen_105(rt, title_wrap_r, sp, 0.65);
            }

            let (twx, twop) = if let Some(wp) = wake_title {
                let e = EASE_OP.eval(wp);
                let dx = if self.fx_side == FxSide::Left { -22.0 } else { 22.0 } * (1.0 - e);
                (dx, e)
            } else {
                (0.0, 1.0)
            };
            let title_shift_x = if is_left { -hh * 2.0 } else { hh * 2.0 };
            let inner_l = title_wrap_r.l + if is_left { 9.0 } else { 10.0 } + twx;
            let inner_r = title_wrap_r.r - if is_left { 10.0 } else { 9.0 } + twx;

            // Kicker row: PATS // NOTIF + inline collapse cue (收起 ›)
            let kicker_y = title_wrap_r.t + 7.0;
            let kicker_b = kicker_y + 15.0;
            let cue_w = lerp(14.0, 44.0, hh);
            let cue_r = if is_left {
                RectF::new(inner_l, kicker_y, inner_l + cue_w, kicker_b)
            } else {
                RectF::new(inner_r - cue_w, kicker_y, inner_r, kicker_b)
            };
            if hh > 0.05 {
                let cue_geo = create_single_chamfer_geo(
                    factory,
                    cue_r,
                    if is_left { ChamferCorner::TopLeft } else { ChamferCorner::TopRight },
                    4.0,
                );
                if let Some(cg) = cue_geo {
                    brush.SetColor(&color_hex(COL_INK, hh));
                    rt.FillGeometry(&cg, brush, None);
                }
            }
            let cue_txt = if hh > 0.45 {
                if is_left {
                    format!("{} 收起", self.config.dock_edge.close_chevron())
                } else {
                    format!("收起 {}", self.config.dock_edge.close_chevron())
                }
            } else {
                self.config.dock_edge.close_chevron().to_string()
            };
            let ctw: Vec<u16> = cue_txt.encode_utf16().collect();
            brush.SetColor(&color_hex(
                if hh > 0.45 { tone.signal_rgb() } else { COL_META },
                lerp(0.58, 1.0, hh) * twop,
            ));
            rt.DrawText(
                &ctw,
                &self.fmt_mono_kicker_c,
                &cue_r.to_d2d(),
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );

            let dot_y = kicker_y + 4.5;
            if is_left {
                brush.SetColor(&color_hex(tone.signal_rgb(), twop));
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: inner_r - 6.0,
                        top: dot_y,
                        right: inner_r,
                        bottom: dot_y + 6.0,
                    },
                    brush,
                );
                let kw: Vec<u16> = "PATS // NOTIF".encode_utf16().collect();
                brush.SetColor(&color_hex(COL_META, twop));
                rt.DrawText(
                    &kw,
                    &self.fmt_mono_kicker_r,
                    &D2D_RECT_F {
                        left: cue_r.r + 3.0,
                        top: kicker_y,
                        right: inner_r - 11.0,
                        bottom: kicker_b,
                    },
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            } else {
                brush.SetColor(&color_hex(tone.signal_rgb(), twop));
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: inner_l,
                        top: dot_y,
                        right: inner_l + 6.0,
                        bottom: dot_y + 6.0,
                    },
                    brush,
                );
                let kw: Vec<u16> = "PATS // NOTIF".encode_utf16().collect();
                brush.SetColor(&color_hex(COL_META, twop));
                rt.DrawText(
                    &kw,
                    &self.fmt_mono_kicker,
                    &D2D_RECT_F {
                        left: inner_l + 11.0,
                        top: kicker_y,
                        right: cue_r.l - 3.0,
                        bottom: kicker_b,
                    },
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }

            // Panel command serif title: 反重力通知
            let ptitle: Vec<u16> = "反重力通知".encode_utf16().collect();
            let _ = if is_left {
                self.fmt_command_title.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)
            } else {
                self.fmt_command_title.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)
            };
            brush.SetColor(&color_hex(COL_TEXT, twop));
            rt.DrawText(
                &ptitle,
                &self.fmt_command_title,
                &D2D_RECT_F {
                    left: inner_l + title_shift_x,
                    top: kicker_b + 1.0,
                    right: inner_r + title_shift_x,
                    bottom: header_r.b - 6.0,
                },
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );

            // Slanted dark graphite counter bay (112px): draw hazard first, then opaque metric trapezoid on top (0 ID2D1Layer)
            let bay_r = if is_left {
                RectF::new(header_r.l, header_r.t, header_r.l + bay_w, header_r.b)
            } else {
                RectF::new(header_r.r - bay_w, header_r.t, header_r.r, header_r.b)
            };
            let bay_wipe = wake_bay.map(|p| clip_rect_for_wipe(bay_r, fx_edge, p));
            if let Some(bwc) = bay_wipe {
                rt.PushAxisAlignedClip(&bwc.to_d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }
            let hz_rect = if is_left {
                RectF::new(bay_r.l, bay_r.t, bay_r.l + 34.0, bay_r.b)
            } else {
                RectF::new(bay_r.r - 34.0, bay_r.t, bay_r.r, bay_r.b)
            };
            draw_hazard_stripes(factory, rt, brush, hz_rect, tone, is_left);

            let bay_pts = if is_left {
                [
                    D2D_POINT_2F { x: bay_r.l + 20.0, y: bay_r.t },
                    D2D_POINT_2F { x: bay_r.r - 14.0, y: bay_r.t },
                    D2D_POINT_2F { x: bay_r.r, y: bay_r.b },
                    D2D_POINT_2F { x: bay_r.l + 34.0, y: bay_r.b },
                ]
            } else {
                [
                    D2D_POINT_2F { x: bay_r.l + 14.0, y: bay_r.t },
                    D2D_POINT_2F { x: bay_r.r - 20.0, y: bay_r.t },
                    D2D_POINT_2F { x: bay_r.r - 34.0, y: bay_r.b },
                    D2D_POINT_2F { x: bay_r.l, y: bay_r.b },
                ]
            };
            if let Some(bgeo) = create_polygon_geo(factory, &bay_pts) {
                let bay_bg = lerp_rgb(COL_GRAPHITE, 0x252B33, hh);
                brush.SetColor(&color_hex(bay_bg, 1.0));
                rt.FillGeometry(&bgeo, brush, None);
            }

            let unread_val = if let Some(ca) = self.count_anim {
                ca.value(now).round().max(0.0) as usize
            } else {
                items.iter().filter(|i| !i.read).count()
            };
            let num_str = format!("{:02}", unread_val.min(99));
            let num_rgb = if tone == ShellTone::Standby {
                0xDCE2E8
            } else {
                tone.signal_rgb()
            };
            let (lbl_txt, lbl_rgb) = match tone {
                ShellTone::Caution => ("CAUTION", COL_YELLOW),
                ShellTone::Unread => ("UNREAD", COL_BLUE_BRIGHT),
                ShellTone::Standby => ("STANDBY", 0xB4BEC6),
            };
            let metric_r = if is_left {
                RectF::new(bay_r.l + 36.0, bay_r.t + 6.0, bay_r.r - 16.0, bay_r.b - 6.0)
            } else {
                RectF::new(bay_r.l + 18.0, bay_r.t + 6.0, bay_r.r - 36.0, bay_r.b - 6.0)
            };
            let _ = if is_left {
                self.fmt_bay_num.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)
            } else {
                self.fmt_bay_num.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)
            };
            let _ = if is_left {
                self.fmt_bay_label.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)
            } else {
                self.fmt_bay_label.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)
            };
            let nw: Vec<u16> = num_str.encode_utf16().collect();
            brush.SetColor(&color_hex(num_rgb, 1.0));
            rt.DrawText(
                &nw,
                &self.fmt_bay_num,
                &D2D_RECT_F {
                    left: metric_r.l,
                    top: metric_r.t,
                    right: metric_r.r,
                    bottom: metric_r.t + 22.0,
                },
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
            let lw: Vec<u16> = lbl_txt.encode_utf16().collect();
            brush.SetColor(&color_hex(lbl_rgb, 1.0));
            rt.DrawText(
                &lw,
                &self.fmt_bay_label,
                &D2D_RECT_F {
                    left: metric_r.l,
                    top: metric_r.t + 23.0,
                    right: metric_r.r,
                    bottom: metric_r.b,
                },
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );

            if bay_wipe.is_some() {
                rt.PopAxisAlignedClip();
            }

            // Header hairline divider & hover signal bar
            let hdiv_y = if is_bottom { header_r.t } else { header_r.b - 1.0 };
            brush.SetColor(&color_hex(COL_HAIRLINE, 1.0));
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: header_r.l,
                    top: hdiv_y,
                    right: header_r.r,
                    bottom: hdiv_y + 1.0,
                },
                brush,
            );
            if hh > 0.01 {
                let bw = header_r.w() * hh;
                let bl = if is_left { header_r.r - bw } else { header_r.l };
                let bar_y = if is_bottom { header_r.t } else { header_r.b - 2.5 };
                brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: bl,
                        top: bar_y,
                        right: bl + bw,
                        bottom: bar_y + 2.5,
                    },
                    brush,
                );
            }

            // === Band 3: Scrollable Card List + fixed PATS watermark ===
            brush.SetColor(&color_hex(COL_CANVAS, 1.0));
            rt.FillRectangle(&list_wrap_r.to_d2d(), brush);
            draw_grid_bg(rt, brush, list_wrap_r, 20.0);

            // Faint fixed PATS watermark
            let wm_rect = if is_left {
                RectF::new(list_wrap_r.l + 6.0, list_wrap_r.b - 48.0, list_wrap_r.l + 140.0, list_wrap_r.b + 4.0)
            } else {
                RectF::new(list_wrap_r.r - 140.0, list_wrap_r.b - 48.0, list_wrap_r.r - 6.0, list_wrap_r.b + 4.0)
            };
            let _ = if is_left {
                self.fmt_watermark.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)
            } else {
                self.fmt_watermark.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)
            };
            let wmw: Vec<u16> = "PATS".encode_utf16().collect();
            brush.SetColor(&color_hex(COL_INK, 0.035));
            rt.DrawText(
                &wmw,
                &self.fmt_watermark,
                &wm_rect.to_d2d(),
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );

            // Optional copy toast strip
            let mut eff_list_r = list_wrap_r;
            if let Some(toast) = &self.toast_text {
                let tr = RectF::new(list_wrap_r.l, list_wrap_r.t, list_wrap_r.r, list_wrap_r.t + 22.0);
                brush.SetColor(&color_hex(0xE6F4EA, 1.0));
                rt.FillRectangle(&tr.to_d2d(), brush);
                brush.SetColor(&color_hex(COL_GREEN, 1.0));
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: tr.l,
                        top: tr.b - 1.0,
                        right: tr.r,
                        bottom: tr.b,
                    },
                    brush,
                );
                let tw: Vec<u16> = toast.encode_utf16().collect();
                brush.SetColor(&color_hex(0x15803D, 1.0));
                rt.DrawText(
                    &tw,
                    &self.fmt_toast,
                    &tr.to_d2d(),
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
                eff_list_r.t += 22.0;
            }

            // Axis-aligned clip enforces overflow-x: hidden!
            rt.PushAxisAlignedClip(&eff_list_r.to_d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);

            let card_w = (eff_list_r.w() - EXP_LIST_PAD * 2.0).max(120.0);
            let card_x = eff_list_r.l + EXP_LIST_PAD;
            let text_w = (card_w - 31.0).max(80.0); // 1+11+8+1+...
            let width_key = text_w.round() as i32;
            let now_secs = Utc::now().timestamp();

            // Populate/reuse cached DirectWrite card layouts & heights (eliminates per-frame text shaping!)
            let mut built_h: Vec<f32> = Vec::with_capacity(items.len());
            let mut total_content_h = EXP_LIST_PAD * 2.0;
            for item in items {
                let needs_rebuild = match self.card_layout_cache.get(&item.key) {
                    Some(c) => {
                        c.width_key != width_key
                            || c.kind != item.kind
                            || c.title != item.title
                            || c.body != item.body
                    }
                    None => true,
                };
                if needs_rebuild {
                    let is_appr = item.kind == NotifKind::Approval;
                    let title_layout = self
                        .make_layout(&item.title, &self.fmt_card_title, text_w, 18.0)
                        .map(|(l, _)| l);
                    let (body_layout, body_h) = if item.body.is_empty() {
                        (None, 0.0f32)
                    } else if is_appr {
                        match self.make_layout(
                            &item.body,
                            &self.fmt_cmd_strip,
                            (text_w - 14.0).max(40.0),
                            30.0,
                        ) {
                            Some((l, h)) => (Some(l), h.clamp(14.0, 30.0) + 6.0),
                            None => (None, 20.0),
                        }
                    } else {
                        match self.make_layout(&item.body, &self.fmt_card_body, text_w, 30.0) {
                            Some((l, h)) => (Some(l), h.clamp(14.0, 30.0)),
                            None => (None, 15.0),
                        }
                    };
                    let base_height =
                        (28.0 + 19.0 + if body_h > 0.0 { 3.0 + body_h } else { 0.0 } + 30.0)
                            .clamp(78.0, 128.0);
                    self.card_layout_cache.insert(
                        item.key.clone(),
                        CachedCardLayout {
                            width_key,
                            kind: item.kind,
                            title: item.title.clone(),
                            body: item.body.clone(),
                            base_height,
                            title_layout,
                            body_layout,
                        },
                    );
                }
                let base_h = self
                    .card_layout_cache
                    .get(&item.key)
                    .map(|c| c.base_height)
                    .unwrap_or(88.0);
                let anim = self.card_anims.get(&item.key);
                let eff_h = match anim.map(|a| a.dismiss_phase) {
                    Some(DismissPhase::CollapseGap(s, orig_h)) => {
                        let p = (now.saturating_duration_since(s).as_secs_f32() * 1000.0 / 155.0)
                            .clamp(0.0, 1.0);
                        orig_h * (1.0 - EASE_OP.eval(p))
                    }
                    _ => base_h,
                };
                built_h.push(eff_h);
                total_content_h += eff_h + CARD_GAP;
            }
            if !items.is_empty() {
                total_content_h -= CARD_GAP;
            } else {
                total_content_h = 0.0;
            }

            let raw_max = total_content_h - eff_list_r.h();
            self.max_scroll_y = if raw_max.is_finite() { raw_max.max(0.0) } else { 0.0 };
            self.scroll_target_y = self.scroll_target_y.clamp(0.0, self.max_scroll_y);
            self.scroll_y = self.scroll_y.clamp(0.0, self.max_scroll_y);

            let mut new_card_hits = Vec::with_capacity(items.len());
            if items.is_empty() {
                let empty_w = (eff_list_r.w() - 16.0).max(120.0);
                let empty_h = 68.0;
                let ey = eff_list_r.t + (eff_list_r.h() - empty_h) * 0.5;
                let er = RectF::new(eff_list_r.l + 8.0, ey, eff_list_r.l + 8.0 + empty_w, ey + empty_h);
                brush.SetColor(&color_hex(COL_PAPER, 0.80));
                rt.FillRectangle(&er.to_d2d(), brush);
                brush.SetColor(&color_hex(COL_HAIRLINE, 1.0));
                draw_dashed_rect(rt, brush, er, 4.0, 3.0);
                let e1: Vec<u16> = "STANDBY // 暂无通知".encode_utf16().collect();
                brush.SetColor(&color_hex(COL_META, 1.0));
                rt.DrawText(
                    &e1,
                    &self.fmt_empty_code,
                    &D2D_RECT_F {
                        left: er.l + 8.0,
                        top: er.t + 16.0,
                        right: er.r - 8.0,
                        bottom: er.t + 34.0,
                    },
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
                let e2: Vec<u16> = "等待 Antigravity 通知到达".encode_utf16().collect();
                brush.SetColor(&color_hex(COL_READ_TEXT, 1.0));
                rt.DrawText(
                    &e2,
                    &self.fmt_empty_sub,
                    &D2D_RECT_F {
                        left: er.l + 8.0,
                        top: er.t + 34.0,
                        right: er.r - 8.0,
                        bottom: er.t + 54.0,
                    },
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            } else {
                let mut cursor_y = if is_bottom {
                    eff_list_r.b - EXP_LIST_PAD + self.scroll_y
                } else {
                    eff_list_r.t + EXP_LIST_PAD - self.scroll_y
                };

                for (idx, item) in items.iter().enumerate() {
                    let ch = built_h[idx];
                    let card_top = if is_bottom { cursor_y - ch } else { cursor_y };
                    let card_bot = card_top + ch;
                    if is_bottom {
                        cursor_y -= ch + CARD_GAP;
                    } else {
                        cursor_y += ch + CARD_GAP;
                    }
                    if card_bot < eff_list_r.t - 4.0 || card_top > eff_list_r.b + 4.0 || ch <= 1.0 {
                        continue;
                    }

                    let anim = self.card_anims.get(&item.key).cloned().unwrap_or_else(|| CardAnimState::new(item.read));
                    let read_t = anim.read_t;
                    let hov_e = EASE_EMPH.eval(anim.hover_t);

                    // Entrance / dismiss / jump-recession transforms
                    let mut tx = 0.0f32;
                    let mut ty = 0.0f32;
                    let mut op = 1.0f32;
                    if let Some(p) = anim_progress(anim.stagger_start, anim.stagger_delay_ms, 380.0, now) {
                        let e = EASE_OP.eval(p);
                        let dir = if self.fx_side == FxSide::Left { -22.0 } else { 22.0 };
                        tx += dir * (1.0 - e);
                        op *= (p / 0.55).clamp(0.0, 1.0);
                    }
                    if let Some(p) = anim_progress(anim.slot_reveal_start, 0.0, 400.0, now) {
                        let e = EASE_OP.eval(p);
                        let dir = if self.fx_side == FxSide::Left { -24.0 } else { 24.0 };
                        tx += dir * (1.0 - e);
                        op *= (p / 0.55).clamp(0.0, 1.0);
                    }
                    match anim.dismiss_phase {
                        DismissPhase::SlideOut(s) => {
                            let p = (now.saturating_duration_since(s).as_secs_f32() * 1000.0 / 150.0)
                                .clamp(0.0, 1.0);
                            let e = EASE_STANDARD.eval(p);
                            match self.config.dock_edge {
                                DockEdge::Right => tx += 26.0 * e,
                                DockEdge::Left => tx -= 26.0 * e,
                                DockEdge::Top => ty -= 18.0 * e,
                                DockEdge::Bottom => ty += 18.0 * e,
                            }
                            op *= 1.0 - e;
                        }
                        DismissPhase::CollapseGap(_, _) => op = 0.0,
                        DismissPhase::None => {}
                    }
                    if self.list_is_jumping && !anim.jump_target {
                        op *= 0.2;
                        match self.config.dock_edge {
                            DockEdge::Right => tx += 10.0,
                            DockEdge::Left => tx -= 10.0,
                            DockEdge::Top => ty -= 8.0,
                            DockEdge::Bottom => ty += 8.0,
                        }
                    }

                    // Hover nudge
                    if !self.list_is_jumping && matches!(anim.dismiss_phase, DismissPhase::None) {
                        match self.config.dock_edge {
                            DockEdge::Right => tx -= hov_e * 2.0,
                            DockEdge::Left => tx += hov_e * 2.0,
                            DockEdge::Top | DockEdge::Bottom => ty -= hov_e * 2.0,
                        }
                    }

                    let base_rect = RectF::new(card_x, card_top, card_x + card_w, card_bot);
                    let card_rect = base_rect.offset(tx, ty);
                    let retract_clip = anim_progress(anim.jump_retract_start, 0.0, 120.0, now)
                        .map(|p| clip_rect_for_retract(card_rect, self.config.dock_edge, p));

                    if let Some(rc) = retract_clip {
                        rt.PushAxisAlignedClip(&rc.to_d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    }

                    let card_corner = if is_left {
                        ChamferCorner::TopLeft
                    } else {
                        ChamferCorner::TopRight
                    };

                    // Unread hard 2px drop shadow (flattened on read)
                    let sh_alpha = 0.14 * (1.0 - read_t) * op;
                    if sh_alpha > 0.01 {
                        let sh_r = card_rect.offset(if is_left { -2.0 } else { 2.0 }, 2.0);
                        if let Some(sg) = create_single_chamfer_geo(factory, sh_r, card_corner, 10.0) {
                            brush.SetColor(&color_hex(COL_INK, sh_alpha));
                            rt.FillGeometry(&sg, brush, None);
                        }
                    }

                    // Card border & background colors interpolated smoothly by read_t
                    let is_caution = item.kind.is_action_required();
                    let is_cmd_strip = item.kind == NotifKind::Approval;
                    let unread_border = if is_caution { COL_YELLOW_BORDER } else { 0x3E454C };
                    let mut border_rgb = lerp_rgb(unread_border, 0xC2C7C2, read_t);
                    if anim.jump_target {
                        border_rgb = if is_caution { COL_YELLOW } else { COL_BLUE };
                    } else if hov_e > 0.1 {
                        border_rgb = lerp_rgb(border_rgb, lerp_rgb(COL_INK, 0x6E777E, read_t), hov_e);
                    }
                    let unread_bg = if is_caution { COL_PAPER_CAUTION } else { COL_PAPER_BRIGHT };
                    let bg_rgb = lerp_rgb(unread_bg, COL_READ_BG, read_t);
                    let rail_rgb = lerp_rgb(if is_caution { COL_YELLOW } else { COL_BLUE }, COL_GRAY, read_t);
                    let code_rgb = lerp_rgb(if is_caution { COL_YELLOW_TEXT } else { COL_BLUE_PAPER }, COL_READ_TEXT, read_t);
                    let title_rgb = lerp_rgb(COL_TEXT, COL_READ_TEXT, read_t);
                    let body_rgb = lerp_rgb(COL_BODY, 0x717A80, read_t);

                    if let Some(og) = create_single_chamfer_geo(factory, card_rect, card_corner, 10.0) {
                        brush.SetColor(&color_hex(border_rgb, op));
                        rt.FillGeometry(&og, brush, None);
                    }
                    let c_inner = card_rect.inset(1.0, 1.0);
                    if let Some(ig) = create_single_chamfer_geo(factory, c_inner, card_corner, 9.4) {
                        // Direct FillGeometry without per-card software ID2D1Layer!
                        brush.SetColor(&color_hex(bg_rgb, op));
                        rt.FillGeometry(&ig, brush, None);

                        // 5px semantic rail (always on opposite edge of the top chamfer)
                        let cr = if is_left {
                            RectF::new(c_inner.r - 5.0, c_inner.t, c_inner.r, c_inner.b)
                        } else {
                            RectF::new(c_inner.l, c_inner.t, c_inner.l + 5.0, c_inner.b)
                        };
                        brush.SetColor(&color_hex(rail_rgb, op));
                        rt.FillRectangle(&cr.to_d2d(), brush);

                        let pl = if is_left { 8.0 } else { 11.0 };
                        let pr = if is_left { 11.0 } else { 8.0 };
                        let row_l = c_inner.l + pl;
                        let row_r = c_inner.r - pr;

                        // Top row: code + time + 17x17 close button
                        let top_t = c_inner.t + 5.0;
                        let top_b = top_t + 17.0;
                        let dismiss_r = if is_left {
                            RectF::new(row_l, top_t, row_l + 17.0, top_b)
                        } else {
                            RectF::new(row_r - 17.0, top_t, row_r, top_b)
                        };
                        let dismiss_hov = self.pointer_inside_shell
                            && to_hit(dismiss_r).contains(self.hover_x, self.hover_y);
                        if dismiss_hov {
                            brush.SetColor(&color_hex(COL_INK, op));
                            rt.FillRectangle(&dismiss_r.to_d2d(), brush);
                        }
                        let xw: Vec<u16> = "×".encode_utf16().collect();
                        brush.SetColor(&color_hex(if dismiss_hov { COL_PAPER } else { COL_META }, op));
                        rt.DrawText(
                            &xw,
                            &self.fmt_close,
                            &dismiss_r.to_d2d(),
                            brush,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            DWRITE_MEASURING_MODE_NATURAL,
                        );

                        let code_str = match (item.read, item.kind) {
                            (true, NotifKind::Approval) => "READ // 待审批",
                            (true, NotifKind::Question) => "READ // 待回答",
                            (true, NotifKind::Finished) => "READ // 已完成",
                            (true, NotifKind::ManualUnread) => "READ // 标为未读",
                            (true, NotifKind::Other) => "READ // 通知",
                            (false, NotifKind::Approval) => "CAUTION // 待审批",
                            (false, NotifKind::Question) => "CAUTION // 待回答",
                            (false, NotifKind::Finished) => "RI // 已完成",
                            (false, NotifKind::ManualUnread) => "RI // 标为未读",
                            (false, NotifKind::Other) => "RI // 通知",
                        };
                        let rel = format_relative_time(item.arrival_unix_secs, now_secs);
                        let code_w: Vec<u16> = code_str.encode_utf16().collect();
                        let rel_w: Vec<u16> = rel.encode_utf16().collect();
                        if is_left {
                            brush.SetColor(&color_hex(code_rgb, op));
                            rt.DrawText(
                                &code_w,
                                &self.fmt_mono_code_r,
                                &D2D_RECT_F {
                                    left: dismiss_r.r + 48.0,
                                    top: top_t,
                                    right: row_r,
                                    bottom: top_b,
                                },
                                brush,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                DWRITE_MEASURING_MODE_NATURAL,
                            );
                            brush.SetColor(&color_hex(COL_META, op));
                            rt.DrawText(
                                &rel_w,
                                &self.fmt_time_l,
                                &D2D_RECT_F {
                                    left: dismiss_r.r + 4.0,
                                    top: top_t,
                                    right: dismiss_r.r + 48.0,
                                    bottom: top_b,
                                },
                                brush,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                DWRITE_MEASURING_MODE_NATURAL,
                            );
                        } else {
                            brush.SetColor(&color_hex(code_rgb, op));
                            rt.DrawText(
                                &code_w,
                                &self.fmt_mono_code,
                                &D2D_RECT_F {
                                    left: row_l,
                                    top: top_t,
                                    right: dismiss_r.l - 48.0,
                                    bottom: top_b,
                                },
                                brush,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                DWRITE_MEASURING_MODE_NATURAL,
                            );
                            brush.SetColor(&color_hex(COL_META, op));
                            rt.DrawText(
                                &rel_w,
                                &self.fmt_time,
                                &D2D_RECT_F {
                                    left: dismiss_r.l - 48.0,
                                    top: top_t,
                                    right: dismiss_r.l - 4.0,
                                    bottom: top_b,
                                },
                                brush,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                DWRITE_MEASURING_MODE_NATURAL,
                            );
                        }

                        // Top row hairline divider
                        brush.SetColor(&color_hex(COL_INK, 0.10 * op));
                        rt.FillRectangle(
                            &D2D_RECT_F {
                                left: row_l,
                                top: top_b + 3.0,
                                right: row_r,
                                bottom: top_b + 4.0,
                            },
                            brush,
                        );

                        // .card-main (title + body/cmd-strip + 7x7px 4-corner hover reticles strictly inside here!)
                        let foot_top = c_inner.b - 24.0;
                        let main_r = RectF::new(row_l, top_b + 7.0, row_r, foot_top - 3.0);
                        let txt_r = main_r.inset(6.0, 4.0);
                        let cached_layout = self.card_layout_cache.get(&item.key);
                        if let Some(tl) = cached_layout.and_then(|c| c.title_layout.as_ref()) {
                            brush.SetColor(&color_hex(title_rgb, op));
                            rt.DrawTextLayout(
                                D2D_POINT_2F { x: txt_r.l, y: txt_r.t },
                                tl,
                                brush,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            );
                        }
                        if !item.body.is_empty() {
                            let by = txt_r.t + 19.0;
                            let bh = (txt_r.b - by).max(14.0);
                            if is_cmd_strip {
                                let sr = RectF::new(txt_r.l, by, txt_r.r, by + bh);
                                brush.SetColor(&color_hex(COL_INK, lerp(0.06, 0.04, read_t) * op));
                                rt.FillRectangle(&sr.to_d2d(), brush);
                                brush.SetColor(&color_hex(lerp_rgb(0x202428, COL_GRAY, read_t), op));
                                let sb = if is_left {
                                    RectF::new(sr.r - 2.0, sr.t, sr.r, sr.b)
                                } else {
                                    RectF::new(sr.l, sr.t, sr.l + 2.0, sr.b)
                                };
                                rt.FillRectangle(&sb.to_d2d(), brush);
                                if let Some(bl) = cached_layout.and_then(|c| c.body_layout.as_ref()) {
                                    brush.SetColor(&color_hex(lerp_rgb(0x283037, COL_READ_TEXT, read_t), op));
                                    rt.DrawTextLayout(
                                        D2D_POINT_2F { x: sr.l + 6.0, y: sr.t + 2.5 },
                                        bl,
                                        brush,
                                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                    );
                                }
                            } else if let Some(bl) = cached_layout.and_then(|c| c.body_layout.as_ref()) {
                                brush.SetColor(&color_hex(body_rgb, op));
                                rt.DrawTextLayout(
                                    D2D_POINT_2F { x: txt_r.l, y: by },
                                    bl,
                                    brush,
                                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                );
                            }
                        }

                        if hov_e > 0.01 || anim.jump_target {
                            let rop = if anim.jump_target { 1.0 } else { 0.9 * hov_e } * op;
                            let rscale = if anim.jump_target { 1.0 } else { lerp(0.92, 1.0, hov_e) };
                            draw_reticles_4corner(rt, brush, main_r, 7.0, 1.5, rscale, rop, COL_INK);
                        }

                        // .card-foot: dashed top rule + conversation id + dark-wipe ✓ 已读 / ↺ 未读
                        let foot_r = RectF::new(row_l, foot_top, row_r, c_inner.b - 4.0);
                        brush.SetColor(&color_hex(COL_INK, 0.16 * op));
                        draw_dashed_hline(rt, brush, foot_r.l, foot_r.r, foot_r.t, 3.0, 2.0);
                        let toggle_lbl = if item.read { "↺ 未读" } else { "✓ 已读" };
                        let toggle_r = if is_left {
                            RectF::new(foot_r.l, foot_r.t + 3.0, foot_r.l + 48.0, foot_r.b)
                        } else {
                            RectF::new(foot_r.r - 48.0, foot_r.t + 3.0, foot_r.r, foot_r.b)
                        };
                        let toggle_hov_now = self.pointer_inside_shell
                            && !self.busy_lock
                            && to_hit(toggle_r).contains(self.hover_x, self.hover_y);
                        let toggle_hov_e = if self.reduced_motion {
                            if toggle_hov_now { 1.0 } else { 0.0 }
                        } else {
                            EASE_EMPH.eval(anim.toggle_read_hover_t)
                        };
                        brush.SetColor(&color_hex(COL_INK, lerp(0.20, 1.0, toggle_hov_e) * op));
                        rt.DrawRectangle(&toggle_r.inset(0.5, 0.5).to_d2d(), brush, 1.0, None);
                        draw_dark_wipe_rect_button(
                            rt,
                            brush,
                            &self.fmt_mono_kicker_c,
                            toggle_r,
                            toggle_lbl,
                            toggle_hov_e,
                            lerp_rgb(COL_TEXT, COL_META, read_t),
                            COL_PAPER,
                            COL_INK,
                            op,
                        );

                        let conv_lbl = format_card_foot_conv_label(item.conversation_id.as_deref());
                        let klw: Vec<u16> = conv_lbl.encode_utf16().collect();
                        brush.SetColor(&color_hex(lerp_rgb(COL_META, 0x717A80, read_t), op));
                        if is_left {
                            rt.DrawText(
                                &klw,
                                &self.fmt_mono_kicker_r,
                                &D2D_RECT_F {
                                    left: toggle_r.r + 4.0,
                                    top: foot_r.t + 3.0,
                                    right: foot_r.r,
                                    bottom: foot_r.b,
                                },
                                brush,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                DWRITE_MEASURING_MODE_NATURAL,
                            );
                        } else {
                            rt.DrawText(
                                &klw,
                                &self.fmt_mono_kicker,
                                &D2D_RECT_F {
                                    left: foot_r.l,
                                    top: foot_r.t + 3.0,
                                    right: toggle_r.l - 4.0,
                                    bottom: foot_r.b,
                                },
                                brush,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                DWRITE_MEASURING_MODE_NATURAL,
                            );
                        }

                        // Card jump confirmation ribbon
                        if anim.jump_target {
                            if let Some(rib) = &self.peek_ribbon {
                                let p = if self.reduced_motion {
                                    1.0
                                } else {
                                    (now.saturating_duration_since(rib.start).as_secs_f32()
                                        * 1000.0
                                        / 220.0)
                                        .clamp(0.0, 1.0)
                                };
                                let rfmt = if is_left { &self.fmt_ribbon_r } else { &self.fmt_ribbon };
                                draw_jump_ribbon(
                                    factory,
                                    rt,
                                    brush,
                                    rfmt,
                                    foot_r,
                                    p,
                                    is_left,
                                    &rib.text,
                                    rib.text_rgb,
                                );
                            }
                        }

                        // Sheen sweep (clipped to card chamfer using persistent aux_layer only when active!)
                        if let Some(sp) = anim_progress(anim.sheen_start, 0.0, 420.0, now) {
                            push_geo_layer(rt, &self.aux_layer, c_inner, &ig, 1.0);
                            draw_sheen_105(rt, c_inner, sp, 0.56 * op);
                            rt.PopLayer();
                        }
                        if hov_e > 0.01 {
                            let bw = c_inner.w() * hov_e;
                            let bl = if is_left { c_inner.r - bw } else { c_inner.l };
                            brush.SetColor(&color_hex(rail_rgb, op));
                            rt.FillRectangle(
                                &D2D_RECT_F {
                                    left: bl,
                                    top: c_inner.b - 2.0,
                                    right: bl + bw,
                                    bottom: c_inner.b,
                                },
                                brush,
                            );
                        }

                        let copy_text = if item.body.is_empty() {
                            item.title.clone()
                        } else {
                            format!("{}\n{}", item.title, item.body)
                        };
                        new_card_hits.push(CardHit {
                            key: item.key.clone(),
                            kind: item.kind,
                            body: item.body.clone(),
                            arrival_unix_secs: item.arrival_unix_secs,
                            conversation_id: item.conversation_id.clone(),
                            conversation_hint: item.conversation_hint.clone(),
                            copy_text,
                            rect: to_hit(card_rect),
                            dismiss_rect: to_hit(dismiss_r),
                            toggle_read_rect: to_hit(toggle_r),
                        });
                    }

                    if retract_clip.is_some() {
                        rt.PopAxisAlignedClip();
                    }
                }
            }

            // Thin 4px vertical scrollbar thumb
            if let Some((thumb_top, thumb_h)) = compute_scrollbar_thumb(
                eff_list_r.t,
                eff_list_r.h(),
                total_content_h,
                self.scroll_y,
                self.max_scroll_y,
                is_bottom,
            ) {
                brush.SetColor(&color_hex(COL_TEXT, 0.28));
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: eff_list_r.r - 4.0,
                        top: thumb_top,
                        right: eff_list_r.r,
                        bottom: thumb_top + thumb_h,
                    },
                    brush,
                );
            }

            rt.PopAxisAlignedClip(); // end list clip
            self.card_hits = new_card_hits;

            // === Band 2: Bottom Action Bar (30px, 4 chamfered buttons) ===
            let tb_wipe = wake_toolbar.map(|p| clip_rect_for_wipe(toolbar_r, fx_edge, p));
            if let Some(twc) = tb_wipe {
                rt.PushAxisAlignedClip(&twc.to_d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }
            brush.SetColor(&color_hex(COL_RECESSED, 1.0));
            rt.FillRectangle(&toolbar_r.to_d2d(), brush);
            brush.SetColor(&color_hex(COL_HAIRLINE, 1.0));
            let tb_div_y = if is_bottom { toolbar_r.b - 1.0 } else { toolbar_r.t };
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: toolbar_r.l,
                    top: tb_div_y,
                    right: toolbar_r.r,
                    bottom: tb_div_y + 1.0,
                },
                brush,
            );
            brush.SetColor(&color_hex(COL_HAIRLINE_SOFT, 1.0));
            let tb_soft_y = if is_bottom { toolbar_r.t } else { toolbar_r.b - 1.0 };
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: toolbar_r.l,
                    top: tb_soft_y,
                    right: toolbar_r.r,
                    bottom: tb_soft_y + 1.0,
                },
                brush,
            );

            let btn_y = toolbar_r.t + 4.5;
            let btn_h = 21.0;
            let specs: [(ToolbarBtn, &str, f32, bool); 4] = [
                (ToolbarBtn::AutoJump, "自动跳转", 56.0, self.config.auto_jump_conversation),
                (ToolbarBtn::PeekAutoHide, "自动隐藏", 56.0, self.config.peek_auto_hide),
                (ToolbarBtn::MarkAllRead, "全部已读", 56.0, false),
                (ToolbarBtn::ClearRead, "清空已读", 56.0, false),
            ];
            let mut bx = toolbar_r.l + 8.0;
            self.toolbar_hits.clear();
            for (i, (btn, label, bw, is_on)) in specs.iter().enumerate() {
                let x = if *btn == ToolbarBtn::ClearRead {
                    toolbar_r.r - 8.0 - *bw
                } else {
                    bx
                };
                let hov = EASE_EMPH.eval(self.toolbar_hover_t[i]);
                let br = RectF::new(x, btn_y - hov * 1.0, x + *bw, btn_y + btn_h - hov * 1.0);
                self.toolbar_hits.push(ToolbarHit {
                    btn: *btn,
                    rect: to_hit(br),
                });

                let outer_c = if *is_on {
                    lerp_rgb(COL_BLUE_PAPER, COL_INK, hov)
                } else {
                    lerp_rgb(0x8B9398, COL_INK, hov)
                };
                let inner_bg = if *is_on { 0xE0F4FC } else { COL_PAPER };
                let wipe_bg = if *is_on { COL_BLUE } else { COL_INK };
                let fg = if hov > 0.5 {
                    if *is_on { 0xFFFFFF } else { COL_PAPER }
                } else if *is_on {
                    COL_BLUE_PAPER
                } else {
                    COL_TEXT
                };

                if let Some(og) = create_single_chamfer_geo(factory, br, ChamferCorner::TopRight, 5.0) {
                    brush.SetColor(&color_hex(outer_c, 1.0));
                    rt.FillGeometry(&og, brush, None);
                }
                let bi = br.inset(1.0, 1.0);
                if let Some(ig) = create_single_chamfer_geo(factory, bi, ChamferCorner::TopRight, 4.5) {
                    brush.SetColor(&color_hex(inner_bg, 1.0));
                    rt.FillGeometry(&ig, brush, None);
                    if hov > 0.01 {
                        let wipe_r = RectF::new(bi.l, bi.t, bi.l + bi.w() * hov, bi.b);
                        rt.PushAxisAlignedClip(&wipe_r.to_d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                        brush.SetColor(&color_hex(wipe_bg, 1.0));
                        rt.FillGeometry(&ig, brush, None);
                        rt.PopAxisAlignedClip();
                    }
                    let lw: Vec<u16> = label.encode_utf16().collect();
                    brush.SetColor(&color_hex(fg, 1.0));
                    rt.DrawText(
                        &lw,
                        &self.fmt_btn,
                        &bi.to_d2d(),
                        brush,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
                bx += *bw + 5.0;
            }
            if tb_wipe.is_some() {
                rt.PopAxisAlignedClip();
            }

            // === Band 4: Technical Ruler Footer (22px, 2px signal rule) ===
            let ft_wipe = wake_footer.map(|p| clip_rect_for_wipe(footer_r, fx_edge, p));
            if let Some(fwc) = ft_wipe {
                rt.PushAxisAlignedClip(&fwc.to_d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }
            brush.SetColor(&color_hex(COL_FOOTER_BG, 1.0));
            rt.FillRectangle(&footer_r.to_d2d(), brush);

            // 12px-spaced 3px ruler ticks
            brush.SetColor(&color_hex(COL_INK, 0.25));
            let tick_t = if is_bottom { footer_r.b - 5.0 } else { footer_r.t };
            let mut tx = footer_r.l;
            while tx < footer_r.r {
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: tx,
                        top: tick_t,
                        right: tx + 1.0,
                        bottom: tick_t + 3.0,
                    },
                    brush,
                );
                tx += 12.0;
            }

            // 2px semantic signal rule
            let rule_y = if is_bottom { footer_r.t } else { footer_r.b - 2.0 };
            brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: footer_r.l,
                    top: rule_y,
                    right: footer_r.r,
                    bottom: rule_y + 2.0,
                },
                brush,
            );

            // Green LED + WPN // LIVE + SYNC OK · DOCK:{R|L|T|B}
            let led_y = (footer_r.t + footer_r.b) * 0.5 - 2.5;
            brush.SetColor(&color_hex(COL_GREEN, 1.0));
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: footer_r.l + 9.0,
                    top: led_y,
                    right: footer_r.l + 14.0,
                    bottom: led_y + 5.0,
                },
                brush,
            );
            let fl: Vec<u16> = "WPN // LIVE".encode_utf16().collect();
            brush.SetColor(&color_hex(COL_TEXT, 1.0));
            rt.DrawText(
                &fl,
                &self.fmt_footer_l,
                &D2D_RECT_F {
                    left: footer_r.l + 19.0,
                    top: footer_r.t,
                    right: footer_r.l + 140.0,
                    bottom: footer_r.b,
                },
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
            let fr_txt = format!("SYNC OK · DOCK:{}", self.config.dock_edge.code());
            let fr: Vec<u16> = fr_txt.encode_utf16().collect();
            brush.SetColor(&color_hex(COL_META, 1.0));
            rt.DrawText(
                &fr,
                &self.fmt_footer_r,
                &D2D_RECT_F {
                    left: footer_r.r - 150.0,
                    top: footer_r.t,
                    right: footer_r.r - 9.0,
                    bottom: footer_r.b,
                },
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
            if ft_wipe.is_some() {
                rt.PopAxisAlignedClip();
            }
        }
    }

    fn hit_test_dip(&self, x: f32, y: f32) -> HitTarget {
        if self.busy_lock {
            return HitTarget::None;
        }
        match self.view {
            ViewState::Silent => {
                if x >= 0.0 && x <= self.shell_w_cur && y >= 0.0 && y <= self.shell_h_cur {
                    HitTarget::Silent
                } else {
                    HitTarget::None
                }
            }
            ViewState::Standby => {
                if x >= 0.0 && x <= self.shell_w_cur && y >= 0.0 && y <= self.shell_h_cur {
                    HitTarget::Standby
                } else {
                    HitTarget::None
                }
            }
            ViewState::Peek => {
                if self.peek_close_hit.contains(x, y) {
                    HitTarget::PeekClose
                } else if self.peek_read_hit.contains(x, y) {
                    HitTarget::PeekRead
                } else if self.peek_expand_hit.contains(x, y) {
                    HitTarget::PeekExpand
                } else if self.peek_body_hit.contains(x, y) {
                    HitTarget::PeekBody
                } else {
                    HitTarget::None
                }
            }
            ViewState::Expanded => {
                if self.exp_header_hit.contains(x, y) {
                    return HitTarget::ExpHeader;
                }
                for hit in &self.toolbar_hits {
                    if hit.rect.contains(x, y) {
                        return HitTarget::Toolbar(hit.btn);
                    }
                }
                for (idx, card) in self.card_hits.iter().enumerate() {
                    if card.rect.contains(x, y) {
                        if card.dismiss_rect.contains(x, y) {
                            return HitTarget::CardDismiss(idx);
                        }
                        if card.toggle_read_rect.contains(x, y) {
                            return HitTarget::CardToggleRead(idx);
                        }
                        return HitTarget::CardBody(idx);
                    }
                }
                HitTarget::None
            }
        }
    }

    fn handle_toolbar_click(&mut self, btn: ToolbarBtn) {
        match btn {
            ToolbarBtn::AutoJump => {
                self.config.auto_jump_conversation = !self.config.auto_jump_conversation;
                save_config(&self.config);
                self.render_and_present();
            }
            ToolbarBtn::PeekAutoHide => {
                self.config.peek_auto_hide = !self.config.peek_auto_hide;
                save_config(&self.config);
                self.render_and_present();
                self.sync_anim_timer();
            }
            ToolbarBtn::MarkAllRead => {
                let prev = self.cached_items.iter().filter(|i| !i.read).count();
                if prev == 0 {
                    return;
                }
                if let Ok(mut guard) = self.shared.lock() {
                    if guard.history.mark_all_read() {
                        save_history(&guard.history);
                    }
                }
                self.reload_items_cache();
                self.trigger_header_count_tick(prev, 0);
                self.sync_anim_timer();
                self.render_and_present();
            }
            ToolbarBtn::ClearRead => {
                self.clear_read_with_fx();
            }
        }
    }

    fn set_drag_style(&mut self, style: DragStyle) {
        self.config.drag_style = style;
        self.drag.set_style(style);
        save_config(&self.config);
    }

    fn show_context_menu(&mut self) {
        self.menu_open = true;
        unsafe {
            let Ok(hmenu) = CreatePopupMenu() else {
                self.menu_open = false;
                return;
            };
            let toggle_label = if self.view == ViewState::Expanded {
                w!("收起面板")
            } else {
                w!("展开面板")
            };
            let _ = AppendMenuW(hmenu, MF_STRING, CMD_TOGGLE_VISIBLE, toggle_label);
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());

            if let Ok(hdrag_menu) = CreatePopupMenu() {
                let _ = AppendMenuW(hdrag_menu, MF_STRING, CMD_DRAG_STYLE_MORPH, w!("真态换向舱 (A)"));
                let _ = AppendMenuW(hdrag_menu, MF_STRING, CMD_DRAG_STYLE_PLATEN, w!("八角环轨靴 (B)"));
                let _ = AppendMenuW(hdrag_menu, MF_STRING, CMD_DRAG_STYLE_BEACON, w!("矢量实景舱 (C)"));
                let selected_id = match self.config.drag_style {
                    DragStyle::Morph => CMD_DRAG_STYLE_MORPH,
                    DragStyle::Platen => CMD_DRAG_STYLE_PLATEN,
                    DragStyle::Beacon => CMD_DRAG_STYLE_BEACON,
                };
                let _ = CheckMenuRadioItem(
                    hdrag_menu,
                    CMD_DRAG_STYLE_MORPH as u32,
                    CMD_DRAG_STYLE_BEACON as u32,
                    selected_id as u32,
                    MF_BYCOMMAND.0,
                );
                if AppendMenuW(hmenu, MF_POPUP, hdrag_menu.0 as usize, w!("拖曳动效")).is_err() {
                    let _ = DestroyMenu(hdrag_menu);
                }
            }
            let _ = AppendMenuW(
                hmenu,
                MF_STRING | if self.config.topmost { MF_CHECKED } else { MF_UNCHECKED },
                CMD_TOGGLE_TOPMOST,
                w!("窗口置顶"),
            );
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(hmenu, MF_STRING, CMD_QUIT, w!("退出"));

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let cmd = TrackPopupMenu(
                hmenu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                None,
            );
            let _ = DestroyMenu(hmenu);
            self.menu_open = false;

            match cmd.0 as usize {
                CMD_TOGGLE_VISIBLE => self.toggle_from_tray(),
                CMD_DRAG_STYLE_MORPH => self.set_drag_style(DragStyle::Morph),
                CMD_DRAG_STYLE_PLATEN => self.set_drag_style(DragStyle::Platen),
                CMD_DRAG_STYLE_BEACON => self.set_drag_style(DragStyle::Beacon),
                CMD_TOGGLE_TOPMOST => {
                    self.config.topmost = !self.config.topmost;
                    save_config(&self.config);
                    self.apply_topmost();
                }
                CMD_QUIT => {
                    let _ = DestroyWindow(self.hwnd);
                }
                _ => {}
            }
        }
    }

    fn toggle_from_tray(&mut self) {
        if let Some(at) = self.last_blank_collapse_at {
            if at.elapsed() < Duration::from_millis(300) {
                return;
            }
        }
        if self.view == ViewState::Expanded {
            self.collapse_to_rest();
        } else {
            let _ = unsafe { ShowWindow(self.hwnd, SW_SHOWNOACTIVATE) };
            self.transition_to(ViewState::Expanded, false, true, None);
        }
    }

    fn handle_display_change(&mut self) {
        self.peek_temp_offset_dip = None;
        self.peek_offset_anim = None;
        self.peek_dblclick_guard = None;
        self.peek_dblclick_armed_down = None;
        self.refresh_monitor();
        self.render_and_present();
    }

    fn tray_icon_for_tone(&self, tone: ShellTone) -> Option<HICON> {
        match tone {
            ShellTone::Caution => self.tray_icon_caution,
            ShellTone::Unread => self.tray_icon_unread,
            ShellTone::Standby => self.tray_icon_standby,
        }
    }

    fn sync_tray_icon(&mut self, items: &[NotifItem]) {
        let next_tone = tray_tone_for_items(items);
        if next_tone == self.tray_tone {
            return;
        }
        self.tray_tone = next_tone;
        let nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: TRAY_ID,
            uFlags: NIF_ICON,
            hIcon: self.tray_icon_for_tone(next_tone).unwrap_or_default(),
            ..Default::default()
        };
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    fn add_tray_icon(&self) {
        let mut tip = [0u16; 128];
        let text = "PATS · 反重力通知";
        for (i, u) in text.encode_utf16().take(127).enumerate() {
            tip[i] = u;
        }
        let nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: TRAY_ID,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY_ICON,
            hIcon: self.tray_icon_for_tone(self.tray_tone).unwrap_or_default(),
            szTip: tip,
            ..Default::default()
        };
        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &nid);
        }
    }

    fn remove_tray_icon(&self) {
        let nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: TRAY_ID,
            ..Default::default()
        };
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
    }
}

fn tray_tone_for_items(items: &[NotifItem]) -> ShellTone {
    if items.iter().any(|i| !i.read && i.kind.is_action_required()) {
        ShellTone::Caution
    } else if items.iter().any(|i| !i.read) {
        ShellTone::Unread
    } else {
        ShellTone::Standby
    }
}

fn state_from_hwnd(hwnd: HWND) -> *mut AppState {
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_USERDATA)
            as *mut AppState
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        wnd_proc_inner(hwnd, msg, wparam, lparam)
    })) {
        Ok(res) => res,
        Err(_) => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn wnd_proc_inner(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = state_from_hwnd(hwnd);

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let _ = ValidateRect(hwnd, None);
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => {
            if !ptr.is_null() {
                let state = &*ptr;
                if state.view == ViewState::Expanded && !state.busy_lock {
                    return LRESULT(MA_ACTIVATE as isize);
                }
            }
            LRESULT(MA_NOACTIVATE as isize)
        }
        WM_SETCURSOR => {
            if !ptr.is_null() {
                let state = &*ptr;
                let cur_id = if state.drag.is_active() {
                    IDC_SIZEALL
                } else if state.pointer_inside_shell && state.is_peek_dblclick_guard_active_now() {
                    IDC_HAND
                } else {
                    let hit = if state.pointer_inside_shell {
                        state.hit_test_dip(state.hover_x, state.hover_y)
                    } else {
                        HitTarget::None
                    };
                    if matches!(hit, HitTarget::None) {
                        IDC_ARROW
                    } else {
                        IDC_HAND
                    }
                };
                if let Ok(cur) = LoadCursorW(None, cur_id) {
                    let _ = SetCursor(cur);
                }
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEMOVE => {
            if !ptr.is_null() {
                let state = &mut *ptr;
                if state.peek_dblclick_guard.is_some() {
                    let mut cur_pt = POINT::default();
                    if GetCursorPos(&mut cur_pt).is_ok()
                        && !peek_dblclick_guard_active(
                            state.peek_dblclick_guard,
                            Instant::now(),
                            cur_pt,
                            state.eff_dpi,
                        )
                    {
                        state.peek_dblclick_guard = None;
                    }
                }
                if state.drag.is_pending() {
                    let mut cur_pt = POINT::default();
                    if GetCursorPos(&mut cur_pt).is_ok() && state.drag.crossed_threshold(cur_pt) {
                        state.pressed_target = HitTarget::None;
                        state.begin_active_drag(cur_pt);
                        return LRESULT(0);
                    }
                } else if state.drag.is_active() {
                    let mut cur_pt = POINT::default();
                    if GetCursorPos(&mut cur_pt).is_ok() {
                        state.drag.update_cursor(
                            cur_pt,
                            state.last_shell_rc,
                            state.reduced_motion,
                        );
                        if state.reduced_motion {
                            let items = state.visible_items();
                            let unread = items.iter().filter(|i| !i.read).count();
                            let tone = state.shell_tone(&items);
                            state.drag.tick_and_render(
                                hwnd,
                                16.67,
                                Instant::now(),
                                true,
                                unread,
                                tone,
                                state.config.top_dwell_ms,
                            );
                            state.render_and_present();
                        }
                    }
                    return LRESULT(0);
                }
                let px = (lparam.0 & 0xFFFF) as i16 as i32;
                let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let scale = (state.eff_dpi / 96.0).max(1.0);
                let shell_w = state.last_shell_rc.right - state.last_shell_rc.left;
                let shell_h = state.last_shell_rc.bottom - state.last_shell_rc.top;
                let sx = px - state.last_shell_win_off.0;
                let sy = py - state.last_shell_win_off.1;
                let inside = sx >= 0 && sx < shell_w && sy >= 0 && sy < shell_h;

                let was_inside = state.pointer_inside_shell;
                state.pointer_inside_shell = inside;
                if inside {
                    state.hover_x = sx as f32 / scale;
                    state.hover_y = sy as f32 / scale;
                    state.silent_grace_until = None;
                    let next_hit = state.hit_test_dip(state.hover_x, state.hover_y);
                    let target_changed = !was_inside || next_hit != state.last_hover_target;
                    if !was_inside {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        let _ = TrackMouseEvent(&mut tme);

                        if state.view == ViewState::Peek && !state.busy_lock {
                            state.peek_hover_hold = true;
                        } else if state.view == ViewState::Silent && !state.busy_lock {
                            let dwell = if state.config.dock_edge == DockEdge::Top {
                                state.config.top_dwell_ms
                            } else {
                                0
                            };
                            if dwell > 0 {
                                state.dwell_start = Some(Instant::now());
                            } else {
                                state.last_hover_target = HitTarget::None;
                                state.transition_to(ViewState::Standby, false, true, None);
                                return LRESULT(0);
                            }
                        }
                    }
                    if target_changed {
                        state.last_hover_target = next_hit;
                        state.sync_anim_timer();
                        // Let the 64fps timer drive frames when already animating to prevent input-queue flooding.
                        if !state.anim_timer_active {
                            state.render_and_present();
                        }
                    }
                } else if was_inside {
                    state.hover_x = -100.0;
                    state.hover_y = -100.0;
                    state.last_hover_target = HitTarget::None;
                    state.dwell_start = None;
                    if state.view == ViewState::Peek && !state.busy_lock {
                        state.peek_hover_hold = false;
                    } else if state.view == ViewState::Standby
                        && !state.cached_items.iter().any(|i| !i.read)
                        && !state.busy_lock
                    {
                        state.silent_grace_until = Some(
                            Instant::now() + Duration::from_secs_f32(SILENT_RETURN_GRACE_MS / 1000.0),
                        );
                    }
                    state.sync_anim_timer();
                    if !state.anim_timer_active {
                        state.render_and_present();
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            if !ptr.is_null() {
                let state = &mut *ptr;
                state.pointer_inside_shell = false;
                state.peek_dblclick_guard = None;
                state.hover_x = -100.0;
                state.hover_y = -100.0;
                state.last_hover_target = HitTarget::None;
                state.dwell_start = None;
                if state.view == ViewState::Peek && !state.busy_lock {
                    state.peek_hover_hold = false;
                } else if state.view == ViewState::Standby
                    && !state.cached_items.iter().any(|i| !i.read)
                    && !state.busy_lock
                {
                    state.silent_grace_until = Some(
                        Instant::now() + Duration::from_secs_f32(SILENT_RETURN_GRACE_MS / 1000.0),
                    );
                }
                state.sync_anim_timer();
                if !state.anim_timer_active {
                    state.render_and_present();
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            if !ptr.is_null() {
                let px = (lparam.0 & 0xFFFF) as i16 as i32;
                let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let target = {
                    let state = &mut *ptr;
                    let scale = (state.eff_dpi / 96.0).max(1.0);
                    let sx = px - state.last_shell_win_off.0;
                    let sy = py - state.last_shell_win_off.1;
                    let x = sx as f32 / scale;
                    let y = sy as f32 / scale;
                    let mut t = state.hit_test_dip(x, y);
                    if state.view == ViewState::Peek && !state.busy_lock {
                        let mut down_pt = POINT::default();
                        if GetCursorPos(&mut down_pt).is_ok()
                            && peek_dblclick_guard_active(
                                state.peek_dblclick_guard,
                                Instant::now(),
                                down_pt,
                                state.eff_dpi,
                            )
                        {
                            t = HitTarget::PeekBody;
                            state.peek_dblclick_armed_down = Some(down_pt);
                        } else {
                            state.peek_dblclick_armed_down = None;
                        }
                    } else {
                        state.peek_dblclick_armed_down = None;
                    }
                    if t == HitTarget::Silent {
                        state.dwell_start = None;
                    }
                    if matches!(t, HitTarget::Silent | HitTarget::Standby | HitTarget::ExpHeader) {
                        let mut down_pt = POINT::default();
                        if GetCursorPos(&mut down_pt).is_ok() {
                            state.drag.begin_pending(
                                down_pt,
                                state.last_shell_rc,
                                &state.current_monitor,
                                state.eff_dpi,
                                state.config.dock_edge,
                                state.config.dock_offset_dip,
                                t == HitTarget::ExpHeader,
                            );
                        }
                    }
                    state.pressed_target = t;
                    t
                };
                if target != HitTarget::None {
                    let _ = SetCapture(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if !ptr.is_null() {
                let pressed = (*ptr).pressed_target;
                (*ptr).pressed_target = HitTarget::None;

                if (*ptr).drag.is_active() {
                    let mut cur_pt = POINT::default();
                    if GetCursorPos(&mut cur_pt).is_ok() {
                        let last_shell_rc = (*ptr).last_shell_rc;
                        let reduced_motion = (*ptr).reduced_motion;
                        (*ptr)
                            .drag
                            .update_cursor(cur_pt, last_shell_rc, reduced_motion);
                    }
                    // Commit BEFORE ReleaseCapture because ReleaseCapture synchronously
                    // dispatches WM_CAPTURECHANGED, which would otherwise cancel the drag.
                    let commit = (*ptr).drag.commit();
                    let _ = ReleaseCapture();
                    if let Some(commit) = commit {
                        (*ptr).apply_drag_commit(commit);
                    }
                    return LRESULT(0);
                }

                if (*ptr).drag.is_pending() {
                    (*ptr).drag.reset();
                }
                let _ = ReleaseCapture();

                let state = &mut *ptr;
                let mut cur_pt = POINT::default();
                let _ = GetCursorPos(&mut cur_pt);
                let armed_down = state.peek_dblclick_armed_down.take();
                let px = (lparam.0 & 0xFFFF) as i16 as i32;
                let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let scale = (state.eff_dpi / 96.0).max(1.0);
                let sx = px - state.last_shell_win_off.0;
                let sy = py - state.last_shell_win_off.1;
                let x = sx as f32 / scale;
                let y = sy as f32 / scale;
                let mut released = state.hit_test_dip(x, y);
                if pressed == HitTarget::PeekBody {
                    if let Some(down_pt) = armed_down {
                        if point_within_dip(cur_pt, down_pt, 6.0, state.eff_dpi) {
                            released = HitTarget::PeekBody;
                        }
                    }
                }

                if !click_targets_match(pressed, released) {
                    return LRESULT(0);
                }
                match released {
                    HitTarget::Silent | HitTarget::Standby => {
                        let single_key =
                            single_unread_item(&state.visible_items()).map(|i| i.key.clone());
                        if let Some(key) = single_key {
                            state.open_single_unread_peek(key, cur_pt);
                        } else {
                            state.transition_to(ViewState::Expanded, false, true, Some(cur_pt));
                        }
                    }
                    HitTarget::PeekBody => state.trigger_peek_jump(),
                    HitTarget::PeekClose => state.trigger_peek_disappear(PeekDisappearMode::Close),
                    HitTarget::PeekRead => state.trigger_peek_disappear(PeekDisappearMode::Read),
                    HitTarget::PeekExpand => {
                        state.transition_to(ViewState::Expanded, false, true, Some(cur_pt));
                    }
                    HitTarget::ExpHeader => state.collapse_to_rest(),
                    HitTarget::Toolbar(btn) => state.handle_toolbar_click(btn),
                    HitTarget::CardDismiss(idx) => {
                        if let Some(card) = state.card_hits.get(idx).cloned() {
                            state.dismiss_card_with_fx(card);
                        }
                    }
                    HitTarget::CardToggleRead(idx) => {
                        if let Some(card) = state.card_hits.get(idx).cloned() {
                            let prev_unread = state.cached_items.iter().filter(|i| !i.read).count();
                            let view_cid = state.shared.lock().ok().and_then(|guard| {
                                guard
                                    .history
                                    .items
                                    .iter()
                                    .find(|i| i.key == card.key && i.read)
                                    .and_then(|i| i.conversation_id.clone())
                            });
                            let current_view_secs = view_cid
                                .as_deref()
                                .and_then(crate::transcript::read_last_user_view_secs);
                            if let Ok(mut guard) = state.shared.lock() {
                                if guard
                                    .history
                                    .toggle_read_with_view_floor(&card.key, current_view_secs)
                                    .is_some()
                                {
                                    save_history(&guard.history);
                                }
                            }
                            state.reload_items_cache();
                            let next_unread = state.cached_items.iter().filter(|i| !i.read).count();
                            state.trigger_header_count_tick(prev_unread, next_unread);
                            state.sync_anim_timer();
                            state.render_and_present();
                        }
                    }
                    HitTarget::CardBody(idx) => {
                        if let Some(card) = state.card_hits.get(idx).cloned() {
                            state.trigger_expanded_card_jump(card);
                        }
                    }
                    HitTarget::None => {}
                }
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            if !ptr.is_null() {
                let state = &mut *ptr;
                state.pressed_target = HitTarget::None;
                state.peek_dblclick_armed_down = None;
                state.peek_dblclick_guard = None;
                if state.drag.is_active() {
                    state.cancel_active_drag();
                } else if state.drag.is_pending() {
                    state.drag.reset();
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            if !ptr.is_null() {
                (*ptr).peek_dblclick_armed_down = None;
                (*ptr).peek_dblclick_guard = None;
                if (*ptr).drag.is_active() {
                    (*ptr).suppress_next_rbutton_up = true;
                    (*ptr).pressed_target = HitTarget::None;
                    (*ptr).cancel_active_drag();
                    let _ = ReleaseCapture();
                    return LRESULT(0);
                }
                if (*ptr).drag.is_pending() {
                    (*ptr).suppress_next_rbutton_up = true;
                    (*ptr).pressed_target = HitTarget::None;
                    (*ptr).drag.reset();
                    let _ = ReleaseCapture();
                    return LRESULT(0);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_RBUTTONUP => {
            if !ptr.is_null() {
                let state = &mut *ptr;
                if state.suppress_next_rbutton_up {
                    state.suppress_next_rbutton_up = false;
                    return LRESULT(0);
                }
                let px = (lparam.0 & 0xFFFF) as i16 as i32;
                let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let scale = (state.eff_dpi / 96.0).max(1.0);
                let sx = px - state.last_shell_win_off.0;
                let sy = py - state.last_shell_win_off.1;
                let x = sx as f32 / scale;
                let y = sy as f32 / scale;
                match state.view {
                    ViewState::Expanded => {
                        if let Some(card) = state
                            .card_hits
                            .iter()
                            .find(|c| c.rect.contains(x, y))
                            .cloned()
                        {
                            if copy_to_clipboard(hwnd, &card.copy_text) {
                                state.show_toast("已复制到剪贴板");
                            }
                        } else {
                            state.show_context_menu();
                        }
                    }
                    ViewState::Peek => {
                        if state.peek_body_hit.contains(x, y) {
                            if let Some(pk) = state.peek_item_key.as_deref() {
                                if let Some(item) = state.visible_items().into_iter().find(|i| i.key == pk) {
                                    let txt = if item.body.is_empty() {
                                        item.title
                                    } else {
                                        format!("{}\n{}", item.title, item.body)
                                    };
                                    if copy_to_clipboard(hwnd, &txt) {
                                        state.show_toast("已复制到剪贴板");
                                    }
                                }
                            }
                        } else {
                            state.show_context_menu();
                        }
                    }
                    ViewState::Silent | ViewState::Standby => {
                        state.show_context_menu();
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            if !ptr.is_null() {
                let state = &mut *ptr;
                if state.view == ViewState::Expanded {
                    let delta = ((wparam.0 >> 16) as i16) as f32;
                    let dir = if state.config.dock_edge == DockEdge::Bottom {
                        delta * 0.45
                    } else {
                        -delta * 0.45
                    };
                    state.scroll_target_y =
                        (state.scroll_target_y + dir).clamp(0.0, state.max_scroll_y.max(0.0));
                    if state.reduced_motion {
                        state.scroll_y = state.scroll_target_y;
                        state.render_and_present();
                    } else {
                        state.sync_anim_timer();
                    }
                }
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if !ptr.is_null() {
                let need_release = {
                    let state = &mut *ptr;
                    let active_state = (wparam.0 & 0xFFFF) as u32;
                    if active_state == WA_INACTIVE
                        && state.view == ViewState::Expanded
                        && !state.busy_lock
                        && !state.menu_open
                    {
                        let had_pending = state.drag.is_pending();
                        if had_pending {
                            state.drag.reset();
                            state.pressed_target = HitTarget::None;
                        }
                        state.last_blank_collapse_at = Some(Instant::now());
                        state.collapse_to_rest();
                        had_pending
                    } else {
                        false
                    }
                };
                if need_release {
                    let _ = ReleaseCapture();
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if !ptr.is_null() && wparam.0 == VK_ESCAPE.0 as usize {
                if (*ptr).drag.is_active() {
                    (*ptr).pressed_target = HitTarget::None;
                    (*ptr).cancel_active_drag();
                    let _ = ReleaseCapture();
                    return LRESULT(0);
                }
                let had_pending = (*ptr).drag.is_pending();
                if had_pending {
                    (*ptr).drag.reset();
                    (*ptr).pressed_target = HitTarget::None;
                    let _ = ReleaseCapture();
                }
                let state = &mut *ptr;
                if state.view == ViewState::Expanded && !state.busy_lock {
                    state.collapse_to_rest();
                    return LRESULT(0);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_SETTINGCHANGE => {
            if !ptr.is_null() {
                let state = &mut *ptr;
                state.reduced_motion = !system_animations_enabled();
                state.sync_anim_timer();
                state.render_and_present();
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_DISPLAYCHANGE => {
            if !ptr.is_null() {
                let _ = SetTimer(hwnd, TIMER_DISPLAY_CHANGE, 400, None);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_DPICHANGED => {
            if !ptr.is_null() {
                let state = &mut *ptr;
                if state.in_render || state.drag.is_active() {
                    return LRESULT(0);
                }
                state.refresh_monitor();
                state.render_and_present();
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if !ptr.is_null() {
                match wparam.0 {
                    TIMER_ANIM => {
                        let need_release = (*ptr).tick_animations();
                        if need_release {
                            let _ = ReleaseCapture();
                        }
                    }
                    TIMER_HIDE_TOAST => {
                        let _ = KillTimer(hwnd, TIMER_HIDE_TOAST);
                        let state = &mut *ptr;
                        state.toast_text = None;
                        state.render_and_present();
                    }
                    TIMER_DISPLAY_CHANGE => {
                        let _ = KillTimer(hwnd, TIMER_DISPLAY_CHANGE);
                        if (*ptr).drag.is_active() {
                            (*ptr).pressed_target = HitTarget::None;
                            (*ptr).cancel_active_drag();
                            let _ = ReleaseCapture();
                        }
                        (*ptr).handle_display_change();
                    }
                    TIMER_REFRESH_TIME => {
                        let state = &mut *ptr;
                        if matches!(state.view, ViewState::Peek | ViewState::Expanded) {
                            state.render_and_present();
                        }
                    }
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_APP_NOTIFS_UPDATED => {
            if !ptr.is_null() {
                let state = &mut *ptr;
                let prev_unread = state.cached_items.iter().filter(|i| !i.read).count();
                let silent_keys = state.reload_items_cache_and_take_silent_keys();
                let items = state.visible_items();
                let cur_unread = items.iter().filter(|i| !i.read).count();
                let new_alert_unread = items
                    .iter()
                    .find(|i| {
                        !i.read
                            && !state.known_visible_keys.contains(&i.key)
                            && !silent_keys.contains(&i.key)
                    })
                    .cloned();
                let has_silent_unread = !silent_keys.is_empty()
                    && items
                        .iter()
                        .any(|i| !i.read && silent_keys.contains(&i.key));
                state.known_visible_keys = items.iter().map(|i| i.key.clone()).collect();
                state.sync_card_anims(&items);

                if state.drag.is_active() {
                    if let Some(newest) = new_alert_unread {
                        state.peek_item_key = Some(newest.key.clone());
                    }
                    return LRESULT(0);
                }

                if let Some(newest) = new_alert_unread {
                    state.peek_item_key = Some(newest.key.clone());
                    if state.view == ViewState::Expanded {
                        state.scroll_y = 0.0;
                        state.scroll_target_y = 0.0;
                        if !state.reduced_motion {
                            if let Some(a) = state.card_anims.get_mut(&newest.key) {
                                a.slot_reveal_start = Some(Instant::now());
                            }
                        }
                        state.trigger_header_count_tick(prev_unread, cur_unread);
                        state.sync_anim_timer();
                        state.render_and_present();
                    } else {
                        state.peek_temp_offset_dip = None;
                        state.peek_offset_anim = None;
                        state.peek_dblclick_guard = None;
                        state.peek_dblclick_armed_down = None;
                        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                        state.transition_to(ViewState::Peek, false, true, None);
                    }
                } else if has_silent_unread {
                    if !state.busy_lock
                        && state.view == ViewState::Peek
                        && should_auto_hide_synced_peek(&items, state.peek_item_key.as_deref())
                    {
                        state.trigger_peek_disappear(PeekDisappearMode::SyncedRead);
                    } else if state.view == ViewState::Expanded {
                        if cur_unread != prev_unread {
                            state.trigger_header_count_tick(prev_unread, cur_unread);
                        }
                        state.sync_anim_timer();
                        state.render_and_present();
                    } else if !state.busy_lock && state.view == ViewState::Silent {
                        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                        state.transition_to(ViewState::Standby, false, false, None);
                    } else {
                        state.sync_anim_timer();
                        state.render_and_present();
                    }
                } else {
                    if !state.busy_lock
                        && state.view == ViewState::Peek
                        && should_auto_hide_synced_peek(&items, state.peek_item_key.as_deref())
                    {
                        state.trigger_peek_disappear(PeekDisappearMode::SyncedRead);
                    } else if !state.busy_lock
                        && state.view == ViewState::Standby
                        && !items.iter().any(|i| !i.read)
                    {
                        state.collapse_standby_to_silent();
                    } else {
                        if state.view == ViewState::Expanded && cur_unread != prev_unread {
                            state.trigger_header_count_tick(prev_unread, cur_unread);
                        }
                        state.sync_anim_timer();
                        state.render_and_present();
                    }
                }
            }
            LRESULT(0)
        }
        WM_APP_SHOW_WINDOW => {
            if !ptr.is_null() {
                if (*ptr).drag.is_active() {
                    return LRESULT(0);
                }
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                (*ptr).transition_to(ViewState::Expanded, false, true, None);
            }
            LRESULT(0)
        }
        WM_TRAY_ICON => {
            if !ptr.is_null() {
                let evt = (lparam.0 & 0xFFFF) as u32;
                if evt == WM_LBUTTONUP {
                    (*ptr).toggle_from_tray();
                } else if evt == WM_RBUTTONUP {
                    (*ptr).show_context_menu();
                }
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let _ = (wparam, lparam);
            LRESULT(0)
        }
        WM_DESTROY => {
            if !ptr.is_null() {
                let state = &mut *ptr;
                state.stop_flag.store(true, Ordering::Relaxed);
                state.remove_tray_icon();
                if let Some(icon) = state.tray_icon_caution.take() {
                    let _ = DestroyIcon(icon);
                }
                if let Some(icon) = state.tray_icon_unread.take() {
                    let _ = DestroyIcon(icon);
                }
                if let Some(icon) = state.tray_icon_standby.take() {
                    let _ = DestroyIcon(icon);
                }
                if let Some(icon) = state.app_icon.take() {
                    let _ = DestroyIcon(icon);
                }
                let _ = KillTimer(hwnd, TIMER_REFRESH_TIME);
                let _ = KillTimer(hwnd, TIMER_HIDE_TOAST);
                let _ = KillTimer(hwnd, TIMER_DISPLAY_CHANGE);
                let _ = KillTimer(hwnd, TIMER_ANIM);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(ptr));
            }
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn run(
    config: AppConfig,
    shared: Arc<Mutex<SharedState>>,
    force_refresh: Arc<AtomicBool>,
    stop_flag: Arc<AtomicBool>,
) -> HWND {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let hinstance = HINSTANCE(GetModuleHandleW(None).unwrap().0);
        let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        let app_icon = load_app_icon();
        let tray_icon_caution = create_tray_icon_for_tone(ShellTone::Caution);
        let tray_icon_unread = create_tray_icon_for_tone(ShellTone::Unread);
        let tray_icon_standby = create_tray_icon_for_tone(ShellTone::Standby);

        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance,
            lpszClassName: WINDOW_CLASS_NAME,
            hCursor: cursor,
            hIcon: app_icon.or(tray_icon_caution).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let mut ex_style = WS_EX_LAYERED | WS_EX_TOOLWINDOW;
        if config.topmost {
            ex_style |= WS_EX_TOPMOST;
        }

        // Create initially hidden; first UpdateLayeredWindow paints exact pixels before reveal.
        let hwnd = CreateWindowExW(
            ex_style,
            WINDOW_CLASS_NAME,
            w!("反重力通知"),
            WS_POPUP | WS_CLIPCHILDREN,
            0,
            0,
            10,
            10,
            None,
            None,
            hinstance,
            None,
        )
        .expect("create window");

        let corner = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const _,
            std::mem::size_of_val(&corner) as u32,
        );
        const DWMWA_COLOR_NONE: u32 = 0xFFFFFFFE;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &DWMWA_COLOR_NONE as *const _ as *const _,
            std::mem::size_of_val(&DWMWA_COLOR_NONE) as u32,
        );

        let state = Box::new(AppState::new(
            hwnd,
            config,
            shared.clone(),
            stop_flag.clone(),
            tray_icon_caution,
            tray_icon_unread,
            tray_icon_standby,
            app_icon,
        ));
        state.add_tray_icon();
        let raw_ptr = Box::into_raw(state);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw_ptr as isize);

        (*raw_ptr).render_and_present();
        (*raw_ptr).sync_anim_timer();
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = SetTimer(hwnd, TIMER_REFRESH_TIME, 30_000, None);

        let shared_for_ann = shared.clone();
        let stop_for_ann = stop_flag.clone();
        crate::wpn::spawn_watcher(hwnd.0 as isize, shared, force_refresh, stop_flag);
        crate::wpn::spawn_annotation_watcher(hwnd.0 as isize, shared_for_ann, stop_for_ann);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        hwnd
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrollbar_thumb_handles_small_and_degenerate_heights_without_panic() {
        for &bottom_anchored in &[false, true] {
            for &list_h in &[0.0f32, 10.0, 12.0, 15.0, 20.0, 24.0, 28.0, 31.9, 32.0, 200.0] {
                let res =
                    compute_scrollbar_thumb(94.0, list_h, 1000.0, 50.0, 500.0, bottom_anchored);
                if list_h <= 12.0 {
                    assert_eq!(res, None, "expected None for list_h={list_h}");
                } else {
                    let (top, thumb_h) = res.expect("expected Some thumb");
                    let track_h = (list_h - 8.0).max(4.0);
                    assert!(thumb_h > 0.0 && thumb_h <= track_h);
                    assert!(top >= 98.0 && top + thumb_h <= 98.0 + track_h + 0.001);
                }
            }

            assert_eq!(
                compute_scrollbar_thumb(94.0, f32::NAN, 1000.0, 0.0, 500.0, bottom_anchored),
                None
            );
            assert_eq!(
                compute_scrollbar_thumb(94.0, 200.0, f32::NAN, 0.0, 500.0, bottom_anchored),
                None
            );
            assert_eq!(
                compute_scrollbar_thumb(94.0, 200.0, 1000.0, f32::NAN, 500.0, bottom_anchored),
                None
            );
            assert_eq!(
                compute_scrollbar_thumb(94.0, 200.0, 1000.0, 0.0, f32::NAN, bottom_anchored),
                None
            );
            assert_eq!(
                compute_scrollbar_thumb(94.0, 200.0, 1000.0, 0.0, 0.5, bottom_anchored),
                None
            );
            assert_eq!(
                compute_scrollbar_thumb(94.0, 200.0, 0.0, 0.0, 500.0, bottom_anchored),
                None
            );
        }
    }

    #[test]
    fn scrollbar_thumb_inverts_position_when_bottom_anchored() {
        let list_top = 100.0_f32;
        let list_h = 200.0_f32;
        let content_h = 1000.0_f32;
        let max_scroll_y = 800.0_f32;

        // Top-anchored (Right / Left / Top dock)
        let (top_0, h_0) =
            compute_scrollbar_thumb(list_top, list_h, content_h, 0.0, max_scroll_y, false).unwrap();
        let (top_mid, _) =
            compute_scrollbar_thumb(list_top, list_h, content_h, 400.0, max_scroll_y, false)
                .unwrap();
        let (top_max, h_max) = compute_scrollbar_thumb(
            list_top,
            list_h,
            content_h,
            max_scroll_y,
            max_scroll_y,
            false,
        )
        .unwrap();
        assert!((top_0 - (list_top + 4.0)).abs() < 0.001);
        assert!(((top_max + h_max) - (list_top + list_h - 4.0)).abs() < 0.001);
        assert!(top_0 < top_mid && top_mid < top_max);
        assert!((h_0 - h_max).abs() < 0.001);

        // Bottom-anchored (Bottom dock): scroll_y == 0 sits at bottom, increasing scroll_y moves up
        let (b_0, bh_0) =
            compute_scrollbar_thumb(list_top, list_h, content_h, 0.0, max_scroll_y, true).unwrap();
        let (b_mid, _) =
            compute_scrollbar_thumb(list_top, list_h, content_h, 400.0, max_scroll_y, true)
                .unwrap();
        let (b_max, _) = compute_scrollbar_thumb(
            list_top,
            list_h,
            content_h,
            max_scroll_y,
            max_scroll_y,
            true,
        )
        .unwrap();
        assert!(((b_0 + bh_0) - (list_top + list_h - 4.0)).abs() < 0.001);
        assert!((b_max - (list_top + 4.0)).abs() < 0.001);
        assert!(b_0 > b_mid && b_mid > b_max);
    }

    #[test]
    fn click_targets_match_handles_exact_and_silent_standby_transition() {
        assert!(!click_targets_match(HitTarget::None, HitTarget::None));
        assert!(!click_targets_match(HitTarget::None, HitTarget::Standby));
        assert!(!click_targets_match(HitTarget::Standby, HitTarget::None));
        assert!(click_targets_match(HitTarget::Silent, HitTarget::Silent));
        assert!(click_targets_match(HitTarget::Standby, HitTarget::Standby));
        assert!(click_targets_match(HitTarget::Silent, HitTarget::Standby));
        assert!(click_targets_match(HitTarget::Standby, HitTarget::Silent));
        assert!(click_targets_match(HitTarget::ExpHeader, HitTarget::ExpHeader));
        assert!(!click_targets_match(HitTarget::PeekBody, HitTarget::PeekClose));
    }

    #[test]
    fn peek_action_rects_split_full_bar_and_mirror_on_left() {
        let act = RectF::new(10.0, 100.0, 286.0, 128.0);

        let (read_r, exp_r, div_x) = compute_peek_action_rects(act, false);
        assert_eq!(div_x, 148.0);
        assert_eq!(read_r.l, 10.0);
        assert_eq!(read_r.r, 148.0);
        assert_eq!(exp_r.l, 148.0);
        assert_eq!(exp_r.r, 286.0);
        assert_eq!(read_r.t, 101.0);
        assert_eq!(read_r.b, 128.0);
        assert_eq!(exp_r.t, 101.0);
        assert_eq!(exp_r.b, 128.0);

        let (read_l, exp_l, div_xl) = compute_peek_action_rects(act, true);
        assert_eq!(div_xl, 148.0);
        assert_eq!(exp_l.l, 10.0);
        assert_eq!(exp_l.r, 148.0);
        assert_eq!(read_l.l, 148.0);
        assert_eq!(read_l.r, 286.0);
        assert_eq!(read_l.t, 101.0);
        assert_eq!(read_l.b, 128.0);
    }

    #[test]
    fn card_foot_conv_label_formats_uuid_short_and_fallback() {
        assert_eq!(
            format_card_foot_conv_label(Some("b48cb430-3f39-4123-9e7f-20412423d95e")),
            "/c/b48cb430"
        );
        assert_eq!(format_card_foot_conv_label(Some("8f3a1c2e")), "/c/8f3a1c2e");
        assert_eq!(format_card_foot_conv_label(Some("conv-b")), "/c/conv-b");
        assert_eq!(
            format_card_foot_conv_label(Some("abcdef0123456789")),
            "/c/abcdef01"
        );
        assert_eq!(format_card_foot_conv_label(Some("   ")), "/c/--");
        assert_eq!(format_card_foot_conv_label(Some("")), "/c/--");
        assert_eq!(format_card_foot_conv_label(None), "/c/--");
    }

    #[test]
    fn peek_disappear_close_and_timeout_preserve_unread_state() {
        use crate::model::{classify_notification, HistoryStore};

        let mut store = HistoryStore::default();
        let item = classify_notification(
            "electron.app.Antigravity",
            vec!["请求您授权：".into(), "cargo test".into()],
            1,
            "peek-close-test",
            134_429_265_309_689_373,
        );
        let key = item.key.clone();
        assert!(store.merge_fetched(vec![item]));

        // Close leaves the notification intact and unread, without adding to dismissed_keys.
        assert!(!apply_peek_disappear_to_history(
            &mut store,
            PeekDisappearMode::Close,
            &key
        ));
        assert_eq!(store.items.len(), 1);
        assert!(!store.items[0].read);
        assert!(store.dismissed_keys.is_empty());

        // Timeout behaves identically: intact and unread.
        assert!(!apply_peek_disappear_to_history(
            &mut store,
            PeekDisappearMode::Timeout,
            &key
        ));
        assert_eq!(store.items.len(), 1);
        assert!(!store.items[0].read);
        assert!(store.dismissed_keys.is_empty());

        // SyncedRead also leaves history untouched because wpn already synced it.
        assert!(!apply_peek_disappear_to_history(
            &mut store,
            PeekDisappearMode::SyncedRead,
            &key
        ));
        assert_eq!(store.items.len(), 1);
        assert!(!store.items[0].read);
        assert!(store.dismissed_keys.is_empty());

        // Read marks it read while keeping it in history.
        assert!(apply_peek_disappear_to_history(
            &mut store,
            PeekDisappearMode::Read,
            &key
        ));
        assert_eq!(store.items.len(), 1);
        assert!(store.items[0].read);
        assert!(store.dismissed_keys.is_empty());
    }

    #[test]
    fn peek_close_and_timeout_skip_ribbon_while_read_modes_keep_it() {
        assert!(peek_disappear_ribbon(PeekDisappearMode::Close).is_none());
        assert!(peek_disappear_ribbon(PeekDisappearMode::Timeout).is_none());
        assert!(peek_disappear_ribbon(PeekDisappearMode::Read).is_some());
        assert!(peek_disappear_ribbon(PeekDisappearMode::SyncedRead).is_some());
    }

    #[test]
    fn should_auto_hide_synced_peek_checks_current_item_read_state() {
        use crate::model::classify_notification;

        let u1 = classify_notification(
            "electron.app.Antigravity",
            vec!["请求您授权：".into(), "cmd1".into()],
            1,
            "sp-1",
            134_429_265_309_689_373,
        );
        let mut r1 = u1.clone();
        r1.key = "sp-read".into();
        r1.read = true;
        let mut u2 = u1.clone();
        u2.key = "sp-2".into();

        // None key never auto-hides.
        assert!(!should_auto_hide_synced_peek(&[r1.clone()], None));
        // Unread current item stays visible (whether or not other read items exist).
        assert!(!should_auto_hide_synced_peek(
            &[u1.clone()],
            Some(u1.key.as_str())
        ));
        assert!(!should_auto_hide_synced_peek(
            &[r1.clone(), u1.clone()],
            Some(u1.key.as_str())
        ));
        // Read current item hides both when alone and when another unread item exists.
        assert!(should_auto_hide_synced_peek(
            &[r1.clone()],
            Some(r1.key.as_str())
        ));
        assert!(should_auto_hide_synced_peek(
            &[r1.clone(), u2.clone()],
            Some(r1.key.as_str())
        ));
        // Missing key hides.
        assert!(should_auto_hide_synced_peek(&[u2], Some("sp-missing")));
    }

    #[test]
    fn standby_caution_label_distinguishes_approval_question_and_mixed() {
        use crate::model::classify_notification;

        let appr = classify_notification(
            "electron.app.Antigravity",
            vec!["请求您授权：".into(), "cargo test".into()],
            1,
            "k-a",
            134_429_265_309_689_373,
        );
        let q = classify_notification(
            "electron.app.Antigravity",
            vec!["智能体有多个问题需要您回答：".into(), "希望如何提交？".into()],
            2,
            "k-q",
            134_429_265_309_689_374,
        );
        let mut read_appr = appr.clone();
        read_appr.read = true;

        assert_eq!(standby_caution_label(&[appr.clone()]), "CAUTION // 待审批");
        assert_eq!(standby_caution_label(&[q.clone()]), "CAUTION // 待回答");
        assert_eq!(standby_caution_label(&[appr, q.clone()]), "CAUTION // 待处理");
        assert_eq!(standby_caution_label(&[read_appr, q]), "CAUTION // 待回答");
    }

    #[test]
    fn single_unread_item_matches_only_when_exact_count_is_one() {
        use crate::model::classify_notification;

        let u1 = classify_notification(
            "electron.app.Antigravity",
            vec!["请求您授权：".into(), "cmd1".into()],
            1,
            "s-1",
            134_429_265_309_689_373,
        );
        let u2 = classify_notification(
            "electron.app.Antigravity",
            vec!["请求您授权：".into(), "cmd2".into()],
            2,
            "s-2",
            134_429_265_309_689_374,
        );
        let mut r1 = u1.clone();
        r1.key = "r-1".into();
        r1.read = true;

        assert!(single_unread_item(&[]).is_none());
        assert!(single_unread_item(&[r1.clone()]).is_none());
        assert_eq!(
            single_unread_item(&[r1.clone(), u1.clone()]).map(|i| i.key.as_str()),
            Some(u1.key.as_str())
        );
        assert!(single_unread_item(&[u1, u2]).is_none());
    }

    #[test]
    fn compute_aligned_peek_offset_dip_aligns_and_clamps_vertical_only() {
        // Middle click already inside body safe margin => no shift
        assert_eq!(
            compute_aligned_peek_offset_dip(DockEdge::Right, 786.0, 164.0, 120.0, 32.0, 86.0, 223.0),
            None
        );
        // Near-top click on Standby => shifts body center (59.0) onto click Y
        let top_shift =
            compute_aligned_peek_offset_dip(DockEdge::Right, 786.0, 164.0, 120.0, 32.0, 86.0, 170.0)
                .expect("expected upward shift");
        assert!((top_shift - 111.0).abs() < 0.001);
        // Clamps to 0.0 at very top of work area
        assert_eq!(
            compute_aligned_peek_offset_dip(DockEdge::Left, 786.0, 164.0, 120.0, 32.0, 86.0, 20.0),
            Some(0.0)
        );
        // Clamps to work_h - peek_h at very bottom of work area
        assert_eq!(
            compute_aligned_peek_offset_dip(DockEdge::Right, 786.0, 500.0, 140.0, 32.0, 106.0, 770.0),
            Some(646.0)
        );
        // Horizontal docks never shift vertically
        assert_eq!(
            compute_aligned_peek_offset_dip(DockEdge::Top, 786.0, 24.0, 120.0, 32.0, 86.0, 10.0),
            None
        );
        assert_eq!(
            compute_aligned_peek_offset_dip(DockEdge::Bottom, 786.0, 24.0, 120.0, 32.0, 86.0, 770.0),
            None
        );
    }

    #[test]
    fn peek_dblclick_guard_respects_time_and_dpi_scaled_distance() {
        let t0 = Instant::now();
        let origin = POINT { x: 100, y: 200 };
        let guard = Some(PeekDblClickGuard {
            opened_at: t0,
            origin_screen: origin,
            window_ms: 500,
        });

        assert!(!peek_dblclick_guard_active(None, t0, origin, 96.0));
        assert!(peek_dblclick_guard_active(
            guard,
            t0 + Duration::from_millis(200),
            POINT { x: 106, y: 200 },
            96.0
        ));
        assert!(!peek_dblclick_guard_active(
            guard,
            t0 + Duration::from_millis(200),
            POINT { x: 107, y: 200 },
            96.0
        ));
        // At 125% DPI (120), 7px is 5.6 DIP <= 6.0 DIP
        assert!(peek_dblclick_guard_active(
            guard,
            t0 + Duration::from_millis(200),
            POINT { x: 107, y: 200 },
            120.0
        ));
        assert!(!peek_dblclick_guard_active(
            guard,
            t0 + Duration::from_millis(501),
            origin,
            96.0
        ));
    }

    #[test]
    fn tray_tone_reflects_unread_priority() {
        let make = |kind: NotifKind, read: bool| NotifItem {
            key: "k".into(),
            app_id: "electron.app.Antigravity".into(),
            kind,
            badge: String::new(),
            title: String::new(),
            body: String::new(),
            conversation_hint: None,
            conversation_id: None,
            arrival_unix_secs: 0,
            arrival_filetime: 0,
            read,
            manual_unread_floor: 0,
        };
        assert_eq!(tray_tone_for_items(&[]), ShellTone::Standby);
        assert_eq!(
            tray_tone_for_items(&[make(NotifKind::Approval, true)]),
            ShellTone::Standby
        );
        assert_eq!(
            tray_tone_for_items(&[make(NotifKind::Finished, false)]),
            ShellTone::Unread
        );
        assert_eq!(
            tray_tone_for_items(&[make(NotifKind::ManualUnread, false)]),
            ShellTone::Unread
        );
        assert_eq!(
            tray_tone_for_items(&[make(NotifKind::ManualUnread, true)]),
            ShellTone::Standby
        );
        assert_eq!(
            tray_tone_for_items(&[
                make(NotifKind::Finished, false),
                make(NotifKind::Question, false),
            ]),
            ShellTone::Caution
        );
    }
}
