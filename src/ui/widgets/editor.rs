//! The editing engine shared by `TextBox` (one line) and `TextArea` (many).
//!
//! Besides typing it does selection (keyboard, mouse drag, double/triple
//! click), the clipboard, undo/redo, word moves, and, for code, auto-indent,
//! bracket closing, block indent and moving lines. See `TextArea` for the
//! keys.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::clipboard;
use crate::ui::modifiers;
use crate::ui::syntax::{Span, Syntax};
use crate::ui::theme;
use crate::ui::widget::{Constraints, Key, WidgetBase};

const PAD_X: f32 = 10.0;
const PAD_Y: f32 = 8.0;
const CARET_WIDTH: f32 = 1.5;
/// Space left and right of the line numbers.
const GUTTER_PAD: f32 = 8.0;
/// Clicks closer together than this (in time and space) count as a
/// double or triple click.
const MULTI_CLICK_TIME: Duration = Duration::from_millis(450);
const MULTI_CLICK_SLOP: f32 = 4.0;
/// Most undo steps kept.
const MAX_UNDO: usize = 500;
/// How strongly the selection and the current line show.
const SELECTION_ALPHA: u8 = 0x70;
const SELECTION_ALPHA_UNFOCUSED: u8 = 0x38;
const CURRENT_LINE_ALPHA: u8 = 0x50;

/// Caret positions of one line, measured in `layout`.
struct LineLayout {
    /// (byte index into the whole text, x from the line start) for every
    /// position the caret can be in, including after the last character.
    stops: Vec<(usize, f32)>,
}

impl LineLayout {
    fn start(&self) -> usize {
        self.stops.first().map_or(0, |s| s.0)
    }

    fn end(&self) -> usize {
        self.stops.last().map_or(0, |s| s.0)
    }

    /// x of byte `at` (clamped into the line).
    fn x_of(&self, at: usize) -> f32 {
        match self.stops.binary_search_by_key(&at, |s| s.0) {
            Ok(i) => self.stops[i].1,
            Err(i) => self.stops.get(i.min(self.stops.len().saturating_sub(1))).map_or(0.0, |s| s.1),
        }
    }
}

/// The text before an edit, to go back to.
#[derive(Clone)]
struct Snapshot {
    text: String,
    caret: usize,
    anchor: usize,
}

#[derive(Default)]
struct History {
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// The last edit was typing; more typing joins its undo step.
    typing: bool,
}

/// What kind of edit, for grouping undo steps.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EditKind {
    /// One typed character: runs of them undo together.
    Typing,
    Other,
}

/// Brackets and quotes closed automatically with `auto_close`.
const PAIRS: [(char, char); 5] = [('(', ')'), ('[', ']'), ('{', '}'), ('"', '"'), ('\'', '\'')];

pub(crate) struct Editor {
    pub(crate) base: WidgetBase,
    multiline: bool,
    text: RefCell<String>,
    /// Byte index into `text`, always on a character boundary.
    caret: Cell<usize>,
    /// The other end of the selection; equal to `caret` when none.
    anchor: Cell<usize>,
    width: Cell<f32>,
    /// Extra room kept free right of the text (e.g. for `NumberBox` buttons).
    inset_right: Cell<f32>,
    rows: Cell<usize>,
    /// Space between the frame and the text.
    pad: Cell<(f32, f32)>,
    placeholder: RefCell<String>,
    on_change: RefCell<Option<Box<dyn FnMut()>>>,
    on_select: RefCell<Option<Box<dyn FnMut()>>>,
    /// Language used to color the text; plain text when `None`.
    syntax: RefCell<Option<Rc<Syntax>>>,

    // Options.
    read_only: Cell<bool>,
    /// Most characters the text may hold.
    max_length: Cell<Option<usize>>,
    line_numbers: Cell<bool>,
    highlight_line: Cell<bool>,
    auto_indent: Cell<bool>,
    auto_close: Cell<bool>,
    tab_size: Cell<usize>,

    history: RefCell<History>,
    /// When and where the last click was, and how many in a row.
    last_click: Cell<Option<(Instant, Point, u8)>>,

    // Filled in by `layout`:
    lines: RefCell<Vec<LineLayout>>,
    line_height: Cell<f32>,
    /// Width of the line number column (0 without line numbers).
    gutter: Cell<f32>,
    /// Caret position relative to the text's top-left, unscrolled.
    caret_at: Cell<Point>,
    /// How far the text is scrolled: by the wheel, or to keep the caret
    /// visible.
    scroll: Cell<Point>,
    /// Bring the caret into view on the next layout (it moved, or the text
    /// changed). Off after that, so the wheel can scroll away from it.
    follow_caret: Cell<bool>,
    /// The text's full size, from the last layout.
    content: Cell<Size>,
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
            anchor: Cell::new(0),
            width: Cell::new(220.0),
            inset_right: Cell::new(0.0),
            rows: Cell::new(rows.max(1)),
            pad: Cell::new((PAD_X, PAD_Y)),
            placeholder: RefCell::new(String::new()),
            on_change: RefCell::new(None),
            on_select: RefCell::new(None),
            syntax: RefCell::new(None),
            read_only: Cell::new(false),
            max_length: Cell::new(None),
            line_numbers: Cell::new(false),
            highlight_line: Cell::new(false),
            auto_indent: Cell::new(multiline),
            auto_close: Cell::new(false),
            tab_size: Cell::new(4),
            history: RefCell::new(History::default()),
            last_click: Cell::new(None),
            lines: RefCell::new(Vec::new()),
            line_height: Cell::new(0.0),
            gutter: Cell::new(0.0),
            caret_at: Cell::new(Point::ZERO),
            scroll: Cell::new(Point::ZERO),
            follow_caret: Cell::new(true),
            content: Cell::new(Size::default()),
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

    pub(crate) fn set_on_select(&self, f: Box<dyn FnMut()>) {
        *self.on_select.borrow_mut() = Some(f);
    }

    pub(crate) fn set_read_only(&self, on: bool) {
        self.read_only.set(on);
    }

    pub(crate) fn is_read_only(&self) -> bool {
        self.read_only.get()
    }

    pub(crate) fn set_max_length(&self, max: Option<usize>) {
        self.max_length.set(max);
    }

    pub(crate) fn set_line_numbers(&self, on: bool) {
        self.line_numbers.set(on);
    }

    pub(crate) fn set_highlight_line(&self, on: bool) {
        self.highlight_line.set(on);
    }

    pub(crate) fn set_auto_indent(&self, on: bool) {
        self.auto_indent.set(on);
    }

    pub(crate) fn set_auto_close(&self, on: bool) {
        self.auto_close.set(on);
    }

    pub(crate) fn set_tab_size(&self, size: usize) {
        self.tab_size.set(size.clamp(1, 16));
    }

    // ---- reading and setting the text ----

    pub(crate) fn text(&self) -> String {
        self.text.borrow().clone()
    }

    /// Replace the text and show it from the top: caret at the start, scroll
    /// reset, undo history cleared. Does not call `on_change`.
    pub(crate) fn set_text(&self, text: String) {
        let text = self.clean(&text);
        self.caret.set(0);
        self.anchor.set(0);
        self.scroll.set(Point::ZERO);
        self.follow_caret.set(true);
        *self.history.borrow_mut() = History::default();
        *self.text.borrow_mut() = text;
    }

    /// Put the caret after the last character.
    pub(crate) fn caret_to_end(&self) {
        let end = self.text.borrow().len();
        self.set_caret_and_anchor(end, end);
    }

    /// Byte position of the caret.
    pub(crate) fn caret(&self) -> usize {
        self.caret.get()
    }

    /// The selected bytes, in order (empty at the caret when none).
    pub(crate) fn selection(&self) -> Range<usize> {
        let (a, b) = (self.anchor.get(), self.caret.get());
        a.min(b)..a.max(b)
    }

    pub(crate) fn selected_text(&self) -> String {
        self.text.borrow()[self.selection()].to_string()
    }

    /// Select `range` (clamped to the text and to character boundaries);
    /// the caret goes to its end.
    pub(crate) fn set_selection(&self, range: Range<usize>) {
        let (a, b) = (self.boundary(range.start), self.boundary(range.end));
        self.history.borrow_mut().typing = false;
        self.set_caret_and_anchor(b, a);
        self.follow_caret.set(true);
    }

    pub(crate) fn select_all(&self) {
        let end = self.text.borrow().len();
        self.set_selection(0..end);
    }

    /// Line and column of the caret, both from 1; the column counts
    /// characters.
    pub(crate) fn caret_line_column(&self) -> (usize, usize) {
        let text = self.text.borrow();
        let at = self.caret.get();
        let line = text[..at].matches('\n').count();
        let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
        (line + 1, text[start..at].chars().count() + 1)
    }

    pub(crate) fn line_count(&self) -> usize {
        self.text.borrow().matches('\n').count() + 1
    }

    /// Put the caret at the start of `line` (from 1, clamped) and show it.
    pub(crate) fn go_to_line(&self, line: usize) {
        let at = {
            let text = self.text.borrow();
            let starts = line_starts(&text);
            starts[line.clamp(1, starts.len()) - 1]
        };
        self.set_selection(at..at);
    }

    /// Replace the selection with `s` as if typed (undoable, calls
    /// `on_change`). Ignores read-only, since the program asks for it.
    pub(crate) fn replace_selection(&self, s: &str) {
        let r = self.selection();
        let s = self.clean(s);
        if self.replace_unchecked(r.start, r.end, &s, EditKind::Other) {
            self.changed();
        }
    }

    /// Add `s` at the end (undoable, calls `on_change`). The caret stays
    /// where it was, unless it was at the end: then it follows, so a log
    /// keeps showing its latest lines.
    pub(crate) fn append(&self, s: &str) {
        let s = self.clean(s);
        let end = self.text.borrow().len();
        let (caret, anchor) = (self.caret.get(), self.anchor.get());
        if !self.replace_unchecked(end, end, &s, EditKind::Other) {
            return;
        }
        if caret != end || anchor != end {
            self.set_caret_and_anchor(caret, anchor);
            self.follow_caret.set(false);
        }
        self.changed();
    }

    /// Select the next `needle` after the selection, wrapping around to the
    /// start. Returns false if there is none.
    pub(crate) fn find_next(&self, needle: &str, match_case: bool) -> bool {
        self.find(needle, match_case, true)
    }

    /// Select the previous `needle` before the selection, wrapping around
    /// to the end.
    pub(crate) fn find_prev(&self, needle: &str, match_case: bool) -> bool {
        self.find(needle, match_case, false)
    }

    fn find(&self, needle: &str, match_case: bool, forward: bool) -> bool {
        if needle.is_empty() {
            return false;
        }
        let found = {
            let text = self.text.borrow();
            let (hay, needle) = if match_case {
                (text.clone(), needle.to_string())
            } else {
                (text.to_lowercase(), needle.to_lowercase())
            };
            // Lowercasing can change byte lengths (rarely); then give up on
            // positions rather than select the wrong bytes.
            if hay.len() != text.len() {
                return false;
            }
            let sel = self.selection();
            let starts: Vec<usize> = hay.match_indices(&needle).map(|(i, _)| i).collect();
            if forward {
                starts.iter().find(|&&i| i >= sel.end)
                    .or(starts.first())
                    .copied()
            } else {
                starts.iter().rev().find(|&&i| i + needle.len() <= sel.start)
                    .or(starts.last())
                    .copied()
            }
            .map(|i| i..i + needle.len())
        };
        match found {
            Some(range) => {
                self.set_selection(range);
                self.notify_select();
                true
            }
            None => false,
        }
    }

    /// Replace every `needle` with `with`, as one undo step. Returns how
    /// many were replaced.
    pub(crate) fn replace_all(&self, needle: &str, with: &str) -> usize {
        if needle.is_empty() {
            return 0;
        }
        let (count, new) = {
            let text = self.text.borrow();
            (text.matches(needle).count(), text.replace(needle, &self.clean(with)))
        };
        if count == 0 {
            return 0;
        }
        let end = self.text.borrow().len();
        self.replace_unchecked(0, end, &new, EditKind::Other);
        let at = self.caret.get().min(new.len());
        self.set_caret_and_anchor(at, at);
        self.changed();
        count
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.history.borrow().undo.is_empty()
    }

    pub(crate) fn can_redo(&self) -> bool {
        !self.history.borrow().redo.is_empty()
    }

    /// Go back one edit. Returns false if there was nothing to undo.
    pub(crate) fn undo(&self) -> bool {
        self.step_history(true)
    }

    /// Redo an undone edit. Returns false if there was nothing to redo.
    pub(crate) fn redo(&self) -> bool {
        self.step_history(false)
    }

    fn step_history(&self, back: bool) -> bool {
        let snapshot = {
            let mut h = self.history.borrow_mut();
            h.typing = false;
            let from = if back { h.undo.pop() } else { h.redo.pop() };
            let Some(snapshot) = from else {
                return false;
            };
            let now = self.snapshot();
            if back { h.redo.push(now) } else { h.undo.push(now) }
            snapshot
        };
        *self.text.borrow_mut() = snapshot.text;
        self.set_caret_and_anchor(snapshot.caret, snapshot.anchor);
        self.follow_caret.set(true);
        self.changed();
        self.notify_select();
        true
    }

    // ---- keys ----

    /// Returns whether the key was used. A multi-line editor keeps Tab
    /// (indenting) unless Ctrl is held, so Ctrl+Tab leaves it.
    pub(crate) fn key(&self, key: &Key) -> bool {
        self.follow_caret.set(true);
        if !matches!(key, Key::Text(_) | Key::Backspace) {
            self.history.borrow_mut().typing = false;
        }
        let before = (self.caret.get(), self.anchor.get());
        let m = modifiers::current();
        let (shift, word, alt) = (m.shift, m.command(), m.alt);
        let multi = self.multiline;
        let changed = match key {
            Key::Text(s) => self.type_text(&self.clean(s)),
            Key::Enter if multi => self.newline(),
            Key::Tab if multi && !m.ctrl => self.tab(shift),
            Key::Backspace => self.backspace(word),
            Key::Delete => self.delete_forward(word),
            Key::Left => {
                let r = self.selection();
                let to = if !shift && !r.is_empty() {
                    r.start
                } else if word {
                    self.prev_word()
                } else {
                    self.prev_stop()
                };
                self.move_to(to, shift)
            }
            Key::Right => {
                let r = self.selection();
                let to = if !shift && !r.is_empty() {
                    r.end
                } else if word {
                    self.next_word()
                } else {
                    self.next_stop()
                };
                self.move_to(to, shift)
            }
            Key::Home if word => self.move_to(0, shift),
            Key::End if word => {
                let end = self.text.borrow().len();
                self.move_to(end, shift)
            }
            Key::Home => self.move_to(self.smart_home(), shift),
            Key::End => self.move_to(self.line_end(), shift),
            Key::Up | Key::Down if multi && alt => {
                let down = *key == Key::Down;
                if shift { self.duplicate_lines(down) } else { self.move_lines(down) }
            }
            Key::Up => self.move_to(self.vertical(-1), shift),
            Key::Down => self.move_to(self.vertical(1), shift),
            Key::PageUp => self.move_to(self.vertical(-(self.page_rows() as isize)), shift),
            Key::PageDown => self.move_to(self.vertical(self.page_rows() as isize), shift),
            Key::SelectAll => {
                self.select_all();
                false
            }
            Key::Copy => {
                if !self.selection().is_empty() {
                    clipboard::set(self.selected_text());
                }
                false
            }
            Key::Cut => {
                let r = self.selection();
                if r.is_empty() || self.read_only.get() {
                    false
                } else {
                    clipboard::set(self.selected_text());
                    self.replace(r.start, r.end, "", EditKind::Other)
                }
            }
            Key::Paste => match clipboard::get() {
                Some(s) => {
                    let r = self.selection();
                    self.replace(r.start, r.end, &self.clean(&s), EditKind::Other)
                }
                None => false,
            },
            Key::Undo => {
                self.undo();
                false // `undo` already reported the change
            }
            Key::Redo => {
                self.redo();
                false
            }
            // Escape first drops the selection; with none, it is not ours.
            Key::Escape if !self.selection().is_empty() => {
                let at = self.caret.get();
                self.set_caret_and_anchor(at, at);
                false
            }
            _ => return false,
        };
        if changed {
            self.changed();
        }
        if before != (self.caret.get(), self.anchor.get()) {
            self.notify_select();
        }
        true
    }

    /// Typed text: replaces the selection. With `auto_close`, an opening
    /// bracket or quote also types its closing one (around the selection,
    /// if any), and typing a closing one that is already next is skipped.
    fn type_text(&self, s: &str) -> bool {
        if s.is_empty() || self.read_only.get() {
            return false;
        }
        let r = self.selection();
        let mut chars = s.chars();
        let single = match (chars.next(), chars.next()) {
            (Some(c), None) => Some(c),
            _ => None,
        };
        if let (Some(c), true) = (single, self.auto_close.get()) {
            let next = self.text.borrow()[r.end..].chars().next();
            // Over a closing character the user types anyway.
            if r.is_empty() && next == Some(c) && PAIRS.iter().any(|&(_, close)| close == c) {
                self.history.borrow_mut().typing = false;
                let at = r.end + c.len_utf8();
                self.set_caret_and_anchor(at, at);
                return false;
            }
            if let Some(&(open, close)) = PAIRS.iter().find(|&&(open, _)| open == c) {
                let quote = open == close;
                // Don't double a quote typed right after a word character.
                let prev = self.text.borrow()[..r.start].chars().next_back();
                let after_word = prev.is_some_and(|p| p.is_alphanumeric() || p == '_');
                let before_word = next.is_some_and(|n| n.is_alphanumeric() || n == '_');
                if !r.is_empty() {
                    let inner = self.selected_text();
                    let wrapped = format!("{open}{inner}{close}");
                    self.replace(r.start, r.end, &wrapped, EditKind::Other);
                    let start = r.start + open.len_utf8();
                    self.set_caret_and_anchor(start + inner.len(), start);
                    return true;
                }
                if !(quote && after_word) && !before_word {
                    let pair = format!("{open}{close}");
                    self.replace(r.start, r.end, &pair, EditKind::Other);
                    let at = r.start + open.len_utf8();
                    self.set_caret_and_anchor(at, at);
                    return true;
                }
            }
        }
        let kind = if single.is_some_and(|c| !c.is_whitespace()) && r.is_empty() {
            EditKind::Typing
        } else {
            EditKind::Other
        };
        self.replace(r.start, r.end, s, kind)
    }

    /// Enter: a new line, indented like the current one (with
    /// `auto_indent`), one step more after an opening bracket. Between a
    /// bracket pair the closing one gets a line of its own.
    fn newline(&self) -> bool {
        let r = self.selection();
        if !self.auto_indent.get() {
            return self.replace(r.start, r.end, "\n", EditKind::Other);
        }
        let (indent, opens, closes) = {
            let text = self.text.borrow();
            let start = text[..r.start].rfind('\n').map_or(0, |i| i + 1);
            let indent: String = text[start..r.start]
                .chars()
                .take_while(|c| *c == ' ' || *c == '\t')
                .collect();
            let prev = text[..r.start].trim_end_matches([' ', '\t']).chars().next_back();
            let next = text[r.end..].chars().next();
            let opens = matches!(prev, Some('{' | '(' | '['));
            let closes = opens
                && PAIRS.iter().any(|&(o, c)| Some(o) == prev && Some(c) == next);
            (indent, opens, closes)
        };
        let step = " ".repeat(self.tab_size.get());
        if closes {
            let inner = format!("\n{indent}{step}");
            let s = format!("{inner}\n{indent}");
            if !self.replace(r.start, r.end, &s, EditKind::Other) {
                return false;
            }
            let at = r.start + inner.len();
            self.set_caret_and_anchor(at, at);
            return true;
        }
        let extra = if opens { step.as_str() } else { "" };
        self.replace(r.start, r.end, &format!("\n{indent}{extra}"), EditKind::Other)
    }

    /// Tab: indent (to the next tab stop, or every selected line), or with
    /// Shift outdent the caret's or selected lines.
    fn tab(&self, outdent: bool) -> bool {
        let r = self.selection();
        let many_lines = self.text.borrow()[r.clone()].contains('\n');
        if outdent || many_lines {
            return self.indent_lines(!outdent);
        }
        let column = {
            let text = self.text.borrow();
            let start = text[..r.start].rfind('\n').map_or(0, |i| i + 1);
            text[start..r.start].chars().count()
        };
        let size = self.tab_size.get();
        let spaces = " ".repeat(size - column % size);
        self.replace(r.start, r.end, &spaces, EditKind::Other)
    }

    /// Add one indent step to the start of every line the selection
    /// touches, or take up to one away. The selection keeps covering the
    /// same text.
    fn indent_lines(&self, indent: bool) -> bool {
        if self.read_only.get() {
            return false;
        }
        let (block, new, caret, anchor) = {
            let text = self.text.borrow();
            let block = self.touched_lines(&text, self.selection());
            let step = self.tab_size.get();
            let mut new = String::new();
            // (line start, line length, how far the text after its indent
            // moved), to move the caret and anchor along.
            let mut shifts: Vec<(usize, usize, isize)> = Vec::new();
            let mut start = block.start;
            for (i, line) in text[block.clone()].split('\n').enumerate() {
                if i > 0 {
                    new.push('\n');
                }
                let shift = if indent {
                    // Empty lines stay empty.
                    if line.is_empty() { 0 } else { step as isize }
                } else if line.starts_with('\t') {
                    -1
                } else {
                    -(line.chars().take(step).take_while(|c| *c == ' ').count() as isize)
                };
                if shift > 0 {
                    new.push_str(&" ".repeat(step));
                    new.push_str(line);
                } else {
                    new.push_str(&line[(-shift) as usize..]);
                }
                shifts.push((start, line.len(), shift));
                start += line.len() + 1;
            }
            let moved = |at: usize| -> usize {
                let mut delta = 0isize;
                for &(start, len, shift) in &shifts {
                    if at > start + len {
                        delta += shift; // a line before `at`'s
                    } else if at >= start {
                        let into = (at - start) as isize;
                        // At the very start of a line, stay there; inside
                        // removed indent, land where the text now starts.
                        delta += if shift > 0 {
                            if into > 0 { shift } else { 0 }
                        } else {
                            -(into.min(-shift))
                        };
                        break;
                    }
                }
                (at as isize + delta).max(0) as usize
            };
            (block, new, moved(self.caret.get()), moved(self.anchor.get()))
        };
        if !self.replace_unchecked(block.start, block.end, &new, EditKind::Other) {
            return false;
        }
        self.set_caret_and_anchor(caret, anchor);
        true
    }

    /// Bytes of the whole lines the range `r` touches. A selection ending
    /// right at a line start does not take that line.
    fn touched_lines(&self, text: &str, r: Range<usize>) -> Range<usize> {
        let start = text[..r.start].rfind('\n').map_or(0, |i| i + 1);
        let last = if r.end > r.start && text[..r.end].ends_with('\n') { r.end - 1 } else { r.end };
        let end = text[last..].find('\n').map_or(text.len(), |i| last + i);
        start..end.max(start)
    }

    /// Alt+Up/Down: swap the caret's (or selection's) lines with the line
    /// above or below.
    fn move_lines(&self, down: bool) -> bool {
        if self.read_only.get() {
            return false;
        }
        let (from, to, new, shift) = {
            let text = self.text.borrow();
            let block = self.touched_lines(&text, self.selection());
            if down {
                if block.end >= text.len() {
                    return false; // last line already
                }
                let next_end = text[block.end + 1..].find('\n').map_or(text.len(), |i| block.end + 1 + i);
                let next = &text[block.end + 1..next_end];
                let new = format!("{next}\n{}", &text[block.clone()]);
                (block.start, next_end, new, (next.len() + 1) as isize)
            } else {
                if block.start == 0 {
                    return false; // first line already
                }
                let prev_start = text[..block.start - 1].rfind('\n').map_or(0, |i| i + 1);
                let prev = &text[prev_start..block.start - 1];
                let new = format!("{}\n{prev}", &text[block.clone()]);
                (prev_start, block.end, new, -((prev.len() + 1) as isize))
            }
        };
        let (caret, anchor) = (self.caret.get(), self.anchor.get());
        self.replace_unchecked(from, to, &new, EditKind::Other);
        let moved = |at: usize| (at as isize + shift) as usize;
        self.set_caret_and_anchor(moved(caret), moved(anchor));
        true
    }

    /// Shift+Alt+Up/Down: copy the caret's (or selection's) lines below
    /// themselves. Going down, the caret moves along to the copy.
    fn duplicate_lines(&self, down: bool) -> bool {
        if self.read_only.get() {
            return false;
        }
        let (at, copy) = {
            let text = self.text.borrow();
            let block = self.touched_lines(&text, self.selection());
            (block.end, format!("\n{}", &text[block]))
        };
        let (caret, anchor) = (self.caret.get(), self.anchor.get());
        if !self.replace_unchecked(at, at, &copy, EditKind::Other) {
            return false;
        }
        let shift = if down { copy.len() } else { 0 };
        self.set_caret_and_anchor(caret + shift, anchor + shift);
        true
    }

    /// Backspace: the selection, else the character before the caret (the
    /// word, with Ctrl). With `auto_close`, inside an empty bracket pair it
    /// takes both. In leading spaces it goes back to the previous tab stop.
    fn backspace(&self, word: bool) -> bool {
        let r = self.selection();
        if !r.is_empty() {
            return self.replace(r.start, r.end, "", EditKind::Other);
        }
        let at = r.start;
        if word {
            return self.replace(self.prev_word(), at, "", EditKind::Other);
        }
        let (from, to) = {
            let text = self.text.borrow();
            let prev = text[..at].chars().next_back();
            let next = text[at..].chars().next();
            let line_start = text[..at].rfind('\n').map_or(0, |i| i + 1);
            let lead = &text[line_start..at];
            let size = self.tab_size.get();
            if self.auto_close.get()
                && PAIRS.iter().any(|&(o, c)| Some(o) == prev && Some(c) == next)
            {
                (at - 1, at + 1)
            } else if self.multiline && !lead.is_empty() && lead.chars().all(|c| c == ' ') {
                let back = match lead.len() % size {
                    0 => size,
                    n => n,
                };
                (at - back.min(lead.len()), at)
            } else {
                (self.prev_stop(), at)
            }
        };
        self.replace(from, to, "", EditKind::Other)
    }

    fn delete_forward(&self, word: bool) -> bool {
        let r = self.selection();
        if !r.is_empty() {
            return self.replace(r.start, r.end, "", EditKind::Other);
        }
        let to = if word { self.next_word() } else { self.next_stop() };
        self.replace(r.start, to, "", EditKind::Other)
    }

    // ---- editing primitives ----

    /// Replace bytes `from..to` with `s`, unless read-only. The caret ends
    /// after `s`, with nothing selected. Records undo. Returns whether the
    /// text changed.
    fn replace(&self, from: usize, to: usize, s: &str, kind: EditKind) -> bool {
        if self.read_only.get() {
            return false;
        }
        self.replace_unchecked(from, to, s, kind)
    }

    fn replace_unchecked(&self, from: usize, to: usize, s: &str, kind: EditKind) -> bool {
        // Keep within `max_length`, cutting what is inserted.
        let s = match self.max_length.get() {
            Some(max) => {
                let text = self.text.borrow();
                let kept = text.chars().count() - text[from..to].chars().count();
                let room = max.saturating_sub(kept);
                match s.char_indices().nth(room) {
                    Some((cut, _)) => &s[..cut],
                    None => s,
                }
            }
            None => s,
        };
        if from == to && s.is_empty() {
            return false;
        }
        if self.text.borrow()[from..to] == *s {
            return false;
        }
        {
            let snapshot = self.snapshot();
            let mut h = self.history.borrow_mut();
            if !(kind == EditKind::Typing && h.typing) {
                h.undo.push(snapshot);
                if h.undo.len() > MAX_UNDO {
                    h.undo.remove(0);
                }
            }
            h.redo.clear();
            h.typing = kind == EditKind::Typing;
        }
        self.text.borrow_mut().replace_range(from..to, s);
        let at = from + s.len();
        self.set_caret_and_anchor(at, at);
        true
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            text: self.text.borrow().clone(),
            caret: self.caret.get(),
            anchor: self.anchor.get(),
        }
    }

    /// Move the caret; with `extend` the selection grows or shrinks to it,
    /// else it collapses there. Never changes the text, so returns `false`.
    fn move_to(&self, at: usize, extend: bool) -> bool {
        self.caret.set(at);
        if !extend {
            self.anchor.set(at);
        }
        false
    }

    fn set_caret_and_anchor(&self, caret: usize, anchor: usize) {
        let len = self.text.borrow().len();
        self.caret.set(self.boundary(caret.min(len)));
        self.anchor.set(self.boundary(anchor.min(len)));
    }

    /// `at`, moved back onto a character boundary and into the text.
    fn boundary(&self, at: usize) -> usize {
        let text = self.text.borrow();
        let mut at = at.min(text.len());
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        at
    }

    /// Drop characters this editor can't hold (newlines in a one-line box).
    fn clean(&self, s: &str) -> String {
        s.chars()
            .filter(|&c| c != '\r' && (self.multiline || c != '\n'))
            .collect()
    }

    // ---- caret positions ----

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

    /// Start of the word before the caret (skipping spaces first).
    fn prev_word(&self) -> usize {
        let text = self.text.borrow();
        let at = self.caret.get();
        let mut chars = text[..at].char_indices().rev().peekable();
        while chars.next_if(|(_, c)| c.is_whitespace() && *c != '\n').is_some() {}
        let Some(&(i, first)) = chars.peek() else {
            return 0;
        };
        if first == '\n' {
            return i;
        }
        let class = char_class(first);
        let mut start = i;
        while let Some((i, _)) = chars.next_if(|(_, c)| char_class(*c) == class && *c != '\n') {
            start = i;
        }
        start
    }

    /// End of the word after the caret (and the spaces after it).
    fn next_word(&self) -> usize {
        let text = self.text.borrow();
        let at = self.caret.get();
        let mut chars = text[at..].char_indices().map(|(i, c)| (at + i, c)).peekable();
        let Some(&(i, first)) = chars.peek() else {
            return text.len();
        };
        if first == '\n' {
            return i + 1;
        }
        let class = char_class(first);
        while chars.next_if(|(_, c)| char_class(*c) == class && *c != '\n').is_some() {}
        while chars.next_if(|(_, c)| c.is_whitespace() && *c != '\n').is_some() {}
        chars.peek().map_or(text.len(), |(i, _)| *i)
    }

    /// The word (or run of spaces, or of punctuation) around `at`.
    fn word_at(&self, at: usize) -> Range<usize> {
        let text = self.text.borrow();
        let Some(c) = text[at..].chars().next().filter(|c| *c != '\n') else {
            // At a line end: the word before, if any.
            return match text[..at].chars().next_back() {
                Some(p) if p != '\n' => {
                    let class = char_class(p);
                    let start = text[..at]
                        .char_indices()
                        .rev()
                        .take_while(|(_, c)| char_class(*c) == class && *c != '\n')
                        .last()
                        .map_or(at, |(i, _)| i);
                    start..at
                }
                _ => at..at,
            };
        };
        let class = char_class(c);
        let start = text[..at]
            .char_indices()
            .rev()
            .take_while(|(_, c)| char_class(*c) == class && *c != '\n')
            .last()
            .map_or(at, |(i, _)| i);
        let end = text[at..]
            .char_indices()
            .find(|(_, c)| char_class(*c) != class || *c == '\n')
            .map_or(text.len(), |(i, _)| at + i);
        start..end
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

    /// Home: the line's first non-space character, or its very start if
    /// the caret is there already.
    fn smart_home(&self) -> usize {
        let start = self.line_start();
        let text = self.text.borrow();
        let end = text[start..].find('\n').map_or(text.len(), |i| start + i);
        let first = start + text[start..end].len() - text[start..end].trim_start().len();
        if self.caret.get() == first { start } else { first }
    }

    /// Caret position `lines` lines up (negative) or down, keeping the
    /// column. Past the first line it goes to the start, past the last to
    /// the end.
    fn vertical(&self, lines: isize) -> usize {
        let text = self.text.borrow();
        let at = self.caret.get();
        let starts = line_starts(&text);
        let line = starts.iter().rposition(|&s| s <= at).unwrap_or(0);
        let column = text[starts[line]..at].chars().count();
        let target = line as isize + lines;
        if target < 0 {
            return 0;
        }
        if target as usize >= starts.len() {
            return text.len();
        }
        let start = starts[target as usize];
        let end = text[start..].find('\n').map_or(text.len(), |i| start + i);
        text[start..end]
            .char_indices()
            .nth(column)
            .map_or(end, |(i, _)| start + i)
    }

    /// Lines in one PageUp/PageDown.
    fn page_rows(&self) -> usize {
        let line_height = self.line_height.get().max(1.0);
        ((self.inner().h / line_height).floor() as usize).saturating_sub(1).max(1)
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

    fn notify_select(&self) {
        let Some(mut f) = self.on_select.borrow_mut().take() else {
            return;
        };
        f();
        let mut slot = self.on_select.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }

    // ---- layout, paint, mouse ----

    fn inner(&self) -> Rect {
        let r = self.base.rect();
        let (pad_x, pad_y) = self.pad.get();
        let gutter = self.gutter.get();
        Rect::new(
            Point::new(r.x + pad_x + gutter, r.y + pad_y),
            Size::new(
                (r.w - 2.0 * pad_x - gutter - self.inset_right.get()).max(0.0),
                (r.h - 2.0 * pad_y).max(0.0),
            ),
        )
    }

    pub(crate) fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let font_size = theme::current().font_size;
        let line_height = text.line_height(font_size);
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
        let mut widest = 0.0f32;
        for (row, line) in content.split('\n').enumerate() {
            let mut x = 0.0;
            let mut stops = Vec::with_capacity(line.len() + 1);
            for (i, ch) in line.char_indices() {
                stops.push((start + i, x));
                x += text.measure(ch.encode_utf8(&mut [0; 4]), font_size).w;
            }
            stops.push((start + line.len(), x));
            widest = widest.max(x);
            if let Some(&(_, cx)) = stops.iter().find(|(i, _)| *i == caret) {
                self.caret_at.set(Point::new(cx, row as f32 * line_height));
            }
            lines.push(LineLayout { stops });
            start += line.len() + 1;
        }
        let rows = lines.len();
        *self.lines.borrow_mut() = lines;
        *self.spans.borrow_mut() = match &*self.syntax.borrow() {
            Some(syntax) => syntax.highlight(&content),
            None => Vec::new(),
        };
        // Room for the widest line number (at least two digits).
        let gutter = if self.line_numbers.get() && self.multiline {
            let digits = rows.to_string().len().max(2);
            text.measure(&"0".repeat(digits), font_size).w + 2.0 * GUTTER_PAD
        } else {
            0.0
        };
        self.gutter.set(gutter);
        self.content.set(Size::new(widest + CARET_WIDTH, rows as f32 * line_height));

        // After the caret moved: scroll just enough to show it.
        let view = self.inner();
        let mut s = self.scroll.get();
        if self.follow_caret.replace(false) {
            let c = self.caret_at.get();
            s.x = s.x.min(c.x).max(c.x + CARET_WIDTH - view.w);
            s.y = s.y.min(c.y).max(c.y + line_height - view.h);
        }
        // Never past the end of the text.
        let max = self.max_scroll();
        s.x = s.x.min(max.x).max(0.0);
        s.y = s.y.min(max.y).max(0.0);
        self.scroll.set(s);

        size
    }

    pub(crate) fn paint(&self, canvas: &mut Canvas, focused: bool) {
        let t = theme::current();
        let rect = self.base.rect();
        let (edge, width) = if focused { (t.accent, 1.5) } else { (t.border, 1.0) };
        canvas.fill_rounded_rect(rect, t.radius, edge);
        canvas.fill_rounded_rect(rect.inset(width), t.radius - width, t.surface);

        let view = self.inner();
        let line_height = self.line_height.get();
        let scroll = self.scroll.get();
        let content = self.text.borrow();
        let caret_row = content[..self.caret.get()].matches('\n').count();
        let row_y = |row: usize| view.y + row as f32 * line_height - scroll.y;
        let visible = |row: usize| {
            let y = row_y(row);
            y + line_height >= view.y && y <= view.y + view.h
        };
        // The text area, at full width (under the padding too), clipped to
        // the text's height.
        let band = Rect::new(
            Point::new(rect.x + width + self.gutter.get(), view.y),
            Size::new((rect.w - 2.0 * width - self.gutter.get()).max(0.0), view.h),
        );

        if self.line_numbers.get() && self.multiline {
            self.paint_gutter(canvas, rect, width, view, caret_row, &visible, &row_y);
        }
        if self.highlight_line.get() && focused && self.multiline {
            let line = Rect::new(Point::new(band.x, row_y(caret_row)), Size::new(band.w, line_height));
            canvas.with_clip(band, |canvas| {
                canvas.fill_rect(line, Color { a: CURRENT_LINE_ALPHA, ..t.hover });
            });
        }

        let selection = self.selection();
        canvas.with_clip(view, |canvas| {
            if content.is_empty() && !focused {
                let placeholder = self.placeholder.borrow();
                canvas.draw_text(&placeholder, view.origin(), t.font_size, t.text_dim);
            }
            if !selection.is_empty() {
                let alpha = if focused { SELECTION_ALPHA } else { SELECTION_ALPHA_UNFOCUSED };
                let color = Color { a: alpha, ..t.accent };
                // Room shown for a selected line break.
                let newline_w = (t.font_size * 0.35).round();
                for (row, layout) in self.lines.borrow().iter().enumerate() {
                    let (start, end) = (layout.start(), layout.end());
                    if selection.end < start || selection.start > end || !visible(row) {
                        continue;
                    }
                    let from = layout.x_of(selection.start.max(start));
                    let mut to = layout.x_of(selection.end.min(end));
                    if selection.end > end {
                        to += newline_w;
                    }
                    if to > from {
                        let r = Rect::new(
                            Point::new(view.x - scroll.x + from, row_y(row)),
                            Size::new(to - from, line_height),
                        );
                        canvas.fill_rect(r, color);
                    }
                }
            }
            for (row, line) in content.split('\n').enumerate() {
                if visible(row) {
                    self.paint_line(canvas, row, line, Point::new(view.x - scroll.x, row_y(row)));
                }
            }
            if focused && !self.read_only.get() {
                let c = self.caret_at.get();
                let caret = Rect::new(
                    Point::new(view.x + c.x - scroll.x, view.y + c.y - scroll.y),
                    Size::new(CARET_WIDTH, line_height),
                );
                canvas.fill_rect(caret, t.text);
            }
        });
    }

    /// Line numbers, right-aligned in the gutter; the caret's line brighter.
    #[allow(clippy::too_many_arguments)]
    fn paint_gutter(
        &self,
        canvas: &mut Canvas,
        rect: Rect,
        border: f32,
        view: Rect,
        caret_row: usize,
        visible: &dyn Fn(usize) -> bool,
        row_y: &dyn Fn(usize) -> f32,
    ) {
        let t = theme::current();
        let gutter = self.gutter.get();
        let x = rect.x + border;
        let edge = Rect::new(Point::new(x + gutter - 1.0, rect.y + border), Size::new(1.0, rect.h - 2.0 * border));
        canvas.fill_rect(edge, t.border);
        let area = Rect::new(Point::new(x, view.y), Size::new(gutter, view.h));
        canvas.with_clip(area, |canvas| {
            for row in 0..self.lines.borrow().len() {
                if !visible(row) {
                    continue;
                }
                let label = (row + 1).to_string();
                let w = canvas.text().measure(&label, t.font_size).w;
                let color = if row == caret_row { t.text } else { t.text_dim };
                let at = Point::new(x + gutter - GUTTER_PAD - w, row_y(row));
                canvas.draw_text(&label, at, t.font_size, color);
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
        let start = layout.start();
        let end = start + line.len();
        let draw = |canvas: &mut Canvas, from: usize, to: usize, color| {
            if from < to {
                let pos = Point::new(at.x + layout.x_of(from), at.y);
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

    /// How far the text can scroll each way: 0 where it fits.
    fn max_scroll(&self) -> Point {
        let (view, content) = (self.inner(), self.content.get());
        Point::new((content.w - view.w).max(0.0), (content.h - view.h).max(0.0))
    }

    /// Scroll by a wheel turn: up and down, or sideways with Shift held or
    /// if only that is possible. Returns false if it could not move (at the
    /// end already), so a scrollable parent can have the wheel.
    pub(crate) fn scroll_wheel(&self, delta: f32) -> bool {
        let (before, max) = (self.scroll.get(), self.max_scroll());
        let mut s = before;
        if max.y > 0.0 && !(modifiers::current().shift && max.x > 0.0) {
            s.y = (s.y - delta).clamp(0.0, max.y);
        } else {
            s.x = (s.x - delta).clamp(0.0, max.x);
        }
        self.scroll.set(s);
        s != before
    }

    /// The caret stop nearest to `p` (window coordinates).
    fn stop_at(&self, p: Point) -> Option<usize> {
        let view = self.inner();
        let scroll = self.scroll.get();
        let lines = self.lines.borrow();
        let line_height = self.line_height.get().max(1.0);
        let row = ((p.y - view.y + scroll.y) / line_height).max(0.0) as usize;
        let line = lines.get(row.min(lines.len().saturating_sub(1)))?;
        let x = p.x - view.x + scroll.x;
        line.stops
            .iter()
            .min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs()))
            .map(|&(i, _)| i)
    }

    /// Put the caret at the stop nearest to `p` (window coordinates),
    /// dropping any selection.
    pub(crate) fn place_caret(&self, p: Point) {
        self.follow_caret.set(true);
        self.history.borrow_mut().typing = false;
        if let Some(i) = self.stop_at(p) {
            let before = (self.caret.get(), self.anchor.get());
            self.set_caret_and_anchor(i, i);
            if before != (i, i) {
                self.notify_select();
            }
        }
    }

    /// Move only the caret to `p`, so the selection runs from the anchor
    /// to there (a mouse drag, or Shift+click).
    pub(crate) fn extend_to(&self, p: Point) {
        self.follow_caret.set(true);
        if let Some(i) = self.stop_at(p) {
            if i != self.caret.get() {
                self.caret.set(i);
                self.notify_select();
            }
        }
    }

    /// A click at `p`: places the caret; a second click selects the word
    /// there, a third the line. With Shift held, extends the selection.
    pub(crate) fn click(&self, p: Point) {
        let now = Instant::now();
        let count = match self.last_click.get() {
            Some((when, at, n))
                if now.duration_since(when) < MULTI_CLICK_TIME
                    && (at.x - p.x).abs() <= MULTI_CLICK_SLOP
                    && (at.y - p.y).abs() <= MULTI_CLICK_SLOP =>
            {
                n % 3 + 1
            }
            _ => 1,
        };
        self.last_click.set(Some((now, p, count)));
        if modifiers::current().shift && count == 1 {
            self.extend_to(p);
            return;
        }
        self.place_caret(p);
        let at = self.caret.get();
        let range = match count {
            2 => self.word_at(at),
            3 => {
                let text = self.text.borrow();
                let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
                // The line and its line break, so lines can be cut whole.
                let end = text[at..].find('\n').map_or(text.len(), |i| at + i + 1);
                start..end
            }
            _ => return,
        };
        self.set_selection(range);
        self.notify_select();
    }
}

/// Byte offset of every line's start.
fn line_starts(text: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(text.match_indices('\n').map(|(i, _)| i + 1))
        .collect()
}

/// Characters a word move treats alike: word characters, spaces, and
/// everything else.
fn char_class(c: char) -> u8 {
    if c.is_alphanumeric() || c == '_' {
        0
    } else if c.is_whitespace() {
        1
    } else {
        2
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
    fn wheel_scrolls_and_stays_until_the_caret_moves() {
        let Ok(font) = Text::load_default() else { return };
        let editor = super::Editor::new(true, 3);
        editor.set_text((1..=30).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n"));
        let room = Constraints::loose(Size::new(300.0, 400.0));
        editor.layout(&font, Point::ZERO, room);

        assert!(editor.scroll_wheel(-100.0), "scrolls down");
        let scrolled = editor.scroll.get().y;
        assert!(scrolled > 0.0);
        editor.layout(&font, Point::ZERO, room);
        assert_eq!(editor.scroll.get().y, scrolled, "layout keeps the wheel's scroll");

        // Stops at the end, so a parent can have the wheel.
        assert!(editor.scroll_wheel(-10_000.0));
        assert!(!editor.scroll_wheel(-100.0));

        // A key brings the caret (still at the top) back into view.
        editor.key(&Key::Home);
        editor.layout(&font, Point::ZERO, room);
        assert_eq!(editor.scroll.get().y, 0.0);
    }

    use super::Editor;
    use crate::ui::modifiers::{self, Modifiers};

    fn editor(text: &str) -> Editor {
        let e = Editor::new(true, 5);
        e.set_text(text.into());
        e
    }

    /// Press `key` with modifiers held.
    fn press(e: &Editor, key: Key, m: Modifiers) {
        modifiers::set(m);
        e.key(&key);
        modifiers::set(Modifiers::default());
    }

    const SHIFT: Modifiers = Modifiers { shift: true, ctrl: false, alt: false, logo: false };
    const CTRL: Modifiers = Modifiers { shift: false, ctrl: true, alt: false, logo: false };
    const ALT: Modifiers = Modifiers { shift: false, ctrl: false, alt: true, logo: false };
    const SHIFT_ALT: Modifiers = Modifiers { shift: true, ctrl: false, alt: true, logo: false };
    const NONE: Modifiers = Modifiers { shift: false, ctrl: false, alt: false, logo: false };

    #[test]
    fn shift_arrows_select_and_typing_replaces() {
        let e = editor("hello world");
        press(&e, Key::End, NONE);
        for _ in 0..5 {
            press(&e, Key::Left, SHIFT);
        }
        assert_eq!(e.selected_text(), "world");
        // Left without Shift drops the selection at its start.
        press(&e, Key::Left, NONE);
        assert_eq!((e.selection(), e.caret()), (6..6, 6));
        press(&e, Key::End, SHIFT);
        e.key(&text("there"));
        assert_eq!(e.text(), "hello there");
    }

    #[test]
    fn word_moves_and_deletes() {
        let e = editor("let value = 42;");
        press(&e, Key::Right, CTRL);
        assert_eq!(e.caret(), 4); // after "let "
        press(&e, Key::Right, CTRL);
        assert_eq!(e.caret(), 10); // after "value "
        press(&e, Key::Backspace, CTRL);
        assert_eq!(e.text(), "let = 42;");
        press(&e, Key::End, NONE);
        press(&e, Key::Left, CTRL);
        assert_eq!(e.caret(), 8); // before ";"
    }

    #[test]
    fn undo_groups_typing_and_redo_restores() {
        let e = editor("");
        for c in ["a", "b", "c"] {
            e.key(&text(c));
        }
        e.key(&Key::Enter);
        e.key(&text("d"));
        assert_eq!(e.text(), "abc\nd");
        e.key(&Key::Undo);
        assert_eq!(e.text(), "abc\n");
        e.key(&Key::Undo);
        assert_eq!(e.text(), "abc");
        e.key(&Key::Undo);
        assert_eq!(e.text(), "", "the typed run undoes as one step");
        assert!(!e.can_undo());
        e.key(&Key::Redo);
        e.key(&Key::Redo);
        assert_eq!(e.text(), "abc\n");
        // A new edit drops what could be redone.
        e.key(&text("x"));
        assert!(!e.can_redo());
    }

    #[test]
    fn cut_and_paste_through_the_clipboard() {
        let e = editor("one two");
        press(&e, Key::End, NONE);
        press(&e, Key::Left, Modifiers { shift: true, ctrl: true, alt: false, logo: false });
        e.key(&Key::Cut);
        assert_eq!(e.text(), "one ");
        press(&e, Key::Home, NONE);
        e.key(&Key::Paste);
        assert_eq!(e.text(), "twoone ");
        assert_eq!(crate::ui::clipboard::get().as_deref(), Some("two"));
    }

    #[test]
    fn enter_keeps_indent_and_opens_blocks() {
        let e = editor("    fn x() {}");
        e.set_selection(12..12); // between the braces
        e.key(&Key::Enter);
        assert_eq!(e.text(), "    fn x() {\n        \n    }");
        assert_eq!(e.caret_line_column(), (2, 9));
    }

    #[test]
    fn tab_indents_selected_lines_and_shift_tab_outdents() {
        let e = editor("a\nb\nc");
        e.set_selection(0..3); // "a\nb"
        e.key(&Key::Tab);
        assert_eq!(e.text(), "    a\n    b\nc");
        // Starting at a line's start, the selection grows over the indent.
        assert_eq!(e.selected_text(), "    a\n    b");
        press(&e, Key::Tab, SHIFT);
        assert_eq!(e.text(), "a\nb\nc");
        // Without a selection Tab goes to the next tab stop.
        let e = editor("ab");
        press(&e, Key::End, NONE);
        e.key(&Key::Tab);
        assert_eq!(e.text(), "ab  ");
        // And Backspace in leading spaces goes back a whole step.
        let e = editor("        x");
        e.set_selection(8..8);
        e.key(&Key::Backspace);
        assert_eq!(e.text(), "    x");
    }

    #[test]
    fn alt_arrows_move_and_duplicate_lines() {
        let e = editor("one\ntwo\nthree");
        e.set_selection(5..5); // in "two"
        press(&e, Key::Down, ALT);
        assert_eq!(e.text(), "one\nthree\ntwo");
        assert_eq!(e.caret_line_column(), (3, 2));
        press(&e, Key::Up, ALT);
        press(&e, Key::Up, ALT);
        assert_eq!(e.text(), "two\none\nthree");
        press(&e, Key::Up, ALT);
        assert_eq!(e.text(), "two\none\nthree", "first line stays");
        press(&e, Key::Down, SHIFT_ALT);
        assert_eq!(e.text(), "two\ntwo\none\nthree");
        assert_eq!(e.caret_line_column(), (2, 2));
    }

    #[test]
    fn auto_close_pairs_and_skips_closers() {
        let e = editor("");
        e.set_auto_close(true);
        e.key(&text("("));
        assert_eq!((e.text().as_str(), e.caret()), ("()", 1));
        e.key(&text(")"));
        assert_eq!((e.text().as_str(), e.caret()), ("()", 2), "typed over the closer");
        // Wraps a selection.
        let e = editor("word");
        e.set_auto_close(true);
        e.select_all();
        e.key(&text("\""));
        assert_eq!(e.text(), "\"word\"");
        // Backspace in an empty pair takes both.
        let e = editor("");
        e.set_auto_close(true);
        e.key(&text("["));
        e.key(&Key::Backspace);
        assert_eq!(e.text(), "");
    }

    #[test]
    fn read_only_and_max_length() {
        let e = editor("fixed");
        e.set_read_only(true);
        e.key(&text("x"));
        e.key(&Key::Backspace);
        e.select_all();
        e.key(&Key::Cut);
        assert_eq!(e.text(), "fixed");
        e.key(&Key::Copy);
        assert_eq!(crate::ui::clipboard::get().as_deref(), Some("fixed"), "copy still works");

        let e = editor("");
        e.set_max_length(Some(5));
        e.key(&text("abc"));
        e.key(&text("defg"));
        assert_eq!(e.text(), "abcde");
    }

    #[test]
    fn find_replace_and_go_to_line() {
        let e = editor("cat dog cat\nCat");
        assert!(e.find_next("cat", true));
        assert_eq!(e.selection(), 0..3);
        assert!(e.find_next("cat", true));
        assert_eq!(e.selection(), 8..11);
        assert!(e.find_next("cat", false));
        assert_eq!(e.selection(), 12..15, "ignoring case finds \"Cat\"");
        assert!(e.find_next("cat", true));
        assert_eq!(e.selection(), 0..3, "wraps around");
        assert!(!e.find_next("bird", true));
        assert_eq!(e.replace_all("cat", "cow"), 2);
        assert_eq!(e.text(), "cow dog cow\nCat");
        e.undo();
        assert_eq!(e.text(), "cat dog cat\nCat", "replace all is one step");
        e.go_to_line(2);
        assert_eq!(e.caret_line_column(), (2, 1));
    }

    #[test]
    fn double_and_triple_click_select_word_and_line() {
        let Ok(font) = Text::load_default() else { return };
        let e = editor("alpha beta\ngamma");
        e.layout(&font, Point::ZERO, Constraints::loose(Size::new(400.0, 300.0)));
        // A point inside "beta": find its x from the layout.
        let x = e.inner().x + e.lines.borrow()[0].x_of(7);
        let at = Point::new(x, e.inner().y + 2.0);
        e.click(at);
        assert!(e.selection().is_empty());
        e.click(at);
        assert_eq!(e.selected_text(), "beta");
        e.click(at);
        assert_eq!(e.selected_text(), "alpha beta\n");
    }

    #[test]
    fn append_follows_only_from_the_end() {
        let e = editor("log");
        e.caret_to_end();
        e.append("\nmore");
        assert_eq!(e.caret(), e.text().len(), "caret at the end follows");
        e.set_selection(0..0);
        e.append("\nlast");
        assert_eq!(e.caret(), 0, "caret elsewhere stays");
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
