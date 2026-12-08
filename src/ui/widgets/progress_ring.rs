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

use super::progressbar::{percent, Glide, ProgressKind};

/// Default diameter.
const SIZE: f32 = 48.0;
/// One turn of the indeterminate arc.
const TURN: Duration = Duration::from_millis(1100);
/// Length of the indeterminate arc, as a share of the circle.
const SPIN_LEN: f32 = 0.28;

type FormatFn = Box<dyn Fn(f32) -> String>;

/// Shows how far along something is as a ring that fills clockwise from
/// the top: a circular `ProgressBar`.
///
/// ```ignore
/// let upload = ProgressRing::new().size(64.0).show_label(true);
/// upload.set_value(0.7); // glides to 70%, "70%" in the middle
/// ```
///
/// `.indeterminate(true)` spins an arc instead. Color it by meaning with
/// `.kind(..)` or by hand with `.color(..)`.
///
/// Cloning gives another handle to the same ring, not a copy.
#[derive(Clone)]
pub struct ProgressRing(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    value: Glide,
    /// `Some(start)` while indeterminate.
    indeterminate: Cell<Option<Instant>>,
    size: Cell<f32>,
    /// 0 = a tenth of the size.
    thickness: Cell<f32>,
    kind: Cell<ProgressKind>,
    color: Cell<Option<Color>>,
    track_color: Cell<Option<Color>>,
    show_label: Cell<bool>,
    format: RefCell<Option<FormatFn>>,
}

impl Default for ProgressRing {
    fn default() -> Self {
        Self::new()
    }
}

impl ProgressRing {
    /// An empty, determinate ring.
    pub fn new() -> Self {
        ProgressRing(Rc::new(Inner {
            base: WidgetBase::default(),
            value: Glide::new(),
            indeterminate: Cell::new(None),
            size: Cell::new(SIZE),
            thickness: Cell::new(0.0),
            kind: Cell::new(ProgressKind::Accent),
            color: Cell::new(None),
            track_color: Cell::new(None),
            show_label: Cell::new(false),
            format: RefCell::new(None),
        }))
    }

    /// Start at `value` (0..=1) without animating.
    pub fn value(self, value: f32) -> Self {
        self.0.value.jump(value);
        self
    }

    /// Start indeterminate (or not).
    pub fn indeterminate(self, on: bool) -> Self {
        self.set_indeterminate(on);
        self
    }

    /// Diameter in logical pixels (default 48).
    pub fn size(self, size: f32) -> Self {
        self.0.size.set(size.max(8.0));
        self
    }

    /// Width of the ring in logical pixels. Default: a tenth of the size.
    pub fn thickness(self, thickness: f32) -> Self {
        self.0.thickness.set(thickness.max(1.0));
        self
    }

    /// Color the ring by meaning: success, warning, error...
    pub fn kind(self, kind: ProgressKind) -> Self {
        self.0.kind.set(kind);
        self
    }

    /// A fill color of your own; wins over `kind`.
    pub fn color(self, color: Color) -> Self {
        self.0.color.set(Some(color));
        self
    }

    /// Color of the empty track, instead of the theme's border color.
    pub fn track_color(self, color: Color) -> Self {
        self.0.track_color.set(Some(color));
        self
    }

    /// Write the value in the middle.
    pub fn show_label(self, on: bool) -> Self {
        self.0.show_label.set(on);
        self
    }

    /// How the label writes a value (0..=1). Default: "42%".
    pub fn format(self, f: impl Fn(f32) -> String + 'static) -> Self {
        *self.0.format.borrow_mut() = Some(Box::new(f));
        self
    }

    /// The value the ring is at or heading to, 0..=1.
    pub fn get(&self) -> f32 {
        self.0.value.get()
    }

    /// Move to `value` (clamped to 0..=1), gliding there smoothly.
    pub fn set_value(&self, value: f32) {
        self.0.value.set(value);
    }

    pub fn set_kind(&self, kind: ProgressKind) {
        self.0.kind.set(kind);
    }

    /// Spin an arc instead of showing the value.
    pub fn set_indeterminate(&self, on: bool) {
        if on != self.is_indeterminate() {
            self.0.indeterminate.set(on.then(Instant::now));
        }
    }

    pub fn is_indeterminate(&self) -> bool {
        self.0.indeterminate.get().is_some()
    }

    /// The value written the way the label shows it.
    pub fn format_value(&self, v: f32) -> String {
        match &*self.0.format.borrow() {
            Some(f) => f(v),
            None => percent(v),
        }
    }

    fn stroke(&self) -> f32 {
        let t = self.0.thickness.get();
        let s = self.0.size.get();
        if t > 0.0 {
            t.min(s / 2.0)
        } else {
            (s * 0.1).max(2.0)
        }
    }
}

/// The arc to fill: (start angle, sweep), in radians, 0 pointing right and
/// growing clockwise (screen y points down).
fn arc(value: f32, spin: Option<Duration>) -> (f32, f32) {
    match spin {
        Some(t) => {
            let turn = (t.as_secs_f32() / TURN.as_secs_f32()).fract();
            ((turn * TAU - TAU / 4.0).rem_euclid(TAU), SPIN_LEN * TAU)
        }
        None => (TAU * 0.75, value.clamp(0.0, 1.0) * TAU),
    }
}

impl Widget for ProgressRing {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let s = self.0.size.get();
        let size = constraints.constrain(Size::new(s, s));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, _input: &Input) {
        let theme = theme::current();
        let r = self.rect();
        let d = r.w.min(r.h);
        let area = Rect::new(Point::new(r.x + (r.w - d) / 2.0, r.y + (r.h - d) / 2.0), Size::new(d, d));
        let (cx, cy) = (area.x + d / 2.0, area.y + d / 2.0);
        let sw = self.stroke().min(d / 2.0);
        let radius = d / 2.0 - sw / 2.0;
        let dist = |p: Point| ((p.x - cx).powi(2) + (p.y - cy).powi(2)).sqrt();

        let track = self.0.track_color.get().unwrap_or(theme.border);
        canvas.fill_shape(area, track, |p| (dist(p) - radius).abs() <= sw / 2.0);

        let spin = self.0.indeterminate.get().map(|start| {
            request_frame();
            start.elapsed()
        });
        let value = self.0.value.shown();
        let (a0, sweep) = arc(value, spin);
        let color = self.0.color.get().unwrap_or_else(|| self.0.kind.get().color());
        if sweep > 0.0 {
            let end = |a: f32| Point::new(cx + radius * a.cos(), cy + radius * a.sin());
            let (head, tail) = (end(a0), end(a0 + sweep));
            let cap = |p: Point, q: Point| {
                (p.x - q.x).powi(2) + (p.y - q.y).powi(2) <= (sw / 2.0).powi(2)
            };
            let full = sweep >= TAU - 1e-4;
            canvas.fill_shape(area, color, |p| {
                let on_ring = (dist(p) - radius).abs() <= sw / 2.0;
                let in_arc = full || ((p.y - cy).atan2(p.x - cx) - a0).rem_euclid(TAU) <= sweep;
                (on_ring && in_arc) || cap(p, head) || cap(p, tail)
            });
        }

        if self.0.show_label.get() && spin.is_none() {
            let text = self.format_value(self.get());
            let font = (d * 0.26).clamp(8.0, theme.font_size * 1.5);
            let m = canvas.text().measure(&text, font);
            let pos = Point::new(cx - m.w / 2.0, cy - m.h / 2.0);
            canvas.draw_text(&text, pos, font, theme.text);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;
    use std::time::Duration;

    use super::{arc, ProgressRing, SPIN_LEN};

    #[test]
    fn fills_clockwise_from_the_top() {
        let (start, sweep) = arc(0.25, None);
        assert!((start - TAU * 0.75).abs() < 1e-5);
        assert!((sweep - TAU / 4.0).abs() < 1e-5);
        assert_eq!(arc(3.0, None).1, TAU);
        let (s, w) = arc(0.0, Some(Duration::from_millis(300)));
        assert!((0.0..TAU).contains(&s));
        assert!((w - SPIN_LEN * TAU).abs() < 1e-5);
    }

    #[test]
    fn builders_keep_sane_values() {
        let r = ProgressRing::new().value(2.0).size(2.0).thickness(100.0);
        assert_eq!(r.get(), 1.0);
        assert_eq!(r.0.size.get(), 8.0);
        assert_eq!(r.stroke(), 4.0);
        assert_eq!(ProgressRing::new().stroke(), 4.8);
        assert_eq!(r.format_value(0.5), "50%");
        assert!(ProgressRing::new().indeterminate(true).is_indeterminate());
    }
}
