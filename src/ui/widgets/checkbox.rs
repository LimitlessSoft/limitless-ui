use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use super::button::DISABLED_OPACITY;
use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessNode, AccessRole};
use crate::ui::animation::FrameClock;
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
/// Gap between the label and the description under it.
pub(crate) const DESCRIPTION_GAP: f32 = 2.0;

/// Size of description text under a label, from the theme's font size.
pub(crate) fn description_font() -> f32 {
    theme::current().font_size * 0.85
}

type ChangeFn = Box<dyn FnMut(&CheckBox, bool)>;
type StateFn = Box<dyn FnMut(&CheckBox, CheckState)>;

/// The three things a `CheckBox` can show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CheckState {
    #[default]
    Unchecked,
    Checked,
    /// A dash: "some but not all".
    Indeterminate,
}

impl CheckState {
    /// The state a tri-state box moves to when clicked:
    /// unchecked, checked, indeterminate, and round again.
    pub fn next(self) -> CheckState {
        match self {
            CheckState::Unchecked => CheckState::Checked,
            CheckState::Checked => CheckState::Indeterminate,
            CheckState::Indeterminate => CheckState::Unchecked,
        }
    }
}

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
/// With `.tri_state(true)` clicking cycles through all three states
/// (see `CheckState`); `on_state_change` hears about every change.
///
/// ```ignore
/// let sync = CheckBox::new("Sync").tri_state(true);
/// sync.on_state_change(|_, state| println!("{state:?}"));
/// let beta = CheckBox::new("Beta features").description("May be unstable").enabled(false);
/// ```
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
    on_state_change: RefCell<Option<StateFn>>,
    tri_state: Cell<bool>,
    enabled: Cell<bool>,
    /// Dim text under the label.
    description: RefCell<String>,
    /// Description height from the last layout (0 without one).
    description_h: Cell<f32>,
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
            on_state_change: RefCell::new(None),
            tri_state: Cell::new(false),
            enabled: Cell::new(true),
            description: RefCell::new(String::new()),
            description_h: Cell::new(0.0),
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
        let before = self.state();
        self.set_checked_quietly(checked);
        self.fire_state(before);
    }

    fn set_checked_quietly(&self, checked: bool) {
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
    /// A tri-state box moves to its next state instead.
    pub fn toggle(&self) {
        if self.is_tri_state() {
            self.set_state(self.state().next());
        } else if self.is_indeterminate() {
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
        let before = self.state();
        let from = self.level();
        self.0.indeterminate.set(indeterminate);
        self.animate(if self.is_checked() { 0.3 } else { from });
        self.fire_state(before);
    }

    /// Checked, unchecked or indeterminate.
    pub fn state(&self) -> CheckState {
        if self.is_indeterminate() {
            CheckState::Indeterminate
        } else if self.is_checked() {
            CheckState::Checked
        } else {
            CheckState::Unchecked
        }
    }

    /// Show any of the three states. Calls `on_state_change` if it
    /// changes, and `on_change` if the checked state changes.
    pub fn set_state(&self, state: CheckState) {
        match state {
            CheckState::Indeterminate => self.set_indeterminate(true),
            CheckState::Checked => self.set_checked(true),
            CheckState::Unchecked => self.set_checked(false),
        }
    }

    /// Start in `state`, without animating or calling anything.
    pub fn with_state(self, state: CheckState) -> Self {
        self.0.checked.set(state == CheckState::Checked);
        self.0.indeterminate.set(state == CheckState::Indeterminate);
        self
    }

    /// Let clicks cycle through unchecked, checked and indeterminate.
    pub fn tri_state(self, tri_state: bool) -> Self {
        self.0.tri_state.set(tri_state);
        self
    }

    pub fn is_tri_state(&self) -> bool {
        self.0.tri_state.get()
    }

    /// What to do when the state changes in any way, including to and from
    /// indeterminate. Gets this check box and the new state.
    pub fn on_state_change(&self, f: impl FnMut(&CheckBox, CheckState) + 'static) {
        *self.0.on_state_change.borrow_mut() = Some(Box::new(f));
    }

    /// Start enabled (default) or disabled. A disabled box is faded,
    /// ignores clicks and keys, and Tab skips it.
    pub fn enabled(self, enabled: bool) -> Self {
        self.0.enabled.set(enabled);
        self
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.0.enabled.set(enabled);
        if !enabled && self.has_focus() {
            self.window().clear_focus();
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.0.enabled.get()
    }

    /// Dim, smaller text under the label, e.g. what the option does.
    pub fn description(self, text: impl Into<String>) -> Self {
        self.set_description(text);
        self
    }

    pub fn set_description(&self, text: impl Into<String>) {
        *self.0.description.borrow_mut() = text.into();
    }

    pub fn get_description(&self) -> String {
        self.0.description.borrow().clone()
    }

    fn fire_state(&self, before: CheckState) {
        let now = self.state();
        if now == before {
            return;
        }
        let Some(mut f) = self.0.on_state_change.borrow_mut().take() else {
            return;
        };
        f(self, now);
        let mut slot = self.0.on_state_change.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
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
        self.0.animation.set(Some((crate::ui::animation::now(), from)));
    }

    /// 0 = empty, 1 = filled with the mark at full size, in between while moving.
    fn level(&self) -> f32 {
        let target = if self.is_checked() || self.is_indeterminate() { 1.0 } else { 0.0 };
        let Some((start, from)) = self.0.animation.get() else {
            return target;
        };
        let t = start.frame_elapsed().as_secs_f32() / ANIMATION.as_secs_f32();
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
        // With a description the box lines up with the label, not the middle.
        let line_h = if self.0.description_h.get() > 0.0 {
            self.0.label_h.get().max(BOX + 2.0 * (FOCUS_GAP + EDGE))
        } else {
            rect.h
        };
        Rect::new(Point::new(rect.x + FOCUS_GAP + EDGE, rect.y + (line_h - BOX) / 2.0), Size::new(BOX, BOX))
    }

    fn paint_all(&self, canvas: &mut Canvas, hover: bool) {
        let theme = theme::current();
        let rect = self.rect();
        let level = self.level();
        let bx = self.box_rect();
        let mark = if self.is_indeterminate() {
            Mark::Dash
        } else if self.is_checked() || self.0.animation.get().is_some() {
            Mark::Check
        } else {
            Mark::None
        };
        paint_box(canvas, bx, level, mark, hover, self.has_focus());

        let label_h = self.0.label_h.get();
        let description_h = self.0.description_h.get();
        let x = bx.x + BOX + FOCUS_GAP + EDGE + LABEL_GAP;
        let y = if description_h > 0.0 { bx.y + BOX / 2.0 - label_h / 2.0 } else { rect.y + (rect.h - label_h) / 2.0 };
        canvas.draw_text(&self.0.text.borrow(), Point::new(x, y), theme.font_size, theme.text);
        if description_h > 0.0 {
            let pos = Point::new(x, y + label_h + DESCRIPTION_GAP);
            canvas.draw_text(&self.0.description.borrow(), pos, description_font(), theme.text_dim);
        }
    }
}

/// What a check box shows inside when filled.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mark {
    None,
    Check,
    Dash,
}

/// Draw a check box's box at `bx` (BOX square): `level` 0 = empty,
/// 1 = filled with `mark` at full size. Shared with `CheckGroup`.
pub(crate) fn paint_box(canvas: &mut Canvas, bx: Rect, level: f32, mark: Mark, hover: bool, focus: bool) {
    let theme = theme::current();
    let side = bx.w;
    let radius = (theme.radius / 2.0).min(side / 4.0);
    if focus {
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
        let inner = bx.inset(side * 0.2 + side * 0.3 * (1.0 - level));
        match mark {
            Mark::Dash => {
                let h = (side * 0.14).max(1.0);
                let dash = Rect::new(Point::new(inner.x, inner.y + (inner.h - h) / 2.0), Size::new(inner.w, h));
                canvas.fill_rounded_rect(dash, h / 2.0, theme.switch_knob_on);
            }
            Mark::Check => icons::draw(canvas, Icon::Check, inner, theme.switch_knob_on),
            Mark::None => {}
        }
    }
}

/// `color` with its alpha scaled by `amount` (0..=1).
pub(crate) fn faded(color: Color, amount: f32) -> Color {
    Color { a: (color.a as f32 * amount.clamp(0.0, 1.0)).round() as u8, ..color }
}

impl Widget for CheckBox {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let node = AccessNode::new(AccessRole::CheckBox).name(self.text()).description(self.get_description());
        Some(node.check_state(self.state()).disabled(!self.is_enabled()).clickable())
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let label = text.measure(&self.0.text.borrow(), theme::current().font_size);
        self.0.label_h.set(label.h);
        let description = self.0.description.borrow();
        let below =
            if description.is_empty() { Size::default() } else { text.measure(&description, description_font()) };
        self.0.description_h.set(below.h);
        // Room for the focus ring on both sides of the box.
        let lead = BOX + 2.0 * (FOCUS_GAP + EDGE);
        let words = label.w.max(below.w);
        let w = if words > 0.0 { lead + LABEL_GAP + words } else { lead };
        let h = if below.h > 0.0 {
            // The label is centered on the box's line; the description hangs below.
            lead.max(label.h) / 2.0 + label.h / 2.0 + DESCRIPTION_GAP + below.h
        } else {
            label.h
        };
        let size = constraints.constrain(Size::new(w, h.max(lead)));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let enabled = self.is_enabled();
        let hover = enabled && input.mouse.is_some_and(|p| self.rect().contains(p));
        if enabled {
            self.paint_all(canvas, hover);
        } else {
            canvas.with_opacity(DISABLED_OPACITY, |canvas| self.paint_all(canvas, hover));
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let rect = self.rect();
        if self.is_enabled() && rect.contains(press) && rect.contains(release) {
            let this = self.clone();
            out.push(Box::new(move || {
                this.focus();
                this.toggle();
            }));
        }
    }

    fn key(&self, key: &Key) -> bool {
        let space = *key == Key::Text(" ".into());
        if space && self.is_enabled() {
            self.toggle();
            return true;
        }
        false
    }

    fn focusable(&self) -> bool {
        self.is_enabled()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::CheckState;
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
    fn tri_state_cycles_and_reports_every_state() {
        let seen = Rc::new(std::cell::RefCell::new(Vec::new()));
        let check = CheckBox::new("x").tri_state(true);
        let s = seen.clone();
        check.on_state_change(move |_, state| s.borrow_mut().push(state));
        check.toggle();
        check.toggle();
        check.toggle();
        assert_eq!(*seen.borrow(), vec![CheckState::Checked, CheckState::Indeterminate, CheckState::Unchecked]);
        check.set_state(CheckState::Unchecked); // no change
        assert_eq!(seen.borrow().len(), 3);
        let start = CheckBox::new("y").with_state(CheckState::Indeterminate);
        assert!(start.is_indeterminate() && !start.is_checked());
    }

    #[test]
    fn disabled_box_ignores_input() {
        let check = CheckBox::new("x").enabled(false);
        assert!(!check.focusable());
        assert!(!check.key(&Key::Text(" ".into())));
        assert!(!check.is_checked());
        check.set_checked(true); // code still works
        assert!(check.is_checked());
    }

    #[test]
    fn description_makes_it_taller() {
        let Ok(text) = Text::load_default() else { return };
        let loose = Constraints::loose(Size::new(400.0, 100.0));
        let plain = CheckBox::new("Label").layout(&text, Point::ZERO, loose);
        let described =
            CheckBox::new("Label").description("A much longer explanation").layout(&text, Point::ZERO, loose);
        assert!(described.h > plain.h);
        assert!(described.w > plain.w);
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
