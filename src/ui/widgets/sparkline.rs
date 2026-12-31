use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::chart_kit;
use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::AccessNode;
use crate::ui::theme;
use crate::ui::widget::{Constraints, Input, Sizing, Widget, WidgetBase};

use super::chart_kit::{
    dot, fade, fill_area, marker, pick_size, rect, smooth, span, stroke_dashed, stroke_polyline, Floor,
};

/// Size used for `Sizing::Fit`, or when the parent offers unlimited room.
const NATURAL: Size = Size::new(120.0, 32.0);
/// Room left at the edges for the line's width and the end dot.
const INSET: f32 = 3.0;
const LINE_WIDTH: f32 = 1.5;

/// How a `Sparkline` draws its values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SparkKind {
    /// A line, with a dot on the last value.
    #[default]
    Line,
    /// A line with the area under it filled.
    Area,
    /// A bar per value, from zero.
    Bars,
    /// A win/loss strip: an up block for every positive value, a down
    /// block for every negative one, nothing for zero.
    WinLoss,
}

/// A small chart with no axes, labels or legend, just the shape of the
/// values, sized to sit in a line of text or a table cell. Hovering marks
/// the value under the pointer.
///
/// ```ignore
/// let spark = Sparkline::new([3.0, 5.0, 4.0, 8.0, 6.0, 9.0]).kind(SparkKind::Area);
/// spark.set_values(fresh_values); // e.g. once a second
/// ```
///
/// Width and height: `Sizing::Fit` (default, 120 x 32), `Sizing::Fixed(px)`
/// or `Sizing::Fill`.
///
/// Cloning gives another handle to the same sparkline, not a copy.
#[derive(Clone)]
pub struct Sparkline(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    values: RefCell<Vec<f32>>,
    kind: Cell<SparkKind>,
    color: Cell<Option<Color>>,
    curved: Cell<bool>,
    width: Cell<Sizing>,
    height: Cell<Sizing>,
    negative_color: Cell<Option<Color>>,
    extremes: Cell<bool>,
    reference: Cell<Option<f32>>,
}

impl Sparkline {
    pub fn new(values: impl Into<Vec<f32>>) -> Self {
        Sparkline(Rc::new(Inner {
            base: WidgetBase::default(),
            values: RefCell::new(values.into()),
            kind: Cell::new(SparkKind::Line),
            color: Cell::new(None),
            curved: Cell::new(false),
            width: Cell::new(Sizing::Fit),
            height: Cell::new(Sizing::Fit),
            negative_color: Cell::new(None),
            extremes: Cell::new(false),
            reference: Cell::new(None),
        }))
    }

    pub fn width(self, sizing: Sizing) -> Self {
        self.0.width.set(sizing);
        self
    }

    pub fn height(self, sizing: Sizing) -> Self {
        self.0.height.set(sizing);
        self
    }

    pub fn kind(self, kind: SparkKind) -> Self {
        self.0.kind.set(kind);
        self
    }

    /// Draw in `color` (default: the theme accent).
    pub fn color(self, color: Color) -> Self {
        self.0.color.set(Some(color));
        self
    }

    /// Smooth curves instead of straight segments (default false).
    pub fn curved(self, curved: bool) -> Self {
        self.0.curved.set(curved);
        self
    }

    /// Color of bars and win/loss blocks below zero (default: a red).
    pub fn negative_color(self, color: Color) -> Self {
        self.0.negative_color.set(Some(color));
        self
    }

    /// Mark the lowest and highest value with a dot each (default false).
    pub fn show_extremes(self, show: bool) -> Self {
        self.0.extremes.set(show);
        self
    }

    /// A faint dashed line at `value`, e.g. a target or the opening price.
    pub fn reference_line(self, value: f32) -> Self {
        self.0.reference.set(Some(value));
        self
    }

    pub fn set_values(&self, values: impl Into<Vec<f32>>) {
        *self.0.values.borrow_mut() = values.into();
    }

    /// Add a value at the end, dropping the oldest ones beyond `keep`:
    /// a rolling window of live data.
    pub fn push(&self, value: f32, keep: usize) {
        let mut values = self.0.values.borrow_mut();
        values.push(value);
        let extra = values.len().saturating_sub(keep);
        values.drain(..extra);
    }

    pub fn values(&self) -> Vec<f32> {
        self.0.values.borrow().clone()
    }

    /// Smallest and largest finite value; bars always include zero.
    fn range(&self) -> (f32, f32) {
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        for &v in self.0.values.borrow().iter().filter(|v| v.is_finite()) {
            lo = lo.min(v);
            hi = hi.max(v);
        }
        if let Some(r) = self.0.reference.get().filter(|r| r.is_finite()) {
            lo = lo.min(r);
            hi = hi.max(r);
        }
        match self.0.kind.get() {
            SparkKind::Bars => {
                lo = lo.min(0.0);
                hi = hi.max(0.0);
            }
            // Every block is the same size: only the sign counts.
            SparkKind::WinLoss => return (-1.0, 1.0),
            _ => {}
        }
        if !lo.is_finite() {
            return (0.0, 1.0);
        }
        if hi - lo < 1e-6 {
            (lo - 1.0, hi + 1.0)
        } else {
            (lo, hi)
        }
    }

    /// The area values are drawn in.
    fn plot(&self) -> Rect {
        self.rect().inset(INSET)
    }

    /// Position of value `i` (x is the center of its slot for bars).
    fn position(&self, i: usize, v: f32) -> Point {
        let p = self.plot();
        let (lo, hi) = self.range();
        let n = self.0.values.borrow().len();
        let slots = matches!(self.0.kind.get(), SparkKind::Bars | SparkKind::WinLoss);
        let x = if slots {
            p.x + p.w * (i as f32 + 0.5) / n.max(1) as f32
        } else if n > 1 {
            p.x + p.w * i as f32 / (n - 1) as f32
        } else {
            p.x + p.w / 2.0
        };
        Point::new(x, p.y + p.h * (hi - v) / (hi - lo))
    }

    /// The value nearest the pointer at `x`.
    fn index_at(&self, x: f32) -> Option<usize> {
        let n = self.0.values.borrow().len();
        if n == 0 {
            return None;
        }
        let p = self.plot();
        let t = ((x - p.x) / p.w).clamp(0.0, 1.0);
        Some(if matches!(self.0.kind.get(), SparkKind::Bars | SparkKind::WinLoss) {
            ((t * n as f32) as usize).min(n - 1)
        } else {
            (t * (n - 1) as f32).round() as usize
        })
    }
}

impl Widget for Sparkline {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let line = chart_kit::access_values("Trend", &self.0.values.borrow(), &chart_kit::plain);
        Some(chart_kit::access_chart("Sparkline", vec![line]))
    }

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let size = pick_size(self.0.width.get(), self.0.height.get(), constraints, NATURAL);
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let theme = theme::current();
        let color = self.0.color.get().unwrap_or(theme.accent);
        let values = self.0.values.borrow().clone();
        let kind = self.0.kind.get();
        let hovered = input
            .mouse
            .filter(|m| self.rect().contains(*m))
            .and_then(|m| self.index_at(m.x))
            .filter(|&i| values[i].is_finite());

        let negative = self.0.negative_color.get().unwrap_or(Color::rgb(0xE0566B));
        canvas.with_clip(self.rect(), |canvas| {
            if let Some(r) = self.0.reference.get().filter(|_| kind != SparkKind::WinLoss) {
                let y = self.position(0, r).y;
                let p = self.plot();
                stroke_dashed(canvas, &[Point::new(p.x, y), Point::new(p.x + p.w, y)], 1.0, fade(theme.text_dim, 0.7));
            }
            if kind == SparkKind::WinLoss {
                let p = self.plot();
                let slot = p.w / values.len().max(1) as f32;
                let w = (slot * 0.75).max(1.0);
                let mid = p.y + p.h / 2.0;
                for (i, &v) in values.iter().enumerate() {
                    if !v.is_finite() || v == 0.0 {
                        continue;
                    }
                    let x = self.position(i, v).x - w / 2.0;
                    let c = if v > 0.0 { color } else { negative };
                    let c = if hovered.is_some_and(|h| h != i) { fade(c, 0.5) } else { c };
                    let block =
                        if v > 0.0 { rect(x, p.y, w, p.h / 2.0 - 1.0) } else { rect(x, mid + 1.0, w, p.h / 2.0 - 1.0) };
                    canvas.fill_rect(block, c);
                }
                return;
            }
            if kind == SparkKind::Bars {
                let p = self.plot();
                let slot = p.w / values.len().max(1) as f32;
                let w = (slot * 0.7).max(1.0);
                let zero = self.position(0, 0.0).y;
                for (i, &v) in values.iter().enumerate() {
                    if !v.is_finite() {
                        continue;
                    }
                    let x = self.position(i, v).x;
                    let c = if v < 0.0 && self.0.negative_color.get().is_some() { negative } else { color };
                    let c = if hovered.is_some_and(|h| h != i) { fade(c, 0.5) } else { c };
                    let mut bar = span(x - w / 2.0, w, zero, self.position(i, v).y);
                    bar.h = bar.h.max(1.0);
                    canvas.fill_rounded_rect(bar, (w / 2.0).min(1.5), c);
                }
                return;
            }

            // Lines and areas, split where values are missing.
            let mut runs: Vec<Vec<Point>> = vec![Vec::new()];
            for (i, &v) in values.iter().enumerate() {
                if v.is_finite() {
                    runs.last_mut().unwrap().push(self.position(i, v));
                } else if !runs.last().unwrap().is_empty() {
                    runs.push(Vec::new());
                }
            }
            let bottom = self.rect().y + self.rect().h;
            for run in runs.into_iter().filter(|r| !r.is_empty()) {
                let line = if self.0.curved.get() { smooth(&run) } else { run };
                if kind == SparkKind::Area {
                    fill_area(canvas, &line, Floor::Level(bottom), color, true);
                }
                stroke_polyline(canvas, &line, LINE_WIDTH, color);
                if line.len() == 1 {
                    dot(canvas, line[0], LINE_WIDTH, color);
                }
            }
            if self.0.extremes.get() {
                let finite = || values.iter().enumerate().filter(|(_, v)| v.is_finite());
                let low = finite().min_by(|a, b| a.1.total_cmp(b.1));
                let high = finite().max_by(|a, b| a.1.total_cmp(b.1));
                if let (Some((li, &lv)), Some((hi, &hv))) = (low, high) {
                    dot(canvas, self.position(li, lv), 2.5, negative);
                    dot(canvas, self.position(hi, hv), 2.5, Color::rgb(0x3FB68B));
                }
            }
            match hovered {
                Some(i) => marker(canvas, self.position(i, values[i]), color),
                None => {
                    if let Some((i, &v)) = values.iter().enumerate().rev().find(|(_, v)| v.is_finite()) {
                        if kind == SparkKind::Line {
                            dot(canvas, self.position(i, v), 2.5, color);
                        }
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_keeps_a_rolling_window() {
        let spark = Sparkline::new([1.0, 2.0]);
        spark.push(3.0, 2);
        assert_eq!(spark.values(), [2.0, 3.0]);
        spark.push(4.0, 5);
        assert_eq!(spark.values(), [2.0, 3.0, 4.0]);
    }

    #[test]
    fn values_span_the_plot() {
        let spark = Sparkline::new([2.0, 4.0, 6.0]);
        spark.0.base.set_rect(Rect::new(Point::new(0.0, 0.0), Size::new(106.0, 26.0)));
        assert_eq!(spark.position(0, 2.0), Point::new(INSET, INSET + 20.0));
        assert_eq!(spark.position(2, 6.0), Point::new(INSET + 100.0, INSET));
        assert_eq!(spark.index_at(60.0), Some(1));
        // Bars reach down to zero.
        let bars = Sparkline::new([2.0, 4.0]).kind(SparkKind::Bars);
        assert_eq!(bars.range(), (0.0, 4.0));
        // A reference line is kept in view.
        let line = Sparkline::new([2.0, 4.0]).reference_line(10.0);
        assert_eq!(line.range(), (2.0, 10.0));
        let wl = Sparkline::new([3.0, -2.0, 0.0]).kind(SparkKind::WinLoss);
        assert_eq!(wl.range(), (-1.0, 1.0));
    }
}
