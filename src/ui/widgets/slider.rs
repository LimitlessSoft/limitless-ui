use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::theme;
use crate::ui::widget::{Constraints, DragFn, Input, Key, Widget, WidgetBase};

/// Default length along the slider's direction.
const LENGTH: f32 = 200.0;
/// Size across the slider's direction: room for the thumb.
const THICKNESS: f32 = 20.0;
const TRACK: f32 = 4.0;
const THUMB: f32 = 16.0;
/// Width of the focus ring around the thumb.
const RING: f32 = 2.0;

type ChangeFn = Box<dyn FnMut(&Slider, f64)>;

/// Picks a number between `min` and `max` by dragging a thumb along a track.
///
/// ```ignore
/// let volume = Slider::new(0.0, 100.0).step(5.0).value(50.0);
/// volume.on_change(|_, v| println!("volume: {v}"));
/// ```
///
/// Press anywhere on the track to jump there and keep dragging. While it
/// has focus (after a press), the arrow keys move it one step, Home and
/// End to the ends. `.vertical()` stands it up, with `max` at the top.
///
/// Cloning gives another handle to the same slider, not a copy.
#[derive(Clone)]
pub struct Slider(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    min: Cell<f64>,
    max: Cell<f64>,
    /// 0 = continuous.
    step: Cell<f64>,
    value: Cell<f64>,
    vertical: Cell<bool>,
    length: Cell<f32>,
    dragging: Cell<bool>,
    on_change: RefCell<Option<ChangeFn>>,
}

impl Slider {
    /// A slider from `min` to `max` (swapped if given the wrong way round),
    /// starting at `min`, with no step.
    pub fn new(min: f64, max: f64) -> Self {
        let (min, max) = if min <= max { (min, max) } else { (max, min) };
        Slider(Rc::new(Inner {
            base: WidgetBase::default(),
            min: Cell::new(min),
            max: Cell::new(max),
            step: Cell::new(0.0),
            value: Cell::new(min),
            vertical: Cell::new(false),
            length: Cell::new(LENGTH),
            dragging: Cell::new(false),
            on_change: RefCell::new(None),
        }))
    }

    /// Only allow `min + n * step` (and `max`). 0 (the default) allows any
    /// value; arrow keys then move 1/100 of the range.
    pub fn step(self, step: f64) -> Self {
        self.0.step.set(if step.is_finite() { step.max(0.0) } else { 0.0 });
        self.0.value.set(self.snap(self.0.value.get()));
        self
    }

    /// Start at `value`, without calling `on_change`.
    pub fn value(self, value: f64) -> Self {
        self.0.value.set(self.snap(value));
        self
    }

    /// Stand upright: `min` at the bottom, `max` at the top.
    pub fn vertical(self) -> Self {
        self.0.vertical.set(true);
        self
    }

    /// Length of the track in logical pixels (default 200): width, or
    /// height when vertical.
    pub fn length(self, length: f32) -> Self {
        self.0.length.set(length.max(THUMB));
        self
    }

    pub fn get(&self) -> f64 {
        self.0.value.get()
    }

    pub fn min(&self) -> f64 {
        self.0.min.get()
    }

    pub fn max(&self) -> f64 {
        self.0.max.get()
    }

    /// Move to `value` (clamped and snapped to the step). Calls `on_change`
    /// if the value actually changes.
    pub fn set_value(&self, value: f64) {
        let value = self.snap(value);
        if value == self.get() {
            return;
        }
        self.0.value.set(value);
        self.fire();
    }

    /// Change the range; the value is clamped into it (without `on_change`).
    pub fn set_range(&self, min: f64, max: f64) {
        let (min, max) = if min <= max { (min, max) } else { (max, min) };
        self.0.min.set(min);
        self.0.max.set(max);
        self.0.value.set(self.snap(self.get()));
    }

    /// What to do when the user (or `set_value`) changes the value. Gets
    /// this slider and the new value.
    pub fn on_change(&self, f: impl FnMut(&Slider, f64) + 'static) {
        *self.0.on_change.borrow_mut() = Some(Box::new(f));
    }

    fn fire(&self) {
        // Take the handler out while it runs, so it may call `on_change` itself.
        let Some(mut f) = self.0.on_change.borrow_mut().take() else {
            return;
        };
        f(self, self.get());
        let mut slot = self.0.on_change.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }

    /// Clamp into the range and round to the nearest step.
    fn snap(&self, value: f64) -> f64 {
        let (min, max, step) = (self.min(), self.max(), self.0.step.get());
        if !value.is_finite() {
            return self.get().clamp(min, max);
        }
        let value = value.clamp(min, max);
        let mut v = value;
        if step > 0.0 {
            v = min + ((v - min) / step).round() * step;
            // Keep max reachable even when the range is not a whole number of steps.
            if v > max || max - value < (v - value).abs() {
                v = max;
            }
        }
        v.clamp(min, max)
    }

    /// One arrow-key move.
    fn key_step(&self) -> f64 {
        let step = self.0.step.get();
        if step > 0.0 {
            step
        } else {
            (self.max() - self.min()) / 100.0
        }
    }

    /// 0..=1: how far along the range the value is.
    fn fraction(&self) -> f32 {
        let range = self.max() - self.min();
        if range <= 0.0 {
            0.0
        } else {
            ((self.get() - self.min()) / range) as f32
        }
    }

    /// The part of the rect the thumb's center travels along: (start, length).
    fn travel(&self) -> (f32, f32) {
        let r = self.rect();
        if self.0.vertical.get() {
            (r.y + r.h - THUMB / 2.0, -(r.h - THUMB).max(0.0))
        } else {
            (r.x + THUMB / 2.0, (r.w - THUMB).max(0.0))
        }
    }

    /// The value under the pointer at `p`.
    fn value_at(&self, p: Point) -> f64 {
        let (start, len) = self.travel();
        let pos = if self.0.vertical.get() { p.y } else { p.x };
        let t = if len == 0.0 { 0.0 } else { ((pos - start) / len).clamp(0.0, 1.0) };
        self.min() + (self.max() - self.min()) * t as f64
    }

    fn thumb_center(&self) -> Point {
        let r = self.rect();
        let (start, len) = self.travel();
        let along = start + len * self.fraction();
        if self.0.vertical.get() {
            Point::new(r.x + r.w / 2.0, along)
        } else {
            Point::new(along, r.y + r.h / 2.0)
        }
    }
}

impl Widget for Slider {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let len = self.0.length.get();
        let natural = if self.0.vertical.get() {
            Size::new(THICKNESS, len)
        } else {
            Size::new(len, THICKNESS)
        };
        let size = constraints.constrain(natural);
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let theme = theme::current();
        let r = self.rect();
        let vertical = self.0.vertical.get();
        let c = self.thumb_center();

        // Track, and the filled part from min up to the thumb.
        let (track, filled) = if vertical {
            let x = r.x + (r.w - TRACK) / 2.0;
            let top = r.y + THUMB / 2.0 - TRACK / 2.0;
            let bottom = r.y + r.h - THUMB / 2.0 + TRACK / 2.0;
            (
                Rect::new(Point::new(x, top), Size::new(TRACK, (bottom - top).max(0.0))),
                Rect::new(Point::new(x, c.y), Size::new(TRACK, (bottom - c.y).max(0.0))),
            )
        } else {
            let y = r.y + (r.h - TRACK) / 2.0;
            let left = r.x + THUMB / 2.0 - TRACK / 2.0;
            let right = r.x + r.w - THUMB / 2.0 + TRACK / 2.0;
            (
                Rect::new(Point::new(left, y), Size::new((right - left).max(0.0), TRACK)),
                Rect::new(Point::new(left, y), Size::new((c.x - left).max(0.0), TRACK)),
            )
        };
        canvas.fill_rounded_rect(track, TRACK / 2.0, theme.border);
        canvas.fill_rounded_rect(filled, TRACK / 2.0, theme.accent);

        let thumb = Rect::new(
            Point::new(c.x - THUMB / 2.0, c.y - THUMB / 2.0),
            Size::new(THUMB, THUMB),
        );
        let hover = input.mouse.is_some_and(|p| r.contains(p));
        if input.pressed_at.is_none() {
            self.0.dragging.set(false);
        }
        let color = if self.0.dragging.get() {
            theme.accent_pressed
        } else if hover {
            theme.accent_hover
        } else {
            theme.accent
        };
        if self.has_focus() {
            // A ring just outside the thumb.
            let outer = THUMB / 2.0 + RING * 2.0;
            let inner = THUMB / 2.0 + RING;
            let area = Rect::new(
                Point::new(c.x - outer, c.y - outer),
                Size::new(2.0 * outer, 2.0 * outer),
            );
            canvas.fill_shape(area, theme.accent, |p| {
                let d2 = (p.x - c.x).powi(2) + (p.y - c.y).powi(2);
                d2 <= outer * outer && d2 >= inner * inner
            });
        }
        canvas.fill_rounded_rect(thumb, THUMB / 2.0, color);
        canvas.fill_rounded_rect(thumb.inset(THUMB * 0.3), THUMB * 0.2, theme.on_accent);
    }

    fn drag_start(&self, at: Point) -> Option<DragFn> {
        if !self.rect().contains(at) {
            return None;
        }
        self.focus();
        self.0.dragging.set(true);
        self.set_value(self.value_at(at));
        let slider = self.clone();
        Some(Box::new(move |p| slider.set_value(slider.value_at(p))))
    }

    fn key(&self, key: &Key) -> bool {
        let step = self.key_step();
        match key {
            Key::Left | Key::Down => self.set_value(self.get() - step),
            Key::Right | Key::Up => self.set_value(self.get() + step),
            Key::Home => self.set_value(self.min()),
            Key::End => self.set_value(self.max()),
            _ => return false,
        }
        true
    }

    fn focusable(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::Slider;
    use crate::prelude::*;

    #[test]
    fn values_are_clamped_and_snapped() {
        let s = Slider::new(0.0, 10.0).step(3.0);
        s.set_value(4.0);
        assert_eq!(s.get(), 3.0);
        s.set_value(8.0);
        assert_eq!(s.get(), 9.0);
        s.set_value(9.8); // nearer max than the last step
        assert_eq!(s.get(), 10.0);
        s.set_value(-5.0);
        assert_eq!(s.get(), 0.0);
        s.set_value(f64::NAN);
        assert_eq!(s.get(), 0.0);
        assert_eq!(Slider::new(5.0, 1.0).min(), 1.0);
    }

    #[test]
    fn keys_step_and_report_changes_only() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let s = Slider::new(0.0, 4.0).step(1.0).value(1.0);
        let log = seen.clone();
        s.on_change(move |_, v| log.borrow_mut().push(v));
        for key in [Key::Right, Key::Up, Key::Left, Key::End, Key::End, Key::Home, Key::Down] {
            s.key(&key);
        }
        assert_eq!(*seen.borrow(), vec![2.0, 3.0, 2.0, 4.0, 0.0]);
    }

    #[test]
    fn pressing_and_dragging_follow_the_pointer() {
        let s = Slider::new(0.0, 100.0);
        // Thumb center travels from x = 8 to x = 208.
        s.base().set_rect(Rect::new(Point::ZERO, Size::new(216.0, 20.0)));
        assert!(s.drag_start(Point::new(300.0, 10.0)).is_none());
        let mut drag = s.drag_start(Point::new(108.0, 10.0)).unwrap();
        assert_eq!(s.get(), 50.0);
        drag(Point::new(58.0, 50.0));
        assert_eq!(s.get(), 25.0);
        drag(Point::new(-100.0, 0.0));
        assert_eq!(s.get(), 0.0);

        let v = Slider::new(0.0, 100.0).vertical();
        v.base().set_rect(Rect::new(Point::ZERO, Size::new(20.0, 216.0)));
        let _drag = v.drag_start(Point::new(10.0, 8.0)).unwrap();
        assert_eq!(v.get(), 100.0); // top is max
    }
}
