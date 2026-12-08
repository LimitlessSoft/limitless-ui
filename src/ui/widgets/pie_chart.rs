use std::cell::{Cell, RefCell};
use std::f32::consts::{FRAC_PI_2, TAU};
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::theme;
use crate::ui::widget::{Constraints, Input, Sizing, Widget, WidgetBase};

use super::chart_kit::{
    paint_tip, palette, percent, pick_size, plain_format, rect, small_font, Format, PAD, SWATCH,
};

/// Size used for `Sizing::Fit`, or when the parent offers unlimited room.
const NATURAL: Size = Size::new(380.0, 220.0);
/// How far the slice under the pointer grows outwards.
const GROW: f32 = 5.0;
/// Space between the circle and the legend.
const LEGEND_GAP: f32 = 24.0;
/// Narrowest circle left before the legend is dropped.
const MIN_DIAMETER: f32 = 90.0;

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
/// Slices start at the top and go clockwise. Width and height:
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
    format: RefCell<Format>,
    width: Cell<Sizing>,
    height: Cell<Sizing>,
}

impl Default for PieChart {
    fn default() -> Self {
        Self::new()
    }
}

/// Where the circle and legend go.
struct Frame {
    center: Point,
    radius: f32,
    /// Left edge of the legend, if shown.
    legend_x: Option<f32>,
    /// `(slice index, start angle, end angle)`, angles clockwise from the
    /// top in radians.
    arcs: Vec<(usize, f32, f32)>,
    total: f32,
}

impl Frame {
    /// The slice under `p`, if any.
    fn slice_at(&self, p: Point, hole: f32) -> Option<usize> {
        let (dx, dy) = (p.x - self.center.x, p.y - self.center.y);
        let d = (dx * dx + dy * dy).sqrt();
        if d > self.radius + GROW || d < self.radius * hole {
            return None;
        }
        let a = angle_of(dx, dy);
        self.arcs.iter().find(|(_, a0, a1)| a >= *a0 && a < *a1).map(|arc| arc.0)
    }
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
            format: RefCell::new(plain_format()),
            width: Cell::new(Sizing::Fill),
            height: Cell::new(Sizing::Fill),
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

    /// How values are written, e.g. `|v| format!("${v:.0}")`.
    pub fn format(self, f: impl Fn(f32) -> String + 'static) -> Self {
        *self.0.format.borrow_mut() = Rc::new(f);
        self
    }

    pub fn add_slice(&self, name: impl Into<String>, value: f32, color: Option<Color>) {
        self.0.slices.borrow_mut().push(Slice {
            name: name.into(),
            value,
            color,
        });
    }

    /// Replace every slice, e.g. with fresh data.
    pub fn set_slices<S: Into<String>>(&self, slices: impl IntoIterator<Item = (S, f32)>) {
        *self.0.slices.borrow_mut() = slices
            .into_iter()
            .map(|(name, value)| Slice {
                name: name.into(),
                value,
                color: None,
            })
            .collect();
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
        let value = |s: &Slice| if s.value.is_finite() { s.value.max(0.0) } else { 0.0 };
        let total: f32 = slices.iter().map(value).sum();

        let font = small_font();
        let legend_w = slices
            .iter()
            .map(|s| SWATCH + 6.0 + text.measure(&self.legend_entry(s, total), font).w)
            .fold(0.0, f32::max);
        let inner_h = r.h - 2.0 * (PAD + GROW);
        let with_legend = self.0.legend.get()
            && !slices.is_empty()
            && (r.w - 2.0 * (PAD + GROW) - LEGEND_GAP - legend_w).min(inner_h) >= MIN_DIAMETER;
        let room_w = r.w - 2.0 * (PAD + GROW) - if with_legend { LEGEND_GAP + legend_w } else { 0.0 };
        let radius = (room_w.min(inner_h) / 2.0).max(1.0);
        // The circle and legend together, centered.
        let used = 2.0 * radius + if with_legend { LEGEND_GAP + legend_w } else { 0.0 };
        let left = r.x + (r.w - used) / 2.0;
        let center = Point::new(left + radius, r.y + r.h / 2.0);

        let mut arcs = Vec::new();
        let mut a = 0.0;
        for (i, s) in slices.iter().enumerate() {
            if value(s) > 0.0 {
                let sweep = value(s) / total * TAU;
                arcs.push((i, a, a + sweep));
                a += sweep;
            }
        }
        if let Some(last) = arcs.last_mut() {
            last.2 = TAU; // no sliver left over from rounding
        }
        Frame {
            center,
            radius,
            legend_x: with_legend.then_some(left + 2.0 * radius + LEGEND_GAP),
            arcs,
            total,
        }
    }

    fn paint_slices(&self, canvas: &mut Canvas, f: &Frame, hovered: Option<usize>) {
        let theme = theme::current();
        let slices = self.0.slices.borrow();
        let hole = self.0.hole.get();
        let half_gap = if f.arcs.len() > 1 { self.0.gap.get() / 2.0 } else { 0.0 };
        if f.arcs.is_empty() {
            let c = f.center;
            canvas.fill_shape(rect(c.x - f.radius, c.y - f.radius, 2.0 * f.radius, 2.0 * f.radius), theme.border, |p| {
                let d = ((p.x - c.x).powi(2) + (p.y - c.y).powi(2)).sqrt();
                d <= f.radius && d >= f.radius * hole
            });
            return;
        }
        for &(i, a0, a1) in &f.arcs {
            let outer = f.radius + if hovered == Some(i) { GROW } else { 0.0 };
            let inner = f.radius * hole;
            let c = f.center;
            let area = rect(c.x - outer, c.y - outer, 2.0 * outer, 2.0 * outer);
            let color = self.color_of(i, &slices[i]);
            canvas.fill_shape(area, color, |p| {
                let (dx, dy) = (p.x - c.x, p.y - c.y);
                let d = (dx * dx + dy * dy).sqrt();
                if d > outer || d < inner {
                    return false;
                }
                let a = angle_of(dx, dy);
                if a < a0 || a >= a1 {
                    return false;
                }
                // Keep `half_gap` px from both straight edges.
                let edge = |da: f32| if da >= FRAC_PI_2 { f32::INFINITY } else { d * da.sin() };
                edge(a - a0) >= half_gap && edge(a1 - a) >= half_gap
            });
        }
    }

    fn paint_legend(&self, canvas: &mut Canvas, f: &Frame, hovered: Option<usize>) {
        let Some(x) = f.legend_x else { return };
        let theme = theme::current();
        let slices = self.0.slices.borrow();
        let text = canvas.text();
        let font = small_font();
        let lh = text.line_height(font) + 6.0;
        let top = f.center.y - lh * slices.len() as f32 / 2.0;
        for (i, s) in slices.iter().enumerate() {
            let y = top + i as f32 * lh + 3.0;
            let swatch = rect(x, y + (lh - 6.0 - SWATCH) / 2.0, SWATCH, SWATCH);
            canvas.fill_rounded_rect(swatch, 2.0, self.color_of(i, s));
            let name_x = x + SWATCH + 6.0;
            let dim = hovered.is_some_and(|h| h != i);
            let name_color = if dim { theme.text_dim } else { theme.text };
            canvas.draw_text(&s.name, Point::new(name_x, y), font, name_color);
            let pct_x = name_x + text.measure(&format!("{}  ", s.name), font).w;
            let pct = percent(s.value.max(0.0), f.total);
            canvas.draw_text(&pct, Point::new(pct_x, y), font, theme.text_dim);
        }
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
        let (value, label) = match hovered {
            Some(i) => (format(slices[i].value), slices[i].name.clone()),
            None => (format(f.total), self.0.center_label.borrow().clone()),
        };
        let text = canvas.text();
        let room = 2.0 * f.radius * hole * 0.85;
        let big = (theme.font_size * 1.5).min(f.radius * hole * 0.5);
        let small = small_font();
        let (bh, sh) = (text.line_height(big), text.line_height(small));
        let top = f.center.y - (bh + sh) / 2.0;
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

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let size = pick_size(self.0.width.get(), self.0.height.get(), constraints, NATURAL);
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let f = self.frame(canvas.text());
        let hole = self.0.hole.get();
        let hovered = input.mouse.and_then(|m| f.slice_at(m, hole));
        canvas.with_clip(self.rect(), |canvas| {
            self.paint_slices(canvas, &f, hovered);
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
        };
        assert_eq!(f.slice_at(Point::new(5.0, -5.0), 0.0), Some(0));
        assert_eq!(f.slice_at(Point::new(-5.0, 5.0), 0.0), Some(2));
        assert_eq!(f.slice_at(Point::new(1.0, -1.0), 0.5), None); // in the hole
        assert_eq!(f.slice_at(Point::new(30.0, 0.0), 0.0), None);
    }
}
