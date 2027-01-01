use crate::anim::{
    border_dip, dims_for_edge, inner_body_insets, inner_chamfer, lerp, lerp_rgb,
    outer_chamfer_for_state, shadow_offset_for_state, FloatAnim, ShellTone, ViewState, EASE_OP,
};
use crate::model::{DockEdge, DockMonitorPref, DragStyle};
use crate::ui::{
    clip_rect_for_wipe, color_hex, create_polygon_geo, create_single_chamfer_geo,
    draw_dashed_hline, draw_grid_bg, draw_hazard_stripes_scrolled, draw_reticles_4corner,
    draw_sheen_105, draw_standby_content, make_text_format, push_geo_layer, shell_chamfer_corner,
    ChamferCorner, LayeredSurface, RectF, StandbyOwnedFormats, COL_BLUE_PAPER, COL_GRAPHITE,
    COL_HAIRLINE, COL_INK, COL_META, COL_ORANGE, COL_PAPER, COL_PAPER_CAUTION, COL_RECESSED,
    COL_TEXT, COL_YELLOW_TEXT,
};
use crate::win_util::{
    compute_docked_shell_rect, compute_effective_dpi_for_monitor,
    leading_dip_from_standby_offset_dip, list_monitors, max_standby_offset_dip,
    monitor_has_top_seam, monitor_short_label, standby_offset_dip_from_leading_dip,
    MonitorInfoData,
};
use std::collections::VecDeque;
use std::time::Instant;
use windows::core::{w, PCWSTR};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN,
    D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1DCRenderTarget, ID2D1Factory, ID2D1Layer, ID2D1PathGeometry, ID2D1SolidColorBrush,
    ID2D1StrokeStyle, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_DASH_STYLE_CUSTOM,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT,
    D2D1_RENDER_TARGET_USAGE_NONE, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteTextFormat, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_EXTRA_BOLD,
};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{BITMAPINFO, HDC};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SetWindowPos, ShowWindow,
    UpdateLayeredWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE,
    SW_SHOWNOACTIVATE, ULW_ALPHA, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

// Multi-concept drag constants matching docs/drag-concepts-prototype.html
pub const DRAG_THRESHOLD_DIP: f32 = 6.0;
const DETACH_DIP: f32 = 56.0;
const REATTACH_DIP: f32 = 38.0;
const EDGE_HYST_DIP: f32 = 10.0;
const MAGNET_SNAP_DIP: f32 = 6.0;
const PROX_LOCK_MORPH_DIP: f32 = 150.0;
const PROX_LOCK_PLATEN_DIP: f32 = 160.0;

// Concept A (MORPH-HULL)
const CARRIER_MORPH_W_DIP: f32 = 248.0;
const CARRIER_MORPH_H_DIP: f32 = 216.0;
const HULL_V_W: f32 = 34.0;
const HULL_V_H: f32 = 118.0;
const HULL_H_W: f32 = 178.0;
const HULL_H_H: f32 = 30.0;
const POD_W: f32 = 112.0;
const POD_H: f32 = 46.0;

// Concept B (GYRO-PLATEN)
const CARRIER_PLATEN_W_DIP: f32 = 188.0;
const CARRIER_PLATEN_H_DIP: f32 = 188.0;

// Concept C (VECTOR-BEACON)
const CARRIER_BEACON_W_DIP: f32 = 204.0;
const CARRIER_BEACON_H_DIP: f32 = 172.0;

const DRAG_OVERLAY_CLASS: PCWSTR = w!("AgyNotifBarDragOverlay");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragPhase {
    Idle,
    Pending,
    Rail,
    Detached,
}

#[derive(Debug, Clone)]
pub struct DragCommit {
    pub edge: DockEdge,
    pub offset_dip: f32,
    pub monitor_pref: DockMonitorPref,
    pub monitor_device: Option<String>,
    pub switched_edge: bool,
    pub from_expanded: bool,
}

#[derive(Debug, Clone, Copy)]
struct TrailSample {
    x_px: f32,
    y_px: f32,
    rot_deg: f32,
    skew_deg: f32,
}

pub fn compute_grab_along_dip(
    down_pt: POINT,
    work: RECT,
    eff_dpi: f32,
    edge: DockEdge,
    init_lead_dip: f32,
    span_dip: f32,
) -> f32 {
    let scale = (eff_dpi / 96.0).max(1.0);
    let raw_grab = if edge.is_horizontal() {
        let mx_down = (down_pt.x - work.left) as f32 / scale;
        mx_down - init_lead_dip
    } else {
        let my_down = (down_pt.y - work.top) as f32 / scale;
        my_down - init_lead_dip
    };
    raw_grab.clamp(0.0, span_dip.max(0.0))
}

pub fn compute_drag_grab_along_dip(
    down_pt: POINT,
    work: RECT,
    eff_dpi: f32,
    edge: DockEdge,
    init_lead_dip: f32,
    span_dip: f32,
    from_expanded: bool,
) -> f32 {
    if from_expanded {
        (span_dip * 0.5).max(0.0)
    } else {
        compute_grab_along_dip(down_pt, work, eff_dpi, edge, init_lead_dip, span_dip)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn compute_initial_rail_lead_dip(
    cur_pt: POINT,
    work: RECT,
    eff_dpi: f32,
    edge: DockEdge,
    orig_lead_dip: f32,
    grab_along_dip: f32,
    standby_w_dip: f32,
    standby_h_dip: f32,
    from_expanded: bool,
) -> f32 {
    if !from_expanded {
        return orig_lead_dip;
    }
    let scale = (eff_dpi / 96.0).max(1.0);
    let mx_dip = (cur_pt.x - work.left) as f32 / scale;
    let my_dip = (cur_pt.y - work.top) as f32 / scale;
    let max_lead = max_standby_offset_dip(work, eff_dpi, edge, standby_w_dip, standby_h_dip);
    let raw_lead = if edge.is_horizontal() {
        mx_dip - grab_along_dip
    } else {
        my_dip - grab_along_dip
    };
    clamp_and_magnet_leading(raw_lead, max_lead, true).0
}

pub fn initial_drag_spawn_rect(cur_pt: POINT, shell_rc: RECT, from_expanded: bool) -> RECT {
    if from_expanded {
        RECT {
            left: cur_pt.x,
            top: cur_pt.y,
            right: cur_pt.x,
            bottom: cur_pt.y,
        }
    } else {
        shell_rc
    }
}

pub fn clamp_and_magnet_leading(
    raw_leading_dip: f32,
    max_leading_dip: f32,
    use_magnet: bool,
) -> (f32, Option<u8>) {
    let max_l = max_leading_dip.max(0.0);
    let mut v = raw_leading_dip.clamp(0.0, max_l);
    let mut snapped = None;
    if use_magnet && max_l > 40.0 {
        for pct in [25u8, 50u8, 75u8] {
            let mark = max_l * (pct as f32 / 100.0);
            if (v - mark).abs() <= MAGNET_SNAP_DIP {
                v = mark.round();
                snapped = Some(pct);
                break;
            }
        }
    }
    (v.round(), snapped)
}

pub fn nearest_edge_with_hysteresis(
    mx_dip: f32,
    my_dip: f32,
    work_w_dip: f32,
    work_h_dip: f32,
    prev: DockEdge,
) -> DockEdge {
    let dist_for = |edge: DockEdge| -> f32 {
        match edge {
            DockEdge::Right => (work_w_dip - mx_dip).max(0.0),
            DockEdge::Left => mx_dip.max(0.0),
            DockEdge::Top => my_dip.max(0.0),
            DockEdge::Bottom => (work_h_dip - my_dip).max(0.0),
        }
    };
    let candidates = [
        DockEdge::Right,
        DockEdge::Left,
        DockEdge::Top,
        DockEdge::Bottom,
    ];
    let mut best = prev;
    let mut best_d = f32::INFINITY;
    for edge in candidates {
        let d = dist_for(edge);
        if d < best_d {
            best_d = d;
            best = edge;
        }
    }
    let prev_d = dist_for(prev);
    if best != prev && (prev_d - best_d).abs() < EDGE_HYST_DIP {
        prev
    } else {
        best
    }
}

pub fn axis_aware_stretch(vx: f32, vy: f32) -> (f32, f32) {
    let speed = vx.hypot(vy);
    if speed <= 0.25 {
        return (1.0, 1.0);
    }
    let axis_diff = (vx.abs() - vy.abs()) / speed;
    let mag = (speed * 0.0044).clamp(0.0, 0.075);
    (
        1.0 + mag * (0.32 + 0.68 * axis_diff),
        1.0 + mag * (0.32 - 0.68 * axis_diff),
    )
}

pub fn compute_mini_monitor_rects(monitors: &[MonitorInfoData], bounds: RectF) -> Vec<(usize, RectF)> {
    if monitors.is_empty() || bounds.w() <= 2.0 || bounds.h() <= 2.0 {
        return Vec::new();
    }
    if monitors.len() == 1 {
        let m = &monitors[0];
        let mw = (m.monitor_rect.right - m.monitor_rect.left).max(1) as f32;
        let mh = (m.monitor_rect.bottom - m.monitor_rect.top).max(1) as f32;
        let avail_h = (bounds.h() - 4.0).max(8.0);
        let scale = (bounds.w() / mw).min(avail_h / mh);
        let w = (mw * scale).clamp(16.0_f32.min(bounds.w()), bounds.w());
        let h = (mh * scale).clamp(10.0_f32.min(avail_h), avail_h);
        let l = bounds.l + (bounds.w() - w) * 0.5;
        let t = bounds.t + (avail_h - h) * 0.5;
        return vec![(0, RectF::new(l, t, l + w, t + h))];
    }

    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;
    for m in monitors {
        min_x = min_x.min(m.monitor_rect.left);
        min_y = min_y.min(m.monitor_rect.top);
        max_x = max_x.max(m.monitor_rect.right);
        max_y = max_y.max(m.monitor_rect.bottom);
    }
    let span_w = (max_x - min_x).max(1) as f32;
    let span_h = (max_y - min_y).max(1) as f32;
    let scale = (bounds.w() / span_w).min(bounds.h() / span_h);
    let draw_w = span_w * scale;
    let draw_h = span_h * scale;
    let ox = bounds.l + (bounds.w() - draw_w) * 0.5;
    let oy = bounds.t + (bounds.h() - draw_h) * 0.5;

    let mut out = Vec::with_capacity(monitors.len());
    for (idx, m) in monitors.iter().enumerate() {
        let mut l = ox + (m.monitor_rect.left - min_x) as f32 * scale;
        let mut t = oy + (m.monitor_rect.top - min_y) as f32 * scale;
        let mut w = ((m.monitor_rect.right - m.monitor_rect.left).max(1) as f32 * scale).max(14.0);
        let mut h = ((m.monitor_rect.bottom - m.monitor_rect.top).max(1) as f32 * scale).max(8.0);
        if w > bounds.w() {
            w = bounds.w();
        }
        if h > bounds.h() {
            h = bounds.h();
        }
        if l + w > bounds.r {
            l = bounds.r - w;
        }
        if t + h > bounds.b {
            t = bounds.b - h;
        }
        l = l.max(bounds.l);
        t = t.max(bounds.t);
        out.push((idx, RectF::new(l, t, l + w, t + h)));
    }
    // Enforce clean 1.5 DIP vertical gap for stacked dual monitors without shrinking away visibility
    if out.len() == 2 {
        let (a_i, mut ra) = out[0];
        let (b_i, mut rb) = out[1];
        if (ra.t - rb.t).abs() > 1.0 {
            let (top_r, bot_r) = if ra.t < rb.t { (&mut ra, &mut rb) } else { (&mut rb, &mut ra) };
            let overlap_y = top_r.b + 2.0 - bot_r.t;
            if overlap_y > 0.0 {
                let shift = overlap_y * 0.5;
                top_r.t = (top_r.t - shift).max(bounds.t);
                top_r.b = (top_r.b - shift).max(top_r.t + 7.0);
                bot_r.b = (bot_r.b + shift).min(bounds.b);
                bot_r.t = (bot_r.t + shift).min(bot_r.b - 7.0);
                if top_r.b + 1.5 > bot_r.t {
                    let mid = (top_r.b + bot_r.t) * 0.5;
                    top_r.b = (mid - 0.75).max(top_r.t + 6.0);
                    bot_r.t = (mid + 0.75).min(bot_r.b - 6.0);
                }
            }
        }
        out[0] = (a_i, ra);
        out[1] = (b_i, rb);
    }
    out
}

fn affine_transform(
    cx: f32,
    cy: f32,
    tx: f32,
    ty: f32,
    rot_deg: f32,
    skew_x_deg: f32,
    sx: f32,
    sy: f32,
) -> Matrix3x2 {
    let rad = rot_deg.to_radians();
    let cos_r = rad.cos();
    let sin_r = rad.sin();
    let k = skew_x_deg.to_radians().tan();
    // Row-vector order: p' = p * T(-c) * Scale(sx,sy) * SkewX(k) * Rot(r) * T(c + t)
    // Scale * SkewX * Rot linear part:
    // [ sx   0 ] [ 1  0 ] [ cos  sin ]   [ sx*(cos - k*sin)? ]
    // Wait: row-vector SkewX(k) adds k*y to x: (x', y') = (x + k*y, y) => [[1, 0], [k, 1]].
    // (Scale * SkewX) = [[sx, 0], [sy*k, sy]]
    // (Scale * SkewX) * Rot = [[sx*cos, sx*sin], [sy*(k*cos - sin), sy*(k*sin + cos)]]
    let m11 = sx * cos_r;
    let m12 = sx * sin_r;
    let m21 = sy * (k * cos_r - sin_r);
    let m22 = sy * (k * sin_r + cos_r);
    let m31 = (cx + tx) - (cx * m11 + cy * m21);
    let m32 = (cy + ty) - (cx * m12 + cy * m22);
    Matrix3x2 {
        M11: m11,
        M12: m12,
        M21: m21,
        M22: m22,
        M31: m31,
        M32: m32,
    }
}

pub fn short_angle_delta(target: f32, current: f32) -> f32 {
    (target - current + 540.0).rem_euclid(360.0) - 180.0
}

pub fn platen_deg_for_edge(edge: DockEdge) -> f32 {
    match edge {
        DockEdge::Right => 0.0,
        DockEdge::Bottom => 90.0,
        DockEdge::Left => 180.0,
        DockEdge::Top => -90.0,
    }
}

pub fn compute_platen_extension(perp_dip: f32) -> f32 {
    if perp_dip < PROX_LOCK_PLATEN_DIP {
        ((PROX_LOCK_PLATEN_DIP - perp_dip) / 110.0).clamp(0.0, 1.0) * 9.0
    } else {
        0.0
    }
}

fn create_octagon_geo(factory: &ID2D1Factory, r: RectF, cut: f32) -> Option<ID2D1PathGeometry> {
    let c = cut.min(r.w() * 0.45).min(r.h() * 0.45).max(0.0);
    let pts = [
        D2D_POINT_2F { x: r.l + c, y: r.t },
        D2D_POINT_2F { x: r.r - c, y: r.t },
        D2D_POINT_2F { x: r.r, y: r.t + c },
        D2D_POINT_2F { x: r.r, y: r.b - c },
        D2D_POINT_2F { x: r.r - c, y: r.b },
        D2D_POINT_2F { x: r.l + c, y: r.b },
        D2D_POINT_2F { x: r.l, y: r.b - c },
        D2D_POINT_2F { x: r.l, y: r.t + c },
    ];
    create_polygon_geo(factory, &pts)
}

fn create_dual_chamfer_tr_bl_geo(
    factory: &ID2D1Factory,
    r: RectF,
    cut: f32,
) -> Option<ID2D1PathGeometry> {
    let c = cut.min(r.w() * 0.45).min(r.h() * 0.45).max(0.0);
    let pts = [
        D2D_POINT_2F { x: r.l, y: r.t },
        D2D_POINT_2F { x: r.r - c, y: r.t },
        D2D_POINT_2F { x: r.r, y: r.t + c },
        D2D_POINT_2F { x: r.r, y: r.b },
        D2D_POINT_2F { x: r.l + c, y: r.b },
        D2D_POINT_2F { x: r.l, y: r.b - c },
    ];
    create_polygon_geo(factory, &pts)
}

fn create_platen_shoe_geo(factory: &ID2D1Factory, r: RectF, cut: f32) -> Option<ID2D1PathGeometry> {
    let c = cut.min(r.w() * 0.45).min(r.h() * 0.45).max(0.0);
    let pts = [
        D2D_POINT_2F { x: r.l, y: r.t + c },
        D2D_POINT_2F { x: r.l + c, y: r.t },
        D2D_POINT_2F { x: r.r, y: r.t },
        D2D_POINT_2F { x: r.r, y: r.b },
        D2D_POINT_2F { x: r.l + c, y: r.b },
        D2D_POINT_2F { x: r.l, y: r.b - c },
    ];
    create_polygon_geo(factory, &pts)
}

fn dock_arrow(edge: DockEdge) -> &'static str {
    match edge {
        DockEdge::Right => "▸",
        DockEdge::Left => "◂",
        DockEdge::Top => "▴",
        DockEdge::Bottom => "▾",
    }
}

fn perp_dist_dip(mx_dip: f32, my_dip: f32, work_w_dip: f32, work_h_dip: f32, edge: DockEdge) -> f32 {
    match edge {
        DockEdge::Right => (work_w_dip - mx_dip).max(0.0),
        DockEdge::Left => mx_dip.max(0.0),
        DockEdge::Top => my_dip.max(0.0),
        DockEdge::Bottom => (work_h_dip - my_dip).max(0.0),
    }
}

fn hit_monitor_by_cursor(monitors: &[MonitorInfoData], pt: POINT) -> usize {
    if monitors.is_empty() {
        return 0;
    }
    let mut best_idx = 0;
    let mut best_dist = i64::MAX;
    for (i, m) in monitors.iter().enumerate() {
        let r = m.monitor_rect;
        if pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom {
            return i;
        }
        let dx = (r.left - pt.x).max(0).max(pt.x - (r.right - 1)) as i64;
        let dy = (r.top - pt.y).max(0).max(pt.y - (r.bottom - 1)) as i64;
        let d = dx * dx + dy * dy;
        if d < best_dist {
            best_dist = d;
            best_idx = i;
        }
    }
    best_idx
}

struct OverlayWindow {
    hwnd: HWND,
    rt: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    layer: ID2D1Layer,
    surface: LayeredSurface,
    visible: bool,
    last_z_key: Option<isize>,
}

impl OverlayWindow {
    fn new(hinstance: HINSTANCE, factory: &ID2D1Factory) -> Self {
        let hwnd = unsafe {
            let ex_style = WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_TOOLWINDOW
                | WS_EX_TOPMOST
                | WS_EX_NOACTIVATE;
            let h = CreateWindowExW(
                ex_style,
                DRAG_OVERLAY_CLASS,
                w!(""),
                WS_POPUP,
                0,
                0,
                8,
                8,
                None,
                None,
                hinstance,
                None,
            )
            .expect("create drag overlay window");
            let corner = DWMWCP_DONOTROUND;
            let _ = DwmSetWindowAttribute(
                h,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &corner as *const _ as *const _,
                std::mem::size_of_val(&corner) as u32,
            );
            const DWMWA_COLOR_NONE: u32 = 0xFFFFFFFE;
            let _ = DwmSetWindowAttribute(
                h,
                DWMWA_BORDER_COLOR,
                &DWMWA_COLOR_NONE as *const _ as *const _,
                std::mem::size_of_val(&DWMWA_COLOR_NONE) as u32,
            );
            h
        };
        let props = D2D1_RENDER_TARGET_PROPERTIES {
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
        let rt = unsafe { factory.CreateDCRenderTarget(&props) }.expect("create overlay rt");
        let (brush, layer) = unsafe {
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let b = rt
                .CreateSolidColorBrush(&color_hex(COL_INK, 1.0), None)
                .expect("create overlay brush");
            let l = rt.CreateLayer(None).expect("create overlay layer");
            (b, l)
        };
        Self {
            hwnd,
            rt,
            brush,
            layer,
            surface: LayeredSurface::new(),
            visible: false,
            last_z_key: None,
        }
    }

    fn present(&mut self, dst_x: i32, dst_y: i32, w_px: i32, h_px: i32, z_after: Option<HWND>) {
        let pt_dst = POINT { x: dst_x, y: dst_y };
        let size = SIZE { cx: w_px, cy: h_px };
        let pt_src = POINT { x: 0, y: 0 };
        let blend = windows::Win32::Graphics::Gdi::BLENDFUNCTION {
            BlendOp: 0,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: 1,
        };
        unsafe {
            let _ = UpdateLayeredWindow(
                self.hwnd,
                HDC::default(),
                Some(&pt_dst),
                Some(&size),
                self.surface.mem_dc,
                Some(&pt_src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            let just_shown = !self.visible;
            if just_shown {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                self.visible = true;
            }
            if let Some(after) = z_after {
                let z_key = after.0 as isize;
                if just_shown || self.last_z_key != Some(z_key) {
                    let _ = SetWindowPos(
                        self.hwnd,
                        after,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                    self.last_z_key = Some(z_key);
                }
            }
        }
    }

    fn hide(&mut self) {
        if self.visible {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.visible = false;
            self.last_z_key = None;
        }
    }
}

impl Drop for OverlayWindow {
    fn drop(&mut self) {
        unsafe {
            if !self.hwnd.0.is_null() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

// Keep unused import check clean across build configs
const _: usize = std::mem::size_of::<BITMAPINFO>();

pub struct DragController {
    style: DragStyle,
    phase: DragPhase,
    factory: ID2D1Factory,
    dashed_stroke: ID2D1StrokeStyle,
    standby_fmts: StandbyOwnedFormats,
    carrier: OverlayWindow,
    edge_win: OverlayWindow,

    // Dedicated mono text formats for carrier/socket/rail labels
    fmt_tag: IDWriteTextFormat,
    fmt_pod_top: IDWriteTextFormat,
    fmt_pod_pos: IDWriteTextFormat,
    fmt_chip: IDWriteTextFormat,
    fmt_hull_count: IDWriteTextFormat,
    fmt_hull_count_h: IDWriteTextFormat,
    fmt_hull_code: IDWriteTextFormat,
    fmt_socket_v: IDWriteTextFormat,
    fmt_socket_h: IDWriteTextFormat,
    fmt_seam: IDWriteTextFormat,
    fmt_oct_top: IDWriteTextFormat,
    fmt_oct_bot: IDWriteTextFormat,
    fmt_beacon_top: IDWriteTextFormat,

    // Origin snapshot
    monitors: Vec<MonitorInfoData>,
    down_pt: POINT,
    cur_pt: POINT,
    orig_mon_idx: usize,
    orig_mon: MonitorInfoData,
    orig_eff_dpi: f32,
    orig_edge: DockEdge,
    orig_offset_dip: f32,
    grab_along_dip: f32,
    from_expanded: bool,

    // Live target
    target_mon_idx: usize,
    target_edge: DockEdge,
    target_leading_dip: f32,
    target_offset_dip: f32,
    target_perp_dip: f32,
    snapped_pct: Option<u8>,

    // Stage A rail physics
    rail_leading_cur: f32,
    rail_leading_target: f32,
    rail_vel: f32,
    rail_pull_cur: f32,
    rail_pull_target: f32,

    // Stage B kinetic physics (screen pixels for smooth cross-monitor DPI flight)
    phys_x_px: f32,
    phys_y_px: f32,
    vx_dip: f32,
    vy_dip: f32,
    rot_deg: f32,
    skew_deg: f32,
    pod_lag_x: f32,
    pod_lag_y: f32,
    stripe_pos_dip: f32,
    carrier_eff_dpi: f32,
    detach_start: Option<Instant>,
    sheen_start: Option<Instant>,
    edge_lock_start: Option<Instant>,
    hull_w_anim: FloatAnim,
    hull_h_anim: FloatAnim,
    trail: VecDeque<TrailSample>,

    // Concept B (GYRO-PLATEN) physics
    platen_deg: f32,
    platen_ext: f32,
    platen_jaw_t: f32,

    // Concept C (VECTOR-BEACON) physics
    wall_leading_cur: f32,
    wall_vel: f32,
    edge_wipe_start: Option<Instant>,
    vel_angle_deg: f32,
    vel_angle_inited: bool,
    home_angle_deg: f32,
    home_angle_inited: bool,
    last_edge_center_px: (f32, f32),
}

impl DragController {
    pub fn new(
        factory: &ID2D1Factory,
        dw: &IDWriteFactory,
        standby_fmts: StandbyOwnedFormats,
        style: DragStyle,
    ) -> Self {
        let hinstance = unsafe { HINSTANCE(GetModuleHandleW(None).unwrap().0) };
        let wc = WNDCLASSW {
            lpfnWndProc: Some(overlay_wnd_proc),
            hInstance: hinstance,
            lpszClassName: DRAG_OVERLAY_CLASS,
            ..Default::default()
        };
        unsafe {
            let _ = RegisterClassW(&wc);
        }

        let dashed_stroke = unsafe {
            let props = D2D1_STROKE_STYLE_PROPERTIES {
                dashStyle: D2D1_DASH_STYLE_CUSTOM,
                ..Default::default()
            };
            factory
                .CreateStrokeStyle(&props, Some(&[4.0f32, 3.0f32]))
                .expect("create dashed stroke style")
        };

        let consolas = w!("Consolas");
        let now = Instant::now();
        let fallback_mon = MonitorInfoData {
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
        };

        let edge_win = OverlayWindow::new(hinstance, factory);
        let carrier = OverlayWindow::new(hinstance, factory);
        Self {
            style,
            phase: DragPhase::Idle,
            factory: factory.clone(),
            dashed_stroke,
            standby_fmts,
            carrier,
            edge_win,
            fmt_tag: make_text_format(
                dw,
                consolas,
                9.5,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
                DWRITE_WORD_WRAPPING_NO_WRAP,
            ),
            fmt_pod_top: make_text_format(
                dw,
                consolas,
                8.5,
                DWRITE_FONT_WEIGHT_EXTRA_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
                DWRITE_WORD_WRAPPING_NO_WRAP,
            ),
            fmt_pod_pos: make_text_format(
                dw,
                consolas,
                10.5,
                DWRITE_FONT_WEIGHT_EXTRA_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
                DWRITE_WORD_WRAPPING_NO_WRAP,
            ),
            fmt_chip: make_text_format(
                dw,
                consolas,
                9.0,
                DWRITE_FONT_WEIGHT_EXTRA_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
                DWRITE_WORD_WRAPPING_NO_WRAP,
            ),
            fmt_hull_count: make_text_format(
                dw,
                consolas,
                13.0,
                DWRITE_FONT_WEIGHT_EXTRA_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
                DWRITE_WORD_WRAPPING_NO_WRAP,
            ),
            fmt_hull_count_h: make_text_format(
                dw,
                consolas,
                11.0,
                DWRITE_FONT_WEIGHT_EXTRA_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
                DWRITE_WORD_WRAPPING_NO_WRAP,
            ),
            fmt_hull_code: make_text_format(
                dw,
                consolas,
                8.5,
                DWRITE_FONT_WEIGHT_EXTRA_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
                DWRITE_WORD_WRAPPING_NO_WRAP,
            ),
            fmt_socket_v: make_text_format(
                dw,
                consolas,
                9.0,
                DWRITE_FONT_WEIGHT_EXTRA_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
                DWRITE_WORD_WRAPPING_NO_WRAP,
            ),
            fmt_socket_h: make_text_format(
                dw,
                consolas,
                9.0,
                DWRITE_FONT_WEIGHT_EXTRA_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
                DWRITE_WORD_WRAPPING_NO_WRAP,
            ),
            fmt_seam: make_text_format(
                dw,
                w!("Microsoft YaHei UI"),
                9.0,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
                DWRITE_WORD_WRAPPING_NO_WRAP,
            ),
            fmt_oct_top: make_text_format(
                dw,
                consolas,
                8.0,
                DWRITE_FONT_WEIGHT_EXTRA_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
                DWRITE_WORD_WRAPPING_NO_WRAP,
            ),
            fmt_oct_bot: make_text_format(
                dw,
                consolas,
                11.0,
                DWRITE_FONT_WEIGHT_EXTRA_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
                DWRITE_WORD_WRAPPING_NO_WRAP,
            ),
            fmt_beacon_top: make_text_format(
                dw,
                consolas,
                8.0,
                DWRITE_FONT_WEIGHT_EXTRA_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
                DWRITE_WORD_WRAPPING_NO_WRAP,
            ),
            monitors: vec![fallback_mon.clone()],
            down_pt: POINT::default(),
            cur_pt: POINT::default(),
            orig_mon_idx: 0,
            orig_mon: fallback_mon,
            orig_eff_dpi: 96.0,
            orig_edge: DockEdge::Right,
            orig_offset_dip: 164.0,
            grab_along_dip: 0.0,
            from_expanded: false,
            target_mon_idx: 0,
            target_edge: DockEdge::Right,
            target_leading_dip: 164.0,
            target_offset_dip: 164.0,
            target_perp_dip: 0.0,
            snapped_pct: None,
            rail_leading_cur: 164.0,
            rail_leading_target: 164.0,
            rail_vel: 0.0,
            rail_pull_cur: 0.0,
            rail_pull_target: 0.0,
            phys_x_px: 0.0,
            phys_y_px: 0.0,
            vx_dip: 0.0,
            vy_dip: 0.0,
            rot_deg: 0.0,
            skew_deg: 0.0,
            pod_lag_x: 0.0,
            pod_lag_y: 0.0,
            stripe_pos_dip: 0.0,
            carrier_eff_dpi: 96.0,
            detach_start: None,
            sheen_start: None,
            edge_lock_start: None,
            hull_w_anim: FloatAnim::new(HULL_V_W, HULL_V_W, now, 0.0, 1.0, EASE_OP),
            hull_h_anim: FloatAnim::new(HULL_V_H, HULL_V_H, now, 0.0, 1.0, EASE_OP),
            trail: VecDeque::with_capacity(8),
            platen_deg: 0.0,
            platen_ext: 0.0,
            platen_jaw_t: 0.0,
            wall_leading_cur: 164.0,
            wall_vel: 0.0,
            edge_wipe_start: None,
            vel_angle_deg: 0.0,
            vel_angle_inited: false,
            home_angle_deg: 0.0,
            home_angle_inited: false,
            last_edge_center_px: (0.0, 0.0),
        }
    }

    pub fn set_style(&mut self, style: DragStyle) {
        self.style = style;
    }

    pub fn phase(&self) -> DragPhase {
        self.phase
    }

    pub fn is_pending(&self) -> bool {
        self.phase == DragPhase::Pending
    }

    pub fn is_active(&self) -> bool {
        matches!(self.phase, DragPhase::Rail | DragPhase::Detached)
    }

    #[allow(dead_code)]
    pub fn orig_edge(&self) -> DockEdge {
        self.orig_edge
    }

    pub fn orig_offset_dip(&self) -> f32 {
        self.orig_offset_dip
    }

    pub fn from_expanded(&self) -> bool {
        self.from_expanded
    }

    pub fn rail_offset_dip(&self) -> f32 {
        standby_offset_dip_from_leading_dip(
            self.orig_mon.work,
            self.orig_eff_dpi,
            self.orig_edge,
            self.rail_leading_cur,
            dims_for_edge(self.orig_edge).standby_w,
            dims_for_edge(self.orig_edge).standby_h,
        )
    }

    pub fn rail_pull_dip(&self) -> f32 {
        self.rail_pull_cur
    }

    #[allow(clippy::too_many_arguments)]
    pub fn begin_pending(
        &mut self,
        down_pt: POINT,
        _shell_rc: RECT,
        orig_mon: &MonitorInfoData,
        orig_eff_dpi: f32,
        orig_edge: DockEdge,
        orig_offset_dip: Option<f32>,
        from_expanded: bool,
    ) {
        self.phase = DragPhase::Pending;
        self.down_pt = down_pt;
        self.cur_pt = down_pt;
        self.orig_mon = orig_mon.clone();
        self.orig_eff_dpi = orig_eff_dpi.max(96.0);
        self.orig_edge = orig_edge;
        self.from_expanded = from_expanded;
        let sb = dims_for_edge(orig_edge);
        let init_lead = leading_dip_from_standby_offset_dip(
            orig_mon.work,
            self.orig_eff_dpi,
            orig_edge,
            orig_offset_dip,
            sb.standby_w,
            sb.standby_h,
        );
        self.orig_offset_dip = standby_offset_dip_from_leading_dip(
            orig_mon.work,
            self.orig_eff_dpi,
            orig_edge,
            init_lead,
            sb.standby_w,
            sb.standby_h,
        );
        let span = if orig_edge.is_horizontal() {
            sb.standby_w
        } else {
            sb.standby_h
        };
        self.grab_along_dip = compute_drag_grab_along_dip(
            down_pt,
            orig_mon.work,
            self.orig_eff_dpi,
            orig_edge,
            init_lead,
            span,
            from_expanded,
        );
    }

    pub fn crossed_threshold(&self, pt: POINT) -> bool {
        if self.phase != DragPhase::Pending {
            return false;
        }
        let scale = (self.orig_eff_dpi / 96.0).max(1.0);
        let dx = (pt.x - self.down_pt.x) as f32;
        let dy = (pt.y - self.down_pt.y) as f32;
        dx.hypot(dy) >= DRAG_THRESHOLD_DIP * scale
    }

    pub fn activate(&mut self, cur_pt: POINT, shell_rc: RECT, reduced_motion: bool) {
        let mut monitors = list_monitors();
        if monitors.is_empty() {
            monitors.push(self.orig_mon.clone());
        }
        let orig_idx = monitors
            .iter()
            .position(|m| m.device_name.eq_ignore_ascii_case(&self.orig_mon.device_name))
            .unwrap_or(0);
        self.monitors = monitors;
        self.orig_mon_idx = orig_idx;
        self.orig_mon = self.monitors[orig_idx].clone();
        self.target_mon_idx = orig_idx;
        self.target_edge = self.orig_edge;
        let sb = dims_for_edge(self.orig_edge);
        let lead = leading_dip_from_standby_offset_dip(
            self.orig_mon.work,
            self.orig_eff_dpi,
            self.orig_edge,
            Some(self.orig_offset_dip),
            sb.standby_w,
            sb.standby_h,
        );
        let start_lead = compute_initial_rail_lead_dip(
            cur_pt,
            self.orig_mon.work,
            self.orig_eff_dpi,
            self.orig_edge,
            lead,
            self.grab_along_dip,
            sb.standby_w,
            sb.standby_h,
            self.from_expanded,
        );
        let init_rc = initial_drag_spawn_rect(cur_pt, shell_rc, self.from_expanded);
        self.rail_leading_cur = start_lead;
        self.rail_leading_target = start_lead;
        self.rail_vel = 0.0;
        self.rail_pull_cur = 0.0;
        self.rail_pull_target = 0.0;
        self.target_leading_dip = start_lead;
        self.target_offset_dip = self.orig_offset_dip;
        self.phys_x_px = (init_rc.left + init_rc.right) as f32 * 0.5;
        self.phys_y_px = (init_rc.top + init_rc.bottom) as f32 * 0.5;
        self.vx_dip = 0.0;
        self.vy_dip = 0.0;
        self.rot_deg = 0.0;
        self.skew_deg = 0.0;
        self.pod_lag_x = 0.0;
        self.pod_lag_y = 0.0;
        self.carrier_eff_dpi = self.orig_eff_dpi;
        self.trail.clear();
        let now = Instant::now();
        let (hw, hh) = if self.orig_edge.is_horizontal() {
            (HULL_H_W, HULL_H_H)
        } else {
            (HULL_V_W, HULL_V_H)
        };
        self.hull_w_anim = FloatAnim::new(hw, hw, now, 0.0, 1.0, EASE_OP);
        self.hull_h_anim = FloatAnim::new(hh, hh, now, 0.0, 1.0, EASE_OP);
        self.detach_start = None;
        self.sheen_start = None;
        self.edge_lock_start = None;
        self.platen_deg = platen_deg_for_edge(self.orig_edge);
        self.platen_ext = 0.0;
        self.platen_jaw_t = 0.0;
        self.wall_leading_cur = start_lead;
        self.wall_vel = 0.0;
        self.edge_wipe_start = None;
        self.vel_angle_inited = false;
        self.home_angle_inited = false;
        self.phase = DragPhase::Rail;
        self.cur_pt = cur_pt;
        self.update_cursor(cur_pt, init_rc, reduced_motion);
    }

    pub fn update_cursor(&mut self, pt: POINT, shell_rc: RECT, reduced_motion: bool) {
        if !self.is_active() {
            return;
        }
        self.cur_pt = pt;
        let hit_idx = hit_monitor_by_cursor(&self.monitors, pt);
        let hit_mon = &self.monitors[hit_idx];
        let hit_dpi = compute_effective_dpi_for_monitor(hit_mon.work, hit_mon.dpi);
        let hit_scale = (hit_dpi / 96.0).max(1.0);
        let mx_dip = (pt.x - hit_mon.work.left) as f32 / hit_scale;
        let my_dip = (pt.y - hit_mon.work.top) as f32 / hit_scale;
        let work_w_dip = (hit_mon.work.right - hit_mon.work.left).max(1) as f32 / hit_scale;
        let work_h_dip = (hit_mon.work.bottom - hit_mon.work.top).max(1) as f32 / hit_scale;

        let same_mon = hit_idx == self.orig_mon_idx;
        let d_orig = if same_mon {
            perp_dist_dip(mx_dip, my_dip, work_w_dip, work_h_dip, self.orig_edge)
        } else {
            f32::INFINITY
        };

        let now = Instant::now();
        if self.phase == DragPhase::Rail && (!same_mon || d_orig >= DETACH_DIP) {
            self.phase = DragPhase::Detached;
            self.phys_x_px = (shell_rc.left + shell_rc.right) as f32 * 0.5;
            self.phys_y_px = (shell_rc.top + shell_rc.bottom) as f32 * 0.5;
            self.vx_dip = 0.0;
            self.vy_dip = 0.0;
            self.rot_deg = 0.0;
            self.skew_deg = 0.0;
            self.rail_pull_cur = 0.0;
            self.rail_pull_target = 0.0;
            self.trail.clear();
            self.detach_start = if reduced_motion { None } else { Some(now) };
            self.sheen_start = if reduced_motion { None } else { Some(now) };
            self.edge_lock_start = Some(now);
            self.platen_deg = platen_deg_for_edge(self.orig_edge);
            self.platen_ext = 0.0;
            self.platen_jaw_t = 0.0;
            self.wall_leading_cur = self.rail_leading_cur;
            self.wall_vel = 0.0;
            self.edge_wipe_start = if reduced_motion { None } else { Some(now) };
            self.vel_angle_inited = false;
            self.home_angle_inited = false;
            self.target_mon_idx = hit_idx;
            self.target_edge = self.orig_edge;
        } else if self.phase == DragPhase::Detached && same_mon && d_orig < REATTACH_DIP {
            self.phase = DragPhase::Rail;
            self.carrier.hide();
            self.target_mon_idx = self.orig_mon_idx;
            self.target_edge = self.orig_edge;
            self.edge_lock_start = None;
            let (hw, hh) = if self.orig_edge.is_horizontal() {
                (HULL_H_W, HULL_H_H)
            } else {
                (HULL_V_W, HULL_V_H)
            };
            self.hull_w_anim = FloatAnim::new(hw, hw, now, 0.0, 1.0, EASE_OP);
            self.hull_h_anim = FloatAnim::new(hh, hh, now, 0.0, 1.0, EASE_OP);
            let sb = dims_for_edge(self.orig_edge);
            let max_lead = max_standby_offset_dip(
                self.orig_mon.work,
                self.orig_eff_dpi,
                self.orig_edge,
                sb.standby_w,
                sb.standby_h,
            );
            let raw_lead = if self.orig_edge.is_horizontal() {
                mx_dip - self.grab_along_dip
            } else {
                my_dip - self.grab_along_dip
            };
            let (lead, _) = clamp_and_magnet_leading(raw_lead, max_lead, true);
            self.rail_leading_cur = lead;
            self.rail_leading_target = lead;
            self.rail_vel = 0.0;
        }

        if self.phase == DragPhase::Rail {
            let sb = dims_for_edge(self.orig_edge);
            let max_lead = max_standby_offset_dip(
                self.orig_mon.work,
                self.orig_eff_dpi,
                self.orig_edge,
                sb.standby_w,
                sb.standby_h,
            );
            let raw_lead = if self.orig_edge.is_horizontal() {
                mx_dip - self.grab_along_dip
            } else {
                my_dip - self.grab_along_dip
            };
            let (lead, snap) = clamp_and_magnet_leading(raw_lead, max_lead, true);
            self.target_mon_idx = self.orig_mon_idx;
            self.target_edge = self.orig_edge;
            self.target_leading_dip = lead;
            self.target_offset_dip = standby_offset_dip_from_leading_dip(
                self.orig_mon.work,
                self.orig_eff_dpi,
                self.orig_edge,
                lead,
                sb.standby_w,
                sb.standby_h,
            );
            self.target_perp_dip = d_orig;
            self.snapped_pct = snap;
            self.rail_leading_target = lead;
            self.rail_pull_target = if reduced_motion {
                0.0
            } else {
                ((d_orig - 14.0) / (DETACH_DIP - 14.0)).clamp(0.0, 1.0) * 9.0
            };
            if reduced_motion {
                self.rail_leading_cur = lead;
                self.rail_vel = 0.0;
                self.rail_pull_cur = 0.0;
            }
        } else {
            let prev_mon_idx = self.target_mon_idx;
            let prev_edge = self.target_edge;
            let edge = nearest_edge_with_hysteresis(mx_dip, my_dip, work_w_dip, work_h_dip, prev_edge);
            let sb = dims_for_edge(edge);
            let max_lead = max_standby_offset_dip(
                hit_mon.work,
                hit_dpi,
                edge,
                sb.standby_w,
                sb.standby_h,
            );
            let raw_lead = if edge.is_horizontal() {
                mx_dip - sb.standby_w * 0.5
            } else {
                my_dip - sb.standby_h * 0.5
            };
            let (lead, _) = clamp_and_magnet_leading(raw_lead, max_lead, false);
            let changed = prev_mon_idx != hit_idx || prev_edge != edge;
            self.target_mon_idx = hit_idx;
            self.target_edge = edge;
            self.target_leading_dip = lead;
            self.target_offset_dip = standby_offset_dip_from_leading_dip(
                hit_mon.work,
                hit_dpi,
                edge,
                lead,
                sb.standby_w,
                sb.standby_h,
            );
            self.target_perp_dip = perp_dist_dip(mx_dip, my_dip, work_w_dip, work_h_dip, edge);
            self.snapped_pct = None;
            if changed {
                self.edge_lock_start = Some(now);
                self.wall_leading_cur = lead;
                self.wall_vel = 0.0;
                self.edge_wipe_start = if reduced_motion { None } else { Some(now) };
                let (tw, th) = if edge.is_horizontal() {
                    (HULL_H_W, HULL_H_H)
                } else {
                    (HULL_V_W, HULL_V_H)
                };
                if reduced_motion {
                    self.hull_w_anim = FloatAnim::new(tw, tw, now, 0.0, 1.0, EASE_OP);
                    self.hull_h_anim = FloatAnim::new(th, th, now, 0.0, 1.0, EASE_OP);
                } else {
                    let cw = self.hull_w_anim.value(now);
                    let ch = self.hull_h_anim.value(now);
                    self.hull_w_anim = FloatAnim::new(cw, tw, now, 0.0, 190.0, EASE_OP);
                    self.hull_h_anim = FloatAnim::new(ch, th, now, 0.0, 190.0, EASE_OP);
                    self.sheen_start = Some(now);
                }
            }
            if reduced_motion {
                self.phys_x_px = pt.x as f32;
                self.phys_y_px = pt.y as f32;
                self.carrier_eff_dpi = hit_dpi;
                self.vx_dip = 0.0;
                self.vy_dip = 0.0;
                self.rot_deg = 0.0;
                self.skew_deg = 0.0;
                self.pod_lag_x = 0.0;
                self.pod_lag_y = 0.0;
            }
        }
    }

    pub fn tick_and_render(
        &mut self,
        main_hwnd: HWND,
        dt_ms: f32,
        now: Instant,
        reduced_motion: bool,
        unread_count: usize,
        tone: ShellTone,
        top_dwell_ms: u32,
    ) {
        if !self.is_active() {
            return;
        }
        let dt = dt_ms.clamp(4.0, 40.0);

        match self.phase {
            DragPhase::Rail => {
                if reduced_motion {
                    self.rail_leading_cur = self.rail_leading_target;
                    self.rail_vel = 0.0;
                    self.rail_pull_cur = 0.0;
                } else {
                    let a = 1.0 - (-dt * 0.032).exp();
                    let next = self.rail_leading_cur + (self.rail_leading_target - self.rail_leading_cur) * a;
                    let scale_dt = 16.67 / dt;
                    self.rail_vel = self.rail_vel * 0.5 + (next - self.rail_leading_cur) * scale_dt * 0.5;
                    self.rail_leading_cur = next;
                    self.rail_pull_cur += (self.rail_pull_target - self.rail_pull_cur) * 0.34;
                    if self.rail_vel.abs() < 0.08 {
                        self.rail_vel = 0.0;
                    }
                }
                self.carrier.hide();
                self.render_stage_a_rail(main_hwnd, tone);
            }
            DragPhase::Detached => {
                let tmon = self.monitors[self.target_mon_idx].clone();
                let t_dpi = compute_effective_dpi_for_monitor(tmon.work, tmon.dpi);
                if reduced_motion {
                    self.phys_x_px = self.cur_pt.x as f32;
                    self.phys_y_px = self.cur_pt.y as f32;
                    self.carrier_eff_dpi = t_dpi;
                    self.vx_dip = 0.0;
                    self.vy_dip = 0.0;
                    self.rot_deg = 0.0;
                    self.skew_deg = 0.0;
                    self.pod_lag_x = 0.0;
                    self.pod_lag_y = 0.0;
                    self.platen_deg = platen_deg_for_edge(self.target_edge);
                    self.platen_ext = 0.0;
                    self.platen_jaw_t = if self.target_perp_dip < PROX_LOCK_PLATEN_DIP {
                        1.0
                    } else {
                        0.0
                    };
                    self.wall_leading_cur = self.target_leading_dip;
                    self.wall_vel = 0.0;
                    self.trail.clear();
                } else {
                    let a = 1.0 - (-dt * 0.028).exp();
                    let nx = self.phys_x_px + (self.cur_pt.x as f32 - self.phys_x_px) * a;
                    let ny = self.phys_y_px + (self.cur_pt.y as f32 - self.phys_y_px) * a;
                    let scale_dt = 16.67 / dt;
                    self.carrier_eff_dpi += (t_dpi - self.carrier_eff_dpi) * 0.22;
                    let c_scale = (self.carrier_eff_dpi / 96.0).max(1.0);
                    let inst_vx = ((nx - self.phys_x_px) * scale_dt) / c_scale;
                    let inst_vy = ((ny - self.phys_y_px) * scale_dt) / c_scale;
                    self.vx_dip = self.vx_dip * 0.45 + inst_vx * 0.55;
                    self.vy_dip = self.vy_dip * 0.45 + inst_vy * 0.55;
                    self.phys_x_px = nx;
                    self.phys_y_px = ny;

                    let speed = self.vx_dip.hypot(self.vy_dip);
                    let t_rot = if speed < 0.25 {
                        0.0
                    } else {
                        let vy_bias = if self.vx_dip >= 0.0 { 0.16 } else { -0.16 };
                        (self.vx_dip * 0.52 + self.vy_dip * vy_bias).clamp(-11.0, 11.0)
                    };
                    let t_skew = if speed < 0.25 {
                        0.0
                    } else {
                        (-self.vx_dip * 0.36).clamp(-7.0, 7.0)
                    };
                    self.rot_deg += (t_rot - self.rot_deg) * 0.26;
                    self.skew_deg += (t_skew - self.skew_deg) * 0.26;
                    if self.rot_deg.abs() < 0.04 {
                        self.rot_deg = 0.0;
                    }
                    if self.skew_deg.abs() < 0.04 {
                        self.skew_deg = 0.0;
                    }

                    match self.style {
                        DragStyle::Morph => {
                            let lag_tx = (-self.vx_dip * 0.55).clamp(-8.0, 8.0);
                            let lag_ty = (-self.vy_dip * 0.55).clamp(-8.0, 8.0);
                            self.pod_lag_x += (lag_tx - self.pod_lag_x) * 0.24;
                            self.pod_lag_y += (lag_ty - self.pod_lag_y) * 0.24;
                        }
                        DragStyle::Platen => {
                            let tgt_deg = platen_deg_for_edge(self.target_edge);
                            self.platen_deg += short_angle_delta(tgt_deg, self.platen_deg) * 0.24;
                            let tgt_ext = compute_platen_extension(self.target_perp_dip);
                            self.platen_ext += (tgt_ext - self.platen_ext) * 0.22;
                            let jaw_tgt = if self.target_perp_dip < PROX_LOCK_PLATEN_DIP {
                                1.0
                            } else {
                                0.0
                            };
                            self.platen_jaw_t += (jaw_tgt - self.platen_jaw_t) * 0.28;
                        }
                        DragStyle::Beacon => {
                            let wa = 1.0 - (-dt * 0.036).exp();
                            let next_w = self.wall_leading_cur
                                + (self.target_leading_dip - self.wall_leading_cur) * wa;
                            self.wall_vel = self.wall_vel * 0.5
                                + (next_w - self.wall_leading_cur) * scale_dt * 0.5;
                            if self.wall_vel.abs() < 0.08 {
                                self.wall_vel = 0.0;
                            }
                            self.wall_leading_cur = next_w;
                            if speed > 0.6 {
                                let v_deg = self.vy_dip.atan2(self.vx_dip).to_degrees();
                                if !self.vel_angle_inited {
                                    self.vel_angle_deg = v_deg;
                                    self.vel_angle_inited = true;
                                } else {
                                    self.vel_angle_deg +=
                                        short_angle_delta(v_deg, self.vel_angle_deg) * 0.30;
                                }
                            }
                        }
                    }

                    if speed > 0.4 {
                        self.stripe_pos_dip = (self.stripe_pos_dip + 0.4 + speed * 0.35) % 16.0;
                    }

                    self.trail.push_back(TrailSample {
                        x_px: self.phys_x_px,
                        y_px: self.phys_y_px,
                        rot_deg: self.rot_deg,
                        skew_deg: self.skew_deg,
                    });
                    while self.trail.len() > 8 {
                        self.trail.pop_front();
                    }
                }
                match self.style {
                    DragStyle::Morph => {
                        self.render_stage_b_socket(&tmon, t_dpi, tone, top_dwell_ms, now, reduced_motion);
                        self.render_stage_b_carrier_morph(&tmon, unread_count, tone, now, reduced_motion);
                    }
                    DragStyle::Platen => {
                        self.render_stage_b_caliper(&tmon, t_dpi, tone, top_dwell_ms, now, reduced_motion);
                        self.render_stage_b_carrier_platen(&tmon, tone, now, reduced_motion);
                    }
                    DragStyle::Beacon => {
                        self.render_stage_b_beacon_edge(&tmon, t_dpi, unread_count, tone, top_dwell_ms, now, reduced_motion);
                        self.render_stage_b_carrier_beacon(&tmon, tone, now, reduced_motion);
                    }
                }
            }
            _ => {}
        }
    }

    pub fn commit(&mut self) -> Option<DragCommit> {
        if !self.is_active() {
            return None;
        }
        let target_mon = self.monitors[self.target_mon_idx].clone();
        let pref = if target_mon.is_primary {
            DockMonitorPref::Primary
        } else {
            DockMonitorPref::Secondary
        };
        let switched_edge =
            self.target_edge != self.orig_edge || self.target_mon_idx != self.orig_mon_idx;
        let out = DragCommit {
            edge: self.target_edge,
            offset_dip: self.target_offset_dip,
            monitor_pref: pref,
            monitor_device: Some(target_mon.device_name),
            switched_edge,
            from_expanded: self.from_expanded,
        };
        self.reset();
        Some(out)
    }

    pub fn cancel(&mut self) {
        self.reset();
    }

    pub fn reset(&mut self) {
        self.phase = DragPhase::Idle;
        self.from_expanded = false;
        self.carrier.hide();
        self.edge_win.hide();
        self.trail.clear();
        self.detach_start = None;
        self.sheen_start = None;
        self.edge_lock_start = None;
        self.platen_ext = 0.0;
        self.platen_jaw_t = 0.0;
        self.wall_vel = 0.0;
        self.edge_wipe_start = None;
        self.vel_angle_inited = false;
        self.home_angle_inited = false;
    }

    fn render_stage_a_rail(&mut self, main_hwnd: HWND, tone: ShellTone) {
        let mon = self.orig_mon.clone();
        let eff_dpi = self.orig_eff_dpi;
        let scale = (eff_dpi / 96.0).max(1.0);
        let edge = self.orig_edge;
        let sb = dims_for_edge(edge);
        let horiz = edge.is_horizontal();
        let offset_dip = self.rail_offset_dip();
        let (shell_rc, _) = compute_docked_shell_rect(
            mon.work,
            eff_dpi,
            edge,
            Some(offset_dip),
            sb.standby_w,
            sb.standby_h,
        );

        let along_pad = (84.0 * scale).round() as i32;
        let depth_px = ((if horiz { 82.0 } else { 216.0 }) * scale).round() as i32;
        let win_rc = match edge {
            DockEdge::Right => RECT {
                left: (mon.work.right - depth_px).max(mon.work.left),
                top: (shell_rc.top - along_pad).max(mon.work.top),
                right: mon.work.right,
                bottom: (shell_rc.bottom + along_pad).min(mon.work.bottom),
            },
            DockEdge::Left => RECT {
                left: mon.work.left,
                top: (shell_rc.top - along_pad).max(mon.work.top),
                right: (mon.work.left + depth_px).min(mon.work.right),
                bottom: (shell_rc.bottom + along_pad).min(mon.work.bottom),
            },
            DockEdge::Top => RECT {
                left: (shell_rc.left - along_pad).max(mon.work.left),
                top: mon.work.top,
                right: (shell_rc.right + along_pad).min(mon.work.right),
                bottom: (mon.work.top + depth_px).min(mon.work.bottom),
            },
            DockEdge::Bottom => RECT {
                left: (shell_rc.left - along_pad).max(mon.work.left),
                top: (mon.work.bottom - depth_px).max(mon.work.top),
                right: (shell_rc.right + along_pad).min(mon.work.right),
                bottom: mon.work.bottom,
            },
        };
        let win_w_px = (win_rc.right - win_rc.left).max(1);
        let win_h_px = (win_rc.bottom - win_rc.top).max(1);
        if !self.edge_win.surface.ensure_size(win_w_px, win_h_px) {
            return;
        }
        let w_dip = win_w_px as f32 / scale;
        let h_dip = win_h_px as f32 / scale;
        let sl = (shell_rc.left - win_rc.left) as f32 / scale;
        let st = (shell_rc.top - win_rc.top) as f32 / scale;
        let sr = (shell_rc.right - win_rc.left) as f32 / scale;
        let sbot = (shell_rc.bottom - win_rc.top) as f32 / scale;

        let max_lead = max_standby_offset_dip(mon.work, eff_dpi, edge, sb.standby_w, sb.standby_h);
        let mon_label = monitor_short_label(&mon, &self.monitors);
        let axis_char = if horiz { 'X' } else { 'Y' };
        let coord_str = match self.snapped_pct {
            Some(p) => format!(
                "DOCK:{} · {}:{} · {} · {}%",
                edge.code(),
                axis_char,
                self.rail_leading_cur.round() as i32,
                mon_label,
                p
            ),
            None => format!(
                "DOCK:{} · {}:{} · {}",
                edge.code(),
                axis_char,
                self.rail_leading_cur.round() as i32,
                mon_label
            ),
        };

        let rt = self.edge_win.rt.clone();
        let brush = self.edge_win.brush.clone();
        let factory = self.factory.clone();
        let pull = self.rail_pull_cur;
        let vel = self.rail_vel;
        let snapped = self.snapped_pct;

        let bind_rc = RECT {
            left: 0,
            top: 0,
            right: win_w_px,
            bottom: win_h_px,
        };
        if unsafe { rt.BindDC(self.edge_win.surface.mem_dc, &bind_rc) }.is_err() {
            return;
        }

        let hr = unsafe {
            rt.SetDpi(eff_dpi, eff_dpi);
            rt.SetTransform(&Matrix3x2::identity());
            rt.BeginDraw();
            rt.Clear(Some(&color_hex(0x000000, 0.0)));

            // 1. Local ±72 DIP ruler track flush against wall
            let rail_r = match edge {
                DockEdge::Right => RectF::new(w_dip - 6.0, (st - 72.0).max(0.0), w_dip, (sbot + 72.0).min(h_dip)),
                DockEdge::Left => RectF::new(0.0, (st - 72.0).max(0.0), 6.0, (sbot + 72.0).min(h_dip)),
                DockEdge::Top => RectF::new((sl - 72.0).max(0.0), 0.0, (sr + 72.0).min(w_dip), 6.0),
                DockEdge::Bottom => RectF::new((sl - 72.0).max(0.0), h_dip - 6.0, (sr + 72.0).min(w_dip), h_dip),
            };
            brush.SetColor(&color_hex(COL_CANVAS_ALPHA_RGB, 0.85));
            rt.FillRectangle(&rail_r.to_d2d(), &brush);
            brush.SetColor(&color_hex(COL_INK, 0.28));
            rt.DrawRectangle(&rail_r.inset(0.5, 0.5).to_d2d(), &brush, 1.0, None);

            brush.SetColor(&color_hex(COL_INK, 0.36));
            if !horiz {
                let mut y = rail_r.t + 12.0;
                while y < rail_r.b {
                    rt.FillRectangle(&D2D_RECT_F { left: rail_r.l, top: y, right: rail_r.r, bottom: y + 1.0 }, &brush);
                    y += 12.0;
                }
                // Active span bar
                brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
                rt.FillRectangle(&D2D_RECT_F { left: rail_r.l + 1.5, top: st, right: rail_r.l + 3.5, bottom: sbot }, &brush);
                // Motion wake streak
                if vel.abs() > 0.6 {
                    let wl = (vel.abs() * 2.1).clamp(0.0, 52.0);
                    let (wt, wb) = if vel > 0.0 {
                        ((st - wl).max(rail_r.t), st)
                    } else {
                        (sbot, (sbot + wl).min(rail_r.b))
                    };
                    brush.SetColor(&color_hex(tone.signal_rgb(), (vel.abs() / 14.0).clamp(0.0, 0.72)));
                    rt.FillRectangle(&D2D_RECT_F { left: rail_r.l + 1.5, top: wt, right: rail_r.l + 3.5, bottom: wb }, &brush);
                }
                // 25/50/75% triangular notches
                for pct in [25u8, 50u8, 75u8] {
                    let mark_world_y = mon.work.top as f32 / scale + max_lead * (pct as f32 / 100.0) + sb.standby_h * 0.5;
                    let ny = mark_world_y - win_rc.top as f32 / scale;
                    if ny >= rail_r.t && ny <= rail_r.b {
                        let pts = if edge == DockEdge::Right {
                            [
                                D2D_POINT_2F { x: rail_r.l - 6.0, y: ny - 4.0 },
                                D2D_POINT_2F { x: rail_r.l - 1.0, y: ny },
                                D2D_POINT_2F { x: rail_r.l - 6.0, y: ny + 4.0 },
                            ]
                        } else {
                            [
                                D2D_POINT_2F { x: rail_r.r + 6.0, y: ny - 4.0 },
                                D2D_POINT_2F { x: rail_r.r + 1.0, y: ny },
                                D2D_POINT_2F { x: rail_r.r + 6.0, y: ny + 4.0 },
                            ]
                        };
                        if let Some(geo) = create_polygon_geo(&factory, &pts) {
                            let c = if snapped == Some(pct) { tone.signal_rgb() } else { COL_INK };
                            brush.SetColor(&color_hex(c, 1.0));
                            rt.FillGeometry(&geo, &brush, None);
                        }
                    }
                }
            } else {
                let mut x = rail_r.l + 12.0;
                while x < rail_r.r {
                    rt.FillRectangle(&D2D_RECT_F { left: x, top: rail_r.t, right: x + 1.0, bottom: rail_r.b }, &brush);
                    x += 12.0;
                }
                brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
                rt.FillRectangle(&D2D_RECT_F { left: sl, top: rail_r.t + 1.5, right: sr, bottom: rail_r.t + 3.5 }, &brush);
                if vel.abs() > 0.6 {
                    let wl = (vel.abs() * 2.1).clamp(0.0, 52.0);
                    let (wlx, wrx) = if vel > 0.0 {
                        ((sl - wl).max(rail_r.l), sl)
                    } else {
                        (sr, (sr + wl).min(rail_r.r))
                    };
                    brush.SetColor(&color_hex(tone.signal_rgb(), (vel.abs() / 14.0).clamp(0.0, 0.72)));
                    rt.FillRectangle(&D2D_RECT_F { left: wlx, top: rail_r.t + 1.5, right: wrx, bottom: rail_r.t + 3.5 }, &brush);
                }
                for pct in [25u8, 50u8, 75u8] {
                    let mark_world_x = mon.work.left as f32 / scale + max_lead * (pct as f32 / 100.0) + sb.standby_w * 0.5;
                    let nx = mark_world_x - win_rc.left as f32 / scale;
                    if nx >= rail_r.l && nx <= rail_r.r {
                        let pts = if edge == DockEdge::Top {
                            [
                                D2D_POINT_2F { x: nx - 4.0, y: rail_r.b + 6.0 },
                                D2D_POINT_2F { x: nx, y: rail_r.b + 1.0 },
                                D2D_POINT_2F { x: nx + 4.0, y: rail_r.b + 6.0 },
                            ]
                        } else {
                            [
                                D2D_POINT_2F { x: nx - 4.0, y: rail_r.t - 6.0 },
                                D2D_POINT_2F { x: nx, y: rail_r.t - 1.0 },
                                D2D_POINT_2F { x: nx + 4.0, y: rail_r.t - 6.0 },
                            ]
                        };
                        if let Some(geo) = create_polygon_geo(&factory, &pts) {
                            let c = if snapped == Some(pct) { tone.signal_rgb() } else { COL_INK };
                            brush.SetColor(&color_hex(c, 1.0));
                            rt.FillGeometry(&geo, &brush, None);
                        }
                    }
                }
            }

            // 2. Elastic pull-off tension bridge (turns #F6540E above 75%)
            if pull > 0.4 {
                let tb_rgb = if pull / 9.0 > 0.75 { COL_ORANGE } else { tone.signal_rgb() };
                brush.SetColor(&color_hex(tb_rgb, 1.0));
                if !horiz {
                    let (bl, br) = if edge == DockEdge::Right {
                        (w_dip - pull, w_dip)
                    } else {
                        (0.0, pull)
                    };
                    let y1 = st + (sbot - st) * 0.3;
                    let y2 = st + (sbot - st) * 0.7;
                    draw_dashed_hline(&rt, &brush, bl, br, y1, 3.0, 2.0);
                    draw_dashed_hline(&rt, &brush, bl, br, y1 + 1.0, 3.0, 2.0);
                    draw_dashed_hline(&rt, &brush, bl, br, y2, 3.0, 2.0);
                    draw_dashed_hline(&rt, &brush, bl, br, y2 + 1.0, 3.0, 2.0);
                } else {
                    let (bt, bb) = if edge == DockEdge::Top {
                        (0.0, pull)
                    } else {
                        (h_dip - pull, h_dip)
                    };
                    for frac in [0.3f32, 0.7f32] {
                        let bx = sl + (sr - sl) * frac;
                        let mut y = bt;
                        while y < bb {
                            let y2 = (y + 3.0).min(bb);
                            rt.FillRectangle(&D2D_RECT_F { left: bx, top: y, right: bx + 2.0, bottom: y2 }, &brush);
                            y += 5.0;
                        }
                    }
                }
            }

            // 3. Inline dark-graphite chamfered coordinate tag
            let tag_w = (coord_str.chars().count() as f32 * 6.2 + 20.0).clamp(112.0, 196.0);
            let tag_h = 22.0;
            let tag_r = match edge {
                DockEdge::Right => {
                    let tr = (w_dip - sb.standby_w - 10.0 - pull).max(tag_w + 4.0);
                    let tt = ((st + sbot - tag_h) * 0.5).clamp(4.0, (h_dip - tag_h - 4.0).max(4.0));
                    RectF::new(tr - tag_w, tt, tr, tt + tag_h)
                }
                DockEdge::Left => {
                    let tl = (sb.standby_w + 10.0 + pull).min((w_dip - tag_w - 4.0).max(4.0));
                    let tt = ((st + sbot - tag_h) * 0.5).clamp(4.0, (h_dip - tag_h - 4.0).max(4.0));
                    RectF::new(tl, tt, tl + tag_w, tt + tag_h)
                }
                DockEdge::Top => {
                    let tl = (sl + 10.0).clamp(4.0, (w_dip - tag_w - 4.0).max(4.0));
                    let tt = (sb.standby_h + 10.0 + pull).min((h_dip - tag_h - 4.0).max(4.0));
                    RectF::new(tl, tt, tl + tag_w, tt + tag_h)
                }
                DockEdge::Bottom => {
                    let tl = (sl + 10.0).clamp(4.0, (w_dip - tag_w - 4.0).max(4.0));
                    let tb = (h_dip - sb.standby_h - 10.0 - pull).max(tag_h + 4.0);
                    RectF::new(tl, tb - tag_h, tl + tag_w, tb)
                }
            };
            if let Some(sh) = create_single_chamfer_geo(&factory, tag_r.offset(3.0, 3.0), ChamferCorner::TopRight, 6.0) {
                brush.SetColor(&color_hex(COL_INK, 0.35));
                rt.FillGeometry(&sh, &brush, None);
            }
            if let Some(bg) = create_single_chamfer_geo(&factory, tag_r, ChamferCorner::TopRight, 6.0) {
                brush.SetColor(&color_hex(COL_GRAPHITE, 1.0));
                rt.FillGeometry(&bg, &brush, None);
            }
            brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
            rt.FillRectangle(&D2D_RECT_F { left: tag_r.l, top: tag_r.t, right: tag_r.l + 3.0, bottom: tag_r.b }, &brush);
            let tw: Vec<u16> = coord_str.encode_utf16().collect();
            brush.SetColor(&color_hex(COL_PAPER, 1.0));
            rt.DrawText(
                &tw,
                &self.fmt_tag,
                &RectF::new(tag_r.l + 9.0, tag_r.t, tag_r.r - 6.0, tag_r.b).to_d2d(),
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );

            rt.EndDraw(None, None)
        };
        if hr.is_ok() {
            self.edge_win
                .present(win_rc.left, win_rc.top, win_w_px, win_h_px, Some(main_hwnd));
        }
    }

    fn render_stage_b_socket(
        &mut self,
        mon: &MonitorInfoData,
        eff_dpi: f32,
        tone: ShellTone,
        top_dwell_ms: u32,
        now: Instant,
        reduced_motion: bool,
    ) {
        let scale = (eff_dpi / 96.0).max(1.0);
        let edge = self.target_edge;
        let horiz = edge.is_horizontal();
        let sb = dims_for_edge(edge);
        let (sock_rc, _) = compute_docked_shell_rect(
            mon.work,
            eff_dpi,
            edge,
            Some(self.target_offset_dip),
            sb.standby_w,
            sb.standby_h,
        );
        let has_seam = edge == DockEdge::Top
            && top_dwell_ms > 0
            && monitor_has_top_seam(mon, &self.monitors);
        let pad_dip = 16.0;
        let (pl, pt, pr, pb) = match edge {
            DockEdge::Right => (pad_dip, pad_dip, 0.0, pad_dip),
            DockEdge::Left => (0.0, pad_dip, pad_dip, pad_dip),
            DockEdge::Top => (pad_dip, 0.0, pad_dip, if has_seam { 38.0 } else { pad_dip }),
            DockEdge::Bottom => (pad_dip, pad_dip, pad_dip, 0.0),
        };
        let win_rc = RECT {
            left: (sock_rc.left - (pl * scale).round() as i32).max(mon.work.left),
            top: (sock_rc.top - (pt * scale).round() as i32).max(mon.work.top),
            right: (sock_rc.right + (pr * scale).round() as i32).min(mon.work.right),
            bottom: (sock_rc.bottom + (pb * scale).round() as i32).min(mon.work.bottom),
        };
        let win_w_px = (win_rc.right - win_rc.left).max(1);
        let win_h_px = (win_rc.bottom - win_rc.top).max(1);
        if !self.edge_win.surface.ensure_size(win_w_px, win_h_px) {
            return;
        }
        let w_dip = win_w_px as f32 / scale;
        let sock = RectF::new(
            (sock_rc.left - win_rc.left) as f32 / scale,
            (sock_rc.top - win_rc.top) as f32 / scale,
            (sock_rc.right - win_rc.left) as f32 / scale,
            (sock_rc.bottom - win_rc.top) as f32 / scale,
        );
        let near_wall = self.target_perp_dip < PROX_LOCK_MORPH_DIP;
        let corner = shell_chamfer_corner(edge);
        let dip_val = self.target_leading_dip.round() as i32;

        let rt = self.edge_win.rt.clone();
        let brush = self.edge_win.brush.clone();
        let factory = self.factory.clone();

        let bind_rc = RECT {
            left: 0,
            top: 0,
            right: win_w_px,
            bottom: win_h_px,
        };
        if unsafe { rt.BindDC(self.edge_win.surface.mem_dc, &bind_rc) }.is_err() {
            return;
        }

        let hr = unsafe {
            rt.SetDpi(eff_dpi, eff_dpi);
            rt.SetTransform(&Matrix3x2::identity());
            rt.BeginDraw();
            rt.Clear(Some(&color_hex(0x000000, 0.0)));

            let bg_rgb = if near_wall {
                match tone {
                    ShellTone::Caution => COL_PAPER_CAUTION,
                    ShellTone::Unread => 0xE2F3FC,
                    ShellTone::Standby => 0xE9EBE7,
                }
            } else {
                COL_RECESSED
            };
            let border_rgb = if near_wall { tone.signal_rgb() } else { COL_INK };

            // Outer frame + recessed grid interior
            if let Some(og) = create_single_chamfer_geo(&factory, sock, corner, 8.0) {
                brush.SetColor(&color_hex(border_rgb, 1.0));
                rt.FillGeometry(&og, &brush, None);
            }
            let (il, it, ir, ib) = match edge {
                DockEdge::Right => (1.5, 1.5, 0.0, 1.5),
                DockEdge::Left => (0.0, 1.5, 1.5, 1.5),
                DockEdge::Top => (1.5, 0.0, 1.5, 1.5),
                DockEdge::Bottom => (1.5, 1.5, 1.5, 0.0),
            };
            let inner = RectF::new(sock.l + il, sock.t + it, sock.r - ir, sock.b - ib);
            if let Some(ig) = create_single_chamfer_geo(&factory, inner, corner, 7.0) {
                push_geo_layer(&rt, &self.edge_win.layer, inner, &ig, 0.92);
                brush.SetColor(&color_hex(bg_rgb, 1.0));
                rt.FillRectangle(&inner.to_d2d(), &brush);
                draw_grid_bg(&rt, &brush, inner, 12.0);
                rt.PopLayer();
            }

            // 4.5 DIP wall signal rail + 3 recessed #111315 notch cutouts matching MORPH-HULL teeth
            let rail = match edge {
                DockEdge::Right => RectF::new(sock.r - 4.5, sock.t, sock.r, sock.b),
                DockEdge::Left => RectF::new(sock.l, sock.t, sock.l + 4.5, sock.b),
                DockEdge::Top => RectF::new(sock.l, sock.t, sock.r, sock.t + 4.5),
                DockEdge::Bottom => RectF::new(sock.l, sock.b - 4.5, sock.r, sock.b),
            };
            brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
            rt.FillRectangle(&rail.to_d2d(), &brush);
            brush.SetColor(&color_hex(COL_INK, 1.0));
            if !horiz {
                for frac in [0.18f32, 0.50f32, 0.82f32] {
                    let ny = sock.t + sock.h() * frac - 4.0;
                    rt.FillRectangle(&D2D_RECT_F { left: rail.l, top: ny, right: rail.r, bottom: ny + 8.0 }, &brush);
                }
            } else {
                for frac in [0.20f32, 0.50f32, 0.80f32] {
                    let nx = sock.l + sock.w() * frac - 4.0;
                    rt.FillRectangle(&D2D_RECT_F { left: nx, top: rail.t, right: nx + 8.0, bottom: rail.b }, &brush);
                }
            }

            // Readout
            brush.SetColor(&color_hex(COL_INK, 1.0));
            if horiz {
                let txt = format!(
                    "{}:{} {} X:{}",
                    if near_wall { "LOCK" } else { "SLOT" },
                    edge.code(),
                    dock_arrow(edge),
                    dip_val
                );
                let tw: Vec<u16> = txt.encode_utf16().collect();
                rt.DrawText(
                    &tw,
                    &self.fmt_socket_h,
                    &inner.to_d2d(),
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            } else {
                let txt = format!(
                    "{}\n{}\n{}",
                    if near_wall { "LCK" } else { edge.code() },
                    dock_arrow(edge),
                    dip_val
                );
                let tw: Vec<u16> = txt.encode_utf16().collect();
                rt.DrawText(
                    &tw,
                    &self.fmt_socket_v,
                    &inner.inset(2.0, 12.0).to_d2d(),
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }

            // Steady op-lock corner reticles
            let (ret_scale, ret_alpha) = self.sample_lock_reticle(now, reduced_motion);
            draw_reticles_4corner(
                &rt,
                &brush,
                sock.inset(-6.0, -6.0),
                10.0,
                2.0,
                ret_scale,
                ret_alpha,
                tone.signal_rgb(),
            );

            // Top-seam anti-accidental warning badge on M2 top edge
            if has_seam {
                draw_seam_badge(
                    &rt,
                    &brush,
                    &self.fmt_seam,
                    top_dwell_ms,
                    sock.l,
                    sock.b + 10.0,
                    w_dip,
                );
            }

            rt.EndDraw(None, None)
        };
        if hr.is_ok() {
            self.edge_win
                .present(win_rc.left, win_rc.top, win_w_px, win_h_px, Some(HWND_TOPMOST));
        }
    }

    fn compute_detach_pop_scale(&mut self, now: Instant, reduced_motion: bool) -> f32 {
        if reduced_motion {
            return 1.0;
        }
        let Some(ds) = self.detach_start else {
            return 1.0;
        };
        let elapsed = now.saturating_duration_since(ds).as_secs_f32() * 1000.0;
        if elapsed < 160.0 {
            let p = elapsed / 160.0;
            if p < 0.45 {
                let e = p / 0.45;
                0.86 + (1.05 - 0.86) * (1.0 - (1.0 - e).powi(3))
            } else {
                let e = (p - 0.45) / 0.55;
                1.05 + (1.0 - 1.05) * (1.0 - (1.0 - e).powi(3))
            }
        } else {
            self.detach_start = None;
            1.0
        }
    }

    fn sample_sheen(&mut self, now: Instant) -> Option<f32> {
        let sheen_p = self.sheen_start.and_then(|s| {
            let t = now.saturating_duration_since(s).as_secs_f32() * 1000.0 / 240.0;
            if t >= 1.0 { None } else { Some(t) }
        });
        if sheen_p.is_none() {
            self.sheen_start = None;
        }
        sheen_p
    }

    fn sample_lock_reticle(&self, now: Instant, reduced_motion: bool) -> (f32, f32) {
        if reduced_motion {
            (1.0, 1.0)
        } else if let Some(ls) = self.edge_lock_start {
            let p = (now.saturating_duration_since(ls).as_secs_f32() * 1000.0 / 200.0).clamp(0.0, 1.0);
            let e = EASE_OP.eval(p);
            (lerp(1.22, 1.0, e), e)
        } else {
            (1.0, 1.0)
        }
    }

    fn render_stage_b_carrier_morph(
        &mut self,
        target_mon: &MonitorInfoData,
        unread_count: usize,
        tone: ShellTone,
        now: Instant,
        reduced_motion: bool,
    ) {
        let eff_dpi = self.carrier_eff_dpi.max(96.0);
        let scale = eff_dpi / 96.0;
        let win_w_px = (CARRIER_MORPH_W_DIP * scale).round() as i32;
        let win_h_px = (CARRIER_MORPH_H_DIP * scale).round() as i32;
        let dst_x = (self.phys_x_px - win_w_px as f32 * 0.5).round() as i32;
        let dst_y = (self.phys_y_px - win_h_px as f32 * 0.5).round() as i32;
        if !self.carrier.surface.ensure_size(win_w_px, win_h_px) {
            return;
        }

        let pop_scale = self.compute_detach_pop_scale(now, reduced_motion);

        let edge = self.target_edge;
        let horiz = edge.is_horizontal();
        let hw = self.hull_w_anim.value(now);
        let hh = self.hull_h_anim.value(now);
        let (hx, hy, px, py) = match edge {
            DockEdge::Right => (46.0, 0.0, -38.0, 0.0),
            DockEdge::Left => (-46.0, 0.0, 38.0, 0.0),
            DockEdge::Top => (0.0, -34.0, 0.0, 24.0),
            DockEdge::Bottom => (0.0, 34.0, 0.0, -24.0),
        };
        let cx = CARRIER_MORPH_W_DIP * 0.5;
        let cy = CARRIER_MORPH_H_DIP * 0.5;
        let hull_cx = cx + hx;
        let hull_cy = cy + hy;
        let pod_ox = px + self.pod_lag_x;
        let pod_oy = py + self.pod_lag_y;
        let pod_cx = cx + pod_ox;
        let pod_cy = cy + pod_oy;

        let speed = self.vx_dip.hypot(self.vy_dip);
        let (sx, sy) = if reduced_motion {
            (1.0, 1.0)
        } else {
            axis_aware_stretch(self.vx_dip, self.vy_dip)
        };
        let sh_x = if reduced_motion { 5.0 } else { (5.0 - self.vx_dip * 0.45).clamp(-11.0, 14.0) };
        let sh_y = if reduced_motion { 6.0 } else { (6.0 - self.vy_dip * 0.45).clamp(-9.0, 15.0) };
        let sheen_p = self.sample_sheen(now);

        let mon_label = monitor_short_label(target_mon, &self.monitors);
        let cross_mon = self.target_mon_idx != self.orig_mon_idx;
        let pod_top = if cross_mon {
            format!("→ {} ({}%)", mon_label, ((target_mon.dpi as f32 / 96.0) * 100.0).round() as u32)
        } else {
            format!("{} · MATE", mon_label)
        };
        let pod_pos = format!(
            "{}:{}",
            if horiz { 'X' } else { 'Y' },
            self.target_leading_dip.round() as i32
        );
        let count_str = format!("{:02}", unread_count.min(99));
        let code_str = match tone {
            ShellTone::Caution => "CAU",
            ShellTone::Unread => "NEW",
            ShellTone::Standby => "RDY",
        };
        let count_rgb = if tone == ShellTone::Standby { 0xDCE2E8 } else { tone.signal_rgb() };
        let corner = shell_chamfer_corner(edge);

        let rt = self.carrier.rt.clone();
        let brush = self.carrier.brush.clone();
        let factory = self.factory.clone();

        let bind_rc = RECT {
            left: 0,
            top: 0,
            right: win_w_px,
            bottom: win_h_px,
        };
        if unsafe { rt.BindDC(self.carrier.surface.mem_dc, &bind_rc) }.is_err() {
            return;
        }

        let hr = unsafe {
            rt.SetDpi(eff_dpi, eff_dpi);
            rt.SetTransform(&Matrix3x2::identity());
            rt.BeginDraw();
            rt.Clear(Some(&color_hex(0x000000, 0.0)));

            // 1. 360° perimeter-cleared tail speed lines
            if !reduced_motion {
                draw_speed_lines(
                    &rt,
                    &brush,
                    cx,
                    cy,
                    self.vx_dip,
                    self.vy_dip,
                    64.0,
                    54.0,
                    tone,
                );
            }

            // 2. Dual matching geometric afterimage ghosts
            if !reduced_motion && !self.trail.is_empty() {
                let len = self.trail.len();
                let hull_base = RectF::new(hull_cx - hw * 0.5, hull_cy - hh * 0.5, hull_cx + hw * 0.5, hull_cy + hh * 0.5);
                if let Some(g_geo) = create_single_chamfer_geo(&factory, hull_base, corner, 8.0) {
                    if let Some(t2) = self.trail.get(len.saturating_sub(6)) {
                        let op2 = ((speed - 4.0) / 16.0).clamp(0.0, 0.20);
                        if op2 > 0.01 {
                            let dx = (t2.x_px - self.phys_x_px) / scale;
                            let dy = (t2.y_px - self.phys_y_px) / scale;
                            rt.SetTransform(&affine_transform(hull_cx, hull_cy, dx, dy, t2.rot_deg, t2.skew_deg, 1.0, 1.0));
                            brush.SetColor(&color_hex(tone.signal_rgb(), op2));
                            rt.DrawGeometry(&g_geo, &brush, 1.5, None);
                        }
                    }
                    if let Some(t1) = self.trail.get(len.saturating_sub(3)) {
                        let op1 = ((speed - 2.2) / 14.0).clamp(0.0, 0.38);
                        if op1 > 0.01 {
                            let dx = (t1.x_px - self.phys_x_px) / scale;
                            let dy = (t1.y_px - self.phys_y_px) / scale;
                            rt.SetTransform(&affine_transform(hull_cx, hull_cy, dx, dy, t1.rot_deg, t1.skew_deg, 1.0, 1.0));
                            brush.SetColor(&color_hex(tone.signal_rgb(), op1));
                            rt.FillGeometry(&g_geo, &brush, None);
                            brush.SetColor(&color_hex(COL_INK, op1));
                            rt.DrawGeometry(&g_geo, &brush, 1.5, None);
                        }
                    }
                    rt.SetTransform(&Matrix3x2::identity());
                }
            }

            // 3. Articulated orthogonal elbow leader strut connecting hull ↔ horizon-locked pod
            let (mut ax, mut ay, mut bx, mut by) = (hull_cx, hull_cy, pod_cx, pod_cy);
            match edge {
                DockEdge::Right => { ax -= hw * 0.5; bx += POD_W * 0.5; }
                DockEdge::Left => { ax += hw * 0.5; bx -= POD_W * 0.5; }
                DockEdge::Top => { ay += hh * 0.5; by -= POD_H * 0.5; }
                DockEdge::Bottom => { ay -= hh * 0.5; by += POD_H * 0.5; }
            }
            if let Ok(sg) = factory.CreatePathGeometry() {
                if let Ok(sink) = sg.Open() {
                    sink.BeginFigure(D2D_POINT_2F { x: ax, y: ay }, D2D1_FIGURE_BEGIN_HOLLOW);
                    if horiz {
                        let my = (ay + by) * 0.5;
                        sink.AddLines(&[
                            D2D_POINT_2F { x: ax, y: my },
                            D2D_POINT_2F { x: bx, y: my },
                            D2D_POINT_2F { x: bx, y: by },
                        ]);
                    } else {
                        let mx = (ax + bx) * 0.5;
                        sink.AddLines(&[
                            D2D_POINT_2F { x: mx, y: ay },
                            D2D_POINT_2F { x: mx, y: by },
                            D2D_POINT_2F { x: bx, y: by },
                        ]);
                    }
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    let _ = sink.Close();
                    brush.SetColor(&color_hex(COL_INK, 1.0));
                    rt.DrawGeometry(&sg, &brush, 1.5, None);
                }
            }
            for (jx, jy) in [(ax, ay), (bx, by)] {
                let jr = D2D_RECT_F { left: jx - 2.5, top: jy - 2.5, right: jx + 2.5, bottom: jy + 2.5 };
                brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
                rt.FillRectangle(&jr, &brush);
                brush.SetColor(&color_hex(COL_INK, 1.0));
                rt.DrawRectangle(&jr, &brush, 1.0, None);
            }

            // 4. Primary 1:1 true-form morphing slider hull
            let hull_r = RectF::new(hull_cx - hw * 0.5, hull_cy - hh * 0.5, hull_cx + hw * 0.5, hull_cy + hh * 0.5);
            rt.SetTransform(&affine_transform(
                hull_cx,
                hull_cy,
                0.0,
                0.0,
                self.rot_deg,
                self.skew_deg,
                pop_scale * sx,
                pop_scale * sy,
            ));

            // Hard 0-blur shadow
            if let Some(sh_geo) = create_single_chamfer_geo(&factory, hull_r.offset(sh_x, sh_y), corner, 8.0) {
                brush.SetColor(&color_hex(COL_INK, 0.34));
                rt.FillGeometry(&sh_geo, &brush, None);
            }

            // 3 protruding #111315 alignment teeth on the flat wall-facing edge
            brush.SetColor(&color_hex(COL_INK, 1.0));
            if !horiz {
                for frac in [0.18f32, 0.50f32, 0.82f32] {
                    let ty = hull_r.t + hull_r.h() * frac - 3.5;
                    let (tl, tr) = if edge == DockEdge::Right {
                        (hull_r.r, hull_r.r + 3.0)
                    } else {
                        (hull_r.l - 3.0, hull_r.l)
                    };
                    rt.FillRectangle(&D2D_RECT_F { left: tl, top: ty, right: tr, bottom: ty + 7.0 }, &brush);
                }
            } else {
                for frac in [0.20f32, 0.50f32, 0.80f32] {
                    let tx = hull_r.l + hull_r.w() * frac - 3.5;
                    let (tt, tb) = if edge == DockEdge::Top {
                        (hull_r.t - 3.0, hull_r.t)
                    } else {
                        (hull_r.b, hull_r.b + 3.0)
                    };
                    rt.FillRectangle(&D2D_RECT_F { left: tx, top: tt, right: tx + 7.0, bottom: tb }, &brush);
                }
            }

            // Outer 2 DIP #111315 border
            if let Some(og) = create_single_chamfer_geo(&factory, hull_r, corner, 8.0) {
                brush.SetColor(&color_hex(COL_INK, 1.0));
                rt.FillGeometry(&og, &brush, None);
            }

            // Inner filled body clipped to chamfer
            let hi = hull_r.inset(2.0, 2.0);
            if let Some(ig) = create_single_chamfer_geo(&factory, hi, corner, 6.8) {
                push_geo_layer(&rt, &self.carrier.layer, hi, &ig, 1.0);
                let hull_bg = if tone == ShellTone::Caution { COL_PAPER_CAUTION } else { COL_PAPER };
                brush.SetColor(&color_hex(hull_bg, 1.0));
                rt.FillRectangle(&hi.to_d2d(), &brush);

                if !horiz {
                    let pad_r = if edge == DockEdge::Right { 4.5 } else { 0.0 };
                    let pad_l = if edge == DockEdge::Left { 4.5 } else { 0.0 };
                    let content_l = hi.l + pad_l;
                    let content_r = hi.r - pad_r;
                    let hz_r = RectF::new(content_l, hi.t, content_r, hi.t + 14.0);
                    draw_hazard_stripes_scrolled(&factory, &rt, &brush, hz_r, tone, edge == DockEdge::Left, self.stripe_pos_dip);

                    let bay_r = RectF::new(content_l, hi.t + 14.0, content_r, hi.t + 58.0);
                    let bay_pts = [
                        D2D_POINT_2F { x: bay_r.l, y: bay_r.t },
                        D2D_POINT_2F { x: bay_r.r, y: bay_r.t },
                        D2D_POINT_2F { x: bay_r.r, y: bay_r.b - 6.0 },
                        D2D_POINT_2F { x: bay_r.l, y: bay_r.b },
                    ];
                    if let Some(bg) = create_polygon_geo(&factory, &bay_pts) {
                        brush.SetColor(&color_hex(COL_GRAPHITE, 1.0));
                        rt.FillGeometry(&bg, &brush, None);
                    }
                    let dcx = (content_l + content_r) * 0.5;
                    brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
                    rt.FillRectangle(&D2D_RECT_F { left: dcx - 2.5, top: bay_r.t + 8.0, right: dcx + 2.5, bottom: bay_r.t + 13.0 }, &brush);
                    let cw: Vec<u16> = count_str.encode_utf16().collect();
                    brush.SetColor(&color_hex(count_rgb, 1.0));
                    rt.DrawText(&cw, &self.fmt_hull_count, &D2D_RECT_F { left: bay_r.l, top: bay_r.t + 16.0, right: bay_r.r, bottom: bay_r.b - 4.0 }, &brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);

                    let code_w: Vec<u16> = code_str.encode_utf16().collect();
                    brush.SetColor(&color_hex(COL_TEXT, 1.0));
                    rt.DrawText(&code_w, &self.fmt_hull_code, &D2D_RECT_F { left: content_l, top: bay_r.b + 4.0, right: content_r, bottom: bay_r.b + 20.0 }, &brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);

                    let arrow_w: Vec<u16> = dock_arrow(edge).encode_utf16().collect();
                    brush.SetColor(&color_hex(COL_INK, 1.0));
                    rt.DrawText(&arrow_w, &self.fmt_hull_count, &D2D_RECT_F { left: content_l, top: hi.b - 24.0, right: content_r, bottom: hi.b - 4.0 }, &brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
                } else {
                    let pad_t = if edge == DockEdge::Top { 4.5 } else { 0.0 };
                    let pad_b = if edge == DockEdge::Bottom { 4.5 } else { 0.0 };
                    let content_t = hi.t + pad_t;
                    let content_b = hi.b - pad_b;
                    let hz_r = RectF::new(hi.r - 16.0, content_t, hi.r, content_b);
                    draw_hazard_stripes_scrolled(&factory, &rt, &brush, hz_r, tone, false, self.stripe_pos_dip);

                    let bay_r = RectF::new(hz_r.l - 48.0, content_t, hz_r.l, content_b);
                    let bay_pts = [
                        D2D_POINT_2F { x: bay_r.l + 8.0, y: bay_r.t },
                        D2D_POINT_2F { x: bay_r.r, y: bay_r.t },
                        D2D_POINT_2F { x: bay_r.r, y: bay_r.b },
                        D2D_POINT_2F { x: bay_r.l, y: bay_r.b },
                    ];
                    if let Some(bg) = create_polygon_geo(&factory, &bay_pts) {
                        brush.SetColor(&color_hex(COL_GRAPHITE, 1.0));
                        rt.FillGeometry(&bg, &brush, None);
                    }
                    let mid_y = (content_t + content_b) * 0.5;
                    brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
                    rt.FillRectangle(&D2D_RECT_F { left: bay_r.l + 12.0, top: mid_y - 2.5, right: bay_r.l + 17.0, bottom: mid_y + 2.5 }, &brush);
                    let cw: Vec<u16> = count_str.encode_utf16().collect();
                    brush.SetColor(&color_hex(count_rgb, 1.0));
                    rt.DrawText(&cw, &self.fmt_hull_count_h, &D2D_RECT_F { left: bay_r.l + 19.0, top: bay_r.t, right: bay_r.r - 4.0, bottom: bay_r.b }, &brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);

                    let code_w: Vec<u16> = code_str.encode_utf16().collect();
                    brush.SetColor(&color_hex(COL_TEXT, 1.0));
                    rt.DrawText(&code_w, &self.fmt_hull_code, &D2D_RECT_F { left: hi.l + 6.0, top: content_t, right: hi.l + 44.0, bottom: content_b }, &brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);

                    let arrow_w: Vec<u16> = dock_arrow(edge).encode_utf16().collect();
                    brush.SetColor(&color_hex(COL_INK, 1.0));
                    rt.DrawText(&arrow_w, &self.fmt_hull_count_h, &D2D_RECT_F { left: bay_r.l - 22.0, top: content_t, right: bay_r.l - 4.0, bottom: content_b }, &brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
                }

                // 4.5 DIP solid magnetic contact rail flush on wall-facing edge
                let mrail = match edge {
                    DockEdge::Right => RectF::new(hi.r - 4.5, hi.t, hi.r, hi.b),
                    DockEdge::Left => RectF::new(hi.l, hi.t, hi.l + 4.5, hi.b),
                    DockEdge::Top => RectF::new(hi.l, hi.t, hi.r, hi.t + 4.5),
                    DockEdge::Bottom => RectF::new(hi.l, hi.b - 4.5, hi.r, hi.b),
                };
                brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
                rt.FillRectangle(&mrail.to_d2d(), &brush);

                if let Some(sp) = sheen_p {
                    draw_sheen_105(&rt, hi, sp, 0.72);
                }
                rt.PopLayer();
            }

            // 5. Horizon-locked Gimbal Telemetry Pod (ALWAYS 0° rotation!)
            rt.SetTransform(&affine_transform(pod_cx, pod_cy, 0.0, 0.0, 0.0, 0.0, pop_scale, pop_scale));
            let pod_r = RectF::new(pod_cx - POD_W * 0.5, pod_cy - POD_H * 0.5, pod_cx + POD_W * 0.5, pod_cy + POD_H * 0.5);
            if let Some(psh) = create_single_chamfer_geo(&factory, pod_r.offset(3.0, 4.0), ChamferCorner::TopRight, 7.0) {
                brush.SetColor(&color_hex(COL_INK, 0.34));
                rt.FillGeometry(&psh, &brush, None);
            }
            if let Some(pog) = create_single_chamfer_geo(&factory, pod_r, ChamferCorner::TopRight, 7.0) {
                brush.SetColor(&color_hex(COL_INK, 1.0));
                rt.FillGeometry(&pog, &brush, None);
            }
            let pi = pod_r.inset(1.5, 1.5);
            if let Some(pig) = create_single_chamfer_geo(&factory, pi, ChamferCorner::TopRight, 6.0) {
                push_geo_layer(&rt, &self.carrier.layer, pi, &pig, 1.0);
                brush.SetColor(&color_hex(COL_PAPER, 1.0));
                rt.FillRectangle(&pi.to_d2d(), &brush);

                // Left 42 DIP dark mini-monitor bay
                let map_r = RectF::new(pi.l, pi.t, pi.l + 42.0, pi.b);
                brush.SetColor(&color_hex(COL_GRAPHITE, 1.0));
                rt.FillRectangle(&map_r.to_d2d(), &brush);
                brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
                rt.FillRectangle(&D2D_RECT_F { left: map_r.r - 2.0, top: map_r.t, right: map_r.r, bottom: map_r.b }, &brush);

                // Live multi-monitor thumbnail
                let mini_bounds = RectF::new(map_r.l + 4.0, map_r.t + 5.0, map_r.r - 6.0, map_r.b - 5.0);
                draw_mini_monitors(
                    &rt,
                    &brush,
                    &self.monitors,
                    self.target_mon_idx,
                    target_mon,
                    edge,
                    self.target_leading_dip,
                    mini_bounds,
                    tone,
                );

                // Right telemetry deck
                let data_l = map_r.r + 5.0;
                let data_r = pi.r - 4.0;
                let ptw: Vec<u16> = pod_top.encode_utf16().collect();
                brush.SetColor(&color_hex(if cross_mon {
                    match tone {
                        ShellTone::Caution => COL_YELLOW_TEXT,
                        ShellTone::Unread => COL_BLUE_PAPER,
                        ShellTone::Standby => COL_META,
                    }
                } else {
                    COL_META
                }, 1.0));
                rt.DrawText(&ptw, &self.fmt_pod_top, &D2D_RECT_F { left: data_l, top: pi.t + 6.0, right: data_r, bottom: pi.t + 20.0 }, &brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);

                let chip_r = RectF::new(data_l, pi.t + 22.0, data_l + 14.0, pi.t + 36.0);
                brush.SetColor(&color_hex(COL_GRAPHITE, 1.0));
                rt.FillRectangle(&chip_r.to_d2d(), &brush);
                let ecw: Vec<u16> = edge.code().encode_utf16().collect();
                brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
                rt.DrawText(&ecw, &self.fmt_chip, &chip_r.to_d2d(), &brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);

                let ppw: Vec<u16> = pod_pos.encode_utf16().collect();
                brush.SetColor(&color_hex(COL_INK, 1.0));
                rt.DrawText(&ppw, &self.fmt_pod_pos, &D2D_RECT_F { left: chip_r.r + 4.0, top: pi.t + 20.0, right: data_r, bottom: pi.t + 38.0 }, &brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);

                rt.PopLayer();
            }

            rt.SetTransform(&Matrix3x2::identity());
            rt.EndDraw(None, None)
        };
        if hr.is_ok() {
            self.carrier
                .present(dst_x, dst_y, win_w_px, win_h_px, Some(HWND_TOPMOST));
        }
    }

    // -----------------------------------------------------------------
    // Concept B: GYRO-PLATEN (188x188 octagonal core + 90° gyro shoe)
    // -----------------------------------------------------------------
    fn render_stage_b_caliper(
        &mut self,
        mon: &MonitorInfoData,
        eff_dpi: f32,
        tone: ShellTone,
        top_dwell_ms: u32,
        now: Instant,
        reduced_motion: bool,
    ) {
        let scale = (eff_dpi / 96.0).max(1.0);
        let edge = self.target_edge;
        let horiz = edge.is_horizontal();
        let sb = dims_for_edge(edge);
        let (sock_rc, _) = compute_docked_shell_rect(
            mon.work,
            eff_dpi,
            edge,
            Some(self.target_offset_dip),
            sb.standby_w,
            sb.standby_h,
        );
        let has_seam = edge == DockEdge::Top
            && top_dwell_ms > 0
            && monitor_has_top_seam(mon, &self.monitors);

        let (pl, pt, pr, pb) = match edge {
            DockEdge::Right => (24.0, 17.0, 0.0, 17.0),
            DockEdge::Left => (0.0, 17.0, 24.0, 17.0),
            DockEdge::Top => (16.0, 0.0, 16.0, if has_seam { 42.0 } else { 28.0 }),
            DockEdge::Bottom => (16.0, 28.0, 16.0, 0.0),
        };
        let win_rc = RECT {
            left: (sock_rc.left - (pl * scale).round() as i32).max(mon.work.left),
            top: (sock_rc.top - (pt * scale).round() as i32).max(mon.work.top),
            right: (sock_rc.right + (pr * scale).round() as i32).min(mon.work.right),
            bottom: (sock_rc.bottom + (pb * scale).round() as i32).min(mon.work.bottom),
        };
        let win_w_px = (win_rc.right - win_rc.left).max(1);
        let win_h_px = (win_rc.bottom - win_rc.top).max(1);
        if !self.edge_win.surface.ensure_size(win_w_px, win_h_px) {
            return;
        }
        let w_dip = win_w_px as f32 / scale;
        let sock = RectF::new(
            (sock_rc.left - win_rc.left) as f32 / scale,
            (sock_rc.top - win_rc.top) as f32 / scale,
            (sock_rc.right - win_rc.left) as f32 / scale,
            (sock_rc.bottom - win_rc.top) as f32 / scale,
        );
        let dip_val = self.target_leading_dip.round() as i32;
        let jaw_t = self.platen_jaw_t.clamp(0.0, 1.0);
        let jaw_shift = 3.0 * jaw_t;
        let jaw_rgb = lerp_rgb(COL_INK, tone.signal_rgb(), jaw_t);

        let rt = self.edge_win.rt.clone();
        let brush = self.edge_win.brush.clone();
        let dashed = self.dashed_stroke.clone();

        let bind_rc = RECT {
            left: 0,
            top: 0,
            right: win_w_px,
            bottom: win_h_px,
        };
        if unsafe { rt.BindDC(self.edge_win.surface.mem_dc, &bind_rc) }.is_err() {
            return;
        }

        let hr = unsafe {
            rt.SetDpi(eff_dpi, eff_dpi);
            rt.SetTransform(&Matrix3x2::identity());
            rt.BeginDraw();
            rt.Clear(Some(&color_hex(0x000000, 0.0)));

            // Translucent grid bed + dashed border
            brush.SetColor(&color_hex(COL_PAPER, 0.72));
            rt.FillRectangle(&sock.to_d2d(), &brush);
            rt.PushAxisAlignedClip(&sock.to_d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            draw_grid_bg(&rt, &brush, sock, 14.0);
            rt.PopAxisAlignedClip();
            brush.SetColor(&color_hex(COL_INK, 0.45));
            rt.DrawRectangle(&sock.inset(0.5, 0.5).to_d2d(), &brush, 1.0, &dashed);

            // 4 DIP flush wall rail
            let rail = match edge {
                DockEdge::Right => RectF::new(sock.r - 4.0, sock.t, sock.r, sock.b),
                DockEdge::Left => RectF::new(sock.l, sock.t, sock.l + 4.0, sock.b),
                DockEdge::Top => RectF::new(sock.l, sock.t, sock.r, sock.t + 4.0),
                DockEdge::Bottom => RectF::new(sock.l, sock.b - 4.0, sock.r, sock.b),
            };
            brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
            rt.FillRectangle(&rail.to_d2d(), &brush);

            // Clamping caliper jaws (j1 / j2)
            brush.SetColor(&color_hex(jaw_rgb, 1.0));
            match edge {
                DockEdge::Right => {
                    rt.FillRectangle(&RectF::new(sock.r - 14.0, sock.t + 14.0 + jaw_shift, sock.r, sock.t + 18.0 + jaw_shift).to_d2d(), &brush);
                    rt.FillRectangle(&RectF::new(sock.r - 14.0, sock.b - 18.0 - jaw_shift, sock.r, sock.b - 14.0 - jaw_shift).to_d2d(), &brush);
                }
                DockEdge::Left => {
                    rt.FillRectangle(&RectF::new(sock.l, sock.t + 14.0 + jaw_shift, sock.l + 14.0, sock.t + 18.0 + jaw_shift).to_d2d(), &brush);
                    rt.FillRectangle(&RectF::new(sock.l, sock.b - 18.0 - jaw_shift, sock.l + 14.0, sock.b - 14.0 - jaw_shift).to_d2d(), &brush);
                }
                DockEdge::Top => {
                    rt.FillRectangle(&RectF::new(sock.l + 46.0 + jaw_shift, sock.t, sock.l + 50.0 + jaw_shift, sock.t + 12.0).to_d2d(), &brush);
                    rt.FillRectangle(&RectF::new(sock.r - 50.0 - jaw_shift, sock.t, sock.r - 46.0 - jaw_shift, sock.t + 12.0).to_d2d(), &brush);
                }
                DockEdge::Bottom => {
                    rt.FillRectangle(&RectF::new(sock.l + 46.0 + jaw_shift, sock.b - 12.0, sock.l + 50.0 + jaw_shift, sock.b).to_d2d(), &brush);
                    rt.FillRectangle(&RectF::new(sock.r - 50.0 - jaw_shift, sock.b - 12.0, sock.r - 46.0 - jaw_shift, sock.b).to_d2d(), &brush);
                }
            }

            // Readout
            brush.SetColor(&color_hex(COL_INK, 1.0));
            if horiz {
                let txt = format!("DOCK:{} {} X:{}", edge.code(), dock_arrow(edge), dip_val);
                let tw: Vec<u16> = txt.encode_utf16().collect();
                rt.DrawText(
                    &tw,
                    &self.fmt_socket_h,
                    &sock.to_d2d(),
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            } else {
                let txt = format!("{}\n{}\n{}", edge.code(), dock_arrow(edge), dip_val);
                let tw: Vec<u16> = txt.encode_utf16().collect();
                rt.DrawText(
                    &tw,
                    &self.fmt_socket_v,
                    &sock.inset(2.0, 12.0).to_d2d(),
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }

            let (ret_scale, ret_alpha) = self.sample_lock_reticle(now, reduced_motion);
            draw_reticles_4corner(
                &rt,
                &brush,
                sock.inset(-6.0, -6.0),
                10.0,
                2.0,
                ret_scale,
                ret_alpha,
                tone.signal_rgb(),
            );

            if has_seam {
                draw_seam_badge(
                    &rt,
                    &brush,
                    &self.fmt_seam,
                    top_dwell_ms,
                    sock.l,
                    sock.b + 10.0,
                    w_dip,
                );
            }

            rt.EndDraw(None, None)
        };
        if hr.is_ok() {
            self.edge_win
                .present(win_rc.left, win_rc.top, win_w_px, win_h_px, Some(HWND_TOPMOST));
        }
    }

    fn render_stage_b_carrier_platen(
        &mut self,
        target_mon: &MonitorInfoData,
        tone: ShellTone,
        now: Instant,
        reduced_motion: bool,
    ) {
        let eff_dpi = self.carrier_eff_dpi.max(96.0);
        let scale = eff_dpi / 96.0;
        let win_w_px = (CARRIER_PLATEN_W_DIP * scale).round() as i32;
        let win_h_px = (CARRIER_PLATEN_H_DIP * scale).round() as i32;
        let dst_x = (self.phys_x_px - win_w_px as f32 * 0.5).round() as i32;
        let dst_y = (self.phys_y_px - win_h_px as f32 * 0.5).round() as i32;
        if !self.carrier.surface.ensure_size(win_w_px, win_h_px) {
            return;
        }

        let pop_scale = self.compute_detach_pop_scale(now, reduced_motion);
        let sheen_p = self.sample_sheen(now);
        let edge = self.target_edge;
        let horiz = edge.is_horizontal();
        let cx = CARRIER_PLATEN_W_DIP * 0.5;
        let cy = CARRIER_PLATEN_H_DIP * 0.5;
        let speed = self.vx_dip.hypot(self.vy_dip);
        let (sx, sy) = if reduced_motion {
            (1.0, 1.0)
        } else {
            axis_aware_stretch(self.vx_dip, self.vy_dip)
        };
        let sh_x = if reduced_motion { 5.0 } else { (5.0 - self.vx_dip * 0.45).clamp(-11.0, 14.0) };
        let sh_y = if reduced_motion { 6.0 } else { (6.0 - self.vy_dip * 0.45).clamp(-9.0, 15.0) };

        let mon_label = monitor_short_label(target_mon, &self.monitors);
        let cross_mon = self.target_mon_idx != self.orig_mon_idx;
        let oct_top = format!("{} {} DOCK:{}", mon_label, dock_arrow(edge), edge.code());
        let oct_bot = format!(
            "{} : {}",
            if horiz { 'X' } else { 'Y' },
            self.target_leading_dip.round() as i32
        );

        let rt = self.carrier.rt.clone();
        let brush = self.carrier.brush.clone();
        let factory = self.factory.clone();
        let dashed = self.dashed_stroke.clone();

        let bind_rc = RECT {
            left: 0,
            top: 0,
            right: win_w_px,
            bottom: win_h_px,
        };
        if unsafe { rt.BindDC(self.carrier.surface.mem_dc, &bind_rc) }.is_err() {
            return;
        }

        let hr = unsafe {
            rt.SetDpi(eff_dpi, eff_dpi);
            rt.SetTransform(&Matrix3x2::identity());
            rt.BeginDraw();
            rt.Clear(Some(&color_hex(0x000000, 0.0)));

            // 1. Speed lines (circular 46x46 silhouette)
            if !reduced_motion {
                draw_speed_lines(
                    &rt,
                    &brush,
                    cx,
                    cy,
                    self.vx_dip,
                    self.vy_dip,
                    46.0,
                    46.0,
                    tone,
                );
            }

            // 2. 100x100 dashed octagonal cardinal guide ring
            let ring_r = RectF::new(cx - 50.0, cy - 50.0, cx + 50.0, cy + 50.0);
            if let Some(ring_geo) = create_octagon_geo(&factory, ring_r, 16.0) {
                brush.SetColor(&color_hex(COL_INK, 0.28));
                rt.DrawGeometry(&ring_geo, &brush, 1.0, &dashed);
            }

            // 3. Dual 84x84 octagonal afterimages
            let core_r = RectF::new(cx - 42.0, cy - 42.0, cx + 42.0, cy + 42.0);
            if !reduced_motion && !self.trail.is_empty() {
                let len = self.trail.len();
                if let Some(og_geo) = create_octagon_geo(&factory, core_r, 14.0) {
                    if let Some(t2) = self.trail.get(len.saturating_sub(6)) {
                        let op2 = ((speed - 4.0) / 16.0).clamp(0.0, 0.18);
                        if op2 > 0.01 {
                            let dx = (t2.x_px - self.phys_x_px) / scale;
                            let dy = (t2.y_px - self.phys_y_px) / scale;
                            rt.SetTransform(&affine_transform(cx, cy, dx, dy, t2.rot_deg, 0.0, 1.0, 1.0));
                            brush.SetColor(&color_hex(tone.signal_rgb(), op2));
                            rt.DrawGeometry(&og_geo, &brush, 1.5, None);
                        }
                    }
                    if let Some(t1) = self.trail.get(len.saturating_sub(3)) {
                        let op1 = ((speed - 2.2) / 14.0).clamp(0.0, 0.36);
                        if op1 > 0.01 {
                            let dx = (t1.x_px - self.phys_x_px) / scale;
                            let dy = (t1.y_px - self.phys_y_px) / scale;
                            rt.SetTransform(&affine_transform(cx, cy, dx, dy, t1.rot_deg, 0.0, 1.0, 1.0));
                            brush.SetColor(&color_hex(tone.signal_rgb(), op1));
                            rt.FillGeometry(&og_geo, &brush, None);
                            brush.SetColor(&color_hex(COL_INK, op1));
                            rt.DrawGeometry(&og_geo, &brush, 1.5, None);
                        }
                    }
                    rt.SetTransform(&Matrix3x2::identity());
                }
            }

            // 3.5 Dual telescoping pistons (orbit-locked, behind octagon core)
            let gyro_tx = affine_transform(cx, cy, 0.0, 0.0, self.platen_deg, 0.0, pop_scale, pop_scale);
            rt.SetTransform(&gyro_tx);
            let ext = if reduced_motion { 0.0 } else { self.platen_ext };
            brush.SetColor(&color_hex(COL_INK, 1.0));
            rt.FillRectangle(&D2D_RECT_F { left: cx + 28.0, top: cy - 18.0, right: cx + 50.0 + ext, bottom: cy - 15.5 }, &brush);
            rt.FillRectangle(&D2D_RECT_F { left: cx + 28.0, top: cy + 16.0, right: cx + 50.0 + ext, bottom: cy + 18.5 }, &brush);

            // 4. Primary 84x84 octagonal core (tilts & stretches with velocity)
            rt.SetTransform(&affine_transform(
                cx,
                cy,
                0.0,
                0.0,
                self.rot_deg,
                self.skew_deg,
                pop_scale * sx,
                pop_scale * sy,
            ));
            if let Some(sh_geo) = create_octagon_geo(&factory, core_r.offset(sh_x, sh_y), 14.0) {
                brush.SetColor(&color_hex(COL_INK, 0.34));
                rt.FillGeometry(&sh_geo, &brush, None);
            }
            if let Some(og) = create_octagon_geo(&factory, core_r, 14.0) {
                brush.SetColor(&color_hex(COL_INK, 1.0));
                rt.FillGeometry(&og, &brush, None);
            }
            let inner = core_r.inset(2.0, 2.0);
            if let Some(ig) = create_octagon_geo(&factory, inner, 13.0) {
                push_geo_layer(&rt, &self.carrier.layer, inner, &ig, 1.0);
                brush.SetColor(&color_hex(COL_PAPER, 1.0));
                rt.FillRectangle(&inner.to_d2d(), &brush);

                // Upper 44 DIP dark monitor bay
                let upper = RectF::new(inner.l, inner.t, inner.r, inner.t + 44.0);
                brush.SetColor(&color_hex(COL_GRAPHITE, 1.0));
                rt.FillRectangle(&upper.to_d2d(), &brush);
                brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: upper.r - 13.5,
                        top: upper.t + 7.5,
                        right: upper.r - 8.5,
                        bottom: upper.t + 12.5,
                    },
                    &brush,
                );
                let mini_bounds = RectF::new(inner.l + 16.0, inner.t + 6.0, inner.r - 17.0, inner.t + 38.0);
                draw_mini_monitors(
                    &rt,
                    &brush,
                    &self.monitors,
                    self.target_mon_idx,
                    target_mon,
                    edge,
                    self.target_leading_dip,
                    mini_bounds,
                    tone,
                );

                // 2.5 DIP signal divider
                let div_r = RectF::new(inner.l, upper.b, inner.r, upper.b + 2.5);
                brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
                rt.FillRectangle(&div_r.to_d2d(), &brush);

                // Lower readout deck
                let ot_w: Vec<u16> = oct_top.encode_utf16().collect();
                brush.SetColor(&color_hex(
                    if cross_mon {
                        match tone {
                            ShellTone::Caution => COL_YELLOW_TEXT,
                            ShellTone::Unread => COL_BLUE_PAPER,
                            ShellTone::Standby => COL_META,
                        }
                    } else {
                        COL_META
                    },
                    1.0,
                ));
                rt.DrawText(
                    &ot_w,
                    &self.fmt_oct_top,
                    &D2D_RECT_F { left: inner.l + 4.0, top: div_r.b + 4.0, right: inner.r - 4.0, bottom: div_r.b + 16.0 },
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );

                let ob_w: Vec<u16> = oct_bot.encode_utf16().collect();
                brush.SetColor(&color_hex(COL_INK, 1.0));
                rt.DrawText(
                    &ob_w,
                    &self.fmt_oct_bot,
                    &D2D_RECT_F { left: inner.l + 4.0, top: div_r.b + 15.0, right: inner.r - 4.0, bottom: inner.b - 4.0 },
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );

                if let Some(sp) = sheen_p {
                    draw_sheen_105(&rt, inner, sp, 0.72);
                }
                rt.PopLayer();
            }

            // 5. Gyro-leveled 90° orbiting magnetic contact shoe (immune to core tilt/skew)
            rt.SetTransform(&gyro_tx);
            let shoe_r = RectF::new(cx + 49.0 + ext, cy - 43.0, cx + 62.0 + ext, cy + 43.0);
            if let Some(shoe_sh) = create_platen_shoe_geo(&factory, shoe_r.offset(2.0, 3.0), 4.0) {
                brush.SetColor(&color_hex(COL_INK, 0.30));
                rt.FillGeometry(&shoe_sh, &brush, None);
            }
            if let Some(shoe_geo) = create_platen_shoe_geo(&factory, shoe_r, 4.0) {
                push_geo_layer(&rt, &self.carrier.layer, shoe_r, &shoe_geo, 1.0);
                brush.SetColor(&color_hex(COL_GRAPHITE, 1.0));
                rt.FillRectangle(&shoe_r.to_d2d(), &brush);

                let hz_top = RectF::new(shoe_r.l, shoe_r.t, shoe_r.r - 4.5, shoe_r.t + 10.0);
                let hz_bot = RectF::new(shoe_r.l, shoe_r.b - 10.0, shoe_r.r - 4.5, shoe_r.b);
                draw_hazard_stripes_scrolled(&factory, &rt, &brush, hz_top, tone, false, self.stripe_pos_dip);
                draw_hazard_stripes_scrolled(&factory, &rt, &brush, hz_bot, tone, false, self.stripe_pos_dip);

                // 3 centered alignment ticks inside middle bay
                brush.SetColor(&color_hex(COL_HAIRLINE, 1.0));
                let tick_cx = (shoe_r.l + (shoe_r.r - 4.5)) * 0.5;
                for dy in [-20.0f32, 0.0f32, 20.0f32] {
                    rt.FillRectangle(
                        &D2D_RECT_F { left: tick_cx - 1.5, top: cy + dy - 1.0, right: tick_cx + 1.5, bottom: cy + dy + 1.0 },
                        &brush,
                    );
                }

                // 4.5 DIP flush magnetic contact face
                brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
                rt.FillRectangle(
                    &D2D_RECT_F { left: shoe_r.r - 4.5, top: shoe_r.t, right: shoe_r.r, bottom: shoe_r.b },
                    &brush,
                );
                rt.PopLayer();

                brush.SetColor(&color_hex(COL_INK, 1.0));
                rt.DrawGeometry(&shoe_geo, &brush, 1.0, None);
            }

            rt.SetTransform(&Matrix3x2::identity());
            rt.EndDraw(None, None)
        };
        if hr.is_ok() {
            self.carrier
                .present(dst_x, dst_y, win_w_px, win_h_px, Some(HWND_TOPMOST));
        }
    }

    // -----------------------------------------------------------------
    // Concept C: VECTOR-BEACON (204x172 delta beacon + live Standby dock)
    // -----------------------------------------------------------------
    #[allow(clippy::too_many_arguments)]
    fn render_stage_b_beacon_edge(
        &mut self,
        mon: &MonitorInfoData,
        eff_dpi: f32,
        unread_count: usize,
        tone: ShellTone,
        top_dwell_ms: u32,
        now: Instant,
        reduced_motion: bool,
    ) {
        let scale = (eff_dpi / 96.0).max(1.0);
        let edge = self.target_edge;
        let horiz = edge.is_horizontal();
        let sb = dims_for_edge(edge);
        let max_lead = max_standby_offset_dip(mon.work, eff_dpi, edge, sb.standby_w, sb.standby_h);
        let clamped_wall_lead = self.wall_leading_cur.clamp(0.0, max_lead);
        let wall_off_dip = standby_offset_dip_from_leading_dip(
            mon.work,
            eff_dpi,
            edge,
            clamped_wall_lead,
            sb.standby_w,
            sb.standby_h,
        );
        let (slider_rc, _) = compute_docked_shell_rect(
            mon.work,
            eff_dpi,
            edge,
            Some(wall_off_dip),
            sb.standby_w,
            sb.standby_h,
        );
        self.last_edge_center_px = (
            (slider_rc.left + slider_rc.right) as f32 * 0.5,
            (slider_rc.top + slider_rc.bottom) as f32 * 0.5,
        );

        let has_seam = edge == DockEdge::Top
            && top_dwell_ms > 0
            && monitor_has_top_seam(mon, &self.monitors);

        let (pl, pt, pr, pb) = match edge {
            DockEdge::Right => (118.0, 49.0, 0.0, 49.0),
            DockEdge::Left => (0.0, 49.0, 118.0, 49.0),
            DockEdge::Top => (44.0, 0.0, 44.0, if has_seam { 54.0 } else { 30.0 }),
            DockEdge::Bottom => (44.0, 30.0, 44.0, 0.0),
        };
        let win_rc = RECT {
            left: (slider_rc.left - (pl * scale).round() as i32).max(mon.work.left),
            top: (slider_rc.top - (pt * scale).round() as i32).max(mon.work.top),
            right: (slider_rc.right + (pr * scale).round() as i32).min(mon.work.right),
            bottom: (slider_rc.bottom + (pb * scale).round() as i32).min(mon.work.bottom),
        };
        let win_w_px = (win_rc.right - win_rc.left).max(1);
        let win_h_px = (win_rc.bottom - win_rc.top).max(1);
        if !self.edge_win.surface.ensure_size(win_w_px, win_h_px) {
            return;
        }
        let w_dip = win_w_px as f32 / scale;
        let h_dip = win_h_px as f32 / scale;
        let slider = RectF::new(
            (slider_rc.left - win_rc.left) as f32 / scale,
            (slider_rc.top - win_rc.top) as f32 / scale,
            (slider_rc.right - win_rc.left) as f32 / scale,
            (slider_rc.bottom - win_rc.top) as f32 / scale,
        );

        let wipe_p = if reduced_motion {
            None
        } else {
            self.edge_wipe_start.and_then(|s| {
                let p = now.saturating_duration_since(s).as_secs_f32() * 1000.0 / 160.0;
                if p >= 1.0 { None } else { Some(p) }
            })
        };
        if wipe_p.is_none() {
            self.edge_wipe_start = None;
        }

        let b_dip = border_dip(eff_dpi);
        let (il, it, ir, ib) = inner_body_insets(edge, b_dip);
        let inner = RectF::new(slider.l + il, slider.t + it, slider.r - ir, slider.b - ib);
        let corner = shell_chamfer_corner(edge);
        let outer_cut = outer_chamfer_for_state(ViewState::Standby);
        let inner_cut = inner_chamfer(outer_cut, b_dip);
        let sh_off = shadow_offset_for_state(ViewState::Standby);
        let dip_val = self.target_leading_dip.round() as i32;
        let tab_txt = format!("PRE-DOCK · {}:{}", if horiz { 'X' } else { 'Y' }, dip_val);
        let vel = self.wall_vel;

        let rt = self.edge_win.rt.clone();
        let brush = self.edge_win.brush.clone();
        let factory = self.factory.clone();
        let fmts = self.standby_fmts.as_refs();

        let bind_rc = RECT {
            left: 0,
            top: 0,
            right: win_w_px,
            bottom: win_h_px,
        };
        if unsafe { rt.BindDC(self.edge_win.surface.mem_dc, &bind_rc) }.is_err() {
            return;
        }

        let hr = unsafe {
            rt.SetDpi(eff_dpi, eff_dpi);
            rt.SetTransform(&Matrix3x2::identity());
            rt.BeginDraw();
            rt.Clear(Some(&color_hex(0x000000, 0.0)));

            // 1. 5 DIP local wall ruler extending ±48 (vertical) / ±44 (horizontal)
            let ruler = match edge {
                DockEdge::Right => RectF::new(w_dip - 5.0, (slider.t - 48.0).max(0.0), w_dip, (slider.b + 48.0).min(h_dip)),
                DockEdge::Left => RectF::new(0.0, (slider.t - 48.0).max(0.0), 5.0, (slider.b + 48.0).min(h_dip)),
                DockEdge::Top => RectF::new((slider.l - 44.0).max(0.0), 0.0, (slider.r + 44.0).min(w_dip), 5.0),
                DockEdge::Bottom => RectF::new((slider.l - 44.0).max(0.0), h_dip - 5.0, (slider.r + 44.0).min(w_dip), h_dip),
            };
            brush.SetColor(&color_hex(COL_CANVAS_ALPHA_RGB, 0.72));
            rt.FillRectangle(&ruler.to_d2d(), &brush);
            brush.SetColor(&color_hex(COL_INK, 0.25));
            rt.DrawRectangle(&ruler.inset(0.5, 0.5).to_d2d(), &brush, 1.0, None);
            brush.SetColor(&color_hex(COL_INK, 0.38));
            if !horiz {
                let mut y = ruler.t + 10.0;
                while y < ruler.b {
                    rt.FillRectangle(&D2D_RECT_F { left: ruler.l, top: y, right: ruler.r, bottom: y + 1.0 }, &brush);
                    y += 10.0;
                }
                if !reduced_motion && vel.abs() > 0.6 {
                    let wl = (vel.abs() * 2.1).clamp(0.0, 44.0);
                    let (wt, wb) = if vel > 0.0 {
                        ((slider.t - wl).max(ruler.t), slider.t)
                    } else {
                        (slider.b, (slider.b + wl).min(ruler.b))
                    };
                    brush.SetColor(&color_hex(tone.signal_rgb(), (vel.abs() / 14.0).clamp(0.0, 0.78)));
                    rt.FillRectangle(&D2D_RECT_F { left: ruler.l + 1.0, top: wt, right: ruler.l + 4.0, bottom: wb }, &brush);
                }
            } else {
                let mut x = ruler.l + 10.0;
                while x < ruler.r {
                    rt.FillRectangle(&D2D_RECT_F { left: x, top: ruler.t, right: x + 1.0, bottom: ruler.b }, &brush);
                    x += 10.0;
                }
                if !reduced_motion && vel.abs() > 0.6 {
                    let wl = (vel.abs() * 2.1).clamp(0.0, 44.0);
                    let (wlx, wrx) = if vel > 0.0 {
                        ((slider.l - wl).max(ruler.l), slider.l)
                    } else {
                        (slider.r, (slider.r + wl).min(ruler.r))
                    };
                    brush.SetColor(&color_hex(tone.signal_rgb(), (vel.abs() / 14.0).clamp(0.0, 0.78)));
                    rt.FillRectangle(&D2D_RECT_F { left: wlx, top: ruler.t + 1.0, right: wrx, bottom: ruler.t + 4.0 }, &brush);
                }
            }

            // 2. 1:1 Live Standby slider (with optional 160ms edge wipe clip)
            if let Some(wp) = wipe_p {
                let wipe_r = clip_rect_for_wipe(slider.inset(-sh_off - 2.0, -sh_off - 2.0), edge, wp);
                rt.PushAxisAlignedClip(&wipe_r.to_d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }
            let sh_rect = match edge {
                DockEdge::Right => RectF::new(slider.l - sh_off, slider.t + sh_off, slider.r, slider.b + sh_off),
                DockEdge::Left => RectF::new(slider.l, slider.t + sh_off, slider.r + sh_off, slider.b + sh_off),
                DockEdge::Top => RectF::new(slider.l - sh_off * 0.85, slider.t, slider.r - sh_off * 0.85, slider.b + sh_off),
                DockEdge::Bottom => RectF::new(slider.l - sh_off * 0.85, slider.t - sh_off, slider.r - sh_off * 0.85, slider.b),
            };
            if let Some(sh_geo) = create_single_chamfer_geo(&factory, sh_rect, corner, outer_cut) {
                brush.SetColor(&color_hex(COL_INK, 0.28));
                rt.FillGeometry(&sh_geo, &brush, None);
            }
            if let Some(border_geo) = create_single_chamfer_geo(&factory, slider, corner, outer_cut) {
                brush.SetColor(&color_hex(COL_INK, 1.0));
                rt.FillGeometry(&border_geo, &brush, None);
            }
            if let Some(body_geo) = create_single_chamfer_geo(&factory, inner, corner, inner_cut) {
                push_geo_layer(&rt, &self.edge_win.layer, inner, &body_geo, 1.0);
                draw_standby_content(
                    &factory,
                    &rt,
                    &brush,
                    &fmts,
                    inner,
                    edge,
                    unread_count,
                    tone,
                    "CAUTION // 待处理",
                    3.0,
                    0.0,
                    None,
                );
                rt.PopLayer();
            }
            if wipe_p.is_some() {
                rt.PopAxisAlignedClip();
            }

            // 3. Steady 4-corner op-lock reticles
            let (ret_scale, ret_alpha) = self.sample_lock_reticle(now, reduced_motion);
            draw_reticles_4corner(
                &rt,
                &brush,
                slider.inset(-6.0, -6.0),
                10.0,
                2.0,
                ret_scale,
                ret_alpha,
                tone.signal_rgb(),
            );

            // 4. PRE-DOCK dark-graphite tab
            let tab_w = (tab_txt.chars().count() as f32 * 5.6 + 16.0).clamp(84.0, 106.0);
            let tab_h = 18.0;
            let tab_r = match edge {
                DockEdge::Right => {
                    let tr = (slider.l - 8.0).max(tab_w + 2.0);
                    let tt = ((slider.t + slider.b - tab_h) * 0.5).clamp(2.0, (h_dip - tab_h - 2.0).max(2.0));
                    RectF::new(tr - tab_w, tt, tr, tt + tab_h)
                }
                DockEdge::Left => {
                    let tl = (slider.r + 8.0).min((w_dip - tab_w - 2.0).max(2.0));
                    let tt = ((slider.t + slider.b - tab_h) * 0.5).clamp(2.0, (h_dip - tab_h - 2.0).max(2.0));
                    RectF::new(tl, tt, tl + tab_w, tt + tab_h)
                }
                DockEdge::Top => {
                    let tl = ((slider.l + slider.r - tab_w) * 0.5).clamp(2.0, (w_dip - tab_w - 2.0).max(2.0));
                    let tt = (slider.b + 8.0).min((h_dip - tab_h - 2.0).max(2.0));
                    RectF::new(tl, tt, tl + tab_w, tt + tab_h)
                }
                DockEdge::Bottom => {
                    let tl = ((slider.l + slider.r - tab_w) * 0.5).clamp(2.0, (w_dip - tab_w - 2.0).max(2.0));
                    let tb = (slider.t - 8.0).max(tab_h + 2.0);
                    RectF::new(tl, tb - tab_h, tl + tab_w, tb)
                }
            };
            brush.SetColor(&color_hex(COL_INK, 0.35));
            rt.FillRectangle(&tab_r.offset(2.0, 2.0).to_d2d(), &brush);
            brush.SetColor(&color_hex(COL_GRAPHITE, 1.0));
            rt.FillRectangle(&tab_r.to_d2d(), &brush);
            brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
            rt.FillRectangle(&D2D_RECT_F { left: tab_r.l, top: tab_r.t, right: tab_r.l + 3.0, bottom: tab_r.b }, &brush);
            let tw: Vec<u16> = tab_txt.encode_utf16().collect();
            brush.SetColor(&color_hex(COL_PAPER, 1.0));
            rt.DrawText(
                &tw,
                &self.fmt_chip,
                &RectF::new(tab_r.l + 5.0, tab_r.t, tab_r.r - 3.0, tab_r.b).to_d2d(),
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );

            // 5. Seam warning badge placed cleanly below PRE-DOCK tab on Top edge
            if has_seam {
                draw_seam_badge(
                    &rt,
                    &brush,
                    &self.fmt_seam,
                    top_dwell_ms,
                    slider.l,
                    slider.b + 30.0,
                    w_dip,
                );
            }

            rt.EndDraw(None, None)
        };
        if hr.is_ok() {
            self.edge_win
                .present(win_rc.left, win_rc.top, win_w_px, win_h_px, Some(HWND_TOPMOST));
        }
    }

    fn render_stage_b_carrier_beacon(
        &mut self,
        target_mon: &MonitorInfoData,
        tone: ShellTone,
        now: Instant,
        reduced_motion: bool,
    ) {
        let eff_dpi = self.carrier_eff_dpi.max(96.0);
        let scale = eff_dpi / 96.0;
        let win_w_px = (CARRIER_BEACON_W_DIP * scale).round() as i32;
        let win_h_px = (CARRIER_BEACON_H_DIP * scale).round() as i32;
        let dst_x = (self.phys_x_px - win_w_px as f32 * 0.5).round() as i32;
        let dst_y = (self.phys_y_px - win_h_px as f32 * 0.5).round() as i32;
        if !self.carrier.surface.ensure_size(win_w_px, win_h_px) {
            return;
        }

        let pop_scale = self.compute_detach_pop_scale(now, reduced_motion);
        let sheen_p = self.sample_sheen(now);
        let edge = self.target_edge;
        let horiz = edge.is_horizontal();
        let cx = CARRIER_BEACON_W_DIP * 0.5;
        let cy = CARRIER_BEACON_H_DIP * 0.5;
        let speed = self.vx_dip.hypot(self.vy_dip);
        let motion_blend = if reduced_motion {
            0.0
        } else {
            ((speed - 0.9) / 2.6).clamp(0.0, 1.0)
        };
        let flare = (speed * 0.9).clamp(0.0, 10.0);
        let console_scale = pop_scale
            * if reduced_motion {
                1.0
            } else {
                1.0 - (speed * 0.002).clamp(0.0, 0.035)
            };
        let sh_x = if reduced_motion { 4.0 } else { (4.0 - self.vx_dip * 0.45).clamp(-11.0, 14.0) };
        let sh_y = if reduced_motion { 5.0 } else { (5.0 - self.vy_dip * 0.45).clamp(-9.0, 15.0) };

        let dx_px = self.last_edge_center_px.0 - self.phys_x_px;
        let dy_px = self.last_edge_center_px.1 - self.phys_y_px;
        let dist_dip = dx_px.hypot(dy_px) / scale;
        let raw_home_deg = dy_px.atan2(dx_px).to_degrees();
        if reduced_motion || !self.home_angle_inited {
            self.home_angle_deg = raw_home_deg;
            self.home_angle_inited = true;
        } else {
            self.home_angle_deg += short_angle_delta(raw_home_deg, self.home_angle_deg) * 0.26;
        }
        let show_home = if dist_dip > 48.0 {
            (1.0 - motion_blend * 0.65).clamp(0.25, 1.0)
        } else {
            0.0
        };

        let mon_label = monitor_short_label(target_mon, &self.monitors);
        let cross_mon = self.target_mon_idx != self.orig_mon_idx;
        let top_txt = if cross_mon {
            format!("→ {} LINK", mon_label)
        } else {
            format!("{} · LINK", mon_label)
        };
        let pos_txt = format!(
            "{}:{}",
            if horiz { 'X' } else { 'Y' },
            self.target_leading_dip.round() as i32
        );

        let rt = self.carrier.rt.clone();
        let brush = self.carrier.brush.clone();
        let factory = self.factory.clone();

        let bind_rc = RECT {
            left: 0,
            top: 0,
            right: win_w_px,
            bottom: win_h_px,
        };
        if unsafe { rt.BindDC(self.carrier.surface.mem_dc, &bind_rc) }.is_err() {
            return;
        }

        let hr = unsafe {
            rt.SetDpi(eff_dpi, eff_dpi);
            rt.SetTransform(&Matrix3x2::identity());
            rt.BeginDraw();
            rt.Clear(Some(&color_hex(0x000000, 0.0)));

            // 1. Speed lines (elliptical 62x30 silhouette)
            if !reduced_motion {
                draw_speed_lines(
                    &rt,
                    &brush,
                    cx,
                    cy,
                    self.vx_dip,
                    self.vy_dip,
                    62.0,
                    30.0,
                    tone,
                );
            }

            // 2. Dynamic swept delta-fins, afterimages & forward Mach chevron
            if !reduced_motion && motion_blend > 0.01 {
                let vel_tx = affine_transform(cx, cy, 0.0, 0.0, self.vel_angle_deg, 0.0, 1.0, 1.0);
                if motion_blend > 0.15 {
                    let g2_pts_t = [
                        D2D_POINT_2F { x: cx - 52.0, y: cy - 16.0 },
                        D2D_POINT_2F { x: cx - 74.0, y: cy - 26.0 },
                        D2D_POINT_2F { x: cx - 63.0, y: cy - 3.0 },
                    ];
                    let g2_pts_b = [
                        D2D_POINT_2F { x: cx - 52.0, y: cy + 16.0 },
                        D2D_POINT_2F { x: cx - 74.0, y: cy + 26.0 },
                        D2D_POINT_2F { x: cx - 63.0, y: cy + 3.0 },
                    ];
                    rt.SetTransform(&affine_transform(cx, cy, -8.0, 0.0, self.vel_angle_deg, 0.0, 1.0, 1.0));
                    brush.SetColor(&color_hex(tone.signal_rgb(), motion_blend * 0.22));
                    for pts in [&g2_pts_t, &g2_pts_b] {
                        if let Some(g) = create_polygon_geo(&factory, pts) {
                            rt.DrawGeometry(&g, &brush, 1.2, None);
                        }
                    }

                    let g1_pts_t = [
                        D2D_POINT_2F { x: cx - 52.0, y: cy - 15.0 },
                        D2D_POINT_2F { x: cx - 76.0, y: cy - 25.0 },
                        D2D_POINT_2F { x: cx - 63.0, y: cy - 3.0 },
                    ];
                    let g1_pts_b = [
                        D2D_POINT_2F { x: cx - 52.0, y: cy + 15.0 },
                        D2D_POINT_2F { x: cx - 76.0, y: cy + 25.0 },
                        D2D_POINT_2F { x: cx - 63.0, y: cy + 3.0 },
                    ];
                    rt.SetTransform(&affine_transform(cx, cy, -4.0, 0.0, self.vel_angle_deg, 0.0, 1.0, 1.0));
                    for pts in [&g1_pts_t, &g1_pts_b] {
                        if let Some(g) = create_polygon_geo(&factory, pts) {
                            brush.SetColor(&color_hex(tone.signal_rgb(), motion_blend * 0.42));
                            rt.FillGeometry(&g, &brush, None);
                            brush.SetColor(&color_hex(COL_INK, motion_blend * 0.42));
                            rt.DrawGeometry(&g, &brush, 1.0, None);
                        }
                    }
                }

                rt.SetTransform(&vel_tx);
                let fin_t = [
                    D2D_POINT_2F { x: cx - 52.0, y: cy - 14.0 },
                    D2D_POINT_2F { x: cx - 74.0 - flare * 0.45, y: cy - 23.0 - flare * 0.75 },
                    D2D_POINT_2F { x: cx - 62.0, y: cy - 3.0 },
                ];
                let fin_b = [
                    D2D_POINT_2F { x: cx - 52.0, y: cy + 14.0 },
                    D2D_POINT_2F { x: cx - 74.0 - flare * 0.45, y: cy + 23.0 + flare * 0.75 },
                    D2D_POINT_2F { x: cx - 62.0, y: cy + 3.0 },
                ];
                for pts in [&fin_t, &fin_b] {
                    if let Some(g) = create_polygon_geo(&factory, pts) {
                        brush.SetColor(&color_hex(COL_GRAPHITE, motion_blend));
                        rt.FillGeometry(&g, &brush, None);
                        brush.SetColor(&color_hex(tone.signal_rgb(), motion_blend));
                        rt.DrawGeometry(&g, &brush, 1.5, None);
                    }
                }
                let nx = flare * 0.45;
                let nose = [
                    D2D_POINT_2F { x: cx + 64.0 + nx, y: cy - 8.0 },
                    D2D_POINT_2F { x: cx + 79.0 + nx, y: cy },
                    D2D_POINT_2F { x: cx + 64.0 + nx, y: cy + 8.0 },
                    D2D_POINT_2F { x: cx + 69.0 + nx, y: cy },
                ];
                if let Some(ng) = create_polygon_geo(&factory, &nose) {
                    brush.SetColor(&color_hex(tone.signal_rgb(), motion_blend));
                    rt.FillGeometry(&ng, &brush, None);
                    brush.SetColor(&color_hex(COL_INK, motion_blend));
                    rt.DrawGeometry(&ng, &brush, 1.2, None);
                }
                rt.SetTransform(&Matrix3x2::identity());
            }

            // 3. Orbiting dual-chevron homing caliper pointing at live edge slider
            if show_home > 0.01 {
                let home_rad = self.home_angle_deg.to_radians();
                let hx = cx + home_rad.cos() * 74.0;
                let hy = cy + home_rad.sin() * 42.0;
                rt.SetTransform(&affine_transform(hx, hy, 0.0, 0.0, self.home_angle_deg, 0.0, 1.0, 1.0));
                let h2 = [
                    D2D_POINT_2F { x: hx - 13.0, y: hy - 5.0 },
                    D2D_POINT_2F { x: hx - 4.0, y: hy },
                    D2D_POINT_2F { x: hx - 13.0, y: hy + 5.0 },
                    D2D_POINT_2F { x: hx - 10.0, y: hy },
                ];
                if let Some(g2) = create_polygon_geo(&factory, &h2) {
                    brush.SetColor(&color_hex(COL_GRAPHITE, show_home));
                    rt.FillGeometry(&g2, &brush, None);
                    brush.SetColor(&color_hex(tone.signal_rgb(), show_home));
                    rt.DrawGeometry(&g2, &brush, 1.0, None);
                }
                let h1 = [
                    D2D_POINT_2F { x: hx - 5.0, y: hy - 7.0 },
                    D2D_POINT_2F { x: hx + 7.0, y: hy },
                    D2D_POINT_2F { x: hx - 5.0, y: hy + 7.0 },
                    D2D_POINT_2F { x: hx - 1.0, y: hy },
                ];
                if let Some(g1) = create_polygon_geo(&factory, &h1) {
                    brush.SetColor(&color_hex(tone.signal_rgb(), show_home));
                    rt.FillGeometry(&g1, &brush, None);
                    brush.SetColor(&color_hex(COL_INK, show_home));
                    rt.DrawGeometry(&g1, &brush, 1.1, None);
                }
                rt.SetTransform(&Matrix3x2::identity());
            }

            // 4. Horizon-locked 116x52 dual-chamfer (TR+BL) instrument console
            rt.SetTransform(&affine_transform(cx, cy, 0.0, 0.0, 0.0, 0.0, console_scale, console_scale));
            let con_r = RectF::new(cx - 58.0, cy - 26.0, cx + 58.0, cy + 26.0);
            if let Some(sh_geo) = create_dual_chamfer_tr_bl_geo(&factory, con_r.offset(sh_x, sh_y), 9.0) {
                brush.SetColor(&color_hex(COL_INK, 0.34));
                rt.FillGeometry(&sh_geo, &brush, None);
            }
            if let Some(og) = create_dual_chamfer_tr_bl_geo(&factory, con_r, 9.0) {
                brush.SetColor(&color_hex(COL_INK, 1.0));
                rt.FillGeometry(&og, &brush, None);
            }
            let ci = con_r.inset(2.0, 2.0);
            if let Some(ig) = create_dual_chamfer_tr_bl_geo(&factory, ci, 7.8) {
                push_geo_layer(&rt, &self.carrier.layer, ci, &ig, 1.0);
                brush.SetColor(&color_hex(COL_PAPER, 1.0));
                rt.FillRectangle(&ci.to_d2d(), &brush);

                // Left 46 DIP dark minimap bay
                let map_r = RectF::new(ci.l, ci.t, ci.l + 46.0, ci.b);
                brush.SetColor(&color_hex(COL_GRAPHITE, 1.0));
                rt.FillRectangle(&map_r.to_d2d(), &brush);
                brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
                rt.FillRectangle(&D2D_RECT_F { left: map_r.r - 2.0, top: map_r.t, right: map_r.r, bottom: map_r.b }, &brush);
                let mini_bounds = RectF::new(ci.l + 5.0, ci.t + 6.0, ci.l + 39.0, ci.b - 8.0);
                draw_mini_monitors(
                    &rt,
                    &brush,
                    &self.monitors,
                    self.target_mon_idx,
                    target_mon,
                    edge,
                    self.target_leading_dip,
                    mini_bounds,
                    tone,
                );

                // Right telemetry deck + 5 DIP bottom hazard bar
                let hz_r = RectF::new(map_r.r, ci.b - 5.0, ci.r, ci.b);
                draw_hazard_stripes_scrolled(&factory, &rt, &brush, hz_r, tone, false, self.stripe_pos_dip);

                let data_l = map_r.r + 6.0;
                let data_r = ci.r - 5.0;
                let btw: Vec<u16> = top_txt.encode_utf16().collect();
                brush.SetColor(&color_hex(
                    if cross_mon {
                        match tone {
                            ShellTone::Caution => COL_YELLOW_TEXT,
                            ShellTone::Unread => COL_BLUE_PAPER,
                            ShellTone::Standby => COL_META,
                        }
                    } else {
                        COL_META
                    },
                    1.0,
                ));
                rt.DrawText(
                    &btw,
                    &self.fmt_beacon_top,
                    &D2D_RECT_F { left: data_l, top: ci.t + 6.0, right: data_r, bottom: ci.t + 19.0 },
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );

                let chip_r = RectF::new(data_l, ci.t + 22.0, data_l + 14.0, ci.t + 36.0);
                brush.SetColor(&color_hex(COL_GRAPHITE, 1.0));
                rt.FillRectangle(&chip_r.to_d2d(), &brush);
                let ecw: Vec<u16> = edge.code().encode_utf16().collect();
                brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
                rt.DrawText(
                    &ecw,
                    &self.fmt_chip,
                    &chip_r.to_d2d(),
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );

                let ppw: Vec<u16> = pos_txt.encode_utf16().collect();
                brush.SetColor(&color_hex(COL_INK, 1.0));
                rt.DrawText(
                    &ppw,
                    &self.fmt_pod_pos,
                    &D2D_RECT_F { left: chip_r.r + 4.0, top: ci.t + 20.0, right: data_r, bottom: ci.t + 38.0 },
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );

                if let Some(sp) = sheen_p {
                    draw_sheen_105(&rt, ci, sp, 0.72);
                }
                rt.PopLayer();
            }

            rt.SetTransform(&Matrix3x2::identity());
            rt.EndDraw(None, None)
        };
        if hr.is_ok() {
            self.carrier
                .present(dst_x, dst_y, win_w_px, win_h_px, Some(HWND_TOPMOST));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_mini_monitors(
    rt: &ID2D1DCRenderTarget,
    brush: &ID2D1SolidColorBrush,
    monitors: &[MonitorInfoData],
    target_mon_idx: usize,
    target_mon: &MonitorInfoData,
    edge: DockEdge,
    target_leading_dip: f32,
    mini_bounds: RectF,
    tone: ShellTone,
) {
    let mini_rects = compute_mini_monitor_rects(monitors, mini_bounds);
    let is_single = monitors.len() == 1;
    let t_dpi = compute_effective_dpi_for_monitor(target_mon.work, target_mon.dpi);
    let sb_t = dims_for_edge(edge);
    let max_lead = max_standby_offset_dip(target_mon.work, t_dpi, edge, sb_t.standby_w, sb_t.standby_h);
    let ratio = if max_lead > 0.5 {
        (target_leading_dip / max_lead).clamp(0.0, 1.0)
    } else {
        0.0
    };
    unsafe {
        for (m_idx, mr) in mini_rects {
            let is_tgt = m_idx == target_mon_idx;
            brush.SetColor(&color_hex(
                if is_tgt { 0x2F3944 } else { 0x252D36 },
                if is_tgt { 1.0 } else { 0.48 },
            ));
            rt.FillRectangle(&mr.to_d2d(), brush);
            brush.SetColor(&color_hex(
                if is_tgt { 0xB4BEC7 } else { 0x5D666E },
                if is_tgt { 1.0 } else { 0.48 },
            ));
            rt.DrawRectangle(&mr.inset(0.5, 0.5).to_d2d(), brush, 1.0, None);
            if is_single {
                let scx = (mr.l + mr.r) * 0.5;
                brush.SetColor(&color_hex(0x667079, 1.0));
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: scx - 5.0,
                        top: mr.b + 1.5,
                        right: scx + 5.0,
                        bottom: mr.b + 3.5,
                    },
                    brush,
                );
            }
            if is_tgt {
                brush.SetColor(&color_hex(tone.signal_rgb(), 1.0));
                let (el_r, th_r) = match edge {
                    DockEdge::Right => {
                        let th = 5.0f32.min(mr.h());
                        let ty = mr.t + ratio * (mr.h() - th).max(0.0);
                        (
                            RectF::new(mr.r - 1.5, mr.t, mr.r + 0.5, mr.b),
                            RectF::new(mr.r - 3.0, ty, mr.r + 0.5, ty + th),
                        )
                    }
                    DockEdge::Left => {
                        let th = 5.0f32.min(mr.h());
                        let ty = mr.t + ratio * (mr.h() - th).max(0.0);
                        (
                            RectF::new(mr.l - 0.5, mr.t, mr.l + 1.5, mr.b),
                            RectF::new(mr.l - 0.5, ty, mr.l + 3.0, ty + th),
                        )
                    }
                    DockEdge::Top => {
                        let tw = 7.0f32.min(mr.w());
                        let tx = mr.l + ratio * (mr.w() - tw).max(0.0);
                        (
                            RectF::new(mr.l, mr.t - 0.5, mr.r, mr.t + 1.5),
                            RectF::new(tx, mr.t - 0.5, tx + tw, mr.t + 3.0),
                        )
                    }
                    DockEdge::Bottom => {
                        let tw = 7.0f32.min(mr.w());
                        let tx = mr.l + ratio * (mr.w() - tw).max(0.0);
                        (
                            RectF::new(mr.l, mr.b - 1.5, mr.r, mr.b + 0.5),
                            RectF::new(tx, mr.b - 3.0, tx + tw, mr.b + 0.5),
                        )
                    }
                };
                rt.FillRectangle(&el_r.to_d2d(), brush);
                rt.FillRectangle(&th_r.to_d2d(), brush);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_speed_lines(
    rt: &ID2D1DCRenderTarget,
    brush: &ID2D1SolidColorBrush,
    cx: f32,
    cy: f32,
    vx_dip: f32,
    vy_dip: f32,
    rx: f32,
    ry: f32,
    tone: ShellTone,
) {
    let speed = vx_dip.hypot(vy_dip);
    if speed <= 1.8 {
        return;
    }
    let tail_rad = vy_dip.atan2(vx_dip) + std::f32::consts::PI;
    let tail_deg = tail_rad.to_degrees();
    let denom = (tail_rad.cos() / rx).hypot(tail_rad.sin() / ry);
    let perim_r = if denom > 0.001 { 1.0 / denom + 6.0 } else { 52.0 };
    let len = ((speed - 1.8) * 1.9).clamp(0.0, 32.0);
    let op = ((speed - 1.8) / 10.0).clamp(0.0, 0.88);
    unsafe {
        let sl_tx = affine_transform(cx, cy, 0.0, 0.0, tail_deg, 0.0, 1.0, 1.0);
        rt.SetTransform(&sl_tx);
        brush.SetColor(&color_hex(tone.signal_rgb(), op));
        rt.FillRectangle(
            &D2D_RECT_F {
                left: cx + perim_r,
                top: cy - 9.0,
                right: cx + perim_r + len * 0.72,
                bottom: cy - 7.5,
            },
            brush,
        );
        brush.SetColor(&color_hex(COL_INK, op));
        rt.FillRectangle(
            &D2D_RECT_F {
                left: cx + perim_r,
                top: cy - 1.0,
                right: cx + perim_r + len,
                bottom: cy + 1.0,
            },
            brush,
        );
        brush.SetColor(&color_hex(tone.signal_rgb(), op * 0.85));
        rt.FillRectangle(
            &D2D_RECT_F {
                left: cx + perim_r,
                top: cy + 8.0,
                right: cx + perim_r + len * 0.56,
                bottom: cy + 9.5,
            },
            brush,
        );
        rt.SetTransform(&Matrix3x2::identity());
    }
}

fn draw_seam_badge(
    rt: &ID2D1DCRenderTarget,
    brush: &ID2D1SolidColorBrush,
    fmt_seam: &IDWriteTextFormat,
    top_dwell_ms: u32,
    x_anchor: f32,
    y_top: f32,
    win_w_dip: f32,
) {
    let badge_txt = format!("SEAM · 防误触 {}ms", top_dwell_ms);
    let bw = 132.0;
    let bh = 18.0;
    let bl = x_anchor.clamp(2.0, (win_w_dip - bw - 2.0).max(2.0));
    let br = RectF::new(bl, y_top, bl + bw, y_top + bh);
    unsafe {
        brush.SetColor(&color_hex(COL_INK, 0.28));
        rt.FillRectangle(&br.offset(2.0, 2.0).to_d2d(), brush);
        brush.SetColor(&color_hex(COL_PAPER_CAUTION, 1.0));
        rt.FillRectangle(&br.to_d2d(), brush);
        brush.SetColor(&color_hex(0xB89000, 1.0));
        rt.DrawRectangle(&br.inset(0.5, 0.5).to_d2d(), brush, 1.0, None);
        let btw: Vec<u16> = badge_txt.encode_utf16().collect();
        brush.SetColor(&color_hex(COL_YELLOW_TEXT, 1.0));
        rt.DrawText(
            &btw,
            fmt_seam,
            &br.to_d2d(),
            brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
            DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}

const COL_CANVAS_ALPHA_RGB: u32 = 0xE9EBE7;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_and_magnet_snaps_to_quarters() {
        assert_eq!(clamp_and_magnet_leading(100.0, 400.0, true), (100.0, Some(25)));
        assert_eq!(clamp_and_magnet_leading(204.0, 400.0, true), (200.0, Some(50)));
        assert_eq!(clamp_and_magnet_leading(295.0, 400.0, true), (300.0, Some(75)));
        assert_eq!(clamp_and_magnet_leading(215.0, 400.0, true), (215.0, None));
        assert_eq!(clamp_and_magnet_leading(202.0, 400.0, false), (202.0, None));
        assert_eq!(clamp_and_magnet_leading(-20.0, 400.0, true), (0.0, None));
        assert_eq!(clamp_and_magnet_leading(500.0, 400.0, true), (400.0, None));
    }

    #[test]
    fn nearest_edge_applies_hysteresis() {
        // Right at exact 100,100 corner: stays on previous edge
        assert_eq!(
            nearest_edge_with_hysteresis(100.0, 100.0, 1000.0, 800.0, DockEdge::Top),
            DockEdge::Top
        );
        assert_eq!(
            nearest_edge_with_hysteresis(100.0, 100.0, 1000.0, 800.0, DockEdge::Left),
            DockEdge::Left
        );
        // Clearly past hysteresis
        assert_eq!(
            nearest_edge_with_hysteresis(980.0, 400.0, 1000.0, 800.0, DockEdge::Left),
            DockEdge::Right
        );
    }

    #[test]
    fn axis_aware_stretch_handles_horizontal_and_vertical() {
        let (sx_h, sy_h) = axis_aware_stretch(12.0, 0.0);
        assert!(sx_h > 1.0 && sy_h < 1.0);
        let (sx_v, sy_v) = axis_aware_stretch(0.0, 12.0);
        assert!(sy_v > 1.0 && sx_v < 1.0);
        assert_eq!(axis_aware_stretch(0.0, 0.0), (1.0, 1.0));
    }

    #[test]
    fn mini_monitor_rects_keep_dual_stack_distinct() {
        let monitors = vec![
            MonitorInfoData {
                device_name: r"\\.\DISPLAY1".to_string(),
                monitor_rect: RECT { left: 0, top: 0, right: 2560, bottom: 1440 },
                work: RECT { left: 0, top: 0, right: 2560, bottom: 1380 },
                is_primary: true,
                dpi: 120,
            },
            MonitorInfoData {
                device_name: r"\\.\DISPLAY2".to_string(),
                monitor_rect: RECT { left: 724, top: 1440, right: 1836, bottom: 2274 },
                work: RECT { left: 724, top: 1440, right: 1836, bottom: 2226 },
                is_primary: false,
                dpi: 96,
            },
        ];
        let rects = compute_mini_monitor_rects(&monitors, RectF::new(0.0, 0.0, 32.0, 33.0));
        assert_eq!(rects.len(), 2);
        let m1 = rects[0].1;
        let m2 = rects[1].1;
        assert!(m1.w() > m2.w(), "primary M1 should be wider than secondary M2");
        assert!(m1.b < m2.t, "M1 should sit above M2 with gap");
    }

    #[test]
    fn compute_grab_along_dip_avoids_silent_horizontal_jump() {
        let work = RECT {
            left: 0,
            top: 0,
            right: 1112,
            bottom: 786,
        };
        let eff_dpi = 96.0;
        for edge in [DockEdge::Top, DockEdge::Bottom] {
            let sb = dims_for_edge(edge);
            let init_lead = leading_dip_from_standby_offset_dip(
                work,
                eff_dpi,
                edge,
                Some(24.0),
                sb.standby_w,
                sb.standby_h,
            );
            // Silent bar (78px wide) is right-aligned to the same offset_dip as Standby (184px wide)
            let silent_left = work.right as f32 - 24.0 - sb.silent_w;
            let down_pt = POINT {
                x: (silent_left + 10.0) as i32,
                y: 4,
            };
            let grab = compute_grab_along_dip(down_pt, work, eff_dpi, edge, init_lead, sb.standby_w);
            let raw_lead = down_pt.x as f32 - grab;
            assert!(
                (raw_lead - init_lead).abs() < 1.0,
                "edge={edge:?}: expected raw_lead={init_lead}, got {raw_lead}"
            );
        }
        for edge in [DockEdge::Right, DockEdge::Left] {
            let sb = dims_for_edge(edge);
            let init_lead = leading_dip_from_standby_offset_dip(
                work,
                eff_dpi,
                edge,
                Some(164.0),
                sb.standby_w,
                sb.standby_h,
            );
            let down_pt = POINT { x: 10, y: 184 };
            let grab = compute_grab_along_dip(down_pt, work, eff_dpi, edge, init_lead, sb.standby_h);
            assert!((grab - 20.0).abs() < 1e-3);
        }
    }

    #[test]
    fn offset_leading_roundtrip_all_edges_and_dpis() {
        let cases = [
            (
                RECT {
                    left: 0,
                    top: 0,
                    right: 1112,
                    bottom: 786,
                },
                96.0,
            ),
            (
                RECT {
                    left: 0,
                    top: 0,
                    right: 2560,
                    bottom: 1380,
                },
                120.0,
            ),
        ];
        for (work, dpi) in cases {
            for edge in [DockEdge::Right, DockEdge::Left, DockEdge::Top, DockEdge::Bottom] {
                let sb = dims_for_edge(edge);
                for target_off in [0.0f32, 24.0, 164.0, 320.0] {
                    let lead = leading_dip_from_standby_offset_dip(
                        work,
                        dpi,
                        edge,
                        Some(target_off),
                        sb.standby_w,
                        sb.standby_h,
                    );
                    let roundtrip = standby_offset_dip_from_leading_dip(
                        work,
                        dpi,
                        edge,
                        lead,
                        sb.standby_w,
                        sb.standby_h,
                    );
                    assert!(
                        (roundtrip - target_off).abs() < 1e-3,
                        "dpi={dpi} edge={edge:?} target={target_off} got {roundtrip}"
                    );
                }
            }
        }
    }

    #[test]
    fn short_angle_delta_wraps_shortest_path() {
        assert!((short_angle_delta(90.0, 0.0) - 90.0).abs() < 1e-4);
        assert!((short_angle_delta(-90.0, 180.0) - 90.0).abs() < 1e-4);
        assert!((short_angle_delta(180.0, -90.0) - (-90.0)).abs() < 1e-4);
        assert!((short_angle_delta(10.0, 350.0) - 20.0).abs() < 1e-4);
        assert!((short_angle_delta(350.0, 10.0) - (-20.0)).abs() < 1e-4);
    }

    #[test]
    fn platen_angle_and_piston_extension_bounds() {
        assert_eq!(platen_deg_for_edge(DockEdge::Right), 0.0);
        assert_eq!(platen_deg_for_edge(DockEdge::Bottom), 90.0);
        assert_eq!(platen_deg_for_edge(DockEdge::Left), 180.0);
        assert_eq!(platen_deg_for_edge(DockEdge::Top), -90.0);

        assert_eq!(compute_platen_extension(200.0), 0.0);
        assert_eq!(compute_platen_extension(160.0), 0.0);
        assert!((compute_platen_extension(105.0) - 4.5).abs() < 1e-3);
        assert_eq!(compute_platen_extension(50.0), 9.0);
        assert_eq!(compute_platen_extension(0.0), 9.0);
    }

    #[test]
    fn beacon_flight_geometry_stays_within_carrier_bounds() {
        let cx = CARRIER_BEACON_W_DIP * 0.5;
        let cy = CARRIER_BEACON_H_DIP * 0.5;
        let max_flare = 10.0f32;
        let nx = max_flare * 0.45;
        let local_pts: [(f32, f32); 6] = [
            // ghost-2 outer corner
            (-74.0 - 8.0, -26.0),
            // ghost-1 outer corner
            (-76.0 - 4.0, -25.0),
            // max-flare fin tip
            (-74.0 - max_flare * 0.45, -23.0 - max_flare * 0.75),
            // max-flare nose tip
            (79.0 + nx, 0.0),
            // fin bottom tip
            (-74.0 - max_flare * 0.45, 23.0 + max_flare * 0.75),
            // nose top corner
            (64.0 + nx, -8.0),
        ];
        for deg in (0..360).step_by(5) {
            let rad = (deg as f32).to_radians();
            let (s, c) = rad.sin_cos();
            for &(lx, ly) in &local_pts {
                let x = cx + lx * c - ly * s;
                let y = cy + lx * s + ly * c;
                assert!(
                    x >= 0.0 && x <= CARRIER_BEACON_W_DIP && y >= 0.0 && y <= CARRIER_BEACON_H_DIP,
                    "flight vertex ({lx}, {ly}) at {deg}° projected to ({x:.1}, {y:.1}) outside {}x{}",
                    CARRIER_BEACON_W_DIP,
                    CARRIER_BEACON_H_DIP
                );
            }
            // Orbiting homing chevron tip (orbit rx=74, ry=42, chevron max +7)
            let hx = cx + c * 74.0;
            let hy = cy + s * 42.0;
            let tx = hx + c * 7.0;
            let ty = hy + s * 7.0;
            assert!(
                tx >= 0.0 && tx <= CARRIER_BEACON_W_DIP && ty >= 0.0 && ty <= CARRIER_BEACON_H_DIP,
                "homing tip at {deg}° projected to ({tx:.1}, {ty:.1}) outside {}x{}",
                CARRIER_BEACON_W_DIP,
                CARRIER_BEACON_H_DIP
            );
        }
    }

    #[test]
    fn expanded_drag_helpers_center_grab_align_rail_and_spawn_at_cursor() {
        let work = RECT {
            left: 0,
            top: 0,
            right: 1112,
            bottom: 786,
        };
        let eff_dpi = 96.0;
        let down_pt = POINT { x: 900, y: 420 };
        let shell_rc = RECT {
            left: 824,
            top: 414,
            right: 1112,
            bottom: 786,
        };

        let sb_v = dims_for_edge(DockEdge::Right);
        let grab_v = compute_drag_grab_along_dip(
            down_pt,
            work,
            eff_dpi,
            DockEdge::Right,
            660.0,
            sb_v.standby_h,
            true,
        );
        assert!((grab_v - sb_v.standby_h * 0.5).abs() < 1e-4);

        let sb_h = dims_for_edge(DockEdge::Top);
        let grab_h = compute_drag_grab_along_dip(
            down_pt,
            work,
            eff_dpi,
            DockEdge::Top,
            700.0,
            sb_h.standby_w,
            true,
        );
        assert!((grab_h - sb_h.standby_w * 0.5).abs() < 1e-4);

        // Even if saved orig_lead_dip was 660 (expanded clamped up to 414), rail aligns to cursor
        let cur_pt = POINT { x: 1090, y: 426 };
        let start_lead = compute_initial_rail_lead_dip(
            cur_pt,
            work,
            eff_dpi,
            DockEdge::Right,
            660.0,
            grab_v,
            sb_v.standby_w,
            sb_v.standby_h,
            true,
        );
        assert!((start_lead - (426.0 - sb_v.standby_h * 0.5)).abs() <= MAGNET_SNAP_DIP);
        assert_eq!(
            compute_initial_rail_lead_dip(
                cur_pt,
                work,
                eff_dpi,
                DockEdge::Right,
                660.0,
                grab_v,
                sb_v.standby_w,
                sb_v.standby_h,
                false,
            ),
            660.0
        );

        let spawn_exp = initial_drag_spawn_rect(cur_pt, shell_rc, true);
        assert_eq!(
            spawn_exp,
            RECT {
                left: 1090,
                top: 426,
                right: 1090,
                bottom: 426,
            }
        );
        assert_eq!(initial_drag_spawn_rect(cur_pt, shell_rc, false), shell_rc);
    }
}
