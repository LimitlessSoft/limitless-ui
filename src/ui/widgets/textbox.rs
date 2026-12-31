use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::{Rc, Weak};

use zeroize::Zeroizing;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessAction, AccessNode, AccessRole};
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::widget::{
    Action, Align, Constraints, Cursor, DragFn, Input, Key, TextInput, TextKind, Widget, WidgetBase,
};
use crate::ui::widgets::editor::{Editor, ERROR_COLOR};
use crate::ui::widgets::textarea::select_by_drag;

/// Width of each button at the right end (clear, show password).
const BUTTON_W: f32 = 24.0;
/// Size of the icons on those buttons.
const BUTTON_ICON: f32 = 12.0;
/// Space between the box and the message line under it.
const FOOTER_GAP: f32 = 4.0;
/// The message line's font size, relative to the theme's.
const FOOTER_FONT: f32 = 0.85;
/// What a password box shows for each character.
const PASSWORD_MASK: char = '•';

type Callback = Box<dyn FnMut(&TextBox)>;
type Validator = Box<dyn Fn(&str) -> Result<(), String>>;

/// A one-line text input.
///
/// ```ignore
/// let name = TextBox::new().placeholder("Your name");
/// name.on_change(|name| println!("{}", name.text()));
///
/// let search = TextBox::new().icon(Icon::Search).clearable(true);
/// search.on_submit(|s| println!("search for {}", s.text()));
///
/// let pin = TextBox::new().password(true).digits_only().max_length(6);
/// let email = TextBox::new()
///     .helper("We never share it")
///     .validator(|s| if s.contains('@') { Ok(()) } else { Err("Not an email".into()) });
/// ```
///
/// Click it to type. Editing keys work as in `TextArea` (selection, word
/// moves, clipboard, undo); drag or double-click to select. Enter calls
/// `on_submit`.
///
/// Under the box an optional line shows the error from the `validator`
/// (the frame turns red), else the `helper` text, and with `show_count`
/// how many characters of `max_length` are used.
///
/// Cloning gives another handle to the same box, not a copy.
#[derive(Clone)]
pub struct TextBox(Rc<Inner>);

struct Inner {
    editor: Rc<Editor>,
    on_change: RefCell<Option<Callback>>,
    on_submit: RefCell<Option<Callback>>,
    validator: RefCell<Option<Validator>>,
    /// The message shown under the box while the text is not valid.
    error: RefCell<Option<String>>,
    helper: RefCell<String>,
    max_length: Cell<Option<usize>>,
    show_count: Cell<bool>,
    clearable: Cell<bool>,
    password: Cell<bool>,
    /// A password box currently showing its text.
    revealed: Cell<bool>,
}

/// The buttons at the right end of the box.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Button {
    Clear,
    Reveal,
}

impl Default for TextBox {
    fn default() -> Self {
        Self::new()
    }
}

impl TextBox {
    pub fn new() -> Self {
        let inner = Rc::new(Inner {
            editor: Rc::new(Editor::new(false, 1)),
            on_change: RefCell::new(None),
            on_submit: RefCell::new(None),
            validator: RefCell::new(None),
            error: RefCell::new(None),
            helper: RefCell::new(String::new()),
            max_length: Cell::new(None),
            show_count: Cell::new(false),
            clearable: Cell::new(false),
            password: Cell::new(false),
            revealed: Cell::new(false),
        });
        let weak: Weak<Inner> = Rc::downgrade(&inner);
        inner.editor.set_on_change(Box::new(move || {
            if let Some(inner) = weak.upgrade() {
                TextBox(inner).edited();
            }
        }));
        TextBox(inner)
    }

    /// Width in logical pixels (default 220).
    pub fn width(self, width: f32) -> Self {
        self.0.editor.set_width(width);
        self
    }

    /// Grey hint shown while the box is empty and not focused.
    pub fn placeholder(self, text: impl Into<String>) -> Self {
        self.0.editor.set_placeholder(text.into());
        self
    }

    pub fn text(&self) -> String {
        self.0.editor.text()
    }

    /// Replace the text (newlines are dropped). Does not call `on_change`.
    pub fn set_text(&self, text: impl Into<String>) {
        self.0.editor.set_text(text.into());
    }

    /// Remove all text (undoable, except in a `password` box). Calls
    /// `on_change` if there was any.
    pub fn clear(&self) {
        self.0.editor.select_all();
        self.0.editor.replace_selection("");
    }

    /// What to do after the user changes the text. The function gets this box.
    pub fn on_change(&self, f: impl FnMut(&TextBox) + 'static) {
        *self.0.on_change.borrow_mut() = Some(Box::new(f));
    }

    /// What to do when Enter is pressed in the box. With a `validator`,
    /// only while the text is valid.
    pub fn on_submit(&self, f: impl FnMut(&TextBox) + 'static) {
        *self.0.on_submit.borrow_mut() = Some(Box::new(f));
    }

    fn edited(&self) {
        if self.0.validator.borrow().is_some() {
            self.check();
        }
        fire(&self.0.on_change, self);
    }
}

/// Run the callback in `slot`, taken out while it runs so it may replace itself.
fn fire(slot: &RefCell<Option<Callback>>, tb: &TextBox) {
    let Some(mut f) = slot.borrow_mut().take() else {
        return;
    };
    f(tb);
    let mut slot = slot.borrow_mut();
    if slot.is_none() {
        *slot = Some(f);
    }
}

impl TextBox {
    /// Text can be selected and copied, but not changed by the user.
    pub fn read_only(self, on: bool) -> Self {
        self.set_read_only(on);
        self
    }

    pub fn set_read_only(&self, on: bool) {
        self.0.editor.set_read_only(on);
    }

    pub fn is_read_only(&self) -> bool {
        self.0.editor.is_read_only()
    }

    /// A disabled box is faded, can't be focused and ignores the mouse
    /// (default enabled).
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

    /// At most `max` characters: typing and pasting stop there.
    pub fn max_length(self, max: usize) -> Self {
        self.0.editor.set_max_length(Some(max));
        self.0.max_length.set(Some(max));
        self
    }

    /// Show "used / max" characters under the box (needs `max_length`).
    pub fn show_count(self, on: bool) -> Self {
        self.0.show_count.set(on);
        self
    }

    /// Only let the user type or paste characters `keep` accepts. Text set
    /// by the program is not filtered.
    pub fn filter(self, keep: impl Fn(char) -> bool + 'static) -> Self {
        self.0.editor.set_filter(Some(Rc::new(keep)));
        self
    }

    /// Only let the user type digits (0-9).
    pub fn digits_only(self) -> Self {
        self.0.editor.set_kind(TextKind::Number);
        self.filter(|c| c.is_ascii_digit())
    }

    /// Hide the text behind dots, with a button to show it. Copy and cut
    /// are off, and word moves jump over the whole text.
    ///
    /// The box wipes the text from memory when it is changed, cleared or
    /// dropped, so there is no undo. What `text()` returns is a copy, which
    /// is yours to wipe (e.g. with the `zeroize` crate). Copies out of reach
    /// are the system's: its clipboard, input events and on-screen keyboard.
    pub fn password(self, on: bool) -> Self {
        self.0.password.set(on);
        self.0.editor.set_secret(on);
        self.set_revealed(false);
        self
    }

    /// Show (or hide again) a password box's text, as its eye button does.
    pub fn set_revealed(&self, on: bool) {
        let hide = self.0.password.get() && !on;
        self.0.revealed.set(on && self.0.password.get());
        self.0.editor.set_mask(hide.then_some(PASSWORD_MASK));
    }

    pub fn is_revealed(&self) -> bool {
        self.0.revealed.get()
    }

    /// A × button at the right end that clears the text (default false).
    pub fn clearable(self, on: bool) -> Self {
        self.0.clearable.set(on);
        self
    }

    /// An icon left of the text, e.g. `Icon::Search`.
    pub fn icon(self, icon: Icon) -> Self {
        self.0.editor.set_icon(Some(icon));
        self
    }

    /// Fixed grey text before the editable text, e.g. `"https://"`.
    pub fn prefix(self, text: impl Into<String>) -> Self {
        self.0.editor.set_prefix(text.into());
        self
    }

    /// Fixed grey text after the editable text, e.g. `".com"` or `"kg"`.
    pub fn suffix(self, text: impl Into<String>) -> Self {
        self.0.editor.set_suffix(text.into());
        self
    }

    /// Where a text shorter than the box sits: left (default), center or right.
    pub fn align(self, align: Align) -> Self {
        self.0.editor.set_align(align);
        self
    }

    /// Grey text under the box, e.g. a hint about the format. Replaced by
    /// the error while there is one.
    pub fn helper(self, text: impl Into<String>) -> Self {
        *self.0.helper.borrow_mut() = text.into();
        self
    }

    /// Check the text after every change and when the box loses focus:
    /// `Err(message)` turns the frame red and shows the message under it.
    pub fn validator(self, check: impl Fn(&str) -> Result<(), String> + 'static) -> Self {
        *self.0.validator.borrow_mut() = Some(Box::new(check));
        self
    }

    /// Run the `validator` now (e.g. before sending a form) and show the
    /// result. Returns whether the text is valid; true without a validator
    /// (unless `set_error` set an error).
    pub fn check(&self) -> bool {
        let result = match &*self.0.validator.borrow() {
            Some(check) => check(&Zeroizing::new(self.text())),
            None => return self.error().is_none(),
        };
        self.set_error(result.err());
        self.error().is_none()
    }

    /// Show an error under the box (red frame), or clear it with `None`.
    pub fn set_error(&self, message: Option<String>) {
        self.0.editor.set_error(message.is_some());
        *self.0.error.borrow_mut() = message;
    }

    /// The error shown now, if any.
    pub fn error(&self) -> Option<String> {
        self.0.error.borrow().clone()
    }

    /// The selected bytes (empty at the caret when nothing is selected).
    pub fn selection(&self) -> Range<usize> {
        self.0.editor.selection()
    }

    pub fn set_selection(&self, range: Range<usize>) {
        self.0.editor.set_selection(range);
    }

    pub fn select_all(&self) {
        self.0.editor.select_all();
    }

    pub fn undo(&self) -> bool {
        self.0.editor.undo()
    }

    pub fn redo(&self) -> bool {
        self.0.editor.redo()
    }

    /// The buttons shown at the right end, from left to right.
    fn buttons(&self) -> Vec<(Button, Rect)> {
        let frame = self.0.editor.frame();
        let mut kinds = Vec::new();
        if self.0.clearable.get() {
            kinds.push(Button::Clear);
        }
        if self.0.password.get() {
            kinds.push(Button::Reveal);
        }
        let right = frame.x + frame.w - 4.0;
        let n = kinds.len();
        kinds
            .into_iter()
            .enumerate()
            .map(|(i, kind)| {
                let x = right - (n - i) as f32 * BUTTON_W;
                (kind, Rect::new(Point::new(x, frame.y), Size::new(BUTTON_W, frame.h)))
            })
            .collect()
    }

    /// The clear button only shows when there is something to clear.
    fn button_shown(&self, kind: Button) -> bool {
        match kind {
            Button::Clear => !self.0.editor.is_empty() && !self.is_read_only() && self.is_enabled(),
            Button::Reveal => true,
        }
    }

    fn button_at(&self, p: Point) -> Option<Button> {
        self.buttons().into_iter().find(|(kind, r)| r.contains(p) && self.button_shown(*kind)).map(|(kind, _)| kind)
    }

    /// Whether the message line under the box is needed.
    fn has_footer(&self) -> bool {
        !self.0.helper.borrow().is_empty()
            || self.0.validator.borrow().is_some()
            || self.0.error.borrow().is_some()
            || (self.0.show_count.get() && self.0.max_length.get().is_some())
    }

    fn paint_extras(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        for (kind, r) in self.buttons() {
            if !self.button_shown(kind) {
                continue;
            }
            let hover = input.mouse.is_some_and(|p| r.contains(p));
            let color = if hover { t.text } else { t.text_dim };
            let icon = match kind {
                Button::Clear => Icon::Close,
                Button::Reveal if self.is_revealed() => Icon::EyeOff,
                Button::Reveal => Icon::Eye,
            };
            let size = if kind == Button::Clear { BUTTON_ICON * 0.75 } else { BUTTON_ICON };
            let area = Rect::new(Point::new(r.x + (r.w - size) / 2.0, r.y + (r.h - size) / 2.0), Size::new(size, size));
            icons::draw(canvas, icon, area, color);
        }
        if !self.has_footer() {
            return;
        }
        let frame = self.0.editor.frame();
        let font = t.font_size * FOOTER_FONT;
        let y = frame.y + frame.h + FOOTER_GAP;
        let error = self.0.error.borrow();
        let (message, color) = match &*error {
            Some(e) => (e.clone(), ERROR_COLOR),
            None => (self.0.helper.borrow().clone(), t.text_dim),
        };
        if !message.is_empty() {
            canvas.draw_text(&message, Point::new(frame.x + 2.0, y), font, color);
        }
        if let (true, Some(max)) = (self.0.show_count.get(), self.0.max_length.get()) {
            let count = format!("{} / {max}", self.0.editor.char_count());
            let w = canvas.text().measure(&count, font).w;
            canvas.draw_text(&count, Point::new(frame.x + frame.w - w - 2.0, y), font, t.text_dim);
        }
    }
}

impl Widget for TextBox {
    fn base(&self) -> &WidgetBase {
        &self.0.editor.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        // A password stays one while it is shown.
        let role = if self.0.password.get() { AccessRole::PasswordField } else { AccessRole::TextField };
        let mut node = self.0.editor.access_node(role).invalid(self.error().is_some());
        node.description = self.error().or_else(|| Some(self.0.helper.borrow().clone())).filter(|t| !t.is_empty());
        for (kind, rect) in self.buttons() {
            if self.button_shown(kind) {
                let button = AccessNode::new(AccessRole::Button).rect(rect).clickable().disabled(!self.is_enabled());
                let (key, button) = match kind {
                    Button::Clear => (0, button.name("Clear")),
                    Button::Reveal => (1, button.name("Show password").checked(self.is_revealed())),
                };
                node.push_part(key, button);
            }
        }
        Some(node)
    }

    fn access_action(&self, part: Option<u64>, action: &AccessAction) -> bool {
        match (part, action) {
            (Some(_), _) => false,
            (None, AccessAction::Click) => {
                self.focus();
                true
            }
            (None, action) => self.0.editor.access_action(action),
        }
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let footer = if self.has_footer() {
            FOOTER_GAP + text.line_height(theme::current().font_size * FOOTER_FONT)
        } else {
            0.0
        };
        let n = self.0.clearable.get() as u8 + self.0.password.get() as u8;
        self.0.editor.set_footer(footer);
        self.0.editor.set_inset_right(n as f32 * BUTTON_W);
        self.0.editor.layout(text, origin, constraints)
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        self.0.editor.paint(canvas, self.has_focus());
        let opacity = if self.is_enabled() { 1.0 } else { 0.5 };
        canvas.with_opacity(opacity, |canvas| self.paint_extras(canvas, input));
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let frame = self.0.editor.frame();
        if !self.is_enabled() || !(frame.contains(press) && frame.contains(release)) {
            return;
        }
        let this = self.clone();
        match (self.button_at(press), self.button_at(release)) {
            (Some(a), Some(b)) if a == b => out.push(Box::new(move || {
                this.focus();
                match a {
                    Button::Clear => this.clear(),
                    Button::Reveal => this.set_revealed(!this.is_revealed()),
                }
            })),
            (None, None) => out.push(Box::new(move || {
                this.focus();
                this.0.editor.click(release);
            })),
            _ => {}
        }
    }

    fn drag_start(&self, at: Point) -> Option<DragFn> {
        if !self.is_enabled() || self.button_at(at).is_some() || !self.0.editor.frame().contains(at) {
            return None;
        }
        select_by_drag(self, &self.0.editor, at)
    }

    fn cursor_at(&self, at: Point) -> Option<Cursor> {
        if !self.0.editor.frame().contains(at) {
            return None;
        }
        if !self.is_enabled() || self.button_at(at).is_some() {
            Some(Cursor::Arrow)
        } else {
            Some(Cursor::Text)
        }
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        self.rect().contains(at) && self.0.editor.scroll_wheel(delta)
    }

    fn key(&self, key: &Key) -> bool {
        if !self.is_enabled() {
            return false;
        }
        if *key == Key::Enter {
            if self.0.on_submit.borrow().is_none() {
                return false;
            }
            if self.check() {
                fire(&self.0.on_submit, self);
            }
            return true;
        }
        self.0.editor.key(key)
    }

    fn text_input(&self) -> Option<TextInput> {
        self.0.editor.text_input()
    }

    fn blur(&self) {
        if self.0.validator.borrow().is_some() {
            self.check();
        }
    }

    fn focusable(&self) -> bool {
        self.is_enabled()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use crate::prelude::*;

    fn type_text(tb: &TextBox, s: &str) {
        tb.key(&Key::Text(s.to_string()));
    }

    #[test]
    fn filter_keeps_only_allowed_characters() {
        let tb = TextBox::new().digits_only();
        assert_eq!(tb.text_input().unwrap().kind, TextKind::Number);
        type_text(&tb, "a1b2 3");
        assert_eq!(tb.text(), "123");
        tb.set_text("abc"); // the program is not filtered
        assert_eq!(tb.text(), "abc");
    }

    #[test]
    fn validator_sets_and_clears_the_error() {
        let tb = TextBox::new().validator(|s| if s.len() >= 3 { Ok(()) } else { Err("Too short".into()) });
        type_text(&tb, "ab");
        assert_eq!(tb.error().as_deref(), Some("Too short"));
        type_text(&tb, "c");
        assert_eq!(tb.error(), None);
        tb.set_text("");
        assert!(!tb.check());
    }

    #[test]
    fn enter_submits_only_valid_text() {
        let submitted = Rc::new(RefCell::new(Vec::new()));
        let tb = TextBox::new().validator(|s| if s.is_empty() { Err("Required".into()) } else { Ok(()) });
        let log = submitted.clone();
        tb.on_submit(move |tb| log.borrow_mut().push(tb.text()));
        tb.key(&Key::Enter);
        type_text(&tb, "hi");
        tb.key(&Key::Enter);
        assert_eq!(*submitted.borrow(), ["hi"]);
        assert!(!TextBox::new().key(&Key::Enter), "without on_submit Enter is not used");
    }

    #[test]
    fn password_hides_and_does_not_copy() {
        clipboard::set("before".to_string());
        let tb = TextBox::new().password(true);
        type_text(&tb, "secret");
        tb.key(&Key::SelectAll);
        tb.key(&Key::Copy);
        assert_eq!(clipboard::get().as_deref(), Some("before"));
        assert!(!tb.is_revealed());
        tb.set_revealed(true);
        assert!(tb.is_revealed());
    }

    #[test]
    fn password_keeps_no_history() {
        let tb = TextBox::new();
        type_text(&tb, "before");
        let tb = tb.password(true);
        assert!(!tb.undo(), "what was typed before is forgotten");
        type_text(&tb, "1");
        tb.key(&Key::Backspace);
        type_text(&tb, "\u{17e}23");
        tb.key(&Key::Left);
        type_text(&tb, "x");
        assert_eq!(tb.text(), "before\u{17e}2x3");
        tb.key(&Key::Undo);
        assert_eq!(tb.text(), "before\u{17e}2x3");
        tb.clear();
        assert!(!tb.undo());
        assert_eq!(tb.text(), "");
    }

    #[test]
    fn disabled_box_ignores_keys() {
        let tb = TextBox::new().enabled(false);
        type_text(&tb, "x");
        assert_eq!(tb.text(), "");
        assert!(!tb.focusable());
    }

    #[test]
    fn clear_calls_on_change() {
        let tb = TextBox::new();
        let n = Rc::new(std::cell::Cell::new(0));
        let seen = n.clone();
        tb.on_change(move |_| seen.set(seen.get() + 1));
        type_text(&tb, "abc");
        tb.clear();
        assert_eq!(tb.text(), "");
        assert_eq!(n.get(), 2);
    }
}
