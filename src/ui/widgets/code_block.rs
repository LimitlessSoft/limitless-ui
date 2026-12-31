use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessAction, AccessNode, AccessRole, AccessText};
use crate::ui::clipboard;
use crate::ui::finger;
use crate::ui::icons::{self, Icon};
use crate::ui::syntax::{Span, Syntax};
use crate::ui::theme;
use crate::ui::timer::{self, Timer};
use crate::ui::widget::{Action, Constraints, Input, Widget, WidgetBase};
use crate::ui::widgets::{display_kit, Axis};

/// Space between the frame and the code.
const PAD_X: f32 = 12.0;
const PAD_Y: f32 = 10.0;
/// Space left and right of the line numbers.
const GUTTER_PAD: f32 = 10.0;
/// Space above and below the title in the header.
const HEADER_PAD: f32 = 6.0;
/// Size of the copy button, and of its icon inside.
const BUTTON: f32 = 24.0;
const BUTTON_ICON: f32 = 14.0;
/// How long the copy button shows a check mark after copying.
const COPIED_FOR: Duration = Duration::from_millis(1500);
/// Thickness of the scroll position bars.
const BAR: f32 = 3.0;
/// How strongly a highlighted line shows the accent color.
const HIGHLIGHT_ALPHA: u8 = 0x30;
/// Widest a code block grows when its container sets no limit.
const MAX_W: f32 = 640.0;
/// How strongly added/removed lines in diff mode show their color.
const DIFF_ALPHA: u8 = 0x2C;
/// Colors of added and removed lines in diff mode.
const ADDED: Color = Color::rgb(0x3FB950);
const REMOVED: Color = Color::rgb(0xF85149);

/// What a line of a diff is, from its first character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DiffLine {
    Added,
    Removed,
    /// `@@ ... @@`, `+++ file`, `--- file`.
    Header,
    Same,
}

fn diff_kind(line: &str) -> DiffLine {
    if line.starts_with("@@") || line.starts_with("+++") || line.starts_with("---") {
        DiffLine::Header
    } else if line.starts_with('+') {
        DiffLine::Added
    } else if line.starts_with('-') {
        DiffLine::Removed
    } else {
        DiffLine::Same
    }
}

/// One row on screen: a whole line, or a piece of a wrapped one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Row {
    /// Index of the line it belongs to.
    line: usize,
    /// Byte range in the code.
    start: usize,
    end: usize,
    /// The line's first row (shows the line number).
    first: bool,
}

type CopyFn = Box<dyn FnMut(&CodeBlock, String)>;

/// Read-only, syntax-colored code: optional line numbers, a header with a
/// title, a copy button, and highlighted lines. Taller or wider code than
/// fits scrolls with the mouse wheel (Shift+wheel sideways).
///
/// ```ignore
/// let code = CodeBlock::new("fn main() {\n    println!(\"hi\");\n}")
///     .syntax(Syntax::rust())
///     .title("main.rs")
///     .highlight_lines(&[2])
///     .max_rows(12);
/// code.on_copy(|_, text| clipboard::set(text));
/// ```
///
/// The copy button shows with `copy_button(true)` (it puts the code on the
/// [`clipboard`]) or once `on_copy` is set (which gets the code too).
///
/// `wrap(true)` breaks long lines to the width instead of scrolling
/// sideways (wrapped pieces get no line number). `diff(true)` shows a
/// unified diff: lines starting with `+` in green, `-` in red, and `@@`
/// headers dimmed.
///
/// ```ignore
/// let patch = CodeBlock::new("@@ -1,2 +1,2 @@\n-let x = 1;\n+let x = 2;")
///     .diff(true)
///     .copy_button(true);
/// ```
///
/// Cloning gives another handle to the same block, not a copy.
#[derive(Clone)]
pub struct CodeBlock(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    code: RefCell<String>,
    syntax: RefCell<Option<Syntax>>,
    title: RefCell<String>,
    line_numbers: Cell<bool>,
    /// Line numbers start counting here.
    first_line: Cell<usize>,
    /// Fixed width; `None` fits the longest line.
    width: Cell<Option<f32>>,
    /// Most lines shown before it scrolls; `None` shows them all.
    max_rows: Cell<Option<usize>>,
    /// Highlighted lines, as numbers shown in the gutter.
    highlights: RefCell<Vec<usize>>,
    on_copy: RefCell<Option<CopyFn>>,
    /// Show the copy button even without `on_copy`.
    copy_button: Cell<bool>,
    wrap: Cell<bool>,
    diff: Cell<bool>,
    /// Showing the check mark after a copy, until this timer ends.
    copied: RefCell<Option<Timer>>,

    /// Colored ranges of `code`, from `syntax`.
    spans: RefCell<Vec<Span>>,
    /// Byte range of every line in `code`.
    lines: RefCell<Vec<(usize, usize)>>,
    /// Rows on screen, from `layout` (one per line unless wrapping).
    rows: RefCell<Vec<Row>>,
    /// Widest line, measured at font size `measured_at` (NaN: measure again).
    widest: Cell<f32>,
    measured_at: Cell<f32>,

    // Filled in by `layout`:
    line_height: Cell<f32>,
    gutter_w: Cell<f32>,
    header_h: Cell<f32>,
    /// Where the code is drawn, without the gutter.
    view: Cell<Rect>,
    /// How far the code is scrolled.
    scroll: Cell<Point>,
}

impl CodeBlock {
    pub fn new(code: impl Into<String>) -> Self {
        let block = CodeBlock(Rc::new(Inner {
            base: WidgetBase::default(),
            code: RefCell::new(String::new()),
            syntax: RefCell::new(None),
            title: RefCell::new(String::new()),
            line_numbers: Cell::new(true),
            first_line: Cell::new(1),
            width: Cell::new(None),
            max_rows: Cell::new(None),
            highlights: RefCell::new(Vec::new()),
            on_copy: RefCell::new(None),
            copy_button: Cell::new(false),
            wrap: Cell::new(false),
            diff: Cell::new(false),
            copied: RefCell::new(None),
            spans: RefCell::new(Vec::new()),
            lines: RefCell::new(Vec::new()),
            rows: RefCell::new(Vec::new()),
            widest: Cell::new(0.0),
            measured_at: Cell::new(f32::NAN),
            line_height: Cell::new(0.0),
            gutter_w: Cell::new(0.0),
            header_h: Cell::new(0.0),
            view: Cell::new(Rect::default()),
            scroll: Cell::new(Point::ZERO),
        }));
        block.set_code(code);
        block
    }

    /// Color the code as `syntax` (`Syntax::rust()`, ...).
    pub fn syntax(self, syntax: Syntax) -> Self {
        self.set_syntax(Some(syntax));
        self
    }

    /// A header line above the code, e.g. a file name.
    pub fn title(self, title: impl Into<String>) -> Self {
        self.set_title(title);
        self
    }

    /// Show line numbers (default on).
    pub fn line_numbers(self, on: bool) -> Self {
        self.0.line_numbers.set(on);
        self
    }

    /// Number of the first line (default 1), for an excerpt of a file.
    pub fn first_line(self, n: usize) -> Self {
        self.0.first_line.set(n);
        self
    }

    /// Width in logical pixels; by default it fits the longest line.
    pub fn width(self, width: f32) -> Self {
        self.0.width.set(Some(width.max(0.0)));
        self
    }

    /// Show at most this many lines, scrolling the rest (default: all).
    pub fn max_rows(self, rows: usize) -> Self {
        self.0.max_rows.set(Some(rows.max(1)));
        self
    }

    /// Mark lines with the accent color, by their shown number.
    pub fn highlight_lines(self, lines: &[usize]) -> Self {
        self.set_highlights(lines);
        self
    }

    /// Show a copy button that puts the code on the clipboard.
    pub fn copy_button(self, on: bool) -> Self {
        self.0.copy_button.set(on);
        self
    }

    /// Break lines too long for the width instead of scrolling sideways.
    pub fn wrap(self, on: bool) -> Self {
        self.set_wrap(on);
        self
    }

    /// Show the code as a unified diff (`+` added, `-` removed lines).
    pub fn diff(self, on: bool) -> Self {
        self.0.diff.set(on);
        self
    }

    pub fn set_wrap(&self, on: bool) {
        self.0.wrap.set(on);
        self.0.scroll.set(Point::ZERO);
    }

    pub fn set_diff(&self, on: bool) {
        self.0.diff.set(on);
    }

    /// Change the number of the first line.
    pub fn set_first_line(&self, n: usize) {
        self.0.first_line.set(n);
    }

    /// How many lines of code there are.
    pub fn line_count(&self) -> usize {
        self.0.lines.borrow().len()
    }

    /// Scroll so line `number` (as shown in the gutter) is at the top, or
    /// as close as the code allows.
    pub fn scroll_to_line(&self, number: usize) {
        let line = number.saturating_sub(self.0.first_line.get());
        let row = self.0.rows.borrow().iter().position(|r| r.line >= line).unwrap_or(0);
        let s = self.0.scroll.get();
        self.0.scroll.set(Point::new(s.x, row as f32 * self.0.line_height.get()));
        self.clamp_scroll();
    }

    pub fn code(&self) -> String {
        self.0.code.borrow().clone()
    }

    /// Replace the code and scroll back to the top.
    pub fn set_code(&self, code: impl Into<String>) {
        let code: String = code.into().replace("\r\n", "\n").replace('\t', "    ");
        let mut lines = Vec::new();
        let mut start = 0;
        for line in code.split('\n') {
            lines.push((start, start + line.len()));
            start += line.len() + 1;
        }
        *self.0.lines.borrow_mut() = lines;
        *self.0.code.borrow_mut() = code;
        self.0.measured_at.set(f32::NAN);
        self.0.scroll.set(Point::ZERO);
        self.recolor();
    }

    /// Change the language; `None` turns coloring off.
    pub fn set_syntax(&self, syntax: Option<Syntax>) {
        *self.0.syntax.borrow_mut() = syntax;
        self.recolor();
    }

    /// Change the title; "" removes the header.
    pub fn set_title(&self, title: impl Into<String>) {
        *self.0.title.borrow_mut() = title.into();
    }

    pub fn set_line_numbers(&self, on: bool) {
        self.0.line_numbers.set(on);
    }

    /// Replace the highlighted lines (by shown number); `&[]` clears them.
    pub fn set_highlights(&self, lines: &[usize]) {
        let mut lines = lines.to_vec();
        lines.sort_unstable();
        lines.dedup();
        *self.0.highlights.borrow_mut() = lines;
    }

    /// Show the copy button; it calls `f` with the code, e.g. to put it on
    /// the clipboard.
    pub fn on_copy(&self, f: impl FnMut(&CodeBlock, String) + 'static) {
        *self.0.on_copy.borrow_mut() = Some(Box::new(f));
    }

    /// Run `on_copy` with the code, as the copy button does, and show a
    /// check mark on the button for a moment.
    pub fn copy(&self) {
        if self.0.copy_button.get() {
            clipboard::set(self.code());
        }
        let handler = self.0.on_copy.borrow_mut().take();
        if let Some(mut f) = handler {
            f(self, self.code());
            let mut slot = self.0.on_copy.borrow_mut();
            if slot.is_none() {
                *slot = Some(f);
            }
        } else if !self.0.copy_button.get() {
            return;
        }
        let weak: Weak<Inner> = Rc::downgrade(&self.0);
        let timer = timer::after(COPIED_FOR, move || {
            if let Some(inner) = weak.upgrade() {
                inner.copied.borrow_mut().take();
            }
        });
        if let Some(old) = self.0.copied.borrow_mut().replace(timer) {
            old.stop();
        }
    }

    /// Whether the copy button shows its check mark.
    fn just_copied(&self) -> bool {
        self.0.copied.borrow().as_ref().is_some_and(|t| !t.is_stopped())
    }

    fn recolor(&self) {
        let spans = match &*self.0.syntax.borrow() {
            Some(syntax) => syntax.highlight(&self.0.code.borrow()),
            None => Vec::new(),
        };
        *self.0.spans.borrow_mut() = spans;
    }

    /// Where the copy button is, if there is one.
    fn copy_rect(&self) -> Option<Rect> {
        if !self.has_copy() {
            return None;
        }
        let r = self.rect();
        let header = self.0.header_h.get();
        let y = if header > 0.0 { r.y + (header - BUTTON) / 2.0 } else { r.y + PAD_Y / 2.0 };
        Some(Rect::new(Point::new(r.x + r.w - BUTTON - PAD_X / 2.0, y), Size::new(BUTTON, BUTTON)))
    }

    fn has_copy(&self) -> bool {
        self.0.copy_button.get() || self.0.on_copy.borrow().is_some()
    }

    fn content_size(&self) -> Size {
        let rows = self.0.rows.borrow().len();
        let w = if self.0.wrap.get() { 0.0 } else { self.0.widest.get() };
        Size::new(w, rows as f32 * self.0.line_height.get())
    }

    /// Split the lines into rows, wrapping them to `width` if asked.
    fn make_rows(&self, text: &Text, font: f32, width: f32) {
        let code = self.0.code.borrow();
        let wrap = self.0.wrap.get() && width > 0.0;
        let mut rows = Vec::new();
        for (line, &(start, end)) in self.0.lines.borrow().iter().enumerate() {
            if !wrap || text.measure(&code[start..end], font).w <= width {
                rows.push(Row { line, start, end, first: true });
                continue;
            }
            for (i, (a, b)) in display_kit::wrap_ranges(text, &code[start..end], font, width).into_iter().enumerate() {
                rows.push(Row { line, start: start + a, end: start + b, first: i == 0 });
            }
        }
        *self.0.rows.borrow_mut() = rows;
    }

    fn max_scroll(&self) -> Point {
        let view = self.0.view.get();
        let content = self.content_size();
        Point::new((content.w - view.w).max(0.0), (content.h - view.h).max(0.0))
    }

    fn clamp_scroll(&self) {
        let max = self.max_scroll();
        let s = self.0.scroll.get();
        self.0.scroll.set(Point::new(s.x.clamp(0.0, max.x), s.y.clamp(0.0, max.y)));
    }

    /// Measure the widest line, unless already done at this font size.
    fn measure(&self, text: &Text, font: f32) {
        if self.0.measured_at.get() == font {
            return;
        }
        let code = self.0.code.borrow();
        let widest = self.0.lines.borrow().iter().map(|&(a, b)| text.measure(&code[a..b], font).w).fold(0.0, f32::max);
        self.0.widest.set(widest);
        self.0.measured_at.set(font);
    }

    /// Draw the bytes `start..end` with their top-left at `at`, colored
    /// by the spans.
    fn paint_line(&self, canvas: &mut Canvas, (start, end): (usize, usize), at: Point) {
        let t = theme::current();
        let code = self.0.code.borrow();
        let spans = self.0.spans.borrow();
        let mut x = at.x;
        let mut draw = |canvas: &mut Canvas, from: usize, to: usize, color: Color| {
            if from < to {
                let s = &code[from..to];
                canvas.draw_text(s, Point::new(x, at.y), t.font_size, color);
                x += canvas.text().measure(s, t.font_size).w;
            }
        };
        let mut pos = start;
        let first = spans.partition_point(|(r, _)| r.end <= start);
        for (range, kind) in &spans[first..] {
            if range.start >= end {
                break;
            }
            let (a, b) = (range.start.max(start), range.end.min(end));
            draw(canvas, pos, a, t.text);
            draw(canvas, a, b, t.syntax.color(*kind));
            pos = b;
        }
        draw(canvas, pos, end, t.text);
    }
}

impl Widget for CodeBlock {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let (at, max) = (self.0.scroll.get(), self.max_scroll());
        let mut node = AccessNode::new(AccessRole::Code)
            .name(self.0.title.borrow().clone())
            .text(AccessText { text: self.code(), ..AccessText::default() })
            .scroll_y(at.y, max.y)
            .scroll_x(at.x, max.x);
        if let Some(rect) = self.copy_rect() {
            let name = if self.just_copied() { "Copied" } else { "Copy" };
            node.push_part(0, AccessNode::new(AccessRole::Button).name(name).rect(rect).clickable());
        }
        Some(node)
    }

    fn access_action(&self, _part: Option<u64>, action: &AccessAction) -> bool {
        let AccessAction::Scroll(axis, by) = action else { return false };
        let at = self.0.scroll.get();
        self.0.scroll.set(match axis {
            Axis::Horizontal => Point::new(at.x + by, at.y),
            Axis::Vertical => Point::new(at.x, at.y + by),
        });
        self.clamp_scroll();
        true
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let font = theme::current().font_size;
        let line_h = text.line_height(font);
        self.0.line_height.set(line_h);
        self.measure(text, font);

        let rows = self.0.lines.borrow().len();
        let gutter_w = if self.0.line_numbers.get() {
            let last = self.0.first_line.get() + rows.saturating_sub(1);
            text.measure(&last.to_string(), font).w + 2.0 * GUTTER_PAD
        } else {
            0.0
        };
        self.0.gutter_w.set(gutter_w);
        let header_h =
            if self.0.title.borrow().is_empty() { 0.0 } else { (line_h + 2.0 * HEADER_PAD).max(BUTTON + HEADER_PAD) };
        self.0.header_h.set(header_h);

        // Leave room for the copy button when it floats over the code.
        let button_room = if header_h == 0.0 && self.has_copy() { BUTTON } else { 0.0 };
        let natural_w = self.0.width.get().unwrap_or_else(|| {
            let fit = gutter_w + 2.0 * PAD_X + self.0.widest.get() + button_room;
            let limit = if constraints.max.w.is_finite() { constraints.max.w } else { MAX_W };
            fit.min(limit)
        });
        let w = natural_w.min(constraints.max.w).max(constraints.min.w);
        self.make_rows(text, font, w - gutter_w - 2.0 * PAD_X - button_room);
        let rows = self.0.rows.borrow().len();
        let shown_rows = self.0.max_rows.get().map_or(rows, |m| rows.min(m)).max(1);
        let natural = Size::new(natural_w, header_h + shown_rows as f32 * line_h + 2.0 * PAD_Y);
        let size = constraints.constrain(natural);
        self.0.base.set_rect(Rect::new(origin, size));

        let x = origin.x + gutter_w + PAD_X;
        let y = origin.y + header_h + PAD_Y;
        self.0.view.set(Rect::new(
            Point::new(x, y),
            Size::new((origin.x + size.w - PAD_X - x).max(0.0), (origin.y + size.h - PAD_Y - y).max(0.0)),
        ));
        self.clamp_scroll();
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let r = self.rect();
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let t = theme::current();
        let radius = t.radius;
        let inner_radius = (radius - 1.0).max(0.0);
        canvas.fill_rounded_rect(r, radius, t.border);
        canvas.fill_rounded_rect(r.inset(1.0), inner_radius, t.surface);

        let line_h = self.0.line_height.get();
        let header_h = self.0.header_h.get();
        if header_h > 0.0 {
            let title = self.0.title.borrow();
            let header = Rect::new(r.origin(), Size::new(r.w, header_h));
            let title_clip =
                Rect::new(Point::new(r.x + PAD_X, r.y), Size::new((r.w - 2.0 * PAD_X - BUTTON).max(0.0), header_h));
            canvas.with_clip(title_clip, |canvas| {
                let y = r.y + (header_h - line_h) / 2.0;
                canvas.draw_text(&title, Point::new(r.x + PAD_X, y), t.font_size, t.text_dim);
            });
            let line = Rect::new(
                Point::new(header.x + 1.0, header.y + header_h - 1.0),
                Size::new((header.w - 2.0).max(0.0), 1.0),
            );
            canvas.fill_rect(line, t.border);
        }

        let view = self.0.view.get();
        let scroll = self.0.scroll.get();
        let gutter_w = self.0.gutter_w.get();
        // Rows between the header and the bottom edge, for highlights and numbers.
        let body = Rect::new(
            Point::new(r.x + 1.0, r.y + header_h),
            Size::new((r.w - 2.0).max(0.0), (r.h - header_h - 1.0).max(0.0)),
        );
        let rows = self.0.rows.borrow();
        let first_line = self.0.first_line.get();
        let first = ((scroll.y / line_h.max(1.0)) as usize).min(rows.len());
        let last = (((scroll.y + view.h) / line_h.max(1.0)).ceil() as usize + 1).min(rows.len());
        let highlights = self.0.highlights.borrow();
        let diff = self.0.diff.get();
        let code = self.0.code.borrow();
        let line_text = |line: usize| {
            let (a, b) = self.0.lines.borrow()[line];
            diff_kind(&code[a..b])
        };

        canvas.with_clip(body, |canvas| {
            for (i, row) in rows.iter().enumerate().take(last).skip(first) {
                let y = view.y + i as f32 * line_h - scroll.y;
                let number = first_line + row.line;
                let band = Rect::new(Point::new(body.x, y), Size::new(body.w, line_h));
                if diff {
                    match line_text(row.line) {
                        DiffLine::Added => canvas.fill_rect(band, Color { a: DIFF_ALPHA, ..ADDED }),
                        DiffLine::Removed => canvas.fill_rect(band, Color { a: DIFF_ALPHA, ..REMOVED }),
                        _ => {}
                    }
                }
                if highlights.binary_search(&number).is_ok() {
                    canvas.fill_rect(band, Color { a: HIGHLIGHT_ALPHA, ..t.accent });
                }
                if gutter_w > 0.0 && row.first {
                    let label = number.to_string();
                    let w = canvas.text().measure(&label, t.font_size).w;
                    let x = r.x + gutter_w - GUTTER_PAD - w;
                    canvas.draw_text(&label, Point::new(x, y), t.font_size, t.text_dim);
                }
            }
            if gutter_w > 0.0 {
                let edge = Rect::new(Point::new(r.x + gutter_w, body.y), Size::new(1.0, body.h));
                canvas.fill_rect(edge, t.border);
            }
        });

        let code_clip = Rect::new(
            Point::new(r.x + gutter_w + 1.0, body.y),
            Size::new((r.x + r.w - 1.0 - (r.x + gutter_w + 1.0)).max(0.0), body.h),
        );
        canvas.with_clip(code_clip, |canvas| {
            for (i, row) in rows.iter().enumerate().take(last).skip(first) {
                let y = view.y + i as f32 * line_h - scroll.y;
                let at = Point::new(view.x - scroll.x, y);
                let kind = if diff { line_text(row.line) } else { DiffLine::Same };
                match kind {
                    DiffLine::Same => self.paint_line(canvas, (row.start, row.end), at),
                    DiffLine::Header => canvas.draw_text(&code[row.start..row.end], at, t.font_size, t.text_dim),
                    DiffLine::Added | DiffLine::Removed => {
                        // The sign in the diff color, the rest as code.
                        let color = if kind == DiffLine::Added { ADDED } else { REMOVED };
                        let mut start = row.start;
                        let mut x = at.x;
                        if row.first && row.end > row.start {
                            canvas.draw_text(&code[start..start + 1], at, t.font_size, color);
                            x += canvas.text().measure(&code[start..start + 1], t.font_size).w;
                            start += 1;
                        }
                        self.paint_line(canvas, (start, row.end), Point::new(x, y));
                    }
                }
            }
        });
        drop(rows);
        drop(code);

        // Thin bars showing where the view is, when the code does not fit.
        let max = self.max_scroll();
        let content = self.content_size();
        let bar = Color { a: 0x80, ..t.text_dim };
        if max.y > 0.0 {
            let track = body.h - 4.0;
            let len = (track * view.h / content.h).max(16.0).min(track);
            let y = body.y + 2.0 + (track - len) * scroll.y / max.y;
            let thumb = Rect::new(Point::new(r.x + r.w - BAR - 2.0, y), Size::new(BAR, len));
            canvas.fill_rounded_rect(thumb, BAR / 2.0, bar);
        }
        if max.x > 0.0 {
            let track = code_clip.w - 4.0 - BAR;
            let len = (track * view.w / content.w).max(16.0).min(track);
            let x = code_clip.x + 2.0 + (track - len) * scroll.x / max.x;
            let thumb = Rect::new(Point::new(x, r.y + r.h - BAR - 2.0), Size::new(len, BAR));
            canvas.fill_rounded_rect(thumb, BAR / 2.0, bar);
        }

        if let Some(button) = self.copy_rect() {
            let over_block = input.mouse.is_some_and(|p| r.contains(p));
            let hover = input.mouse.is_some_and(|p| button.contains(p));
            let copied = self.just_copied();
            // Over the code, the button only shows while the pointer is on the block.
            if header_h > 0.0 || over_block || copied {
                let back = if hover { t.hover } else { t.border };
                canvas.fill_rounded_rect(button, radius.min(BUTTON / 2.0), back);
                let (icon, fg) =
                    if copied { (Icon::Check, t.text) } else { (Icon::Copy, if hover { t.text } else { t.text_dim }) };
                let pad = (BUTTON - BUTTON_ICON) / 2.0;
                icons::draw(canvas, icon, button.inset(pad), fg);
            }
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        if let Some(button) = self.copy_rect() {
            if button.contains(press) && button.contains(release) {
                let block = self.clone();
                out.push(Box::new(move || block.copy()));
            }
        }
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        if !self.rect().contains(at) {
            return false;
        }
        let before = self.0.scroll.get();
        let max = self.max_scroll();
        let mut s = before;
        match finger::scroll_axis(max.x > 0.0, max.y > 0.0) {
            Some(Axis::Vertical) => s.y -= delta,
            Some(Axis::Horizontal) => s.x -= delta,
            None => return false,
        }
        self.0.scroll.set(s);
        self.clamp_scroll();
        // At the end already: let a scrollable parent have the wheel.
        self.0.scroll.get() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lay_out(block: &CodeBlock, text: &Text, max: Size) -> Size {
        block.layout(text, Point::ZERO, Constraints::loose(max))
    }

    #[test]
    fn grows_with_the_code_up_to_max_rows() {
        let Ok(text) = Text::load_default() else { return };
        let code: String = (0..30).map(|i| format!("line {i}\n")).collect();
        let all = CodeBlock::new(code.clone());
        let few = CodeBlock::new(code).max_rows(5);
        let tall = lay_out(&all, &text, Size::new(800.0, 5000.0));
        let short = lay_out(&few, &text, Size::new(800.0, 5000.0));
        assert!(short.h < tall.h);
        assert!(few.max_scroll().y > 0.0);
        assert_eq!(all.max_scroll().y, 0.0);
    }

    #[test]
    fn wheel_scrolls_and_stops_at_the_ends() {
        let Ok(text) = Text::load_default() else { return };
        let code: String = (0..20).map(|i| format!("{i}\n")).collect();
        let block = CodeBlock::new(code).max_rows(3);
        lay_out(&block, &text, Size::new(400.0, 400.0));
        let inside = Point::new(10.0, 10.0);
        assert!(!block.scroll(inside, 10.0)); // already at the top
        assert!(block.scroll(inside, -10_000.0));
        assert_eq!(block.0.scroll.get().y, block.max_scroll().y);
        assert!(!block.scroll(Point::new(-5.0, -5.0), 10.0)); // outside
    }

    #[test]
    fn copy_button_hands_out_the_code() {
        let Ok(text) = Text::load_default() else { return };
        let block = CodeBlock::new("let x = 1;").title("main.rs");
        lay_out(&block, &text, Size::new(400.0, 400.0));
        assert!(block.copy_rect().is_none()); // no handler, no button

        let got = Rc::new(RefCell::new(String::new()));
        let g = got.clone();
        block.on_copy(move |_, code| *g.borrow_mut() = code);
        let b = block.copy_rect().unwrap();
        let mid = Point::new(b.x + b.w / 2.0, b.y + b.h / 2.0);
        let mut out = Vec::new();
        block.click(mid, mid, &mut out);
        for action in out {
            action();
        }
        assert_eq!(*got.borrow(), "let x = 1;");
        assert!(block.just_copied());
    }

    #[test]
    fn tabs_and_crlf_are_normalized() {
        let block = CodeBlock::new("a\r\n\tb");
        assert_eq!(block.code(), "a\n    b");
        assert_eq!(block.0.lines.borrow().len(), 2);
    }

    #[test]
    fn wrapping_makes_more_rows_and_no_sideways_scroll() {
        let Ok(text) = Text::load_default() else { return };
        let code = "let numbers = vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];\nok";
        let plain = CodeBlock::new(code).width(200.0);
        let wrapped = CodeBlock::new(code).width(200.0).wrap(true);
        let a = lay_out(&plain, &text, Size::new(800.0, 800.0));
        let b = lay_out(&wrapped, &text, Size::new(800.0, 800.0));
        assert!(plain.max_scroll().x > 0.0);
        assert_eq!(wrapped.max_scroll().x, 0.0);
        assert!(b.h > a.h);
        let rows = wrapped.0.rows.borrow();
        assert!(rows.len() > 2 && rows[0].first && !rows[1].first);
        assert_eq!(rows.last().unwrap().line, 1);
    }

    #[test]
    fn diff_lines_and_clipboard_copy() {
        assert_eq!(diff_kind("+added"), DiffLine::Added);
        assert_eq!(diff_kind("-gone"), DiffLine::Removed);
        assert_eq!(diff_kind("@@ -1 +1 @@"), DiffLine::Header);
        assert_eq!(diff_kind("--- a/x"), DiffLine::Header);
        assert_eq!(diff_kind(" same"), DiffLine::Same);

        let block = CodeBlock::new("fn x() {}").copy_button(true);
        assert!(block.has_copy());
        block.copy();
        assert_eq!(clipboard::get().as_deref(), Some("fn x() {}"));
        assert!(block.just_copied());
    }
}
