use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use super::chart_kit;
use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::AccessNode;
use crate::ui::animation::FrameClock;
use crate::ui::animation::{ease_out, request_frame};
use crate::ui::finger;
use crate::ui::theme;
use crate::ui::widget::{on_drag_release, Action, Constraints, DragFn, Input, Sizing, Widget, WidgetBase};

pub use super::chart_kit::Marker;
use super::chart_kit::{
    draw_marker, draw_pill, fade, fill_area, lerp, marker, paint_tip, paint_toggle_legend, palette, pill_size, plain,
    rect, small_font, smooth, span, stepped, stroke_dashed, stroke_polyline, AxisOpts, Floor, Format, Scale,
    LINE_WIDTH, PAD,
};

/// Size used for `Sizing::Fit`, or when the parent offers unlimited room.
const NATURAL: Size = Size::new(400.0, 240.0);
/// Gap between the axis labels and the plot.
const AXIS_GAP: f32 = 8.0;
/// Roughly how many pixels apart value grid lines should be, up and down
/// and (for horizontal charts) across.
const TICK_SPACING: f32 = 40.0;
const TICK_SPACING_X: f32 = 70.0;
/// Share of a category's width taken by a group of bars / a candle body.
const BAR_GROUP: f32 = 0.7;
const CANDLE_BODY: f32 = 0.6;
/// How long data changes glide, with `.animated(true)`.
const ANIMATION: Duration = Duration::from_millis(450);
/// Radius of a marker on a line point.
const POINT_R: f32 = 3.0;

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

/// How stacked series pile up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StackMode {
    /// Values pile up as they are.
    #[default]
    Normal,
    /// Every category is scaled to 100%: each series shows its share.
    Percent,
}

/// What was clicked in a `Chart` (see `Chart::on_click`).
#[derive(Clone, Debug, PartialEq)]
pub struct ChartHit {
    /// Index of the series, in the order added.
    pub series: usize,
    /// Name of the series.
    pub name: String,
    /// The category (x position) and its label.
    pub index: usize,
    pub label: String,
    /// The series' value there (a candle's close).
    pub value: f32,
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

    fn values_mut(&mut self) -> Option<&mut Vec<f32>> {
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

    /// This data part of the way (`t`, 0..=1) from `from`. Values missing
    /// in `from` start at zero; missing values here stay missing.
    fn blend(&self, from: Option<&Data>, t: f32) -> Data {
        let mut out = self.clone();
        if let Data::Candles(candles) = &mut out {
            let old = match from {
                Some(Data::Candles(c)) => c.as_slice(),
                _ => &[],
            };
            for (i, c) in candles.iter_mut().enumerate() {
                let o = old.get(i).copied().unwrap_or(Candle::new(c.open, c.open, c.open, c.open));
                *c = Candle::new(
                    lerp(o.open, c.open, t),
                    lerp(o.high, c.high, t),
                    lerp(o.low, c.low, t),
                    lerp(o.close, c.close, t),
                );
            }
            return out;
        }
        let old = from.and_then(Data::values).unwrap_or(&[]);
        if let Some(values) = out.values_mut() {
            for (i, v) in values.iter_mut().enumerate() {
                if v.is_finite() {
                    let o = old.get(i).copied().filter(|o| o.is_finite()).unwrap_or(0.0);
                    *v = lerp(o, *v, t);
                }
            }
        }
        out
    }
}

/// A named set of values drawn in a `Chart`. Value `i` belongs to the
/// chart's `i`-th category (x position). `f32::NAN` leaves a gap.
#[derive(Clone, Debug, PartialEq)]
pub struct Series {
    name: String,
    color: Option<Color>,
    data: Data,
    right: bool,
    dashed: bool,
    step: bool,
    marker: Marker,
    line_width: Option<f32>,
    /// Switched off in the legend (only set on a chart's working copy).
    hidden: bool,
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

    /// Measure this series on a second value axis, on the right of the
    /// plot (default false). Stacked series always use the left axis.
    pub fn right_axis(mut self, right: bool) -> Self {
        self.right = right;
        self
    }

    /// Draw the line dashed (default false), e.g. for a forecast.
    pub fn dashed(mut self, dashed: bool) -> Self {
        self.dashed = dashed;
        self
    }

    /// Draw the line as steps (default false): each value holds until
    /// halfway to the next, then jumps.
    pub fn step(mut self, step: bool) -> Self {
        self.step = step;
        self
    }

    /// How the points of a line are marked (default `Marker::Auto`).
    pub fn marker(mut self, marker: Marker) -> Self {
        self.marker = marker;
        self
    }

    /// Thickness of the line (default 2).
    pub fn line_width(mut self, px: f32) -> Self {
        self.line_width = Some(px.max(0.5));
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

    pub(super) fn is_dashed(&self) -> bool {
        self.dashed
    }

    fn make(name: impl Into<String>, data: Data) -> Self {
        Series {
            name: name.into(),
            color: None,
            data,
            right: false,
            dashed: false,
            step: false,
            marker: Marker::Auto,
            line_width: None,
            hidden: false,
        }
    }

    /// Whether this series is measured on the right axis.
    fn on_right(&self) -> bool {
        self.right && self.data.pile().is_none()
    }
}

/// A line, band or note drawn over a `Chart`'s data.
#[derive(Clone, Debug, PartialEq)]
enum Reference {
    Line { value: f32, label: String },
    Band { lo: f32, hi: f32, label: String },
    Note { index: usize, value: f32, text: String },
}

type ClickFn = Box<dyn FnMut(&Chart, &ChartHit)>;

/// A chart of lines, areas, bars, stacked bars or areas and candlesticks,
/// in any mix, sharing one value axis (or two, with `Series::right_axis`).
/// Hovering shows the values under the pointer; clicking a legend entry
/// hides or shows its series.
///
/// ```ignore
/// let chart = Chart::new()
///     .labels(["Jan", "Feb", "Mar"])
///     .series(Series::bars("Sales", [12.0, 18.0, 9.0]))
///     .series(Series::line("Target", [10.0, 15.0, 15.0]).dashed(true))
///     .reference_line(14.0, "Average")
///     .y_format(|v| format!("${v:.0}k"));
/// chart.on_click(|_, hit| println!("{} in {}: {}", hit.name, hit.label, hit.value));
/// ```
///
/// Other options: `.horizontal(true)` lays the categories down the side
/// (bars grow to the right), `.stack_mode(StackMode::Percent)` makes
/// stacked series 100% stacked, `.log_scale(true)`, `.y_min/.y_max`,
/// `.data_labels(true)`, `.crosshair(true)`, `.zoomable(true)` (wheel to
/// zoom the categories, drag to pan) and `.animated(true)` (data glides to
/// new values).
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
    /// Names of series switched off.
    hidden: RefCell<Vec<String>>,
    legend_toggles: Cell<bool>,
    horizontal: Cell<bool>,
    stack_mode: Cell<StackMode>,
    y_axis: RefCell<AxisOpts>,
    y2_axis: RefCell<AxisOpts>,
    references: RefCell<Vec<Reference>>,
    data_labels: Cell<bool>,
    crosshair: Cell<bool>,
    tooltip: Cell<bool>,
    zoomable: Cell<bool>,
    /// Shown categories while zoomed: first (fractional) and how many.
    window: Cell<Option<(f32, f32)>>,
    animated: Cell<bool>,
    /// When the current glide started, and what it glides from.
    animation: Cell<Option<Instant>>,
    from: RefCell<Vec<Series>>,
    painted: Cell<bool>,
    on_click: RefCell<Option<ClickFn>>,
    /// The last frame painted and the legend entries' rects, for clicks.
    last: RefCell<Option<Frame>>,
    legend_hits: RefCell<Vec<(Rect, String)>>,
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
            hidden: RefCell::new(Vec::new()),
            legend_toggles: Cell::new(true),
            horizontal: Cell::new(false),
            stack_mode: Cell::new(StackMode::Normal),
            y_axis: RefCell::new(AxisOpts::default()),
            y2_axis: RefCell::new(AxisOpts::default()),
            references: RefCell::new(Vec::new()),
            data_labels: Cell::new(false),
            crosshair: Cell::new(false),
            tooltip: Cell::new(true),
            zoomable: Cell::new(false),
            window: Cell::new(None),
            animated: Cell::new(false),
            animation: Cell::new(None),
            from: RefCell::new(Vec::new()),
            painted: Cell::new(false),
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

    /// Clicking a legend entry hides or shows its series (default true).
    pub fn legend_toggles(self, on: bool) -> Self {
        self.0.legend_toggles.set(on);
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

    /// Lay the categories down the left side and the values across
    /// (default false): bars grow to the right. Areas are drawn as lines.
    pub fn horizontal(self, horizontal: bool) -> Self {
        self.0.horizontal.set(horizontal);
        self
    }

    /// How stacked series pile up (default `StackMode::Normal`).
    pub fn stack_mode(self, mode: StackMode) -> Self {
        self.set_stack_mode(mode);
        self
    }

    /// How value axis labels, hover values and data labels are written,
    /// e.g. `|v| format!("${v:.0}")`.
    pub fn y_format(self, f: impl Fn(f32) -> String + 'static) -> Self {
        self.0.y_axis.borrow_mut().format = Some(Rc::new(f));
        self
    }

    /// The same for the right axis.
    pub fn y2_format(self, f: impl Fn(f32) -> String + 'static) -> Self {
        self.0.y2_axis.borrow_mut().format = Some(Rc::new(f));
        self
    }

    /// About how many steps the value axis is split into (default: one
    /// per 40 px).
    pub fn y_ticks(self, ticks: usize) -> Self {
        self.0.y_axis.borrow_mut().ticks = Some(ticks.max(1));
        self.0.y2_axis.borrow_mut().ticks = Some(ticks.max(1));
        self
    }

    /// The value at the bottom of the axis (default: fitted to the data).
    pub fn y_min(self, min: f32) -> Self {
        self.0.y_axis.borrow_mut().min = Some(min);
        self
    }

    /// The value at the top of the axis (default: fitted to the data).
    pub fn y_max(self, max: f32) -> Self {
        self.0.y_axis.borrow_mut().max = Some(max);
        self
    }

    /// Fixed ends of the right axis.
    pub fn y2_range(self, min: f32, max: f32) -> Self {
        let mut axis = self.0.y2_axis.borrow_mut();
        axis.min = Some(min);
        axis.max = Some(max);
        drop(axis);
        self
    }

    /// A logarithmic value axis (default false): every power of ten is
    /// equally far apart. Values at or below zero sit at the bottom.
    pub fn log_scale(self, log: bool) -> Self {
        self.0.y_axis.borrow_mut().log = log;
        self
    }

    /// A dashed line across the plot at `value`, with `label` at its end.
    pub fn reference_line(self, value: f32, label: impl Into<String>) -> Self {
        self.add_reference(Reference::Line { value, label: label.into() });
        self
    }

    /// A shaded band across the plot from `lo` to `hi`, e.g. a normal range.
    pub fn reference_band(self, lo: f32, hi: f32, label: impl Into<String>) -> Self {
        let (lo, hi) = (lo.min(hi), lo.max(hi));
        self.add_reference(Reference::Band { lo, hi, label: label.into() });
        self
    }

    /// A note pinned to `value` at category `index`, e.g. "Launch".
    pub fn annotation(self, index: usize, value: f32, text: impl Into<String>) -> Self {
        self.add_reference(Reference::Note { index, value, text: text.into() });
        self
    }

    /// Write each bar's value at its end, and each line point's value
    /// above it (default false).
    pub fn data_labels(self, show: bool) -> Self {
        self.0.data_labels.set(show);
        self
    }

    /// Dashed guide lines through the pointer, with the value under it
    /// on the axis (default false).
    pub fn crosshair(self, show: bool) -> Self {
        self.0.crosshair.set(show);
        self
    }

    /// Show the box with every series' value under the pointer (default true).
    pub fn tooltip(self, show: bool) -> Self {
        self.0.tooltip.set(show);
        self
    }

    /// Zoom into the categories with the mouse wheel and drag to pan
    /// (default false).
    pub fn zoomable(self, on: bool) -> Self {
        self.0.zoomable.set(on);
        self
    }

    /// Glide to new values when the data changes, and grow in when first
    /// shown (default false).
    pub fn animated(self, on: bool) -> Self {
        self.0.animated.set(on);
        self
    }

    /// What to do when a bar or point is clicked. The function gets this
    /// chart and what was hit: the bar under the pointer, or the series
    /// whose value is nearest at the clicked category.
    pub fn on_click(&self, f: impl FnMut(&Chart, &ChartHit) + 'static) {
        *self.0.on_click.borrow_mut() = Some(Box::new(f));
    }

    pub fn add_series(&self, series: Series) {
        let before = self.snapshot();
        self.0.series.borrow_mut().push(series);
        self.glide_from(before);
    }

    /// Replace the series named `name` (or add it if there is none), e.g.
    /// to update live data.
    pub fn set_series(&self, series: Series) {
        let before = self.snapshot();
        let mut all = self.0.series.borrow_mut();
        match all.iter_mut().find(|s| s.name == series.name) {
            Some(slot) => *slot = series,
            None => all.push(series),
        }
        drop(all);
        self.glide_from(before);
    }

    pub fn clear_series(&self) {
        self.0.series.borrow_mut().clear();
    }

    pub fn set_labels<S: Into<String>>(&self, labels: impl IntoIterator<Item = S>) {
        *self.0.labels.borrow_mut() = labels.into_iter().map(Into::into).collect();
    }

    pub fn set_stack_mode(&self, mode: StackMode) {
        let before = self.snapshot();
        self.0.stack_mode.set(mode);
        self.glide_from(before);
    }

    /// Show or hide the series named `name` (as clicking its legend entry does).
    pub fn set_series_visible(&self, name: &str, visible: bool) {
        if self.is_series_visible(name) == visible {
            return;
        }
        let before = self.snapshot();
        let mut hidden = self.0.hidden.borrow_mut();
        if visible {
            hidden.retain(|n| n != name);
        } else {
            hidden.push(name.to_string());
        }
        drop(hidden);
        self.glide_from(before);
    }

    pub fn is_series_visible(&self, name: &str) -> bool {
        !self.0.hidden.borrow().iter().any(|n| n == name)
    }

    /// Show only categories `first..first + count` (with `.zoomable(true)`).
    pub fn set_window(&self, first: usize, count: usize) {
        self.0.window.set(Some((first as f32, count.max(1) as f32)));
    }

    /// The categories shown while zoomed: first (fractional) and how many.
    pub fn window(&self) -> Option<(f32, f32)> {
        self.0.window.get()
    }

    /// Show every category again.
    pub fn reset_zoom(&self) {
        self.0.window.set(None);
    }

    fn add_reference(&self, r: Reference) {
        self.0.references.borrow_mut().push(r);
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
        self.0.labels.borrow().get(i).cloned().unwrap_or_else(|| format!("#{}", i + 1))
    }

    /// The series as they should end up: hidden ones flattened to zero,
    /// stacks turned into shares in percent mode.
    fn target(&self) -> Vec<Series> {
        let hidden = self.0.hidden.borrow();
        let mut view = self.0.series.borrow().clone();
        for s in &mut view {
            if hidden.contains(&s.name) {
                s.hidden = true;
                if let Some(values) = s.data.values_mut() {
                    values.iter_mut().filter(|v| v.is_finite()).for_each(|v| *v = 0.0);
                }
            }
        }
        if self.0.stack_mode.get() == StackMode::Percent {
            to_percent(&mut view);
        }
        view
    }

    /// The series as drawn right now (part of the way there while gliding).
    fn view(&self) -> Vec<Series> {
        let target = self.target();
        let Some(start) = self.0.animation.get() else { return target };
        let t = start.frame_elapsed().as_secs_f32() / ANIMATION.as_secs_f32();
        if t >= 1.0 {
            self.0.animation.set(None);
            return target;
        }
        request_frame();
        let t = ease_out(t);
        let from = self.0.from.borrow();
        target
            .into_iter()
            .map(|mut s| {
                let old = from.iter().find(|f| f.name == s.name);
                s.data = s.data.blend(old.map(|o| &o.data), t);
                // Shrinks away (or grows back) before it is left out.
                s.hidden = s.hidden && old.is_none_or(|o| o.hidden);
                s
            })
            .collect()
    }

    /// What is on screen, to glide from after a change (if animated).
    fn snapshot(&self) -> Option<Vec<Series>> {
        (self.0.animated.get() && self.0.painted.get()).then(|| self.view())
    }

    fn glide_from(&self, before: Option<Vec<Series>>) {
        if let Some(before) = before {
            *self.0.from.borrow_mut() = before;
            self.0.animation.set(Some(crate::ui::animation::now()));
        }
    }

    fn toggle_series(&self, name: &str) {
        self.set_series_visible(name, !self.is_series_visible(name));
    }

    fn axis_format(&self, right: bool) -> Option<Format> {
        let axis = if right { &self.0.y2_axis } else { &self.0.y_axis };
        axis.borrow().format.clone()
    }
}

/// Scale every stacked value to its share (in percent) of its category's
/// pile.
fn to_percent(series: &mut [Series]) {
    let count = series.iter().map(|s| s.data.len()).max().unwrap_or(0);
    for pile in [Pile::Bars, Pile::Areas] {
        for i in 0..count {
            let total: f32 = series
                .iter()
                .filter(|s| s.data.pile() == Some(pile))
                .filter_map(|s| s.data.values()?.get(i).copied())
                .filter(|v| v.is_finite())
                .map(f32::abs)
                .sum();
            for s in series.iter_mut().filter(|s| s.data.pile() == Some(pile)) {
                if let Some(v) = s.data.values_mut().and_then(|v| v.get_mut(i)) {
                    if v.is_finite() {
                        *v = if total > 0.0 { *v / total * 100.0 } else { 0.0 };
                    }
                }
            }
        }
    }
}

/// Smallest and largest value the series need to show. Bars include zero.
/// `side`: only series on the right axis (`Some(true)`), on the left
/// (`Some(false)`), or all. Hidden series are left out.
fn value_range(series: &[Series], count: usize, side: Option<bool>) -> Option<(f32, f32)> {
    let mut lo = f32::INFINITY;
    let mut hi = f32::NEG_INFINITY;
    let mut take = |v: f32| {
        if v.is_finite() {
            lo = lo.min(v);
            hi = hi.max(v);
        }
    };
    let mut piles = Vec::new();
    for s in series.iter().filter(|s| !s.hidden) {
        if side.is_some_and(|right| s.on_right() != right) {
            continue;
        }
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
        if s.data.pile() != Some(pile) || s.hidden {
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
///
/// Positions are worked out along two axes: the category axis (x, or y
/// for horizontal charts) and the value axis (the other one). Lines are
/// shaped with points `(category px, value px)` and turned onto the
/// screen with `screen`.
#[derive(Clone, Debug)]
struct Frame {
    plot: Rect,
    y: Scale,
    y2: Option<Scale>,
    /// Number of categories, the first one shown (fractional) and how
    /// many are shown.
    total: usize,
    start: f32,
    len: f32,
    horizontal: bool,
    /// Top of the legend row, if shown.
    legend_y: Option<f32>,
}

impl Frame {
    fn scale(&self, right: bool) -> &Scale {
        match (&self.y2, right) {
            (Some(s), true) => s,
            _ => &self.y,
        }
    }

    /// Position of `v` along the value axis.
    fn val(&self, v: f32, right: bool) -> f32 {
        let t = self.scale(right).t(v);
        if self.horizontal {
            self.plot.x + self.plot.w * t
        } else {
            self.plot.y + self.plot.h * (1.0 - t)
        }
    }

    /// Start and length of the category axis on screen.
    fn cat_axis(&self) -> (f32, f32) {
        if self.horizontal {
            (self.plot.y, self.plot.h)
        } else {
            (self.plot.x, self.plot.w)
        }
    }

    fn cell(&self) -> f32 {
        self.cat_axis().1 / self.len.max(1e-3)
    }

    /// Position of category `i`'s middle along the category axis.
    fn center(&self, i: usize) -> f32 {
        self.cat_axis().0 + self.cell() * (i as f32 + 0.5 - self.start)
    }

    fn visible(&self, i: usize) -> bool {
        (i + 1) as f32 > self.start && (i as f32) < self.start + self.len
    }

    /// `(category px, value px)` on the screen.
    fn screen(&self, p: Point) -> Point {
        if self.horizontal {
            Point::new(p.y, p.x)
        } else {
            p
        }
    }

    /// A rect across the category axis from `c0`, `w` wide, between two
    /// value positions.
    fn bar(&self, c0: f32, w: f32, v0: f32, v1: f32) -> Rect {
        if self.horizontal {
            rect(v0.min(v1), c0, (v1 - v0).abs(), w)
        } else {
            span(c0, w, v0, v1)
        }
    }

    /// How far along the category axis `p` is (0..1 over the plot).
    fn along(&self, p: Point) -> f32 {
        let (start, len) = self.cat_axis();
        let at = if self.horizontal { p.y } else { p.x };
        (at - start) / len.max(1.0)
    }

    /// The category under `p`, if `p` is over the plot.
    fn index_at(&self, p: Point) -> Option<usize> {
        if self.total == 0 || !self.plot.contains(p) {
            return None;
        }
        let i = (self.start + self.along(p) * self.len).floor().max(0.0) as usize;
        Some(i.min(self.total - 1))
    }
}

impl Chart {
    /// The categories shown: first (fractional) and how many.
    fn shown_window(&self, total: usize) -> (f32, f32) {
        let n = total.max(1) as f32;
        match self.0.window.get() {
            Some((start, len)) if self.0.zoomable.get() => {
                let len = len.clamp(1.0_f32.min(n), n);
                (start.clamp(0.0, n - len), len)
            }
            _ => (0.0, n),
        }
    }

    /// Values the reference lines and bands need on the axis.
    fn reference_values(&self) -> Vec<f32> {
        let mut out = Vec::new();
        for r in self.0.references.borrow().iter() {
            match r {
                Reference::Line { value, .. } | Reference::Note { value, .. } => out.push(*value),
                Reference::Band { lo, hi, .. } => out.extend([*lo, *hi]),
            }
        }
        out
    }

    fn frame(&self, text: &Text, view: &[Series]) -> Frame {
        let r = self.rect();
        let font = small_font();
        let lh = text.line_height(font);
        let total = self.count();
        let (start, len) = self.shown_window(total);
        let horizontal = self.0.horizontal.get();

        let legend = self.0.legend.get() && view.iter().any(|s| !s.name.is_empty());
        let top = r.y + PAD + if legend { lh + PAD } else { 0.0 };
        let bottom = r.y + r.h - PAD - lh - 4.0; // room for x labels
        let plot_h = (bottom - top).max(1.0);

        let has_right = !horizontal && view.iter().any(|s| s.on_right() && !s.hidden);
        let mut left_range = value_range(view, total, has_right.then_some(false));
        for v in self.reference_values().into_iter().filter(|v| v.is_finite()) {
            left_range = Some(match left_range {
                Some((lo, hi)) => (lo.min(v), hi.max(v)),
                None => (v, v),
            });
        }
        let y_axis = self.0.y_axis.borrow();
        let y_format = y_axis.format.clone();
        let label_w = |s: &Scale, f: &Option<Format>| {
            s.ticks().iter().map(|&v| text.measure(&s.label(v, f.as_ref()), font).w).fold(0.0, f32::max)
        };

        let legend_y = legend.then_some(r.y + PAD);
        if horizontal {
            let cat_w = if self.0.labels.borrow().is_empty() {
                0.0
            } else {
                (0..total).map(|i| text.measure(&self.label(i), font).w).fold(0.0, f32::max)
            };
            let left = r.x + PAD + cat_w + if cat_w > 0.0 { AXIS_GAP } else { 0.0 };
            let guess = (r.x + r.w - PAD - left).max(1.0);
            let y = Scale::fit(left_range, (guess / TICK_SPACING_X).floor().max(2.0) as usize, &y_axis);
            // Room for half of the last value label past the plot.
            let right = r.x + r.w - PAD - label_w(&y, &y_format) / 2.0;
            return Frame {
                plot: rect(left, top, (right - left).max(1.0), plot_h),
                y,
                y2: None,
                total,
                start,
                len,
                horizontal,
                legend_y,
            };
        }

        let ticks = (plot_h / TICK_SPACING).floor().max(2.0) as usize;
        let y = Scale::fit(left_range, ticks, &y_axis);
        let y2 = has_right.then(|| {
            let range = value_range(view, total, Some(true));
            Scale::fit(range, ticks, &self.0.y2_axis.borrow())
        });
        // Widest value label decides where the plot starts (and ends).
        let left = r.x + PAD + label_w(&y, &y_format) + AXIS_GAP;
        let y2_w = y2.as_ref().map_or(0.0, |s| label_w(s, &self.axis_format(true)) + AXIS_GAP);
        let right = r.x + r.w - PAD - y2_w;
        Frame { plot: rect(left, top, (right - left).max(1.0), plot_h), y, y2, total, start, len, horizontal, legend_y }
    }

    fn paint_axes(&self, canvas: &mut Canvas, f: &Frame) {
        let theme = theme::current();
        let text = canvas.text();
        let font = small_font();
        let lh = text.line_height(font);
        let grid = Color { a: 110, ..theme.border };
        let format = self.axis_format(false);
        let p = f.plot;

        for v in f.y.ticks() {
            let at = f.val(v, false).round();
            let label = f.y.label(v, format.as_ref());
            let w = text.measure(&label, font).w;
            if f.horizontal {
                canvas.fill_rect(rect(at, p.y, 1.0, p.h), grid);
                canvas.draw_text(&label, Point::new(at - w / 2.0, p.y + p.h + 4.0), font, theme.text_dim);
            } else {
                canvas.fill_rect(rect(p.x, at, p.w, 1.0), grid);
                canvas.draw_text(&label, Point::new(p.x - AXIS_GAP - w, at - lh / 2.0), font, theme.text_dim);
            }
        }
        if let Some(y2) = &f.y2 {
            let format = self.axis_format(true);
            for v in y2.ticks() {
                let at = f.val(v, true).round();
                let label = y2.label(v, format.as_ref());
                canvas.fill_rect(rect(p.x + p.w, at, 4.0, 1.0), grid);
                canvas.draw_text(&label, Point::new(p.x + p.w + AXIS_GAP, at - lh / 2.0), font, theme.text_dim);
            }
        }
        // Zero line, stronger, when zero is inside a mixed-sign range.
        if !f.y.log && f.y.lo < 0.0 && f.y.hi > 0.0 {
            let at = f.val(0.0, false).round();
            let line = if f.horizontal { rect(at, p.y, 1.0, p.h) } else { rect(p.x, at, p.w, 1.0) };
            canvas.fill_rect(line, theme.border);
        }

        // Category labels, skipping some when they would overlap.
        if self.0.labels.borrow().is_empty() || f.total == 0 {
            return;
        }
        let needed = if f.horizontal {
            lh + 2.0
        } else {
            (0..f.total).map(|i| text.measure(&self.label(i), font).w).fold(0.0, f32::max) + 8.0
        };
        let every = (needed / f.cell()).ceil().max(1.0) as usize;
        for i in (0..f.total).step_by(every).filter(|&i| f.visible(i)) {
            let label = self.label(i);
            let w = text.measure(&label, font).w;
            let at = if f.horizontal {
                Point::new(p.x - AXIS_GAP - w, f.center(i) - lh / 2.0)
            } else {
                Point::new(f.center(i) - w / 2.0, p.y + p.h + 4.0)
            };
            canvas.draw_text(&label, at, font, theme.text_dim);
        }
    }

    /// Every bar: `(series index, category, rect, stacked)`.
    fn bars(&self, f: &Frame, view: &[Series]) -> Vec<(usize, usize, Rect, bool)> {
        let grouped = view.iter().filter(|s| matches!(s.data, Data::Bars(_)) && !s.hidden).count();
        let stacked = view.iter().any(|s| matches!(s.data, Data::Stacked(_)) && !s.hidden);
        let slots = grouped + stacked as usize;
        let mut out = Vec::new();
        if slots == 0 {
            return out;
        }
        let group_w = f.cell() * BAR_GROUP;
        let slot_w = group_w / slots as f32;
        let bar_w = (slot_w * 0.85).max(1.0);
        let slot_at =
            |i: usize, slot: usize| f.center(i) - group_w / 2.0 + slot_w * slot as f32 + (slot_w - bar_w) / 2.0;

        let mut slot = 0;
        for (index, s) in view.iter().enumerate() {
            let Data::Bars(values) = &s.data else { continue };
            if s.hidden {
                continue;
            }
            let right = s.on_right();
            let base = f.val(f.scale(right).base(), right);
            for (i, &v) in values.iter().enumerate() {
                if v.is_finite() {
                    out.push((index, i, f.bar(slot_at(i, slot), bar_w, base, f.val(v, right)), false));
                }
            }
            slot += 1;
        }
        if stacked {
            for (index, s) in view.iter().enumerate() {
                let Data::Stacked(values) = &s.data else { continue };
                if s.hidden {
                    continue;
                }
                for (i, &v) in values.iter().enumerate() {
                    if !v.is_finite() || v == 0.0 {
                        continue;
                    }
                    let (pos, neg) = stack_totals(view, i, index, Pile::Bars);
                    let base = if v >= 0.0 { pos } else { neg };
                    let r = f.bar(slot_at(i, slot), bar_w, f.val(base, false), f.val(base + v, false));
                    out.push((index, i, r, true));
                }
            }
        }
        out
    }

    fn paint_bars(&self, canvas: &mut Canvas, f: &Frame, view: &[Series], hovered: Option<usize>) {
        for (index, i, r, stacked) in self.bars(f, view) {
            let color = self.color_of(index, &view[index]);
            // The hovered category stands out a little.
            let color = if hovered.is_some_and(|h| h != i) { fade(color, 0.85) } else { color };
            if stacked {
                canvas.fill_rect(r, color);
            } else {
                canvas.fill_rounded_rect(r, 2.0_f32.min(r.h.min(r.w) / 2.0), color);
            }
        }
    }

    fn paint_candles(&self, canvas: &mut Canvas, f: &Frame, view: &[Series]) {
        let (up, down) = self.0.candle_colors.get();
        let body_w = (f.cell() * CANDLE_BODY).max(1.0);
        for s in view.iter().filter(|s| !s.hidden) {
            let Data::Candles(candles) = &s.data else { continue };
            let right = s.on_right();
            for (i, c) in candles.iter().enumerate() {
                if ![c.open, c.high, c.low, c.close].iter().all(|v| v.is_finite()) || !f.visible(i) {
                    continue;
                }
                let color = if c.close >= c.open { up } else { down };
                let x = f.center(i);
                canvas.fill_rect(f.bar(x - 0.5, 1.0, f.val(c.high, right), f.val(c.low, right)), color);
                let (o, cl) = (f.val(c.open, right), f.val(c.close, right));
                let (o, cl) = if (o - cl).abs() < 1.0 { (o - 0.5, o + 0.5) } else { (o, cl) };
                canvas.fill_rect(f.bar(x - body_w / 2.0, body_w, o, cl), color);
            }
        }
    }

    /// `points` as drawn: as they are, as steps, or smoothed with `curved`.
    fn shape(&self, s: &Series, points: Vec<Point>) -> Vec<Point> {
        if s.step {
            stepped(&points)
        } else if self.0.curved.get() {
            smooth(&points)
        } else {
            points
        }
    }

    /// The finite values of `values` as `(category px, value px)` points,
    /// split where values are missing.
    fn runs(&self, f: &Frame, values: &[f32], right: bool) -> Vec<Vec<Point>> {
        let mut runs = vec![Vec::new()];
        for (i, &v) in values.iter().enumerate() {
            if v.is_finite() {
                runs.last_mut().unwrap().push(Point::new(f.center(i), f.val(v, right)));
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
        for i in 0..f.total {
            let v = values.get(i).copied().filter(|v| v.is_finite()).unwrap_or(0.0);
            let (pos, neg) = stack_totals(series, i, index, Pile::Areas);
            let base = if v >= 0.0 { pos } else { neg };
            let x = f.center(i);
            bottom.push(Point::new(x, f.val(base, false)));
            top.push(Point::new(x, f.val(base + v, false)));
        }
        let s = &series[index];
        (self.shape(s, bottom), self.shape(s, top))
    }

    /// Fills of areas and stacked areas (their lines come with the lines).
    fn paint_areas(&self, canvas: &mut Canvas, f: &Frame, view: &[Series]) {
        if f.horizontal {
            return;
        }
        for (index, s) in view.iter().enumerate().filter(|(_, s)| !s.hidden) {
            let color = self.color_of(index, s);
            match &s.data {
                Data::Area(values) => {
                    let right = s.on_right();
                    let zero = f.val(f.scale(right).base(), right);
                    for run in self.runs(f, values, right) {
                        let line = self.shape(s, run);
                        fill_area(canvas, &line, Floor::Level(zero), color, true);
                    }
                }
                Data::StackedArea(_) => {
                    let (bottom, top) = self.stacked_edges(f, view, index);
                    fill_area(canvas, &top, Floor::Line(&bottom), Color { a: 90, ..color }, false);
                }
                _ => {}
            }
        }
    }

    fn stroke(&self, canvas: &mut Canvas, f: &Frame, s: &Series, line: &[Point], color: Color) {
        let points: Vec<Point> = line.iter().map(|&p| f.screen(p)).collect();
        let width = s.line_width.unwrap_or(LINE_WIDTH);
        if s.dashed {
            stroke_dashed(canvas, &points, width, color);
        } else {
            stroke_polyline(canvas, &points, width, color);
        }
    }

    /// The marker drawn on each point of `s`, if any.
    fn marker_of(&self, f: &Frame, s: &Series) -> Option<Marker> {
        match s.marker {
            Marker::Auto => (matches!(s.data, Data::Line(_)) && f.cell() >= 14.0).then_some(Marker::Circle),
            Marker::None => None,
            m => Some(m),
        }
    }

    fn paint_lines(&self, canvas: &mut Canvas, f: &Frame, view: &[Series]) {
        for (index, s) in view.iter().enumerate().filter(|(_, s)| !s.hidden) {
            let color = self.color_of(index, s);
            match &s.data {
                Data::Line(values) | Data::Area(values) => {
                    let runs = self.runs(f, values, s.on_right());
                    for run in &runs {
                        self.stroke(canvas, f, s, &self.shape(s, run.clone()), color);
                    }
                    if let Some(shape) = self.marker_of(f, s) {
                        for p in runs.iter().flatten() {
                            draw_marker(canvas, f.screen(*p), POINT_R, shape, color);
                        }
                    }
                }
                Data::StackedArea(_) => {
                    let (_, top) = self.stacked_edges(f, view, index);
                    self.stroke(canvas, f, s, &top, color);
                }
                _ => {}
            }
        }
    }

    /// Text for a data label of value `v` of series `s`.
    fn data_label(&self, s: &Series, v: f32) -> String {
        if s.data.pile().is_some() && self.0.stack_mode.get() == StackMode::Percent {
            return format!("{:.0}%", v);
        }
        match self.axis_format(s.on_right()) {
            Some(format) => format(v),
            None => plain(v),
        }
    }

    fn paint_data_labels(&self, canvas: &mut Canvas, f: &Frame, view: &[Series]) {
        if !self.0.data_labels.get() {
            return;
        }
        let theme = theme::current();
        let text = canvas.text();
        let font = small_font();
        let lh = text.line_height(font);
        for (index, i, r, stacked) in self.bars(f, view) {
            let s = &view[index];
            let Some(v) = s.data.values().and_then(|v| v.get(i)).copied() else { continue };
            let label = self.data_label(s, v);
            let w = text.measure(&label, font).w;
            let at = if stacked {
                // Inside the segment, when it fits.
                if r.w < w + 4.0 || r.h < lh {
                    continue;
                }
                Point::new(r.x + (r.w - w) / 2.0, r.y + (r.h - lh) / 2.0)
            } else if f.horizontal {
                let x = if v >= 0.0 { r.x + r.w + 4.0 } else { r.x - 4.0 - w };
                Point::new(x, r.y + (r.h - lh) / 2.0)
            } else {
                let y = if v >= 0.0 { r.y - lh - 1.0 } else { r.y + r.h + 1.0 };
                Point::new(r.x + (r.w - w) / 2.0, y)
            };
            let color = if stacked { Color::rgb(0xFFFFFF) } else { theme.text };
            canvas.draw_text(&label, at, font, color);
        }
        for s in view.iter().filter(|s| !s.hidden && matches!(s.data, Data::Line(_))) {
            let Some(values) = s.data.values() else { continue };
            for (i, &v) in values.iter().enumerate().filter(|(_, v)| v.is_finite()) {
                let label = self.data_label(s, v);
                let w = text.measure(&label, font).w;
                let p = f.screen(Point::new(f.center(i), f.val(v, s.on_right())));
                let at = if f.horizontal {
                    Point::new(p.x + 6.0, p.y - lh - 2.0)
                } else {
                    Point::new(p.x - w / 2.0, p.y - lh - 5.0)
                };
                canvas.draw_text(&label, at, font, theme.text_dim);
            }
        }
    }

    /// Reference bands, under the data.
    fn paint_bands(&self, canvas: &mut Canvas, f: &Frame) {
        let theme = theme::current();
        let font = small_font();
        for r in self.0.references.borrow().iter() {
            let Reference::Band { lo, hi, label } = r else { continue };
            let (a, b) = (f.val(*lo, false), f.val(*hi, false));
            let band = if f.horizontal {
                rect(a.min(b), f.plot.y, (b - a).abs(), f.plot.h)
            } else {
                rect(f.plot.x, a.min(b), f.plot.w, (b - a).abs())
            };
            canvas.fill_rect(band, fade(theme.accent, 0.12));
            canvas.draw_text(label, Point::new(band.x + 4.0, band.y + 2.0), font, theme.text_dim);
        }
    }

    /// Reference lines and notes, over the data.
    fn paint_references(&self, canvas: &mut Canvas, f: &Frame) {
        let theme = theme::current();
        let text = canvas.text();
        let font = small_font();
        let lh = text.line_height(font);
        for r in self.0.references.borrow().iter() {
            match r {
                Reference::Line { value, label } => {
                    let at = f.val(*value, false);
                    let p = f.plot;
                    let w = text.measure(label, font).w;
                    if f.horizontal {
                        stroke_dashed(canvas, &[Point::new(at, p.y), Point::new(at, p.y + p.h)], 1.0, theme.text_dim);
                        canvas.draw_text(label, Point::new(at + 4.0, p.y), font, theme.text_dim);
                    } else {
                        stroke_dashed(canvas, &[Point::new(p.x, at), Point::new(p.x + p.w, at)], 1.0, theme.text_dim);
                        canvas.draw_text(label, Point::new(p.x + p.w - w - 2.0, at - lh - 1.0), font, theme.text_dim);
                    }
                }
                Reference::Note { index, value, text: note } => {
                    if *index >= f.total || !f.visible(*index) {
                        continue;
                    }
                    let p = f.screen(Point::new(f.center(*index), f.val(*value, false)));
                    let pill_h = pill_size(text, note).h;
                    let top = (p.y - 14.0 - pill_h).max(f.plot.y);
                    canvas.stroke_line(p, Point::new(p.x, top + pill_h), 1.0, theme.text_dim);
                    marker(canvas, p, theme.text);
                    draw_pill(canvas, note, Point::new(p.x, top + pill_h / 2.0), theme.text, theme.background);
                }
                Reference::Band { .. } => {}
            }
        }
    }

    fn paint_legend(&self, canvas: &mut Canvas, f: &Frame) {
        let Some(y) = f.legend_y else { return };
        let series = self.0.series.borrow();
        let items: Vec<(Color, &str, bool)> = series
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.name.is_empty())
            .map(|(index, s)| (self.color_of(index, s), s.name.as_str(), !self.is_series_visible(&s.name)))
            .collect();
        let rects = paint_toggle_legend(canvas, self.rect().x + PAD, y, &items);
        *self.0.legend_hits.borrow_mut() =
            rects.into_iter().zip(items.iter().map(|(_, name, _)| name.to_string())).collect();
    }

    /// Highlight of the category under the pointer, drawn under the series.
    fn paint_column(&self, canvas: &mut Canvas, f: &Frame, i: usize) {
        let (c, w) = (f.center(i) - f.cell() / 2.0, f.cell());
        let p = f.plot;
        let column = if f.horizontal { rect(p.x, c, p.w, w) } else { rect(c, p.y, w, p.h) };
        canvas.with_clip(p, |canvas| canvas.fill_rect(column, Color { a: 60, ..theme::current().hover }));
    }

    /// Dashed lines through the pointer, and the value there on the axis.
    fn paint_crosshair(&self, canvas: &mut Canvas, f: &Frame, i: usize, mouse: Point) {
        let theme = theme::current();
        let p = f.plot;
        let guide = fade(theme.text_dim, 0.8);
        let c = f.center(i);
        let t = if f.horizontal { (mouse.x - p.x) / p.w } else { 1.0 - (mouse.y - p.y) / p.h };
        let label = f.y.value(f.y.at(t), self.axis_format(false).as_ref());
        let size = pill_size(canvas.text(), &label);
        if f.horizontal {
            stroke_dashed(canvas, &[Point::new(p.x, c), Point::new(p.x + p.w, c)], 1.0, guide);
            stroke_dashed(canvas, &[Point::new(mouse.x, p.y), Point::new(mouse.x, p.y + p.h)], 1.0, guide);
            draw_pill(
                canvas,
                &label,
                Point::new(mouse.x, p.y + p.h + size.h / 2.0 + 1.0),
                theme.text,
                theme.background,
            );
        } else {
            stroke_dashed(canvas, &[Point::new(c, p.y), Point::new(c, p.y + p.h)], 1.0, guide);
            stroke_dashed(canvas, &[Point::new(p.x, mouse.y), Point::new(p.x + p.w, mouse.y)], 1.0, guide);
            let x = (p.x - size.w / 2.0 - 2.0).max(self.rect().x + size.w / 2.0);
            draw_pill(canvas, &label, Point::new(x, mouse.y), theme.text, theme.background);
        }
    }

    /// Markers on the lines at category `i`, and a box with every series'
    /// value there.
    fn paint_hover(&self, canvas: &mut Canvas, f: &Frame, view: &[Series], i: usize, mouse: Point) {
        for (index, s) in view.iter().enumerate().filter(|(_, s)| !s.hidden) {
            let Some(v) = s.data.values().and_then(|v| v.get(i)).filter(|v| v.is_finite()) else {
                continue;
            };
            let val = match s.data {
                Data::StackedArea(_) => {
                    let (pos, neg) = stack_totals(view, i, index, Pile::Areas);
                    f.val(if *v >= 0.0 { pos } else { neg } + v, false)
                }
                _ if s.data.is_line() => f.val(*v, s.on_right()),
                _ => continue,
            };
            marker(canvas, f.screen(Point::new(f.center(i), val)), self.color_of(index, s));
        }
        if !self.0.tooltip.get() {
            return;
        }

        // Values as given (not as animated), with shares in percent mode.
        let series = self.0.series.borrow();
        let shares = (self.0.stack_mode.get() == StackMode::Percent).then(|| self.target());
        let mut rows: Vec<(Option<Color>, String)> = vec![(None, self.label(i))];
        let (mut stacked, mut total) = (0, 0.0);
        for (index, s) in series.iter().enumerate() {
            if !self.is_series_visible(&s.name) {
                continue;
            }
            let format = self.axis_format(s.on_right());
            let scale = f.scale(s.on_right());
            let fmt = |v: f32| scale.value(v, format.as_ref());
            let value = match &s.data {
                Data::Candles(c) => c.get(i).map(|c| {
                    let (o, h, l, cl) = (fmt(c.open), fmt(c.high), fmt(c.low), fmt(c.close));
                    format!("O {o}  H {h}  L {l}  C {cl}")
                }),
                data => data.values().and_then(|v| v.get(i)).filter(|v| v.is_finite()).map(|&v| {
                    if matches!(data, Data::Stacked(_)) {
                        stacked += 1;
                        total += v;
                    }
                    let share = shares
                        .as_ref()
                        .filter(|_| data.pile().is_some())
                        .and_then(|t| t[index].data.values().and_then(|v| v.get(i)).copied());
                    match share {
                        Some(p) => format!("{} ({p:.0}%)", fmt(v)),
                        None => fmt(v),
                    }
                }),
            };
            if let Some(value) = value {
                let line = if s.name.is_empty() { value } else { format!("{}: {value}", s.name) };
                rows.push((Some(self.color_of(index, s)), line));
            }
        }
        if stacked >= 2 {
            rows.push((None, format!("Total: {}", f.y.value(total, self.axis_format(false).as_ref()))));
        }
        drop(series);
        paint_tip(canvas, self.rect(), mouse, &rows);
    }

    /// What is at `p` (on the last painted frame), for `on_click`.
    fn hit_at(&self, p: Point) -> Option<ChartHit> {
        let f = self.0.last.borrow().clone()?;
        let i = f.index_at(p)?;
        let view = self.target();
        let series = self.0.series.borrow();
        let raw = |index: usize| -> Option<f32> {
            match &series[index].data {
                Data::Candles(c) => c.get(i).map(|c| c.close),
                d => d.values()?.get(i).copied(),
            }
            .filter(|v| v.is_finite())
        };
        let hit = self
            .bars(&f, &view)
            .into_iter()
            .find(|(_, bi, r, _)| *bi == i && r.contains(p))
            .map(|(index, ..)| index)
            .or_else(|| {
                // The series whose value at `i` is nearest the pointer.
                let at = if f.horizontal { p.x } else { p.y };
                let mut best: Option<(usize, f32)> = None;
                for (index, s) in view.iter().enumerate().filter(|(_, s)| !s.hidden) {
                    let v = match &s.data {
                        Data::Candles(c) => c.get(i).map(|c| c.close),
                        Data::StackedArea(v) | Data::Stacked(v) => v.get(i).map(|&v| {
                            let (pos, neg) = stack_totals(&view, i, index, s.data.pile().unwrap());
                            if v >= 0.0 {
                                pos + v
                            } else {
                                neg + v
                            }
                        }),
                        d => d.values().and_then(|v| v.get(i).copied()),
                    };
                    let Some(v) = v.filter(|v| v.is_finite()) else { continue };
                    let d = (f.val(v, s.on_right()) - at).abs();
                    if best.is_none_or(|(_, bd)| d < bd) {
                        best = Some((index, d));
                    }
                }
                best.map(|(index, _)| index)
            })?;
        Some(ChartHit { series: hit, name: series[hit].name.clone(), index: i, label: self.label(i), value: raw(hit)? })
    }

    fn fire_click(&self, hit: &ChartHit) {
        // Take the handler out while it runs, so it may call `on_click` itself.
        let Some(mut f) = self.0.on_click.borrow_mut().take() else { return };
        f(self, hit);
        let mut slot = self.0.on_click.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }
}

impl Widget for Chart {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let series = self.0.series.borrow();
        let kind_of = |s: &Series| match s.data {
            Data::Line(_) => "Line chart",
            Data::Bars(_) | Data::Stacked(_) => "Bar chart",
            Data::Area(_) | Data::StackedArea(_) => "Area chart",
            Data::Candles(_) => "Candlestick chart",
        };
        let kind = series.first().map_or("Chart", kind_of);
        let kind = if series.iter().all(|s| kind_of(s) == kind) { kind } else { "Chart" };
        let mut lines = Vec::new();
        let count = self.count();
        if !self.0.labels.borrow().is_empty() && count > 1 {
            lines.push(format!("{count} points, {} to {}", self.label(0), self.label(count - 1)));
        }
        for s in series.iter().filter(|s| self.is_series_visible(&s.name)) {
            let own = self.axis_format(s.right);
            let write = |v: f32| own.as_ref().map_or_else(|| plain(v), |f| f(v));
            lines.push(match &s.data {
                Data::Candles(all) => {
                    let ends: Vec<f32> = all.iter().map(|c| c.close).collect();
                    chart_kit::access_values(&s.name, &ends, &write)
                }
                data => chart_kit::access_values(&s.name, data.values().unwrap_or_default(), &write),
            });
        }
        for note in self.0.references.borrow().iter() {
            if let Reference::Note { index, text, .. } = note {
                lines.push(format!("{}: {text}", self.label(*index)));
            }
        }
        let mut node = chart_kit::access_chart(kind, lines);
        if self.0.legend_toggles.get() {
            for (rect, name) in self.0.legend_hits.borrow().iter() {
                let i = series.iter().position(|s| s.name == *name).unwrap_or(series.len());
                node.push_part(i as u64, chart_kit::access_toggle(name, self.is_series_visible(name), *rect));
            }
        }
        Some(node)
    }

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let size = super::chart_kit::pick_size(self.0.width.get(), self.0.height.get(), constraints, NATURAL);
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        if self.0.animated.get() && !self.0.painted.get() {
            // Grow in from zero the first time.
            self.0.from.borrow_mut().clear();
            self.0.animation.set(Some(crate::ui::animation::now()));
        }
        self.0.painted.set(true);
        let view = self.view();
        let f = self.frame(canvas.text(), &view);
        *self.0.last.borrow_mut() = Some(f.clone());
        let hovered = input.mouse.and_then(|m| f.index_at(m));
        let r = self.rect();
        // Data is clipped to the plot along the category axis (for zoom).
        let data_clip =
            if f.horizontal { rect(r.x, f.plot.y, r.w, f.plot.h) } else { rect(f.plot.x, r.y, f.plot.w, r.h) };
        canvas.with_clip(r, |canvas| {
            self.paint_axes(canvas, &f);
            self.paint_bands(canvas, &f);
            if let Some(i) = hovered {
                self.paint_column(canvas, &f, i);
            }
            canvas.with_clip(data_clip, |canvas| {
                self.paint_areas(canvas, &f, &view);
                self.paint_bars(canvas, &f, &view, hovered);
                self.paint_candles(canvas, &f, &view);
                self.paint_lines(canvas, &f, &view);
                self.paint_data_labels(canvas, &f, &view);
                self.paint_references(canvas, &f);
            });
            self.paint_legend(canvas, &f);
            if let (Some(i), Some(mouse)) = (hovered, input.mouse) {
                if self.0.crosshair.get() {
                    self.paint_crosshair(canvas, &f, i, mouse);
                }
                self.paint_hover(canvas, &f, &view, i, mouse);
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
                out.push(Box::new(move || chart.toggle_series(&name)));
                return;
            }
        }
        if self.0.on_click.borrow().is_none() {
            return;
        }
        if let Some(hit) = self.hit_at(release) {
            let chart = self.clone();
            out.push(Box::new(move || chart.fire_click(&hit)));
        }
    }

    /// The wheel zooms into the categories around the pointer.
    fn scroll(&self, at: Point, delta: f32) -> bool {
        // Zooming is for the wheel; a finger is scrolling the page.
        if !self.0.zoomable.get() || finger::swiping() {
            return false;
        }
        let Some(f) = self.0.last.borrow().clone() else { return false };
        if !f.plot.contains(at) || f.total < 2 {
            return false;
        }
        let n = f.total as f32;
        let factor = (1.0 - delta * 0.003).clamp(0.5, 2.0);
        let len = (f.len * factor).clamp(2.0_f32.min(n), n);
        let a = f.along(at).clamp(0.0, 1.0);
        let start = (f.start + a * f.len - a * len).clamp(0.0, n - len);
        let window = if len >= n - 1e-3 { None } else { Some((start, len)) };
        let before = self.0.window.get();
        self.0.window.set(window);
        before != window
    }

    /// Dragging pans while zoomed in.
    fn drag_start(&self, at: Point) -> Option<DragFn> {
        if !self.0.zoomable.get() || self.0.window.get().is_none() {
            return None;
        }
        let f = self.0.last.borrow().clone()?;
        if !f.plot.contains(at) {
            return None;
        }
        let (start, len, cell, n) = (f.start, f.len, f.cell(), f.total as f32);
        let moved = Rc::new(Cell::new(false));
        let still = moved.clone();
        // A press that never moved still counts as a click.
        on_drag_release(move |_| !still.get());
        let chart = self.clone();
        Some(Box::new(move |p| {
            let d = if f.horizontal { p.y - at.y } else { p.x - at.x };
            if d.abs() > 3.0 {
                moved.set(true);
            }
            chart.0.window.set(Some(((start - d / cell).clamp(0.0, n - len), len)));
        }))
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
        assert_eq!(value_range(&series, 2, None), Some((-3.0, 7.0)));
        assert_eq!(stack_totals(&series, 0, 1, Pile::Bars), (3.0, 0.0));
    }

    #[test]
    fn stacked_areas_pile_apart_from_stacked_bars() {
        let series = [
            Series::stacked_area("a", [3.0, 1.0]),
            Series::stacked_area("b", [4.0, f32::NAN]),
            Series::stacked_bars("c", [10.0, 10.0]),
        ];
        assert_eq!(value_range(&series, 2, None), Some((0.0, 10.0)));
        assert_eq!(stack_totals(&series, 0, 2, Pile::Areas), (7.0, 0.0));
        assert_eq!(stack_totals(&series, 1, 3, Pile::Areas), (1.0, 0.0));
        // Areas reach down to zero.
        assert_eq!(value_range(&[Series::area("d", [5.0, 8.0])], 2, None), Some((0.0, 8.0)));
    }

    #[test]
    fn bars_include_zero_and_candles_their_extremes() {
        let series = [Series::bars("a", [5.0, 6.0]), Series::candles("b", [Candle::new(7.0, 9.0, 4.0, 8.0)])];
        assert_eq!(value_range(&series, 2, None), Some((0.0, 9.0)));
        assert_eq!(value_range(&[], 0, None), None);
    }

    #[test]
    fn the_right_axis_has_its_own_range() {
        let series = [Series::bars("a", [5.0, 6.0]), Series::line("b", [100.0, 300.0]).right_axis(true)];
        assert_eq!(value_range(&series, 2, Some(false)), Some((0.0, 6.0)));
        assert_eq!(value_range(&series, 2, Some(true)), Some((100.0, 300.0)));
    }

    #[test]
    fn set_series_replaces_by_name() {
        let chart = Chart::new().series(Series::line("a", [1.0]));
        chart.set_series(Series::line("a", [1.0, 2.0, 3.0]));
        chart.set_series(Series::bars("b", [1.0]));
        assert_eq!(chart.0.series.borrow().len(), 2);
        assert_eq!(chart.count(), 3);
    }

    #[test]
    fn percent_mode_turns_stacks_into_shares() {
        let mut series = vec![
            Series::stacked_bars("a", [1.0, 0.0]),
            Series::stacked_bars("b", [3.0, 0.0]),
            Series::line("c", [7.0, 7.0]),
        ];
        to_percent(&mut series);
        assert_eq!(series[0].values(), Some(&[25.0, 0.0][..]));
        assert_eq!(series[1].values(), Some(&[75.0, 0.0][..]));
        assert_eq!(series[2].values(), Some(&[7.0, 7.0][..]));
    }

    #[test]
    fn hidden_series_leave_the_range_and_stacks() {
        let chart = Chart::new().series(Series::stacked_bars("a", [10.0])).series(Series::stacked_bars("b", [5.0]));
        chart.set_series_visible("a", false);
        assert!(!chart.is_series_visible("a"));
        let view = chart.target();
        assert_eq!(value_range(&view, 1, None), Some((0.0, 5.0)));
        assert_eq!(stack_totals(&view, 0, 1, Pile::Bars), (0.0, 0.0));
        chart.set_series_visible("a", true);
        assert_eq!(value_range(&chart.target(), 1, None), Some((0.0, 15.0)));
    }

    #[test]
    fn blending_starts_missing_values_at_zero() {
        let to = Data::Bars(vec![10.0, 20.0, f32::NAN]);
        let from = Data::Bars(vec![20.0]);
        assert_eq!(to.blend(Some(&from), 0.5).values().unwrap()[..2], [15.0, 10.0]);
        assert!(to.blend(None, 0.5).values().unwrap()[2].is_nan());
    }

    #[test]
    fn frames_map_categories_and_zoom() {
        let f = Frame {
            plot: rect(0.0, 0.0, 100.0, 50.0),
            y: Scale::linear(0.0, 10.0, 2.0),
            y2: None,
            total: 10,
            start: 2.0,
            len: 5.0,
            horizontal: false,
            legend_y: None,
        };
        assert_eq!(f.cell(), 20.0);
        assert_eq!(f.center(2), 10.0);
        assert_eq!(f.index_at(Point::new(45.0, 10.0)), Some(4));
        assert!(f.visible(6) && !f.visible(7) && !f.visible(1));
        assert_eq!(f.val(5.0, false), 25.0);
        let h = Frame { horizontal: true, ..f };
        assert_eq!(h.val(5.0, false), 50.0);
        assert_eq!(h.cell(), 10.0);
        assert_eq!(h.screen(Point::new(1.0, 2.0)), Point::new(2.0, 1.0));
    }
}
