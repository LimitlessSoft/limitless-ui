use std::cell::{Cell, RefCell};
use std::f32::consts::{FRAC_PI_2, TAU};
use std::rc::Rc;

use super::chart_kit;
use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessAction, AccessNode, AccessRole};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Sizing, Widget, WidgetBase};

use super::chart::Series;
use super::chart_kit::{
    dot, fade, fill_polygon, format_value, marker, nice_range, paint_tip, paint_toggle_legend, palette, pick_size,
    small_font, stroke_dashed, stroke_polyline, ticks, Format, LINE_WIDTH, PAD,
};

type ClickFn = Box<dyn FnMut(&RadarChart, usize, &str)>;

/// Size used for `Sizing::Fit`, or when the parent offers unlimited room.
const NATURAL: Size = Size::new(360.0, 300.0);
/// Space between the outer ring and the axis names.
const LABEL_GAP: f32 = 8.0;

/// Values on spokes around a center, one spoke per axis, each series a
/// closed shape joining its values: good for comparing a few things over
/// several qualities. `Series::area` shapes are filled, `Series::line`
/// shapes only outlined; other series kinds are drawn like lines.
/// Hovering near a spoke shows every series' value on it; clicking a
/// legend entry hides or shows its series. Dashed series
/// (`Series::dashed`) are outlined dashed.
///
/// ```ignore
/// let radar = RadarChart::new()
///     .axes(["Speed", "Power", "Range", "Comfort", "Price"])
///     .series(Series::area("Model A", [8.0, 6.0, 7.0, 5.0, 4.0]))
///     .series(Series::area("Model B", [5.0, 8.0, 6.0, 7.0, 7.0]));
/// ```
///
/// The scale starts at zero; its top is a round number above the largest
/// value unless set with `.max(..)`. Width and height: `Sizing::Fill`
/// (default), `Sizing::Fixed(px)`, or `Sizing::Fit` (360 x 300).
///
/// Cloning gives another handle to the same chart, not a copy.
#[derive(Clone)]
pub struct RadarChart(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    axes: RefCell<Vec<String>>,
    series: RefCell<Vec<Series>>,
    max: Cell<Option<f32>>,
    legend: Cell<bool>,
    width: Cell<Sizing>,
    height: Cell<Sizing>,
    /// Names of series switched off in the legend.
    hidden: RefCell<Vec<String>>,
    legend_toggles: Cell<bool>,
    circular: Cell<bool>,
    format: RefCell<Option<Format>>,
    on_click: RefCell<Option<ClickFn>>,
    last: RefCell<Option<Frame>>,
    legend_hits: RefCell<Vec<(Rect, String)>>,
}

impl Default for RadarChart {
    fn default() -> Self {
        Self::new()
    }
}

/// Where everything goes, worked out from the rect at paint time.
#[derive(Clone)]
struct Frame {
    center: Point,
    radius: f32,
    count: usize,
    hi: f32,
    step: f32,
    legend_y: Option<f32>,
}

impl Frame {
    /// Direction of spoke `i`: the first points up, the rest clockwise.
    fn angle(&self, i: usize) -> f32 {
        -FRAC_PI_2 + TAU * i as f32 / self.count as f32
    }

    /// Where value `v` sits on spoke `i`.
    fn at(&self, i: usize, v: f32) -> Point {
        let v = if v.is_finite() { v.clamp(0.0, self.hi) } else { 0.0 };
        let r = self.radius * v / self.hi;
        let a = self.angle(i);
        Point::new(self.center.x + r * a.cos(), self.center.y + r * a.sin())
    }

    /// The spoke nearest to `p`, if `p` is over the chart.
    fn spoke_at(&self, p: Point) -> Option<usize> {
        let (dx, dy) = (p.x - self.center.x, p.y - self.center.y);
        if self.count == 0 || (dx * dx + dy * dy).sqrt() > self.radius + LABEL_GAP {
            return None;
        }
        let a = (dy.atan2(dx) + FRAC_PI_2).rem_euclid(TAU);
        Some((a / (TAU / self.count as f32)).round() as usize % self.count)
    }
}

impl RadarChart {
    pub fn new() -> Self {
        RadarChart(Rc::new(Inner {
            base: WidgetBase::default(),
            axes: RefCell::new(Vec::new()),
            series: RefCell::new(Vec::new()),
            max: Cell::new(None),
            legend: Cell::new(true),
            width: Cell::new(Sizing::Fill),
            height: Cell::new(Sizing::Fill),
            hidden: RefCell::new(Vec::new()),
            legend_toggles: Cell::new(true),
            circular: Cell::new(false),
            format: RefCell::new(None),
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

    /// Names of the spokes, from the top clockwise. Value `i` of every
    /// series goes on spoke `i`.
    pub fn axes<S: Into<String>>(self, axes: impl IntoIterator<Item = S>) -> Self {
        self.set_axes(axes);
        self
    }

    /// Add a series, for building.
    pub fn series(self, series: Series) -> Self {
        self.add_series(series);
        self
    }

    /// The value at the outer ring. `None` (the default) picks a round
    /// number above the largest value.
    pub fn max(self, max: Option<f32>) -> Self {
        self.0.max.set(max.filter(|m| *m > 0.0));
        self
    }

    /// Show the series names above the chart (default true).
    pub fn legend(self, show: bool) -> Self {
        self.0.legend.set(show);
        self
    }

    /// Clicking a legend entry hides or shows its series (default true).
    pub fn legend_toggles(self, on: bool) -> Self {
        self.0.legend_toggles.set(on);
        self
    }

    /// Draw the rings as circles instead of polygons (default false).
    pub fn circular(self, on: bool) -> Self {
        self.0.circular.set(on);
        self
    }

    /// How values are written on the rings and in the hover box, e.g.
    /// `|v| format!("{v:.0}%")`.
    pub fn format(self, f: impl Fn(f32) -> String + 'static) -> Self {
        *self.0.format.borrow_mut() = Some(Rc::new(f));
        self
    }

    /// What to do when a spoke is clicked. The function gets this chart,
    /// the spoke's index and its name.
    pub fn on_click(&self, f: impl FnMut(&RadarChart, usize, &str) + 'static) {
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

    /// `v` as written on the chart; `step` decides the decimals by default.
    fn write(&self, v: f32, step: f32) -> String {
        match &*self.0.format.borrow() {
            Some(f) => f(v),
            None => format_value(v, step),
        }
    }

    fn fire_click(&self, i: usize) {
        let Some(mut f) = self.0.on_click.borrow_mut().take() else { return };
        f(self, i, &self.axis(i));
        let mut slot = self.0.on_click.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }

    pub fn set_axes<S: Into<String>>(&self, axes: impl IntoIterator<Item = S>) {
        *self.0.axes.borrow_mut() = axes.into_iter().map(Into::into).collect();
    }

    pub fn add_series(&self, series: Series) {
        self.0.series.borrow_mut().push(series);
    }

    /// Replace the series with the same name (or add it if there is none).
    pub fn set_series(&self, series: Series) {
        let mut all = self.0.series.borrow_mut();
        match all.iter_mut().find(|s| s.name() == series.name()) {
            Some(slot) => *slot = series,
            None => all.push(series),
        }
    }

    pub fn clear_series(&self) {
        self.0.series.borrow_mut().clear();
    }

    /// Number of spokes: the axis names, or the longest series.
    fn count(&self) -> usize {
        let longest = self.0.series.borrow().iter().filter_map(|s| s.values()).map(|v| v.len()).max();
        longest.unwrap_or(0).max(self.0.axes.borrow().len())
    }

    fn axis(&self, i: usize) -> String {
        self.0.axes.borrow().get(i).cloned().unwrap_or_else(|| format!("#{}", i + 1))
    }

    fn color_of(index: usize, series: &Series) -> Color {
        series.own_color().unwrap_or_else(|| palette(index))
    }

    fn frame(&self, text: &Text) -> Frame {
        let r = self.rect();
        let font = small_font();
        let lh = text.line_height(font);
        let count = self.count();
        let series = self.0.series.borrow();
        let legend = self.0.legend.get() && series.iter().any(|s| !s.name().is_empty());
        let top = r.y + PAD + if legend { lh + PAD } else { 0.0 };

        let label_w = (0..count).map(|i| text.measure(&self.axis(i), font).w).fold(0.0, f32::max);
        let room_w = r.w - 2.0 * (PAD + LABEL_GAP + label_w);
        let room_h = r.y + r.h - PAD - top - 2.0 * (LABEL_GAP + lh);
        let radius = (room_w.min(room_h) / 2.0).max(10.0);
        let center = Point::new(r.x + r.w / 2.0, (top + r.y + r.h - PAD) / 2.0);

        let largest = series
            .iter()
            .filter(|s| self.is_series_visible(s.name()))
            .filter_map(|s| s.values())
            .flatten()
            .copied()
            .filter(|v| v.is_finite())
            .fold(0.0, f32::max);
        let (hi, step) = match self.0.max.get() {
            Some(max) => (max, nice_range(0.0, max, 4).2),
            None => {
                let (_, hi, step) = nice_range(0.0, largest, 4);
                (hi, step)
            }
        };
        Frame { center, radius, count, hi, step, legend_y: legend.then_some(r.y + PAD) }
    }

    fn paint_grid(&self, canvas: &mut Canvas, f: &Frame, hovered: Option<usize>) {
        let theme = theme::current();
        let text = canvas.text();
        let font = small_font();
        let lh = text.line_height(font);
        let grid = fade(theme.border, 0.8);

        // Rings, one per scale step, and their values up the first spoke.
        let circular = self.0.circular.get();
        for v in ticks(0.0, f.hi, f.step).skip(1) {
            let mut ring: Vec<Point> = if circular {
                let r = f.radius * v / f.hi;
                (0..=72)
                    .map(|k| {
                        let a = std::f32::consts::TAU * k as f32 / 72.0;
                        Point::new(f.center.x + r * a.cos(), f.center.y + r * a.sin())
                    })
                    .collect()
            } else {
                (0..f.count).map(|i| f.at(i, v)).collect()
            };
            ring.push(ring[0]);
            stroke_polyline(canvas, &ring, 1.0, grid);
        }
        for v in ticks(0.0, f.hi, f.step).skip(1) {
            let label = self.write(v, f.step);
            let p = f.at(0, v);
            canvas.draw_text(&label, Point::new(p.x + 4.0, p.y - lh / 2.0 - 1.0), font * 0.9, theme.text_dim);
        }

        for i in 0..f.count {
            let (color, width) = if hovered == Some(i) { (theme.text_dim, 1.5) } else { (grid, 1.0) };
            canvas.stroke_line(f.center, f.at(i, f.hi), width, color);

            // The axis name just outside the ring, away from the center.
            let name = self.axis(i);
            let w = text.measure(&name, font).w;
            let a = f.angle(i);
            let (cos, sin) = (a.cos(), a.sin());
            let anchor =
                Point::new(f.center.x + (f.radius + LABEL_GAP) * cos, f.center.y + (f.radius + LABEL_GAP) * sin);
            let x = if cos > 0.3 {
                anchor.x
            } else if cos < -0.3 {
                anchor.x - w
            } else {
                anchor.x - w / 2.0
            };
            let y = if sin > 0.3 {
                anchor.y
            } else if sin < -0.3 {
                anchor.y - lh
            } else {
                anchor.y - lh / 2.0
            };
            let color = if hovered == Some(i) { theme.text } else { theme.text_dim };
            canvas.draw_text(&name, Point::new(x, y), font, color);
        }
    }

    fn paint_series(&self, canvas: &mut Canvas, f: &Frame) {
        for (index, s) in self.0.series.borrow().iter().enumerate() {
            let Some(values) = s.values() else { continue };
            if !self.is_series_visible(s.name()) {
                continue;
            }
            let color = Self::color_of(index, s);
            let corners: Vec<Point> = (0..f.count).map(|i| f.at(i, values.get(i).copied().unwrap_or(0.0))).collect();
            if s.is_filled() {
                fill_polygon(canvas, &corners, fade(color, 0.25));
            }
            let mut outline = corners.clone();
            outline.extend(corners.first().copied());
            if s.is_dashed() {
                stroke_dashed(canvas, &outline, LINE_WIDTH, color);
            } else {
                stroke_polyline(canvas, &outline, LINE_WIDTH, color);
            }
            for p in corners {
                dot(canvas, p, 2.5, color);
            }
        }
    }

    fn paint_hover(&self, canvas: &mut Canvas, f: &Frame, i: usize, mouse: Point) {
        let series = self.0.series.borrow();
        let mut rows = vec![(None, self.axis(i))];
        for (index, s) in series.iter().enumerate() {
            let Some(v) = s.values().and_then(|v| v.get(i)).filter(|v| v.is_finite()) else {
                continue;
            };
            if !self.is_series_visible(s.name()) {
                continue;
            }
            let color = Self::color_of(index, s);
            marker(canvas, f.at(i, *v), color);
            let value = self.write(*v, f.step / 10.0);
            let line = if s.name().is_empty() { value } else { format!("{}: {value}", s.name()) };
            rows.push((Some(color), line));
        }
        paint_tip(canvas, self.rect(), mouse, &rows);
    }
}

impl Widget for RadarChart {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let series = self.0.series.borrow();
        let mut lines = Vec::new();
        for s in series.iter().filter(|s| self.is_series_visible(s.name())) {
            let values = s.values().unwrap_or_default().iter().enumerate();
            let values: Vec<String> =
                values.map(|(i, &v)| format!("{} {}", self.axis(i), self.write(v, 0.1))).collect();
            lines.push(format!("{}: {}", s.name(), values.join(", ")));
        }
        let mut node = chart_kit::access_chart("Radar chart", lines);
        if self.0.on_click.borrow().is_some() {
            for i in 0..self.count() {
                node.push_part(i as u64, AccessNode::new(AccessRole::Button).name(self.axis(i)).clickable());
            }
        }
        if self.0.legend_toggles.get() {
            for (rect, name) in self.0.legend_hits.borrow().iter() {
                let i = series.iter().position(|s| s.name() == name).unwrap_or(series.len());
                let part = chart_kit::access_toggle(name, self.is_series_visible(name), *rect);
                node.push_part(1 << 32 | i as u64, part);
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
        let f = self.frame(canvas.text());
        if f.count < 3 {
            return; // a radar needs at least a triangle
        }
        let hovered = input.mouse.and_then(|m| f.spoke_at(m));
        *self.0.last.borrow_mut() = Some(f.clone());
        canvas.with_clip(self.rect(), |canvas| {
            self.paint_grid(canvas, &f, hovered);
            self.paint_series(canvas, &f);
            if let Some(y) = f.legend_y {
                let series = self.0.series.borrow();
                let items: Vec<(Color, &str, bool)> = series
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| !s.name().is_empty())
                    .map(|(i, s)| (Self::color_of(i, s), s.name(), !self.is_series_visible(s.name())))
                    .collect();
                let rects = paint_toggle_legend(canvas, self.rect().x + PAD, y, &items);
                *self.0.legend_hits.borrow_mut() =
                    rects.into_iter().zip(items.iter().map(|it| it.1.to_string())).collect();
            }
            if let (Some(i), Some(mouse)) = (hovered, input.mouse) {
                self.paint_hover(canvas, &f, i, mouse);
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
                let radar = self.clone();
                out.push(Box::new(move || radar.set_series_visible(&name, !radar.is_series_visible(&name))));
                return;
            }
        }
        let spoke = self.0.last.borrow().as_ref().and_then(|f| f.spoke_at(release));
        if let (Some(i), true) = (spoke, self.0.on_click.borrow().is_some()) {
            let radar = self.clone();
            out.push(Box::new(move || radar.fire_click(i)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(count: usize) -> Frame {
        Frame { center: Point::new(0.0, 0.0), radius: 100.0, count, hi: 10.0, step: 2.5, legend_y: None }
    }

    #[test]
    fn values_sit_on_their_spokes() {
        let f = frame(4);
        let p = f.at(0, 5.0);
        assert!(p.x.abs() < 1e-4 && (p.y + 50.0).abs() < 1e-4); // straight up
        let p = f.at(1, 20.0); // clamped to the outer ring, to the right
        assert!((p.x - 100.0).abs() < 1e-4 && p.y.abs() < 1e-4);
    }

    #[test]
    fn the_nearest_spoke_is_hovered() {
        let f = frame(4);
        assert_eq!(f.spoke_at(Point::new(5.0, -50.0)), Some(0));
        assert_eq!(f.spoke_at(Point::new(50.0, 5.0)), Some(1));
        assert_eq!(f.spoke_at(Point::new(-50.0, -40.0)), Some(3));
        assert_eq!(f.spoke_at(Point::new(500.0, 0.0)), None);
    }
}
