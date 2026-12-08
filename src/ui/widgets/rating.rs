use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Key, Widget, WidgetBase};

/// Default size of one star.
const STAR: f32 = 22.0;
/// Space between stars.
const GAP: f32 = 4.0;
/// Width of the focus underline.
const RING: f32 = 2.0;

type ChangeFn = Box<dyn FnMut(&Rating, f64)>;

/// A row of stars for picking a score from 0 to `count`.
///
/// ```ignore
/// let rating = Rating::new().count(5).half(true).value(3.5);
/// rating.on_change(|_, v| println!("rated {v}"));
/// ```
///
/// Hovering previews the score under the pointer; clicking picks it, and
/// clicking the current score again clears it to 0. With focus, the arrow
/// keys move one step (a half star with `.half(true)`), Home clears and End
/// gives full marks. `.read_only(true)` just shows a score, which may then
/// be any fraction (e.g. an average of 3.7).
///
/// Cloning gives another handle to the same rating, not a copy.
#[derive(Clone)]
pub struct Rating(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    count: Cell<u32>,
    value: Cell<f64>,
    half: Cell<bool>,
    read_only: Cell<bool>,
    star: Cell<f32>,
    color: Cell<Option<Color>>,
    on_change: RefCell<Option<ChangeFn>>,
}

impl Default for Rating {
    fn default() -> Self {
        Self::new()
    }
}

impl Rating {
    /// Five empty stars, picked in whole steps.
    pub fn new() -> Self {
        Rating(Rc::new(Inner {
            base: WidgetBase::default(),
            count: Cell::new(5),
            value: Cell::new(0.0),
            half: Cell::new(false),
            read_only: Cell::new(false),
            star: Cell::new(STAR),
            color: Cell::new(None),
            on_change: RefCell::new(None),
        }))
    }

    /// How many stars (at least 1; default 5). The value is clamped to fit.
    pub fn count(self, count: u32) -> Self {
        self.0.count.set(count.max(1));
        self.0.value.set(self.snap(self.get()));
        self
    }

    /// Allow half stars.
    pub fn half(self, half: bool) -> Self {
        self.0.half.set(half);
        self.0.value.set(self.snap(self.get()));
        self
    }

    /// Only show the score: no hover, clicks or keys, and any fraction is kept.
    pub fn read_only(self, read_only: bool) -> Self {
        self.0.read_only.set(read_only);
        self.0.value.set(self.snap(self.get()));
        self
    }

    /// Size of each star in logical pixels (default 22).
    pub fn star_size(self, size: f32) -> Self {
        self.0.star.set(size.max(4.0));
        self
    }

    /// Fill color of picked stars, instead of the theme's accent.
    pub fn color(self, color: Color) -> Self {
        self.0.color.set(Some(color));
        self
    }

    /// Start at `value`, without calling `on_change`.
    pub fn value(self, value: f64) -> Self {
        self.0.value.set(self.snap(value));
        self
    }

    pub fn get(&self) -> f64 {
        self.0.value.get()
    }

    pub fn star_count(&self) -> u32 {
        self.0.count.get()
    }

    pub fn is_read_only(&self) -> bool {
        self.0.read_only.get()
    }

    /// Move to `value` (clamped, and snapped unless read-only). Calls
    /// `on_change` if the value actually changes.
    pub fn set_value(&self, value: f64) {
        let value = self.snap(value);
        if value == self.get() {
            return;
        }
        self.0.value.set(value);
        self.fire();
    }

    /// What to do when the user (or `set_value`) changes the score. Gets
    /// this rating and the new value.
    pub fn on_change(&self, f: impl FnMut(&Rating, f64) + 'static) {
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

    /// One key step: a half or a whole star.
    fn step(&self) -> f64 {
        if self.0.half.get() {
            0.5
        } else {
            1.0
        }
    }

    /// Clamp into 0..=count and, unless read-only, round to the step.
    fn snap(&self, value: f64) -> f64 {
        if !value.is_finite() {
            return self.get();
        }
        let max = self.star_count() as f64;
        let value = value.clamp(0.0, max);
        if self.is_read_only() {
            return value;
        }
        let step = self.step();
        ((value / step).round() * step).clamp(0.0, max)
    }

    /// The rect of star `i` (0-based).
    fn star_rect(&self, i: u32) -> Rect {
        let r = self.rect();
        let s = self.0.star.get();
        Rect::new(
            Point::new(r.x + i as f32 * (s + GAP), r.y + (r.h - s) / 2.0),
            Size::new(s, s),
        )
    }

    /// The score a click at `p` would pick, or None if it misses the stars.
    fn value_at(&self, p: Point) -> Option<f64> {
        let r = self.rect();
        if !r.contains(p) {
            return None;
        }
        let s = self.0.star.get();
        let x = p.x - r.x;
        // Each star owns its own width plus the gap after it.
        let i = ((x / (s + GAP)) as u32).min(self.star_count() - 1);
        let within = x - i as f32 * (s + GAP);
        let v = if self.0.half.get() && within < s / 2.0 {
            i as f64 + 0.5
        } else {
            i as f64 + 1.0
        };
        Some(v)
    }
}

impl Widget for Rating {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let s = self.0.star.get();
        let n = self.star_count() as f32;
        // Room under the stars for the focus underline.
        let natural = Size::new(n * s + (n - 1.0) * GAP, s + 2.0 * RING + 2.0);
        let size = constraints.constrain(natural);
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let theme = theme::current();
        let picked = self.0.color.get().unwrap_or(theme.accent);
        // While hovering, preview the score under the pointer.
        let preview = if self.is_read_only() {
            None
        } else {
            input.mouse.and_then(|p| self.value_at(p))
        };
        let (shown, fill) = match preview {
            Some(v) => (v, self.0.color.get().unwrap_or(theme.accent_hover)),
            None => (self.get(), picked),
        };
        for i in 0..self.star_count() {
            let star = self.star_rect(i);
            icons::draw(canvas, Icon::Star, star, theme.border);
            let part = (shown - i as f64).clamp(0.0, 1.0) as f32;
            if part > 0.0 {
                let clip = Rect::new(star.origin(), Size::new(star.w * part, star.h));
                canvas.with_clip(clip, |c| icons::draw(c, Icon::Star, star, fill));
            }
        }
        if self.has_focus() {
            let r = self.rect();
            let y = self.star_rect(0).y + self.0.star.get() + RING;
            canvas.fill_rounded_rect(
                Rect::new(Point::new(r.x, y), Size::new(r.w, RING)),
                RING / 2.0,
                theme.accent,
            );
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        if self.is_read_only() || !self.rect().contains(press) {
            return;
        }
        let Some(v) = self.value_at(release) else { return };
        let this = self.clone();
        out.push(Box::new(move || {
            this.focus();
            // Clicking the current score again clears it.
            this.set_value(if v == this.get() { 0.0 } else { v });
        }));
    }

    fn key(&self, key: &Key) -> bool {
        if self.is_read_only() {
            return false;
        }
        let step = self.step();
        match key {
            Key::Left | Key::Down => self.set_value(self.get() - step),
            Key::Right | Key::Up => self.set_value(self.get() + step),
            Key::Home => self.set_value(0.0),
            Key::End => self.set_value(self.star_count() as f64),
            _ => return false,
        }
        true
    }

    fn focusable(&self) -> bool {
        !self.is_read_only()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::Rating;
    use crate::prelude::*;

    fn click(r: &Rating, p: Point) {
        let mut out = Vec::new();
        r.click(p, p, &mut out);
        out.into_iter().for_each(|a| a());
    }

    #[test]
    fn values_are_clamped_and_snapped() {
        let r = Rating::new();
        r.set_value(3.4);
        assert_eq!(r.get(), 3.0);
        r.set_value(9.0);
        assert_eq!(r.get(), 5.0);
        r.set_value(f64::NAN);
        assert_eq!(r.get(), 5.0);

        let h = Rating::new().half(true).value(2.3);
        assert_eq!(h.get(), 2.5);
        let ro = Rating::new().read_only(true).value(3.7);
        assert_eq!(ro.get(), 3.7);
        assert_eq!(Rating::new().count(0).star_count(), 1);
        assert_eq!(Rating::new().value(5.0).count(3).get(), 3.0);
    }

    #[test]
    fn keys_step_and_report_changes_only() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let r = Rating::new().half(true).value(1.0);
        let log = seen.clone();
        r.on_change(move |_, v| log.borrow_mut().push(v));
        for key in [Key::Right, Key::Up, Key::Left, Key::End, Key::End, Key::Home, Key::Down] {
            r.key(&key);
        }
        assert_eq!(*seen.borrow(), vec![1.5, 2.0, 1.5, 5.0, 0.0]);
        let ro = Rating::new().read_only(true);
        assert!(!ro.key(&Key::Right));
        assert!(!ro.focusable());
    }

    #[test]
    fn clicks_pick_stars_and_clear_on_repeat() {
        // Stars are 22 wide with 4 between: star i spans x = 26i .. 26i + 22.
        let r = Rating::new().half(true);
        r.base().set_rect(Rect::new(Point::ZERO, Size::new(126.0, 28.0)));
        click(&r, Point::new(68.0, 14.0)); // right half of the third star
        assert_eq!(r.get(), 3.0);
        click(&r, Point::new(57.0, 14.0)); // left half of the third star
        assert_eq!(r.get(), 2.5);
        click(&r, Point::new(57.0, 14.0)); // same again: clear
        assert_eq!(r.get(), 0.0);
        click(&r, Point::new(200.0, 14.0)); // outside
        assert_eq!(r.get(), 0.0);

        let ro = Rating::new().read_only(true).value(2.0);
        ro.base().set_rect(Rect::new(Point::ZERO, Size::new(126.0, 28.0)));
        click(&ro, Point::new(120.0, 14.0));
        assert_eq!(ro.get(), 2.0);
    }
}
