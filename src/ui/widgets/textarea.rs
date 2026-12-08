use std::rc::Rc;

use crate::base::geometry::{Point, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::syntax::Syntax;
use crate::ui::widget::{Action, Constraints, Cursor, Input, Key, Widget, WidgetBase};
use crate::ui::widgets::editor::Editor;

/// A multi-line text input. Enter starts a new line, Tab inserts 4 spaces
/// (Ctrl+Tab moves focus on, as Tab does elsewhere).
/// Long lines scroll sideways (no word wrap yet).
///
/// ```ignore
/// let notes = TextArea::new().rows(6).width(300.0);
/// notes.on_change(|notes| println!("{} chars", notes.text().len()));
/// ```
///
/// Click it to type. Cloning gives another handle to the same area, not a copy.
#[derive(Clone)]
pub struct TextArea(Rc<Editor>);

impl Default for TextArea {
    fn default() -> Self {
        Self::new()
    }
}

impl TextArea {
    pub fn new() -> Self {
        TextArea(Rc::new(Editor::new(true, 5)))
    }

    /// Width in logical pixels (default 220).
    pub fn width(self, width: f32) -> Self {
        self.0.set_width(width);
        self
    }

    /// Height in lines of text (default 5).
    pub fn rows(self, rows: usize) -> Self {
        self.0.set_rows(rows);
        self
    }

    /// Grey hint shown while the area is empty and not focused.
    pub fn placeholder(self, text: impl Into<String>) -> Self {
        self.0.set_placeholder(text.into());
        self
    }

    /// Color the text as code in `syntax` (`Syntax::rust()`, ...).
    pub fn syntax(self, syntax: Syntax) -> Self {
        self.0.set_syntax(Some(syntax));
        self
    }

    /// Change the language of an area that may already be shown;
    /// `None` turns coloring off.
    pub fn set_syntax(&self, syntax: Option<Syntax>) {
        self.0.set_syntax(syntax);
    }

    pub fn text(&self) -> String {
        self.0.text()
    }

    /// Replace the text. Does not call `on_change`.
    pub fn set_text(&self, text: impl Into<String>) {
        self.0.set_text(text.into());
    }

    /// What to do after the user changes the text. The function gets this area.
    pub fn on_change(&self, mut f: impl FnMut(&TextArea) + 'static) {
        let weak = Rc::downgrade(&self.0);
        self.0.set_on_change(Box::new(move || {
            if let Some(editor) = weak.upgrade() {
                f(&TextArea(editor));
            }
        }));
    }
}

impl Widget for TextArea {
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
