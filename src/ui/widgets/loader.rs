use std::cell::{Cell, RefCell};
use std::f32::consts::TAU;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::animation::request_frame;
use crate::ui::theme;
use crate::ui::widget::{Constraints, Input, Widget, WidgetBase};
use crate::ui::widgets::ControlSize;

/// Default height of the indicator.
const SIZE: f32 = 24.0;
/// One turn of the spinner at speed 1.
const TURN: Duration = Duration::from_millis(1000);
/// One grow-and-shrink of the spinner's arc at speed 1.
const BREATH: Duration = Duration::from_millis(1600);
/// One wave through the dots and bars, or one pulse, at speed 1.
const WAVE: Duration = Duration::from_millis(1200);
/// Shortest and longest spinner arc, as a share of the circle.
const ARC_MIN: f32 = 0.08;
const ARC_MAX: f32 = 0.72;
/// How strongly the spinner's track shows its color.
const TRACK_ALPHA: u8 = 0x30;
/// Faintest a dot or bar gets at the bottom of the wave.
const LOW: f32 = 0.3;
const DOTS: usize = 3;
const BARS: usize = 4;
const SPOKES: usize = 8;

/// How a loader shows that something is going on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoaderKind {
    /// An arc chasing itself around a faint ring.
    #[default]
    Spinner,
    /// Three dots that swell and fade one after another.
    Dots,
    /// Four bars that rise and fall like an equalizer.
    Bars,
    /// Rings that grow out of the center and fade.
    Pulse,
    /// Eight spokes around a hub, the brightest one going round.
    Spokes,
    /// Three dots hopping one after another.
    Bounce,
    /// Two dots circling each other on a faint ring.
    Orbit,
}

impl LoaderKind {
    /// Width of the indicator for a given height.
    fn width(self, size: f32) -> f32 {
        match self {
            LoaderKind::Spinner
            | LoaderKind::Pulse
            | LoaderKind::Bars
            | LoaderKind::Spokes
            | LoaderKind::Orbit => size,
            LoaderKind::Dots | LoaderKind::Bounce => size * 1.5,
        }
    }
}

/// An animated "busy" indicator, for work of unknown length.
///
/// ```ignore
/// let loading = Loader::new().label("Loading…");
/// let dots = Loader::new().kind(LoaderKind::Dots).size(16.0);
/// loading.stop(); // done: hides it, keeping its space
/// ```
///
/// It only animates (and only asks for frames) while running; a stopped
/// loader draws nothing but keeps its size, so nothing around it jumps.
/// With `.delay(..)` it stays blank for a moment after starting, so quick
/// work finishes without a flash of spinner.
///
/// Cloning gives another handle to the same loader, not a copy.
#[derive(Clone)]
pub struct Loader(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    kind: Cell<LoaderKind>,
    size: Cell<f32>,
    color: Cell<Option<Color>>,
    speed: Cell<f32>,
    label: RefCell<String>,
    /// Put the label under the indicator instead of beside it.
    label_below: Cell<bool>,
    /// Stroke width of the spinner's arc; 0 = from the size.
    thickness: Cell<f32>,
    /// Draw the spinner's faint full ring behind the arc.
    track: Cell<bool>,
    /// How long to stay blank after starting.
    delay: Cell<Duration>,
    /// `Some(start)` while running.
    running: Cell<Option<Instant>>,
}

impl Default for Loader {
    fn default() -> Self {
        Self::new()
    }
}

impl Loader {
    /// A running spinner in the theme's accent color.
    pub fn new() -> Self {
        Loader(Rc::new(Inner {
            base: WidgetBase::default(),
            kind: Cell::new(LoaderKind::default()),
            size: Cell::new(SIZE),
            color: Cell::new(None),
            speed: Cell::new(1.0),
            label: RefCell::new(String::new()),
            label_below: Cell::new(false),
            thickness: Cell::new(0.0),
            track: Cell::new(true),
            delay: Cell::new(Duration::ZERO),
            running: Cell::new(Some(Instant::now())),
        }))
    }

    pub fn kind(self, kind: LoaderKind) -> Self {
        self.set_kind(kind);
        self
    }

    /// Height of the indicator in logical pixels (default 24); the dots are
    /// half again as wide.
    pub fn size(self, size: f32) -> Self {
        self.0.size.set(size.max(4.0));
        self
    }

    /// Size by preset: 16, 24 (default) or 36 pixels high.
    pub fn control_size(self, size: ControlSize) -> Self {
        let s = match size {
            ControlSize::Small => 16.0,
            ControlSize::Medium => SIZE,
            ControlSize::Large => 36.0,
        };
        self.size(s)
    }

    /// Stroke width of the spinner's arc in logical pixels. Default: an
    /// eighth of the size.
    pub fn thickness(self, thickness: f32) -> Self {
        self.0.thickness.set(thickness.max(1.0));
        self
    }

    /// Draw the spinner's faint full ring behind the arc (default true).
    pub fn track(self, on: bool) -> Self {
        self.0.track.set(on);
        self
    }

    /// Put the label under the indicator, centered, instead of to the right.
    pub fn label_below(self, on: bool) -> Self {
        self.0.label_below.set(on);
        self
    }

    /// Stay blank for `delay` after (re)starting, e.g. 300 ms, so work that
    /// finishes quickly never shows a loader at all.
    pub fn delay(self, delay: Duration) -> Self {
        self.0.delay.set(delay);
        self
    }

    /// A color of your own instead of the theme's accent.
    pub fn color(self, color: Color) -> Self {
        self.0.color.set(Some(color));
        self
    }

    /// How fast it moves: 2.0 is twice as fast, 0.5 half (default 1).
    pub fn speed(self, speed: f32) -> Self {
        if speed.is_finite() && speed > 0.0 {
            self.0.speed.set(speed);
        }
        self
    }

    /// Text shown to the right, e.g. "Loading…".
    pub fn label(self, text: impl Into<String>) -> Self {
        self.set_label(text);
        self
    }

    /// Start running (or stopped, with `false`).
    pub fn running(self, on: bool) -> Self {
        if on {
            self.start();
        } else {
            self.stop();
        }
        self
    }

    pub fn set_kind(&self, kind: LoaderKind) {
        self.0.kind.set(kind);
    }

    pub fn set_label(&self, text: impl Into<String>) {
        *self.0.label.borrow_mut() = text.into();
    }

    pub fn get_kind(&self) -> LoaderKind {
        self.0.kind.get()
    }

    pub fn get_label(&self) -> String {
        self.0.label.borrow().clone()
    }

    /// Show and animate. Does nothing if already running.
    pub fn start(&self) {
        if !self.is_running() {
            self.0.running.set(Some(Instant::now()));
        }
    }

    /// Hide and stop asking for frames.
    pub fn stop(&self) {
        self.0.running.set(None);
    }

    pub fn is_running(&self) -> bool {
        self.0.running.get().is_some()
    }

    /// Whether it is running and past its delay, so it actually shows.
    pub fn is_showing(&self) -> bool {
        self.0.running.get().is_some_and(|start| start.elapsed() >= self.0.delay.get())
    }

    /// Where the indicator goes within `r`.
    fn indicator_area(&self, r: Rect) -> Rect {
        let ind = self.indicator_size();
        if self.0.label_below.get() {
            Rect::new(Point::new(r.x + (r.w - ind.w) / 2.0, r.y), ind)
        } else {
            Rect::new(Point::new(r.x, r.y + (r.h - ind.h) / 2.0), ind)
        }
    }

    fn indicator_size(&self) -> Size {
        let s = self.0.size.get();
        Size::new(self.0.kind.get().width(s), s)
    }

    fn font_size() -> f32 {
        theme::current().font_size
    }
}

/// How far into a cycle of length `period` we are after `t`, 0..1.
fn phase(t: f32, period: Duration) -> f32 {
    (t / period.as_secs_f32()).fract()
}

/// The spinner's arc after `t` seconds: (start angle, sweep), in radians.
/// Turns steadily while its length grows and shrinks.
fn arc(t: f32) -> (f32, f32) {
    let breath = 0.5 - 0.5 * (phase(t, BREATH) * TAU).cos();
    let sweep = (ARC_MIN + (ARC_MAX - ARC_MIN) * breath) * TAU;
    // Start at the top; shrinking from the tail makes it look like chasing.
    let start = phase(t, TURN) * TAU - TAU / 4.0 + breath * TAU / 2.0;
    (start.rem_euclid(TAU), sweep)
}

/// How high item `i` of `n` is in the wave after `t` seconds, LOW..=1.
fn wave(t: f32, i: usize, n: usize) -> f32 {
    // Each item lags the one before by a fraction of the cycle.
    let p = phase(t, WAVE) - i as f32 / (n as f32 * 2.0);
    let level = 0.5 - 0.5 * (p * TAU).cos();
    LOW + (1.0 - LOW) * level
}

/// `color` with its alpha scaled by `k` (0..=1).
fn fade(color: Color, k: f32) -> Color {
    Color { a: (color.a as f32 * k.clamp(0.0, 1.0)) as u8, ..color }
}

impl Widget for Loader {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let ind = self.indicator_size();
        let label = self.0.label.borrow();
        let natural = if label.is_empty() {
            ind
        } else {
            let m = text.measure(&label, Self::font_size());
            let gap = theme::current().spacing;
            if self.0.label_below.get() {
                Size::new(ind.w.max(m.w), ind.h + gap / 2.0 + m.h)
            } else {
                Size::new(ind.w + gap + m.w, ind.h.max(m.h))
            }
        };
        let size = constraints.constrain(natural);
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, _input: &Input) {
        let Some(start) = self.0.running.get() else { return };
        request_frame();
        let Some(elapsed) = start.elapsed().checked_sub(self.0.delay.get()) else {
            return;
        };
        let theme = theme::current();
        let color = self.0.color.get().unwrap_or(theme.accent);
        let t = elapsed.as_secs_f32() * self.0.speed.get();
        let r = self.rect();
        let ind = self.indicator_size();
        let area = self.indicator_area(r);
        let s = ind.h;
        let (cx, cy) = (area.x + area.w / 2.0, area.y + area.h / 2.0);
        let dist = |p: Point| ((p.x - cx).powi(2) + (p.y - cy).powi(2)).sqrt();

        canvas.with_clip(r, |canvas| {
            match self.0.kind.get() {
                LoaderKind::Spinner => {
                    let w = self.0.thickness.get();
                    let sw = if w > 0.0 { w.min(s / 2.0) } else { (s * 0.12).max(2.0) };
                    let radius = s / 2.0 - sw / 2.0;
                    if self.0.track.get() {
                        canvas.fill_shape(area, fade(color, TRACK_ALPHA as f32 / 255.0), |p| {
                            (dist(p) - radius).abs() <= sw / 2.0
                        });
                    }
                    let (a0, sweep) = arc(t);
                    let end = |a: f32| Point::new(cx + radius * a.cos(), cy + radius * a.sin());
                    let (head, tail) = (end(a0), end(a0 + sweep));
                    let cap = |p: Point, q: Point| (p.x - q.x).powi(2) + (p.y - q.y).powi(2) <= (sw / 2.0).powi(2);
                    canvas.fill_shape(area, color, |p| {
                        let on_ring = (dist(p) - radius).abs() <= sw / 2.0
                            && ((p.y - cy).atan2(p.x - cx) - a0).rem_euclid(TAU) <= sweep;
                        on_ring || cap(p, head) || cap(p, tail)
                    });
                }
                LoaderKind::Dots => {
                    let d = s * 0.32;
                    let gap = (area.w - DOTS as f32 * d) / (DOTS as f32 - 1.0);
                    for i in 0..DOTS {
                        let k = wave(t, i, DOTS);
                        let c = Point::new(area.x + d / 2.0 + i as f32 * (d + gap), cy);
                        let rad = d / 2.0 * (0.6 + 0.4 * k);
                        canvas.fill_shape(area, fade(color, k), |p| {
                            (p.x - c.x).powi(2) + (p.y - c.y).powi(2) <= rad * rad
                        });
                    }
                }
                LoaderKind::Bars => {
                    let w = s * 0.16;
                    let gap = (area.w - BARS as f32 * w) / (BARS as f32 - 1.0);
                    for i in 0..BARS {
                        let k = wave(t, i, BARS);
                        let h = s * k;
                        let bar = Rect::new(
                            Point::new(area.x + i as f32 * (w + gap), cy - h / 2.0),
                            Size::new(w, h),
                        );
                        canvas.fill_rounded_rect(bar, w / 2.0, color);
                    }
                }
                LoaderKind::Pulse => {
                    // Two rings, half a cycle apart, each growing as it fades.
                    let sw = (s * 0.08).max(1.5);
                    for offset in [0.0, 0.5] {
                        let p = (phase(t, WAVE) + offset).fract();
                        let radius = (s / 2.0 - sw / 2.0) * p;
                        canvas.fill_shape(area, fade(color, 1.0 - p), |q| {
                            (dist(q) - radius).abs() <= sw / 2.0
                        });
                    }
                    let core = s * 0.12;
                    canvas.fill_shape(area, color, |q| dist(q) <= core);
                }
                LoaderKind::Spokes => {
                    // The head spoke is solid; those behind it fade out.
                    let head = (phase(t, TURN) * SPOKES as f32) as usize;
                    let w = (s * 0.09).max(1.5);
                    for i in 0..SPOKES {
                        let behind = (head + SPOKES - i) % SPOKES;
                        let k = 1.0 - behind as f32 / SPOKES as f32;
                        let a = i as f32 / SPOKES as f32 * TAU - TAU / 4.0;
                        let (inner, outer) = (s * 0.22, s / 2.0 - w / 2.0);
                        let p0 = Point::new(cx + inner * a.cos(), cy + inner * a.sin());
                        let p1 = Point::new(cx + outer * a.cos(), cy + outer * a.sin());
                        canvas.stroke_line(p0, p1, w, fade(color, LOW + (1.0 - LOW) * k));
                    }
                }
                LoaderKind::Bounce => {
                    let d = s * 0.28;
                    let gap = (area.w - DOTS as f32 * d) / (DOTS as f32 - 1.0);
                    for i in 0..DOTS {
                        // 0 at the bottom of the hop, 1 at the top.
                        let lift = (wave(t, i, DOTS) - LOW) / (1.0 - LOW);
                        let y = cy + (s - d) / 2.0 - lift * (s - d);
                        let c = Point::new(area.x + d / 2.0 + i as f32 * (d + gap), y);
                        canvas.fill_shape(area, color, |p| {
                            (p.x - c.x).powi(2) + (p.y - c.y).powi(2) <= (d / 2.0).powi(2)
                        });
                    }
                }
                LoaderKind::Orbit => {
                    let d = s * 0.26;
                    let radius = s / 2.0 - d / 2.0;
                    let sw = (s * 0.05).max(1.0);
                    canvas.fill_shape(area, fade(color, TRACK_ALPHA as f32 / 255.0), |p| {
                        (dist(p) - radius).abs() <= sw / 2.0
                    });
                    let a = phase(t, TURN) * TAU;
                    for (offset, size) in [(0.0, 1.0), (TAU / 2.0, 0.65)] {
                        let c = Point::new(cx + radius * (a + offset).cos(), cy + radius * (a + offset).sin());
                        let rad = d / 2.0 * size;
                        canvas.fill_shape(area, color, |p| {
                            (p.x - c.x).powi(2) + (p.y - c.y).powi(2) <= rad * rad
                        });
                    }
                }
            }

            let label = self.0.label.borrow();
            if !label.is_empty() {
                let size = Self::font_size();
                let m = canvas.text().measure(&label, size);
                let pos = if self.0.label_below.get() {
                    Point::new(r.x + (r.w - m.w) / 2.0, area.y + ind.h + theme.spacing / 2.0)
                } else {
                    Point::new(area.x + ind.w + theme.spacing, r.y + (r.h - m.h) / 2.0)
                };
                canvas.draw_text(&label, pos, size, theme.text_dim);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use super::{arc, wave, Loader, LoaderKind, ARC_MAX, ARC_MIN, BREATH, LOW};
    use crate::prelude::{Point, Rect, Size};
    use crate::ui::widgets::ControlSize;

    #[test]
    fn starts_and_stops() {
        let l = Loader::new();
        assert!(l.is_running());
        assert_eq!(l.get_kind(), LoaderKind::Spinner);
        l.stop();
        assert!(!l.is_running());
        l.start();
        assert!(l.is_running());
        assert!(!Loader::new().running(false).is_running());
    }

    #[test]
    fn delay_holds_it_back() {
        let l = Loader::new().delay(std::time::Duration::from_secs(60));
        assert!(l.is_running());
        assert!(!l.is_showing());
        assert!(Loader::new().is_showing());
    }

    #[test]
    fn label_below_centers_the_indicator() {
        let l = Loader::new().kind(LoaderKind::Bounce).label("x").label_below(true);
        assert_eq!(l.indicator_size().w, 36.0);
        let area = l.indicator_area(Rect::new(Point::ZERO, Size::new(100.0, 60.0)));
        assert_eq!(area.x, 32.0);
        assert_eq!(area.y, 0.0);
        assert_eq!(Loader::new().control_size(ControlSize::Large).0.size.get(), 36.0);
    }

    #[test]
    fn builders_keep_sane_values() {
        let l = Loader::new().kind(LoaderKind::Dots).size(1.0).speed(-3.0).label("Busy");
        assert_eq!(l.get_kind(), LoaderKind::Dots);
        assert_eq!(l.0.size.get(), 4.0);
        assert_eq!(l.0.speed.get(), 1.0);
        assert_eq!(l.get_label(), "Busy");
        assert_eq!(l.indicator_size().w, 6.0);
    }

    #[test]
    fn arc_grows_and_shrinks_within_bounds() {
        let shortest = arc(0.0).1;
        let longest = arc(BREATH.as_secs_f32() / 2.0).1;
        assert!((shortest - ARC_MIN * TAU).abs() < 1e-3);
        assert!((longest - ARC_MAX * TAU).abs() < 1e-3);
        for i in 0..100 {
            let (start, sweep) = arc(i as f32 * 0.037);
            assert!((0.0..TAU).contains(&start));
            assert!((ARC_MIN * TAU - 1e-3..=ARC_MAX * TAU + 1e-3).contains(&sweep));
        }
    }

    #[test]
    fn wave_stays_in_range_and_staggers() {
        for i in 0..50 {
            let t = i as f32 * 0.05;
            for k in 0..4 {
                let v = wave(t, k, 4);
                assert!((LOW - 1e-5..=1.0 + 1e-5).contains(&v));
            }
        }
        assert_ne!(wave(0.3, 0, 3), wave(0.3, 1, 3));
    }
}
