use std::ops::Range;
use std::rc::Rc;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessAction, AccessNode, AccessRole};
use crate::ui::syntax::Syntax;
use crate::ui::widget::{self, Action, Constraints, Cursor, DragFn, Input, Key, TextInput, Widget, WidgetBase};
use crate::ui::widgets::editor::Editor;

/// A multi-line text input. Long lines scroll sideways, or with
/// `word_wrap` break at the right edge; the mouse wheel scrolls
/// (Shift+wheel sideways).
///
/// ```ignore
/// let notes = TextArea::new().rows(6).width(300.0);
/// notes.on_change(|notes| println!("{} chars", notes.text().len()));
///
/// let code = TextArea::new()
///     .syntax(Syntax::rust())
///     .line_numbers(true)
///     .highlight_current_line(true)
///     .auto_close(true);
///
/// // A chat input: grows from 1 to 5 rows, Ctrl+Enter sends.
/// let message = TextArea::new().word_wrap(true).auto_grow(1, 5);
/// message.on_submit(|m| println!("send {}", m.text()));
/// ```
///
/// Keys (Ctrl is Command on macOS):
///
/// | Keys | Does |
/// |---|---|
/// | Arrows, Home, End, PageUp/Down | move; Shift selects as it moves |
/// | Ctrl+Left/Right | move by word |
/// | Ctrl+Home/End | to the start / end of the text |
/// | Home | to the line's first non-space, then its start |
/// | Ctrl+Backspace / Ctrl+Delete | delete a word |
/// | Ctrl+A, Ctrl+C, Ctrl+X, Ctrl+V | select all, copy, cut, paste |
/// | Ctrl+Z, Ctrl+Y / Ctrl+Shift+Z | undo, redo |
/// | Tab, Shift+Tab | indent (to the next tab stop, or every selected line), outdent |
/// | Enter | new line, indented like this one (`auto_indent`) |
/// | Alt+Up/Down | move the line (or selected lines) |
/// | Shift+Alt+Up/Down | duplicate the line (or selected lines) |
/// | Escape | drop the selection |
/// | Ctrl+Tab | leave the area (move focus on) |
/// | Ctrl+Enter | `on_submit`, if set |
///
/// With the mouse: click to place the caret, drag or Shift+click to select,
/// double-click for a word, triple-click for a line.
///
/// Copy and paste use `clipboard`, which is the system's unless you set another.
///
/// Cloning gives another handle to the same area, not a copy.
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

    /// Text can be selected and copied, but not changed by the user
    /// (default false). The program can still change it.
    pub fn read_only(self, on: bool) -> Self {
        self.set_read_only(on);
        self
    }

    pub fn set_read_only(&self, on: bool) {
        self.0.set_read_only(on);
    }

    pub fn is_read_only(&self) -> bool {
        self.0.is_read_only()
    }

    /// At most `max` characters: typing and pasting stop there.
    pub fn max_length(self, max: usize) -> Self {
        self.0.set_max_length(Some(max));
        self
    }

    /// Show line numbers left of the text (default false).
    pub fn line_numbers(self, on: bool) -> Self {
        self.0.set_line_numbers(on);
        self
    }

    /// Shade the caret's line while focused (default false).
    pub fn highlight_current_line(self, on: bool) -> Self {
        self.0.set_highlight_line(on);
        self
    }

    /// Start new lines with the current line's indent, one step more after
    /// an opening bracket (default true).
    pub fn auto_indent(self, on: bool) -> Self {
        self.0.set_auto_indent(on);
        self
    }

    /// Type closing brackets and quotes along with opening ones, and wrap a
    /// selection in them (default false).
    pub fn auto_close(self, on: bool) -> Self {
        self.0.set_auto_close(on);
        self
    }

    /// Spaces per indent step (default 4).
    pub fn tab_size(self, size: usize) -> Self {
        self.0.set_tab_size(size);
        self
    }

    /// Indent with tab characters instead of spaces (default false). Tabs
    /// line up at every `tab_size` spaces.
    pub fn use_tabs(self, on: bool) -> Self {
        self.0.set_use_tabs(on);
        self
    }

    /// Break long lines at the right edge, between words where possible,
    /// instead of scrolling sideways (default false). Up/Down move by rows
    /// on screen.
    pub fn word_wrap(self, on: bool) -> Self {
        self.set_word_wrap(on);
        self
    }

    pub fn set_word_wrap(&self, on: bool) {
        self.0.set_wrap(on);
    }

    /// Show spaces as dots and tabs as arrows (default false).
    pub fn show_whitespace(self, on: bool) -> Self {
        self.0.set_show_whitespace(on);
        self
    }

    /// Grow and shrink with the text, from `min` to `max` rows, instead of
    /// a fixed number of `rows`. Past `max` it scrolls.
    pub fn auto_grow(self, min: usize, max: usize) -> Self {
        self.0.set_auto_grow(Some((min, max)));
        self
    }

    /// A disabled area is faded, can't be focused and ignores the mouse
    /// (default enabled).
    pub fn enabled(self, on: bool) -> Self {
        self.set_enabled(on);
        self
    }

    pub fn set_enabled(&self, on: bool) {
        self.0.set_enabled(on);
    }

    pub fn is_enabled(&self) -> bool {
        self.0.is_enabled()
    }

    pub fn text(&self) -> String {
        self.0.text()
    }

    /// Replace the text, and forget the undo history. Does not call
    /// `on_change`.
    pub fn set_text(&self, text: impl Into<String>) {
        self.0.set_text(text.into());
    }

    /// Add `text` at the end, e.g. to a log. If the caret was at the end it
    /// stays there, so the newest text stays in view.
    pub fn append(&self, text: &str) {
        self.0.append(text);
    }

    /// Put the caret after the last character and scroll there, e.g. so
    /// a log shows its newest lines (and `append` keeps following).
    pub fn scroll_to_end(&self) {
        let end = self.0.text().len();
        self.0.set_selection(end..end);
    }

    /// Remove all text (undoable).
    pub fn clear(&self) {
        self.0.select_all();
        self.0.replace_selection("");
    }

    /// The selected part of the text, as byte offsets (empty at the caret
    /// when nothing is selected).
    pub fn selection(&self) -> Range<usize> {
        self.0.selection()
    }

    pub fn selected_text(&self) -> String {
        self.0.selected_text()
    }

    /// Select bytes `range` (moved onto character boundaries).
    pub fn set_selection(&self, range: Range<usize>) {
        self.0.set_selection(range);
    }

    pub fn select_all(&self) {
        self.0.select_all();
    }

    /// Replace the selection (or insert at the caret) as if typed:
    /// undoable, and calls `on_change`.
    pub fn replace_selection(&self, text: &str) {
        self.0.replace_selection(text);
    }

    /// Byte offset of the caret.
    pub fn caret(&self) -> usize {
        self.0.caret()
    }

    /// Line and column of the caret, both counted from 1 (the column in
    /// characters), e.g. for a status bar.
    pub fn caret_position(&self) -> (usize, usize) {
        self.0.caret_line_column()
    }

    pub fn line_count(&self) -> usize {
        self.0.line_count()
    }

    /// Put the caret at the start of `line` (from 1) and scroll to it.
    pub fn go_to_line(&self, line: usize) {
        self.0.go_to_line(line);
    }

    /// Select the next `needle` after the selection, wrapping around to the
    /// start. Returns false if the text has none.
    pub fn find_next(&self, needle: &str, match_case: bool) -> bool {
        self.0.find_next(needle, match_case)
    }

    /// Select the previous `needle`, wrapping around to the end.
    pub fn find_prev(&self, needle: &str, match_case: bool) -> bool {
        self.0.find_prev(needle, match_case)
    }

    /// Replace every `needle` with `with`, as one undo step. Returns how
    /// many were replaced.
    pub fn replace_all(&self, needle: &str, with: &str) -> usize {
        self.0.replace_all(needle, with)
    }

    pub fn undo(&self) -> bool {
        self.0.undo()
    }

    pub fn redo(&self) -> bool {
        self.0.redo()
    }

    pub fn can_undo(&self) -> bool {
        self.0.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.0.can_redo()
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

    /// What to do when Ctrl+Enter (Command+Enter on macOS) is pressed,
    /// e.g. to send a message. Plain Enter still starts a new line.
    pub fn on_submit(&self, mut f: impl FnMut(&TextArea) + 'static) {
        let weak = Rc::downgrade(&self.0);
        self.0.set_on_submit(Box::new(move || {
            if let Some(editor) = weak.upgrade() {
                f(&TextArea(editor));
            }
        }));
    }

    /// What to do when the caret moves or the selection changes, e.g. to
    /// show the caret's line and column.
    pub fn on_select(&self, mut f: impl FnMut(&TextArea) + 'static) {
        let weak = Rc::downgrade(&self.0);
        self.0.set_on_select(Box::new(move || {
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

    fn access_node(&self) -> Option<AccessNode> {
        Some(self.0.access_node(AccessRole::TextArea))
    }

    fn access_action(&self, _part: Option<u64>, action: &AccessAction) -> bool {
        if *action == AccessAction::Click {
            self.focus();
            return true;
        }
        self.0.access_action(action)
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        self.0.layout(text, origin, constraints)
    }

    fn paint(&self, canvas: &mut Canvas, _input: &Input) {
        self.0.paint(canvas, self.has_focus());
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let rect = self.rect();
        if self.is_enabled() && rect.contains(press) && rect.contains(release) {
            let this = self.clone();
            out.push(Box::new(move || {
                this.focus();
                this.0.click(release);
            }));
        }
    }

    fn drag_start(&self, at: Point) -> Option<DragFn> {
        if !self.is_enabled() {
            return None;
        }
        select_by_drag(self, &self.0, at)
    }

    fn cursor_at(&self, at: Point) -> Option<Cursor> {
        let cursor = if self.is_enabled() { Cursor::Text } else { Cursor::Arrow };
        self.rect().contains(at).then_some(cursor)
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        self.rect().contains(at) && self.0.scroll_wheel(delta)
    }

    fn key(&self, key: &Key) -> bool {
        self.0.key(key)
    }

    fn text_input(&self) -> Option<TextInput> {
        self.0.text_input()
    }

    /// All that is ever asked for is the caret.
    fn scroll_to_show(&self, _area: Rect) {
        self.0.show_caret();
    }

    fn focusable(&self) -> bool {
        self.is_enabled()
    }
}

/// Pressing in a text field and dragging selects from the press to the
/// pointer. A press that doesn't move stays a click (which places the
/// caret, and counts double and triple clicks).
pub(crate) fn select_by_drag(widget: &dyn Widget, editor: &Rc<Editor>, at: Point) -> Option<DragFn> {
    if !widget.rect().contains(at) || modifiers_shift() {
        return None; // Shift+press: the click extends the selection
    }
    if crate::ui::finger::swiping() {
        return None; // a swipe scrolls; holding still first selects
    }
    let moved = Rc::new(std::cell::Cell::new(false));
    {
        let moved = moved.clone();
        widget::on_drag_release(move |_| !moved.get());
    }
    let (editor, widget) = (editor.clone(), widget.clone_box());
    Some(Box::new(move |p: Point| {
        if !moved.get() {
            if (p.x - at.x).hypot(p.y - at.y) < 3.0 {
                return;
            }
            moved.set(true);
            widget.focus();
            editor.place_caret(at);
        }
        editor.extend_to(p);
    }))
}

fn modifiers_shift() -> bool {
    crate::ui::modifiers::current().shift
}
