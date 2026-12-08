use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::theme;
use crate::ui::widget::{Constraints, Input, Sizing, Widget, WidgetBase};

use super::chart_kit::{
    fill_area, format_value, marker, nice_range, paint_legend, paint_tip, palette, rect,
    small_font, smooth, span, stroke_polyline, ticks, Floor, LINE_WIDTH, PAD,
};

/// Size used for `Sizing::Fit`, or when the parent offers unlimited room.
const NATURAL: Size = Size::new(400.0, 240.0);
/// Gap between the y-axis labels and the plot.
const AXIS_GAP: f32 = 8.0;
/// Roughly how many pixels apart horizontal grid lines should be.
const TICK_SPACING: f32 = 40.0;
/// Share of a category's width taken by a group of bars / a candle body.
const BAR_GROUP: f32 = 0.7;
const CANDLE_BODY: f32 = 0.6;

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
    Area(Vec<f32>),
    StackedArea(Vec<f32>),
    Candles(Vec<Candle>),
}

/// Series that pile up on each other: stacked bars, and (separately)
/// stacked areas.
#[derive(Clone, Copy, PartialEq)]
enum Pile {
    Bars,
    Areas,
}

impl Data {
    fn len(&self) -> usize {
        match self {
            Data::Candles(c) => c.len(),
            _ => self.values().map_or(0, |v| v.len()),
        }
    }

    /// The plain values, for every kind but candles.
    fn values(&self) -> Option<&[f32]> {
        match self {
            Data::Line(v) | Data::Bars(v) | Data::Stacked(v) | Data::Area(v) | Data::StackedArea(v) => Some(v),
            Data::Candles(_) => None,
        }
    }

    fn pile(&self) -> Option<Pile> {
        match self {
            Data::Stacked(_) => Some(Pile::Bars),
            Data::StackedArea(_) => Some(Pile::Areas),
            _ => None,
        }
    }

    /// Drawn as a line (with or without a fill under it).
    fn is_line(&self) -> bool {
        matches!(self, Data::Line(_) | Data::Area(_) | Data::StackedArea(_))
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

    /// A line with the area down to zero filled, fading towards zero.
    pub fn area(name: impl Into<String>, values: impl Into<Vec<f32>>) -> Self {
        Self::make(name, Data::Area(values.into()))
    }

    /// An area stacked on the other stacked areas of the chart, in the
    /// order they were added. Gaps (`NAN`) count as zero.
    pub fn stacked_area(name: impl Into<String>, values: impl Into<Vec<f32>>) -> Self {
        Self::make(name, Data::StackedArea(values.into()))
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

    /// The plain values, for every kind but candles.
    pub(super) fn values(&self) -> Option<&[f32]> {
        self.data.values()
    }

    pub(super) fn own_color(&self) -> Option<Color> {
        self.color
    }

    pub(super) fn is_filled(&self) -> bool {
        matches!(self.data, Data::Area(_) | Data::StackedArea(_))
    }

    fn make(name: impl Into<String>, data: Data) -> Self {
        Series {
            name: name.into(),
            color: None,
            data,
        }
    }
}

/// A chart of lines, areas, bars, stacked bars or areas and candlesticks,
/// in any mix, sharing one value axis. Hovering shows the values under the
/// pointer.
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
    curved: Cell<bool>,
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
            curved: Cell::new(false),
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

    /// Draw lines and areas as smooth curves instead of straight segments
    /// (default false). The curves never overshoot the values.
    pub fn curved(self, curved: bool) -> Self {
        self.0.curved.set(curved);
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
            _ => palette(index),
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
    let mut piles = Vec::new();
    for s in series {
        match &s.data {
            Data::Line(v) => v.iter().for_each(|&v| take(v)),
            Data::Bars(v) | Data::Area(v) => {
                take(0.0);
                v.iter().for_each(|&v| take(v));
            }
            Data::Stacked(_) | Data::StackedArea(_) => piles.extend(s.data.pile()),
            Data::Candles(c) => c.iter().for_each(|c| {
                take(c.high);
                take(c.low);
            }),
        }
    }
    for pile in [Pile::Bars, Pile::Areas] {
        if !piles.contains(&pile) {
            continue;
        }
        take(0.0);
        for i in 0..count {
            let (pos, neg) = stack_totals(series, i, usize::MAX, pile);
            take(pos);
            take(neg);
        }
    }
    lo.is_finite().then_some((lo, hi))
}

/// Sums of the positive and negative values at category `i` of the series
/// in `pile`, over the series before series index `before`.
fn stack_totals(series: &[Series], i: usize, before: usize, pile: Pile) -> (f32, f32) {
    let (mut pos, mut neg) = (0.0, 0.0);
    for s in series.iter().take(before) {
        if s.data.pile() != Some(pile) {
            continue;
        }
        if let Some(v) = s.data.values() {
            match v.get(i).copied().filter(|v| v.is_finite()) {
                Some(v) if v >= 0.0 => pos += v,
                Some(v) => neg += v,
                None => {}
            }
        }
    }
    (pos, neg)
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

impl Chart {
    fn frame(&self, text: &Text) -> Frame {
        let r = self.rect();
        let font = small_font();
        let lh = text.line_height(font);
        let series = self.0.series.borrow();
        let count = self.count();

        let legend = self.0.legend.get() && series.iter().any(|s| !s.name.is_empty());
        let top = r.y + PAD + if legend { lh + PAD } else { 0.0 };
        let bottom = r.y + r.h - PAD - lh - 4.0; // room for x labels
        let plot_h = (bottom - top).max(1.0);

        let tick_count = (plot_h / TICK_SPACING).floor().max(2.0) as usize;
        let (lo, hi) = value_range(&series, count).unwrap_or((0.0, 1.0));
        let (lo, hi, step) = nice_range(lo, hi, tick_count);

        // Widest y label decides where the plot starts.
        let axis_w = ticks(lo, hi, step)
            .map(|v| text.measure(&format_value(v, step), font).w)
            .fold(0.0, f32::max);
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
        let font = small_font();
        let lh = text.line_height(font);
        let grid = Color { a: 110, ..theme.border };

        for v in ticks(f.lo, f.hi, f.step) {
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
                    let (pos, neg) = stack_totals(&series, i, index, Pile::Bars);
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

    /// `points` as drawn: as they are, or smoothed with `curved`.
    fn shape(&self, points: Vec<Point>) -> Vec<Point> {
        if self.0.curved.get() {
            smooth(&points)
        } else {
            points
        }
    }

    /// The finite values of `values` as points, split where values are
    /// missing.
    fn runs(&self, f: &Frame, values: &[f32]) -> Vec<Vec<Point>> {
        let mut runs = vec![Vec::new()];
        for (i, &v) in values.iter().enumerate() {
            if v.is_finite() {
                runs.last_mut().unwrap().push(Point::new(f.center_x(i), f.y(v)));
            } else if !runs.last().unwrap().is_empty() {
                runs.push(Vec::new());
            }
        }
        runs.retain(|r| !r.is_empty());
        runs
    }

    /// The bottom and top edges of stacked area `index`, over every
    /// category.
    fn stacked_edges(&self, f: &Frame, series: &[Series], index: usize) -> (Vec<Point>, Vec<Point>) {
        let values = series[index].data.values().unwrap_or(&[]);
        let (mut bottom, mut top) = (Vec::new(), Vec::new());
        for i in 0..f.count {
            let v = values.get(i).copied().filter(|v| v.is_finite()).unwrap_or(0.0);
            let (pos, neg) = stack_totals(series, i, index, Pile::Areas);
            let base = if v >= 0.0 { pos } else { neg };
            let x = f.center_x(i);
            bottom.push(Point::new(x, f.y(base)));
            top.push(Point::new(x, f.y(base + v)));
        }
        (self.shape(bottom), self.shape(top))
    }

    /// Fills of areas and stacked areas (their lines come with the lines).
    fn paint_areas(&self, canvas: &mut Canvas, f: &Frame) {
        let series = self.0.series.borrow();
        let zero = f.y(0.0_f32.clamp(f.lo, f.hi));
        for (index, s) in series.iter().enumerate() {
            let color = self.color_of(index, s);
            match &s.data {
                Data::Area(values) => {
                    for run in self.runs(f, values) {
                        let line = self.shape(run);
                        fill_area(canvas, &line, Floor::Level(zero), color, true);
                    }
                }
                Data::StackedArea(_) => {
                    let (bottom, top) = self.stacked_edges(f, &series, index);
                    fill_area(canvas, &top, Floor::Line(&bottom), Color { a: 90, ..color }, false);
                }
                _ => {}
            }
        }
    }

    fn paint_lines(&self, canvas: &mut Canvas, f: &Frame) {
        let dots = f.cell_w() >= 14.0;
        let series = self.0.series.borrow();
        for (index, s) in series.iter().enumerate() {
            let color = self.color_of(index, s);
            match &s.data {
                Data::Line(values) | Data::Area(values) => {
                    let runs = self.runs(f, values);
                    for run in &runs {
                        stroke_polyline(canvas, &self.shape(run.clone()), LINE_WIDTH, color);
                    }
                    if dots && matches!(s.data, Data::Line(_)) {
                        for p in runs.iter().flatten() {
                            let r = rect(p.x - 3.0, p.y - 3.0, 6.0, 6.0);
                            canvas.fill_rounded_rect(r, 3.0, color);
                        }
                    }
                }
                Data::StackedArea(_) => {
                    let (_, top) = self.stacked_edges(f, &series, index);
                    stroke_polyline(canvas, &top, LINE_WIDTH, color);
                }
                _ => {}
            }
        }
    }

    fn paint_legend(&self, canvas: &mut Canvas, f: &Frame) {
        let Some(y) = f.legend_y else { return };
        let series = self.0.series.borrow();
        let items: Vec<(Color, &str)> = series
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.name.is_empty())
            .map(|(index, s)| (self.color_of(index, s), s.name.as_str()))
            .collect();
        paint_legend(canvas, self.rect().x + PAD, y, &items);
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

    /// Markers on the lines at the category under the pointer, and a box
    /// with every series' value there.
    fn paint_hover(&self, canvas: &mut Canvas, f: &Frame, mouse: Point) {
        if f.count == 0 || !f.plot.contains(mouse) {
            return;
        }
        let i = f.index_at(mouse);
        let series = self.0.series.borrow();

        for (index, s) in series.iter().enumerate() {
            let Some(v) = s.data.values().and_then(|v| v.get(i)).filter(|v| v.is_finite()) else {
                continue;
            };
            let y = match s.data {
                Data::StackedArea(_) => {
                    let (pos, neg) = stack_totals(&series, i, index, Pile::Areas);
                    f.y(if *v >= 0.0 { pos } else { neg } + v)
                }
                _ if s.data.is_line() => f.y(*v),
                _ => continue,
            };
            marker(canvas, Point::new(f.center_x(i), y), self.color_of(index, s));
        }

        let fmt = |v: f32| format_value(v, f.step / 10.0);
        let mut rows: Vec<(Option<Color>, String)> = vec![(None, self.label(i))];
        for (index, s) in series.iter().enumerate() {
            let value = match &s.data {
                Data::Candles(c) => c.get(i).map(|c| {
                    let (o, h, l, cl) = (fmt(c.open), fmt(c.high), fmt(c.low), fmt(c.close));
                    format!("O {o}  H {h}  L {l}  C {cl}")
                }),
                data => data.values().and_then(|v| v.get(i)).filter(|v| v.is_finite()).map(|&v| fmt(v)),
            };
            if let Some(value) = value {
                let line = if s.name.is_empty() { value } else { format!("{}: {value}", s.name) };
                rows.push((Some(self.color_of(index, s)), line));
            }
        }
        paint_tip(canvas, self.rect(), mouse, &rows);
    }
}

impl Widget for Chart {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let size = super::chart_kit::pick_size(self.0.width.get(), self.0.height.get(), constraints, NATURAL);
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
            self.paint_areas(canvas, &f);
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
    fn stacked_bars_sum_each_sign_separately() {
        let series = [
            Series::stacked_bars("a", [3.0, -1.0]),
            Series::stacked_bars("b", [4.0, -2.0]),
            Series::line("c", [1.0, 1.0]),
        ];
        assert_eq!(value_range(&series, 2), Some((-3.0, 7.0)));
        assert_eq!(stack_totals(&series, 0, 1, Pile::Bars), (3.0, 0.0));
    }

    #[test]
    fn stacked_areas_pile_apart_from_stacked_bars() {
        let series = [
            Series::stacked_area("a", [3.0, 1.0]),
            Series::stacked_area("b", [4.0, f32::NAN]),
            Series::stacked_bars("c", [10.0, 10.0]),
        ];
        assert_eq!(value_range(&series, 2), Some((0.0, 10.0)));
        assert_eq!(stack_totals(&series, 0, 2, Pile::Areas), (7.0, 0.0));
        assert_eq!(stack_totals(&series, 1, 3, Pile::Areas), (1.0, 0.0));
        // Areas reach down to zero.
        assert_eq!(value_range(&[Series::area("d", [5.0, 8.0])], 2), Some((0.0, 8.0)));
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
    fn set_series_replaces_by_name() {
        let chart = Chart::new().series(Series::line("a", [1.0]));
        chart.set_series(Series::line("a", [1.0, 2.0, 3.0]));
        chart.set_series(Series::bars("b", [1.0]));
        assert_eq!(chart.0.series.borrow().len(), 2);
        assert_eq!(chart.count(), 3);
    }
}


