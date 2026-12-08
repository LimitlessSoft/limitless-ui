use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::theme;
use crate::ui::widget::{Constraints, Input, Sizing, Widget, WidgetBase};

use super::chart_kit::{
    dot, fade, format_value, legend_width, nice_range, paint_legend, paint_tip, palette, pick_size, plain,
    rect, small_font, ticks, PAD,
};

/// Size used for `Sizing::Fit`, or when the parent offers unlimited room.
const NATURAL: Size = Size::new(400.0, 280.0);
/// Gap between the y-axis labels and the plot.
const AXIS_GAP: f32 = 8.0;
/// Roughly how many pixels apart grid lines should be.
const TICK_SPACING_Y: f32 = 40.0;
const TICK_SPACING_X: f32 = 70.0;
/// Radius of a point without a size, and of the smallest and largest bubble.
const POINT_R: f32 = 4.0;
const BUBBLE_MIN: f32 = 3.0;
const BUBBLE_MAX: f32 = 18.0;
/// How near the pointer must be to a point (beyond its radius) to pick it.
const HIT: f32 = 6.0;

/// A named set of `(x, y)` points for a `ScatterChart`, optionally with a
/// size each (making it a bubble chart).
#[derive(Clone, Debug, PartialEq)]
pub struct ScatterSeries {
    name: String,
    color: Option<Color>,
    points: Vec<(f32, f32)>,
    sizes: Option<Vec<f32>>,
}

impl ScatterSeries {
    pub fn new(name: impl Into<String>, points: impl IntoIterator<Item = (f32, f32)>) -> Self {
        ScatterSeries {
            name: name.into(),
            color: None,
            points: points.into_iter().collect(),
            sizes: None,
        }
    }

    /// A size per point: each is drawn with an area in proportion to its
    /// size, the largest of the chart at 18 px radius.
    pub fn sizes(mut self, sizes: impl Into<Vec<f32>>) -> Self {
        self.sizes = Some(sizes.into());
        self
    }

    /// Draw in `color` instead of the next palette color.
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    fn size(&self, i: usize) -> Option<f32> {
        self.sizes.as_ref()?.get(i).copied().filter(|s| s.is_finite())
    }
}

/// Points placed by two values each, to show how one quantity follows
/// another. Both axes are numeric and fitted to the data. Give the
/// series sizes for a bubble chart. Hovering a point shows its values.
///
/// ```ignore
/// let chart = ScatterChart::new()
///     .x_title("Height (cm)")
///     .y_title("Weight (kg)")
///     .series(ScatterSeries::new("Group A", [(160.0, 55.0), (172.0, 68.0)]));
/// ```
///
/// Width and height: `Sizing::Fill` (default), `Sizing::Fixed(px)`, or
/// `Sizing::Fit` (400 x 280).
///
/// Cloning gives another handle to the same chart, not a copy.
#[derive(Clone)]
pub struct ScatterChart(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    series: RefCell<Vec<ScatterSeries>>,
    x_title: RefCell<String>,
    y_title: RefCell<String>,
    legend: Cell<bool>,
    width: Cell<Sizing>,
    height: Cell<Sizing>,
}

impl Default for ScatterChart {
    fn default() -> Self {
        Self::new()
    }
}

/// One axis: its range and tick step.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Scale {
    lo: f32,
    hi: f32,
    step: f32,
}

/// Where everything goes, worked out from the rect at paint time.
struct Frame {
    plot: Rect,
    x: Scale,
    y: Scale,
    /// Largest size of any point, for bubble radii.
    max_size: f32,
    /// Top of the row with the y title and legend, if shown.
    top_row: Option<f32>,
}

impl Frame {
    fn at(&self, x: f32, y: f32) -> Point {
        Point::new(
            self.plot.x + self.plot.w * (x - self.x.lo) / (self.x.hi - self.x.lo),
            self.plot.y + self.plot.h * (self.y.hi - y) / (self.y.hi - self.y.lo),
        )
    }

    fn radius(&self, size: Option<f32>) -> f32 {
        match size {
            Some(s) if self.max_size > 0.0 => {
                (BUBBLE_MAX * (s.max(0.0) / self.max_size).sqrt()).max(BUBBLE_MIN)
            }
            _ => POINT_R,
        }
    }
}

/// Smallest and largest x and y over every finite point.
fn extent(series: &[ScatterSeries]) -> Option<((f32, f32), (f32, f32))> {
    let mut x = (f32::INFINITY, f32::NEG_INFINITY);
    let mut y = x;
    for s in series {
        for &(px, py) in &s.points {
            if px.is_finite() && py.is_finite() {
                x = (x.0.min(px), x.1.max(px));
                y = (y.0.min(py), y.1.max(py));
            }
        }
    }
    x.0.is_finite().then_some((x, y))
}

impl ScatterChart {
    pub fn new() -> Self {
        ScatterChart(Rc::new(Inner {
            base: WidgetBase::default(),
            series: RefCell::new(Vec::new()),
            x_title: RefCell::new(String::new()),
            y_title: RefCell::new(String::new()),
            legend: Cell::new(true),
            width: Cell::new(Sizing::Fill),
            height: Cell::new(Sizing::Fill),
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

    /// Add a series, for building.
    pub fn series(self, series: ScatterSeries) -> Self {
        self.add_series(series);
        self
    }

    /// What the x values are, shown under the x axis.
    pub fn x_title(self, title: impl Into<String>) -> Self {
        *self.0.x_title.borrow_mut() = title.into();
        self
    }

    /// What the y values are, shown above the y axis.
    pub fn y_title(self, title: impl Into<String>) -> Self {
        *self.0.y_title.borrow_mut() = title.into();
        self
    }

    /// Show the series names above the plot (default true).
    pub fn legend(self, show: bool) -> Self {
        self.0.legend.set(show);
        self
    }

    pub fn add_series(&self, series: ScatterSeries) {
        self.0.series.borrow_mut().push(series);
    }

    /// Replace the series with the same name (or add it if there is none).
    pub fn set_series(&self, series: ScatterSeries) {
        let mut all = self.0.series.borrow_mut();
        match all.iter_mut().find(|s| s.name == series.name) {
            Some(slot) => *slot = series,
            None => all.push(series),
        }
    }

    pub fn clear_series(&self) {
        self.0.series.borrow_mut().clear();
    }

    fn color_of(index: usize, series: &ScatterSeries) -> Color {
        series.color.unwrap_or_else(|| palette(index))
    }

    fn frame(&self, text: &Text) -> Frame {
        let r = self.rect();
        let font = small_font();
        let lh = text.line_height(font);
        let series = self.0.series.borrow();
        let legend = self.0.legend.get() && series.iter().any(|s| !s.name.is_empty());
        let top_row = legend || !self.0.y_title.borrow().is_empty();
        let x_title = !self.0.x_title.borrow().is_empty();

        let top = r.y + PAD + if top_row { lh + PAD } else { 0.0 } + BUBBLE_MAX / 2.0;
        let bottom = r.y + r.h - PAD - lh - 4.0 - if x_title { lh + 4.0 } else { 0.0 };
        let plot_h = (bottom - top).max(1.0);

        let ((x0, x1), (y0, y1)) = extent(&series).unwrap_or(((0.0, 1.0), (0.0, 1.0)));
        let ticks_y = (plot_h / TICK_SPACING_Y).floor().max(2.0) as usize;
        let (lo, hi, step) = nice_range(y0, y1, ticks_y);
        let y = Scale { lo, hi, step };

        let axis_w = ticks(y.lo, y.hi, y.step)
            .map(|v| text.measure(&format_value(v, y.step), font).w)
            .fold(0.0, f32::max);
        let left = r.x + PAD + axis_w + AXIS_GAP;
        let right = r.x + r.w - PAD - BUBBLE_MAX / 2.0;
        let plot_w = (right - left).max(1.0);
        let ticks_x = (plot_w / TICK_SPACING_X).floor().max(2.0) as usize;
        let (lo, hi, step) = nice_range(x0, x1, ticks_x);

        let max_size = series
            .iter()
            .flat_map(|s| (0..s.points.len()).filter_map(|i| s.size(i)))
            .fold(0.0, f32::max);
        Frame {
            plot: rect(left, top, plot_w, plot_h),
            x: Scale { lo, hi, step },
            y,
            max_size,
            top_row: top_row.then_some(r.y + PAD),
        }
    }

    fn paint_axes(&self, canvas: &mut Canvas, f: &Frame) {
        let theme = theme::current();
        let text = canvas.text();
        let font = small_font();
        let lh = text.line_height(font);
        let grid = fade(theme.border, 0.45);

        for v in ticks(f.y.lo, f.y.hi, f.y.step) {
            let y = f.at(f.x.lo, v).y.round();
            canvas.fill_rect(rect(f.plot.x, y, f.plot.w, 1.0), grid);
            let label = format_value(v, f.y.step);
            let w = text.measure(&label, font).w;
            canvas.draw_text(&label, Point::new(f.plot.x - AXIS_GAP - w, y - lh / 2.0), font, theme.text_dim);
        }
        for v in ticks(f.x.lo, f.x.hi, f.x.step) {
            let x = f.at(v, f.y.lo).x.round();
            canvas.fill_rect(rect(x, f.plot.y, 1.0, f.plot.h), grid);
            let label = format_value(v, f.x.step);
            let w = text.measure(&label, font).w;
            canvas.draw_text(&label, Point::new(x - w / 2.0, f.plot.y + f.plot.h + 4.0), font, theme.text_dim);
        }

        let x_title = self.0.x_title.borrow();
        if !x_title.is_empty() {
            let w = text.measure(&x_title, font).w;
            let at = Point::new(f.plot.x + (f.plot.w - w) / 2.0, f.plot.y + f.plot.h + 4.0 + lh + 4.0);
            canvas.draw_text(&x_title, at, font, theme.text);
        }
    }

    /// The y title on the left of the top row, the legend on its right.
    fn paint_top_row(&self, canvas: &mut Canvas, f: &Frame) {
        let Some(y) = f.top_row else { return };
        let theme = theme::current();
        let r = self.rect();
        let y_title = self.0.y_title.borrow();
        if !y_title.is_empty() {
            canvas.draw_text(&y_title, Point::new(r.x + PAD, y), small_font(), theme.text);
        }
        if !self.0.legend.get() {
            return;
        }
        let series = self.0.series.borrow();
        let items: Vec<(Color, &str)> = series
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.name.is_empty())
            .map(|(i, s)| (Self::color_of(i, s), s.name.as_str()))
            .collect();
        let width = legend_width(canvas.text(), &items);
        paint_legend(canvas, r.x + r.w - PAD - width, y, &items);
    }

    /// The point nearest to `p` within reach: `(series, point)`.
    fn point_at(&self, f: &Frame, p: Point) -> Option<(usize, usize)> {
        let mut best = None;
        let mut best_d = f32::INFINITY;
        for (si, s) in self.0.series.borrow().iter().enumerate() {
            for (pi, &(x, y)) in s.points.iter().enumerate() {
                if !(x.is_finite() && y.is_finite()) {
                    continue;
                }
                let c = f.at(x, y);
                let d = ((c.x - p.x).powi(2) + (c.y - p.y).powi(2)).sqrt();
                if d <= f.radius(s.size(pi)) + HIT && d < best_d {
                    best = Some((si, pi));
                    best_d = d;
                }
            }
        }
        best
    }

    fn paint_points(&self, canvas: &mut Canvas, f: &Frame, hovered: Option<(usize, usize)>) {
        let theme = theme::current();
        for (si, s) in self.0.series.borrow().iter().enumerate() {
            let color = Self::color_of(si, s);
            let bubbles = s.sizes.is_some();
            for (pi, &(x, y)) in s.points.iter().enumerate() {
                if !(x.is_finite() && y.is_finite()) {
                    continue;
                }
                let c = f.at(x, y);
                let r = f.radius(s.size(pi));
                if hovered == Some((si, pi)) {
                    dot(canvas, c, r + 2.5, theme.text);
                    dot(canvas, c, r + 1.0, theme.background);
                }
                dot(canvas, c, r, if bubbles { fade(color, 0.7) } else { color });
            }
        }
    }
}

impl Widget for ScatterChart {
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
        let hovered = input.mouse.and_then(|m| self.point_at(&f, m));
        canvas.with_clip(self.rect(), |canvas| {
            self.paint_axes(canvas, &f);
            self.paint_top_row(canvas, &f);
            self.paint_points(canvas, &f, hovered);
            if let (Some((si, pi)), Some(mouse)) = (hovered, input.mouse) {
                let series = self.0.series.borrow();
                let s = &series[si];
                let (x, y) = s.points[pi];
                let mut rows = Vec::new();
                if !s.name.is_empty() {
                    rows.push((Some(Self::color_of(si, s)), s.name.clone()));
                }
                let title = |t: &RefCell<String>, fallback: &str| {
                    let t = t.borrow();
                    if t.is_empty() { fallback.to_string() } else { t.clone() }
                };
                rows.push((None, format!("{}: {}", title(&self.0.x_title, "x"), format_value(x, f.x.step / 10.0))));
                rows.push((None, format!("{}: {}", title(&self.0.y_title, "y"), format_value(y, f.y.step / 10.0))));
                if let Some(size) = s.size(pi) {
                    rows.push((None, format!("size: {}", plain(size))));
                }
                paint_tip(canvas, self.rect(), mouse, &rows);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extent_skips_missing_points() {
        let series = [
            ScatterSeries::new("a", [(1.0, 5.0), (f32::NAN, 100.0)]),
            ScatterSeries::new("b", [(-3.0, 2.0)]),
        ];
        assert_eq!(extent(&series), Some(((-3.0, 1.0), (2.0, 5.0))));
        assert_eq!(extent(&[]), None);
    }

    #[test]
    fn bubble_area_follows_size() {
        let f = Frame {
            plot: rect(0.0, 0.0, 100.0, 100.0),
            x: Scale { lo: 0.0, hi: 10.0, step: 2.0 },
            y: Scale { lo: 0.0, hi: 10.0, step: 2.0 },
            max_size: 100.0,
            top_row: None,
        };
        assert_eq!(f.radius(Some(100.0)), BUBBLE_MAX);
        assert_eq!(f.radius(Some(25.0)), BUBBLE_MAX / 2.0);
        assert_eq!(f.radius(None), POINT_R);
        let p = f.at(5.0, 10.0);
        assert_eq!((p.x, p.y), (50.0, 0.0));
    }
}
