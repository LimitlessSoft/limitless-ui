use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::chart_kit;
use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::AccessNode;
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Sizing, Widget, WidgetBase};

use super::chart_kit::{
    dot, draw_marker, fade, legend_width, paint_tip, paint_toggle_legend, palette, pick_size, plain, rect, small_font,
    stroke_dashed, AxisOpts, Format, Marker, Scale, PAD,
};

type ClickFn = Box<dyn FnMut(&ScatterChart, &ScatterHit)>;

/// What was clicked in a `ScatterChart` (see `ScatterChart::on_click`).
#[derive(Clone, Debug, PartialEq)]
pub struct ScatterHit {
    /// Index of the series (in the order added) and its name.
    pub series: usize,
    pub name: String,
    /// Index of the point in its series, and its values.
    pub index: usize,
    pub x: f32,
    pub y: f32,
}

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
    marker: Marker,
    trend: bool,
}

impl ScatterSeries {
    pub fn new(name: impl Into<String>, points: impl IntoIterator<Item = (f32, f32)>) -> Self {
        ScatterSeries {
            name: name.into(),
            color: None,
            points: points.into_iter().collect(),
            sizes: None,
            marker: Marker::Auto,
            trend: false,
        }
    }

    /// The shape of the points (default circles).
    pub fn marker(mut self, marker: Marker) -> Self {
        self.marker = marker;
        self
    }

    /// Draw the straight line that best fits the points (least squares),
    /// dashed, in the series' color (default false).
    pub fn trend_line(mut self, on: bool) -> Self {
        self.trend = on;
        self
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
/// series sizes for a bubble chart. Hovering a point shows its values;
/// clicking a legend entry hides or shows its series. Axes can have fixed
/// ends (`.x_range`, `.y_range`), a log scale and their own formats.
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
    x_axis: RefCell<AxisOpts>,
    y_axis: RefCell<AxisOpts>,
    /// Names of series switched off in the legend.
    hidden: RefCell<Vec<String>>,
    legend_toggles: Cell<bool>,
    on_click: RefCell<Option<ClickFn>>,
    last: RefCell<Option<Frame>>,
    legend_hits: RefCell<Vec<(Rect, String)>>,
}

impl Default for ScatterChart {
    fn default() -> Self {
        Self::new()
    }
}

/// Where everything goes, worked out from the rect at paint time.
#[derive(Clone)]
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
        Point::new(self.plot.x + self.plot.w * self.x.t(x), self.plot.y + self.plot.h * (1.0 - self.y.t(y)))
    }

    fn radius(&self, size: Option<f32>) -> f32 {
        match size {
            Some(s) if self.max_size > 0.0 => (BUBBLE_MAX * (s.max(0.0) / self.max_size).sqrt()).max(BUBBLE_MIN),
            _ => POINT_R,
        }
    }
}

/// The least squares line through `points`: `(slope, intercept)`.
fn fit_line(points: &[(f32, f32)]) -> Option<(f32, f32)> {
    let pts: Vec<(f32, f32)> = points.iter().copied().filter(|(x, y)| x.is_finite() && y.is_finite()).collect();
    let n = pts.len() as f32;
    if pts.len() < 2 {
        return None;
    }
    let (mx, my) = (pts.iter().map(|p| p.0).sum::<f32>() / n, pts.iter().map(|p| p.1).sum::<f32>() / n);
    let sxx: f32 = pts.iter().map(|p| (p.0 - mx).powi(2)).sum();
    if sxx <= 0.0 {
        return None;
    }
    let sxy: f32 = pts.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let slope = sxy / sxx;
    Some((slope, my - slope * mx))
}

/// Smallest and largest x and y over every finite point.
fn extent<'a>(series: impl IntoIterator<Item = &'a ScatterSeries>) -> Option<((f32, f32), (f32, f32))> {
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
            x_axis: RefCell::new(AxisOpts::default()),
            y_axis: RefCell::new(AxisOpts::default()),
            hidden: RefCell::new(Vec::new()),
            legend_toggles: Cell::new(true),
            on_click: RefCell::new(None),
            last: RefCell::new(None),
            legend_hits: RefCell::new(Vec::new()),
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

    /// Fixed ends of the x axis (default: fitted to the data).
    pub fn x_range(self, min: f32, max: f32) -> Self {
        let mut axis = self.0.x_axis.borrow_mut();
        (axis.min, axis.max) = (Some(min), Some(max));
        drop(axis);
        self
    }

    /// Fixed ends of the y axis (default: fitted to the data).
    pub fn y_range(self, min: f32, max: f32) -> Self {
        let mut axis = self.0.y_axis.borrow_mut();
        (axis.min, axis.max) = (Some(min), Some(max));
        drop(axis);
        self
    }

    /// A logarithmic x axis (default false), e.g. for incomes.
    pub fn x_log(self, log: bool) -> Self {
        self.0.x_axis.borrow_mut().log = log;
        self
    }

    /// A logarithmic y axis (default false).
    pub fn y_log(self, log: bool) -> Self {
        self.0.y_axis.borrow_mut().log = log;
        self
    }

    /// How x values are written on the axis and in the hover box.
    pub fn x_format(self, f: impl Fn(f32) -> String + 'static) -> Self {
        self.0.x_axis.borrow_mut().format = Some(Rc::new(f));
        self
    }

    /// How y values are written on the axis and in the hover box.
    pub fn y_format(self, f: impl Fn(f32) -> String + 'static) -> Self {
        self.0.y_axis.borrow_mut().format = Some(Rc::new(f));
        self
    }

    /// Clicking a legend entry hides or shows its series (default true).
    pub fn legend_toggles(self, on: bool) -> Self {
        self.0.legend_toggles.set(on);
        self
    }

    /// What to do when a point is clicked. The function gets this chart
    /// and the point.
    pub fn on_click(&self, f: impl FnMut(&ScatterChart, &ScatterHit) + 'static) {
        *self.0.on_click.borrow_mut() = Some(Box::new(f));
    }

    /// Show or hide the series named `name` (as clicking its legend entry does).
    pub fn set_series_visible(&self, name: &str, visible: bool) {
        let mut hidden = self.0.hidden.borrow_mut();
        hidden.retain(|n| n != name);
        if !visible {
            hidden.push(name.to_string());
        }
    }

    pub fn is_series_visible(&self, name: &str) -> bool {
        !self.0.hidden.borrow().iter().any(|n| n == name)
    }

    fn format(&self, x: bool) -> Option<Format> {
        let axis = if x { &self.0.x_axis } else { &self.0.y_axis };
        axis.borrow().format.clone()
    }

    fn fire_click(&self, hit: &ScatterHit) {
        let Some(mut f) = self.0.on_click.borrow_mut().take() else { return };
        f(self, hit);
        let mut slot = self.0.on_click.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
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

        let shown = series.iter().filter(|s| self.is_series_visible(&s.name));
        let (xs, ys) = match extent(shown) {
            Some((x, y)) => (Some(x), Some(y)),
            None => (None, None),
        };
        let ticks_y = (plot_h / TICK_SPACING_Y).floor().max(2.0) as usize;
        let y = Scale::fit(ys, ticks_y, &self.0.y_axis.borrow());
        let y_format = self.format(false);

        let axis_w =
            y.ticks().iter().map(|&v| text.measure(&y.label(v, y_format.as_ref()), font).w).fold(0.0, f32::max);
        let left = r.x + PAD + axis_w + AXIS_GAP;
        let right = r.x + r.w - PAD - BUBBLE_MAX / 2.0;
        let plot_w = (right - left).max(1.0);
        let ticks_x = (plot_w / TICK_SPACING_X).floor().max(2.0) as usize;
        let x = Scale::fit(xs, ticks_x, &self.0.x_axis.borrow());

        let max_size = series.iter().flat_map(|s| (0..s.points.len()).filter_map(|i| s.size(i))).fold(0.0, f32::max);
        Frame { plot: rect(left, top, plot_w, plot_h), x, y, max_size, top_row: top_row.then_some(r.y + PAD) }
    }

    fn paint_axes(&self, canvas: &mut Canvas, f: &Frame) {
        let theme = theme::current();
        let text = canvas.text();
        let font = small_font();
        let lh = text.line_height(font);
        let grid = fade(theme.border, 0.45);

        let (x_format, y_format) = (self.format(true), self.format(false));
        for v in f.y.ticks() {
            let y = f.at(f.x.lo, v).y.round();
            canvas.fill_rect(rect(f.plot.x, y, f.plot.w, 1.0), grid);
            let label = f.y.label(v, y_format.as_ref());
            let w = text.measure(&label, font).w;
            canvas.draw_text(&label, Point::new(f.plot.x - AXIS_GAP - w, y - lh / 2.0), font, theme.text_dim);
        }
        for v in f.x.ticks() {
            let x = f.at(v, f.y.lo).x.round();
            canvas.fill_rect(rect(x, f.plot.y, 1.0, f.plot.h), grid);
            let label = f.x.label(v, x_format.as_ref());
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
        let items: Vec<(Color, &str, bool)> = series
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.name.is_empty())
            .map(|(i, s)| (Self::color_of(i, s), s.name.as_str(), !self.is_series_visible(&s.name)))
            .collect();
        let plain_items: Vec<(Color, &str)> = items.iter().map(|(c, n, _)| (*c, *n)).collect();
        let width = legend_width(canvas.text(), &plain_items);
        let rects = paint_toggle_legend(canvas, r.x + r.w - PAD - width, y, &items);
        *self.0.legend_hits.borrow_mut() = rects.into_iter().zip(items.iter().map(|it| it.1.to_string())).collect();
    }

    /// The point nearest to `p` within reach: `(series, point)`.
    fn point_at(&self, f: &Frame, p: Point) -> Option<(usize, usize)> {
        let mut best = None;
        let mut best_d = f32::INFINITY;
        for (si, s) in self.0.series.borrow().iter().enumerate() {
            if !self.is_series_visible(&s.name) {
                continue;
            }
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
            if !self.is_series_visible(&s.name) {
                continue;
            }
            let color = Self::color_of(si, s);
            let bubbles = s.sizes.is_some();
            if let Some((slope, intercept)) = s.trend.then(|| fit_line(&s.points)).flatten() {
                // Across the plot, in data units, sampled so log axes bend it right.
                let line: Vec<Point> = (0..=32)
                    .map(|k| {
                        let x = f.x.at(k as f32 / 32.0);
                        f.at(x, slope * x + intercept)
                    })
                    .collect();
                canvas.with_clip(f.plot, |canvas| stroke_dashed(canvas, &line, 1.5, color));
            }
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
                let fill = if bubbles { fade(color, 0.7) } else { color };
                draw_marker(canvas, c, r, s.marker, fill);
            }
        }
    }
}

impl Widget for ScatterChart {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let series = self.0.series.borrow();
        let title = |title: &str, other: &str| if title.is_empty() { other.to_string() } else { title.to_string() };
        let names = [title(&self.0.x_title.borrow(), "x"), title(&self.0.y_title.borrow(), "y")];
        let mut lines = Vec::new();
        for s in series.iter().filter(|s| self.is_series_visible(&s.name)) {
            let range = |x: bool, values: Vec<f32>| {
                let format = self.format(x);
                let write = |v: f32| format.as_ref().map_or_else(|| plain(v), |f| f(v));
                let known = values.iter().copied().filter(|v| v.is_finite());
                let (lo, hi) = known.fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
                format!("{} {} to {}", names[usize::from(!x)], write(lo), write(hi))
            };
            let mut line = format!("{}: {} points", s.name, s.points.len());
            if s.points.iter().any(|p| p.0.is_finite() && p.1.is_finite()) {
                line.push_str(&format!(", {}", range(true, s.points.iter().map(|p| p.0).collect())));
                line.push_str(&format!(", {}", range(false, s.points.iter().map(|p| p.1).collect())));
            }
            lines.push(line);
        }
        let mut node = chart_kit::access_chart("Scatter chart", lines);
        if self.0.legend_toggles.get() {
            for (rect, name) in self.0.legend_hits.borrow().iter() {
                let i = series.iter().position(|s| s.name == *name).unwrap_or(series.len());
                node.push_part(i as u64, chart_kit::access_toggle(name, self.is_series_visible(name), *rect));
            }
        }
        Some(node)
    }

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let size = pick_size(self.0.width.get(), self.0.height.get(), constraints, NATURAL);
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let f = self.frame(canvas.text());
        let hovered = input.mouse.and_then(|m| self.point_at(&f, m));
        *self.0.last.borrow_mut() = Some(f.clone());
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
                    if t.is_empty() {
                        fallback.to_string()
                    } else {
                        t.clone()
                    }
                };
                let (fx, fy) = (self.format(true), self.format(false));
                rows.push((None, format!("{}: {}", title(&self.0.x_title, "x"), f.x.value(x, fx.as_ref()))));
                rows.push((None, format!("{}: {}", title(&self.0.y_title, "y"), f.y.value(y, fy.as_ref()))));
                if let Some(size) = s.size(pi) {
                    rows.push((None, format!("size: {}", plain(size))));
                }
                paint_tip(canvas, self.rect(), mouse, &rows);
            }
        });
    }

    fn click(&self, _press: Point, release: Point, out: &mut Vec<Action>) {
        if !self.rect().contains(release) {
            return;
        }
        if self.0.legend_toggles.get() {
            let hit = self.0.legend_hits.borrow().iter().find(|(r, _)| r.contains(release)).map(|h| h.1.clone());
            if let Some(name) = hit {
                let chart = self.clone();
                out.push(Box::new(move || chart.set_series_visible(&name, !chart.is_series_visible(&name))));
                return;
            }
        }
        if self.0.on_click.borrow().is_none() {
            return;
        }
        let Some(f) = self.0.last.borrow().clone() else { return };
        if let Some((si, pi)) = self.point_at(&f, release) {
            let series = self.0.series.borrow();
            let (x, y) = series[si].points[pi];
            let hit = ScatterHit { series: si, name: series[si].name.clone(), index: pi, x, y };
            let chart = self.clone();
            out.push(Box::new(move || chart.fire_click(&hit)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extent_skips_missing_points() {
        let series = [ScatterSeries::new("a", [(1.0, 5.0), (f32::NAN, 100.0)]), ScatterSeries::new("b", [(-3.0, 2.0)])];
        assert_eq!(extent(&series), Some(((-3.0, 1.0), (2.0, 5.0))));
        assert_eq!(extent(&[]), None);
    }

    #[test]
    fn trend_lines_fit_the_points() {
        let (slope, intercept) = fit_line(&[(0.0, 1.0), (1.0, 3.0), (2.0, 5.0), (f32::NAN, 9.0)]).unwrap();
        assert!((slope - 2.0).abs() < 1e-5 && (intercept - 1.0).abs() < 1e-5);
        assert_eq!(fit_line(&[(1.0, 1.0), (1.0, 2.0)]), None);
    }

    #[test]
    fn bubble_area_follows_size() {
        let f = Frame {
            plot: rect(0.0, 0.0, 100.0, 100.0),
            x: Scale::linear(0.0, 10.0, 2.0),
            y: Scale::linear(0.0, 10.0, 2.0),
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
