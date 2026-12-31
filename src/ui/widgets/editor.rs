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

use zeroize::{Zeroize, Zeroizing};

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::clusters::{self, clusters};
use crate::render::line::{Beside, Spot, Stops};
use crate::render::text::{self, Text};
use crate::ui::access::{AccessAction, AccessNode, AccessRole, AccessText};
use crate::ui::caret::Blink;
use crate::ui::clipboard;
use crate::ui::finger;
use crate::ui::icons::{self, Icon};
use crate::ui::modifiers;
use crate::ui::syntax::{Span, Syntax};
use crate::ui::theme;
use crate::ui::widget::{Align, Constraints, Key, TextEdit, TextInput, TextKind, WidgetBase};
use crate::ui::widgets::Axis;

/// Tells whether a character may be typed or pasted.
type CharFilter = Rc<dyn Fn(char) -> bool>;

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
/// The frame and message color of a field with an error.
pub(crate) const ERROR_COLOR: Color = Color::rgb(0xF85149);
/// Size of the icon left of the text, and the space after it.
const ICON_SIZE: f32 = 14.0;
const ICON_GAP: f32 = 8.0;
/// Space between a prefix or suffix and the text.
const AFFIX_GAP: f32 = 4.0;
/// How faded a disabled field is drawn.
const DISABLED_OPACITY: f32 = 0.5;

/// Caret positions of one line, measured in `layout`.
/// One row on screen: a whole line, or with word wrap a piece of one.
struct LineLayout {
    /// Every position the caret can be in, including after the last
    /// character: byte index into the whole text, and x in the text.
    stops: Stops,
    /// Which line of the text (from 0) this row shows.
    line: usize,
    /// The first row of its line (only that one gets a line number).
    first: bool,
    /// The line goes on in the next row (word wrap).
    wrapped: bool,
}

impl LineLayout {
    fn start(&self) -> usize {
        self.stops.start()
    }

    fn end(&self) -> usize {
        self.stops.end()
    }

    /// x of the row's left end.
    fn left(&self) -> f32 {
        self.stops.left(self.start()..self.end())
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

/// The characters of `s` that `keep` accepts. Allocates once: a string that
/// grows leaves copies behind, which matters for passwords.
fn filtered(s: &str, keep: impl Fn(char) -> bool) -> String {
    let mut out = String::with_capacity(s.len());
    out.extend(s.chars().filter(|&c| keep(c)));
    out
}

/// Brackets and quotes closed automatically with `auto_close`.
const PAIRS: [(char, char); 5] = [('(', ')'), ('[', ']'), ('{', '}'), ('"', '"'), ('\'', '\'')];

pub(crate) struct Editor {
    pub(crate) base: WidgetBase,
    multiline: bool,
    text: RefCell<String>,
    /// Byte index into `text`, always on a character boundary.
    caret: Cell<usize>,
    /// Which character the caret stands beside, where text of both
    /// directions meets.
    side: Cell<Beside>,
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
    /// Ctrl+Enter in a multi-line editor.
    on_submit: RefCell<Option<Box<dyn FnMut()>>>,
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
    /// Indent with tab characters instead of spaces.
    use_tabs: Cell<bool>,
    /// Break long lines at the right edge instead of scrolling sideways.
    wrap: Cell<bool>,
    /// Show spaces and tabs as faint marks.
    show_whitespace: Cell<bool>,
    /// Grow and shrink with the text, between these many rows.
    auto_grow: Cell<Option<(usize, usize)>>,
    /// Draw this character in place of each real one (passwords).
    mask: Cell<Option<char>>,
    /// The text is a password, shown or not: wipe it from memory when it
    /// changes or goes, and keep no undo history.
    secret: Cell<bool>,
    /// Which characters the user may type or paste; all when `None`.
    filter: RefCell<Option<CharFilter>>,
    /// What a one-line text is, for on-screen keyboards.
    kind: Cell<TextKind>,
    /// An icon left of the text.
    icon: Cell<Option<Icon>>,
    /// Fixed text before and after the editable text (units, `https://`).
    prefix: RefCell<String>,
    suffix: RefCell<String>,
    /// Room kept under the frame for the owner's message line.
    footer: Cell<f32>,
    /// Draw the frame in `ERROR_COLOR`.
    error: Cell<bool>,
    enabled: Cell<bool>,
    /// Where a one-line text shorter than the box sits.
    align: Cell<Align>,

    history: RefCell<History>,
    /// When and where the last click was, and how many in a row.
    last_click: Cell<Option<(Instant, Point, u8)>>,

    // Filled in by `layout`:
    lines: RefCell<Vec<LineLayout>>,
    /// The text changed after that.
    stale: Cell<bool>,
    line_height: Cell<f32>,
    /// Width of the line number column (0 without line numbers).
    gutter: Cell<f32>,
    /// Widths of the prefix and suffix, gaps included.
    affix_w: Cell<(f32, f32)>,
    /// The row (in `lines`) the caret is on.
    caret_row: Cell<usize>,
    /// Caret position relative to the text's top-left, unscrolled.
    caret_at: Cell<Point>,
    /// How far the text is scrolled: by the wheel, or to keep the caret
    /// visible.
    scroll: Cell<Point>,
    /// Bring the caret into view on the next layout (it moved, or the text
    /// changed). Off after that, so the wheel can scroll away from it.
    follow_caret: Cell<bool>,
    blink: Blink,
    /// The text's full size, from the last layout.
    content: Cell<Size>,
    /// Colored ranges of the text, from `syntax`.
    spans: RefCell<Vec<Span>>,
}

impl Drop for Editor {
    fn drop(&mut self) {
        let text = self.text.take();
        self.discard(text);
    }
}

impl Editor {
    pub(crate) fn new(multiline: bool, rows: usize) -> Self {
        Editor {
            base: WidgetBase::default(),
            multiline,
            text: RefCell::new(String::new()),
            caret: Cell::new(0),
            side: Cell::default(),
            anchor: Cell::new(0),
            width: Cell::new(220.0),
            inset_right: Cell::new(0.0),
            rows: Cell::new(rows.max(1)),
            pad: Cell::new((PAD_X, PAD_Y)),
            placeholder: RefCell::new(String::new()),
            on_change: RefCell::new(None),
            on_select: RefCell::new(None),
            on_submit: RefCell::new(None),
            syntax: RefCell::new(None),
            read_only: Cell::new(false),
            max_length: Cell::new(None),
            line_numbers: Cell::new(false),
            highlight_line: Cell::new(false),
            auto_indent: Cell::new(multiline),
            auto_close: Cell::new(false),
            tab_size: Cell::new(4),
            use_tabs: Cell::new(false),
            wrap: Cell::new(false),
            show_whitespace: Cell::new(false),
            auto_grow: Cell::new(None),
            mask: Cell::new(None),
            secret: Cell::new(false),
            filter: RefCell::new(None),
            kind: Cell::new(TextKind::Line),
            icon: Cell::new(None),
            prefix: RefCell::new(String::new()),
            suffix: RefCell::new(String::new()),
            footer: Cell::new(0.0),
            error: Cell::new(false),
            enabled: Cell::new(true),
            align: Cell::new(Align::Start),
            history: RefCell::new(History::default()),
            last_click: Cell::new(None),
            lines: RefCell::new(Vec::new()),
            stale: Cell::new(true),
            line_height: Cell::new(0.0),
            gutter: Cell::new(0.0),
            affix_w: Cell::new((0.0, 0.0)),
            caret_row: Cell::new(0),
            caret_at: Cell::new(Point::ZERO),
            scroll: Cell::new(Point::ZERO),
            follow_caret: Cell::new(true),
            blink: Blink::default(),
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

    pub(crate) fn set_on_submit(&self, f: Box<dyn FnMut()>) {
        *self.on_submit.borrow_mut() = Some(f);
    }

    /// Call `on_submit`; false if there is none.
    pub(crate) fn submit(&self) -> bool {
        let Some(mut f) = self.on_submit.borrow_mut().take() else {
            return false;
        };
        f();
        let mut slot = self.on_submit.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
        true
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

    pub(crate) fn set_use_tabs(&self, on: bool) {
        self.use_tabs.set(on);
    }

    pub(crate) fn set_wrap(&self, on: bool) {
        self.wrap.set(on);
        self.follow_caret.set(true);
    }

    pub(crate) fn set_show_whitespace(&self, on: bool) {
        self.show_whitespace.set(on);
    }

    /// Grow with the text between `min` and `max` rows; `None`: fixed rows.
    pub(crate) fn set_auto_grow(&self, rows: Option<(usize, usize)>) {
        self.auto_grow.set(rows.map(|(a, b)| (a.max(1), b.max(a.max(1)))));
    }

    pub(crate) fn set_mask(&self, mask: Option<char>) {
        self.mask.set(mask);
        self.follow_caret.set(true);
    }

    pub(crate) fn set_secret(&self, on: bool) {
        self.secret.set(on);
        if on {
            let mut h = std::mem::take(&mut *self.history.borrow_mut());
            h.undo.iter_mut().chain(&mut h.redo).for_each(|s| s.text.zeroize());
        }
    }

    pub(crate) fn set_filter(&self, filter: Option<CharFilter>) {
        *self.filter.borrow_mut() = filter;
    }

    pub(crate) fn set_kind(&self, kind: TextKind) {
        self.kind.set(kind);
    }

    pub(crate) fn set_icon(&self, icon: Option<Icon>) {
        self.icon.set(icon);
    }

    pub(crate) fn set_prefix(&self, text: String) {
        *self.prefix.borrow_mut() = text;
    }

    pub(crate) fn set_suffix(&self, text: String) {
        *self.suffix.borrow_mut() = text;
    }

    pub(crate) fn set_footer(&self, height: f32) {
        self.footer.set(height.max(0.0));
    }

    pub(crate) fn set_error(&self, on: bool) {
        self.error.set(on);
    }

    pub(crate) fn set_enabled(&self, on: bool) {
        self.enabled.set(on);
    }

    pub(crate) fn is_enabled(&self) -> bool {
        self.enabled.get()
    }

    pub(crate) fn set_align(&self, align: Align) {
        self.align.set(align);
    }

    // ---- reading and setting the text ----

    pub(crate) fn text(&self) -> String {
        self.text.borrow().clone()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.text.borrow().is_empty()
    }

    pub(crate) fn char_count(&self) -> usize {
        self.text.borrow().chars().count()
    }

    /// Replace the text and show it from the top: caret at the start, scroll
    /// reset, undo history cleared. Does not call `on_change`.
    pub(crate) fn set_text(&self, given: String) {
        let text = self.clean(&given);
        self.discard(given);
        self.caret.set(0);
        self.anchor.set(0);
        self.scroll.set(Point::ZERO);
        self.follow_caret.set(true);
        *self.history.borrow_mut() = History::default();
        let old = self.text.replace(text);
        self.stale.set(true);
        self.discard(old);
    }

    /// Done with `text`, which was all or part of this editor's.
    fn discard(&self, mut text: String) {
        if self.secret.get() {
            text.zeroize();
        }
    }

    /// Bring the caret into view on the next layout.
    pub(crate) fn show_caret(&self) {
        self.follow_caret.set(true);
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
                starts.iter().find(|&&i| i >= sel.end).or(starts.first()).copied()
            } else {
                starts.iter().rev().find(|&&i| i + needle.len() <= sel.start).or(starts.last()).copied()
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
            if back {
                h.redo.push(now)
            } else {
                h.undo.push(now)
            }
            snapshot
        };
        *self.text.borrow_mut() = snapshot.text;
        self.stale.set(true);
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
        if !self.enabled.get() {
            return false;
        }
        self.follow_caret.set(true);
        if !matches!(key, Key::Text(_) | Key::Backspace | Key::Edit(_)) {
            self.history.borrow_mut().typing = false;
        }
        let before = (self.caret.get(), self.anchor.get());
        let m = modifiers::current();
        let (shift, word, line, alt) = (m.shift, m.word(), m.line(), m.alt);
        let multi = self.multiline;
        let changed = match key {
            Key::Text(s) => self.type_text(&self.insertable(s)),
            Key::Edit(edit) => self.edit(edit),
            Key::Enter if multi && m.command() && self.on_submit.borrow().is_some() => {
                self.submit();
                false
            }
            Key::Enter if multi => self.newline(),
            Key::Tab if multi && !m.ctrl => self.tab(shift),
            Key::Backspace if line => self.delete_rest_of_line(true),
            Key::Delete if line => self.delete_rest_of_line(false),
            Key::Backspace => self.backspace(word),
            Key::Delete => self.delete_forward(word),
            Key::Left | Key::Right if line => {
                let end = (*key == Key::Right) != self.reads_rtl();
                self.move_to(if end { self.line_end() } else { self.smart_home() }, shift)
            }
            Key::Up if line => self.move_to(0, shift),
            Key::Down if line => {
                let end = self.text.borrow().len();
                self.move_to(end, shift)
            }
            Key::Left | Key::Right => {
                let right = *key == Key::Right;
                let r = self.selection();
                let (to, side) = if !shift && !r.is_empty() {
                    self.selection_edge(r, right)
                } else if word {
                    let forward = right != self.reads_rtl();
                    (if forward { self.next_word() } else { self.prev_word() }, Beside::default())
                } else {
                    self.step(right)
                };
                self.move_to(to, shift);
                self.side.set(side);
                false
            }
            Key::Home if m.command() => self.move_to(0, shift),
            Key::End if m.command() => {
                let end = self.text.borrow().len();
                self.move_to(end, shift)
            }
            Key::Home => self.move_to(self.smart_home(), shift),
            Key::End => self.move_to(self.line_end(), shift),
            Key::Up | Key::Down if multi && alt => {
                let down = *key == Key::Down;
                if shift {
                    self.duplicate_lines(down)
                } else {
                    self.move_lines(down)
                }
            }
            Key::Up | Key::Down | Key::PageUp | Key::PageDown => {
                let rows = if matches!(key, Key::PageUp | Key::PageDown) { self.page_rows() as isize } else { 1 };
                let up = matches!(key, Key::Up | Key::PageUp);
                let (to, side) = self.vertical(if up { -rows } else { rows });
                self.move_to(to, shift);
                self.side.set(side);
                false
            }
            Key::SelectAll => {
                self.select_all();
                false
            }
            // A masked text (a password) is never copied out.
            Key::Copy | Key::Cut if self.mask.get().is_some() => false,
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
            Key::Paste => match clipboard::get().map(|s| self.insertable(&Zeroizing::new(s))) {
                Some(s) if !s.is_empty() => {
                    let r = self.selection();
                    self.replace(r.start, r.end, &s, EditKind::Other)
                }
                _ => false,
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

    /// What an on-screen keyboard needs to know; `None` if nothing can be
    /// typed here.
    pub(crate) fn text_input(&self) -> Option<TextInput> {
        if !self.enabled.get() || self.read_only.get() {
            return None;
        }
        let kind = match (self.mask.get(), self.multiline) {
            (Some(_), _) => TextKind::Password,
            (None, false) => self.kind.get(),
            (None, true) if self.syntax.borrow().is_some() || self.auto_close.get() => TextKind::Code,
            (None, true) => TextKind::Lines,
        };
        let area = if self.multiline {
            let view = self.inner();
            let y = view.y + self.caret_at.get().y - self.scroll.get().y;
            Rect::new(Point::new(view.x, y - PAD_Y), Size::new(view.w, self.line_height.get() + 2.0 * PAD_Y))
        } else {
            self.base.rect()
        };
        Some(TextInput { kind, text: self.text(), selection: self.selection(), area })
    }

    /// A change by an on-screen keyboard. Undoes with the typing around it.
    fn edit(&self, edit: &TextEdit) -> bool {
        if self.read_only.get() {
            return false;
        }
        let text = self.insertable(&edit.text);
        let from = self.boundary(edit.range.start);
        let to = self.boundary(edit.range.end).max(from);
        let changed = self.replace(from, to, &text, EditKind::Typing);
        // Where the caret goes only holds for the text the keyboard meant.
        if *text == edit.text {
            self.set_caret_and_anchor(edit.selection.end, edit.selection.start);
        }
        if !changed {
            self.history.borrow_mut().typing = false;
        }
        changed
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
        let kind =
            if single.is_some_and(|c| !c.is_whitespace()) && r.is_empty() { EditKind::Typing } else { EditKind::Other };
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
            let indent: String = text[start..r.start].chars().take_while(|c| *c == ' ' || *c == '\t').collect();
            let prev = text[..r.start].trim_end_matches([' ', '\t']).chars().next_back();
            let next = text[r.end..].chars().next();
            let opens = matches!(prev, Some('{' | '(' | '['));
            let closes = opens && PAIRS.iter().any(|&(o, c)| Some(o) == prev && Some(c) == next);
            (indent, opens, closes)
        };
        let step = self.indent_unit();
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
        let spaces = if self.use_tabs.get() { "\t".to_string() } else { " ".repeat(size - column % size) };
        self.replace(r.start, r.end, &spaces, EditKind::Other)
    }

    /// One indent step: a tab, or `tab_size` spaces.
    fn indent_unit(&self) -> String {
        if self.use_tabs.get() {
            "\t".to_string()
        } else {
            " ".repeat(self.tab_size.get())
        }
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
            let unit = self.indent_unit();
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
                    if line.is_empty() {
                        0
                    } else {
                        unit.len() as isize
                    }
                } else if line.starts_with('\t') {
                    -1
                } else {
                    -(line.chars().take(step).take_while(|c| *c == ' ').count() as isize)
                };
                if shift > 0 {
                    new.push_str(&unit);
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
                            if into > 0 {
                                shift
                            } else {
                                0
                            }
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
            if self.auto_close.get() && PAIRS.iter().any(|&(o, c)| Some(o) == prev && Some(c) == next) {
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

    /// Delete the selection, or else what is before (`back`) or after the
    /// caret in its line; if that is nothing, the line break there.
    fn delete_rest_of_line(&self, back: bool) -> bool {
        let at = self.caret.get();
        let end = if back { self.line_start() } else { self.line_end() };
        if self.selection().is_empty() && end != at {
            return self.replace(end.min(at), end.max(at), "", EditKind::Other);
        }
        if back {
            self.backspace(false)
        } else {
            self.delete_forward(false)
        }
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
        if self.secret.get() {
            // Changing a string in place can leave its old bytes behind.
            let new = {
                let text = self.text.borrow();
                let mut new = String::with_capacity(text.len() - (to - from) + s.len());
                new.push_str(&text[..from]);
                new.push_str(s);
                new.push_str(&text[to..]);
                new
            };
            let old = self.text.replace(new);
            self.discard(old);
        } else {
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
            self.text.borrow_mut().replace_range(from..to, s);
        }
        self.stale.set(true);
        let at = from + s.len();
        self.set_caret_and_anchor(at, at);
        true
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot { text: self.text.borrow().clone(), caret: self.caret.get(), anchor: self.anchor.get() }
    }

    /// Move the caret; with `extend` the selection grows or shrinks to it,
    /// else it collapses there. Never changes the text, so returns `false`.
    fn move_to(&self, at: usize, extend: bool) -> bool {
        self.caret.set(at);
        self.side.set(Beside::default());
        if !extend {
            self.anchor.set(at);
        }
        false
    }

    fn set_caret_and_anchor(&self, caret: usize, anchor: usize) {
        let len = self.text.borrow().len();
        self.caret.set(self.boundary(caret.min(len)));
        self.side.set(Beside::default());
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
        filtered(s, |c| c != '\r' && (self.multiline || c != '\n'))
    }

    /// What of typed or pasted text `s` this editor takes.
    fn insertable(&self, s: &str) -> Zeroizing<String> {
        let cleaned = Zeroizing::new(self.clean(s));
        Zeroizing::new(self.allowed(&cleaned))
    }

    /// Drop characters the `filter` refuses, from typed or pasted text.
    fn allowed(&self, s: &str) -> String {
        match &*self.filter.borrow() {
            Some(keep) => filtered(s, |c| c == '\n' || keep(c)),
            None => s.to_string(),
        }
    }

    // ---- caret positions ----

    fn prev_stop(&self) -> usize {
        let text = self.text.borrow();
        let at = self.caret.get();
        at - clusters::last(&text[..at]).len()
    }

    fn next_stop(&self) -> usize {
        let text = self.text.borrow();
        let at = self.caret.get();
        at + clusters::first(&text[at..]).len()
    }

    /// The row the caret is on, if the last layout still holds and that row
    /// has right-to-left text (or is right to left itself).
    fn rtl_row(&self) -> Option<usize> {
        if self.stale.get() {
            return None;
        }
        let row = self.row_of(&self.lines.borrow(), self.caret.get());
        self.lines.borrow().get(row).is_some_and(|l| !l.stops.is_ltr()).then_some(row)
    }

    /// The last row holding byte `at`: at a wrap, the start of the next row
    /// rather than the end of the one before.
    fn row_of(&self, lines: &[LineLayout], at: usize) -> usize {
        lines.iter().rposition(|l| l.start() <= at && at <= l.end()).unwrap_or(0)
    }

    /// Whether the caret's line reads from right to left.
    fn reads_rtl(&self) -> bool {
        if self.mask.get().is_some() {
            return false;
        }
        let (from, to) = (self.line_start(), self.line_end());
        self.is_rtl(&self.text.borrow()[from..to])
    }

    /// Whether `line` does. Code never does, also with comments that would.
    fn is_rtl(&self, line: &str) -> bool {
        self.syntax.borrow().is_none() && text::is_rtl(line)
    }

    /// Where Left (or `right`) takes the caret: past the character on that
    /// side of it, on screen.
    fn step(&self, right: bool) -> (usize, Beside) {
        let Some(row) = self.rtl_row() else {
            // Only the text to go by. Same unless both directions are in it.
            let forward = right != self.reads_rtl();
            return (if forward { self.next_stop() } else { self.prev_stop() }, Beside::default());
        };
        let (at, lines) = (self.caret.get(), self.lines.borrow());
        let line = &lines[row];
        if let Some(to) = line.stops.step(at, self.side.get(), right) {
            return to;
        }
        // Past that end of the row: on in the one after or before it.
        let text = self.text.borrow();
        let to = if right != line.stops.rtl {
            match line.end() {
                end if line.wrapped => end,
                end => end + clusters::first(&text[end..]).len(),
            }
        } else {
            line.start() - clusters::last(&text[..line.start()]).len()
        };
        (to, Beside::default())
    }

    /// The end of the selection `r` that is on the left (or `right`).
    fn selection_edge(&self, r: Range<usize>, right: bool) -> (usize, Beside) {
        if let Some(row) = self.rtl_row() {
            let lines = self.lines.borrow();
            let line = &lines[row];
            if line.start() <= r.start && r.end <= line.end() {
                // The ends as seen from inside the selection.
                let start = (line.stops.x_of(r.start, Beside::Next), (r.start, Beside::Next));
                let end = (line.stops.x_of(r.end, Beside::Previous), (r.end, Beside::Previous));
                return if (start.0 > end.0) == right { start.1 } else { end.1 };
            }
        }
        (if right != self.reads_rtl() { r.end } else { r.start }, Beside::default())
    }

    /// Start of the word before the caret (skipping spaces first).
    fn prev_word(&self) -> usize {
        if self.mask.get().is_some() {
            return 0; // a hidden text has no words to show
        }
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
        if self.mask.get().is_some() {
            return self.text.borrow().len();
        }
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
        if self.mask.get().is_some() {
            return 0..text.len();
        }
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
        if self.caret.get() == first {
            start
        } else {
            first
        }
    }

    /// Caret position `lines` lines up (negative) or down, keeping the
    /// column. Past the first line it goes to the start, past the last to
    /// the end.
    fn vertical(&self, lines: isize) -> (usize, Beside) {
        self.vertical_seen(lines).unwrap_or_else(|| (self.vertical_by_column(lines), Beside::default()))
    }

    fn vertical_by_column(&self, lines: isize) -> usize {
        let text = self.text.borrow();
        let at = self.caret.get();
        let starts = line_starts(&text);
        let line = starts.iter().rposition(|&s| s <= at).unwrap_or(0);
        let column = clusters(&text[starts[line]..at]).count();
        let target = line as isize + lines;
        if target < 0 {
            return 0;
        }
        if target as usize >= starts.len() {
            return text.len();
        }
        let start = starts[target as usize];
        let end = text[start..].find('\n').map_or(text.len(), |i| start + i);
        let position = clusters(&text[start..end]).nth(column).map_or(end, |(i, _)| start + i);
        position
    }

    /// With word wrap, or right-to-left text around: the caret `rows` rows on
    /// screen up or down, nearest to its x. `None` without (or before a
    /// fresh layout).
    fn vertical_seen(&self, rows: isize) -> Option<(usize, Beside)> {
        if !self.multiline || self.stale.get() {
            return None;
        }
        let lines = self.lines.borrow();
        let row = self.row_of(&lines, self.caret.get());
        let target = row as isize + rows;
        let to = usize::try_from(target).ok().and_then(|to| lines.get(to));
        if !self.wrap.get() && [lines.get(row), to].into_iter().flatten().all(|l| l.stops.is_ltr()) {
            return None;
        }
        if target < 0 {
            return Some((0, Beside::default()));
        }
        let Some(line) = to else {
            return Some((self.text.borrow().len(), Beside::default()));
        };
        let x = lines.get(row)?.stops.x_of(self.caret.get(), self.side.get());
        // A wrapped row's last stop is the next row's first: leave it to that row.
        line.stops.at(x, !line.wrapped)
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

    /// The box drawn around the text: the widget minus the footer.
    pub(crate) fn frame(&self) -> Rect {
        let r = self.base.rect();
        Rect::new(r.origin(), Size::new(r.w, (r.h - self.footer.get()).max(0.0)))
    }

    /// Room taken left of the text by the icon.
    fn icon_room(&self) -> f32 {
        if self.icon.get().is_some() {
            ICON_SIZE + ICON_GAP
        } else {
            0.0
        }
    }

    /// Where the editable text goes.
    fn inner(&self) -> Rect {
        let r = self.frame();
        let (pad_x, pad_y) = self.pad.get();
        let (prefix, suffix) = self.affix_w.get();
        let lead = self.gutter.get() + self.icon_room() + prefix;
        Rect::new(
            Point::new(r.x + pad_x + lead, r.y + pad_y),
            Size::new(
                (r.w - 2.0 * pad_x - lead - suffix - self.inset_right.get()).max(0.0),
                (r.h - 2.0 * pad_y).max(0.0),
            ),
        )
    }

    /// Where the first line's text ends, in window coordinates (top of
    /// the line), e.g. to draw a completion after it. On its left, if it
    /// reads from right to left.
    pub(crate) fn text_end(&self) -> Point {
        let view = self.inner();
        let end = self.lines.borrow().first().map_or(0.0, |l| if l.stops.rtl { l.left() } else { l.stops.width });
        Point::new(self.text_x(view) + end, view.y - self.scroll.get().y)
    }

    /// The area the text is drawn in, in window coordinates.
    pub(crate) fn text_view(&self) -> Rect {
        self.inner()
    }

    /// Whether the first line reads from right to left.
    pub(crate) fn starts_rtl(&self) -> bool {
        self.lines.borrow().first().is_some_and(|l| l.stops.rtl)
    }

    /// x of the text's left end: the view, scrolled, and moved over for
    /// a short single line that is centered or right-aligned. One that reads
    /// from right to left starts on the right. (Those of a multi-line editor
    /// are moved in `layout`.)
    fn text_x(&self, view: Rect) -> f32 {
        let align = self.align.get().for_text(self.starts_rtl());
        let shift = if self.multiline { 0.0 } else { align.offset(view.w, self.content.get().w) };
        view.x - self.scroll.get().x + shift
    }

    pub(crate) fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let font_size = theme::current().font_size;
        let line_height = text.line_height(font_size);
        self.line_height.set(line_height);
        let footer = self.footer.get();
        let height = |rows: usize| rows as f32 * line_height + 2.0 * self.pad.get().1 + footer;
        let mut size = constraints.constrain(Size::new(self.width.get(), height(self.rows.get())));
        self.base.set_rect(Rect::new(origin, size));

        let affix = |s: &str| if s.is_empty() { 0.0 } else { text.measure(s, font_size).w + AFFIX_GAP };
        self.affix_w.set((affix(&self.prefix.borrow()), affix(&self.suffix.borrow())));

        let content = self.text.borrow();
        // Room for the widest line number (at least two digits).
        let gutter = if self.line_numbers.get() && self.multiline {
            let digits = (content.matches('\n').count() + 1).to_string().len().max(2);
            text.measure(&"0".repeat(digits), font_size).w + 2.0 * GUTTER_PAD
        } else {
            0.0
        };
        self.gutter.set(gutter);
        let wrap_width = (self.wrap.get() && self.multiline).then(|| (self.inner().w - CARET_WIDTH).max(1.0));

        // Measure every caret stop.
        let tab_w = text.measure(" ", font_size).w * self.tab_size.get() as f32;
        let mask_w = self.mask.get().map(|m| text.measure(m.encode_utf8(&mut [0; 4]), font_size).w);
        let mut lines = Vec::new();
        let mut start = 0;
        let mut widest = 0.0f32;
        for (line_no, line) in content.split('\n').enumerate() {
            let rows = if mask_w.is_none() && !clusters::is_plain(line) {
                let rtl = self.is_rtl(line);
                let whole = stops_of(text, line, start, font_size, tab_w, rtl);
                match wrap_width.filter(|w| whole.width > *w) {
                    Some(w) => wrap_stops(whole.flow(), line, start, w)
                        .iter()
                        .map(|row| {
                            let (from, to) = (row[0].0, row[row.len() - 1].0);
                            stops_of(text, &line[from - start..to - start], from, font_size, tab_w, rtl)
                        })
                        .collect(),
                    None => vec![whole],
                }
            } else {
                let mut x = 0.0;
                let mut stops = Vec::with_capacity(line.len() + 1);
                for (i, cluster) in clusters(line) {
                    stops.push((start + i, x));
                    x += match (mask_w, cluster) {
                        (Some(w), _) => w * cluster.chars().count() as f32,
                        (None, "\t") if tab_w > 0.0 => tab_w - x % tab_w,
                        _ => text.measure_plain(cluster, font_size),
                    };
                }
                stops.push((start + line.len(), x));
                match wrap_width {
                    Some(w) => wrap_stops(stops, line, start, w).into_iter().map(Stops::plain).collect(),
                    None => vec![Stops::plain(stops)],
                }
            };
            let count = rows.len();
            for (k, stops) in rows.into_iter().enumerate() {
                widest = widest.max(stops.width);
                lines.push(LineLayout { stops, line: line_no, first: k == 0, wrapped: k + 1 < count });
            }
            start += line.len() + 1;
        }
        if self.multiline {
            // Lines that read from right to left start on the right.
            let right = widest.max(self.inner().w - CARET_WIDTH);
            for line in lines.iter_mut().filter(|l| l.stops.rtl) {
                line.stops.shift(right - line.stops.width);
                widest = right;
            }
        }
        let caret = self.caret.get();
        let caret_row = self.row_of(&lines, caret);
        let caret_x = lines.get(caret_row).map_or(0.0, |l| l.stops.x_of(caret, self.side.get()));
        self.caret_row.set(caret_row);
        self.caret_at.set(Point::new(caret_x, caret_row as f32 * line_height));
        let rows = lines.len();
        *self.lines.borrow_mut() = lines;
        self.stale.set(false);
        *self.spans.borrow_mut() = match &*self.syntax.borrow() {
            Some(syntax) => syntax.highlight(&content),
            None => Vec::new(),
        };
        self.content.set(Size::new(widest + CARET_WIDTH, rows as f32 * line_height));

        // Grow with the text.
        if let (Some((min, max)), true) = (self.auto_grow.get(), self.multiline) {
            size = constraints.constrain(Size::new(size.w, height(rows.clamp(min, max))));
            self.base.set_rect(Rect::new(origin, size));
        }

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
        if self.enabled.get() {
            self.paint_enabled(canvas, focused);
        } else {
            canvas.with_opacity(DISABLED_OPACITY, |canvas| self.paint_enabled(canvas, false));
        }
    }

    fn paint_enabled(&self, canvas: &mut Canvas, focused: bool) {
        let t = theme::current();
        let rect = self.frame();
        let (edge, width) = match (self.error.get(), focused) {
            (true, focused) => (ERROR_COLOR, if focused { 1.5 } else { 1.0 }),
            (false, true) => (t.accent, 1.5),
            (false, false) => (t.border, 1.0),
        };
        canvas.fill_rounded_rect(rect, t.radius, edge);
        canvas.fill_rounded_rect(rect.inset(width), t.radius - width, t.surface);

        let view = self.inner();
        let line_height = self.line_height.get();
        let scroll = self.scroll.get();
        let content = self.text.borrow();
        let lines = self.lines.borrow();
        // Laid out for an older text (changed since): draw nothing until
        // the next layout rather than slice the text wrongly.
        if lines.last().map(|l| l.end()) != Some(content.len()) {
            return;
        }
        let caret_row = self.caret_row.get().min(lines.len().saturating_sub(1));
        let row_y = |row: usize| view.y + row as f32 * line_height - scroll.y;
        let visible = |row: usize| {
            let y = row_y(row);
            y + line_height >= view.y && y <= view.y + view.h
        };
        let x0 = self.text_x(view);

        // The icon, prefix and suffix around the text.
        if let Some(icon) = self.icon.get() {
            let area = Rect::new(
                Point::new(rect.x + self.pad.get().0, rect.y + (rect.h - ICON_SIZE) / 2.0),
                Size::new(ICON_SIZE, ICON_SIZE),
            );
            icons::draw(canvas, icon, area, t.text_dim);
        }
        let (prefix_w, _) = self.affix_w.get();
        let prefix = self.prefix.borrow();
        if !prefix.is_empty() {
            canvas.draw_text(&prefix, Point::new(view.x - prefix_w, view.y), t.font_size, t.text_dim);
        }
        let suffix = self.suffix.borrow();
        if !suffix.is_empty() {
            canvas.draw_text(&suffix, Point::new(view.x + view.w + AFFIX_GAP, view.y), t.font_size, t.text_dim);
        }

        // The text area, at full width (under the padding too), clipped to
        // the text's height.
        let band = Rect::new(
            Point::new(rect.x + width + self.gutter.get(), view.y),
            Size::new((rect.w - 2.0 * width - self.gutter.get()).max(0.0), view.h),
        );

        if self.line_numbers.get() && self.multiline {
            self.paint_gutter(canvas, rect, width, view, &lines, caret_row, &visible, &row_y);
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
                let rtl = self.align.get() == Align::Start && self.is_rtl(&placeholder);
                let room = if rtl { view.w - canvas.text().measure(&placeholder, t.font_size).w } else { 0.0 };
                canvas.draw_text(&placeholder, Point::new(view.x + room, view.y), t.font_size, t.text_dim);
            }
            if !selection.is_empty() {
                let alpha = if focused { SELECTION_ALPHA } else { SELECTION_ALPHA_UNFOCUSED };
                let color = Color { a: alpha, ..t.accent };
                // Room shown for a selected line break.
                let newline_w = (t.font_size * 0.35).round();
                for (row, layout) in lines.iter().enumerate() {
                    let (start, end) = (layout.start(), layout.end());
                    if selection.end < start || selection.start > end || !visible(row) {
                        continue;
                    }
                    let mut bands = layout.stops.bands(selection.start.max(start)..selection.end.min(end));
                    if selection.end > end && !layout.wrapped {
                        let left = layout.left();
                        let (line_break, joined) = if layout.stops.rtl {
                            ((left - newline_w, left), bands.first_mut().filter(|b| b.0 <= left))
                        } else {
                            let right = left + layout.stops.width;
                            ((right, right + newline_w), bands.last_mut().filter(|b| b.1 >= right))
                        };
                        match joined {
                            Some(band) => *band = (band.0.min(line_break.0), band.1.max(line_break.1)),
                            None => bands.push(line_break),
                        }
                    }
                    for (from, to) in bands {
                        let r = Rect::new(Point::new(x0 + from, row_y(row)), Size::new(to - from, line_height));
                        canvas.fill_rect(r, color);
                    }
                }
            }
            for (row, layout) in lines.iter().enumerate() {
                if !visible(row) {
                    continue;
                }
                let at = Point::new(x0, row_y(row));
                let Some(line) = content.get(layout.start()..layout.end()) else {
                    continue;
                };
                if self.show_whitespace.get() {
                    self.paint_whitespace(canvas, layout, line, at);
                }
                self.paint_line(canvas, layout, line, at);
            }
            if !focused || self.read_only.get() {
                self.blink.stop();
            } else if self.blink.shows(self.caret.get(), content.len()) {
                let c = self.caret_at.get();
                let caret =
                    Rect::new(Point::new(x0 + c.x, view.y + c.y - scroll.y), Size::new(CARET_WIDTH, line_height));
                canvas.fill_rect(caret, t.text);
            }
        });
    }

    /// Line numbers, right-aligned in the gutter; the caret's line brighter.
    /// A wrapped line is numbered on its first row only.
    #[allow(clippy::too_many_arguments)]
    fn paint_gutter(
        &self,
        canvas: &mut Canvas,
        rect: Rect,
        border: f32,
        view: Rect,
        lines: &[LineLayout],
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
        let caret_line = lines.get(caret_row).map(|l| l.line);
        canvas.with_clip(area, |canvas| {
            for (row, layout) in lines.iter().enumerate() {
                if !layout.first || !visible(row) {
                    continue;
                }
                let label = (layout.line + 1).to_string();
                let w = canvas.text().measure(&label, t.font_size).w;
                let color = if Some(layout.line) == caret_line { t.text } else { t.text_dim };
                let at = Point::new(x + gutter - GUTTER_PAD - w, row_y(row));
                canvas.draw_text(&label, at, t.font_size, color);
            }
        });
    }

    /// Draw one row's text at `at`, colored by `spans` where they cover it.
    fn paint_line(&self, canvas: &mut Canvas, layout: &LineLayout, line: &str, at: Point) {
        let theme = theme::current();
        let spans = self.spans.borrow();
        // Byte offset of this row in the whole text.
        let start = layout.start();
        let end = start + line.len();
        let draw = |canvas: &mut Canvas, from: usize, to: usize, color| {
            if from < to {
                self.draw_run(canvas, layout, &line[from - start..to - start], from, at, color);
            }
        };
        if self.mask.get().is_none() && (layout.stops.rtl || !clusters::is_plain(line)) {
            // Letters may join and change places across the spans: draw the
            // line whole, and color what comes out.
            let first = spans.partition_point(|(r, _)| r.end <= start);
            let own = spans[first..].iter().take_while(|(r, _)| r.start < end);
            let own: Vec<_> = own.map(|(r, kind)| (r.clone(), theme.syntax.color(*kind))).collect();
            let mut from = start;
            for part in line.split('\t') {
                let to = from + part.len();
                let within = own.iter().filter(|(r, _)| r.start < to && r.end > from);
                let colors: Vec<_> =
                    within.map(|(r, c)| (r.start.max(from) - from..r.end.min(to) - from, *c)).collect();
                let pos = Point::new(at.x + layout.stops.left(from..to), at.y);
                canvas.draw_line(part, Some(layout.stops.rtl), pos, theme.font_size, theme.text, &colors);
                from = to + 1;
            }
            return;
        }
        if spans.is_empty() || self.mask.get().is_some() {
            draw(canvas, start, end, theme.text);
            return;
        }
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

    /// Draw `s`, which starts at byte `from` of the text, on the row laid
    /// out as `layout` at `at`. Tabs are left as room (the layout made it);
    /// with a mask, every character is drawn as the mask.
    fn draw_run(&self, canvas: &mut Canvas, layout: &LineLayout, s: &str, from: usize, at: Point, color: Color) {
        let size = theme::current().font_size;
        if let Some(mask) = self.mask.get() {
            let hidden: String = std::iter::repeat_n(mask, s.chars().count()).collect();
            canvas.draw_text(&hidden, Point::new(at.x + layout.stops.x_of(from, Beside::Next), at.y), size, color);
            return;
        }
        let mut offset = 0;
        for part in s.split('\t') {
            if !part.is_empty() {
                let x = at.x + layout.stops.x_of(from + offset, Beside::Next);
                canvas.draw_text(part, Point::new(x, at.y), size, color);
            }
            offset += part.len() + 1;
        }
    }

    /// Faint marks for spaces (a dot) and tabs (a line) on one row.
    fn paint_whitespace(&self, canvas: &mut Canvas, layout: &LineLayout, line: &str, at: Point) {
        let t = theme::current();
        let h = self.line_height.get();
        let start = layout.start();
        for (i, x, right) in layout.stops.cells() {
            let w = right - x;
            match line[i - start..].chars().next() {
                Some(' ') => {
                    let dot =
                        Rect::new(Point::new(at.x + x + w / 2.0 - 1.0, at.y + h / 2.0 - 1.0), Size::new(2.0, 2.0));
                    canvas.fill_rect(dot, t.border);
                }
                Some('\t') => {
                    let y = at.y + h / 2.0;
                    let (a, b) = (Point::new(at.x + x + 2.0, y), Point::new(at.x + x + w - 2.0, y));
                    canvas.stroke_line(a, b, 1.0, t.border);
                    canvas.stroke_line(Point::new(b.x - 3.0, y - 3.0), b, 1.0, t.border);
                    canvas.stroke_line(Point::new(b.x - 3.0, y + 3.0), b, 1.0, t.border);
                }
                _ => {}
            }
        }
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
        match finger::scroll_axis(max.x > 0.0, max.y > 0.0) {
            Some(Axis::Vertical) => s.y = (s.y - delta).clamp(0.0, max.y),
            Some(Axis::Horizontal) => s.x = (s.x - delta).clamp(0.0, max.x),
            None => return false,
        }
        self.scroll.set(s);
        s != before
    }

    /// The caret stop nearest to `p` (window coordinates).
    fn stop_at(&self, p: Point) -> Option<(usize, Beside)> {
        let view = self.inner();
        let scroll = self.scroll.get();
        let lines = self.lines.borrow();
        let line_height = self.line_height.get().max(1.0);
        let row = ((p.y - view.y + scroll.y) / line_height).max(0.0) as usize;
        let line = lines.get(row.min(lines.len().saturating_sub(1)))?;
        let x = p.x - self.text_x(view);
        // A wrapped row's last stop belongs to the next row.
        line.stops.at(x, !line.wrapped)
    }

    /// Put the caret at the stop nearest to `p` (window coordinates),
    /// dropping any selection.
    pub(crate) fn place_caret(&self, p: Point) {
        if !self.enabled.get() {
            return;
        }
        self.follow_caret.set(true);
        self.history.borrow_mut().typing = false;
        if let Some((i, side)) = self.stop_at(p) {
            let before = (self.caret.get(), self.anchor.get());
            self.set_caret_and_anchor(i, i);
            self.side.set(side);
            if before != (i, i) {
                self.notify_select();
            }
        }
    }

    /// Move only the caret to `p`, so the selection runs from the anchor
    /// to there (a mouse drag, or Shift+click).
    pub(crate) fn extend_to(&self, p: Point) {
        self.follow_caret.set(true);
        if let Some((i, side)) = self.stop_at(p) {
            self.side.set(side);
            if i != self.caret.get() {
                self.caret.set(i);
                self.notify_select();
            }
        }
    }

    /// A click at `p`: places the caret; a second click selects the word
    /// there, a third the line. With Shift held, extends the selection.
    pub(crate) fn click(&self, p: Point) {
        if !self.enabled.get() {
            return;
        }
        let now = crate::ui::animation::now();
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

/// Where the caret can be in `row`, which starts at byte `start` of the text
/// and has marks, emoji or other scripts in it.
fn stops_of(text: &Text, row: &str, start: usize, size: f32, tab_w: f32, rtl: bool) -> Stops {
    // Each part between tabs, placed from the side reading starts on. For
    // now that is on the left; `from_right` turns it around.
    let from_right = |x: f32, w: f32, total: f32| if rtl { total - x - w } else { x };
    let mut spots = Vec::with_capacity(row.len());
    let (mut x, mut at) = (0.0, start);
    for (k, part) in row.split('\t').enumerate() {
        if k > 0 {
            let w = if tab_w > 0.0 { tab_w - x % tab_w } else { 0.0 };
            spots.push(Spot { at, x, w, rtl });
            x += w;
            at += 1;
        }
        if !part.is_empty() {
            let line = text.line(part, Some(rtl));
            spots.extend(line.spots.iter().map(|s| {
                let within = from_right(s.x, s.w, line.width);
                Spot { at: at + s.at, x: x + within * size, w: s.w * size, rtl: s.rtl }
            }));
            x += line.width * size;
            at += part.len();
        }
    }
    spots.iter_mut().for_each(|s| s.x = from_right(s.x, s.w, x));
    Stops::new(spots, at, x, rtl)
}

/// Split one line's caret stops into rows at most `width` wide, breaking
/// after a space where possible (else mid-word). `line` starts at byte
/// `start`. Each row's x restarts from 0; neighbors share the stop between
/// them.
fn wrap_stops(stops: Vec<(usize, f32)>, line: &str, start: usize, width: f32) -> Vec<Vec<(usize, f32)>> {
    let rebase = |part: &[(usize, f32)]| {
        let x0 = part[0].1;
        part.iter().map(|&(i, x)| (i, x - x0)).collect::<Vec<_>>()
    };
    let is_space = |k: usize| line[stops[k].0 - start..].starts_with(char::is_whitespace);
    let mut rows = Vec::new();
    let mut from = 0;
    // The stop just after the last space in this row.
    let mut after_space = None;
    for k in 1..stops.len() {
        // Character k-1 sticks out (spaces may hang over the edge).
        if stops[k].1 - stops[from].1 > width && k - 1 > from && !is_space(k - 1) {
            let cut = after_space.filter(|&s| s > from).unwrap_or(k - 1);
            rows.push(rebase(&stops[from..=cut]));
            from = cut;
            after_space = None;
        }
        if is_space(k - 1) {
            after_space = Some(k);
        }
    }
    rows.push(rebase(&stops[from..]));
    rows
}

/// Byte offset of every line's start.
fn line_starts(text: &str) -> Vec<usize> {
    std::iter::once(0).chain(text.match_indices('\n').map(|(i, _)| i + 1)).collect()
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

/// How many rows above and below the caret screen readers get of a long
/// text, in steps of this many.
const ACCESS_ROWS: usize = 500;

/// For screen readers.
impl Editor {
    /// The node of a text field: the owner adds what else there is.
    pub(crate) fn access_node(&self, role: AccessRole) -> AccessNode {
        let mut node = AccessNode::new(role)
            .placeholder(self.placeholder.borrow().clone())
            .text(self.access_text())
            .disabled(!self.is_enabled())
            .read_only(self.is_read_only())
            .invalid(self.error.get())
            .editable();
        if self.multiline {
            let (at, max) = (self.scroll.get(), self.max_scroll());
            node = node.scroll_y(at.y, max.y).scroll_x(at.x, max.x);
        }
        node
    }

    /// The bytes screen readers get, and the rows they are in: everything,
    /// unless the text is very long.
    fn access_part(&self) -> (Range<usize>, Range<usize>) {
        let (rows, len) = (self.lines.borrow(), self.text.borrow().len());
        if rows.len() <= 3 * ACCESS_ROWS {
            return (0..len, 0..rows.len());
        }
        let block = self.caret_row.get() / ACCESS_ROWS;
        let from = block.saturating_sub(1) * ACCESS_ROWS;
        let to = ((block + 2) * ACCESS_ROWS).min(rows.len());
        let end = rows.get(to).map_or(len, LineLayout::start);
        (rows[from].start()..end, from..to)
    }

    fn access_text(&self) -> AccessText {
        let text = self.text.borrow();
        let (caret, anchor) = (self.caret.get(), self.anchor.get());
        // A password never gets out, only how long it is.
        if self.secret.get() || self.mask.get().is_some() {
            let dot = self.mask.get().unwrap_or('•');
            let to = |at: usize| text[..at].chars().count() * dot.len_utf8();
            let dots = std::iter::repeat_n(dot, text.chars().count()).collect();
            return AccessText { text: dots, caret: to(caret), anchor: to(anchor), rows: Vec::new() };
        }
        let (bytes, shown) = self.access_part();
        // The text may have changed since the last layout.
        let Some(part) = text.get(bytes.clone()) else {
            return AccessText { text: text.clone(), caret, anchor, rows: Vec::new() };
        };
        let lines = self.lines.borrow();
        let (view, h) = (self.inner(), self.line_height.get());
        let (x, top) = (self.text_x(view), view.y - self.scroll.get().y);
        let rows = shown.clone().map(|i| {
            let end = if i + 1 < shown.end { lines[i + 1].start() } else { bytes.end };
            // Lines read from right to left stand at the right.
            let stops = &lines[i].stops;
            let left = stops.left(stops.start()..stops.end());
            let rect = Rect::new(Point::new(x + left, top + i as f32 * h), Size::new(stops.width, h));
            (lines[i].start() - bytes.start..end.max(lines[i].start()) - bytes.start, rect)
        });
        let within = |at: usize| at.clamp(bytes.start, bytes.end) - bytes.start;
        AccessText { text: part.to_string(), caret: within(caret), anchor: within(anchor), rows: rows.collect() }
    }

    /// Edits as if typed, and moves of the caret.
    pub(crate) fn access_action(&self, action: &AccessAction) -> bool {
        if !self.is_enabled() {
            return false;
        }
        match action {
            AccessAction::SetText(text) if !self.is_read_only() => {
                self.select_all();
                self.replace_selection(&self.insertable(text));
            }
            AccessAction::InsertText(text) if !self.is_read_only() => {
                self.replace_selection(&self.insertable(text));
            }
            AccessAction::Select { anchor, caret } => {
                let text = self.text.borrow();
                let to = |at: usize| match self.mask.get().or(self.secret.get().then_some('•')) {
                    Some(dot) => text.char_indices().nth(at / dot.len_utf8()).map_or(text.len(), |(i, _)| i),
                    None => self.access_part().0.start + at,
                };
                let (anchor, caret) = (to(*anchor), to(*caret));
                drop(text);
                self.history.borrow_mut().typing = false;
                self.set_caret_and_anchor(caret, anchor);
                self.follow_caret.set(true);
                self.notify_select();
            }
            _ => return false,
        }
        true
    }

    pub(crate) fn prefix_text(&self) -> String {
        self.prefix.borrow().clone()
    }

    pub(crate) fn suffix_text(&self) -> String {
        self.suffix.borrow().clone()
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

    use super::{Beside, Editor};
    use crate::ui::modifiers::{self, Modifiers};

    #[test]
    fn wrap_breaks_between_words() {
        let stops: Vec<(usize, f32)> = (0..=11).map(|i| (i, i as f32 * 10.0)).collect();
        // "hello world" plus the end: 11 characters, 10 wide each.
        let rows = super::wrap_stops(stops, "hello world", 0, 75.0);
        let ends: Vec<_> = rows.iter().map(|r| (r[0].0, r.last().unwrap().0)).collect();
        assert_eq!(ends, [(0, 6), (6, 11)]);
        assert_eq!(rows[1][0].1, 0.0, "x restarts on each row");
        // One long word breaks mid-word.
        let stops: Vec<(usize, f32)> = (0..=6).map(|i| (i, i as f32 * 10.0)).collect();
        let rows = super::wrap_stops(stops, "abcdef", 0, 25.0);
        assert_eq!(rows.len(), 3);
    }

    #[test]
    fn wrapped_rows_and_vertical_moves() {
        let Ok(font) = Text::load_default() else { return };
        let e = Editor::new(true, 3);
        e.set_wrap(true);
        e.set_width(120.0);
        e.set_text("one two three four five six seven eight nine ten".into());
        e.layout(&font, Point::ZERO, Constraints::loose(Size::new(400.0, 400.0)));
        let rows = e.lines.borrow().len();
        assert!(rows > 1, "the long line wraps");
        assert!(e.lines.borrow().iter().all(|l| l.line == 0));
        e.key(&Key::Down);
        assert!(e.caret() > 0 && e.caret() < e.text().len(), "Down moves one row, not to the end");
    }

    #[test]
    fn auto_grow_follows_the_rows() {
        let Ok(font) = Text::load_default() else { return };
        let e = Editor::new(true, 5);
        e.set_auto_grow(Some((2, 4)));
        let room = Constraints::loose(Size::new(400.0, 400.0));
        let h = |e: &Editor| e.layout(&font, Point::ZERO, room).h;
        let two = h(&e);
        e.set_text("a\nb\nc".into());
        let three = h(&e);
        e.set_text("a\nb\nc\nd\ne\nf".into());
        let four = h(&e);
        assert!(two < three && three < four);
        e.set_text("a\nb\nc\nd\ne\nf\ng".into());
        assert_eq!(h(&e), four, "stops growing at max");
    }

    #[test]
    fn tabs_indent_with_tab_characters() {
        let e = editor("x");
        e.set_use_tabs(true);
        e.key(&Key::Home);
        e.key(&Key::Tab);
        assert_eq!(e.text(), "\tx");
        e.key(&Key::End);
        e.key(&Key::Enter);
        assert_eq!(e.text(), "\tx\n\t", "new lines keep the tab indent");
    }

    #[test]
    fn filter_applies_to_typing_and_paste() {
        let e = Editor::new(false, 1);
        e.set_filter(Some(std::rc::Rc::new(|c: char| c.is_ascii_hexdigit())));
        e.key(&Key::Text("fx9".into()));
        clipboard::set("zz");
        e.key(&Key::Paste);
        assert_eq!(e.text(), "f9");
    }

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

    const LOGO: Modifiers = Modifiers { shift: false, ctrl: false, alt: false, logo: true };

    #[test]
    fn mac_keys_move_and_delete() {
        modifiers::with_mac_keys(true, || {
            let e = editor("one two\n  three four\nfive");
            let caret = |e: &Editor| e.caret.get();
            press(&e, Key::Up, LOGO);
            assert_eq!(caret(&e), 0);
            press(&e, Key::Right, ALT);
            assert_eq!(caret(&e), 4);
            press(&e, Key::Right, LOGO);
            assert_eq!(caret(&e), 7);
            press(&e, Key::Down, LOGO);
            assert_eq!(caret(&e), e.text().len());
            press(&e, Key::Up, NONE);
            press(&e, Key::Right, LOGO);
            press(&e, Key::Backspace, ALT);
            assert_eq!(e.text(), "one two\n  three \nfive");
            press(&e, Key::Left, Modifiers { shift: true, ..LOGO });
            assert_eq!(e.selected_text(), "three ");
            press(&e, Key::Right, LOGO);
            press(&e, Key::Backspace, LOGO);
            assert_eq!(e.text(), "one two\n\nfive");
            press(&e, Key::Backspace, LOGO);
            assert_eq!(e.text(), "one two\nfive", "nothing left in the line: the break before it");
            press(&e, Key::Up, LOGO);
            press(&e, Key::Delete, LOGO);
            assert_eq!(e.text(), "\nfive");
        });
    }

    #[test]
    fn mac_keys_are_only_for_macs() {
        modifiers::with_mac_keys(false, || {
            let e = editor("one two");
            press(&e, Key::End, NONE);
            press(&e, Key::Left, LOGO);
            assert_eq!(e.caret.get(), 4, "a word, not the line");
            press(&e, Key::Left, ALT);
            assert_eq!(e.caret.get(), 3, "a character");
        });
    }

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
    fn keyboard_edits_undo_with_the_typing() {
        let e = editor("");
        e.key(&text("t"));
        e.key(&text("eh"));
        assert_eq!(e.text(), "teh");
        // Corrected, as an on-screen keyboard does it.
        e.key(&Key::Edit(TextEdit { range: 1..3, text: "he ".into(), selection: 4..4 }));
        assert_eq!((e.text().as_str(), e.caret()), ("the ", 4));
        e.key(&Key::Edit(TextEdit { range: 4..4, text: String::new(), selection: 0..3 }));
        assert_eq!(e.selected_text(), "the");
        // Out of range or inside a character: clamped, never a panic.
        e.key(&Key::Edit(TextEdit { range: 90..99, text: "č".into(), selection: 5..5 }));
        assert_eq!((e.text().as_str(), e.caret()), ("the č", 4));
        e.set_read_only(true);
        e.key(&Key::Edit(TextEdit { range: 0..4, text: String::new(), selection: 0..0 }));
        assert_eq!(e.text(), "the č");
        assert!(e.text_input().is_none(), "no keyboard for a read-only text");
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
        let x = e.inner().x + e.lines.borrow()[0].stops.x_of(7, Beside::Next);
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

        type_keys(&tb, &[text("a"), Key::Left, Key::Right, Key::Backspace, Key::Backspace]);
        // "a" and the first Backspace change the text; moves and the
        // Backspace on empty text do not.
        assert_eq!(calls.get(), 2);
    }

    #[test]
    fn emoji_of_several_characters_act_as_one() {
        let text = Text::for_tests();
        let e = editor("a👍🏽🇷🇸b");
        e.layout(&text, Point::ZERO, Constraints::tight(Size::new(300.0, 100.0)));
        let ends = ["", "a", "a👍🏽", "a👍🏽🇷🇸", "a👍🏽🇷🇸b"].map(str::len);
        let stops: Vec<usize> = e.lines.borrow()[0].stops.list.iter().map(|s| s.0).collect();
        assert_eq!(stops, ends);
        for end in &ends[1..] {
            e.key(&Key::Right);
            assert_eq!(e.caret(), *end);
        }
        e.key(&Key::Left);
        e.key(&Key::Backspace);
        assert_eq!(e.text(), "a👍🏽b");
        e.key(&Key::Home);
        e.key(&Key::Right);
        e.key(&Key::Delete);
        assert_eq!(e.text(), "ab");
    }

    /// Text with other scripts, laid out 300 wide.
    #[cfg(feature = "shaping")]
    fn laid_out(s: &str, wrap: bool) -> (Text, Editor) {
        let (font, e) = (Text::for_tests(), editor(s));
        e.set_wrap(wrap);
        relayout(&font, &e);
        (font, e)
    }

    #[cfg(feature = "shaping")]
    fn relayout(font: &Text, e: &Editor) {
        e.layout(font, Point::ZERO, Constraints::tight(Size::new(300.0, 100.0)));
    }

    /// Press `key` until the caret stops, and return where on screen it was.
    #[cfg(feature = "shaping")]
    fn walk(font: &Text, e: &Editor, key: Key) -> Vec<Point> {
        let mut seen = vec![e.caret_at.get()];
        loop {
            e.key(&key);
            relayout(font, e);
            if e.caret_at.get() == seen[seen.len() - 1] {
                return seen;
            }
            seen.push(e.caret_at.get());
            assert!(seen.len() < 200, "goes around in circles");
        }
    }

    #[cfg(feature = "shaping")]
    #[test]
    fn arrows_follow_the_screen_in_mixed_text() {
        let (font, e) = laid_out("abc سلام 12 שלום def", false);
        let right = walk(&font, &e, Key::Right);
        assert_eq!(e.caret(), e.text().len());
        assert_eq!(right.len(), e.text().chars().count() + 1, "a stop for every letter");
        assert!(right.windows(2).all(|p| p[0].x < p[1].x), "always to the right: {right:?}");
        let left = walk(&font, &e, Key::Left);
        assert_eq!(e.caret(), 0);
        assert_eq!(left.iter().rev().copied().collect::<Vec<_>>(), right);
    }

    #[cfg(feature = "shaping")]
    #[test]
    fn arrows_go_through_wrapped_and_right_to_left_lines() {
        // Down the page is to the left here.
        let s = "السلام عليكم abc سلام سلام سلام سلام سلام سلام سلام (سلام) سلام سلام\nسلام";
        let (font, e) = laid_out(s, true);
        let rows = e.lines.borrow().len();
        assert!(rows > 2, "{rows}");
        let down = walk(&font, &e, Key::Left);
        assert_eq!(e.caret(), s.len());
        let order = |p: &[Point]| p[0].y < p[1].y || (p[0].y == p[1].y && p[0].x > p[1].x);
        assert!(down.windows(2).all(order), "{down:?}");
        assert_eq!(down[down.len() - 1].y, (rows - 1) as f32 * e.line_height.get());
        walk(&font, &e, Key::Right);
        assert_eq!(e.caret(), 0);
    }

    #[cfg(feature = "shaping")]
    #[test]
    fn right_to_left_lines_start_on_the_right() {
        let (_font, e) = laid_out("abc\nسلام\n\nשלום abc", false);
        let right = e.inner().w - super::CARET_WIDTH;
        let x = |line: usize, at: usize| e.lines.borrow()[line].stops.x_of(at, Beside::Next);
        assert_eq!((x(0, 0), x(1, 4), x(2, 13)), (0.0, right, 0.0));
        assert!((x(3, 14) - right).abs() < 0.01);
        e.set_selection(4..4);
        assert!(e.reads_rtl());
        // Up and down keep to the same place on screen.
        e.key(&Key::Up);
        assert_eq!(e.caret(), 3, "the end of abc is nearest");
        // Code always goes from left to right.
        e.set_syntax(Some(Syntax::rust()));
        relayout(&_font, &e);
        assert_eq!(e.lines.borrow()[1].left(), 0.0);
    }

    #[cfg(feature = "shaping")]
    #[test]
    fn one_line_boxes_follow_the_text() {
        let font = Text::for_tests();
        let e = Editor::new(false, 1);
        let start = |s: &str, align| {
            e.set_text(s.into());
            e.set_align(align);
            relayout(&font, &e);
            e.text_x(e.inner()) + e.caret_at.get().x - e.inner().x
        };
        let room = e.inner().w;
        assert_eq!(start("abc", Align::Start), 0.0);
        let room = room.max(e.inner().w);
        assert!((start("سلام", Align::Start) - (room - super::CARET_WIDTH)).abs() < 0.01);
        assert!((start("سلام", Align::End) - (room - super::CARET_WIDTH)).abs() < 0.01);
        assert!(start("سلام", Align::Center) < room / 2.0 + 60.0);
    }

    #[cfg(feature = "shaping")]
    #[test]
    fn a_selection_in_mixed_text_has_several_parts() {
        let (_font, e) = laid_out("abc سلام def", false);
        let lines = e.lines.borrow();
        // "bc سل": to the end of c, and the right half of the Arabic word.
        let bands = lines[0].stops.bands(1..8);
        assert_eq!(bands.len(), 2, "{bands:?}");
        assert_eq!(lines[0].stops.bands(0..e.text().len()).len(), 1);
        drop(lines);
        // Left and Right without Shift go to its ends as seen.
        e.set_selection(4..12);
        let edge = |right| {
            let (at, side) = e.selection_edge(4..12, right);
            e.lines.borrow()[0].stops.x_of(at, side)
        };
        assert!(edge(false) < edge(true));
    }

    #[cfg(feature = "shaping")]
    #[test]
    fn marks_and_conjuncts_go_as_one() {
        let (font, e) = laid_out("नमस्ते", false);
        assert_eq!(walk(&font, &e, Key::Right).len(), 4, "na, ma, ste");
        e.key(&Key::Backspace);
        assert_eq!(e.text(), "नम");
        e.set_text("e\u{301}a".into());
        e.key(&Key::Delete);
        assert_eq!(e.text(), "a");
        e.set_text("ที่นี้".into());
        e.key(&Key::Right);
        assert_eq!(e.caret(), "ที่".len());
    }

    #[cfg(feature = "shaping")]
    #[test]
    fn typing_right_to_left_keeps_the_caret_by_the_new_letter() {
        let font = Text::for_tests();
        let e = Editor::new(true, 3);
        for c in ["س", "ل", "ا", "م", " ", "1", "2"] {
            e.key(&text(c));
            relayout(&font, &e);
            let (caret, left) = (e.caret_at.get().x, e.lines.borrow()[0].left());
            // Numbers go from left to right in it.
            let number = e.text().trim_start_matches(|c: char| !c.is_ascii_digit()).to_string();
            let at = font.measure(&number, theme::current().font_size).w;
            assert!((caret - left - at).abs() < 0.01, "after {c:?}: {caret}, {left}");
        }
        e.key(&Key::Backspace);
        e.key(&Key::Backspace);
        e.key(&Key::Backspace);
        // Before the next layout only the text tells where Left goes.
        e.key(&text("ب"));
        e.key(&Key::Right);
        assert_eq!(e.caret(), "سلام".len());
        e.key(&Key::Left);
        assert_eq!(e.caret(), "سلامب".len());
    }

    #[cfg(feature = "shaping")]
    #[test]
    fn clicks_land_where_they_are_seen() {
        let (_font, e) = laid_out("abc سلام 12 def\tسلام", false);
        let (view, lines) = (e.inner(), e.lines.borrow());
        for (at, left, right) in lines[0].stops.cells() {
            // Either half of a letter leads to that side of it.
            for (x, edge) in [(left + 1.0, left), (right - 1.0, right)] {
                let (to, side) = e.stop_at(Point::new(view.x + x, view.y + 2.0)).unwrap();
                assert!((lines[0].stops.x_of(to, side) - edge).abs() < 1.1, "letter at {at}");
            }
        }
    }

    #[cfg(feature = "shaping")]
    #[test]
    fn spans_do_not_break_joined_letters() {
        let (font, e) = laid_out("f(); // سلام\nlet x = \"سلام\";", false);
        let paint = || {
            let mut pixels = vec![0; 300 * 100];
            e.paint(&mut Canvas::new(&mut pixels, 300, 100, 1.0, &font), false);
            pixels
        };
        let plain = paint();
        e.set_syntax(Some(Syntax::rust()));
        relayout(&font, &e);
        let colored = paint();
        assert_ne!(plain, colored);
        // The same letters in the same places, if in other colors.
        let surface = plain[50 * 300 + 150];
        let inked = |p: &[u32]| p.iter().map(|p| *p != surface).collect::<Vec<_>>();
        let different = inked(&plain).iter().zip(inked(&colored)).filter(|(a, b)| **a != *b).count();
        assert!(different < 10, "{different} pixels");
    }
}
