use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::theme;
use crate::ui::widget::{Constraints, Input, Sizing, Widget, WidgetBase};

/// Size used for `Sizing::Fit`, or when the parent offers unlimited room.
const NATURAL: Size = Size::new(400.0, 240.0);
/// Space inside the chart's edges.
const PAD: f32 = 8.0;
/// Gap between the y-axis labels and the plot.
const AXIS_GAP: f32 = 8.0;
/// Roughly how many pixels apart horizontal grid lines should be.
const TICK_SPACING: f32 = 40.0;
const LINE_WIDTH: f32 = 2.0;
const SWATCH: f32 = 10.0;
/// Share of a category's width taken by a group of bars / a candle body.
const BAR_GROUP: f32 = 0.7;
const CANDLE_BODY: f32 = 0.6;

/// Series colors, in order, for series without their own color.
const PALETTE: [u32; 6] = [0x4F7DF3, 0xF2A33A, 0x3FB68B, 0xE0457B, 0x9B6BF2, 0x2BB3C0];
const CANDLE_UP: Color = Color::rgb(0x3FB68B);
const CANDLE_DOWN: Color = Color::rgb(0xE0566B);

/// One open/high/low/close entry of a candlestick series.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Candle {
    pub open: f32,
    pub high: f32,
    pub low: f32,
    pub close: f32,
}

impl Candle {
    pub const fn new(open: f32, high: f32, low: f32, close: f32) -> Self {
        Candle { open, high, low, close }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Data {
    Line(Vec<f32>),
    Bars(Vec<f32>),
    Stacked(Vec<f32>),
    Candles(Vec<Candle>),
}

impl Data {
    fn len(&self) -> usize {
        match self {
            Data::Line(v) | Data::Bars(v) | Data::Stacked(v) => v.len(),
            Data::Candles(c) => c.len(),
        }
    }
}

/// A named set of values drawn in a `Chart`. Value `i` belongs to the
/// chart's `i`-th category (x position). `f32::NAN` leaves a gap.
#[derive(Clone, Debug, PartialEq)]
pub struct Series {
    name: String,
    color: Option<Color>,
    data: Data,
}

impl Series {
    /// Points joined by a line.
    pub fn line(name: impl Into<String>, values: impl Into<Vec<f32>>) -> Self {
        Self::make(name, Data::Line(values.into()))
    }

    /// Bars from zero. Several bar series stand side by side.
    pub fn bars(name: impl Into<String>, values: impl Into<Vec<f32>>) -> Self {
        Self::make(name, Data::Bars(values.into()))
    }

    /// Bars stacked on the other stacked series of the chart (positive
    /// values upwards, negative downwards), in the order they were added.
    pub fn stacked_bars(name: impl Into<String>, values: impl Into<Vec<f32>>) -> Self {
        Self::make(name, Data::Stacked(values.into()))
    }

    /// Candlesticks: green when the close is at or above the open, red below.
    pub fn candles(name: impl Into<String>, candles: impl Into<Vec<Candle>>) -> Self {
        Self::make(name, Data::Candles(candles.into()))
    }

    /// Draw in `color` instead of the next palette color. Candles keep the
    /// chart's up/down colors.
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    fn make(name: impl Into<String>, data: Data) -> Self {
        Series {
            name: name.into(),
            color: None,
            data,
        }
    }
}

/// A chart of lines, bars, stacked bars and candlesticks, in any mix,
/// sharing one value axis. Hovering shows the values under the pointer.
///
/// ```ignore
/// let chart = Chart::new()
///     .labels(["Jan", "Feb", "Mar"])
///     .series(Series::bars("Sales", [12.0, 18.0, 9.0]))
///     .series(Series::line("Target", [10.0, 15.0, 15.0]));
/// ```
///
/// Width and height: `Sizing::Fill` (default), `Sizing::Fixed(px)`, or
/// `Sizing::Fit` (400 x 240).
///
/// Cloning gives another handle to the same chart, not a copy.
#[derive(Clone)]
pub struct Chart(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    series: RefCell<Vec<Series>>,
    labels: RefCell<Vec<String>>,
    width: Cell<Sizing>,
    height: Cell<Sizing>,
    legend: Cell<bool>,
    candle_colors: Cell<(Color, Color)>,
}

impl Default for Chart {
    fn default() -> Self {
        Self::new()
    }
}

impl Chart {
    pub fn new() -> Self {
        Chart(Rc::new(Inner {
            base: WidgetBase::default(),
            series: RefCell::new(Vec::new()),
            labels: RefCell::new(Vec::new()),
            width: Cell::new(Sizing::Fill),
            height: Cell::new(Sizing::Fill),
            legend: Cell::new(true),
            candle_colors: Cell::new((CANDLE_UP, CANDLE_DOWN)),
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

    /// Add a series, for building: `Chart::new().series(Series::line(..))`.
    pub fn series(self, series: Series) -> Self {
        self.add_series(series);
        self
    }

    /// Names of the categories, shown under the x axis.
    pub fn labels<S: Into<String>>(self, labels: impl IntoIterator<Item = S>) -> Self {
        self.set_labels(labels);
        self
    }

    /// Show the series names above the plot (default true).
    pub fn legend(self, show: bool) -> Self {
        self.0.legend.set(show);
        self
    }

    /// Colors of rising and falling candles.
    pub fn candle_colors(self, up: Color, down: Color) -> Self {
        self.0.candle_colors.set((up, down));
        self
    }

    pub fn add_series(&self, series: Series) {
        self.0.series.borrow_mut().push(series);
    }

    /// Replace the series named `name` (or add it if there is none), e.g.
    /// to update live data.
    pub fn set_series(&self, series: Series) {
        let mut all = self.0.series.borrow_mut();
        match all.iter_mut().find(|s| s.name == series.name) {
            Some(slot) => *slot = series,
            None => all.push(series),
        }
    }

    pub fn clear_series(&self) {
        self.0.series.borrow_mut().clear();
    }

    pub fn set_labels<S: Into<String>>(&self, labels: impl IntoIterator<Item = S>) {
        *self.0.labels.borrow_mut() = labels.into_iter().map(Into::into).collect();
    }

    /// Number of categories: the longest series, or the label count.
    fn count(&self) -> usize {
        let longest = self.0.series.borrow().iter().map(|s| s.data.len()).max();
        longest.unwrap_or(0).max(self.0.labels.borrow().len())
    }

    fn color_of(&self, index: usize, series: &Series) -> Color {
        match (&series.data, series.color) {
            (Data::Candles(_), _) => self.0.candle_colors.get().0,
            (_, Some(c)) => c,
            _ => Color::rgb(PALETTE[index % PALETTE.len()]),
        }
    }

    fn label(&self, i: usize) -> String {
        self.0
            .labels
            .borrow()
            .get(i)
            .cloned()
            .unwrap_or_else(|| format!("#{}", i + 1))
    }
}

/// Smallest and largest value the series need to show. Bars include zero.
fn value_range(series: &[Series], count: usize) -> Option<(f32, f32)> {
    let mut lo = f32::INFINITY;
    let mut hi = f32::NEG_INFINITY;
    let mut take = |v: f32| {
        if v.is_finite() {
            lo = lo.min(v);
            hi = hi.max(v);
        }
    };
    let mut stacked = false;
    for s in series {
        match &s.data {
            Data::Line(v) => v.iter().for_each(|&v| take(v)),
            Data::Bars(v) => {
                take(0.0);
                v.iter().for_each(|&v| take(v));
            }
            Data::Stacked(_) => stacked = true,
            Data::Candles(c) => c.iter().for_each(|c| {
                take(c.high);
                take(c.low);
            }),
        }
    }
    if stacked {
        take(0.0);
        for i in 0..count {
            let (pos, neg) = stack_totals(series, i, usize::MAX);
            take(pos);
            take(neg);
        }
    }
    lo.is_finite().then_some((lo, hi))
}

/// Sums of the positive and negative stacked values at category `i`, over
/// the stacked series before series index `before`.
fn stack_totals(series: &[Series], i: usize, before: usize) -> (f32, f32) {
    let (mut pos, mut neg) = (0.0, 0.0);
    for s in series.iter().take(before) {
        if let Data::Stacked(v) = &s.data {
            match v.get(i).copied().filter(|v| v.is_finite()) {
                Some(v) if v >= 0.0 => pos += v,
                Some(v) => neg += v,
                None => {}
            }
        }
    }
    (pos, neg)
}

/// A round step (1, 2, 2.5 or 5 times a power of ten) splitting `range`
/// into about `ticks` parts.
fn nice_step(range: f32, ticks: usize) -> f32 {
    let raw = range / ticks.max(1) as f32;
    let mag = 10f32.powf(raw.log10().floor());
    let n = raw / mag;
    let m = if n <= 1.0 {
        1.0
    } else if n <= 2.0 {
        2.0
    } else if n <= 2.5 {
        2.5
    } else if n <= 5.0 {
        5.0
    } else {
        10.0
    };
    m * mag
}

/// Widen `(lo, hi)` to whole steps. Returns `(lo, hi, step)`.
fn nice_range(lo: f32, hi: f32, ticks: usize) -> (f32, f32, f32) {
    let (lo, hi) = if hi - lo < 1e-6 {
        (lo - 1.0, hi + 1.0)
    } else {
        (lo, hi)
    };
    let step = nice_step(hi - lo, ticks);
    ((lo / step).floor() * step, (hi / step).ceil() * step, step)
}

/// `v` with as many decimals as `step` needs, large values shortened.
fn format_value(v: f32, step: f32) -> String {
    let (v, step, suffix) = if step.abs() >= 1e6 {
        (v / 1e6, step / 1e6, "M")
    } else if step.abs() >= 1e3 {
        (v / 1e3, step / 1e3, "k")
    } else {
        (v, step, "")
    };
    let decimals = (0..6)
        .find(|&d| {
            let scaled = step * 10f32.powi(d);
            (scaled - scaled.round()).abs() < 1e-3
        })
        .unwrap_or(6) as usize;
    let v = if v.abs() < step * 1e-3 { 0.0 } else { v }; // no "-0"
    format!("{v:.decimals$}{suffix}")
}

/// Where everything goes, worked out from the rect at paint time.
struct Frame {
    plot: Rect,
    lo: f32,
    hi: f32,
    step: f32,
    count: usize,
    /// Top of the legend row, if shown.
    legend_y: Option<f32>,
}

impl Frame {
    fn y(&self, v: f32) -> f32 {
        self.plot.y + self.plot.h * (self.hi - v) / (self.hi - self.lo)
    }

    fn cell_w(&self) -> f32 {
        self.plot.w / self.count.max(1) as f32
    }

    /// The category under `p` (which must be over the plot).
    fn index_at(&self, p: Point) -> usize {
        (((p.x - self.plot.x) / self.cell_w()).max(0.0) as usize).min(self.count.saturating_sub(1))
    }

    fn center_x(&self, i: usize) -> f32 {
        self.plot.x + self.cell_w() * (i as f32 + 0.5)
    }
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(Point::new(x, y), Size::new(w.max(0.0), h.max(0.0)))
}

/// A rect between two y positions, whichever is higher.
fn span(x: f32, w: f32, y0: f32, y1: f32) -> Rect {
    rect(x, y0.min(y1), w, (y1 - y0).abs())
}

impl Chart {
    fn small_font() -> f32 {
        theme::current().font_size * 0.75
    }

    fn frame(&self, text: &Text) -> Frame {
        let r = self.rect();
        let font = Self::small_font();
        let lh = text.line_height(font);
        let series = self.0.series.borrow();
        let count = self.count();

        let legend = self.0.legend.get() && series.iter().any(|s| !s.name.is_empty());
        let top = r.y + PAD + if legend { lh + PAD } else { 0.0 };
        let bottom = r.y + r.h - PAD - lh - 4.0; // room for x labels
        let plot_h = (bottom - top).max(1.0);

        let ticks = (plot_h / TICK_SPACING).floor().max(2.0) as usize;
        let (lo, hi) = value_range(&series, count).unwrap_or((0.0, 1.0));
        let (lo, hi, step) = nice_range(lo, hi, ticks);

        // Widest y label decides where the plot starts.
        let mut axis_w: f32 = 0.0;
        let mut v = lo;
        while v <= hi + step * 0.5 {
            axis_w = axis_w.max(text.measure(&format_value(v, step), font).w);
            v += step;
        }
        let left = r.x + PAD + axis_w + AXIS_GAP;
        let right = r.x + r.w - PAD;
        Frame {
            plot: rect(left, top, (right - left).max(1.0), plot_h),
            lo,
            hi,
            step,
            count,
            legend_y: legend.then_some(r.y + PAD),
        }
    }

    fn paint_axes(&self, canvas: &mut Canvas, f: &Frame) {
        let theme = theme::current();
        let text = canvas.text();
        let font = Self::small_font();
        let lh = text.line_height(font);
        let grid = Color { a: 110, ..theme.border };

        let mut v = f.lo;
        while v <= f.hi + f.step * 0.5 {
            let y = f.y(v).round();
            canvas.fill_rect(rect(f.plot.x, y, f.plot.w, 1.0), grid);
            let label = format_value(v, f.step);
            let w = text.measure(&label, font).w;
            canvas.draw_text(
                &label,
                Point::new(f.plot.x - AXIS_GAP - w, y - lh / 2.0),
                font,
                theme.text_dim,
            );
            v += f.step;
        }
        // Zero line, stronger, when zero is inside a mixed-sign range.
        if f.lo < 0.0 && f.hi > 0.0 {
            canvas.fill_rect(rect(f.plot.x, f.y(0.0).round(), f.plot.w, 1.0), theme.border);
        }

        // Category labels, skipping some when they would overlap.
        if self.0.labels.borrow().is_empty() || f.count == 0 {
            return;
        }
        let widest = (0..f.count)
            .map(|i| text.measure(&self.label(i), font).w)
            .fold(0.0, f32::max);
        let every = ((widest + 8.0) / f.cell_w()).ceil().max(1.0) as usize;
        for i in (0..f.count).step_by(every) {
            let label = self.label(i);
            let w = text.measure(&label, font).w;
            let at = Point::new(f.center_x(i) - w / 2.0, f.plot.y + f.plot.h + 4.0);
            canvas.draw_text(&label, at, font, theme.text_dim);
        }
    }

    fn paint_bars(&self, canvas: &mut Canvas, f: &Frame) {
        let series = self.0.series.borrow();
        let grouped = series.iter().filter(|s| matches!(s.data, Data::Bars(_))).count();
        let stacked = series.iter().any(|s| matches!(s.data, Data::Stacked(_)));
        let slots = grouped + stacked as usize;
        if slots == 0 {
            return;
        }
        let group_w = f.cell_w() * BAR_GROUP;
        let slot_w = group_w / slots as f32;
        let bar_w = (slot_w * 0.85).max(1.0);
        let zero = f.y(0.0_f32.clamp(f.lo, f.hi));
        let slot_x = |i: usize, slot: usize| {
            f.center_x(i) - group_w / 2.0 + slot_w * slot as f32 + (slot_w - bar_w) / 2.0
        };

        let mut slot = 0;
        for (index, s) in series.iter().enumerate() {
            let Data::Bars(values) = &s.data else { continue };
            let color = self.color_of(index, s);
            for (i, &v) in values.iter().enumerate() {
                if v.is_finite() {
                    let r = span(slot_x(i, slot), bar_w, zero, f.y(v));
                    canvas.fill_rounded_rect(r, 2.0_f32.min(r.h / 2.0), color);
                }
            }
            slot += 1;
        }

        if stacked {
            for (index, s) in series.iter().enumerate() {
                let Data::Stacked(values) = &s.data else { continue };
                let color = self.color_of(index, s);
                for (i, &v) in values.iter().enumerate() {
                    if !v.is_finite() || v == 0.0 {
                        continue;
                    }
                    let (pos, neg) = stack_totals(&series, i, index);
                    let base = if v >= 0.0 { pos } else { neg };
                    let r = span(slot_x(i, slot), bar_w, f.y(base), f.y(base + v));
                    canvas.fill_rect(r, color);
                }
            }
        }
    }

    fn paint_candles(&self, canvas: &mut Canvas, f: &Frame) {
        let (up, down) = self.0.candle_colors.get();
        let body_w = (f.cell_w() * CANDLE_BODY).max(1.0);
        for s in self.0.series.borrow().iter() {
            let Data::Candles(candles) = &s.data else { continue };
            for (i, c) in candles.iter().enumerate() {
                if ![c.open, c.high, c.low, c.close].iter().all(|v| v.is_finite()) {
                    continue;
                }
                let color = if c.close >= c.open { up } else { down };
                let x = f.center_x(i);
                canvas.fill_rect(span(x - 0.5, 1.0, f.y(c.high), f.y(c.low)), color);
                let mut body = span(x - body_w / 2.0, body_w, f.y(c.open), f.y(c.close));
                body.h = body.h.max(1.0);
                canvas.fill_rect(body, color);
            }
        }
    }

    fn paint_lines(&self, canvas: &mut Canvas, f: &Frame) {
        let dots = f.cell_w() >= 14.0;
        for (index, s) in self.0.series.borrow().iter().enumerate() {
            let Data::Line(values) = &s.data else { continue };
            let color = self.color_of(index, s);
            let point = |i: usize| {
                let v = values[i];
                v.is_finite().then(|| Point::new(f.center_x(i), f.y(v)))
            };
            for i in 1..values.len() {
                if let (Some(a), Some(b)) = (point(i - 1), point(i)) {
                    canvas.stroke_line(a, b, LINE_WIDTH, color);
                }
            }
            if dots {
                for p in (0..values.len()).filter_map(point) {
                    let r = rect(p.x - 3.0, p.y - 3.0, 6.0, 6.0);
                    canvas.fill_rounded_rect(r, 3.0, color);
                }
            }
        }
    }

    fn paint_legend(&self, canvas: &mut Canvas, f: &Frame) {
        let Some(y) = f.legend_y else { return };
        let theme = theme::current();
        let text = canvas.text();
        let font = Self::small_font();
        let lh = text.line_height(font);
        let mut x = self.rect().x + PAD;
        for (index, s) in self.0.series.borrow().iter().enumerate() {
            if s.name.is_empty() {
                continue;
            }
            let swatch = rect(x, y + (lh - SWATCH) / 2.0, SWATCH, SWATCH);
            canvas.fill_rounded_rect(swatch, 2.0, self.color_of(index, s));
            x += SWATCH + 6.0;
            canvas.draw_text(&s.name, Point::new(x, y), font, theme.text);
            x += text.measure(&s.name, font).w + 14.0;
        }
    }

    /// Highlight of the category under the pointer, drawn under the series.
    fn paint_column(&self, canvas: &mut Canvas, f: &Frame, mouse: Point) {
        if f.count == 0 || !f.plot.contains(mouse) {
            return;
        }
        let i = f.index_at(mouse);
        let column = rect(f.plot.x + f.cell_w() * i as f32, f.plot.y, f.cell_w(), f.plot.h);
        canvas.fill_rect(column, Color { a: 60, ..theme::current().hover });
    }

    /// A box with every series' value at the pointer.
    fn paint_hover(&self, canvas: &mut Canvas, f: &Frame, mouse: Point) {
        if f.count == 0 || !f.plot.contains(mouse) {
            return;
        }
        let theme = theme::current();
        let i = f.index_at(mouse);

        let fmt = |v: f32| format_value(v, f.step / 10.0);
        let mut rows: Vec<(Option<Color>, String)> = vec![(None, self.label(i))];
        for (index, s) in self.0.series.borrow().iter().enumerate() {
            let value = match &s.data {
                Data::Line(v) | Data::Bars(v) | Data::Stacked(v) => {
                    v.get(i).filter(|v| v.is_finite()).map(|&v| fmt(v))
                }
                Data::Candles(c) => c.get(i).map(|c| {
                    let (o, h, l, cl) = (fmt(c.open), fmt(c.high), fmt(c.low), fmt(c.close));
                    format!("O {o}  H {h}  L {l}  C {cl}")
                }),
            };
            if let Some(value) = value {
                let line = if s.name.is_empty() { value } else { format!("{}: {value}", s.name) };
                rows.push((Some(self.color_of(index, s)), line));
            }
        }

        let text = canvas.text();
        let font = Self::small_font();
        let lh = text.line_height(font);
        let inner_w = rows
            .iter()
            .map(|(c, t)| text.measure(t, font).w + if c.is_some() { SWATCH + 6.0 } else { 0.0 })
            .fold(0.0, f32::max);
        let size = Size::new(inner_w + 2.0 * PAD, rows.len() as f32 * lh + 2.0 * PAD);
        // Beside the pointer, flipped to the left near the right edge.
        let r = self.rect();
        let mut x = mouse.x + 14.0;
        if x + size.w > r.x + r.w {
            x = mouse.x - 14.0 - size.w;
        }
        let y = (mouse.y - size.h / 2.0).clamp(r.y, (r.y + r.h - size.h).max(r.y));
        let tip = Rect::new(Point::new(x.max(r.x), y), size);
        canvas.fill_rounded_rect(tip, theme.radius, theme.border);
        canvas.fill_rounded_rect(tip.inset(1.0), (theme.radius - 1.0).max(0.0), theme.surface);
        for (n, (color, line)) in rows.iter().enumerate() {
            let mut at = Point::new(tip.x + PAD, tip.y + PAD + n as f32 * lh);
            if let Some(color) = color {
                let swatch = rect(at.x, at.y + (lh - SWATCH) / 2.0, SWATCH, SWATCH);
                canvas.fill_rounded_rect(swatch, 2.0, *color);
                at.x += SWATCH + 6.0;
            }
            let c = if color.is_some() { theme.text } else { theme.text_dim };
            canvas.draw_text(line, at, font, c);
        }
    }
}

impl Widget for Chart {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let pick = |sizing: Sizing, max: f32, natural: f32| match sizing {
            Sizing::Fill if max.is_finite() => max,
            Sizing::Fixed(v) => v,
            _ => natural,
        };
        let w = pick(self.0.width.get(), constraints.max.w, NATURAL.w);
        let h = pick(self.0.height.get(), constraints.max.h, NATURAL.h);
        let size = constraints.constrain(Size::new(w, h));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let f = self.frame(canvas.text());
        canvas.with_clip(self.rect(), |canvas| {
            self.paint_axes(canvas, &f);
            if let Some(mouse) = input.mouse {
                self.paint_column(canvas, &f, mouse);
            }
            self.paint_bars(canvas, &f);
            self.paint_candles(canvas, &f);
            self.paint_lines(canvas, &f);
            self.paint_legend(canvas, &f);
            if let Some(mouse) = input.mouse {
                self.paint_hover(canvas, &f, mouse);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_are_widened_to_round_steps() {
        assert_eq!(nice_range(3.0, 97.0, 5), (0.0, 100.0, 20.0));
        assert_eq!(nice_range(-12.0, 7.0, 4), (-15.0, 10.0, 5.0));
        // A flat series still gets a range.
        let (lo, hi, _) = nice_range(5.0, 5.0, 4);
        assert!(lo < 5.0 && hi > 5.0);
    }

    #[test]
    fn stacked_bars_sum_each_sign_separately() {
        let series = [
            Series::stacked_bars("a", [3.0, -1.0]),
            Series::stacked_bars("b", [4.0, -2.0]),
            Series::line("c", [1.0, 1.0]),
        ];
        assert_eq!(value_range(&series, 2), Some((-3.0, 7.0)));
        assert_eq!(stack_totals(&series, 0, 1), (3.0, 0.0));
    }

    #[test]
    fn bars_include_zero_and_candles_their_extremes() {
        let series = [
            Series::bars("a", [5.0, 6.0]),
            Series::candles("b", [Candle::new(7.0, 9.0, 4.0, 8.0)]),
        ];
        assert_eq!(value_range(&series, 2), Some((0.0, 9.0)));
        assert_eq!(value_range(&[], 0), None);
    }

    #[test]
    fn values_get_the_decimals_their_step_needs() {
        assert_eq!(format_value(20.0, 10.0), "20");
        assert_eq!(format_value(2.5, 2.5), "2.5");
        assert_eq!(format_value(0.25, 0.05), "0.25");
        assert_eq!(format_value(15000.0, 5000.0), "15k");
        assert_eq!(format_value(-0.00001, 1.0), "0");
    }

    #[test]
    fn set_series_replaces_by_name() {
        let chart = Chart::new().series(Series::line("a", [1.0]));
        chart.set_series(Series::line("a", [1.0, 2.0, 3.0]));
        chart.set_series(Series::bars("b", [1.0]));
        assert_eq!(chart.0.series.borrow().len(), 2);
        assert_eq!(chart.count(), 3);
    }
}


