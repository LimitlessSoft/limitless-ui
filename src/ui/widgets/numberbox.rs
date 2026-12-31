use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessAction, AccessNode, AccessRole};
use crate::ui::finger;
use crate::ui::modifiers;
use crate::ui::theme;
use crate::ui::widget::{
    Action, Align, Constraints, Cursor, Input, Key, TextEdit, TextInput, TextKind, Widget, WidgetBase,
};
use crate::ui::widgets::editor::Editor;

/// Width of the up/down button column.
const BUTTONS_W: f32 = 22.0;
/// Half-width of the arrow triangles.
const ARROW: f32 = 4.0;

type ChangeFn = Box<dyn FnMut(&NumberBox, f64)>;

/// A text box for numbers, with up/down buttons.
///
/// ```ignore
/// let qty = NumberBox::new().range(0.0, 10.0).value(1.0);
/// qty.on_change(|_, v| println!("quantity: {v}"));
/// let price = NumberBox::new().step(0.25).decimals(2).prefix("$").thousands(true);
/// let weight = NumberBox::new().suffix("kg").align(Align::End);
/// let color = NumberBox::new().hex(true).prefix("0x").range(0.0, 255.0);
/// ```
///
/// The buttons, the Up/Down keys and the mouse wheel (while it has focus)
/// add or take away one `step`; PageUp/PageDown and Shift with the arrows
/// or wheel move `page_step` steps at once. Ctrl+Home and Ctrl+End go to
/// the ends of a finite range. Typed text is applied on Enter or when the box loses
/// focus; text that is not a number puts the last value back, as does
/// Escape.
/// Values are kept within the range (or wrap around it, with `wrap`) and
/// rounded to `decimals` places.
///
/// Cloning gives another handle to the same box, not a copy.
#[derive(Clone)]
pub struct NumberBox(Rc<Inner>);

struct Inner {
    editor: Editor,
    value: Cell<f64>,
    min: Cell<f64>,
    max: Cell<f64>,
    step: Cell<f64>,
    decimals: Cell<usize>,
    /// Steps moved by PageUp/PageDown and Shift+arrows.
    page_step: Cell<f64>,
    /// Show and type the value in hexadecimal.
    hex: Cell<bool>,
    /// Group thousands with commas.
    thousands: Cell<bool>,
    /// Stepping past one end of the range goes to the other.
    wrap: Cell<bool>,
    /// Round values to a whole number of steps.
    snap: Cell<bool>,
    show_buttons: Cell<bool>,
    on_change: RefCell<Option<ChangeFn>>,
}

impl Default for NumberBox {
    fn default() -> Self {
        Self::new()
    }
}

impl NumberBox {
    /// Starts at 0, with no limits, step 1 and no decimals.
    pub fn new() -> Self {
        let editor = Editor::new(false, 1);
        editor.set_width(140.0);
        editor.set_inset_right(BUTTONS_W);
        let nb = NumberBox(Rc::new(Inner {
            editor,
            value: Cell::new(0.0),
            min: Cell::new(f64::NEG_INFINITY),
            max: Cell::new(f64::INFINITY),
            step: Cell::new(1.0),
            decimals: Cell::new(0),
            page_step: Cell::new(10.0),
            hex: Cell::new(false),
            thousands: Cell::new(false),
            wrap: Cell::new(false),
            snap: Cell::new(false),
            show_buttons: Cell::new(true),
            on_change: RefCell::new(None),
        }));
        nb.show_value();
        nb
    }

    /// Keep the value within `min..=max` (swapped if given the wrong way round).
    pub fn range(self, min: f64, max: f64) -> Self {
        let (min, max) = if min <= max { (min, max) } else { (max, min) };
        self.0.min.set(min);
        self.0.max.set(max);
        self.0.value.set(self.fit(self.get()));
        self.show_value();
        self
    }

    /// How much the buttons, arrow keys and wheel change the value (default 1).
    pub fn step(self, step: f64) -> Self {
        if step.is_finite() && step > 0.0 {
            self.0.step.set(step);
        }
        self
    }

    /// Digits after the decimal point (default 0).
    pub fn decimals(self, decimals: usize) -> Self {
        self.0.decimals.set(decimals.min(15));
        self.0.value.set(self.fit(self.get()));
        self.show_value();
        self
    }

    /// How many steps PageUp/PageDown and Shift+Up/Down/wheel move
    /// (default 10).
    pub fn page_step(self, steps: f64) -> Self {
        if steps.is_finite() && steps > 0.0 {
            self.0.page_step.set(steps);
        }
        self
    }

    /// Show the value in hexadecimal (`FF`), and read typed text as hex.
    /// Values become whole numbers. Combine with `.prefix("0x")` if wanted.
    pub fn hex(self, on: bool) -> Self {
        self.0.hex.set(on);
        self.0.value.set(self.fit(self.get()));
        self.show_value();
        self
    }

    /// Group thousands with commas: `1,234,567.89` (default false). Commas
    /// are then ignored in typed text instead of read as a decimal point.
    pub fn thousands(self, on: bool) -> Self {
        self.0.thousands.set(on);
        self.show_value();
        self
    }

    /// Stepping up from the maximum goes to the minimum and back (default
    /// false). Needs a finite `range`.
    pub fn wrap(self, on: bool) -> Self {
        self.0.wrap.set(on);
        self
    }

    /// Round every value to a whole number of steps from the minimum (or
    /// from 0 without one), e.g. typed 7 becomes 5 with step 5.
    pub fn snap_to_step(self, on: bool) -> Self {
        self.0.snap.set(on);
        self.0.value.set(self.fit(self.get()));
        self.show_value();
        self
    }

    /// Show the up/down buttons (default true). Keys and the wheel work
    /// either way.
    pub fn show_buttons(self, on: bool) -> Self {
        self.0.show_buttons.set(on);
        self.0.editor.set_inset_right(if on { BUTTONS_W } else { 0.0 });
        self
    }

    /// Fixed grey text before the number, e.g. a currency sign.
    pub fn prefix(self, text: impl Into<String>) -> Self {
        self.0.editor.set_prefix(text.into());
        self
    }

    /// Fixed grey text after the number, e.g. a unit: `"kg"`, `"%"`.
    pub fn suffix(self, text: impl Into<String>) -> Self {
        self.0.editor.set_suffix(text.into());
        self
    }

    /// Where the number sits in the box: left (default), center or right.
    pub fn align(self, align: Align) -> Self {
        self.0.editor.set_align(align);
        self
    }

    /// A disabled box is faded and ignores keys, mouse and wheel (default
    /// enabled).
    pub fn enabled(self, on: bool) -> Self {
        self.set_enabled(on);
        self
    }

    pub fn set_enabled(&self, on: bool) {
        self.0.editor.set_enabled(on);
    }

    pub fn is_enabled(&self) -> bool {
        self.0.editor.is_enabled()
    }

    /// Start at `value`, without calling `on_change`.
    pub fn value(self, value: f64) -> Self {
        if value.is_finite() {
            self.0.value.set(self.fit(value));
            self.show_value();
        }
        self
    }

    /// Width in logical pixels, buttons included (default 140).
    pub fn width(self, width: f32) -> Self {
        self.0.editor.set_width(width);
        self
    }

    pub fn get(&self) -> f64 {
        self.0.value.get()
    }

    /// Set the value (clamped and rounded) and show it. Calls `on_change`
    /// if it actually changes. Non-finite values are ignored.
    pub fn set_value(&self, value: f64) {
        if !value.is_finite() {
            return;
        }
        let value = self.fit(value);
        let changed = value != self.get();
        self.0.value.set(value);
        self.show_value();
        if changed {
            self.fire();
        }
    }

    /// What to do when the value changes. Gets this box and the new value.
    pub fn on_change(&self, f: impl FnMut(&NumberBox, f64) + 'static) {
        *self.0.on_change.borrow_mut() = Some(Box::new(f));
    }

    /// The text currently in the box (may be mid-edit).
    pub fn text(&self) -> String {
        self.0.editor.text()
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

    /// `s` without the characters no number has.
    fn numeric(&self, s: &str) -> String {
        let hex = self.0.hex.get();
        s.chars()
            .filter(|c| {
                c.is_ascii_digit()
                    || matches!(c, '-' | '+')
                    || if hex {
                        c.is_ascii_hexdigit() || matches!(c, 'x' | 'X')
                    } else {
                        matches!(c, '.' | ',' | 'e' | 'E')
                    }
            })
            .collect()
    }

    /// Digits after the point actually used (none in hex).
    fn places(&self) -> usize {
        if self.0.hex.get() {
            0
        } else {
            self.0.decimals.get()
        }
    }

    /// Snap to the steps (if asked), round to `decimals` places, then
    /// clamp into the range.
    fn fit(&self, value: f64) -> f64 {
        let value = if self.0.snap.get() {
            let min = self.0.min.get();
            let base = if min.is_finite() { min } else { 0.0 };
            let step = self.0.step.get();
            base + ((value - base) / step).round() * step
        } else {
            value
        };
        let scale = 10f64.powi(self.places() as i32);
        let rounded = (value * scale).round() / scale;
        let v = if rounded.is_finite() { rounded } else { value };
        // `+ 0.0` turns -0 into 0, so it is never shown as "-0".
        v.clamp(self.0.min.get(), self.0.max.get()) + 0.0
    }

    fn format(&self, value: f64) -> String {
        if self.0.hex.get() {
            let n = value as i64;
            return if n < 0 { format!("-{:X}", n.unsigned_abs()) } else { format!("{n:X}") };
        }
        let text = format!("{:.*}", self.0.decimals.get(), value);
        if self.0.thousands.get() {
            group_thousands(&text)
        } else {
            text
        }
    }

    /// The number in `text`, as this box reads it.
    fn parse(&self, text: &str) -> Option<f64> {
        let text = text.trim();
        let v = if self.0.hex.get() {
            let (negative, digits) = match text.strip_prefix('-') {
                Some(rest) => (true, rest),
                None => (false, text),
            };
            let digits = digits.trim_start_matches("0x").trim_start_matches("0X");
            let n = i64::from_str_radix(digits, 16).ok()? as f64;
            if negative {
                -n
            } else {
                n
            }
        } else if self.0.thousands.get() {
            text.replace(',', "").parse().ok()?
        } else {
            text.replace(',', ".").parse().ok()?
        };
        v.is_finite().then_some(v)
    }

    /// Replace the text with the value, caret at the end.
    fn show_value(&self) {
        self.0.editor.set_text(self.format(self.get()));
        self.0.editor.key(&Key::End);
    }

    /// Apply the typed text, or put the value back if it is not a number.
    fn commit(&self) {
        match self.parse(&self.text()) {
            Some(v) => self.set_value(v),
            None => self.show_value(),
        }
    }

    /// Apply the typed text, then move `steps` steps. With `wrap`, moving
    /// on from one end of the range goes to the other.
    fn step_by(&self, steps: f64) {
        self.commit();
        let (min, max, now) = (self.0.min.get(), self.0.max.get(), self.get());
        let mut next = now + steps * self.0.step.get();
        if self.0.wrap.get() && min.is_finite() && max.is_finite() {
            if next > max {
                next = if now >= max { min } else { max };
            } else if next < min {
                next = if now <= min { max } else { min };
            }
        }
        self.set_value(next);
    }

    /// Steps for one arrow press: `page_step` with Shift held.
    fn arrow_steps(&self) -> f64 {
        if modifiers::current().shift {
            self.0.page_step.get()
        } else {
            1.0
        }
    }

    /// The up and down buttons (empty when hidden).
    fn buttons(&self) -> (Rect, Rect) {
        let r = self.rect();
        let w = if self.0.show_buttons.get() { BUTTONS_W.min(r.w) } else { 0.0 };
        let h = r.h / 2.0;
        let x = r.x + r.w - w;
        (Rect::new(Point::new(x, r.y), Size::new(w, h)), Rect::new(Point::new(x, r.y + h), Size::new(w, r.h - h)))
    }
}

impl Widget for NumberBox {
    fn base(&self) -> &WidgetBase {
        &self.0.editor.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let node = self.0.editor.access_node(AccessRole::SpinButton);
        let affix = |text: String| if text.is_empty() { None } else { Some(text) };
        let value = [affix(self.0.editor.prefix_text()), Some(self.text()), affix(self.0.editor.suffix_text())];
        let value: Vec<String> = value.into_iter().flatten().collect();
        Some(
            node.value(value.join(" "))
                .range(self.get(), self.0.min.get(), self.0.max.get())
                .step(self.0.step.get())
                .adjustable(),
        )
    }

    fn access_action(&self, _part: Option<u64>, action: &AccessAction) -> bool {
        match action {
            AccessAction::Click => self.focus(),
            AccessAction::Increment => self.step_by(1.0),
            AccessAction::Decrement => self.step_by(-1.0),
            AccessAction::SetNumber(value) => self.set_value(*value),
            AccessAction::SetText(text) => match self.parse(text) {
                Some(value) => self.set_value(value),
                None => return false,
            },
            AccessAction::InsertText(text) => return self.key(&Key::Text(text.clone())),
            _ => return self.0.editor.access_action(action),
        }
        true
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        self.0.editor.layout(text, origin, constraints)
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        self.0.editor.paint(canvas, self.has_focus());
        if !self.0.show_buttons.get() {
            return;
        }
        let opacity = if self.is_enabled() { 1.0 } else { 0.5 };
        canvas.with_opacity(opacity, |canvas| self.paint_buttons(canvas, input));
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let rect = self.rect();
        if !self.is_enabled() || !(rect.contains(press) && rect.contains(release)) {
            return;
        }
        let (up, down) = self.buttons();
        let this = self.clone();
        let hit = |r: Rect| r.contains(press) && r.contains(release);
        if hit(up) {
            out.push(Box::new(move || {
                this.focus();
                this.step_by(this.arrow_steps());
            }));
        } else if hit(down) {
            out.push(Box::new(move || {
                this.focus();
                this.step_by(-this.arrow_steps());
            }));
        } else if !up.contains(release) && !down.contains(release) {
            out.push(Box::new(move || {
                this.focus();
                this.0.editor.place_caret(release);
            }));
        }
    }

    fn cursor_at(&self, at: Point) -> Option<Cursor> {
        let (up, down) = self.buttons();
        if !self.rect().contains(at) {
            None
        } else if !self.is_enabled() || up.contains(at) || down.contains(at) {
            Some(Cursor::Arrow)
        } else {
            Some(Cursor::Text)
        }
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        // Steps are for the wheel; a finger is scrolling the page.
        if finger::swiping() || delta == 0.0 || !self.rect().contains(at) || !self.has_focus() || !self.is_enabled() {
            return false;
        }
        self.step_by(delta.signum() as f64 * self.arrow_steps());
        true
    }

    fn key(&self, key: &Key) -> bool {
        if !self.is_enabled() {
            return false;
        }
        let (min, max) = (self.0.min.get(), self.0.max.get());
        let page = self.0.page_step.get();
        match key {
            Key::Up => self.step_by(self.arrow_steps()),
            Key::Down => self.step_by(-self.arrow_steps()),
            Key::PageUp => self.step_by(page),
            Key::PageDown => self.step_by(-page),
            Key::Home if min.is_finite() && modifiers::current().command() => self.set_value(min),
            Key::End if max.is_finite() && modifiers::current().command() => self.set_value(max),
            Key::Enter => self.commit(),
            // Undo typing; with nothing to undo, leave Escape to the window.
            Key::Escape if self.text() != self.format(self.get()) => self.show_value(),
            Key::Text(s) => {
                let s = self.numeric(s);
                if !s.is_empty() {
                    self.0.editor.key(&Key::Text(s));
                }
            }
            Key::Edit(edit) => {
                self.0.editor.key(&Key::Edit(TextEdit { text: self.numeric(&edit.text), ..edit.clone() }));
            }
            other => return self.0.editor.key(other),
        }
        true
    }

    fn text_input(&self) -> Option<TextInput> {
        // Keyboards for numbers have no A to F.
        let kind = if self.0.hex.get() { TextKind::Code } else { TextKind::Number };
        Some(TextInput { kind, ..self.0.editor.text_input()? })
    }

    fn blur(&self) {
        self.commit();
    }

    fn focusable(&self) -> bool {
        self.is_enabled()
    }
}

impl NumberBox {
    fn paint_buttons(&self, canvas: &mut Canvas, input: &Input) {
        let theme = theme::current();
        let (up, down) = self.buttons();
        let wraps = self.0.wrap.get() && self.0.min.get().is_finite() && self.0.max.get().is_finite();
        let at_min = !wraps && self.get() <= self.0.min.get();
        let at_max = !wraps && self.get() >= self.0.max.get();
        // Divider between the text and the buttons.
        let line = Rect::new(Point::new(up.x, up.y + 4.0), Size::new(1.0, (self.rect().h - 8.0).max(0.0)));
        canvas.fill_rect(line, theme.border);
        for (area, dir, disabled) in [(up, -1.0, at_max), (down, 1.0, at_min)] {
            let hover = input.mouse.is_some_and(|p| area.contains(p));
            let color = if disabled {
                theme.border
            } else if hover {
                theme.text
            } else {
                theme.text_dim
            };
            let (cx, cy) = (area.x + area.w / 2.0, area.y + area.h / 2.0);
            // Pointing up (dir -1) or down (dir 1), drawn toward the middle.
            let tip = Point::new(cx, cy + dir * ARROW / 2.0);
            let y = cy - dir * ARROW / 2.0;
            canvas.fill_triangle(Point::new(cx - ARROW, y), Point::new(cx + ARROW, y), tip, color);
        }
    }
}

/// `-1234567.5` as `-1,234,567.5`.
fn group_thousands(text: &str) -> String {
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text),
    };
    let (int, frac) = match digits.find('.') {
        Some(i) => digits.split_at(i),
        None => (digits, ""),
    };
    let mut out = String::from(sign);
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out.push_str(frac);
    out
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::NumberBox;
    use crate::prelude::*;

    fn typed(nb: &NumberBox, keys: &[Key]) {
        for key in keys {
            nb.key(key);
        }
    }

    #[test]
    fn steps_clamp_and_format() {
        let nb = NumberBox::new().range(0.0, 1.0).step(0.25).decimals(2).value(0.5);
        assert_eq!(nb.text(), "0.50");
        typed(&nb, &[Key::Up, Key::Up, Key::Up]);
        assert_eq!(nb.get(), 1.0);
        assert_eq!(nb.text(), "1.00");
        typed(&nb, &[Key::Down]);
        assert_eq!(nb.text(), "0.75");
        nb.set_value(-3.0);
        assert_eq!(nb.text(), "0.00");
    }

    #[test]
    fn typed_text_applies_on_enter_and_bad_text_reverts() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let nb = NumberBox::new().range(-10.0, 10.0).decimals(1);
        let log = seen.clone();
        nb.on_change(move |_, v| log.borrow_mut().push(v));

        // Letters are ignored; the caret starts after "0.0".
        typed(&nb, &[Key::Backspace, Key::Backspace, Key::Backspace, Key::Text("2x,46".into())]);
        assert_eq!(nb.text(), "2,46");
        assert_eq!(nb.get(), 0.0); // not applied yet
        typed(&nb, &[Key::Enter]);
        assert_eq!((nb.get(), nb.text().as_str()), (2.5, "2.5"));

        typed(&nb, &[Key::Text("--".into())]);
        nb.commit(); // what losing focus does
        assert_eq!((nb.get(), nb.text().as_str()), (2.5, "2.5"));

        typed(&nb, &[Key::Home, Key::Text("9".into()), Key::Enter]);
        assert_eq!(nb.get(), 10.0); // 92.5 clamped
        assert_eq!(*seen.borrow(), vec![2.5, 10.0]);
    }

    #[test]
    fn hex_thousands_and_affixes() {
        let nb = NumberBox::new().hex(true).range(0.0, 255.0).value(200.0);
        assert_eq!(nb.text(), "C8");
        nb.key(&Key::Up);
        assert_eq!(nb.text(), "C9");
        typed(&nb, &[Key::SelectAll, Key::Text("0x1fz".into()), Key::Enter]);
        assert_eq!(nb.get(), 31.0);

        let nb = NumberBox::new().thousands(true).decimals(2).value(-1234567.5);
        assert_eq!(nb.text(), "-1,234,567.50");
        typed(&nb, &[Key::SelectAll, Key::Text("12,000".into()), Key::Enter]);
        assert_eq!(nb.get(), 12000.0);
        assert_eq!(super::group_thousands("999"), "999");
        assert_eq!(super::group_thousands("1000.25"), "1,000.25");
    }

    #[test]
    fn wrap_page_steps_and_snap() {
        let nb = NumberBox::new().range(0.0, 10.0).wrap(true).value(9.0);
        typed(&nb, &[Key::Up]);
        assert_eq!(nb.get(), 10.0, "reaches the end first");
        typed(&nb, &[Key::Up]);
        assert_eq!(nb.get(), 0.0, "then wraps around");
        typed(&nb, &[Key::Down]);
        assert_eq!(nb.get(), 10.0);

        let nb = NumberBox::new().range(0.0, 100.0).page_step(5.0).value(50.0);
        typed(&nb, &[Key::PageUp]);
        assert_eq!(nb.get(), 55.0);

        let nb = NumberBox::new().step(5.0).snap_to_step(true).value(7.0);
        assert_eq!(nb.get(), 5.0);
    }

    #[test]
    fn disabled_ignores_keys() {
        let nb = NumberBox::new().value(1.0).enabled(false);
        assert!(!nb.key(&Key::Up));
        assert_eq!(nb.get(), 1.0);
        assert!(!nb.focusable());
    }

    #[test]
    fn buttons_step() {
        let Ok(text) = Text::load_default() else { return };
        let nb = NumberBox::new().value(5.0);
        nb.layout(&text, Point::ZERO, Constraints::loose(Size::new(400.0, 100.0)));
        let (up, down) = nb.buttons();
        let click = |r: Rect| {
            let p = Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
            let mut out = Vec::new();
            nb.click(p, p, &mut out);
            out.into_iter().for_each(|a| a());
        };
        click(up);
        click(up);
        click(down);
        assert_eq!(nb.get(), 6.0);
    }
}
