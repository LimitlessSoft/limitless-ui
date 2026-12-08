use std::rc::Rc;

use crate::base::geometry::{Point, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::widget::{Action, Constraints, Cursor, Input, Key, Widget, WidgetBase};
use crate::ui::widgets::editor::Editor;

/// A one-line text input.
///
/// ```ignore
/// let name = TextBox::new().placeholder("Your name");
/// name.on_change(|name| println!("{}", name.text()));
/// ```
///
/// Click it to type. Cloning gives another handle to the same box, not a copy.
#[derive(Clone)]
pub struct TextBox(Rc<Editor>);

impl Default for TextBox {
    fn default() -> Self {
        Self::new()
    }
}

impl TextBox {
    pub fn new() -> Self {
        TextBox(Rc::new(Editor::new(false, 1)))
    }

    /// Width in logical pixels (default 220).
    pub fn width(self, width: f32) -> Self {
        self.0.set_width(width);
        self
    }

    /// Grey hint shown while the box is empty and not focused.
    pub fn placeholder(self, text: impl Into<String>) -> Self {
        self.0.set_placeholder(text.into());
        self
    }

    pub fn text(&self) -> String {
        self.0.text()
    }

    /// Replace the text (newlines are dropped). Does not call `on_change`.
    pub fn set_text(&self, text: impl Into<String>) {
        self.0.set_text(text.into());
    }

    /// What to do after the user changes the text. The function gets this box.
    pub fn on_change(&self, mut f: impl FnMut(&TextBox) + 'static) {
        let weak = Rc::downgrade(&self.0);
        self.0.set_on_change(Box::new(move || {
            if let Some(editor) = weak.upgrade() {
                f(&TextBox(editor));
            }
        }));
    }
}

impl Widget for TextBox {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        self.0.layout(text, origin, constraints)
    }

    fn paint(&self, canvas: &mut Canvas, _input: &Input) {
        self.0.paint(canvas, self.has_focus());
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let rect = self.rect();
        if rect.contains(press) && rect.contains(release) {
            let this = self.clone();
            out.push(Box::new(move || {
                this.focus();
                this.0.place_caret(release);
            }));
        }
    }

    fn cursor_at(&self, at: Point) -> Option<Cursor> {
        self.rect().contains(at).then_some(Cursor::Text)
    }

    fn key(&self, key: &Key) -> bool {
        self.0.key(key)
    }

    fn focusable(&self) -> bool {
        true
    }
}
