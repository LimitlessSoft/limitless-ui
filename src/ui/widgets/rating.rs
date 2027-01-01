use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessAction, AccessNode, AccessRole};
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Key, Widget, WidgetBase};
use crate::ui::widgets::ControlSize;

/// Default size of one star.
const STAR: f32 = 22.0;
/// Default space between stars.
const GAP: f32 = 4.0;
/// Width of the focus underline.
const RING: f32 = 2.0;
/// How faint a disabled rating is.
const DISABLED: f32 = 0.45;

type ChangeFn = Box<dyn FnMut(&Rating, f64)>;

/// A row of stars for picking a score from 0 to `count`.
///
/// ```ignore
/// let rating = Rating::new().count(5).half(true).value(3.5);
/// rating.on_change(|_, v| println!("rated {v}"));
/// ```
///
/// Hovering previews the score under the pointer; clicking picks it, and
/// clicking the current score again clears it to 0 (unless
/// `.clearable(false)`). With focus, the arrow keys move one step (a half
/// star with `.half(true)`), Home clears and End gives full marks.
/// `.read_only(true)` just shows a score, which may then be any fraction
/// (e.g. an average of 3.7).
///
/// Any icon can stand in for the star (`.icon(Icon::Heart)`), colors can
/// follow the score (`.scale_colors(..)`), and a word per score
/// (`.labels(..)`) or the number (`.show_value(true)`) can sit beside it.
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
    enabled: Cell<bool>,
    clearable: Cell<bool>,
    star: Cell<f32>,
    gap: Cell<f32>,
    icon: Cell<Icon>,
    color: Cell<Option<Color>>,
    empty_color: Cell<Option<Color>>,
    /// Colors from the lowest score to the highest.
    scale: RefCell<Vec<Color>>,
    /// One word per whole star, e.g. "Poor" .. "Great".
    labels: RefCell<Vec<String>>,
    show_value: Cell<bool>,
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
            enabled: Cell::new(true),
            clearable: Cell::new(true),
            star: Cell::new(STAR),
            gap: Cell::new(GAP),
            icon: Cell::new(Icon::Star),
            color: Cell::new(None),
            empty_color: Cell::new(None),
            scale: RefCell::new(Vec::new()),
            labels: RefCell::new(Vec::new()),
            show_value: Cell::new(false),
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

    /// Start enabled (the default) or disabled: faded and ignoring input.
    pub fn enabled(self, on: bool) -> Self {
        self.0.enabled.set(on);
        self
    }

    /// Whether clicking the current score again clears it to 0 (default true).
    pub fn clearable(self, on: bool) -> Self {
        self.0.clearable.set(on);
        self
    }

    /// Size of each star in logical pixels (default 22).
    pub fn star_size(self, size: f32) -> Self {
        self.0.star.set(size.max(4.0));
        self
    }

    /// Star size by preset: 16, 22 (default) or 30 pixels.
    pub fn control_size(self, size: ControlSize) -> Self {
        let s = match size {
            ControlSize::Small => 16.0,
            ControlSize::Medium => STAR,
            ControlSize::Large => 30.0,
        };
        self.star_size(s)
    }

    /// Space between stars in logical pixels (default 4).
    pub fn gap(self, gap: f32) -> Self {
        self.0.gap.set(gap.max(0.0));
        self
    }

    /// Draw this icon instead of a star, e.g. `Icon::Heart`.
    pub fn icon(self, icon: Icon) -> Self {
        self.0.icon.set(icon);
        self
    }

    /// Fill color of picked stars, instead of the theme's accent.
    pub fn color(self, color: Color) -> Self {
        self.0.color.set(Some(color));
        self
    }

    /// Color of the stars not picked, instead of the theme's border color.
    pub fn empty_color(self, color: Color) -> Self {
        self.0.empty_color.set(Some(color));
        self
    }

    /// Color picked stars by the score: the first color for the lowest
    /// scores, the last for the highest, e.g. red, amber, green.
    pub fn scale_colors(self, colors: impl IntoIterator<Item = Color>) -> Self {
        *self.0.scale.borrow_mut() = colors.into_iter().collect();
        self
    }

    /// A word for each whole star, shown beside the stars for the score
    /// (or the one under the pointer), e.g. `["Poor", "Fair", "Good",
    /// "Very good", "Excellent"]`.
    pub fn labels<S: Into<String>>(self, labels: impl IntoIterator<Item = S>) -> Self {
        *self.0.labels.borrow_mut() = labels.into_iter().map(Into::into).collect();
        self
    }

    /// Show the score as a number beside the stars, e.g. "3.5".
    pub fn show_value(self, on: bool) -> Self {
        self.0.show_value.set(on);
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

    pub fn is_enabled(&self) -> bool {
        self.0.enabled.get()
    }

    pub fn set_enabled(&self, on: bool) {
        self.0.enabled.set(on);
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

    /// The text shown beside the stars for score `v`, if any: its label,
    /// or the number with `.show_value(true)`.
    pub fn text_for(&self, v: f64) -> Option<String> {
        let labels = self.0.labels.borrow();
        if !labels.is_empty() {
            if v <= 0.0 {
                return Some(String::new());
            }
            let i = (v.ceil() as usize).clamp(1, labels.len()) - 1;
            return Some(labels[i].clone());
        }
        if self.0.show_value.get() {
            let s = format!("{v:.1}");
            return Some(s.strip_suffix(".0").unwrap_or(&s).to_string());
        }
        None
    }

    /// Whether clicks, keys and hover do anything.
    fn interactive(&self) -> bool {
        !self.is_read_only() && self.is_enabled()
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

    /// Width of the row of stars.
    fn stars_width(&self) -> f32 {
        let (s, g, n) = (self.0.star.get(), self.0.gap.get(), self.star_count() as f32);
        n * s + (n - 1.0) * g
    }

    /// The rect of star `i` (0-based).
    fn star_rect(&self, i: u32) -> Rect {
        let r = self.rect();
        let (s, g) = (self.0.star.get(), self.0.gap.get());
        Rect::new(Point::new(r.x + i as f32 * (s + g), r.y + (r.h - s) / 2.0), Size::new(s, s))
    }

    /// The score a click at `p` would pick, or None if it misses the stars.
    fn value_at(&self, p: Point) -> Option<f64> {
        let r = self.rect();
        let x = p.x - r.x;
        if !r.contains(p) || x > self.stars_width() {
            return None;
        }
        let (s, g) = (self.0.star.get(), self.0.gap.get());
        // Each star owns its own width plus the gap after it.
        let i = ((x / (s + g)) as u32).min(self.star_count() - 1);
        let within = x - i as f32 * (s + g);
        let v = if self.0.half.get() && within < s / 2.0 { i as f64 + 0.5 } else { i as f64 + 1.0 };
        Some(v)
    }

    /// The fill color for score `v`, from the scale colors if any.
    fn color_for(&self, v: f64, fallback: Color) -> Color {
        let scale = self.0.scale.borrow();
        if scale.is_empty() || v <= 0.0 {
            return self.0.color.get().unwrap_or(fallback);
        }
        let t = (v / self.star_count() as f64).clamp(0.0, 1.0);
        let i = ((t * scale.len() as f64).ceil() as usize).clamp(1, scale.len()) - 1;
        scale[i]
    }

    fn font() -> f32 {
        theme::current().font_size * 0.9
    }

    fn paint_stars(&self, canvas: &mut Canvas, input: &Input) {
        let theme = theme::current();
        // While hovering, preview the score under the pointer.
        let preview = if self.interactive() { input.mouse.and_then(|p| self.value_at(p)) } else { None };
        let (shown, fill) = match preview {
            Some(v) => (v, self.color_for(v, theme.accent_hover)),
            None => (self.get(), self.color_for(self.get(), theme.accent)),
        };
        let icon = self.0.icon.get();
        let empty = self.0.empty_color.get().unwrap_or(theme.border);
        for i in 0..self.star_count() {
            let star = self.star_rect(i);
            icons::draw(canvas, icon, star, empty);
            let part = (shown - i as f64).clamp(0.0, 1.0) as f32;
            if part > 0.0 {
                let clip = Rect::new(star.origin(), Size::new(star.w * part, star.h));
                canvas.with_clip(clip, |c| icons::draw(c, icon, star, fill));
            }
        }
        if let Some(text) = self.text_for(shown).filter(|t| !t.is_empty()) {
            let r = self.rect();
            let font = Self::font();
            let m = canvas.text().measure(&text, font);
            let pos = Point::new(r.x + self.stars_width() + theme.spacing, r.y + (r.h - m.h) / 2.0);
            let color = if preview.is_some() { theme.text } else { theme.text_dim };
            canvas.draw_text(&text, pos, font, color);
        }
        if self.has_focus() {
            let r = self.rect();
            let y = self.star_rect(0).y + self.0.star.get() + RING;
            canvas.fill_rounded_rect(
                Rect::new(Point::new(r.x, y), Size::new(self.stars_width(), RING)),
                RING / 2.0,
                theme.accent,
            );
        }
    }
}

impl Widget for Rating {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let (now, of) = (self.get(), self.star_count());
        let role = if self.is_read_only() { AccessRole::Meter } else { AccessRole::Slider };
        let mut node = AccessNode::new(role)
            .value(self.text_for(now).unwrap_or_else(|| format!("{now} of {of}")))
            .range(now, 0.0, of.into())
            .step(self.step())
            .disabled(!self.is_enabled());
        node.adjustable = !self.is_read_only();
        Some(node)
    }

    fn access_action(&self, _part: Option<u64>, action: &AccessAction) -> bool {
        match action {
            AccessAction::Increment => self.set_value(self.get() + self.step()),
            AccessAction::Decrement => self.set_value(self.get() - self.step()),
            AccessAction::SetNumber(value) => self.set_value(*value),
            _ => return false,
        }
        true
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let s = self.0.star.get();
        // Room beside the stars for the widest text they can show.
        let font = Self::font();
        let n = self.star_count();
        let widest = (0..=2 * n)
            .filter_map(|k| self.text_for(k as f64 / 2.0))
            .map(|t| text.measure(&t, font))
            .fold(Size::default(), |a, b| Size::new(a.w.max(b.w), a.h.max(b.h)));
        let side = if widest.w > 0.0 { theme::current().spacing + widest.w } else { 0.0 };
        // Room under the stars for the focus underline.
        let natural = Size::new(self.stars_width() + side, (s + 2.0 * RING + 2.0).max(widest.h));
        let size = constraints.constrain(natural);
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        if self.is_enabled() {
            self.paint_stars(canvas, input);
        } else {
            canvas.with_opacity(DISABLED, |c| self.paint_stars(c, input));
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        if !self.interactive() || !self.rect().contains(press) {
            return;
        }
        let Some(v) = self.value_at(release) else { return };
        let this = self.clone();
        out.push(Box::new(move || {
            this.focus();
            // Clicking the current score again clears it.
            let clear = v == this.get() && this.0.clearable.get();
            this.set_value(if clear { 0.0 } else { v });
        }));
    }

    fn key(&self, key: &Key) -> bool {
        if !self.interactive() {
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
        self.interactive()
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
        let off = Rating::new().enabled(false);
        assert!(!off.key(&Key::Right));
        assert!(!off.focusable());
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

        let keep = Rating::new().clearable(false).value(3.0);
        keep.base().set_rect(Rect::new(Point::ZERO, Size::new(126.0, 28.0)));
        click(&keep, Point::new(68.0, 14.0));
        assert_eq!(keep.get(), 3.0);
    }

    #[test]
    fn text_beside_the_stars() {
        let r = Rating::new().labels(["Poor", "Fair", "Good", "Very good", "Excellent"]);
        assert_eq!(r.text_for(0.0).as_deref(), Some(""));
        assert_eq!(r.text_for(2.5).as_deref(), Some("Good"));
        assert_eq!(r.text_for(5.0).as_deref(), Some("Excellent"));
        let n = Rating::new().show_value(true);
        assert_eq!(n.text_for(3.0).as_deref(), Some("3"));
        assert_eq!(n.text_for(3.5).as_deref(), Some("3.5"));
        assert_eq!(Rating::new().text_for(3.0), None);
    }

    #[test]
    fn colors_follow_the_score() {
        let (red, amber, green) = (Color::rgb(0xFF0000), Color::rgb(0xFFAA00), Color::rgb(0x00FF00));
        let r = Rating::new().scale_colors([red, amber, green]);
        let dflt = Color::rgb(0x123456);
        assert_eq!(r.color_for(1.0, dflt), red);
        assert_eq!(r.color_for(3.0, dflt), amber);
        assert_eq!(r.color_for(5.0, dflt), green);
        assert_eq!(Rating::new().color_for(5.0, dflt), dflt);
    }
}
