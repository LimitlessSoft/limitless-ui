//! The editing engine shared by `TextBox` (one line) and `TextArea` (many).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::syntax::{Span, Syntax};
use crate::ui::modifiers;
use crate::ui::theme;
use crate::ui::widget::{Constraints, Key, WidgetBase};

const PAD_X: f32 = 10.0;
const PAD_Y: f32 = 8.0;
const CARET_WIDTH: f32 = 1.5;

/// Caret positions of one line, measured in `layout`.
struct LineLayout {
    /// (byte index into the whole text, x from the line start) for every
    /// position the caret can be in, including after the last character.
    stops: Vec<(usize, f32)>,
}

pub(crate) struct Editor {
    pub(crate) base: WidgetBase,
    multiline: bool,
    text: RefCell<String>,
    /// Byte index into `text`, always on a character boundary.
    caret: Cell<usize>,
    width: Cell<f32>,
    /// Extra room kept free right of the text (e.g. for `NumberBox` buttons).
    inset_right: Cell<f32>,
    rows: Cell<usize>,
    /// Space between the frame and the text.
    pad: Cell<(f32, f32)>,
    placeholder: RefCell<String>,
    on_change: RefCell<Option<Box<dyn FnMut()>>>,
    /// Language used to color the text; plain text when `None`.
    syntax: RefCell<Option<Rc<Syntax>>>,

    // Filled in by `layout`:
    lines: RefCell<Vec<LineLayout>>,
    line_height: Cell<f32>,
    /// Caret position relative to the text's top-left, unscrolled.
    caret_at: Cell<Point>,
    /// How far the text is scrolled so the caret stays visible.
    scroll: Cell<Point>,
    /// Colored ranges of the text, from `syntax`.
    spans: RefCell<Vec<Span>>,
}

impl Editor {
    pub(crate) fn new(multiline: bool, rows: usize) -> Self {
        Editor {
            base: WidgetBase::default(),
            multiline,
            text: RefCell::new(String::new()),
            caret: Cell::new(0),
            width: Cell::new(220.0),
            inset_right: Cell::new(0.0),
            rows: Cell::new(rows.max(1)),
            pad: Cell::new((PAD_X, PAD_Y)),
            placeholder: RefCell::new(String::new()),
            on_change: RefCell::new(None),
            syntax: RefCell::new(None),
            lines: RefCell::new(Vec::new()),
            line_height: Cell::new(0.0),
            caret_at: Cell::new(Point::ZERO),
            scroll: Cell::new(Point::ZERO),
            spans: RefCell::new(Vec::new()),
        }
    }

    // ---- settings ----

    pub(crate) fn set_width(&self, width: f32) {
        self.width.set(width);
    }

    pub(crate) fn set_inset_right(&self, inset: f32) {
        self.inset_right.set(inset.max(0.0));
    }

    /// Space between the frame and the text (default 10 by 8), e.g. to fit
    /// a table cell.
    pub(crate) fn set_padding(&self, x: f32, y: f32) {
        self.pad.set((x.max(0.0), y.max(0.0)));
    }

    pub(crate) fn set_rows(&self, rows: usize) {
        self.rows.set(rows.max(1));
    }

    pub(crate) fn set_placeholder(&self, text: String) {
        *self.placeholder.borrow_mut() = text;
    }

    pub(crate) fn set_syntax(&self, syntax: Option<Syntax>) {
        *self.syntax.borrow_mut() = syntax.map(Rc::new);
    }

    pub(crate) fn set_on_change(&self, f: Box<dyn FnMut()>) {
        *self.on_change.borrow_mut() = Some(f);
    }

    pub(crate) fn text(&self) -> String {
        self.text.borrow().clone()
    }

    /// Replace the text and show it from the top: caret at the start, scroll
    /// reset. Does not call `on_change`.
    pub(crate) fn set_text(&self, text: String) {
        let text = self.clean(&text);
        self.caret.set(0);
        self.scroll.set(Point::ZERO);
        *self.text.borrow_mut() = text;
    }

    /// Put the caret after the last character.
    pub(crate) fn caret_to_end(&self) {
        self.caret.set(self.text.borrow().len());
    }

    // ---- editing ----

    /// Returns whether the key was used. A multi-line editor keeps Tab
    /// (inserting spaces) unless Ctrl is held, so Ctrl+Tab leaves it.
    pub(crate) fn key(&self, key: &Key) -> bool {
        let changed = match key {
            Key::Text(s) => self.insert(&self.clean(s)),
            Key::Enter if self.multiline => self.insert("\n"),
            Key::Tab if self.multiline && !modifiers::current().ctrl => self.insert("    "),
            Key::Backspace => self.remove(self.prev_stop(), self.caret.get()),
            Key::Delete => self.remove(self.caret.get(), self.next_stop()),
            Key::Left => self.move_to(self.prev_stop()),
            Key::Right => self.move_to(self.next_stop()),
            Key::Home => self.move_to(self.line_start()),
            Key::End => self.move_to(self.line_end()),
            Key::Up => self.move_to(self.vertical(-1)),
            Key::Down => self.move_to(self.vertical(1)),
            _ => return false,
        };
        if changed {
            self.changed();
        }
        true
    }

    /// Drop characters this editor can't hold (newlines in a one-line box).
    fn clean(&self, s: &str) -> String {
        s.chars()
            .filter(|&c| c != '\r' && (self.multiline || c != '\n'))
            .collect()
    }

    /// Insert at the caret. Returns whether the text changed.
    fn insert(&self, s: &str) -> bool {
        if s.is_empty() {
            return false;
        }
        let at = self.caret.get();
        self.text.borrow_mut().insert_str(at, s);
        self.caret.set(at + s.len());
        true
    }

    /// Remove bytes `from..to` and put the caret at `from`. Returns whether the text changed.
    fn remove(&self, from: usize, to: usize) -> bool {
        if from >= to {
            return false;
        }
        self.text.borrow_mut().replace_range(from..to, "");
        self.caret.set(from);
        true
    }

    /// Move the caret. Never changes the text, so returns `false`.
    fn move_to(&self, at: usize) -> bool {
        self.caret.set(at);
        false
    }

    fn prev_stop(&self) -> usize {
        let text = self.text.borrow();
        let at = self.caret.get();
        text[..at].char_indices().next_back().map_or(0, |(i, _)| i)
    }

    fn next_stop(&self) -> usize {
        let text = self.text.borrow();
        let at = self.caret.get();
        text[at..].chars().next().map_or(at, |c| at + c.len_utf8())
    }

    fn line_start(&self) -> usize {
        let text = self.text.borrow();
        text[..self.caret.get()].rfind('\n').map_or(0, |i| i + 1)
    }

    fn line_end(&self) -> usize {
        let text = self.text.borrow();
        let at = self.caret.get();
        text[at..].find('\n').map_or(text.len(), |i| at + i)
    }

    /// Caret position one line up (`-1`) or down (`1`), keeping the column.
    fn vertical(&self, dir: isize) -> usize {
        let text = self.text.borrow();
        let at = self.caret.get();
        let starts: Vec<usize> = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(i, _)| i + 1))
            .collect();
        let line = starts.iter().rposition(|&s| s <= at).unwrap_or(0);
        let column = text[starts[line]..at].chars().count();
        let Some(target) = line.checked_add_signed(dir).filter(|&l| l < starts.len()) else {
            return at; // already on the first/last line
        };
        let start = starts[target];
        let end = text[start..].find('\n').map_or(text.len(), |i| start + i);
        text[start..end]
            .char_indices()
            .nth(column)
            .map_or(end, |(i, _)| start + i)
    }

    fn changed(&self) {
        // Take the handler out while it runs, so it may use this editor freely.
        let Some(mut f) = self.on_change.borrow_mut().take() else {
            return;
        };
        f();
        let mut slot = self.on_change.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }

    // ---- layout, paint, click ----

    fn inner(&self) -> Rect {
        let r = self.base.rect();
        let (pad_x, pad_y) = self.pad.get();
        Rect::new(
            Point::new(r.x + pad_x, r.y + pad_y),
            Size::new(
                (r.w - 2.0 * pad_x - self.inset_right.get()).max(0.0),
                (r.h - 2.0 * pad_y).max(0.0),
            ),
        )
    }

    pub(crate) fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let line_height = text.line_height(theme::current().font_size);
        self.line_height.set(line_height);
        let size = constraints.constrain(Size::new(
            self.width.get(),
            self.rows.get() as f32 * line_height + 2.0 * self.pad.get().1,
        ));
        self.base.set_rect(Rect::new(origin, size));

        // Measure every caret stop, and find where the caret is.
        let content = self.text.borrow();
        let caret = self.caret.get();
        let mut lines = Vec::new();
        let mut start = 0;
        for (row, line) in content.split('\n').enumerate() {
            let mut x = 0.0;
            let mut stops = Vec::with_capacity(line.len() + 1);
            for (i, ch) in line.char_indices() {
                stops.push((start + i, x));
                x += text
                    .measure(ch.encode_utf8(&mut [0; 4]), theme::current().font_size)
                    .w;
            }
            stops.push((start + line.len(), x));
            if let Some(&(_, cx)) = stops.iter().find(|(i, _)| *i == caret) {
                self.caret_at.set(Point::new(cx, row as f32 * line_height));
            }
            lines.push(LineLayout { stops });
            start += line.len() + 1;
        }
        *self.lines.borrow_mut() = lines;
        *self.spans.borrow_mut() = match &*self.syntax.borrow() {
            Some(syntax) => syntax.highlight(&content),
            None => Vec::new(),
        };

        // Scroll just enough to keep the caret visible.
        let view = self.inner();
        let c = self.caret_at.get();
        let mut s = self.scroll.get();
        s.x = s.x.min(c.x).max(c.x + CARET_WIDTH - view.w).max(0.0);
        s.y = s.y.min(c.y).max(c.y + line_height - view.h).max(0.0);
        self.scroll.set(s);

        size
    }

    pub(crate) fn paint(&self, canvas: &mut Canvas, focused: bool) {
        let rect = self.base.rect();
        let (edge, width) = if focused {
            (theme::current().accent, 1.5)
        } else {
            (theme::current().border, 1.0)
        };
        canvas.fill_rounded_rect(rect, theme::current().radius, edge);
        canvas.fill_rounded_rect(rect.inset(width), theme::current().radius - width, theme::current().surface);

        let view = self.inner();
        let line_height = self.line_height.get();
        let scroll = self.scroll.get();
        let content = self.text.borrow();

        canvas.with_clip(view, |canvas| {
            if content.is_empty() && !focused {
                let placeholder = self.placeholder.borrow();
                canvas.draw_text(
                    &placeholder,
                    view.origin(),
                    theme::current().font_size,
                    theme::current().text_dim,
                );
            }
            for (row, line) in content.split('\n').enumerate() {
                let y = view.y + row as f32 * line_height - scroll.y;
                if y + line_height < view.y || y > view.y + view.h {
                    continue; // scrolled out of view
                }
                self.paint_line(canvas, row, line, Point::new(view.x - scroll.x, y));
            }
            if focused {
                let c = self.caret_at.get();
                let caret = Rect::new(
                    Point::new(view.x + c.x - scroll.x, view.y + c.y - scroll.y),
                    Size::new(CARET_WIDTH, line_height),
                );
                canvas.fill_rect(caret, theme::current().text);
            }
        });
    }

    /// Draw one line at `at`, colored by `spans` where they cover it.
    fn paint_line(&self, canvas: &mut Canvas, row: usize, line: &str, at: Point) {
        let theme = theme::current();
        let spans = self.spans.borrow();
        let lines = self.lines.borrow();
        let Some(layout) = lines.get(row).filter(|_| !spans.is_empty()) else {
            canvas.draw_text(line, at, theme.font_size, theme.text);
            return;
        };
        // Byte offset of this line in the whole text, and x of a byte in it.
        let start = layout.stops.first().map_or(0, |s| s.0);
        let end = start + line.len();
        let x_of = |byte: usize| {
            layout
                .stops
                .binary_search_by_key(&byte, |s| s.0)
                .map_or(0.0, |i| layout.stops[i].1)
        };
        let draw = |canvas: &mut Canvas, from: usize, to: usize, color| {
            if from < to {
                let pos = Point::new(at.x + x_of(from), at.y);
                canvas.draw_text(&line[from - start..to - start], pos, theme.font_size, color);
            }
        };
        let mut pos = start;
        let first = spans.partition_point(|(r, _)| r.end <= start);
        for (range, kind) in &spans[first..] {
            if range.start >= end {
                break;
            }
            let (a, b) = (range.start.max(start), range.end.min(end));
            draw(canvas, pos, a, theme.text);
            draw(canvas, a, b, theme.syntax.color(*kind));
            pos = b;
        }
        draw(canvas, pos, end, theme.text);
    }

    /// Put the caret at the stop nearest to `p` (window coordinates).
    pub(crate) fn place_caret(&self, p: Point) {
        let view = self.inner();
        let scroll = self.scroll.get();
        let lines = self.lines.borrow();
        let line_height = self.line_height.get().max(1.0);
        let row = ((p.y - view.y + scroll.y) / line_height).max(0.0) as usize;
        let Some(line) = lines.get(row.min(lines.len().saturating_sub(1))) else {
            return;
        };
        let x = p.x - view.x + scroll.x;
        if let Some(&(i, _)) = line
            .stops
            .iter()
            .min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs()))
        {
            self.caret.set(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use crate::prelude::*;

    fn type_keys(widget: &dyn Widget, keys: &[Key]) {
        for key in keys {
            widget.key(key);
        }
    }

    fn text(s: &str) -> Key {
        Key::Text(s.into())
    }

    #[test]
    fn typing_backspace_and_arrows() {
        let tb = TextBox::new();
        type_keys(&tb, &[text("helo"), Key::Left, text("l")]);
        assert_eq!(tb.text(), "hello");

        type_keys(&tb, &[Key::End, Key::Backspace, Key::Home, Key::Delete]);
        assert_eq!(tb.text(), "ell");
    }

    #[test]
    fn multibyte_characters_are_one_step() {
        let tb = TextBox::new();
        type_keys(&tb, &[text("ač😀"), Key::Left, Key::Backspace]);
        assert_eq!(tb.text(), "a😀");
        type_keys(&tb, &[Key::Delete]);
        assert_eq!(tb.text(), "a");
    }

    #[test]
    fn textbox_stays_on_one_line() {
        let tb = TextBox::new();
        type_keys(&tb, &[text("a"), Key::Enter, text("b\nc")]);
        assert_eq!(tb.text(), "abc");
        tb.set_text("x\ny");
        assert_eq!(tb.text(), "xy");
    }

    #[test]
    fn textarea_lines_and_vertical_moves() {
        let ta = TextArea::new();
        type_keys(&ta, &[text("abc"), Key::Enter, text("d")]);
        assert_eq!(ta.text(), "abc\nd");

        // Up keeps the column (1), Down clamps to the shorter line's end.
        type_keys(&ta, &[Key::Up, text("X")]);
        assert_eq!(ta.text(), "aXbc\nd");
        type_keys(&ta, &[Key::End, Key::Down, text("Y")]);
        assert_eq!(ta.text(), "aXbc\ndY");
    }

    #[test]
    fn on_change_fires_for_edits_only() {
        let tb = TextBox::new();
        let calls = Rc::new(Cell::new(0));
        let seen = calls.clone();
        tb.on_change(move |_| seen.set(seen.get() + 1));

        type_keys(
            &tb,
            &[
                text("a"),
                Key::Left,
                Key::Right,
                Key::Backspace,
                Key::Backspace,
            ],
        );
        // "a" and the first Backspace change the text; moves and the
        // Backspace on empty text do not.
        assert_eq!(calls.get(), 2);
    }
}
