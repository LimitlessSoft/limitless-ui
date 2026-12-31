use std::cell::{Cell, RefCell};
use std::f32::consts::FRAC_PI_2;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::{Arc, Canvas};
use crate::render::text::Text;
use crate::ui::access::{AccessNode, AccessRole};
use crate::ui::animation::FrameClock;
use crate::ui::animation::{ease_out, request_frame};
use crate::ui::theme;
use crate::ui::widget::{Constraints, Input, Sizing, Widget, WidgetBase};

use super::chart_kit::{dot, lerp, pick_size, plain_format, small_font, Format, PAD};

/// Size used for `Sizing::Fit`, or when the parent offers unlimited room.
const NATURAL: Size = Size::new(240.0, 170.0);
/// How long the needle takes to reach a new value.
const ANIMATION: Duration = Duration::from_millis(500);

/// A dial showing one value between a minimum and a maximum, e.g. CPU
/// load or a score: a filled arc up to the value, the value in large text
/// in the middle, and optional colored bands (e.g. green, amber, red) and
/// a needle.
///
/// ```ignore
/// let gauge = Gauge::new(0.0, 100.0)
///     .value(72.0)
///     .label("CPU")
///     .format(|v| format!("{v:.0}%"))
///     .band(0.0, 60.0, Color::rgb(0x3FB68B))
///     .band(60.0, 85.0, Color::rgb(0xF2A33A))
///     .band(85.0, 100.0, Color::rgb(0xE0566B));
/// gauge.set_value(80.0); // glides there
/// ```
///
/// The arc runs 240 degrees by default (`.sweep(..)` changes it: 180 is a
/// half circle). Without bands the arc is the theme accent; with bands it
/// takes the color of the band the value is in. Width and height:
/// `Sizing::Fit` (default, 240 x 170), `Sizing::Fixed(px)` or `Sizing::Fill`.
///
/// Cloning gives another handle to the same gauge, not a copy.
#[derive(Clone)]
pub struct Gauge(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    min: Cell<f32>,
    max: Cell<f32>,
    value: Cell<f32>,
    /// A glide in progress: when it started, and from which value.
    animation: Cell<Option<(Instant, f32)>>,
    sweep: Cell<f32>,
    thickness: Cell<f32>,
    bands: RefCell<Vec<(f32, f32, Color)>>,
    needle: Cell<bool>,
    label: RefCell<String>,
    format: RefCell<Format>,
    color: Cell<Option<Color>>,
    width: Cell<Sizing>,
    height: Cell<Sizing>,
}

/// Where the dial goes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Frame {
    center: Point,
    radius: f32,
    /// Angle of the arc's start (clockwise from the top), and its length.
    start: f32,
    sweep: f32,
}

impl Frame {
    /// Direction (clockwise from the top) of the share `t` (0..=1) of the arc.
    fn angle(&self, t: f32) -> f32 {
        self.start + self.sweep * t.clamp(0.0, 1.0)
    }

    fn point(&self, angle: f32, distance: f32) -> Point {
        Point::new(self.center.x + distance * angle.sin(), self.center.y - distance * angle.cos())
    }
}

/// Angle of the direction `(dx, dy)`, clockwise from straight up, in
/// `-PI..PI` (so arcs centered on the top need no wrapping).
#[cfg(test)]
fn angle_of(dx: f32, dy: f32) -> f32 {
    let a = dy.atan2(dx) + FRAC_PI_2;
    if a > std::f32::consts::PI {
        a - std::f32::consts::TAU
    } else {
        a
    }
}

impl Gauge {
    /// A gauge from `min` to `max` (swapped if given the wrong way round),
    /// at `min`.
    pub fn new(min: f32, max: f32) -> Self {
        let (min, max) = (min.min(max), max.max(min));
        Gauge(Rc::new(Inner {
            base: WidgetBase::default(),
            min: Cell::new(min),
            max: Cell::new(max),
            value: Cell::new(min),
            animation: Cell::new(None),
            sweep: Cell::new(240f32.to_radians()),
            thickness: Cell::new(0.2),
            bands: RefCell::new(Vec::new()),
            needle: Cell::new(false),
            label: RefCell::new(String::new()),
            format: RefCell::new(plain_format()),
            color: Cell::new(None),
            width: Cell::new(Sizing::Fit),
            height: Cell::new(Sizing::Fit),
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

    /// Start at `value` without gliding.
    pub fn value(self, value: f32) -> Self {
        self.0.value.set(self.clamp(value));
        self
    }

    /// How far round the arc goes, in degrees (default 240), centered on
    /// the top.
    pub fn sweep(self, degrees: f32) -> Self {
        self.0.sweep.set(degrees.clamp(30.0, 360.0).to_radians());
        self
    }

    /// Thickness of the arc as a share of the radius (default 0.2).
    pub fn thickness(self, share: f32) -> Self {
        self.0.thickness.set(share.clamp(0.02, 1.0));
        self
    }

    /// Color a stretch of the track from `from` to `to`; the arc up to the
    /// value takes the color of the band it ends in.
    pub fn band(self, from: f32, to: f32, color: Color) -> Self {
        self.0.bands.borrow_mut().push((from.min(to), from.max(to), color));
        self
    }

    /// Draw a needle pointing at the value (default false).
    pub fn needle(self, on: bool) -> Self {
        self.0.needle.set(on);
        self
    }

    /// Small text under the value, e.g. "CPU".
    pub fn label(self, label: impl Into<String>) -> Self {
        *self.0.label.borrow_mut() = label.into();
        self
    }

    /// How the value is written, e.g. `|v| format!("{v:.0}%")`.
    pub fn format(self, f: impl Fn(f32) -> String + 'static) -> Self {
        *self.0.format.borrow_mut() = Rc::new(f);
        self
    }

    /// Color of the arc when there are no bands (default: the theme accent).
    pub fn color(self, color: Color) -> Self {
        self.0.color.set(Some(color));
        self
    }

    /// The value the gauge is at or heading to.
    pub fn get(&self) -> f32 {
        self.0.value.get()
    }

    /// Move to `value` (clamped to the range), gliding there smoothly.
    pub fn set_value(&self, value: f32) {
        let value = self.clamp(value);
        if value == self.get() {
            return;
        }
        let from = self.shown();
        self.0.value.set(value);
        self.0.animation.set(Some((crate::ui::animation::now(), from)));
    }

    fn clamp(&self, v: f32) -> f32 {
        if v.is_finite() {
            v.clamp(self.0.min.get(), self.0.max.get())
        } else {
            self.0.min.get()
        }
    }

    /// Share (0..=1) of the range that `v` is at.
    fn share(&self, v: f32) -> f32 {
        let (min, max) = (self.0.min.get(), self.0.max.get());
        if max > min {
            ((v - min) / (max - min)).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// The value drawn right now (between values while gliding).
    fn shown(&self) -> f32 {
        let target = self.get();
        let Some((start, from)) = self.0.animation.get() else { return target };
        let t = start.frame_elapsed().as_secs_f32() / ANIMATION.as_secs_f32();
        if t >= 1.0 {
            self.0.animation.set(None);
            return target;
        }
        request_frame();
        lerp(from, target, ease_out(t))
    }

    fn frame(&self, text: &Text) -> Frame {
        let r = self.rect();
        let sweep = self.0.sweep.get();
        let start = -sweep / 2.0;
        // The box the arc fills, in radii around the center.
        let (mut x0, mut y0, mut x1, mut y1) = (0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32);
        for k in 0..=96 {
            let a = start + sweep * k as f32 / 96.0;
            x0 = x0.min(a.sin());
            x1 = x1.max(a.sin());
            y0 = y0.min(-a.cos());
            y1 = y1.max(-a.cos());
        }
        // Room under the center for the end labels of a short arc.
        let below = text.line_height(small_font()) + 4.0;
        let room_h = r.h - 2.0 * PAD - below;
        let radius = ((r.w - 2.0 * PAD) / (x1 - x0)).min(room_h / (y1 - y0)).max(4.0);
        let top = r.y + PAD + (room_h - (y1 - y0) * radius) / 2.0;
        let center = Point::new(r.x + r.w / 2.0 - (x0 + x1) / 2.0 * radius, top - y0 * radius);
        Frame { center, radius, start, sweep }
    }

    /// Fill the ring between `r0` and `r1` from angle `a0` to `a1`.
    fn arc(canvas: &mut Canvas, f: &Frame, a0: f32, a1: f32, r0: f32, r1: f32, color: Color) {
        if a1 <= a0 {
            return;
        }
        let c = f.center;
        // `angle_of` counts from straight up; `Arc` from pointing right.
        let arc = Arc {
            center: c,
            outer: r1,
            inner: r0,
            start: a0 - FRAC_PI_2,
            sweep: a1 - a0,
            round_caps: false,
            inset: 0.0,
        };
        canvas.fill_arc(arc, color);
        // Round ends.
        let mid = (r0 + r1) / 2.0;
        let cap = (r1 - r0) / 2.0;
        dot(canvas, f.point(a0, mid), cap, color);
        dot(canvas, f.point(a1, mid), cap, color);
    }
}

impl Widget for Gauge {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let node =
            AccessNode::new(AccessRole::Meter)
                .name(self.0.label.borrow().clone())
                .value((self.0.format.borrow())(self.get()));
        Some(node.range(self.get().into(), self.0.min.get().into(), self.0.max.get().into()))
    }

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let size = pick_size(self.0.width.get(), self.0.height.get(), constraints, NATURAL);
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, _input: &Input) {
        let theme = theme::current();
        let f = self.frame(canvas.text());
        let value = self.shown();
        let outer = f.radius;
        let inner = f.radius * (1.0 - self.0.thickness.get());
        let bands = self.0.bands.borrow().clone();
        let format = self.0.format.borrow().clone();
        canvas.with_clip(self.rect(), |canvas| {
            // The track, with the bands on it, faded.
            Self::arc(canvas, &f, f.angle(0.0), f.angle(1.0), inner, outer, theme.border);
            for &(lo, hi, color) in &bands {
                let (a0, a1) = (f.angle(self.share(lo)), f.angle(self.share(hi)));
                Self::arc(canvas, &f, a0, a1, inner, outer, Color { a: 70, ..color });
            }
            // The arc up to the value.
            let color = bands
                .iter()
                .find(|(lo, hi, _)| value >= *lo && value <= *hi)
                .map(|b| b.2)
                .or(self.0.color.get())
                .unwrap_or(theme.accent);
            let t = self.share(value);
            if t > 0.0 {
                Self::arc(canvas, &f, f.angle(0.0), f.angle(t), inner, outer, color);
            }
            if self.0.needle.get() {
                let tip = f.point(f.angle(t), outer + 2.0);
                canvas.stroke_line(f.center, tip, 2.5, theme.text);
                dot(canvas, f.center, 5.0, theme.text);
            }

            // The value large in the middle (above the needle's hub), the
            // label under it, and the ends of the range at the arc's ends.
            let text = canvas.text();
            let big = (theme.font_size * 1.8).min(inner * 0.55).max(8.0);
            let small = small_font();
            let (bh, sh) = (text.line_height(big), text.line_height(small));
            let label = self.0.label.borrow().clone();
            let shown = format(value);
            let vw = text.measure(&shown, big).w;
            let hub = if self.0.needle.get() { 8.0 } else { 0.0 };
            let block = bh + if label.is_empty() { 0.0 } else { sh };
            let top = if f.sweep <= std::f32::consts::PI + 0.6 || hub > 0.0 {
                f.center.y - block - hub
            } else {
                f.center.y - block / 2.0
            };
            canvas.draw_text(&shown, Point::new(f.center.x - vw / 2.0, top), big, theme.text);
            if !label.is_empty() {
                let lw = text.measure(&label, small).w;
                canvas.draw_text(&label, Point::new(f.center.x - lw / 2.0, top + bh), small, theme.text_dim);
            }
            if f.sweep < std::f32::consts::TAU - 0.01 {
                let mid = (inner + outer) / 2.0;
                for (end, v) in [(0.0, self.0.min.get()), (1.0, self.0.max.get())] {
                    let s = format(v);
                    let w = text.measure(&s, small).w;
                    let p = f.point(f.angle(end), mid);
                    let y = p.y + (outer - inner) / 2.0 + 2.0;
                    canvas.draw_text(&s, Point::new(p.x - w / 2.0, y), small, theme.text_dim);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_clamped_and_shared_along_the_arc() {
        let g = Gauge::new(100.0, 0.0).value(150.0);
        assert_eq!(g.get(), 100.0);
        assert_eq!(g.share(25.0), 0.25);
        let f = Frame { center: Point::new(0.0, 0.0), radius: 10.0, start: -FRAC_PI_2, sweep: std::f32::consts::PI };
        assert!((f.angle(0.5)).abs() < 1e-6); // straight up
        let p = f.point(f.angle(0.0), 10.0);
        assert!((p.x + 10.0).abs() < 1e-4 && p.y.abs() < 1e-4); // left end
    }

    #[test]
    fn angles_are_centered_on_the_top() {
        assert!(angle_of(0.0, -1.0).abs() < 1e-6);
        assert!((angle_of(-1.0, 0.0) + FRAC_PI_2).abs() < 1e-5);
        assert!((angle_of(1.0, 0.0) - FRAC_PI_2).abs() < 1e-5);
    }
}
