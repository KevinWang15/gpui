//! Feedback & loading components: [`ProgressBar`], [`ProgressRing`],
//! [`Spinner`], [`Skeleton`], and [`EmptyState`].

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use scheduler::Instant;

use smallvec::SmallVec;

use crate::{
    AnyElement, App, Background, BorderStyle, Bounds, ContentMask, Corners, Edges, ElementId,
    FontWeight, Hsla, IntoElement, PathBuilder, Pixels, Point, QuadAnimationCurve,
    QuadAnimationMode, RenderOnce, SharedString, Size, StyleRefinement, Styled, TextAlign,
    TextRun, Window, canvas, div, linear_color_stop, linear_gradient, point, prelude::*, px, quad,
    relative, transparent_black,
};
use crate::icons::{Icon, IconSize, LucideIcon};

use super::theme::{ActiveTheme, ComponentSize, SPRING_SMOOTH, Theme, ThemeMode, tabular_numerals};

struct ProgressAnimState {
    last_ratio: f32,
    from_ratio: f32,
    started_at: Option<Instant>,
}

const PROGRESS_ANIM_MAX_MS: u64 = 650;

/// Semantic color tone for [`ProgressBar`] and [`ProgressSegment`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ProgressTone {
    /// Theme primary accent (default).
    #[default]
    Primary,
    /// Success / completed green.
    Success,
    /// Warning / caution amber.
    Warning,
    /// Error / destructive red.
    Destructive,
    /// Informational blue.
    Info,
}

impl ProgressTone {
    /// Resolves this tone to its theme color.
    pub fn color(self, theme: &Theme) -> Hsla {
        match self {
            Self::Primary => theme.primary,
            Self::Success => theme.success,
            Self::Warning => theme.warning,
            Self::Destructive => theme.destructive,
            Self::Info => theme.info,
        }
    }
}

/// One colored segment inside a multi-segment stacked [`ProgressBar`].
#[derive(Clone, Debug)]
pub struct ProgressSegment {
    /// Segment magnitude in the same unit as [`ProgressBar::max`].
    pub value: f32,
    /// Semantic tone used when `color` is `None`.
    pub tone: ProgressTone,
    /// Optional explicit color override.
    pub color: Option<Hsla>,
    /// Optional legend label displayed when [`ProgressBar::show_legend`] is enabled.
    pub label: Option<SharedString>,
}

impl ProgressSegment {
    /// Creates a new stacked progress segment with magnitude `value`.
    pub fn new(value: f32) -> Self {
        Self {
            value,
            tone: ProgressTone::Primary,
            color: None,
            label: None,
        }
    }

    /// Sets the semantic color tone for this segment.
    pub fn tone(mut self, tone: ProgressTone) -> Self {
        self.tone = tone;
        self
    }

    /// Shorthand for [`ProgressTone::Success`].
    pub fn success(self) -> Self {
        self.tone(ProgressTone::Success)
    }

    /// Shorthand for [`ProgressTone::Warning`].
    pub fn warning(self) -> Self {
        self.tone(ProgressTone::Warning)
    }

    /// Shorthand for [`ProgressTone::Destructive`].
    pub fn destructive(self) -> Self {
        self.tone(ProgressTone::Destructive)
    }

    /// Shorthand for [`ProgressTone::Info`].
    pub fn info(self) -> Self {
        self.tone(ProgressTone::Info)
    }

    /// Sets an explicit fill color for this segment.
    pub fn color(mut self, color: impl Into<Hsla>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// Sets an optional label shown in the stacked legend.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    fn resolved_color(&self, theme: &Theme) -> Hsla {
        self.color.unwrap_or_else(|| self.tone.color(theme))
    }
}

fn luminous_fill_gradient(base: Hsla, is_dark: bool) -> Background {
    let start = Hsla {
        l: (base.l - if is_dark { 0.04 } else { 0.02 }).clamp(0.05, 0.94),
        ..base
    };
    let end = Hsla {
        h: (base.h + 0.028).rem_euclid(1.0),
        s: (base.s + 0.05).min(1.0),
        l: (base.l + if is_dark { 0.08 } else { 0.06 }).clamp(0.08, 0.95),
        ..base
    };
    linear_gradient(
        90.0,
        linear_color_stop(start, 0.0),
        linear_color_stop(end, 1.0),
    )
}

fn format_percentage(ratio: f32, precision: usize) -> String {
    let pct = (ratio.clamp(0.0, 1.0) * 100.0).clamp(0.0, 100.0);
    match precision.min(2) {
        0 => format!("{}%", pct.round() as u32),
        1 => format!("{pct:.1}%"),
        _ => format!("{pct:.2}%"),
    }
}

/// Tactile GPU-accelerated progress bar supporting:
/// - Smooth spring interpolation via [`ProgressBar::animated`]
/// - Semantic tones ([`ProgressTone`]) with luminous gradient fill and top specular highlight
/// - Zero-relayout GPU traveling shimmer ([`ProgressBar::shimmer`]) for active work
/// - Zero-relayout GPU indeterminate pill ([`ProgressBar::indeterminate`])
/// - Multi-segment stacked breakdowns ([`ProgressBar::segments`]) with optional legend
/// - Notched step dividers ([`ProgressBar::steps`]), tabular decimal precision, inside-bar labels,
///   value text, and captions.
#[derive(IntoElement)]
pub struct ProgressBar {
    id: Option<ElementId>,
    value: f32,
    max: f32,
    size: ComponentSize,
    tone: ProgressTone,
    color: Option<Hsla>,
    label: Option<SharedString>,
    description: Option<SharedString>,
    value_text: Option<SharedString>,
    show_percentage: bool,
    precision: usize,
    label_inside: bool,
    indeterminate: bool,
    shimmer: bool,
    steps: Option<usize>,
    segments: Vec<ProgressSegment>,
    show_legend: bool,
    style: StyleRefinement,
}

/// Convenience constructor for [`ProgressBar::new`].
pub fn progress_bar(value: f32) -> ProgressBar {
    ProgressBar::new(value)
}

impl ProgressBar {
    /// Creates a progress bar where `value` is in `0.0..=100.0` by default.
    pub fn new(value: f32) -> Self {
        Self {
            id: None,
            value,
            max: 100.0,
            size: ComponentSize::Md,
            tone: ProgressTone::Primary,
            color: None,
            label: None,
            description: None,
            value_text: None,
            show_percentage: false,
            precision: 0,
            label_inside: false,
            indeterminate: false,
            shimmer: false,
            steps: None,
            segments: Vec::new(),
            show_legend: false,
            style: StyleRefinement::default(),
        }
    }

    /// Enables smooth spring interpolation between value changes keyed by `id`.
    pub fn animated(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Sets the maximum value (default `100.0`).
    pub fn max(mut self, max: f32) -> Self {
        self.max = if max.is_finite() && max > f32::EPSILON {
            max
        } else {
            100.0
        };
        self
    }

    /// Sets bar thickness (`Xs`..`Xl`).
    pub fn size(mut self, size: ComponentSize) -> Self {
        self.size = size;
        self
    }

    /// Sets the semantic color tone (`Primary`, `Success`, `Warning`, `Destructive`, `Info`).
    pub fn tone(mut self, tone: ProgressTone) -> Self {
        self.tone = tone;
        self
    }

    /// Shorthand for [`ProgressTone::Success`].
    pub fn success(self) -> Self {
        self.tone(ProgressTone::Success)
    }

    /// Shorthand for [`ProgressTone::Warning`].
    pub fn warning(self) -> Self {
        self.tone(ProgressTone::Warning)
    }

    /// Shorthand for [`ProgressTone::Destructive`].
    pub fn destructive(self) -> Self {
        self.tone(ProgressTone::Destructive)
    }

    /// Shorthand for [`ProgressTone::Info`].
    pub fn info(self) -> Self {
        self.tone(ProgressTone::Info)
    }

    /// Overrides the fill bar color directly.
    pub fn color(mut self, color: impl Into<Hsla>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// Sets a left-aligned label above the progress track.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Sets a subtle caption below the progress track (e.g. throughput / ETA).
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Sets a right-aligned formatted readout above the track (e.g. `"12,450 / 20,000,000"`).
    pub fn value_text(mut self, text: impl Into<SharedString>) -> Self {
        self.value_text = Some(text.into());
        self
    }

    /// Shows the tabular percentage readout above the right side of the track.
    pub fn show_percentage(mut self, show: bool) -> Self {
        self.show_percentage = show;
        self
    }

    /// Sets decimal places for percentage formatting (`0`, `1`, or `2`; default `0`).
    pub fn precision(mut self, decimals: usize) -> Self {
        self.precision = decimals.min(2);
        self
    }

    /// Renders a centered percentage label inside the track (best paired with `Lg` or `Xl`).
    pub fn label_inside(mut self, inside: bool) -> Self {
        self.label_inside = inside;
        self
    }

    /// Switches to a GPU-animated sliding indeterminate capsule for unknown-duration tasks.
    pub fn indeterminate(mut self, indeterminate: bool) -> Self {
        self.indeterminate = indeterminate;
        self
    }

    /// Enables a zero-relayout GPU traveling light shimmer across the active fill while running.
    pub fn shimmer(mut self, shimmer: bool) -> Self {
        self.shimmer = shimmer;
        self
    }

    /// Alias for [`ProgressBar::shimmer`] to convey active in-progress motion.
    pub fn active(self, active: bool) -> Self {
        self.shimmer(active)
    }

    /// Overlays `count` equal notched step cells across the progress track (`count >= 2`).
    pub fn steps(mut self, count: usize) -> Self {
        self.steps = (count >= 2).then_some(count.min(24));
        self
    }

    /// Switches the bar into multi-segment stacked mode (e.g. Done / Skipped / Failed).
    pub fn segments(mut self, segments: impl IntoIterator<Item = ProgressSegment>) -> Self {
        self.segments = segments.into_iter().collect();
        self
    }

    /// Displays a compact color-dot legend beneath stacked [`ProgressBar::segments`].
    pub fn show_legend(mut self, show: bool) -> Self {
        self.show_legend = show;
        self
    }
}

impl Styled for ProgressBar {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for ProgressBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let is_dark = theme.mode == ThemeMode::Dark;
        let reduce_motion = cx.reduce_motion();
        let max_val = self.max.max(f32::EPSILON);

        let sanitized_value = if self.value.is_finite() {
            self.value.max(0.0)
        } else {
            0.0
        };
        let has_segments = !self.segments.is_empty();
        let segment_sum: f32 = self
            .segments
            .iter()
            .map(|s| if s.value.is_finite() { s.value.max(0.0) } else { 0.0 })
            .sum();
        let ratio = if self.indeterminate {
            0.0
        } else if has_segments {
            (segment_sum / max_val).clamp(0.0, 1.0)
        } else {
            (sanitized_value / max_val).clamp(0.0, 1.0)
        };

        let height = match self.size {
            ComponentSize::Xs => px(5.),
            ComponentSize::Sm => px(7.),
            ComponentSize::Md => px(10.),
            ComponentSize::Lg => px(16.),
            ComponentSize::Xl => px(22.),
        };
        let fill_color = self.color.unwrap_or_else(|| self.tone.color(&theme));
        let pct_str = format_percentage(ratio, self.precision);
        let steps = self.steps;
        let shimmer = self.shimmer;
        let indeterminate = self.indeterminate;
        let notch_color = theme.background.opacity(if is_dark { 0.85 } else { 0.9 });
        let sheen_top = Hsla::white().opacity(if is_dark { 0.18 } else { 0.28 });
        let sheen_bottom = Hsla::white().opacity(0.0);

        // Resolve optional spring transition state for determinate/stacked bars.
        let anim_transition: Option<(f32, Option<Instant>)> = if !indeterminate {
            self.id.map(|anim_id| {
                let state_entity =
                    window.use_keyed_state((anim_id, "gpu-progress-anim"), cx, |_, _| {
                        Rc::new(RefCell::new(ProgressAnimState {
                            last_ratio: ratio,
                            from_ratio: ratio,
                            started_at: None,
                        }))
                    });
                let state_rc = state_entity.read(cx).clone();
                let now = cx.background_executor().now();
                let max_dur = Duration::from_millis(PROGRESS_ANIM_MAX_MS);
                let curve = QuadAnimationCurve::from(SPRING_SMOOTH);

                let mut st = state_rc.borrow_mut();
                if (st.last_ratio - ratio).abs() > 0.0005 {
                    let current = if let Some(started) = st.started_at {
                        let elapsed = now.saturating_duration_since(started).as_secs_f32();
                        let (pos, _) = curve.evaluate(elapsed, max_dur.as_secs_f32());
                        (st.from_ratio + (st.last_ratio - st.from_ratio) * pos).clamp(0.0, 1.0)
                    } else {
                        st.last_ratio
                    };
                    st.from_ratio = current;
                    st.last_ratio = ratio;
                    st.started_at = (!reduce_motion).then_some(now);
                }
                let active = st.started_at.filter(|started| {
                    !reduce_motion
                        && now.saturating_duration_since(*started) < max_dur
                        && (st.from_ratio - ratio).abs() > 0.0005
                });
                (st.from_ratio, active)
            })
        } else {
            None
        };

        // Precompute segment (ratio_span, color) pairs for the GPU paint closure.
        let resolved_segments: SmallVec<[(f32, Hsla); 6]> = if has_segments && segment_sum > 0.0 {
            let scale = if segment_sum > max_val {
                max_val / segment_sum
            } else {
                1.0
            };
            self.segments
                .iter()
                .filter_map(|s| {
                    let v = if s.value.is_finite() { s.value.max(0.0) } else { 0.0 };
                    let frac = (v * scale / max_val).clamp(0.0, 1.0);
                    (frac > 0.0).then_some((frac, s.resolved_color(&theme)))
                })
                .collect()
        } else {
            SmallVec::new()
        };

        let legend_items: SmallVec<[(Hsla, SharedString, f32); 6]> = if self.show_legend && has_segments {
            self.segments
                .iter()
                .filter_map(|s| {
                    let label = s.label.clone()?;
                    let v = if s.value.is_finite() { s.value.max(0.0) } else { 0.0 };
                    Some((s.resolved_color(&theme), label, (v / max_val).clamp(0.0, 1.0)))
                })
                .collect()
        } else {
            SmallVec::new()
        };

        let max_dur = Duration::from_millis(PROGRESS_ANIM_MAX_MS);
        let curve = QuadAnimationCurve::from(SPRING_SMOOTH);
        let show_inside_label = self.label_inside
            && !self.indeterminate
            && matches!(self.size, ComponentSize::Lg | ComponentSize::Xl);
        let inside_font_size = if self.size == ComponentSize::Xl {
            px(11.5)
        } else {
            px(10.5)
        };
        let unfilled_text_color = theme.foreground;
        let filled_text_color = theme.primary_foreground;
        let inside_pct: SharedString = pct_str.clone().into();

        let track_canvas = canvas(
            |_, _, _| {},
            move |track_bounds, _, window, cx| {
                let full_w = track_bounds.size.width;
                let h = track_bounds.size.height;
                if full_w <= px(0.) || h <= px(0.) {
                    return;
                }
                let radius = h * 0.5;

                // Device-pixel-snapped step notches so every divider has the exact same
                // physical pixel width at every DPI scale (1.0x, 1.25x, 1.5x, 2.0x, etc.).
                let paint_notches = |window: &mut Window| {
                    if let Some(n) = steps {
                        let dpr = window.scale_factor();
                        let notch_dp = (1.5 * dpr).round().max(1.0);
                        let notch_w = px(notch_dp / dpr);
                        let step_w = full_w.0 / n as f32;
                        for i in 1..n {
                            let center_dp = (track_bounds.origin.x.0 + step_w * i as f32) * dpr;
                            let left_dp = (center_dp - notch_dp * 0.5).round();
                            let x = px(left_dp / dpr);
                            window.paint_quad(quad(
                                Bounds {
                                    origin: point(x, track_bounds.origin.y),
                                    size: Size::new(notch_w, h),
                                },
                                Corners::default(),
                                notch_color,
                                Edges::default(),
                                transparent_black(),
                                BorderStyle::Solid,
                            ));
                        }
                    }
                };

                let paint_inside_text = |color: Hsla, window: &mut Window, cx: &mut App| {
                    if !show_inside_label || inside_pct.is_empty() {
                        return;
                    }
                    let mut font = window.text_style().font();
                    font.weight = FontWeight::SEMIBOLD;
                    font.features = tabular_numerals();
                    let run = TextRun {
                        len: inside_pct.len(),
                        font,
                        color,
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    };
                    let line = window.text_system().shape_line(
                        inside_pct.clone(),
                        inside_font_size,
                        &[run],
                        None,
                    );
                    let _ = line.paint(
                        track_bounds.origin,
                        h,
                        TextAlign::Center,
                        Some(full_w),
                        window,
                        cx,
                    );
                };

                // 1. Indeterminate gliding pill (zero CPU relayout).
                if indeterminate {
                    let pill_w = px((full_w.0 * 0.34).clamp(28.0, 180.0).min(full_w.0));
                    if reduce_motion {
                        let static_bounds = Bounds {
                            origin: point(
                                track_bounds.origin.x + (full_w - pill_w) * 0.5,
                                track_bounds.origin.y,
                            ),
                            size: Size::new(pill_w, h),
                        };
                        window.paint_quad(quad(
                            static_bounds,
                            Corners::all(radius),
                            luminous_fill_gradient(fill_color, is_dark),
                            Edges::default(),
                            transparent_black(),
                            BorderStyle::Solid,
                        ));
                    } else {
                        let from_b = Bounds {
                            origin: point(track_bounds.origin.x - pill_w * 0.2, track_bounds.origin.y),
                            size: Size::new(pill_w, h),
                        };
                        let to_b = Bounds {
                            origin: point(
                                track_bounds.origin.x + full_w - pill_w * 0.8,
                                track_bounds.origin.y,
                            ),
                            size: Size::new(pill_w, h),
                        };
                        let q = quad(
                            to_b,
                            Corners::all(radius),
                            fill_color,
                            Edges::default(),
                            transparent_black(),
                            BorderStyle::Solid,
                        );
                        window.paint_animated_quad(
                            q,
                            QuadAnimationMode::SyncedWave {
                                period: Duration::from_millis(1350),
                                phase_offset: 0.0,
                                min_alpha: 0.78,
                                max_alpha: 1.0,
                            },
                            from_b,
                            fill_color,
                            transparent_black(),
                        );
                    }
                    paint_notches(window);
                    return;
                }

                // Pass 1: Track-side uniform step notches behind unfilled text.
                paint_notches(window);
                // Pass 2: Base inside label (`theme.foreground`) visible across the unfilled track.
                paint_inside_text(unfilled_text_color, window, cx);

                // Pass 3: Multi-segment stacked bar OR single determinate fill (with gradient + sheen).
                let min_sliver = h.min(full_w);
                let fill_w_for = |r: f32| -> Pixels {
                    if r <= 0.0 {
                        px(0.)
                    } else {
                        px((full_w.0 * r.clamp(0.0, 1.0)).max(min_sliver.0).min(full_w.0))
                    }
                };
                let sheen_h = (h * 0.45).max(px(1.));

                let mut active_oneshot: Option<(Bounds<Pixels>, Bounds<Pixels>, QuadAnimationMode)> =
                    None;

                let active_fill_w = if !resolved_segments.is_empty() {
                    let gap = if resolved_segments.len() > 1 { px(1.5) } else { px(0.) };
                    let mut cursor_x = track_bounds.origin.x;
                    let total_segs = resolved_segments.len();
                    for (idx, &(frac, seg_color)) in resolved_segments.iter().enumerate() {
                        let raw_w = px(full_w.0 * frac);
                        let is_first = idx == 0;
                        let is_last = idx + 1 == total_segs;
                        let seg_w = if is_last {
                            (track_bounds.origin.x + fill_w_for(ratio) - cursor_x).max(px(2.))
                        } else {
                            (raw_w - gap).max(px(2.))
                        };
                        let remaining = (track_bounds.origin.x + full_w - cursor_x).max(px(0.));
                        let seg_w = seg_w.min(remaining);
                        if seg_w <= px(0.) {
                            break;
                        }
                        let seg_bounds = Bounds {
                            origin: point(cursor_x, track_bounds.origin.y),
                            size: Size::new(seg_w, h),
                        };
                        let corners = Corners {
                            top_left: if is_first { radius } else { px(1.5) },
                            bottom_left: if is_first { radius } else { px(1.5) },
                            top_right: if is_last { radius } else { px(1.5) },
                            bottom_right: if is_last { radius } else { px(1.5) },
                        };
                        window.paint_quad(quad(
                            seg_bounds,
                            corners,
                            luminous_fill_gradient(seg_color, is_dark),
                            Edges::default(),
                            transparent_black(),
                            BorderStyle::Solid,
                        ));
                        // Top specular sheen
                        let sheen_bounds = Bounds {
                            origin: seg_bounds.origin,
                            size: Size::new(seg_w, sheen_h),
                        };
                        window.paint_quad(quad(
                            sheen_bounds,
                            corners,
                            linear_gradient(
                                180.0,
                                linear_color_stop(sheen_top, 0.0),
                                linear_color_stop(sheen_bottom, 1.0),
                            ),
                            Edges::default(),
                            transparent_black(),
                            BorderStyle::Solid,
                        ));
                        cursor_x += seg_w + gap;
                    }
                    (cursor_x - track_bounds.origin.x).min(full_w)
                } else {
                    let to_w = fill_w_for(ratio);
                    let to_bounds = Bounds {
                        origin: track_bounds.origin,
                        size: Size::new(to_w, h),
                    };
                    if let Some((from_ratio, Some(started_at))) = anim_transition {
                        let from_w = fill_w_for(from_ratio);
                        let from_bounds = Bounds {
                            origin: track_bounds.origin,
                            size: Size::new(from_w, h),
                        };
                        let oneshot_mode = QuadAnimationMode::Oneshot {
                            started_at,
                            duration: max_dur,
                            curve,
                        };
                        // Luminous gradient fill animated in place (zero view re-renders).
                        let anim_fill = quad(
                            to_bounds,
                            Corners::all(radius),
                            luminous_fill_gradient(fill_color, is_dark),
                            Edges::default(),
                            transparent_black(),
                            BorderStyle::Solid,
                        );
                        window.paint_animated_quad(
                            anim_fill,
                            oneshot_mode,
                            from_bounds,
                            fill_color,
                            transparent_black(),
                        );
                        // Matching top specular sheen animated in lockstep.
                        let from_sheen = Bounds {
                            origin: track_bounds.origin,
                            size: Size::new(from_w, sheen_h),
                        };
                        let to_sheen = Bounds {
                            origin: track_bounds.origin,
                            size: Size::new(to_w, sheen_h),
                        };
                        let anim_sheen = quad(
                            to_sheen,
                            Corners::all(radius),
                            linear_gradient(
                                180.0,
                                linear_color_stop(sheen_top, 0.0),
                                linear_color_stop(sheen_bottom, 1.0),
                            ),
                            Edges::default(),
                            transparent_black(),
                            BorderStyle::Solid,
                        );
                        window.paint_animated_quad(
                            anim_sheen,
                            oneshot_mode,
                            from_sheen,
                            transparent_black(),
                            transparent_black(),
                        );
                        active_oneshot = Some((from_bounds, to_bounds, oneshot_mode));
                    } else if to_w > px(0.) {
                        window.paint_quad(quad(
                            to_bounds,
                            Corners::all(radius),
                            luminous_fill_gradient(fill_color, is_dark),
                            Edges::default(),
                            transparent_black(),
                            BorderStyle::Solid,
                        ));
                        // Top specular sheen for tactile depth
                        let sheen_bounds = Bounds {
                            origin: to_bounds.origin,
                            size: Size::new(to_w, sheen_h),
                        };
                        window.paint_quad(quad(
                            sheen_bounds,
                            Corners::all(radius),
                            linear_gradient(
                                180.0,
                                linear_color_stop(sheen_top, 0.0),
                                linear_color_stop(sheen_bottom, 1.0),
                            ),
                            Edges::default(),
                            transparent_black(),
                            BorderStyle::Solid,
                        ));
                    }
                    to_w
                };

                // Pass 4 & 5: Fill-clipped GPU shimmer, uniform fill-side notches, and inverted
                // inside label text (`theme.primary_foreground`) masked to the exact live rounded
                // fill geometry — so text color wipes cleanly across every character in lockstep
                // with the animating fill bar (and stays crisp even when static at 50%).
                let paint_fill_overlays = |window: &mut Window, cx: &mut App| {
                    if shimmer
                        && !reduce_motion
                        && ratio > 0.0
                        && ratio < 1.0
                        && active_fill_w > px(16.)
                    {
                        let outer_w = px((active_fill_w.0 * 0.42).clamp(36.0, 150.0));
                        let inner_w = px(outer_w.0 * 0.46);
                        let inner_pad = px((outer_w.0 - inner_w.0) * 0.5);
                        let beam_color = Hsla::white();
                        let outer_alpha = if is_dark { 0.07 } else { 0.11 };
                        let inner_alpha = if is_dark { 0.09 } else { 0.13 };
                        let from_outer = Bounds {
                            origin: point(track_bounds.origin.x - outer_w, track_bounds.origin.y),
                            size: Size::new(outer_w, h),
                        };
                        let to_outer = Bounds {
                            origin: point(
                                track_bounds.origin.x + active_fill_w,
                                track_bounds.origin.y,
                            ),
                            size: Size::new(outer_w, h),
                        };
                        window.paint_animated_quad(
                            quad(
                                to_outer,
                                Corners::all(radius),
                                beam_color,
                                Edges::default(),
                                transparent_black(),
                                BorderStyle::Solid,
                            ),
                            QuadAnimationMode::SyncedWave {
                                period: Duration::from_millis(1800),
                                phase_offset: 0.0,
                                min_alpha: 0.0,
                                max_alpha: outer_alpha,
                            },
                            from_outer,
                            beam_color,
                            transparent_black(),
                        );
                        let from_inner = Bounds {
                            origin: point(
                                track_bounds.origin.x - outer_w + inner_pad,
                                track_bounds.origin.y,
                            ),
                            size: Size::new(inner_w, h),
                        };
                        let to_inner = Bounds {
                            origin: point(
                                track_bounds.origin.x + active_fill_w + inner_pad,
                                track_bounds.origin.y,
                            ),
                            size: Size::new(inner_w, h),
                        };
                        window.paint_animated_quad(
                            quad(
                                to_inner,
                                Corners::all(radius),
                                beam_color,
                                Edges::default(),
                                transparent_black(),
                                BorderStyle::Solid,
                            ),
                            QuadAnimationMode::SyncedWave {
                                period: Duration::from_millis(1800),
                                phase_offset: 0.0,
                                min_alpha: 0.0,
                                max_alpha: inner_alpha,
                            },
                            from_inner,
                            beam_color,
                            transparent_black(),
                        );
                    }

                    paint_notches(window);
                    paint_inside_text(filled_text_color, window, cx);
                };

                if let Some((from_bounds, to_bounds, oneshot_mode)) = active_oneshot {
                    let from_mask = ContentMask::rounded(from_bounds, Corners::all(radius));
                    let to_mask = ContentMask::rounded(to_bounds, Corners::all(radius));
                    window.with_animated_content_mask(from_mask, to_mask, oneshot_mode, |window| {
                        paint_fill_overlays(window, cx);
                    });
                } else if active_fill_w > px(0.) {
                    let fill_mask = ContentMask::rounded(
                        Bounds {
                            origin: track_bounds.origin,
                            size: Size::new(active_fill_w, h),
                        },
                        Corners::all(radius),
                    );
                    window.with_content_mask(Some(fill_mask), |window| {
                        paint_fill_overlays(window, cx);
                    });
                }
            },
        )
        .size_full();

        let show_header = self.label.is_some()
            || self.value_text.is_some()
            || (self.show_percentage && !self.label_inside);

        let mut root = div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .w_full()
            .when(show_header, |el| {
                el.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .text_size(px(13.))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .children(self.label),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.))
                                .flex_shrink_0()
                                .font_features(tabular_numerals())
                                .when_some(self.value_text, |row, vt| {
                                    row.child(
                                        div()
                                            .text_size(px(12.))
                                            .text_color(theme.muted_foreground)
                                            .child(vt),
                                    )
                                })
                                .when(self.show_percentage && !self.label_inside && !self.indeterminate, |row| {
                                    row.child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.foreground)
                                            .child(pct_str.clone()),
                                    )
                                }),
                        ),
                )
            })
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(height)
                    .rounded_full()
                    .bg(theme.surface_muted)
                    .border_1()
                    .border_color(theme.border.opacity(if is_dark { 0.85 } else { 0.75 }))
                    .overflow_hidden()
                    .child(track_canvas),
            )
            .when_some(self.description, |el, desc| {
                el.child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme.muted_foreground)
                        .font_features(tabular_numerals())
                        .child(desc),
                )
            })
            .when(!legend_items.is_empty(), |el| {
                el.child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(12.))
                        .pt(px(2.))
                        .children(legend_items.into_iter().map(|(col, lbl, frac)| {
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(5.))
                                .text_size(px(11.5))
                                .child(div().w(px(8.)).h(px(8.)).rounded_full().bg(col))
                                .child(div().text_color(theme.foreground).child(lbl))
                                .child(
                                    div()
                                        .font_features(tabular_numerals())
                                        .text_color(theme.muted_foreground)
                                        .child(format_percentage(frac, self.precision)),
                                )
                        })),
                )
            });

        crate::Refineable::refine(root.style(), &self.style);
        root
    }
}

/// Visual animation style for [`Spinner`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SpinnerVariant {
    /// Clean rotating ring arc (`LucideIcon::LoaderCircle`, default).
    #[default]
    Ring,
    /// Classic 8-spoke radial spinner (`LucideIcon::Loader`).
    Loader,
    /// Three staggered zero-relayout GPU bouncing/pulsing dots.
    Dots,
    /// Four rhythmic zero-relayout GPU equalizer bars.
    Bars,
    /// Smooth concentric zero-relayout GPU breathing pulse beacon.
    Pulse,
}

/// GPU-animated spinning/pulsing loading indicator with multiple visual [`SpinnerVariant`] styles.
///
/// - `Ring` and `Loader` use GPU-transformed SVG rotation.
/// - `Dots`, `Bars`, and `Pulse` use zero-relayout scene-level [`QuadAnimationMode::SyncedWave`]
///   animations so loading states stay silky smooth without triggering Taffy layout.
/// - Automatically respects [`App::reduce_motion`].
#[derive(IntoElement)]
pub struct Spinner {
    variant: SpinnerVariant,
    size: IconSize,
    color: Option<Hsla>,
    label: Option<SharedString>,
    description: Option<SharedString>,
    vertical: bool,
    speed: Option<Duration>,
    style: StyleRefinement,
}

/// Convenience constructor for [`Spinner::new`].
pub fn spinner() -> Spinner {
    Spinner::new()
}

impl Default for Spinner {
    fn default() -> Self {
        Self::new()
    }
}

impl Spinner {
    /// Creates a medium spinning indicator (`SpinnerVariant::Ring`).
    pub fn new() -> Self {
        Self {
            variant: SpinnerVariant::Ring,
            size: IconSize::Md,
            color: None,
            label: None,
            description: None,
            vertical: false,
            speed: None,
            style: StyleRefinement::default(),
        }
    }

    /// Selects the visual animation style (`Ring`, `Loader`, `Dots`, `Bars`, `Pulse`).
    pub fn variant(mut self, variant: SpinnerVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Sets spinner size.
    pub fn size(mut self, size: impl Into<IconSize>) -> Self {
        self.size = size.into();
        self
    }

    /// Sets spinner tint color (defaults to `theme.primary`).
    pub fn color(mut self, color: impl Into<Hsla>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// Adds a status label next to (or below, when [`Spinner::vertical`]) the spinner.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Adds a secondary muted description line under the label.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Stacks the indicator vertically above its label/description (centered).
    pub fn vertical(mut self) -> Self {
        self.vertical = true;
        self
    }

    /// Overrides the animation cycle period (e.g. `Duration::from_millis(650)` for faster spin).
    pub fn speed(mut self, period: Duration) -> Self {
        self.speed = Some(period);
        self
    }
}

impl Styled for Spinner {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Spinner {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let color = self.color.unwrap_or(theme.primary);
        let reduce_motion = cx.reduce_motion();
        let size_px = self.size.pixels().0.max(10.0);

        let indicator: AnyElement = match self.variant {
            SpinnerVariant::Ring | SpinnerVariant::Loader => {
                let icon_kind = if self.variant == SpinnerVariant::Ring {
                    LucideIcon::LoaderCircle
                } else {
                    LucideIcon::Loader
                };
                let mut ic = Icon::new(icon_kind).size(self.size).color(color);
                if !reduce_motion {
                    ic = match self.speed {
                        Some(period) => ic.spin_duration(period),
                        None => ic.spin(),
                    };
                }
                ic.into_any_element()
            }
            SpinnerVariant::Dots => {
                let dot_d = (size_px * 0.28).clamp(4.0, 12.0);
                let gap = (dot_d * 0.65).max(3.0);
                let total_w = dot_d * 3.0 + gap * 2.0;
                let total_h = (dot_d * 2.2).max(size_px * 0.85);
                let period = self.speed.unwrap_or(Duration::from_millis(950));
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let base_y = bounds.origin.y.0 + (bounds.size.height.0 - dot_d) * 0.5;
                        let lift = (bounds.size.height.0 - dot_d) * 0.42;
                        for i in 0..3 {
                            let x = bounds.origin.x.0 + (i as f32) * (dot_d + gap);
                            let low_bounds = Bounds {
                                origin: Point::new(px(x), px(base_y + lift * 0.35)),
                                size: Size::new(px(dot_d), px(dot_d)),
                            };
                            let high_bounds = Bounds {
                                origin: Point::new(px(x), px(base_y - lift * 0.65)),
                                size: Size::new(px(dot_d), px(dot_d)),
                            };
                            let dot_quad = quad(
                                high_bounds,
                                Corners::all(px(dot_d * 0.5)),
                                color,
                                Edges::default(),
                                transparent_black(),
                                BorderStyle::Solid,
                            );
                            if reduce_motion {
                                window.paint_quad(quad(
                                    Bounds {
                                        origin: Point::new(px(x), px(base_y)),
                                        size: Size::new(px(dot_d), px(dot_d)),
                                    },
                                    Corners::all(px(dot_d * 0.5)),
                                    color.opacity(0.6 + 0.15 * i as f32),
                                    Edges::default(),
                                    transparent_black(),
                                    BorderStyle::Solid,
                                ));
                            } else {
                                window.paint_animated_quad(
                                    dot_quad,
                                    QuadAnimationMode::SyncedWave {
                                        period,
                                        phase_offset: i as f32 * 0.18,
                                        min_alpha: 0.32,
                                        max_alpha: 1.0,
                                    },
                                    low_bounds,
                                    color,
                                    transparent_black(),
                                );
                            }
                        }
                    },
                )
                .flex_shrink_0()
                .w(px(total_w))
                .h(px(total_h))
                .into_any_element()
            }
            SpinnerVariant::Bars => {
                let bar_w = (size_px * 0.16).clamp(2.5, 6.0);
                let gap = (bar_w * 0.85).max(2.5);
                let total_w = bar_w * 4.0 + gap * 3.0;
                let total_h = size_px;
                let period = self.speed.unwrap_or(Duration::from_millis(900));
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let full_h = bounds.size.height.0;
                        let min_h = (full_h * 0.28).max(3.0);
                        let radius = px(bar_w * 0.5);
                        for i in 0..4 {
                            let x = bounds.origin.x.0 + (i as f32) * (bar_w + gap);
                            let from_bounds = Bounds {
                                origin: Point::new(
                                    px(x),
                                    px(bounds.origin.y.0 + (full_h - min_h) * 0.5),
                                ),
                                size: Size::new(px(bar_w), px(min_h)),
                            };
                            let to_bounds = Bounds {
                                origin: Point::new(px(x), bounds.origin.y),
                                size: Size::new(px(bar_w), px(full_h)),
                            };
                            if reduce_motion {
                                let h = full_h * (0.45 + 0.15 * ((i % 2) as f32));
                                window.paint_quad(quad(
                                    Bounds {
                                        origin: Point::new(
                                            px(x),
                                            px(bounds.origin.y.0 + (full_h - h) * 0.5),
                                        ),
                                        size: Size::new(px(bar_w), px(h)),
                                    },
                                    Corners::all(radius),
                                    color,
                                    Edges::default(),
                                    transparent_black(),
                                    BorderStyle::Solid,
                                ));
                            } else {
                                window.paint_animated_quad(
                                    quad(
                                        to_bounds,
                                        Corners::all(radius),
                                        color,
                                        Edges::default(),
                                        transparent_black(),
                                        BorderStyle::Solid,
                                    ),
                                    QuadAnimationMode::SyncedWave {
                                        period,
                                        phase_offset: i as f32 * 0.16,
                                        min_alpha: 0.35,
                                        max_alpha: 1.0,
                                    },
                                    from_bounds,
                                    color,
                                    transparent_black(),
                                );
                            }
                        }
                    },
                )
                .flex_shrink_0()
                .w(px(total_w))
                .h(px(total_h))
                .into_any_element()
            }
            SpinnerVariant::Pulse => {
                let period = self.speed.unwrap_or(Duration::from_millis(1300));
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let d = bounds.size.width.0.min(bounds.size.height.0);
                        let cx_pos = bounds.origin.x.0 + bounds.size.width.0 * 0.5;
                        let cy_pos = bounds.origin.y.0 + bounds.size.height.0 * 0.5;
                        let core_d = d * 0.36;
                        let core_bounds = Bounds {
                            origin: Point::new(px(cx_pos - core_d * 0.5), px(cy_pos - core_d * 0.5)),
                            size: Size::new(px(core_d), px(core_d)),
                        };
                        let ring_min = d * 0.38;
                        let ring_from = Bounds {
                            origin: Point::new(
                                px(cx_pos - ring_min * 0.5),
                                px(cy_pos - ring_min * 0.5),
                            ),
                            size: Size::new(px(ring_min), px(ring_min)),
                        };
                        let ring_to = Bounds {
                            origin: Point::new(px(cx_pos - d * 0.5), px(cy_pos - d * 0.5)),
                            size: Size::new(px(d), px(d)),
                        };
                        if !reduce_motion {
                            window.paint_animated_quad(
                                quad(
                                    ring_to,
                                    Corners::all(px(d * 0.5)),
                                    color.opacity(0.28),
                                    Edges::all(px(1.5)),
                                    color.opacity(0.55),
                                    BorderStyle::Solid,
                                ),
                                QuadAnimationMode::SyncedWave {
                                    period,
                                    phase_offset: 0.0,
                                    min_alpha: 0.95,
                                    max_alpha: 0.12,
                                },
                                ring_from,
                                color.opacity(0.32),
                                color.opacity(0.65),
                            );
                        } else {
                            window.paint_quad(quad(
                                ring_to,
                                Corners::all(px(d * 0.5)),
                                color.opacity(0.18),
                                Edges::all(px(1.5)),
                                color.opacity(0.45),
                                BorderStyle::Solid,
                            ));
                        }
                        window.paint_quad(quad(
                            core_bounds,
                            Corners::all(px(core_d * 0.5)),
                            color,
                            Edges::default(),
                            transparent_black(),
                            BorderStyle::Solid,
                        ));
                    },
                )
                .flex_shrink_0()
                .w(px(size_px))
                .h(px(size_px))
                .into_any_element()
            }
        };

        let has_text = self.label.is_some() || self.description.is_some();
        let text_block = has_text.then(|| {
            div()
                .flex()
                .flex_col()
                .when(self.vertical, |el| el.items_center())
                .gap(px(2.))
                .when_some(self.label, |el, label| {
                    el.child(
                        div()
                            .text_size(px(13.5))
                            .font_weight(if self.description.is_some() || self.vertical {
                                FontWeight::MEDIUM
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if self.description.is_some() {
                                theme.foreground
                            } else {
                                theme.muted_foreground
                            })
                            .when(self.vertical, |el| el.text_center())
                            .child(label),
                    )
                })
                .when_some(self.description, |el, desc| {
                    el.child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme.muted_foreground)
                            .when(self.vertical, |el| el.text_center())
                            .child(desc),
                    )
                })
        });

        let mut el = div()
            .flex()
            .when(self.vertical, |el| {
                el.flex_col().items_center().justify_center().gap(px(10.))
            })
            .when(!self.vertical, |el| el.flex_row().items_center().gap(px(8.)))
            .child(indicator)
            .children(text_block);

        crate::Refineable::refine(el.style(), &self.style);
        el
    }
}

/// Circular progress ring / gauge built on GPUI vector paths ([`PathBuilder`]).
///
/// Supports determinate percentages with optional center readout, custom label,
/// configurable diameter & stroke thickness, and optional smooth spring animation via
/// [`ProgressRing::animated`].
#[derive(IntoElement)]
pub struct ProgressRing {
    id: Option<ElementId>,
    value: f32,
    max: f32,
    diameter: Pixels,
    thickness: Pixels,
    color: Option<Hsla>,
    track_color: Option<Hsla>,
    show_percentage: bool,
    center_label: Option<SharedString>,
    style: StyleRefinement,
}

/// Convenience constructor for [`ProgressRing::new`].
pub fn progress_ring(value: f32) -> ProgressRing {
    ProgressRing::new(value)
}

impl ProgressRing {
    /// Creates a determinate circular progress ring where `value` is in `0.0..=100.0` by default.
    pub fn new(value: f32) -> Self {
        Self {
            id: None,
            value,
            max: 100.0,
            diameter: px(56.),
            thickness: px(5.),
            color: None,
            track_color: None,
            show_percentage: true,
            center_label: None,
            style: StyleRefinement::default(),
        }
    }

    /// Enables smooth spring interpolation between value changes keyed by `id`.
    pub fn animated(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Sets the maximum value (default `100.0`).
    pub fn max(mut self, max: f32) -> Self {
        self.max = max.max(f32::EPSILON);
        self
    }

    /// Sets ring diameter & proportional stroke thickness using [`ComponentSize`].
    pub fn size(mut self, size: ComponentSize) -> Self {
        let (d, t) = match size {
            ComponentSize::Xs => (px(28.), px(3.)),
            ComponentSize::Sm => (px(40.), px(4.)),
            ComponentSize::Md => (px(56.), px(5.)),
            ComponentSize::Lg => (px(76.), px(6.5)),
            ComponentSize::Xl => (px(96.), px(8.)),
        };
        self.diameter = d;
        self.thickness = t;
        self
    }

    /// Sets an explicit outer diameter in logical pixels.
    pub fn diameter(mut self, diameter: Pixels) -> Self {
        self.diameter = diameter;
        self
    }

    /// Sets the stroke thickness in logical pixels.
    pub fn thickness(mut self, thickness: Pixels) -> Self {
        self.thickness = thickness;
        self
    }

    /// Overrides the progress arc stroke color (defaults to `theme.primary`).
    pub fn color(mut self, color: impl Into<Hsla>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// Overrides the background ring track color (defaults to `theme.surface_muted`).
    pub fn track_color(mut self, color: impl Into<Hsla>) -> Self {
        self.track_color = Some(color.into());
        self
    }

    /// Shows or hides the centered percentage text (default `true`).
    pub fn show_percentage(mut self, show: bool) -> Self {
        self.show_percentage = show;
        self
    }

    /// Sets a custom centered label (overrides the numeric percentage when set).
    pub fn center_label(mut self, label: impl Into<SharedString>) -> Self {
        self.center_label = Some(label.into());
        self
    }
}

impl Styled for ProgressRing {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

fn paint_ring_arc(
    window: &mut Window,
    center: Point<Pixels>,
    radius: f32,
    thickness: f32,
    start_angle: f32,
    sweep_angle: f32,
    color: Hsla,
) {
    if radius <= 1.0 || sweep_angle.abs() < 0.002 {
        return;
    }
    let segments = ((sweep_angle.abs() / std::f32::consts::TAU) * 64.0)
        .ceil()
        .clamp(4.0, 72.0) as usize;
    let mut pb = PathBuilder::stroke(px(thickness));
    for i in 0..=segments {
        let frac = i as f32 / segments as f32;
        let angle = start_angle + sweep_angle * frac;
        let x = center.x.0 + radius * angle.cos();
        let y = center.y.0 + radius * angle.sin();
        if i == 0 {
            pb.move_to(point(px(x), px(y)));
        } else {
            pb.line_to(point(px(x), px(y)));
        }
    }
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }

    // Rounded circular end-caps when arc is partial (< full loop)
    if sweep_angle.abs() < std::f32::consts::TAU - 0.02 {
        let cap_r = thickness * 0.5;
        for &angle in &[start_angle, start_angle + sweep_angle] {
            let cx = center.x.0 + radius * angle.cos();
            let cy = center.y.0 + radius * angle.sin();
            window.paint_quad(quad(
                Bounds {
                    origin: point(px(cx - cap_r), px(cy - cap_r)),
                    size: Size::new(px(thickness), px(thickness)),
                },
                Corners::all(px(cap_r)),
                color,
                Edges::default(),
                transparent_black(),
                BorderStyle::Solid,
            ));
        }
    }
}

impl RenderOnce for ProgressRing {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let target_ratio = (self.value / self.max).clamp(0.0, 1.0);
        let reduce_motion = cx.reduce_motion();

        let display_ratio = if let Some(anim_id) = self.id {
            let state_entity = window.use_keyed_state(
                (anim_id, "progress-ring-anim"),
                cx,
                |_, _| {
                    Rc::new(RefCell::new(ProgressAnimState {
                        last_ratio: target_ratio,
                        from_ratio: target_ratio,
                        started_at: None,
                    }))
                },
            );
            let state_rc = state_entity.read(cx).clone();
            let now = cx.background_executor().now();
            let max_dur = Duration::from_millis(PROGRESS_ANIM_MAX_MS);
            let curve = QuadAnimationCurve::from(SPRING_SMOOTH);
            let mut st = state_rc.borrow_mut();
            if (st.last_ratio - target_ratio).abs() > 0.0005 {
                let current = if let Some(started) = st.started_at {
                    let elapsed = now.saturating_duration_since(started).as_secs_f32();
                    let (pos, _) = curve.evaluate(elapsed, max_dur.as_secs_f32());
                    (st.from_ratio + (st.last_ratio - st.from_ratio) * pos).clamp(0.0, 1.0)
                } else {
                    st.last_ratio
                };
                st.from_ratio = current;
                st.last_ratio = target_ratio;
                st.started_at = (!reduce_motion).then_some(now);
            }
            if let Some(started) = st.started_at
                && !reduce_motion
            {
                let elapsed = now.saturating_duration_since(started).as_secs_f32();
                let (pos, settled) = curve.evaluate(elapsed, max_dur.as_secs_f32());
                if settled || elapsed >= max_dur.as_secs_f32() {
                    st.started_at = None;
                    st.from_ratio = target_ratio;
                    target_ratio
                } else {
                    window.request_animation_frame();
                    (st.from_ratio + (target_ratio - st.from_ratio) * pos).clamp(0.0, 1.0)
                }
            } else {
                target_ratio
            }
        } else {
            target_ratio
        };

        let fill_color = self.color.unwrap_or(theme.primary);
        let track_color = self.track_color.unwrap_or(theme.surface_muted);
        let thickness = self.thickness.0.max(2.0);
        let pct_int = (display_ratio * 100.0).round() as u32;
        let center_text: Option<SharedString> = self
            .center_label
            .or_else(|| self.show_percentage.then(|| format!("{pct_int}%").into()));
        let font_px = (self.diameter.0 * 0.22).clamp(10.0, 22.0);

        let mut root = div()
            .relative()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .w(self.diameter)
            .h(self.diameter)
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let cx_pos = bounds.origin.x.0 + bounds.size.width.0 * 0.5;
                        let cy_pos = bounds.origin.y.0 + bounds.size.height.0 * 0.5;
                        let min_dim = bounds.size.width.0.min(bounds.size.height.0);
                        let radius = ((min_dim - thickness) * 0.5).max(1.0);
                        let center = point(px(cx_pos), px(cy_pos));
                        // Full background track
                        paint_ring_arc(
                            window,
                            center,
                            radius,
                            thickness,
                            -std::f32::consts::FRAC_PI_2,
                            std::f32::consts::TAU,
                            track_color,
                        );
                        // Foreground determinate arc starting at 12 o'clock
                        if display_ratio > 0.001 {
                            paint_ring_arc(
                                window,
                                center,
                                radius,
                                thickness,
                                -std::f32::consts::FRAC_PI_2,
                                std::f32::consts::TAU * display_ratio,
                                fill_color,
                            );
                        }
                    },
                )
                .absolute()
                .inset_0()
                .size_full(),
            )
            .when_some(center_text, |el, txt| {
                el.child(
                    div()
                        .text_size(px(font_px))
                        .font_weight(FontWeight::SEMIBOLD)
                        .font_features(tabular_numerals())
                        .text_color(theme.foreground)
                        .child(txt),
                )
            });

        crate::Refineable::refine(root.style(), &self.style);
        root
    }
}

/// Placeholder shimmer-style loading block (rectangle, circle, or text line).
///
/// By default, animates smoothly at display refresh rate using a zero-relayout GPU scene
/// [`QuadAnimationMode::SyncedPulse`] (skipping view `render()` and Taffy layout on every frame)
/// and automatically respects [`App::reduce_motion`].
#[derive(IntoElement)]
pub struct Skeleton {
    rounded_full: bool,
    shimmer: bool,
    style: StyleRefinement,
}

/// Creates a rectangular [`Skeleton`] block.
pub fn skeleton() -> Skeleton {
    Skeleton::new()
}

impl Default for Skeleton {
    fn default() -> Self {
        Self::new()
    }
}

impl Skeleton {
    /// Creates a rounded placeholder skeleton block.
    pub fn new() -> Self {
        Self {
            rounded_full: false,
            shimmer: true,
            style: StyleRefinement::default(),
        }
    }

    /// Creates a circular skeleton placeholder (e.g. for an avatar).
    pub fn circle(diameter: Pixels) -> Self {
        let mut s = Self {
            rounded_full: true,
            shimmer: true,
            style: StyleRefinement::default(),
        };
        s.style.size.width = Some(diameter.into());
        s.style.size.height = Some(diameter.into());
        s
    }

    /// Creates a single text line skeleton placeholder.
    pub fn line(height: Pixels) -> Self {
        let mut s = Self::new();
        s.style.size.width = Some(relative(1.).into());
        s.style.size.height = Some(height.into());
        s
    }

    /// Enables or disables the zero-relayout GPU loading pulse animation (default `true`).
    pub fn shimmer(mut self, enabled: bool) -> Self {
        self.shimmer = enabled;
        self
    }
}

impl Styled for Skeleton {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Skeleton {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let base_color = theme.surface_muted;
        let rounded_full = self.rounded_full;
        let default_radius = theme.radius_md;

        if self.shimmer && !cx.reduce_motion() {
            let mut el = div()
                .h(px(16.))
                .w_full()
                .when(rounded_full, |el| el.rounded_full())
                .when(!rounded_full, |el| el.rounded(default_radius))
                .overflow_hidden()
                .child(
                    canvas(
                        |_, _, _| {},
                        move |bounds, _, window, _| {
                            let radius = if rounded_full {
                                px(bounds.size.width.0.min(bounds.size.height.0) * 0.5)
                            } else {
                                default_radius
                            };
                            let fill_quad = quad(
                                bounds,
                                Corners::all(radius),
                                base_color,
                                Edges::default(),
                                transparent_black(),
                                BorderStyle::Solid,
                            );
                            window.paint_animated_quad(
                                fill_quad,
                                QuadAnimationMode::SyncedPulse {
                                    period: Duration::from_millis(1600),
                                    min_alpha: 0.42,
                                    max_alpha: 1.0,
                                },
                                bounds,
                                base_color,
                                transparent_black(),
                            );
                        },
                    )
                    .size_full(),
                );
            crate::Refineable::refine(el.style(), &self.style);
            el
        } else {
            let mut el = div()
                .h(px(16.))
                .w_full()
                .bg(base_color)
                .when(rounded_full, |el| el.rounded_full())
                .when(!rounded_full, |el| el.rounded(default_radius));
            crate::Refineable::refine(el.style(), &self.style);
            el
        }
    }
}

/// Empty State panel with dashed border, centered Lucide icon, title, description,
/// and primary call-to-action slot.
#[derive(IntoElement)]
pub struct EmptyState {
    icon: LucideIcon,
    title: SharedString,
    description: Option<SharedString>,
    dashed: bool,
    actions: SmallVec<[AnyElement; 2]>,
    style: StyleRefinement,
}

/// Convenience constructor for [`EmptyState::new`].
pub fn empty_state(icon: LucideIcon, title: impl Into<SharedString>) -> EmptyState {
    EmptyState::new(icon, title)
}

impl EmptyState {
    /// Creates a new [`EmptyState`].
    pub fn new(icon: LucideIcon, title: impl Into<SharedString>) -> Self {
        Self {
            icon,
            title: title.into(),
            description: None,
            dashed: true,
            actions: SmallVec::new(),
            style: StyleRefinement::default(),
        }
    }

    /// Sets descriptive text below the heading.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Uses a solid border instead of dashed.
    pub fn solid_border(mut self) -> Self {
        self.dashed = false;
        self
    }

    /// Appends a call-to-action button.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }
}

impl Styled for EmptyState {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for EmptyState {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let mut el = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .w_full()
            .px(px(24.))
            .py(px(36.))
            .rounded(theme.radius_xl)
            .border_1()
            .border_color(theme.input_border)
            .when(self.dashed, |el| el.border_dashed())
            .bg(theme.surface.opacity(0.6))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(44.))
                    .h(px(44.))
                    .rounded_full()
                    .bg(theme.surface_muted)
                    .child(
                        Icon::new(self.icon)
                            .size(IconSize::Xl)
                            .color(theme.muted_foreground),
                    ),
            )
            .child(
                div()
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.foreground)
                    .text_center()
                    .child(self.title),
            )
            .when_some(self.description, |el, desc| {
                el.child(
                    div()
                        .max_w(px(380.))
                        .text_size(px(13.))
                        .text_color(theme.muted_foreground)
                        .text_center()
                        .child(desc),
                )
            })
            .when(!self.actions.is_empty(), |el| {
                el.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.))
                        .pt(px(6.))
                        .children(self.actions),
                )
            });

        crate::Refineable::refine(el.style(), &self.style);
        el
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use crate::components::init_components;
    use crate::{Context, TestAppContext};

    #[test]
    fn format_percentage_clamps_and_formats_precision() {
        assert_eq!(format_percentage(-0.2, 0), "0%");
        assert_eq!(format_percentage(0.6432, 0), "64%");
        assert_eq!(format_percentage(0.6432, 1), "64.3%");
        assert_eq!(format_percentage(0.6432, 2), "64.32%");
        assert_eq!(format_percentage(1.5, 2), "100.00%");
    }

    struct ProgressShowcase;

    impl Render for ProgressShowcase {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .w(px(420.))
                .child(
                    progress_bar(42.5)
                        .animated("pb-test-anim")
                        .size(ComponentSize::Lg)
                        .shimmer(true)
                        .steps(10)
                        .label("Animated")
                        .value_text("425 / 1,000")
                        .description("Active test")
                        .show_percentage(true)
                        .precision(1)
                        .label_inside(true),
                )
                .child(
                    progress_bar(0.0)
                        .max(100.0)
                        .size(ComponentSize::Md)
                        .shimmer(true)
                        .show_percentage(true)
                        .show_legend(true)
                        .segments([
                            ProgressSegment::new(50.0).success().label("Done"),
                            ProgressSegment::new(20.0).info().label("Skipped"),
                            ProgressSegment::new(5.0).destructive().label("Failed"),
                        ]),
                )
                .child(progress_bar(0.0).info().indeterminate(true))
        }
    }

    #[gpui::test]
    fn progress_bar_renders_all_modes_without_panic(cx: &mut TestAppContext) {
        cx.update(|cx| init_components(cx));
        let _ = cx.add_window_view(|_, _| ProgressShowcase);
        cx.run_until_parked();
    }

    #[test]
    fn content_mask_animation_advances_sprites_and_preserves_gradient_quads() {
        use crate::{
            AtlasTextureId, AtlasTile, BackgroundTag, ContentMaskAnimation, MonochromeSprite,
            Quad, ScaledPixels, Scene, SubpixelSprite, TileId, TransformationMatrix,
        };

        let mut scene = Scene::default();
        let outer = ContentMask::rounded(
            Bounds {
                origin: point(ScaledPixels(0.0), ScaledPixels(0.0)),
                size: Size::new(ScaledPixels(400.0), ScaledPixels(22.0)),
            },
            Corners::all(ScaledPixels(11.0)),
        );
        let from_b = Bounds {
            origin: point(ScaledPixels(0.0), ScaledPixels(0.0)),
            size: Size::new(ScaledPixels(40.0), ScaledPixels(22.0)),
        };
        let to_b = Bounds {
            origin: point(ScaledPixels(0.0), ScaledPixels(0.0)),
            size: Size::new(ScaledPixels(360.0), ScaledPixels(22.0)),
        };
        let t0 = Instant::now();
        let mode = QuadAnimationMode::Oneshot {
            started_at: t0,
            duration: Duration::from_millis(400),
            curve: QuadAnimationCurve::from(SPRING_SMOOTH),
        };
        let grad = linear_gradient(
            90.0,
            linear_color_stop(Hsla::red(), 0.0),
            linear_color_stop(Hsla::blue(), 1.0),
        );
        scene.insert_animated_quad(
            Quad {
                order: 0,
                border_style: BorderStyle::Solid,
                bounds: from_b,
                content_mask: outer,
                background: grad,
                border_color: transparent_black(),
                corner_radii: Corners::all(ScaledPixels(11.0)),
                border_widths: Edges::default(),
            },
            crate::QuadAnimation {
                mode,
                from_bounds: from_b,
                to_bounds: to_b,
                from_background: Hsla::red(),
                to_background: Hsla::red(),
                from_border_color: transparent_black(),
                to_border_color: transparent_black(),
                quad_index: usize::MAX,
                finished: false,
            },
        );

        let dummy_tile = AtlasTile {
            texture_id: AtlasTextureId {
                index: 0,
                kind: crate::AtlasTextureKind::Monochrome,
            },
            tile_id: TileId(0),
            padding: 0,
            bounds: Bounds::default(),
        };
        let glyph_bounds = Bounds {
            origin: point(ScaledPixels(185.0), ScaledPixels(4.0)),
            size: Size::new(ScaledPixels(30.0), ScaledPixels(14.0)),
        };
        scene.push_mask_animation(ContentMaskAnimation::new(
            mode,
            ContentMask::rounded(from_b, Corners::all(ScaledPixels(11.0))),
            ContentMask::rounded(to_b, Corners::all(ScaledPixels(11.0))),
            outer,
        ));
        scene.push_layer();
        scene.insert_primitive(MonochromeSprite {
            order: 0,
            animation: Default::default(),
            tile: dummy_tile,
            bounds: glyph_bounds,
            content_mask: outer,
            color: Hsla::white(),
            transformation: TransformationMatrix::unit(),
        });
        scene.insert_primitive(SubpixelSprite {
            order: 0,
            pad: 0,
            tile: dummy_tile,
            bounds: glyph_bounds,
            content_mask: outer,
            color: Hsla::white(),
            transformation: TransformationMatrix::unit(),
        });
        scene.pop_layer();
        scene.pop_mask_animation();
        scene.finish();

        let base_gen = scene.base_generation();
        assert!(scene.animated_quad_range().is_some());
        assert!(scene.animated_monochrome_sprite_range().is_some());
        assert!(scene.animated_subpixel_sprite_range().is_some());

        // Frame 0: sprite mask must start at from_b (40px), NOT to_b (360px).
        assert!((scene.monochrome_sprites[0].content_mask.bounds.size.width.0 - 40.0).abs() < 0.01);
        assert!((scene.subpixel_sprites[0].content_mask.bounds.size.width.0 - 40.0).abs() < 0.01);

        // Mid-flight: sprite mask width matches fill quad width bit-for-bit, and gradient survives!
        scene.advance_animations(
            t0 + Duration::from_millis(120),
            Duration::from_millis(120),
        );
        assert_eq!(scene.base_generation(), base_gen);
        assert_eq!(scene.quads[0].background.tag, BackgroundTag::LinearGradient);
        let fill_w = scene.quads[0].bounds.size.width.0;
        assert!(fill_w > 60.0 && fill_w < 355.0, "expected mid-flight width, got {fill_w}");
        assert!(
            (scene.monochrome_sprites[0].content_mask.bounds.size.width.0 - fill_w).abs() < 0.01
        );
        assert!(
            (scene.subpixel_sprites[0].content_mask.bounds.size.width.0 - fill_w).abs() < 0.01
        );

        // Settled: both reach 360px and animation disarms.
        scene.advance_animations(
            t0 + Duration::from_millis(500),
            Duration::from_millis(500),
        );
        assert!((scene.quads[0].bounds.size.width.0 - 360.0).abs() < 0.01);
        assert!((scene.monochrome_sprites[0].content_mask.bounds.size.width.0 - 360.0).abs() < 0.01);
        assert!((scene.subpixel_sprites[0].content_mask.bounds.size.width.0 - 360.0).abs() < 0.01);
        assert!(scene.animation_frame_interval().is_none());
    }

    #[gpui::test]
    fn progress_bar_notches_have_uniform_device_pixel_width(cx: &mut TestAppContext) {
        cx.update(|cx| init_components(cx));

        struct NotchedView;
        impl Render for NotchedView {
            fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
                div()
                    .w(px(383.))
                    .p(px(7.))
                    .child(progress_bar(64.0).size(ComponentSize::Lg).steps(10))
            }
        }

        let (_view, visual_cx) = cx.add_window_view(|_, _| NotchedView);
        visual_cx.run_until_parked();

        visual_cx.update(|window, _| {
            let scene = &window.rendered_frame.scene;
            // Notch quads are thin vertical solid rectangles with zero corner radii and height ~14px.
            let notch_widths: Vec<f32> = scene
                .quads
                .iter()
                .filter(|q| {
                    q.corner_radii == Corners::default()
                        && q.bounds.size.width.0 > 0.0
                        && q.bounds.size.width.0 <= 6.0
                        && q.bounds.size.height.0 >= 10.0
                })
                .map(|q| q.bounds.size.width.0)
                .collect();
            assert!(
                notch_widths.len() >= 9,
                "expected at least 9 notch quads, found {}",
                notch_widths.len()
            );
            let first = notch_widths[0];
            for w in &notch_widths {
                assert!(
                    (w - first).abs() < 1e-4,
                    "all step notches must have identical device-pixel width, got {notch_widths:?}"
                );
            }
        });
    }

    #[gpui::test]
    fn progress_bar_inside_label_mask_tracks_animation_without_rerender(cx: &mut TestAppContext) {
        cx.update(|cx| init_components(cx));

        struct JumpView {
            value: f32,
            renders: Rc<std::cell::Cell<usize>>,
        }
        impl Render for JumpView {
            fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
                self.renders.set(self.renders.get() + 1);
                div().w(px(400.)).p(px(12.)).child(
                    progress_bar(self.value)
                        .animated("pb-split-mask")
                        .size(ComponentSize::Xl)
                        .steps(10)
                        .show_percentage(true)
                        .precision(1)
                        .label_inside(true),
                )
            }
        }

        let renders = Rc::new(std::cell::Cell::new(0));
        let renders_ref = renders.clone();
        let (view, visual_cx) = cx.add_window_view(move |_, _| JumpView {
            value: 10.0,
            renders: renders_ref,
        });
        visual_cx.run_until_parked();

        // Jump from 10% -> 90%: animated fill + animated light-text ContentMask must start near 10%.
        view.update(visual_cx, |v, cx| {
            v.value = 90.0;
            cx.notify();
        });
        visual_cx.run_until_parked();
        let renders_after_jump = renders.get();

        visual_cx.update(|window, cx| {
            let scene = &window.rendered_frame.scene;
            assert!(
                scene.animated_quad_range().is_some(),
                "jumping animated progress bar must register animated fill quad"
            );
            let mask_anims = scene.mask_animations();
            assert_eq!(
                mask_anims.len(),
                1,
                "jumping animated progress bar must register exactly 1 ContentMaskAnimation"
            );
            let mask_anim = &mask_anims[0];
            assert!(
                mask_anim.from_mask.bounds.size.width.0 < 100.0,
                "from_mask must start near 10% fill, got {}px",
                mask_anim.from_mask.bounds.size.width.0
            );
            assert!(
                mask_anim.to_mask.bounds.size.width.0 > 300.0,
                "to_mask must target ~90% fill, got {}px",
                mask_anim.to_mask.bounds.size.width.0
            );
            assert!(
                !mask_anim.quad_indices.is_empty(),
                "fill-side overlays (notches) inside the animated mask must be bound"
            );

            // Immediately at frame 0, bound fill-side overlays must be clipped near 10%,
            // NOT 90%, so centered inside text does not flip color prematurely.
            let bound_quad = &scene.quads[mask_anim.quad_indices[0]];
            assert!(
                bound_quad.content_mask.bounds.size.width.0 < 100.0,
                "frame-0 bound mask must start near 10% fill, got {}px",
                bound_quad.content_mask.bounds.size.width.0
            );

            // Advancing scene animations must incur 0 view re-renders.
            window.advance_scene_animations(cx);
        });
        assert_eq!(
            renders.get(),
            renders_after_jump,
            "advancing animated inside-label mask must incur 0 view re-renders"
        );
    }
}
