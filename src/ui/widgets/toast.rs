use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::animation::{ease_out, request_frame};
use crate::ui::theme;
use crate::ui::timer::after;
use crate::ui::widget::{Constraints, Input, Widget, WidgetBase};
use crate::ui::window::Window;

/// How long a toast stays up by default.
const DEFAULT_DURATION: Duration = Duration::from_secs(4);
const FADE_IN: Duration = Duration::from_millis(150);
const FADE_OUT: Duration = Duration::from_millis(300);
/// Space between the toasts and the window's edges.
const MARGIN: f32 = 16.0;
/// Space between stacked toasts.
const GAP: f32 = 8.0;
const PAD_X: f32 = 14.0;
const PAD_Y: f32 = 10.0;
/// Width of the colored stripe at a toast's left edge.
const STRIPE: f32 = 4.0;
/// Longest a toast's text runs before wrapping.
const MAX_TEXT_W: f32 = 320.0;
/// How far a toast slides in from.
const SLIDE: f32 = 12.0;

/// What a toast is about; decides its color.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToastKind {
    #[default]
    Info,
    Success,
    Warning,
    Error,
}

impl ToastKind {
    fn color(self) -> Color {
        match self {
            ToastKind::Info => theme::current().accent,
            ToastKind::Success => Color::rgb(0x3FB950),
            ToastKind::Warning => Color::rgb(0xD29922),
            ToastKind::Error => Color::rgb(0xF85149),
        }
    }
}

/// Where in the window a toast shows up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToastPosition {
    TopLeft,
    TopCenter,
    TopRight,
    BottomLeft,
    BottomCenter,
    #[default]
    BottomRight,
}

impl ToastPosition {
    const ALL: [ToastPosition; 6] = [
        ToastPosition::TopLeft,
        ToastPosition::TopCenter,
        ToastPosition::TopRight,
        ToastPosition::BottomLeft,
        ToastPosition::BottomCenter,
        ToastPosition::BottomRight,
    ];

    fn is_top(self) -> bool {
        matches!(self, ToastPosition::TopLeft | ToastPosition::TopCenter | ToastPosition::TopRight)
    }

    /// The direction (x, y) a toast slides in along: from the nearest side
    /// edge, or from the top/bottom edge for the centered ones.
    fn slide(self) -> (f32, f32) {
        match self {
            ToastPosition::TopLeft | ToastPosition::BottomLeft => (-1.0, 0.0),
            ToastPosition::TopRight | ToastPosition::BottomRight => (1.0, 0.0),
            ToastPosition::TopCenter => (0.0, -1.0),
            ToastPosition::BottomCenter => (0.0, 1.0),
        }
    }
}

/// A short notification in a corner (bottom-right by default) or at the
/// top/bottom center of the window. It fades out
/// on its own after a few seconds, or when clicked. Newer toasts sit nearest
/// the window's edge and push older ones inward. `scale` makes one toast
/// bigger or smaller (on top of the UI scale).
///
/// ```ignore
/// Toast::new("File saved").kind(ToastKind::Success).show(&window);
/// Toast::new("Connection lost").kind(ToastKind::Error)
///     .duration(Duration::from_secs(8))
///     .show(&button.window());
/// Toast::new("Update available").position(ToastPosition::TopCenter).scale(1.5)
///     .show(&window);
/// ```
///
/// Cloning gives another handle to the same toast, not a copy.
#[derive(Clone)]
pub struct Toast(Rc<Inner>);

struct Inner {
    text: String,
    kind: Cell<ToastKind>,
    duration: Cell<Duration>,
    position: Cell<ToastPosition>,
    scale: Cell<f32>,
    shown_at: Cell<Option<Instant>>,
    /// When it started fading out early (clicked, or `dismiss`).
    dismissed_at: Cell<Option<Instant>>,
    rect: Cell<Rect>,
    /// Its text, wrapped to lines, and their height.
    lines: RefCell<Vec<String>>,
    line_height: Cell<f32>,
    /// The font size it was laid out with.
    font_size: Cell<f32>,
}

impl Toast {
    pub fn new(text: impl Into<String>) -> Self {
        Toast(Rc::new(Inner {
            text: text.into(),
            kind: Cell::new(ToastKind::Info),
            duration: Cell::new(DEFAULT_DURATION),
            position: Cell::new(ToastPosition::default()),
            scale: Cell::new(1.0),
            shown_at: Cell::new(None),
            dismissed_at: Cell::new(None),
            rect: Cell::new(Rect::default()),
            lines: RefCell::new(Vec::new()),
            line_height: Cell::new(0.0),
            font_size: Cell::new(0.0),
        }))
    }

    /// Info (the default), success, warning or error.
    pub fn kind(self, kind: ToastKind) -> Self {
        self.0.kind.set(kind);
        self
    }

    /// How long it stays before fading out (default 4 seconds).
    pub fn duration(self, duration: Duration) -> Self {
        self.0.duration.set(duration);
        self
    }

    /// Where it shows up (default bottom-right).
    pub fn position(self, position: ToastPosition) -> Self {
        self.0.position.set(position);
        self
    }

    /// Size multiplier for its text, padding and width (default 1.0,
    /// clamped to 0.25..=5). Applies on top of the UI scale.
    pub fn scale(self, factor: f32) -> Self {
        let factor = if factor.is_finite() { factor.clamp(0.25, 5.0) } else { 1.0 };
        self.0.scale.set(factor);
        self
    }

    pub fn text(&self) -> &str {
        &self.0.text
    }

    /// Show it in `window`. Returns another handle, e.g. to `dismiss` it.
    pub fn show(&self, window: &Window) -> Toast {
        self.0.shown_at.set(Some(Instant::now()));
        self.0.dismissed_at.set(None);
        window.toasts().push(self.clone());
        // Wake up when it should start fading (timers repaint windows).
        after(self.0.duration.get(), || {});
        self.clone()
    }

    /// Start fading it out now.
    pub fn dismiss(&self) {
        if self.0.dismissed_at.get().is_none() {
            self.0.dismissed_at.set(Some(Instant::now()));
            request_frame();
        }
    }

    /// How visible it is at `now`, 0..=1, and whether it is still animating.
    /// `None` once it has faded out completely.
    fn opacity(&self, now: Instant) -> Option<(f32, bool)> {
        let shown = self.0.shown_at.get()?;
        let fade_from = match self.0.dismissed_at.get() {
            Some(d) => d.min(shown + self.0.duration.get()),
            None => shown + self.0.duration.get(),
        };
        let since = |t: Instant| now.saturating_duration_since(t).as_secs_f32();
        if now >= fade_from {
            let k = since(fade_from) / FADE_OUT.as_secs_f32();
            return (k < 1.0).then_some((1.0 - k, true));
        }
        let k = since(shown) / FADE_IN.as_secs_f32();
        Some((k.min(1.0), k < 1.0))
    }
}

/// A window's toasts, drawn above its content and dialogs.
#[derive(Clone)]
pub(crate) struct ToastStack(Rc<StackInner>);

struct StackInner {
    base: WidgetBase,
    /// Oldest first.
    toasts: RefCell<Vec<Toast>>,
}

impl ToastStack {
    pub(crate) fn new() -> Self {
        ToastStack(Rc::new(StackInner {
            base: WidgetBase::default(),
            toasts: RefCell::new(Vec::new()),
        }))
    }

    fn push(&self, toast: Toast) {
        let mut toasts = self.0.toasts.borrow_mut();
        toasts.retain(|t| !Rc::ptr_eq(&t.0, &toast.0));
        toasts.push(toast);
    }

    /// The toasts not yet faded out, oldest first.
    #[cfg(test)]
    fn toasts(&self) -> Vec<Toast> {
        self.0.toasts.borrow().clone()
    }

    /// A press at `at`: dismiss the toast there, if any. Returns whether
    /// one was hit.
    pub(crate) fn press(&self, at: Point) -> bool {
        let hit = self
            .0
            .toasts
            .borrow()
            .iter()
            .find(|t| t.0.rect.get().contains(at))
            .cloned();
        if let Some(toast) = &hit {
            toast.dismiss();
        }
        hit.is_some()
    }
}

impl Widget for ToastStack {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    /// `origin` and `constraints.max` are the window's content area; the
    /// toasts stack up from its bottom-right corner.
    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let now = Instant::now();
        self.0
            .toasts
            .borrow_mut()
            .retain(|t| t.opacity(now).is_some());
        let base_font = theme::current().font_size;
        let area = Rect::new(origin, constraints.max);
        let mut bounds: Option<Rect> = None;
        let toasts = self.0.toasts.borrow();
        for position in ToastPosition::ALL {
            // Distance from the window's top (or bottom) edge to the next toast.
            let mut offset = MARGIN;
            for toast in toasts.iter().rev().filter(|t| t.0.position.get() == position) {
                let k = toast.0.scale.get();
                let font = base_font * k;
                let line_h = text.line_height(font);
                let (pad_x, pad_y, stripe) = (PAD_X * k, PAD_Y * k, STRIPE * k);
                let max_text =
                    (MAX_TEXT_W * k).min(area.w - 2.0 * MARGIN - 2.0 * pad_x - stripe).max(40.0);
                let lines = wrap(text, &toast.0.text, font, max_text);
                let text_w = lines.iter().map(|l| text.measure(l, font).w).fold(0.0, f32::max);
                let size = Size::new(
                    text_w + 2.0 * pad_x + stripe,
                    lines.len().max(1) as f32 * line_h + 2.0 * pad_y,
                );
                let x = match position {
                    ToastPosition::TopLeft | ToastPosition::BottomLeft => area.x + MARGIN,
                    ToastPosition::TopCenter | ToastPosition::BottomCenter => {
                        area.x + (area.w - size.w) / 2.0
                    }
                    ToastPosition::TopRight | ToastPosition::BottomRight => {
                        area.x + area.w - MARGIN - size.w
                    }
                }
                .max(area.x);
                let y = if position.is_top() {
                    area.y + offset
                } else {
                    area.y + area.h - offset - size.h
                };
                let rect = Rect::new(Point::new(x, y), size);
                toast.0.rect.set(rect);
                toast.0.line_height.set(line_h);
                toast.0.font_size.set(font);
                *toast.0.lines.borrow_mut() = lines;
                offset += size.h + GAP;
                bounds = Some(match bounds {
                    None => rect,
                    Some(b) => union(b, rect),
                });
            }
        }
        let bounds = bounds.unwrap_or_default();
        self.0.base.set_rect(bounds);
        Size::new(bounds.w, bounds.h)
    }

    fn paint(&self, canvas: &mut Canvas, _input: &Input) {
        let t = theme::current();
        let now = Instant::now();
        for toast in self.0.toasts.borrow().iter() {
            let Some((k, animating)) = toast.opacity(now) else {
                continue;
            };
            if animating {
                request_frame();
            }
            let fade = |c: Color| Color {
                a: (c.a as f32 * k) as u8,
                ..c
            };
            let scale = toast.0.scale.get();
            let radius = t.radius * scale;
            let stripe_w = STRIPE * scale;
            let (dx, dy) = toast.0.position.get().slide();
            let slide = SLIDE * scale * (1.0 - ease_out(k));
            let mut rect = toast.0.rect.get();
            rect.x += dx * slide;
            rect.y += dy * slide;
            canvas.fill_rounded_rect(
                Rect::new(Point::new(rect.x, rect.y + 2.0 * scale), Size::new(rect.w, rect.h)),
                radius,
                fade(Color::rgba(0x000000, 60)),
            );
            canvas.fill_rounded_rect(rect, radius, fade(t.border));
            canvas.fill_rounded_rect(rect.inset(1.0), radius - 1.0, fade(t.surface));
            let stripe = Rect::new(
                Point::new(rect.x + 1.0, rect.y + 1.0),
                Size::new(stripe_w, rect.h - 2.0),
            );
            canvas.with_clip(stripe, |c| {
                c.fill_rounded_rect(rect.inset(1.0), radius - 1.0, fade(toast.0.kind.get().color()));
            });
            let line_h = toast.0.line_height.get();
            let font = toast.0.font_size.get();
            for (i, line) in toast.0.lines.borrow().iter().enumerate() {
                let at = Point::new(
                    rect.x + stripe_w + PAD_X * scale,
                    rect.y + PAD_Y * scale + i as f32 * line_h,
                );
                canvas.draw_text(line, at, font, fade(t.text));
            }
        }
    }
}

fn union(a: Rect, b: Rect) -> Rect {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    let r = (a.x + a.w).max(b.x + b.w);
    let bottom = (a.y + a.h).max(b.y + b.h);
    Rect::new(Point::new(x, y), Size::new(r - x, bottom - y))
}

/// Break `s` into lines no wider than `max` (a word longer than that gets a
/// line of its own). `\n` always breaks.
pub(crate) fn wrap(text: &Text, s: &str, font: f32, max: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for para in s.split('\n') {
        let mut line = String::new();
        for word in para.split(' ') {
            let candidate = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if !line.is_empty() && text.measure(&candidate, font).w > max {
                lines.push(std::mem::replace(&mut line, word.to_string()));
            } else {
                line = candidate;
            }
        }
        lines.push(line);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fades_in_stays_and_fades_out() {
        let toast = Toast::new("hi").duration(Duration::from_secs(2));
        assert!(toast.opacity(Instant::now()).is_none()); // not shown yet
        let window = Window::new("test");
        toast.show(&window);
        let start = toast.0.shown_at.get().unwrap();
        let at = |ms: u64| toast.opacity(start + Duration::from_millis(ms));
        assert_eq!(at(0), Some((0.0, true)));
        assert_eq!(at(1000), Some((1.0, false)));
        let (k, animating) = at(2150).unwrap();
        assert!(k > 0.0 && k < 1.0 && animating);
        assert_eq!(at(2400), None);
    }

    #[test]
    fn stack_in_the_corner_and_click_to_dismiss() {
        let Ok(text) = Text::load_default() else { return };
        let window = Window::new("test");
        let first = Toast::new("First").show(&window);
        let second = Toast::new("Second, a much longer message that will need to wrap onto more lines")
            .kind(ToastKind::Error)
            .show(&window);
        let stack = window.toasts();
        stack.layout(&text, Point::ZERO, Constraints::loose(Size::new(500.0, 400.0)));
        let (a, b) = (first.0.rect.get(), second.0.rect.get());
        // Newest at the bottom, both inside the window's right edge.
        assert!(a.y + a.h <= b.y);
        assert!(b.y + b.h <= 400.0 - MARGIN + 0.01);
        assert!(a.x + a.w <= 500.0 && b.x + b.w <= 500.0 && b.x >= 0.0);
        assert!(second.0.lines.borrow().len() > 1);

        assert!(!stack.press(Point::new(1.0, 1.0)));
        assert!(stack.press(Point::new(a.x + 5.0, a.y + 5.0)));
        assert!(first.0.dismissed_at.get().is_some());
    }

    #[test]
    fn positions_stack_from_their_edge() {
        let Ok(text) = Text::load_default() else { return };
        let window = Window::new("test");
        let tl1 = Toast::new("a").position(ToastPosition::TopLeft).show(&window);
        let tl2 = Toast::new("b").position(ToastPosition::TopLeft).show(&window);
        let tc = Toast::new("c").position(ToastPosition::TopCenter).show(&window);
        let bc = Toast::new("d").position(ToastPosition::BottomCenter).show(&window);
        let br = Toast::new("e").show(&window);
        let (w, h) = (600.0, 400.0);
        window.toasts().layout(&text, Point::ZERO, Constraints::loose(Size::new(w, h)));
        let (a, b) = (tl1.0.rect.get(), tl2.0.rect.get());
        // Newest nearest the top edge.
        assert!((b.y - MARGIN).abs() < 0.01 && (b.x - MARGIN).abs() < 0.01);
        assert!(b.y + b.h <= a.y);
        let c = tc.0.rect.get();
        assert!((c.x + c.w / 2.0 - w / 2.0).abs() < 0.01 && (c.y - MARGIN).abs() < 0.01);
        let d = bc.0.rect.get();
        assert!((d.x + d.w / 2.0 - w / 2.0).abs() < 0.01);
        assert!((d.y + d.h - (h - MARGIN)).abs() < 0.01);
        // Each corner has its own stack.
        let e = br.0.rect.get();
        assert!((e.y + e.h - (h - MARGIN)).abs() < 0.01);
        assert!((e.x + e.w - (w - MARGIN)).abs() < 0.01);
    }

    #[test]
    fn scale_makes_it_bigger() {
        let Ok(text) = Text::load_default() else { return };
        let window = Window::new("test");
        let small = Toast::new("Same text").position(ToastPosition::TopLeft).show(&window);
        let big = Toast::new("Same text").scale(2.0).show(&window);
        window.toasts().layout(&text, Point::ZERO, Constraints::loose(Size::new(800.0, 600.0)));
        let (s, b) = (small.0.rect.get(), big.0.rect.get());
        assert!(b.w > s.w * 1.8 && b.h > s.h * 1.8);
        assert_eq!(big.0.font_size.get(), small.0.font_size.get() * 2.0);
        assert_eq!(Toast::new("x").scale(f32::NAN).0.scale.get(), 1.0);
    }

    #[test]
    fn showing_again_does_not_duplicate() {
        let window = Window::new("test");
        let toast = Toast::new("x");
        toast.show(&window);
        toast.show(&window);
        assert_eq!(window.toasts().toasts().len(), 1);
    }
}
