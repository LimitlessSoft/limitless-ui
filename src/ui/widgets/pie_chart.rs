use std::cell::{Cell, RefCell};
use std::f32::consts::{FRAC_PI_2, TAU};
use std::rc::Rc;
use std::time::{Duration, Instant};

use super::chart_kit;
use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::{Arc, Canvas};
use crate::render::text::Text;
use crate::ui::access::{AccessAction, AccessNode, AccessRole};
use crate::ui::animation::FrameClock;
use crate::ui::animation::{ease_out, request_frame};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Sizing, Widget, WidgetBase};

use super::chart_kit::{
    fade, lerp, paint_tip, palette, percent, pick_size, plain_format, rect, small_font, Format, PAD, SWATCH,
};

/// Size used for `Sizing::Fit`, or when the parent offers unlimited room.
const NATURAL: Size = Size::new(380.0, 220.0);
/// How far the slice under the pointer grows outwards.
const GROW: f32 = 5.0;
/// Space between the circle and the legend.
const LEGEND_GAP: f32 = 24.0;
/// Narrowest circle left before the legend is dropped.
const MIN_DIAMETER: f32 = 90.0;
/// How long the first sweep and data changes take, with `.animated(true)`.
const ANIMATION: Duration = Duration::from_millis(500);

type ClickFn = Box<dyn FnMut(&PieChart, usize, &str)>;

#[derive(Clone, Debug, PartialEq)]
struct Slice {
    name: String,
    value: f32,
    color: Option<Color>,
}

/// A circle cut into slices, each as big as its share of the total. With
/// a hole in the middle (`PieChart::donut()`, or `.hole(..)`) it is a
/// donut chart, and the hole shows the total, or the slice under the
/// pointer. A legend beside the circle lists the slices.
///
/// ```ignore
/// let pie = PieChart::new()
///     .slice("Rent", 1200.0)
///     .slice("Food", 450.0)
///     .slice("Travel", 300.0);
/// let donut = PieChart::donut().slice("Used", 72.0).slice("Free", 28.0);
/// ```
///
/// Slices start at the top and go clockwise, all the way round unless
/// `.start_angle(..)` / `.sweep(..)` say otherwise: a half donut from
/// -90 to 90 degrees makes a gauge. Clicking a legend entry hides or shows
/// its slice; `.slice_labels(true)` writes each share on its slice.
///
/// Width and height:
/// `Sizing::Fill` (default), `Sizing::Fixed(px)`, or `Sizing::Fit` (380 x 220).
///
/// Cloning gives another handle to the same chart, not a copy.
#[derive(Clone)]
pub struct PieChart(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    slices: RefCell<Vec<Slice>>,
    hole: Cell<f32>,
    gap: Cell<f32>,
    legend: Cell<bool>,
    center_label: RefCell<String>,
    center_text: RefCell<Option<String>>,
    format: RefCell<Format>,
    width: Cell<Sizing>,
    height: Cell<Sizing>,
    /// Indices of slices switched off in the legend.
    hidden: RefCell<Vec<usize>>,
    legend_toggles: Cell<bool>,
    slice_labels: Cell<bool>,
    /// Where the first slice starts and how far round they all go, in
    /// radians clockwise from the top.
    start: Cell<f32>,
    sweep: Cell<f32>,
    animated: Cell<bool>,
    painted: Cell<bool>,
    /// The first sweep in, and a glide between values, if running.
    grow: Cell<Option<Instant>>,
    glide: Cell<Option<Instant>>,
    from: RefCell<Vec<f32>>,
    on_click: RefCell<Option<ClickFn>>,
    last: RefCell<Option<Frame>>,
    legend_hits: RefCell<Vec<(Rect, usize)>>,
}

impl Default for PieChart {
    fn default() -> Self {
        Self::new()
    }
}

/// Where the circle and legend go.
#[derive(Clone)]
struct Frame {
    center: Point,
    radius: f32,
    /// Left edge of the legend, if shown.
    legend_x: Option<f32>,
    /// `(slice index, start angle, end angle)`, angles clockwise from
    /// `start` in radians.
    arcs: Vec<(usize, f32, f32)>,
    total: f32,
    /// Angle of the first slice's start, clockwise from the top.
    start: f32,
}

impl Frame {
    /// The slice under `p`, if any.
    fn slice_at(&self, p: Point, hole: f32) -> Option<usize> {
        let (dx, dy) = (p.x - self.center.x, p.y - self.center.y);
        let d = (dx * dx + dy * dy).sqrt();
        if d > self.radius + GROW || d < self.radius * hole {
            return None;
        }
        let a = (angle_of(dx, dy) - self.start).rem_euclid(TAU);
        self.arcs.iter().find(|(_, a0, a1)| a >= *a0 && a < *a1).map(|arc| arc.0)
    }

    /// The point `distance` from the center at `angle` (clockwise from `start`).
    fn point(&self, angle: f32, distance: f32) -> Point {
        let a = angle + self.start;
        Point::new(self.center.x + distance * a.sin(), self.center.y - distance * a.cos())
    }
}

/// The box (in radii, around the center) that an arc from `start` going
/// `sweep` round fills, together with the center: `(x0, y0, x1, y1)`.
fn arc_bounds(start: f32, sweep: f32) -> (f32, f32, f32, f32) {
    let mut b = (0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32);
    let steps = 96;
    for k in 0..=steps {
        let a = start + sweep * k as f32 / steps as f32;
        let (x, y) = (a.sin(), -a.cos());
        b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
    }
    b
}

/// Angle of the direction `(dx, dy)`, clockwise from straight up, 0..TAU.
fn angle_of(dx: f32, dy: f32) -> f32 {
    (dy.atan2(dx) + FRAC_PI_2).rem_euclid(TAU)
}

impl PieChart {
    pub fn new() -> Self {
        PieChart(Rc::new(Inner {
            base: WidgetBase::default(),
            slices: RefCell::new(Vec::new()),
            hole: Cell::new(0.0),
            gap: Cell::new(2.0),
            legend: Cell::new(true),
            center_label: RefCell::new("Total".into()),
            center_text: RefCell::new(None),
            format: RefCell::new(plain_format()),
            width: Cell::new(Sizing::Fill),
            height: Cell::new(Sizing::Fill),
            hidden: RefCell::new(Vec::new()),
            legend_toggles: Cell::new(true),
            slice_labels: Cell::new(false),
            start: Cell::new(0.0),
            sweep: Cell::new(TAU),
            animated: Cell::new(false),
            painted: Cell::new(false),
            grow: Cell::new(None),
            glide: Cell::new(None),
            from: RefCell::new(Vec::new()),
            on_click: RefCell::new(None),
            last: RefCell::new(None),
            legend_hits: RefCell::new(Vec::new()),
        }))
    }

    /// A donut chart: a pie with a hole 60% of its size.
    pub fn donut() -> Self {
        Self::new().hole(0.6)
    }

    pub fn width(self, sizing: Sizing) -> Self {
        self.0.width.set(sizing);
        self
    }

    pub fn height(self, sizing: Sizing) -> Self {
        self.0.height.set(sizing);
        self
    }

    /// Add a slice, for building. Negative values count as zero.
    pub fn slice(self, name: impl Into<String>, value: f32) -> Self {
        self.add_slice(name, value, None);
        self
    }

    /// Add a slice with its own color.
    pub fn slice_colored(self, name: impl Into<String>, value: f32, color: Color) -> Self {
        self.add_slice(name, value, Some(color));
        self
    }

    /// Size of the hole in the middle, as a share of the radius: 0 (the
    /// default) is a pie, 0.6 a donut. At most 0.9.
    pub fn hole(self, share: f32) -> Self {
        self.0.hole.set(share.clamp(0.0, 0.9));
        self
    }

    /// Space between slices in pixels (default 2).
    pub fn gap(self, px: f32) -> Self {
        self.0.gap.set(px.max(0.0));
        self
    }

    /// Show the legend beside the circle (default true). It is also left
    /// out when there is no room for it.
    pub fn legend(self, show: bool) -> Self {
        self.0.legend.set(show);
        self
    }

    /// The word under the total in a donut's hole (default "Total").
    pub fn center_label(self, label: impl Into<String>) -> Self {
        *self.0.center_label.borrow_mut() = label.into();
        self
    }

    /// The big text in a donut's hole, instead of the total, e.g. "72%".
    /// The hovered slice still shows its own value.
    pub fn center_text(self, text: impl Into<String>) -> Self {
        self.set_center_text(Some(text.into()));
        self
    }

    /// How values are written, e.g. `|v| format!("${v:.0}")`.
    pub fn format(self, f: impl Fn(f32) -> String + 'static) -> Self {
        *self.0.format.borrow_mut() = Rc::new(f);
        self
    }

    /// Write each slice's share on it, when it fits (default false).
    pub fn slice_labels(self, show: bool) -> Self {
        self.0.slice_labels.set(show);
        self
    }

    /// Clicking a legend entry hides or shows its slice (default true).
    pub fn legend_toggles(self, on: bool) -> Self {
        self.0.legend_toggles.set(on);
        self
    }

    /// Where the first slice starts, in degrees clockwise from the top
    /// (default 0).
    pub fn start_angle(self, degrees: f32) -> Self {
        self.0.start.set(degrees.to_radians());
        self
    }

    /// How far round the slices go, in degrees (default 360). 180 with
    /// `.start_angle(-90.0)` is a half circle, like a gauge.
    pub fn sweep(self, degrees: f32) -> Self {
        self.0.sweep.set(degrees.clamp(1.0, 360.0).to_radians());
        self
    }

    /// Sweep in when first shown, and glide to new values (default false).
    pub fn animated(self, on: bool) -> Self {
        self.0.animated.set(on);
        self
    }

    /// What to do when a slice is clicked. The function gets this chart,
    /// the slice's index (in the order added) and its name.
    pub fn on_click(&self, f: impl FnMut(&PieChart, usize, &str) + 'static) {
        *self.0.on_click.borrow_mut() = Some(Box::new(f));
    }

    pub fn set_center_text(&self, text: Option<String>) {
        *self.0.center_text.borrow_mut() = text;
    }

    pub fn add_slice(&self, name: impl Into<String>, value: f32, color: Option<Color>) {
        let before = self.snapshot();
        self.0.slices.borrow_mut().push(Slice { name: name.into(), value, color });
        self.glide_from(before);
    }

    /// Show or hide slice `index` (as clicking its legend entry does).
    pub fn set_slice_visible(&self, index: usize, visible: bool) {
        if self.is_slice_visible(index) == visible {
            return;
        }
        let before = self.snapshot();
        let mut hidden = self.0.hidden.borrow_mut();
        if visible {
            hidden.retain(|&i| i != index);
        } else {
            hidden.push(index);
        }
        drop(hidden);
        self.glide_from(before);
    }

    pub fn is_slice_visible(&self, index: usize) -> bool {
        !self.0.hidden.borrow().contains(&index)
    }

    /// Change the value of slice `index`, e.g. for live data.
    pub fn set_value(&self, index: usize, value: f32) {
        let before = self.snapshot();
        if let Some(s) = self.0.slices.borrow_mut().get_mut(index) {
            s.value = value;
        }
        self.glide_from(before);
    }

    /// Replace every slice, e.g. with fresh data.
    pub fn set_slices<S: Into<String>>(&self, slices: impl IntoIterator<Item = (S, f32)>) {
        let before = self.snapshot();
        self.set_slices_now(slices);
        self.glide_from(before);
    }

    fn set_slices_now<S: Into<String>>(&self, slices: impl IntoIterator<Item = (S, f32)>) {
        *self.0.slices.borrow_mut() =
            slices.into_iter().map(|(name, value)| Slice { name: name.into(), value, color: None }).collect();
    }

    /// The value each slice is drawn with: zero when hidden or not a
    /// positive number, part of the way there while gliding.
    fn shown_values(&self) -> Vec<f32> {
        let hidden = self.0.hidden.borrow();
        let target: Vec<f32> = self
            .0
            .slices
            .borrow()
            .iter()
            .enumerate()
            .map(|(i, s)| if s.value.is_finite() && !hidden.contains(&i) { s.value.max(0.0) } else { 0.0 })
            .collect();
        let Some(start) = self.0.glide.get() else { return target };
        let t = start.frame_elapsed().as_secs_f32() / ANIMATION.as_secs_f32();
        if t >= 1.0 {
            self.0.glide.set(None);
            return target;
        }
        request_frame();
        let from = self.0.from.borrow();
        let t = ease_out(t);
        target.iter().enumerate().map(|(i, &v)| lerp(from.get(i).copied().unwrap_or(0.0), v, t)).collect()
    }

    /// How much of the sweep is drawn (below 1 while sweeping in).
    fn grown(&self) -> f32 {
        let Some(start) = self.0.grow.get() else { return 1.0 };
        let t = start.frame_elapsed().as_secs_f32() / ANIMATION.as_secs_f32();
        if t >= 1.0 {
            self.0.grow.set(None);
            return 1.0;
        }
        request_frame();
        ease_out(t)
    }

    fn snapshot(&self) -> Option<Vec<f32>> {
        (self.0.animated.get() && self.0.painted.get()).then(|| self.shown_values())
    }

    fn glide_from(&self, before: Option<Vec<f32>>) {
        if let Some(before) = before {
            *self.0.from.borrow_mut() = before;
            self.0.glide.set(Some(crate::ui::animation::now()));
        }
    }

    fn fire_click(&self, index: usize) {
        let Some(mut f) = self.0.on_click.borrow_mut().take() else { return };
        let name = self.0.slices.borrow().get(index).map(|s| s.name.clone()).unwrap_or_default();
        f(self, index, &name);
        let mut slot = self.0.on_click.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }

    fn color_of(&self, index: usize, slice: &Slice) -> Color {
        slice.color.unwrap_or_else(|| palette(index))
    }

    fn legend_entry(&self, slice: &Slice, total: f32) -> String {
        format!("{}  {}", slice.name, percent(slice.value.max(0.0), total))
    }

    fn frame(&self, text: &Text) -> Frame {
        let r = self.rect();
        let slices = self.0.slices.borrow();
        let values = self.shown_values();
        let total: f32 = values.iter().sum();
        let legend_total: f32 = slices.iter().map(|s| if s.value.is_finite() { s.value.max(0.0) } else { 0.0 }).sum();

        let font = small_font();
        let legend_w = slices
            .iter()
            .map(|s| SWATCH + 6.0 + text.measure(&self.legend_entry(s, legend_total), font).w)
            .fold(0.0, f32::max);
        let (start, sweep) = (self.0.start.get(), self.0.sweep.get());
        let (bx0, by0, bx1, by1) = arc_bounds(start, sweep);
        let (bw, bh) = ((bx1 - bx0).max(0.1), (by1 - by0).max(0.1));
        let inner_h = r.h - 2.0 * (PAD + GROW);
        let fit = |room_w: f32| (room_w / bw).min(inner_h / bh);
        let full_w = r.w - 2.0 * (PAD + GROW);
        let with_legend =
            self.0.legend.get() && !slices.is_empty() && 2.0 * fit(full_w - LEGEND_GAP - legend_w) >= MIN_DIAMETER;
        let room_w = full_w - if with_legend { LEGEND_GAP + legend_w } else { 0.0 };
        let radius = fit(room_w).max(1.0);
        // The shape and legend together, centered.
        let used = bw * radius + if with_legend { LEGEND_GAP + legend_w } else { 0.0 };
        let left = r.x + (r.w - used) / 2.0;
        let top = r.y + (r.h - bh * radius) / 2.0;
        let center = Point::new(left - bx0 * radius, top - by0 * radius);

        let mut arcs = Vec::new();
        let mut a = 0.0;
        let sweep = sweep * self.grown();
        for (i, &v) in values.iter().enumerate() {
            if v > 0.0 && total > 0.0 {
                let part = v / total * sweep;
                arcs.push((i, a, a + part));
                a += part;
            }
        }
        if let Some(last) = arcs.last_mut() {
            last.2 = last.2.max(sweep.min(TAU)); // no sliver left over from rounding
        }
        Frame { center, radius, legend_x: with_legend.then_some(left + bw * radius + LEGEND_GAP), arcs, total, start }
    }

    fn paint_slices(&self, canvas: &mut Canvas, f: &Frame, hovered: Option<usize>) {
        let theme = theme::current();
        let slices = self.0.slices.borrow();
        let hole = self.0.hole.get();
        let half_gap = if f.arcs.len() > 1 { self.0.gap.get() / 2.0 } else { 0.0 };
        // The empty track behind (and instead of) the slices.
        let (start, sweep) = (f.start, self.0.sweep.get());
        if f.arcs.is_empty() || sweep < TAU - 1e-3 {
            let c = f.center;
            let track = if f.arcs.is_empty() { theme.border } else { fade(theme.border, 0.5) };
            // `angle_of` counts from straight up; `Arc` from pointing right.
            let arc = Arc {
                center: c,
                outer: f.radius,
                inner: f.radius * hole,
                start: start - FRAC_PI_2,
                sweep,
                round_caps: false,
                inset: 0.0,
            };
            canvas.fill_arc(arc, track);
            if f.arcs.is_empty() {
                return;
            }
        }
        for &(i, a0, a1) in &f.arcs {
            let outer = f.radius + if hovered == Some(i) { GROW } else { 0.0 };
            let inner = f.radius * hole;
            let c = f.center;
            let color = self.color_of(i, &slices[i]);
            // Keeping `half_gap` from both straight edges.
            let arc = Arc {
                center: c,
                outer,
                inner,
                start: start + a0 - FRAC_PI_2,
                sweep: a1 - a0,
                round_caps: false,
                inset: half_gap,
            };
            canvas.fill_arc(arc, color);
        }
    }

    /// Each slice's share written on it, where it fits.
    fn paint_slice_labels(&self, canvas: &mut Canvas, f: &Frame) {
        if !self.0.slice_labels.get() {
            return;
        }
        let text = canvas.text();
        let font = small_font();
        let lh = text.line_height(font);
        let hole = self.0.hole.get();
        let mid_r = f.radius * (hole + (1.0 - hole) * if hole > 0.0 { 0.5 } else { 0.62 });
        let extent = f.arcs.last().map_or(1.0, |a| a.2);
        for &(_, a0, a1) in &f.arcs {
            let label = percent(a1 - a0, extent);
            let w = text.measure(&label, font).w;
            // Room along the arc, and across the ring.
            if (a1 - a0) * mid_r < w + 6.0 || f.radius * (1.0 - hole) < lh + 2.0 {
                continue;
            }
            let p = f.point((a0 + a1) / 2.0, mid_r);
            canvas.draw_text(&label, Point::new(p.x - w / 2.0, p.y - lh / 2.0), font, Color::rgb(0xFFFFFF));
        }
    }

    fn paint_legend(&self, canvas: &mut Canvas, f: &Frame, hovered: Option<usize>) {
        let Some(x) = f.legend_x else { return };
        let theme = theme::current();
        let slices = self.0.slices.borrow();
        let text = canvas.text();
        let font = small_font();
        let lh = text.line_height(font) + 6.0;
        let r = self.rect();
        let top = (r.y + r.h / 2.0 - lh * slices.len() as f32 / 2.0).max(r.y);
        let mut hits = Vec::new();
        for (i, s) in slices.iter().enumerate() {
            let y = top + i as f32 * lh + 3.0;
            let off = !self.is_slice_visible(i);
            let swatch = rect(x, y + (lh - 6.0 - SWATCH) / 2.0, SWATCH, SWATCH);
            canvas.fill_rounded_rect(swatch, 2.0, self.color_of(i, s));
            if off {
                canvas.fill_rounded_rect(swatch.inset(1.5), 1.0, theme.background);
            }
            let name_x = x + SWATCH + 6.0;
            let dim = off || hovered.is_some_and(|h| h != i);
            let name_color = if dim { theme.text_dim } else { theme.text };
            canvas.draw_text(&s.name, Point::new(name_x, y), font, name_color);
            let pct_x = name_x + text.measure(&format!("{}  ", s.name), font).w;
            let pct = if off { "off".to_string() } else { percent(s.value.max(0.0), f.total) };
            canvas.draw_text(&pct, Point::new(pct_x, y), font, theme.text_dim);
            let w = pct_x + text.measure(&pct, font).w - x;
            hits.push((rect(x - 2.0, y - 3.0, w + 4.0, lh), i));
        }
        *self.0.legend_hits.borrow_mut() = hits;
    }

    /// The total, or the hovered slice, in a donut's hole.
    fn paint_center(&self, canvas: &mut Canvas, f: &Frame, hovered: Option<usize>) {
        let hole = self.0.hole.get();
        if hole < 0.4 {
            return;
        }
        let theme = theme::current();
        let slices = self.0.slices.borrow();
        let format = self.0.format.borrow().clone();
        let (value, label) = match (hovered, self.0.center_text.borrow().clone()) {
            (Some(i), _) => (format(slices[i].value), slices[i].name.clone()),
            (None, Some(text)) => (text, self.0.center_label.borrow().clone()),
            (None, None) => (format(f.total), self.0.center_label.borrow().clone()),
        };
        let text = canvas.text();
        let room = 2.0 * f.radius * hole * 0.85;
        let big = (theme.font_size * 1.5).min(f.radius * hole * 0.5);
        let small = small_font();
        let (bh, sh) = (text.line_height(big), text.line_height(small));
        // Above the flat edge of a half circle, else in the middle.
        let half = self.0.sweep.get() <= std::f32::consts::PI + 1e-3;
        let top = if half { f.center.y - bh - sh - 2.0 } else { f.center.y - (bh + sh) / 2.0 };
        let vw = text.measure(&value, big).w;
        if vw <= room {
            canvas.draw_text(&value, Point::new(f.center.x - vw / 2.0, top), big, theme.text);
        }
        let lw = text.measure(&label, small).w;
        if lw <= room {
            canvas.draw_text(&label, Point::new(f.center.x - lw / 2.0, top + bh), small, theme.text_dim);
        }
    }
}

impl Widget for PieChart {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let slices = self.0.slices.borrow();
        let hidden = self.0.hidden.borrow();
        let shown = |i: usize| !hidden.contains(&i) && slices[i].value.is_finite();
        let total: f32 = (0..slices.len()).filter(|&i| shown(i)).map(|i| slices[i].value.max(0.0)).sum();
        let format = self.0.format.borrow();
        let value = |s: &Slice| format!("{} ({})", format(s.value), percent(s.value.max(0.0), total));
        let lines =
            (0..slices.len()).filter(|&i| shown(i)).map(|i| format!("{} {}", slices[i].name, value(&slices[i])));
        let mut node = chart_kit::access_chart("Pie chart", lines.collect());
        if let Some(text) = &*self.0.center_text.borrow() {
            node = node.value(text);
        }
        if self.0.on_click.borrow().is_some() {
            for (i, slice) in slices.iter().enumerate() {
                let part = AccessNode::new(AccessRole::Button).name(&slice.name).value(value(slice));
                node.push_part(i as u64, part.disabled(!shown(i)).clickable());
            }
        }
        if self.0.legend_toggles.get() {
            for &(rect, i) in self.0.legend_hits.borrow().iter().filter(|h| h.1 < slices.len()) {
                node.push_part(1 << 32 | i as u64, chart_kit::access_toggle(&slices[i].name, shown(i), rect));
            }
        }
        Some(node)
    }

    fn access_action(&self, part: Option<u64>, action: &AccessAction) -> bool {
        let (Some(i @ 0..=0xffff_ffff), AccessAction::Click) = (part, action) else { return false };
        self.fire_click(i as usize);
        true
    }

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let size = pick_size(self.0.width.get(), self.0.height.get(), constraints, NATURAL);
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        if self.0.animated.get() && !self.0.painted.get() {
            self.0.grow.set(Some(crate::ui::animation::now()));
        }
        self.0.painted.set(true);
        let f = self.frame(canvas.text());
        *self.0.last.borrow_mut() = Some(f.clone());
        let hole = self.0.hole.get();
        let hovered = input.mouse.and_then(|m| f.slice_at(m, hole));
        canvas.with_clip(self.rect(), |canvas| {
            self.paint_slices(canvas, &f, hovered);
            self.paint_slice_labels(canvas, &f);
            self.paint_legend(canvas, &f, hovered);
            self.paint_center(canvas, &f, hovered);
            // A donut names the hovered slice in its hole; a pie needs a box.
            if let (Some(i), Some(mouse), true) = (hovered, input.mouse, hole < 0.4) {
                let slices = self.0.slices.borrow();
                let s = &slices[i];
                let format = self.0.format.borrow().clone();
                let line = format!("{}: {} ({})", s.name, format(s.value), percent(s.value, f.total));
                paint_tip(canvas, self.rect(), mouse, &[(Some(self.color_of(i, s)), line)]);
            }
        });
    }

    fn click(&self, _press: Point, release: Point, out: &mut Vec<Action>) {
        if !self.rect().contains(release) {
            return;
        }
        if self.0.legend_toggles.get() {
            let hit = self.0.legend_hits.borrow().iter().find(|(r, _)| r.contains(release)).map(|h| h.1);
            if let Some(i) = hit {
                let pie = self.clone();
                out.push(Box::new(move || pie.set_slice_visible(i, !pie.is_slice_visible(i))));
                return;
            }
        }
        let hole = self.0.hole.get();
        let slice = self.0.last.borrow().as_ref().and_then(|f| f.slice_at(release, hole));
        if let (Some(i), true) = (slice, self.0.on_click.borrow().is_some()) {
            let pie = self.clone();
            out.push(Box::new(move || pie.fire_click(i)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_run_clockwise_from_the_top() {
        assert!(angle_of(0.0, -1.0).abs() < 1e-5);
        assert!((angle_of(1.0, 0.0) - FRAC_PI_2).abs() < 1e-5);
        assert!((angle_of(0.0, 1.0) - std::f32::consts::PI).abs() < 1e-5);
        assert!((angle_of(-1.0, 0.0) - 3.0 * FRAC_PI_2).abs() < 1e-5);
    }

    #[test]
    fn slices_are_found_by_angle_and_ring() {
        let f = Frame {
            center: Point::new(0.0, 0.0),
            radius: 10.0,
            legend_x: None,
            arcs: vec![(0, 0.0, FRAC_PI_2), (2, FRAC_PI_2, TAU)],
            total: 4.0,
            start: 0.0,
        };
        assert_eq!(f.slice_at(Point::new(5.0, -5.0), 0.0), Some(0));
        assert_eq!(f.slice_at(Point::new(-5.0, 5.0), 0.0), Some(2));
        assert_eq!(f.slice_at(Point::new(1.0, -1.0), 0.5), None); // in the hole
        assert_eq!(f.slice_at(Point::new(30.0, 0.0), 0.0), None);
        // Turned a quarter: the first slice now sits bottom right.
        let turned = Frame { start: FRAC_PI_2, ..f };
        assert_eq!(turned.slice_at(Point::new(5.0, 5.0), 0.0), Some(0));
    }

    #[test]
    fn a_half_circle_fills_only_the_top_half() {
        let (x0, y0, x1, y1) = arc_bounds(-FRAC_PI_2, std::f32::consts::PI);
        assert!((x0 + 1.0).abs() < 1e-4 && (x1 - 1.0).abs() < 1e-4);
        assert!((y0 + 1.0).abs() < 1e-4 && y1.abs() < 1e-4);
    }

    #[test]
    fn hidden_slices_count_as_zero() {
        let pie = PieChart::new().slice("a", 1.0).slice("b", 3.0);
        pie.set_slice_visible(1, false);
        assert_eq!(pie.shown_values(), [1.0, 0.0]);
        pie.set_slices([("x", 2.0)]);
        assert_eq!(pie.shown_values(), [2.0]);
    }
}
