use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::animation::{ease_out, request_frame};
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Key, Widget, WidgetBase};

/// Side of the box.
const BOX: f32 = 18.0;
/// Gap between the box and the label.
const LABEL_GAP: f32 = 8.0;
/// Width of the box's edge.
const EDGE: f32 = 1.5;
/// Gap between the box and its focus ring.
const FOCUS_GAP: f32 = 2.0;
const ANIMATION: Duration = Duration::from_millis(140);

type ChangeFn = Box<dyn FnMut(&CheckBox, bool)>;

/// A box that is checked or not, with a label. Clicking anywhere on it (or
/// pressing Space while it has focus) flips it.
///
/// ```ignore
/// let agree = CheckBox::new("I agree").checked(true);
/// agree.on_change(|_, checked| println!("agree: {checked}"));
/// ```
///
/// It can also be shown as indeterminate (a dash), e.g. for a "select all"
/// box when only some items are selected: `set_indeterminate(true)`. Any
/// change of the checked state clears it.
///
/// Cloning gives another handle to the same check box, not a copy.
#[derive(Clone)]
pub struct CheckBox(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    text: RefCell<String>,
    checked: Cell<bool>,
    indeterminate: Cell<bool>,
    on_change: RefCell<Option<ChangeFn>>,
    /// Animation in progress: when it started and how far the mark was
    /// (0 = empty box, 1 = filled box with its mark).
    animation: Cell<Option<(Instant, f32)>>,
    /// Label height from the last layout.
    label_h: Cell<f32>,
}

impl CheckBox {
    pub fn new(text: impl Into<String>) -> Self {
        CheckBox(Rc::new(Inner {
            base: WidgetBase::default(),
            text: RefCell::new(text.into()),
            checked: Cell::new(false),
            indeterminate: Cell::new(false),
            on_change: RefCell::new(None),
            animation: Cell::new(None),
            label_h: Cell::new(0.0),
        }))
    }

    /// Start checked or not (default not), without animating or calling `on_change`.
    pub fn checked(self, checked: bool) -> Self {
        self.0.checked.set(checked);
        self
    }

    pub fn is_checked(&self) -> bool {
        self.0.checked.get()
    }

    /// Check or uncheck. Clears the indeterminate state, and calls
    /// `on_change` if the checked state actually changes.
    pub fn set_checked(&self, checked: bool) {
        let was_indeterminate = self.0.indeterminate.replace(false);
        if checked == self.is_checked() {
            if was_indeterminate {
                self.animate(0.3);
            }
            return;
        }
        // From a dash to a check the box stays filled; only the mark pops in.
        let from = if was_indeterminate { 0.3 } else { self.level() };
        self.0.checked.set(checked);
        self.animate(from);
        self.fire();
    }

    /// Flip the checked state. From indeterminate, it becomes checked.
    pub fn toggle(&self) {
        if self.is_indeterminate() {
            self.set_checked(true);
        } else {
            self.set_checked(!self.is_checked());
        }
    }

    /// Whether the box shows a dash instead of its checked state.
    pub fn is_indeterminate(&self) -> bool {
        self.0.indeterminate.get()
    }

    /// Show a dash ("some but not all") instead of the checked state.
    /// Does not call `on_change`.
    pub fn set_indeterminate(&self, indeterminate: bool) {
        if indeterminate == self.is_indeterminate() {
            return;
        }
        let from = self.level();
        self.0.indeterminate.set(indeterminate);
        self.animate(if self.is_checked() { 0.3 } else { from });
    }

    /// What to do when checked or unchecked. Gets this check box and the
    /// new checked state.
    pub fn on_change(&self, f: impl FnMut(&CheckBox, bool) + 'static) {
        *self.0.on_change.borrow_mut() = Some(Box::new(f));
    }

    pub fn text(&self) -> String {
        self.0.text.borrow().clone()
    }

    pub fn set_text(&self, text: impl Into<String>) {
        *self.0.text.borrow_mut() = text.into();
    }

    fn fire(&self) {
        // Take the handler out while it runs, so it may call `on_change` itself.
        let Some(mut f) = self.0.on_change.borrow_mut().take() else {
            return;
        };
        f(self, self.is_checked());
        let mut slot = self.0.on_change.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }

    fn animate(&self, from: f32) {
        self.0.animation.set(Some((Instant::now(), from)));
    }

    /// 0 = empty, 1 = filled with the mark at full size, in between while moving.
    fn level(&self) -> f32 {
        let target = if self.is_checked() || self.is_indeterminate() { 1.0 } else { 0.0 };
        let Some((start, from)) = self.0.animation.get() else {
            return target;
        };
        let t = start.elapsed().as_secs_f32() / ANIMATION.as_secs_f32();
        if t >= 1.0 {
            self.0.animation.set(None);
            return target;
        }
        request_frame();
        from + (target - from) * ease_out(t)
    }

    /// Where the box sits, from the last layout.
    fn box_rect(&self) -> Rect {
        let rect = self.rect();
        Rect::new(
            Point::new(rect.x + FOCUS_GAP + EDGE, rect.y + (rect.h - BOX) / 2.0),
            Size::new(BOX, BOX),
        )
    }
}

/// `color` with its alpha scaled by `amount` (0..=1).
pub(crate) fn faded(color: Color, amount: f32) -> Color {
    Color {
        a: (color.a as f32 * amount.clamp(0.0, 1.0)).round() as u8,
        ..color
    }
}

impl Widget for CheckBox {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let label = text.measure(&self.0.text.borrow(), theme::current().font_size);
        self.0.label_h.set(label.h);
        // Room for the focus ring on both sides of the box.
        let lead = BOX + 2.0 * (FOCUS_GAP + EDGE);
        let w = if label.w > 0.0 { lead + LABEL_GAP + label.w } else { lead };
        let size = constraints.constrain(Size::new(w, label.h.max(lead)));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let theme = theme::current();
        let rect = self.rect();
        let hover = input.mouse.is_some_and(|p| rect.contains(p));
        let level = self.level();
        let bx = self.box_rect();
        let radius = (theme.radius / 2.0).min(BOX / 4.0);

        if self.has_focus() {
            let ring = bx.inset(-(FOCUS_GAP + EDGE));
            canvas.fill_rounded_rect(ring, radius + FOCUS_GAP + EDGE, theme.accent);
            canvas.fill_rounded_rect(bx.inset(-FOCUS_GAP), radius + FOCUS_GAP, theme.background);
        }
        let edge = if hover { theme.hover } else { theme.border };
        canvas.fill_rounded_rect(bx, radius, edge);
        canvas.fill_rounded_rect(bx.inset(EDGE), radius - EDGE, theme.background);

        if level > 0.0 {
            let fill = if hover { theme.switch_on_hover } else { theme.switch_on };
            canvas.fill_rounded_rect(bx, radius, faded(fill, level));
            // The mark grows from the center.
            let mark = bx.inset(BOX * 0.2 + BOX * 0.3 * (1.0 - level));
            if self.is_indeterminate() {
                let h = (BOX * 0.14).max(1.0);
                let dash = Rect::new(
                    Point::new(mark.x, mark.y + (mark.h - h) / 2.0),
                    Size::new(mark.w, h),
                );
                canvas.fill_rounded_rect(dash, h / 2.0, theme.switch_knob_on);
            } else if self.is_checked() || self.0.animation.get().is_some() {
                icons::draw(canvas, Icon::Check, mark, theme.switch_knob_on);
            }
        }

        let label_h = self.0.label_h.get();
        let x = bx.x + BOX + FOCUS_GAP + EDGE + LABEL_GAP;
        let y = rect.y + (rect.h - label_h) / 2.0;
        canvas.draw_text(&self.0.text.borrow(), Point::new(x, y), theme.font_size, theme.text);
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let rect = self.rect();
        if rect.contains(press) && rect.contains(release) {
            let this = self.clone();
            out.push(Box::new(move || {
                this.focus();
                this.toggle();
            }));
        }
    }

    fn key(&self, key: &Key) -> bool {
        let space = *key == Key::Text(" ".into());
        if space {
            self.toggle();
        }
        space
    }

    fn focusable(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use crate::prelude::*;

    #[test]
    fn toggling_reports_changes_only() {
        let seen = Rc::new(Cell::new(0));
        let check = CheckBox::new("x").checked(true);
        let s = seen.clone();
        check.on_change(move |_, on| s.set(s.get() + if on { 10 } else { 1 }));

        check.set_checked(true); // no change: no call
        assert_eq!(seen.get(), 0);
        check.toggle();
        assert!(!check.is_checked());
        assert_eq!(seen.get(), 1);
        check.key(&Key::Text(" ".into()));
        assert!(check.is_checked());
        assert_eq!(seen.get(), 11);
        check.key(&Key::Enter); // ignored
        assert!(check.is_checked());
    }

    #[test]
    fn indeterminate_becomes_checked_on_toggle() {
        let check = CheckBox::new("All");
        check.set_indeterminate(true);
        assert!(check.is_indeterminate());
        check.toggle();
        assert!(!check.is_indeterminate());
        assert!(check.is_checked());

        // Setting the state the box already has still clears the dash.
        check.set_indeterminate(true);
        check.set_checked(true);
        assert!(!check.is_indeterminate());
    }

    #[test]
    fn clicking_toggles_and_sizes_fit_the_label() {
        let Ok(text) = Text::load_default() else { return };
        let check = CheckBox::new("Label");
        let size = check.layout(&text, Point::ZERO, Constraints::loose(Size::new(400.0, 100.0)));
        assert!(size.w > 18.0 + 8.0);
        assert!(size.h >= 18.0);

        let click = |p: Point| {
            let mut out = Vec::new();
            check.click(p, p, &mut out);
            out.into_iter().for_each(|a| a());
        };
        click(Point::new(size.w - 2.0, size.h / 2.0)); // on the label
        assert!(check.is_checked());
        click(Point::new(size.w + 10.0, size.h / 2.0)); // outside
        assert!(check.is_checked());
    }
}
