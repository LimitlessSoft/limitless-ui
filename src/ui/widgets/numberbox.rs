use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Cursor, Input, Key, Widget, WidgetBase};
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
/// let price = NumberBox::new().step(0.25).decimals(2);
/// ```
///
/// The buttons, the Up/Down keys and the mouse wheel (while it has focus)
/// add or take away one `step`. Typed text is applied on Enter or when the
/// box loses focus; text that is not a number puts the last value back.
/// Values are kept within the range and rounded to `decimals` places.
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
    /// Focus as of the last paint, to notice when it is lost.
    was_focused: Cell<bool>,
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
            was_focused: Cell::new(false),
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

    /// Round to `decimals` places, then clamp into the range.
    fn fit(&self, value: f64) -> f64 {
        let scale = 10f64.powi(self.0.decimals.get() as i32);
        let rounded = (value * scale).round() / scale;
        let v = if rounded.is_finite() { rounded } else { value };
        // `+ 0.0` turns -0 into 0, so it is never shown as "-0".
        v.clamp(self.0.min.get(), self.0.max.get()) + 0.0
    }

    fn format(&self, value: f64) -> String {
        format!("{:.*}", self.0.decimals.get(), value)
    }

    /// Replace the text with the value, caret at the end.
    fn show_value(&self) {
        self.0.editor.set_text(self.format(self.get()));
        self.0.editor.key(&Key::End);
    }

    /// Apply the typed text, or put the value back if it is not a number.
    fn commit(&self) {
        let text = self.text().trim().replace(',', ".");
        match text.parse::<f64>() {
            Ok(v) if v.is_finite() => self.set_value(v),
            _ => self.show_value(),
        }
    }

    /// Apply the typed text, then move `steps` steps.
    fn step_by(&self, steps: f64) {
        self.commit();
        self.set_value(self.get() + steps * self.0.step.get());
    }

    /// The up and down buttons.
    fn buttons(&self) -> (Rect, Rect) {
        let r = self.rect();
        let w = BUTTONS_W.min(r.w);
        let h = r.h / 2.0;
        let x = r.x + r.w - w;
        (
            Rect::new(Point::new(x, r.y), Size::new(w, h)),
            Rect::new(Point::new(x, r.y + h), Size::new(w, r.h - h)),
        )
    }
}

impl Widget for NumberBox {
    fn base(&self) -> &WidgetBase {
        &self.0.editor.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        self.0.editor.layout(text, origin, constraints)
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        // There is no "focus lost" event: notice it here.
        let focused = self.has_focus();
        if self.0.was_focused.replace(focused) && !focused {
            self.commit();
        }
        self.0.editor.paint(canvas, focused);

        let theme = theme::current();
        let (up, down) = self.buttons();
        let at_min = self.get() <= self.0.min.get();
        let at_max = self.get() >= self.0.max.get();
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
            canvas.fill_triangle(
                Point::new(cx - ARROW, y),
                Point::new(cx + ARROW, y),
                tip,
                color,
            );
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let rect = self.rect();
        if !(rect.contains(press) && rect.contains(release)) {
            return;
        }
        let (up, down) = self.buttons();
        let this = self.clone();
        let hit = |r: Rect| r.contains(press) && r.contains(release);
        if hit(up) {
            out.push(Box::new(move || {
                this.focus();
                this.step_by(1.0);
            }));
        } else if hit(down) {
            out.push(Box::new(move || {
                this.focus();
                this.step_by(-1.0);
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
        } else if up.contains(at) || down.contains(at) {
            Some(Cursor::Arrow)
        } else {
            Some(Cursor::Text)
        }
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        if delta == 0.0 || !self.rect().contains(at) || !self.has_focus() {
            return false;
        }
        self.step_by(delta.signum() as f64);
        true
    }

    fn key(&self, key: &Key) {
        match key {
            Key::Up => self.step_by(1.0),
            Key::Down => self.step_by(-1.0),
            Key::Enter => self.commit(),
            Key::Text(s) => {
                let s: String = s
                    .chars()
                    .filter(|c| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | ',' | 'e' | 'E'))
                    .collect();
                if !s.is_empty() {
                    self.0.editor.key(&Key::Text(s));
                }
            }
            other => self.0.editor.key(other),
        }
    }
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
