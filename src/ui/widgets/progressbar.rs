use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::animation::{ease_out, request_frame};
use crate::ui::theme;
use crate::ui::widget::{Constraints, Input, Widget, WidgetBase};

const WIDTH: f32 = 200.0;
const HEIGHT: f32 = 6.0;
/// How long the bar takes to glide to a new value.
const ANIMATION: Duration = Duration::from_millis(250);
/// One sweep of the indeterminate bar across the track.
const SWEEP: Duration = Duration::from_millis(1400);
/// Length of the indeterminate bar, as a share of the track.
const SWEEP_LEN: f32 = 0.35;
/// Width of one stripe and the gap after it, along the bar.
const STRIPE: f32 = 16.0;
/// How far the stripes move per second when animated.
const STRIPE_SPEED: f32 = 24.0;
/// Space between segments.
const SEGMENT_GAP: f32 = 3.0;
/// Room above and below the text inside the bar.
const INSIDE_PAD: f32 = 2.0;

type FormatFn = Box<dyn Fn(f32) -> String>;
type CompleteFn = Box<dyn FnMut(&ProgressBar)>;

/// The color a progress bar or ring fills with, by what it means.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProgressKind {
    /// The theme's accent color.
    #[default]
    Accent,
    /// Gray, for something unremarkable.
    Neutral,
    /// Green: going well, or done.
    Success,
    /// Amber: getting close to a limit.
    Warning,
    /// Red: over a limit, or failed.
    Error,
}

impl ProgressKind {
    pub(crate) fn color(self) -> Color {
        let theme = theme::current();
        match self {
            ProgressKind::Accent => theme.accent,
            ProgressKind::Neutral => theme.text_dim,
            ProgressKind::Success => Color::rgb(0x3FB950),
            ProgressKind::Warning => Color::rgb(0xD29922),
            ProgressKind::Error => Color::rgb(0xF85149),
        }
    }
}

/// Where a progress bar writes its value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProgressLabel {
    /// No text (the default).
    #[default]
    None,
    /// Right of the bar, or below it when vertical.
    Outside,
    /// Centered on the bar, which grows tall enough for it.
    Inside,
}

/// A value from 0 to 1 that glides to new values instead of jumping.
/// Shared by `ProgressBar` and `ProgressRing`.
pub(crate) struct Glide {
    /// Target value, 0..=1.
    value: Cell<f32>,
    /// Animation toward `value` in progress: when it started and where it
    /// was then.
    animation: Cell<Option<(Instant, f32)>>,
}

impl Glide {
    pub(crate) fn new() -> Self {
        Glide { value: Cell::new(0.0), animation: Cell::new(None) }
    }

    pub(crate) fn get(&self) -> f32 {
        self.value.get()
    }

    /// Jump straight to `value`.
    pub(crate) fn jump(&self, value: f32) {
        self.value.set(clamp01(value));
        self.animation.set(None);
    }

    /// Glide to `value`; returns false if already there.
    pub(crate) fn set(&self, value: f32) -> bool {
        let value = clamp01(value);
        if value == self.get() {
            return false;
        }
        let from = self.shown();
        self.value.set(value);
        self.animation.set(Some((Instant::now(), from)));
        true
    }

    /// Where it is right now, 0..=1 (between values while gliding).
    pub(crate) fn shown(&self) -> f32 {
        let target = self.get();
        let Some((start, from)) = self.animation.get() else {
            return target;
        };
        let t = start.elapsed().as_secs_f32() / ANIMATION.as_secs_f32();
        if t >= 1.0 {
            self.animation.set(None);
            return target;
        }
        request_frame();
        from + (target - from) * ease_out(t)
    }
}

/// The default way to write a progress value: "42%".
pub(crate) fn percent(v: f32) -> String {
    format!("{:.0}%", v * 100.0)
}

/// Shows how far along something is.
///
/// ```ignore
/// let progress = ProgressBar::new().label(ProgressLabel::Outside);
/// progress.set_value(0.4); // glides from 0 to 40%
/// ```
///
/// When there is no telling how long it will take, make it indeterminate:
/// a bar then sweeps across the track until `set_indeterminate(false)`.
///
/// ```ignore
/// let busy = ProgressBar::new().indeterminate(true);
/// ```
///
/// It can be colored by meaning (`.kind(ProgressKind::Success)`), striped
/// and animated, split into `.segments(n)` for steps, stood up with
/// `.vertical()`, and show a lighter `.buffer(..)` ahead of the value.
///
/// Cloning gives another handle to the same bar, not a copy.
#[derive(Clone)]
pub struct ProgressBar(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    value: Glide,
    /// Lighter fill ahead of the value, 0..=1.
    buffer: Cell<f32>,
    /// `Some(start)` while indeterminate.
    indeterminate: Cell<Option<Instant>>,
    width: Cell<f32>,
    height: Cell<f32>,
    vertical: Cell<bool>,
    kind: Cell<ProgressKind>,
    color: Cell<Option<Color>>,
    track_color: Cell<Option<Color>>,
    striped: Cell<bool>,
    /// `Some(start)` while the stripes move.
    animated: Cell<Option<Instant>>,
    segments: Cell<u32>,
    label: Cell<ProgressLabel>,
    format: RefCell<Option<FormatFn>>,
    /// Room taken by an outside label, worked out in `layout`.
    label_room: Cell<f32>,
    on_complete: RefCell<Option<CompleteFn>>,
}

impl Default for ProgressBar {
    fn default() -> Self {
        Self::new()
    }
}

impl ProgressBar {
    /// An empty, determinate bar.
    pub fn new() -> Self {
        ProgressBar(Rc::new(Inner {
            base: WidgetBase::default(),
            value: Glide::new(),
            buffer: Cell::new(0.0),
            indeterminate: Cell::new(None),
            width: Cell::new(WIDTH),
            height: Cell::new(HEIGHT),
            vertical: Cell::new(false),
            kind: Cell::new(ProgressKind::Accent),
            color: Cell::new(None),
            track_color: Cell::new(None),
            striped: Cell::new(false),
            animated: Cell::new(None),
            segments: Cell::new(1),
            label: Cell::new(ProgressLabel::None),
            format: RefCell::new(None),
            label_room: Cell::new(0.0),
            on_complete: RefCell::new(None),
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

    /// Length in logical pixels (default 200): width, or height when
    /// vertical. Stretches further if the parent asks for more.
    pub fn width(self, width: f32) -> Self {
        self.0.width.set(width.max(0.0));
        self
    }

    /// Thickness in logical pixels (default 6).
    pub fn height(self, height: f32) -> Self {
        self.0.height.set(height.max(1.0));
        self
    }

    /// Stand upright, filling from the bottom. `.width` is then its height.
    pub fn vertical(self) -> Self {
        self.0.vertical.set(true);
        self
    }

    /// Color the bar by meaning: success, warning, error...
    pub fn kind(self, kind: ProgressKind) -> Self {
        self.set_kind(kind);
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

    /// Draw diagonal stripes over the filled part.
    pub fn striped(self, on: bool) -> Self {
        self.0.striped.set(on);
        self
    }

    /// Make the stripes move (and turn them on).
    pub fn animated(self, on: bool) -> Self {
        self.set_animated(on);
        self
    }

    /// Split the track into `n` equal blocks with gaps, for step-by-step
    /// progress (default 1: one solid bar).
    pub fn segments(self, n: u32) -> Self {
        self.0.segments.set(n.max(1));
        self
    }

    /// Show `value` of the way as a lighter fill ahead of the bar, e.g.
    /// how much of a video has loaded.
    pub fn buffer(self, value: f32) -> Self {
        self.set_buffer(value);
        self
    }

    /// Write the value next to or on the bar.
    pub fn label(self, label: ProgressLabel) -> Self {
        self.0.label.set(label);
        self
    }

    /// How the label writes a value (0..=1). Default: "42%".
    pub fn format(self, f: impl Fn(f32) -> String + 'static) -> Self {
        *self.0.format.borrow_mut() = Some(Box::new(f));
        self
    }

    /// The value the bar is at or heading to, 0..=1.
    pub fn get(&self) -> f32 {
        self.0.value.get()
    }

    /// Move to `value` (clamped to 0..=1), gliding there smoothly. Calls
    /// `on_complete` when it reaches 1.
    pub fn set_value(&self, value: f32) {
        if self.0.value.set(value) && self.get() == 1.0 {
            // Take the handler out while it runs, so it may replace itself.
            let Some(mut f) = self.0.on_complete.borrow_mut().take() else {
                return;
            };
            f(self);
            let mut slot = self.0.on_complete.borrow_mut();
            if slot.is_none() {
                *slot = Some(f);
            }
        }
    }

    /// Set the value from a count: `done` of `total` (0 if `total` is 0).
    pub fn set_progress(&self, done: u64, total: u64) {
        let v = if total == 0 { 0.0 } else { done as f64 / total as f64 };
        self.set_value(v as f32);
    }

    /// What to do when `set_value` brings the bar to 100%.
    pub fn on_complete(&self, f: impl FnMut(&ProgressBar) + 'static) {
        *self.0.on_complete.borrow_mut() = Some(Box::new(f));
    }

    /// Sweep a bar back and forth instead of showing the value.
    pub fn set_indeterminate(&self, on: bool) {
        if on != self.is_indeterminate() {
            self.0.indeterminate.set(on.then(Instant::now));
        }
    }

    pub fn is_indeterminate(&self) -> bool {
        self.0.indeterminate.get().is_some()
    }

    pub fn set_kind(&self, kind: ProgressKind) {
        self.0.kind.set(kind);
    }

    pub fn get_kind(&self) -> ProgressKind {
        self.0.kind.get()
    }

    /// Move the stripes (turning them on), or stop them.
    pub fn set_animated(&self, on: bool) {
        if on {
            self.0.striped.set(true);
        }
        if on != self.0.animated.get().is_some() {
            self.0.animated.set(on.then(Instant::now));
        }
    }

    pub fn set_buffer(&self, value: f32) {
        self.0.buffer.set(clamp01(value));
    }

    pub fn get_buffer(&self) -> f32 {
        self.0.buffer.get()
    }

    /// The value written the way the label shows it.
    pub fn format_value(&self, v: f32) -> String {
        match &*self.0.format.borrow() {
            Some(f) => f(v),
            None => percent(v),
        }
    }

    /// Where the bar is drawn to right now, 0..=1 (between values while
    /// gliding).
    fn shown(&self) -> f32 {
        self.0.value.shown()
    }

    fn label_font() -> f32 {
        theme::current().font_size * 0.8
    }

    /// The track: the rect less the room for an outside label.
    fn track(&self) -> Rect {
        let r = self.rect();
        let room = self.0.label_room.get();
        if self.0.vertical.get() {
            Rect::new(r.origin(), Size::new(r.w, (r.h - room).max(0.0)))
        } else {
            Rect::new(r.origin(), Size::new((r.w - room).max(0.0), r.h))
        }
    }

    /// The pieces the track is split into (just one unless segmented).
    fn pieces(&self, track: Rect) -> Vec<Rect> {
        let n = self.0.segments.get();
        let vertical = self.0.vertical.get();
        let len = if vertical { track.h } else { track.w };
        let gap = if n > 1 { SEGMENT_GAP.min(len / n as f32 / 2.0) } else { 0.0 };
        let each = (len - gap * (n - 1) as f32) / n as f32;
        (0..n)
            .map(|k| {
                let off = k as f32 * (each + gap);
                if vertical {
                    // The first piece is at the bottom.
                    let y = track.y + track.h - off - each;
                    Rect::new(Point::new(track.x, y), Size::new(track.w, each))
                } else {
                    Rect::new(Point::new(track.x + off, track.y), Size::new(each, track.h))
                }
            })
            .collect()
    }

    /// The part of `piece` between `from` and `to` (0..=1 of the whole track).
    fn part(&self, track: Rect, piece: Rect, from: f32, to: f32) -> Rect {
        if self.0.vertical.get() {
            let top = (track.y + track.h * (1.0 - to)).max(piece.y);
            let bottom = (track.y + track.h * (1.0 - from)).min(piece.y + piece.h);
            Rect::new(Point::new(piece.x, top), Size::new(piece.w, (bottom - top).max(0.0)))
        } else {
            let left = (track.x + track.w * from).max(piece.x);
            let right = (track.x + track.w * to).min(piece.x + piece.w);
            Rect::new(Point::new(left, piece.y), Size::new((right - left).max(0.0), piece.h))
        }
    }

    fn fill_color(&self) -> Color {
        self.0.color.get().unwrap_or_else(|| self.0.kind.get().color())
    }
}

fn clamp01(v: f32) -> f32 {
    if v.is_nan() {
        0.0
    } else {
        v.clamp(0.0, 1.0)
    }
}

/// `color` with its alpha scaled by `k` (0..=1).
fn fade(color: Color, k: f32) -> Color {
    Color { a: (color.a as f32 * k.clamp(0.0, 1.0)) as u8, ..color }
}

/// The indeterminate bar's span (start, end) along the track, 0..=1 and
/// clipped to it, `elapsed` into the animation.
fn sweep(elapsed: Duration) -> (f32, f32) {
    let t = (elapsed.as_secs_f32() / SWEEP.as_secs_f32()).fract();
    // Enters from the left, leaves at the right.
    let start = -SWEEP_LEN + (1.0 + SWEEP_LEN) * t;
    (start.max(0.0), (start + SWEEP_LEN).min(1.0))
}

/// Whether `p` is on a stripe: bands at 45 degrees, `offset` along.
fn on_stripe(p: Point, offset: f32) -> bool {
    (p.x - p.y - offset).rem_euclid(STRIPE) < STRIPE / 2.0
}

impl Widget for ProgressBar {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let vertical = self.0.vertical.get();
        let (len, mut thick) = (self.0.width.get(), self.0.height.get());
        let mut room = 0.0;
        match self.0.label.get() {
            ProgressLabel::None => {}
            ProgressLabel::Outside => {
                let m = text.measure(&self.format_value(1.0), Self::label_font());
                room = theme::current().spacing + if vertical { m.h } else { m.w };
                if vertical {
                    thick = thick.max(m.w);
                } else {
                    thick = thick.max(m.h);
                }
            }
            ProgressLabel::Inside => {
                let m = text.measure(&self.format_value(1.0), Self::label_font());
                thick = thick.max(if vertical { m.w } else { m.h } + 2.0 * INSIDE_PAD);
            }
        }
        self.0.label_room.set(room);
        let natural = if vertical {
            Size::new(thick, len + room)
        } else {
            Size::new(len + room, thick)
        };
        let size = constraints.constrain(natural);
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, _input: &Input) {
        let theme = theme::current();
        let vertical = self.0.vertical.get();
        let mut track = self.track();
        // An outside label can make the rect thicker than the bar.
        let thick = self.0.height.get();
        if self.0.label.get() == ProgressLabel::Outside {
            if vertical && track.w > thick {
                track = Rect::new(Point::new(track.x + (track.w - thick) / 2.0, track.y), Size::new(thick, track.h));
            } else if !vertical && track.h > thick {
                track = Rect::new(Point::new(track.x, track.y + (track.h - thick) / 2.0), Size::new(track.w, thick));
            }
        }
        let radius = track.w.min(track.h) / 2.0;
        let pieces = self.pieces(track);
        let track_color = self.0.track_color.get().unwrap_or(theme.border);
        for piece in &pieces {
            canvas.fill_rounded_rect(*piece, radius.min(piece.w / 2.0).min(piece.h / 2.0), track_color);
        }

        let color = self.fill_color();
        let indeterminate = self.0.indeterminate.get();
        let (from, to) = match indeterminate {
            Some(start) => {
                request_frame();
                sweep(start.elapsed())
            }
            None => (0.0, self.shown()),
        };
        let buffer = self.0.buffer.get();
        let stripes = self.0.striped.get().then(|| match self.0.animated.get() {
            Some(start) => {
                request_frame();
                start.elapsed().as_secs_f32() * STRIPE_SPEED
            }
            None => 0.0,
        });
        for piece in &pieces {
            let round = |r: Rect| radius.min(r.w / 2.0).min(r.h / 2.0);
            if indeterminate.is_none() && buffer > to {
                let b = self.part(track, *piece, to, buffer);
                if b.w > 0.0 && b.h > 0.0 {
                    canvas.fill_rounded_rect(b, round(b), fade(color, 0.35));
                }
            }
            let bar = self.part(track, *piece, from, to);
            if bar.w <= 0.0 || bar.h <= 0.0 {
                continue;
            }
            canvas.fill_rounded_rect(bar, round(bar), color);
            if let Some(offset) = stripes {
                let light = fade(theme.on_accent, 0.22);
                let rr = round(bar);
                canvas.with_clip(bar, |c| {
                    c.fill_shape(bar, light, |p| {
                        on_stripe(p, offset) && rounded_contains(bar, rr, p)
                    })
                });
            }
        }

        if indeterminate.is_some() {
            return;
        }
        let text = self.format_value(self.get());
        let font = Self::label_font();
        let m = canvas.text().measure(&text, font);
        match self.0.label.get() {
            ProgressLabel::None => {}
            ProgressLabel::Outside => {
                let r = self.rect();
                let pos = if vertical {
                    Point::new(r.x + (r.w - m.w) / 2.0, r.y + r.h - m.h)
                } else {
                    Point::new(r.x + r.w - m.w, r.y + (r.h - m.h) / 2.0)
                };
                canvas.draw_text(&text, pos, font, theme.text_dim);
            }
            ProgressLabel::Inside => {
                let pos = Point::new(track.x + (track.w - m.w) / 2.0, track.y + (track.h - m.h) / 2.0);
                // Light on the filled part, normal text on the rest.
                let filled = self.part(track, track, 0.0, self.shown());
                canvas.with_clip(track, |c| c.draw_text(&text, pos, font, theme.text));
                canvas.with_clip(filled, |c| c.draw_text(&text, pos, font, theme.on_accent));
            }
        }
    }
}

/// Whether `p` is inside `r` with corners rounded by `radius`.
fn rounded_contains(r: Rect, radius: f32, p: Point) -> bool {
    let cx = p.x.clamp(r.x + radius, r.x + r.w - radius);
    let cy = p.y.clamp(r.y + radius, r.y + r.h - radius);
    (p.x - cx).powi(2) + (p.y - cy).powi(2) <= radius * radius
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Duration;

    use super::{on_stripe, percent, sweep, ProgressBar, ProgressKind, ANIMATION, STRIPE};
    use crate::prelude::*;

    #[test]
    fn values_are_clamped() {
        let p = ProgressBar::new().value(2.0);
        assert_eq!(p.get(), 1.0);
        p.set_value(-1.0);
        assert_eq!(p.get(), 0.0);
        p.set_value(f32::NAN);
        assert_eq!(p.get(), 0.0);
        p.set_progress(3, 4);
        assert_eq!(p.get(), 0.75);
        p.set_progress(3, 0);
        assert_eq!(p.get(), 0.0);
        assert_eq!(ProgressBar::new().buffer(1.5).get_buffer(), 1.0);
    }

    #[test]
    fn glides_to_new_values() {
        let p = ProgressBar::new();
        p.set_value(1.0);
        let early = p.shown();
        assert!(early < 0.5, "starts near the old value, got {early}");
        std::thread::sleep(ANIMATION + Duration::from_millis(20));
        assert_eq!(p.shown(), 1.0);
        // The builder jumps straight there.
        assert_eq!(ProgressBar::new().value(0.5).shown(), 0.5);
    }

    #[test]
    fn indeterminate_sweeps_across() {
        let p = ProgressBar::new().indeterminate(true);
        assert!(p.is_indeterminate());
        p.set_indeterminate(false);
        assert!(!p.is_indeterminate());

        assert_eq!(sweep(Duration::ZERO), (0.0, 0.0));
        let (a, b) = sweep(super::SWEEP / 2);
        assert!(a > 0.0 && b < 1.0 && b > a);
    }

    #[test]
    fn completes_once_at_full() {
        let done = Rc::new(Cell::new(0));
        let p = ProgressBar::new();
        let d = done.clone();
        p.on_complete(move |_| d.set(d.get() + 1));
        p.set_value(0.5);
        p.set_value(1.0);
        p.set_value(1.0);
        assert_eq!(done.get(), 1);
    }

    #[test]
    fn labels_and_segments() {
        assert_eq!(percent(0.425), "42%");
        let p = ProgressBar::new().format(|v| format!("{} of 8", (v * 8.0).round()));
        assert_eq!(p.format_value(0.5), "4 of 8");

        let s = ProgressBar::new().segments(4);
        let track = Rect::new(Point::ZERO, Size::new(100.0, 6.0));
        let pieces = s.pieces(track);
        assert_eq!(pieces.len(), 4);
        assert!((pieces[3].x + pieces[3].w - 100.0).abs() < 1e-3);
        // Half the track covers the first two pieces exactly.
        let half = s.part(track, pieces[1], 0.0, 0.5);
        assert!((half.w - pieces[1].w).abs() < 0.01);
        assert_eq!(s.part(track, pieces[2], 0.0, 0.5).w, 0.0);

        let v = ProgressBar::new().vertical().segments(2);
        let track = Rect::new(Point::ZERO, Size::new(6.0, 100.0));
        assert!(v.pieces(track)[0].y > 50.0); // the first piece is at the bottom
    }

    #[test]
    fn kinds_and_stripes() {
        let p = ProgressBar::new().kind(ProgressKind::Error).animated(true);
        assert_eq!(p.get_kind(), ProgressKind::Error);
        assert!(p.0.striped.get());
        assert_ne!(ProgressKind::Success.color(), ProgressKind::Error.color());
        assert!(on_stripe(Point::new(1.0, 0.0), 0.0));
        assert!(!on_stripe(Point::new(STRIPE / 2.0 + 1.0, 0.0), 0.0));
    }
}
