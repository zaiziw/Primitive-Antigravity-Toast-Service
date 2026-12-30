use crate::model::DockEdge;
use crate::win_util::FxSide;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CubicBezier {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

impl CubicBezier {
    pub const fn new(x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        Self { x1, y1, x2, y2 }
    }

    fn sample_curve_x(&self, t: f32) -> f32 {
        let inv = 1.0 - t;
        3.0 * inv * inv * t * self.x1 + 3.0 * inv * t * t * self.x2 + t * t * t
    }

    fn sample_curve_y(&self, t: f32) -> f32 {
        let inv = 1.0 - t;
        3.0 * inv * inv * t * self.y1 + 3.0 * inv * t * t * self.y2 + t * t * t
    }

    fn sample_curve_dx(&self, t: f32) -> f32 {
        let inv = 1.0 - t;
        3.0 * inv * inv * self.x1
            + 6.0 * inv * t * (self.x2 - self.x1)
            + 3.0 * t * t * (1.0 - self.x2)
    }

    pub fn eval(&self, x: f32) -> f32 {
        if x <= 0.0 {
            return 0.0;
        }
        if x >= 1.0 {
            return 1.0;
        }
        // Newton-Raphson with bisection fallback for guaranteed convergence
        let mut t = x;
        for _ in 0..8 {
            let err = self.sample_curve_x(t) - x;
            if err.abs() < 1e-5 {
                return self.sample_curve_y(t);
            }
            let dx = self.sample_curve_dx(t);
            if dx.abs() < 1e-6 {
                break;
            }
            t = (t - err / dx).clamp(0.0, 1.0);
        }
        let mut lo = 0.0f32;
        let mut hi = 1.0f32;
        t = x;
        for _ in 0..16 {
            let cx = self.sample_curve_x(t);
            if (cx - x).abs() < 1e-5 {
                break;
            }
            if cx < x {
                lo = t;
            } else {
                hi = t;
            }
            t = 0.5 * (lo + hi);
        }
        self.sample_curve_y(t)
    }
}

pub const EASE_OP: CubicBezier = CubicBezier::new(0.16, 1.0, 0.3, 1.0);
pub const EASE_STANDARD: CubicBezier = CubicBezier::new(0.2, 0.0, 0.0, 1.0);
pub const EASE_EMPH: CubicBezier = CubicBezier::new(0.2, 0.8, 0.2, 1.0);
#[allow(dead_code)]
pub const EASE_OVERLAY: CubicBezier = CubicBezier::new(0.22, 1.0, 0.36, 1.0);
pub const EASE_SHUTTER_OPEN: CubicBezier = CubicBezier::new(0.36, 0.04, 0.22, 1.0);
pub const EASE_SHUTTER_CLOSE: CubicBezier = CubicBezier::new(0.55, 0.0, 0.35, 1.0);
pub const EASE_OUT: CubicBezier = CubicBezier::new(0.0, 0.0, 0.58, 1.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewState {
    Silent,
    Standby,
    Peek,
    Expanded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellTone {
    Caution,
    Unread,
    Standby,
}

impl ShellTone {
    pub fn signal_rgb(self) -> u32 {
        match self {
            ShellTone::Caution => 0xFFD802,
            ShellTone::Unread => 0x0098DC,
            ShellTone::Standby => 0x8C949A,
        }
    }

    pub fn signal_text_rgb(self) -> u32 {
        match self {
            ShellTone::Caution => 0x7A6300,
            ShellTone::Unread => 0x0073A1,
            ShellTone::Standby => 0x525B61,
        }
    }

    pub fn outline_rgb(self) -> u32 {
        match self {
            ShellTone::Caution => 0xB58E00,
            ShellTone::Unread | ShellTone::Standby => 0x262C33,
        }
    }

    pub fn pulse_rgb(self) -> u32 {
        match self {
            ShellTone::Caution => 0xF1C644,
            ShellTone::Unread => 0x0098DC,
            ShellTone::Standby => 0x8C949A,
        }
    }

    pub fn pulse_rim_rgb(self) -> u32 {
        match self {
            ShellTone::Caution => 0xFFD802,
            ShellTone::Unread => 0x0098DC,
            ShellTone::Standby => 0x8C949A,
        }
    }

    pub fn shutter_palette(self) -> (u32, u32, f32, u32, f32) {
        // (stroke_rgb, keyline_rgb, keyline_alpha, tint_rgb, tint_alpha)
        match self {
            ShellTone::Caution => (0xFFD802, 0xB58E00, 0.62, 0xFFD802, 0.18),
            ShellTone::Unread => (0x0098DC, 0x0073A1, 0.55, 0x22BBFF, 0.18),
            ShellTone::Standby => (0xF6540E, 0xC33E05, 0.55, 0xF6540E, 0.14),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ShellDimensions {
    pub silent_w: f32,
    pub silent_h: f32,
    pub standby_w: f32,
    pub standby_h: f32,
    pub peek_w: f32,
    pub expanded_w: f32,
    pub expanded_h: f32,
}

pub fn dims_for_edge(edge: DockEdge) -> ShellDimensions {
    if edge.is_horizontal() {
        ShellDimensions {
            silent_w: 78.0,
            silent_h: 10.0,
            standby_w: 188.0,
            standby_h: 28.0,
            peek_w: 294.0,
            expanded_w: 300.0,
            expanded_h: 364.0,
        }
    } else {
        ShellDimensions {
            silent_w: 8.0,
            silent_h: 72.0,
            standby_w: 32.0,
            standby_h: 122.0,
            peek_w: 276.0,
            expanded_w: 288.0,
            expanded_h: 372.0,
        }
    }
}

pub fn outer_chamfer_for_state(state: ViewState) -> f32 {
    match state {
        ViewState::Silent => 0.0,
        ViewState::Standby => 8.0,
        ViewState::Peek | ViewState::Expanded => 14.0,
    }
}

pub fn shadow_offset_for_state(state: ViewState) -> f32 {
    match state {
        ViewState::Silent => 2.0,
        ViewState::Standby => 4.0,
        ViewState::Peek | ViewState::Expanded => 6.0,
    }
}

/// Exact integer-pixel 2px border width expressed in DIPs.
pub fn border_dip(eff_dpi: f32) -> f32 {
    let scale = eff_dpi.max(96.0) / 96.0;
    (2.0 * scale).round().max(2.0) / scale
}

/// Exact inner 45° chamfer offset so the 2px stroke width stays parallel on the diagonal.
pub fn inner_chamfer(outer_cut: f32, b_dip: f32) -> f32 {
    if outer_cut <= 0.0 {
        0.0
    } else {
        (outer_cut - (2.0 - std::f32::consts::SQRT_2) * b_dip).max(0.0)
    }
}

/// Exact outer 45° chamfer offset so a parallel contour at perpendicular distance `outset`
/// stays equidistant from the shell border along both straight edges and the diagonal bevel.
pub fn outer_chamfer_offset(outer_cut: f32, outset: f32) -> f32 {
    if outer_cut <= 0.0 {
        0.0
    } else {
        outer_cut + (2.0 - std::f32::consts::SQRT_2) * outset.max(0.0)
    }
}

pub const PEEK_PULSE_SETTLE_DELAY_MS: f32 = 500.0;
pub const STANDBY_PULSE_SETTLE_DELAY_MS: f32 = 600.0;
pub const OUTLINE_PULSE_WAVE_MS: f32 = 820.0;
pub const OUTLINE_PULSE_PERIOD_MS: f32 = 1200.0; // 820ms ease-out wave + 380ms beat pause

#[derive(Debug, Clone, Copy)]
pub struct OutlinePulseProfile {
    pub settle_delay_ms: f32,
    pub start_outset_dip: f32,
    pub max_outset_dip: f32,
    pub start_stroke_dip: f32,
    pub end_stroke_dip: f32,
}

pub const PEEK_PULSE_PROFILE: OutlinePulseProfile = OutlinePulseProfile {
    settle_delay_ms: PEEK_PULSE_SETTLE_DELAY_MS,
    start_outset_dip: 0.6,
    max_outset_dip: 16.5,
    start_stroke_dip: 2.4,
    end_stroke_dip: 1.2,
};

pub const STANDBY_PULSE_PROFILE: OutlinePulseProfile = OutlinePulseProfile {
    settle_delay_ms: STANDBY_PULSE_SETTLE_DELAY_MS,
    start_outset_dip: 0.6,
    max_outset_dip: 13.0,
    start_stroke_dip: 2.2,
    end_stroke_dip: 1.1,
};

#[derive(Debug, Clone, Copy)]
pub struct OutlinePulseSample {
    pub outset_dip: f32,
    pub stroke_dip: f32,
    pub alpha: f32,
    /// 0.0..=1.0 intensity for flashing the stationary outer shell border at wave onset.
    pub rim_boost: f32,
}

/// Sample the cyclic AK/UI-style outward outline pulse (`ak-radio` / `ak-outline-fade`).
/// Returns `None` during the initial `settle_delay_ms` pause and during each inter-wave rest beat.
pub fn sample_outline_pulse(
    elapsed_ms: f32,
    profile: OutlinePulseProfile,
) -> Option<OutlinePulseSample> {
    let active_ms = elapsed_ms - profile.settle_delay_ms.max(0.0);
    if active_ms < 0.0 {
        return None;
    }
    let cycle_ms = active_ms.rem_euclid(OUTLINE_PULSE_PERIOD_MS);
    if cycle_ms >= OUTLINE_PULSE_WAVE_MS {
        return None;
    }
    let raw_t = (cycle_ms / OUTLINE_PULSE_WAVE_MS).clamp(0.0, 1.0);
    let p = EASE_OUT.eval(raw_t);
    let alpha = (1.0 - p) * 0.92;
    let rim_boost = if raw_t < 0.45 {
        (1.0 - EASE_OUT.eval((raw_t / 0.45).clamp(0.0, 1.0))).clamp(0.0, 1.0)
    } else {
        0.0
    };
    Some(OutlinePulseSample {
        outset_dip: lerp(profile.start_outset_dip, profile.max_outset_dip, p),
        stroke_dip: lerp(profile.start_stroke_dip, profile.end_stroke_dip, p),
        alpha,
        rim_boost,
    })
}

/// (left, top, right, bottom) border insets; 0.0 on the docked wall.
pub fn inner_body_insets(edge: DockEdge, b_dip: f32) -> (f32, f32, f32, f32) {
    match edge {
        DockEdge::Right => (b_dip, b_dip, 0.0, b_dip),
        DockEdge::Left => (0.0, b_dip, b_dip, b_dip),
        DockEdge::Top => (b_dip, 0.0, b_dip, b_dip),
        DockEdge::Bottom => (b_dip, b_dip, b_dip, 0.0),
    }
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn lerp_rgb(c0: u32, c1: u32, t: f32) -> u32 {
    let tc = t.clamp(0.0, 1.0);
    let r0 = ((c0 >> 16) & 0xFF) as f32;
    let g0 = ((c0 >> 8) & 0xFF) as f32;
    let b0 = (c0 & 0xFF) as f32;
    let r1 = ((c1 >> 16) & 0xFF) as f32;
    let g1 = ((c1 >> 8) & 0xFF) as f32;
    let b1 = (c1 & 0xFF) as f32;
    let r = (r0 + (r1 - r0) * tc).round().clamp(0.0, 255.0) as u32;
    let g = (g0 + (g1 - g0) * tc).round().clamp(0.0, 255.0) as u32;
    let b = (b0 + (b1 - b0) * tc).round().clamp(0.0, 255.0) as u32;
    (r << 16) | (g << 8) | b
}

#[derive(Debug, Clone, Copy)]
pub struct FloatAnim {
    pub from: f32,
    pub to: f32,
    pub start: Instant,
    pub delay_ms: f32,
    pub duration_ms: f32,
    pub ease: CubicBezier,
}

impl FloatAnim {
    pub fn new(
        from: f32,
        to: f32,
        now: Instant,
        delay_ms: f32,
        duration_ms: f32,
        ease: CubicBezier,
    ) -> Self {
        Self {
            from,
            to,
            start: now,
            delay_ms,
            duration_ms: duration_ms.max(1.0),
            ease,
        }
    }

    pub fn value(&self, now: Instant) -> f32 {
        let elapsed = now.saturating_duration_since(self.start).as_secs_f32() * 1000.0;
        let t = ((elapsed - self.delay_ms) / self.duration_ms).clamp(0.0, 1.0);
        lerp(self.from, self.to, self.ease.eval(t))
    }

    pub fn is_done(&self, now: Instant) -> bool {
        let elapsed = now.saturating_duration_since(self.start).as_secs_f32() * 1000.0;
        elapsed >= self.delay_ms + self.duration_ms
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ShutterSweep {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub rot_deg: f32,
    pub blade_w: f32,
    pub stage_w: f32,
    pub stage_h: f32,
    pub duration_ms: f32,
    pub ease: CubicBezier,
    pub is_close: bool,
    pub start: Instant,
    pub tone: ShellTone,
}

impl ShutterSweep {
    pub fn sample(&self, now: Instant) -> Option<(f32, f32, f32, f32, f32)> {
        let elapsed = now.saturating_duration_since(self.start).as_secs_f32() * 1000.0;
        if elapsed < 0.0 || elapsed > self.duration_ms {
            return None;
        }
        let raw_t = (elapsed / self.duration_ms).clamp(0.0, 1.0);
        let eased = self.ease.eval(raw_t);
        let cx = lerp(self.x0, self.x1, eased);
        let cy = lerp(self.y0, self.y1, eased);
        let opacity = if raw_t < 0.08 {
            raw_t / 0.08
        } else if raw_t > 0.88 {
            ((1.0 - raw_t) / 0.12).clamp(0.0, 1.0)
        } else {
            1.0
        };
        Some((cx, cy, self.rot_deg, self.blade_w, opacity))
    }

    pub fn is_done(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start).as_secs_f32() * 1000.0 >= self.duration_ms
    }
}

pub fn canonical_origin(dock: DockEdge, w: f32, h: f32) -> (f32, f32) {
    match dock {
        DockEdge::Right | DockEdge::Top => (w, 0.0),
        DockEdge::Left => (0.0, 0.0),
        DockEdge::Bottom => (w, h),
    }
}

pub fn compute_shutter_sweep(
    dock: DockEdge,
    fx_side: FxSide,
    stage_w: f32,
    stage_h: f32,
    origin_opt: Option<(f32, f32)>,
    is_close: bool,
    is_peek: bool,
    tone: ShellTone,
    now: Instant,
) -> ShutterSweep {
    let w = stage_w.max(1.0);
    let h = stage_h.max(1.0);
    let (cx_def, cy_def) = canonical_origin(dock, w, h);
    let sx = origin_opt.map(|p| p.0.clamp(0.0, w)).unwrap_or(cx_def);
    let sy = origin_opt.map(|p| p.1.clamp(0.0, h)).unwrap_or(cy_def);

    let (ex, ey) = match dock {
        DockEdge::Right => (0.0, if sy <= h * 0.5 { h } else { 0.0 }),
        DockEdge::Left => (w, if sy <= h * 0.5 { h } else { 0.0 }),
        DockEdge::Top => (if fx_side == FxSide::Right { 0.0 } else { w }, h),
        DockEdge::Bottom => (if fx_side == FxSide::Right { 0.0 } else { w }, 0.0),
    };

    let dir_x = if (ex - sx).abs() < 1e-4 {
        if dock == DockEdge::Left {
            1.0
        } else {
            -1.0
        }
    } else if ex < sx {
        -1.0
    } else {
        1.0
    };
    let dir_y = if (ey - sy).abs() < 1e-4 {
        if dock == DockEdge::Bottom {
            -1.0
        } else {
            1.0
        }
    } else if ey < sy {
        -1.0
    } else {
        1.0
    };

    const ANGLE_DEG: f32 = 35.0;
    let rad = ANGLE_DEG.to_radians();
    let mut ux = dir_x * rad.cos();
    let mut uy = dir_y * rad.sin();
    let rot_deg = if dir_x * dir_y < 0.0 {
        -ANGLE_DEG
    } else {
        ANGLE_DEG
    };

    if is_close {
        ux = -ux;
        uy = -uy;
    }

    let bw = if is_close {
        38.0
    } else if is_peek {
        52.0
    } else {
        64.0
    };

    let projs = [0.0, w * ux, h * uy, w * ux + h * uy];
    let s_min = projs.iter().copied().fold(f32::INFINITY, f32::min);
    let s_max = projs.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let s_mid = (w * 0.5) * ux + (h * 0.5) * uy;

    let (s_start, s_end) = if is_close {
        (s_min - bw * 0.55, s_max + bw * 0.55)
    } else {
        let s_click = sx * ux + sy * uy;
        (s_click - bw * 0.45, s_max + bw * 0.65)
    };

    ShutterSweep {
        x0: w * 0.5 + (s_start - s_mid) * ux,
        y0: h * 0.5 + (s_start - s_mid) * uy,
        x1: w * 0.5 + (s_end - s_mid) * ux,
        y1: h * 0.5 + (s_end - s_mid) * uy,
        rot_deg,
        blade_w: bw,
        stage_w: w,
        stage_h: h,
        duration_ms: if is_close { 260.0 } else { 440.0 },
        ease: if is_close {
            EASE_SHUTTER_CLOSE
        } else {
            EASE_SHUTTER_OPEN
        },
        is_close,
        start: now,
        tone,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cubic_bezier_endpoints_and_monotonicity() {
        for curve in [
            EASE_OP,
            EASE_STANDARD,
            EASE_EMPH,
            EASE_OVERLAY,
            EASE_SHUTTER_OPEN,
            EASE_SHUTTER_CLOSE,
            EASE_OUT,
        ] {
            assert_eq!(curve.eval(0.0), 0.0);
            assert_eq!(curve.eval(1.0), 1.0);
            let mut prev = 0.0f32;
            for i in 1..=20 {
                let x = i as f32 / 20.0;
                let y = curve.eval(x);
                assert!(
                    y >= prev - 1e-4 && y <= 1.0 + 1e-4,
                    "curve {:?} not monotonic at x={x}: {prev} -> {y}",
                    curve
                );
                prev = y;
            }
        }
    }

    #[test]
    fn inner_chamfer_matches_prototype_math() {
        let c14 = inner_chamfer(14.0, 2.0);
        let c8 = inner_chamfer(8.0, 2.0);
        assert!((c14 - 12.828).abs() < 0.05, "got {c14}");
        assert!((c8 - 6.828).abs() < 0.05, "got {c8}");
        assert_eq!(inner_chamfer(0.0, 2.0), 0.0);
    }

    #[test]
    fn outer_chamfer_offset_is_parallel_and_inverse_of_inner() {
        assert_eq!(outer_chamfer_offset(0.0, 10.0), 0.0);
        let o14 = outer_chamfer_offset(14.0, 10.0);
        assert!((o14 - 19.858).abs() < 0.05, "got {o14}");
        let roundtrip = inner_chamfer(outer_chamfer_offset(14.0, 2.0), 2.0);
        assert!((roundtrip - 14.0).abs() < 1e-4, "got {roundtrip}");
    }

    #[test]
    fn outline_pulse_settle_wave_rest_and_wrap() {
        assert!(sample_outline_pulse(0.0, PEEK_PULSE_PROFILE).is_none());
        assert!(sample_outline_pulse(499.0, PEEK_PULSE_PROFILE).is_none());

        let s0 = sample_outline_pulse(PEEK_PULSE_SETTLE_DELAY_MS, PEEK_PULSE_PROFILE)
            .expect("launch sample after peek settle");
        assert!((s0.outset_dip - PEEK_PULSE_PROFILE.start_outset_dip).abs() < 1e-3);
        assert!((s0.stroke_dip - PEEK_PULSE_PROFILE.start_stroke_dip).abs() < 1e-3);
        assert!((s0.alpha - 0.92).abs() < 1e-3);
        assert!((s0.rim_boost - 1.0).abs() < 1e-3);

        let mut prev_outset = s0.outset_dip;
        let mut prev_alpha = s0.alpha;
        let mut prev_stroke = s0.stroke_dip;
        for step in 1..20 {
            let t = PEEK_PULSE_SETTLE_DELAY_MS + OUTLINE_PULSE_WAVE_MS * (step as f32 / 20.0);
            let s = sample_outline_pulse(t, PEEK_PULSE_PROFILE).expect("active wave sample");
            assert!(s.outset_dip >= prev_outset - 1e-4);
            assert!(s.alpha <= prev_alpha + 1e-4);
            assert!(s.stroke_dip <= prev_stroke + 1e-4);
            prev_outset = s.outset_dip;
            prev_alpha = s.alpha;
            prev_stroke = s.stroke_dip;
        }

        assert!(sample_outline_pulse(PEEK_PULSE_SETTLE_DELAY_MS + 900.0, PEEK_PULSE_PROFILE).is_none());
        assert!(sample_outline_pulse(PEEK_PULSE_SETTLE_DELAY_MS + 1199.0, PEEK_PULSE_PROFILE).is_none());

        let wrapped = sample_outline_pulse(
            PEEK_PULSE_SETTLE_DELAY_MS + OUTLINE_PULSE_PERIOD_MS,
            PEEK_PULSE_PROFILE,
        )
        .expect("wrapped launch");
        assert!((wrapped.outset_dip - s0.outset_dip).abs() < 1e-3);
        assert!((wrapped.alpha - s0.alpha).abs() < 1e-3);

        assert!(sample_outline_pulse(STANDBY_PULSE_SETTLE_DELAY_MS - 1.0, STANDBY_PULSE_PROFILE).is_none());
        let sb0 = sample_outline_pulse(STANDBY_PULSE_SETTLE_DELAY_MS, STANDBY_PULSE_PROFILE)
            .expect("standby launch sample");
        assert!((sb0.outset_dip - STANDBY_PULSE_PROFILE.start_outset_dip).abs() < 1e-3);
        assert!((sb0.stroke_dip - STANDBY_PULSE_PROFILE.start_stroke_dip).abs() < 1e-3);
    }

    #[test]
    fn shutter_sweep_uses_35_deg_and_crosses_stage() {
        let now = Instant::now();
        for dock in [DockEdge::Right, DockEdge::Left, DockEdge::Top, DockEdge::Bottom] {
            for is_close in [false, true] {
                let sw = compute_shutter_sweep(
                    dock,
                    if dock == DockEdge::Left {
                        FxSide::Left
                    } else {
                        FxSide::Right
                    },
                    286.0,
                    368.0,
                    None,
                    is_close,
                    false,
                    ShellTone::Caution,
                    now,
                );
                assert!(
                    (sw.rot_deg.abs() - 35.0).abs() < 1e-4,
                    "expected ±35°, got {}",
                    sw.rot_deg
                );
                let dist = ((sw.x1 - sw.x0).powi(2) + (sw.y1 - sw.y0).powi(2)).sqrt();
                assert!(dist > 250.0, "sweep distance too short: {dist}");
                assert!(sw.sample(now).is_some());
            }
        }
    }
}
