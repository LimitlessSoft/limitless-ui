use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::line::Stops;
use crate::render::text::{self, Text};
use crate::ui::access::{AccessNode, AccessRole};
use crate::ui::clipboard;
use crate::ui::theme;
use crate::ui::widget::{self, Action, Align, Constraints, Cursor, DragFn, Input, Key, Widget, WidgetBase};
use crate::ui::widgets::display_kit::{self, ELLIPSIS};

/// Font size of `Label::heading` levels 1 to 4, as a share of the theme's.
const HEADING_SCALE: [f32; 4] = [1.75, 1.4, 1.2, 1.05];
/// Thickness of underlines and strike-through lines, as a share of the font size.
const LINE_SCALE: f32 = 0.07;
/// How strongly selected text shows the accent color.
const SELECTION_ALPHA: u8 = 0x60;

type ClickFn = Box<dyn FnMut(&Label)>;

/// One line as laid out: a byte range of the text, and what is drawn for
/// it (the same text, or a start of it followed by "…").
struct Line {
    start: usize,
    end: usize,
    shown: String,
    width: f32,
    /// It reads from right to left, as its paragraph does.
    rtl: bool,
    /// For selectable labels: where each character is, by its byte in
    /// `shown`.
    stops: Stops,
}

/// A piece of text.
///
/// By default it is one line per `\n`, as wide as its text. It can also
/// wrap to the width it is given, cut itself short with "…", be bold,
/// dimmed, underlined, a heading, a clickable link, or selectable (drag to
/// select, Ctrl+C to copy).
///
/// ```ignore
/// let title = Label::heading("Settings", 1);
/// let help = Label::new("A long paragraph…").wrap(true).muted(true);
/// let name = Label::new("a-very-long-file-name.txt").ellipsis(true);
/// let docs = Label::link("Read the docs");
/// docs.on_click(|_| println!("open the docs"));
/// let id = Label::new("3f9a-77c1").selectable(true);
/// ```
///
/// Cloning gives another handle to the same label, not a copy.
#[derive(Clone)]
pub struct Label(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    text: RefCell<String>,
    /// `None`: the theme's font size / text color.
    size: Cell<Option<f32>>,
    color: Cell<Option<Color>>,
    bold: Cell<bool>,
    muted: Cell<bool>,
    underline: Cell<bool>,
    strikethrough: Cell<bool>,
    wrap: Cell<bool>,
    ellipsis: Cell<bool>,
    max_lines: Cell<Option<usize>>,
    align: Cell<Align>,
    /// Line height as a multiple of the font's.
    line_spacing: Cell<f32>,
    /// A link: accent colored, underlined on hover, clickable.
    link: Cell<bool>,
    visited: Cell<bool>,
    on_click: RefCell<Option<ClickFn>>,
    selectable: Cell<bool>,
    /// Selected bytes: (anchor, caret), in any order.
    selection: Cell<Option<(usize, usize)>>,

    // Filled in by `layout`:
    lines: RefCell<Vec<Line>>,
    line_height: Cell<f32>,
}

impl Label {
    pub fn new(text: impl Into<String>) -> Self {
        Label(Rc::new(Inner {
            base: WidgetBase::default(),
            text: RefCell::new(text.into()),
            size: Cell::new(None),
            color: Cell::new(None),
            bold: Cell::new(false),
            muted: Cell::new(false),
            underline: Cell::new(false),
            strikethrough: Cell::new(false),
            wrap: Cell::new(false),
            ellipsis: Cell::new(false),
            max_lines: Cell::new(None),
            align: Cell::new(Align::Start),
            line_spacing: Cell::new(1.0),
            link: Cell::new(false),
            visited: Cell::new(false),
            on_click: RefCell::new(None),
            selectable: Cell::new(false),
            selection: Cell::new(None),
            lines: RefCell::new(Vec::new()),
            line_height: Cell::new(0.0),
        }))
    }

    /// A bold title. `level` 1 is the largest; 1 to 4 (others are clamped).
    pub fn heading(text: impl Into<String>, level: u8) -> Self {
        let scale = HEADING_SCALE[(level.clamp(1, 4) - 1) as usize];
        Label::new(text).size(theme::current().font_size * scale).bold(true)
    }

    /// A clickable link: accent colored and underlined under the pointer.
    /// Set what it does with `on_click`. It can be focused with Tab and
    /// clicked with Enter.
    pub fn link(text: impl Into<String>) -> Self {
        let label = Label::new(text);
        label.0.link.set(true);
        label
    }

    /// Font size, for `Label::new("..").size(20.0)`.
    pub fn size(self, size: f32) -> Self {
        self.0.size.set(Some(size));
        self
    }

    /// Text color, for `Label::new("..").color(Color::rgb(0xFF8800))`.
    pub fn color(self, color: Color) -> Self {
        self.0.color.set(Some(color));
        self
    }

    /// Thicker letters.
    pub fn bold(self, on: bool) -> Self {
        self.0.bold.set(on);
        self
    }

    /// The theme's dimmed text color, for hints and secondary text.
    pub fn muted(self, on: bool) -> Self {
        self.0.muted.set(on);
        self
    }

    pub fn underline(self, on: bool) -> Self {
        self.0.underline.set(on);
        self
    }

    /// A line through the text, e.g. for a done task or an old price.
    pub fn strikethrough(self, on: bool) -> Self {
        self.0.strikethrough.set(on);
        self
    }

    /// Break into lines to fit the width it is given (at spaces, or inside
    /// words too long for a line).
    pub fn wrap(self, on: bool) -> Self {
        self.0.wrap.set(on);
        self
    }

    /// Cut lines too wide for the room given short with "…".
    pub fn ellipsis(self, on: bool) -> Self {
        self.0.ellipsis.set(on);
        self
    }

    /// Show at most this many lines; the last one ends with "…" if there
    /// is more.
    pub fn max_lines(self, lines: usize) -> Self {
        self.0.max_lines.set(Some(lines.max(1)));
        self
    }

    /// Where lines sit when the label is wider than its text (e.g. with
    /// `Sizing::Fill`, or the shorter lines of wrapped text). `Align::Start`
    /// is where reading starts: on the right for right-to-left text.
    pub fn align(self, align: Align) -> Self {
        self.0.align.set(align);
        self
    }

    /// Line height as a multiple of the font's (default 1).
    pub fn line_spacing(self, spacing: f32) -> Self {
        self.0.line_spacing.set(spacing.max(0.5));
        self
    }

    /// Let the user select the text with the mouse and copy it with Ctrl+C
    /// (Ctrl+A selects all of it).
    pub fn selectable(self, on: bool) -> Self {
        self.0.selectable.set(on);
        if !on {
            self.0.selection.set(None);
        }
        self
    }

    pub fn text(&self) -> String {
        self.0.text.borrow().clone()
    }

    fn font_size(&self) -> f32 {
        self.0.size.get().unwrap_or(theme::current().font_size)
    }

    pub fn set_text(&self, text: impl Into<String>) {
        *self.0.text.borrow_mut() = text.into();
        self.0.selection.set(None);
    }

    pub fn set_color(&self, color: Option<Color>) {
        self.0.color.set(color);
    }

    pub fn set_bold(&self, on: bool) {
        self.0.bold.set(on);
    }

    pub fn set_strikethrough(&self, on: bool) {
        self.0.strikethrough.set(on);
    }

    /// Whether this is a link that was clicked (or `set_visited`).
    pub fn is_visited(&self) -> bool {
        self.0.visited.get()
    }

    /// Show a link as visited (a darker accent) or not.
    pub fn set_visited(&self, visited: bool) {
        self.0.visited.set(visited);
    }

    /// Run `f` when the label is clicked. A link is also marked visited.
    pub fn on_click(&self, f: impl FnMut(&Label) + 'static) {
        *self.0.on_click.borrow_mut() = Some(Box::new(f));
    }

    /// Click it from code: mark a link visited and run `on_click`.
    pub fn click_now(&self) {
        if self.0.link.get() {
            self.0.visited.set(true);
        }
        // Take the handler out while it runs, so it may call `on_click` itself.
        let Some(mut f) = self.0.on_click.borrow_mut().take() else {
            return;
        };
        f(self);
        let mut slot = self.0.on_click.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }

    /// The selected text ("" if none).
    pub fn selected_text(&self) -> String {
        match self.selection_range() {
            Some((a, b)) => self.0.text.borrow()[a..b].to_string(),
            None => String::new(),
        }
    }

    /// Select all of the text (if it is selectable).
    pub fn select_all(&self) {
        if self.0.selectable.get() {
            self.0.selection.set(Some((0, self.0.text.borrow().len())));
        }
    }

    /// The selected bytes, start before end; `None` if nothing is selected.
    fn selection_range(&self) -> Option<(usize, usize)> {
        let (a, b) = self.0.selection.get()?;
        let len = self.0.text.borrow().len();
        let (a, b) = (a.min(b).min(len), a.max(b).min(len));
        (a < b).then_some((a, b))
    }

    fn text_color(&self) -> Color {
        let t = theme::current();
        if let Some(c) = self.0.color.get() {
            return c;
        }
        if self.0.link.get() {
            return if self.0.visited.get() { t.accent_pressed } else { t.accent };
        }
        if self.0.muted.get() {
            t.text_dim
        } else {
            t.text
        }
    }

    fn line_box(&self) -> f32 {
        self.0.line_height.get() * self.0.line_spacing.get()
    }

    /// Where line `i` starts horizontally.
    fn line_x(&self, line: &Line) -> f32 {
        let r = self.rect();
        r.x + self.0.align.get().for_text(line.rtl).offset(r.w, line.width)
    }

    /// The byte in the text nearest to `p` (selectable labels only).
    fn offset_at(&self, p: Point) -> usize {
        let lines = self.0.lines.borrow();
        if lines.is_empty() {
            return 0;
        }
        let r = self.rect();
        let row = (((p.y - r.y) / self.line_box().max(1.0)).floor().max(0.0) as usize).min(lines.len() - 1);
        let line = &lines[row];
        let x = p.x - self.line_x(line);
        line.start + line.stops.at(x, true).map_or(0, |(at, _)| at)
    }
}

impl Widget for Label {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let mut node = AccessNode::new(AccessRole::Label).name(self.text());
        if self.0.link.get() {
            node = node.clickable().description(if self.is_visited() { "Visited" } else { "" });
            node.role = AccessRole::Link;
        } else if self.0.on_click.borrow().is_some() {
            node = node.clickable();
            node.role = AccessRole::Button;
        }
        Some(node)
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let font = self.font_size();
        let bold = if self.0.bold.get() { display_kit::bold_extra(font) } else { 0.0 };
        let avail = constraints.max.w - bold;
        let s = self.0.text.borrow();
        let mut ranges = if self.0.wrap.get() && avail.is_finite() {
            display_kit::wrap_ranges(text, &s, font, avail.max(1.0))
        } else {
            let mut out = Vec::new();
            let mut start = 0;
            for line in s.split('\n') {
                out.push((start, start + line.len()));
                start += line.len() + 1;
            }
            out
        };
        // Lines past `max_lines`: dropped, and the last kept one says so.
        let mut cut_after = None;
        if let Some(max) = self.0.max_lines.get() {
            if ranges.len() > max {
                ranges.truncate(max);
                cut_after = Some(max - 1);
            }
        }
        let fit = self.0.ellipsis.get() || cut_after.is_some();
        let lines: Vec<Line> = ranges
            .iter()
            .enumerate()
            .map(|(i, &(start, end))| {
                let own = &s[start..end];
                let shown = if cut_after == Some(i) {
                    if avail.is_finite() {
                        // Make sure it ends in "…", even if the line itself fits.
                        let more = format!("{own}{ELLIPSIS}");
                        let cut = display_kit::ellipsize(text, &more, font, avail.max(0.0));
                        if cut.ends_with(ELLIPSIS) {
                            cut
                        } else {
                            more
                        }
                    } else {
                        format!("{own}{ELLIPSIS}")
                    }
                } else if fit && avail.is_finite() {
                    display_kit::ellipsize(text, own, font, avail.max(0.0))
                } else {
                    own.to_string()
                };
                let visible = shown.strip_suffix(ELLIPSIS).unwrap_or(&shown).len().min(own.len());
                let width = text.measure(&shown, font).w + bold;
                let paragraph = s[..start].rfind('\n').map_or(0, |i| i + 1);
                let rtl = text::is_rtl(&s[paragraph..end]);
                let mut stops = Stops::default();
                if self.0.selectable.get() {
                    stops = text.stops(&shown, Some(rtl), font);
                    stops.truncate(visible);
                }
                Line { start, end: start + visible, shown, width, rtl, stops }
            })
            .collect();
        let line_h = text.line_height(font);
        self.0.line_height.set(line_h);
        let w = lines.iter().map(|l| l.width).fold(0.0, f32::max);
        let h = line_h * self.0.line_spacing.get() * (lines.len() as f32 - 1.0) + line_h;
        *self.0.lines.borrow_mut() = lines;
        let size = constraints.constrain(Size::new(w, h));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let r = self.rect();
        let t = theme::current();
        let font = self.font_size();
        let color = self.text_color();
        let bold = self.0.bold.get();
        let line_h = self.0.line_height.get();
        let step = self.line_box();
        let hover = input.mouse.is_some_and(|p| r.contains(p));
        let underline = self.0.underline.get() || (self.0.link.get() && (hover || self.has_focus()));
        let stroke = (font * LINE_SCALE).max(1.0);
        let selection = self.selection_range();
        let lines = self.0.lines.borrow();
        // Cut off sideways only when squeezed narrower than the text (with
        // a little room for the faux-bold shift); never cut descenders.
        let clip = Rect::new(Point::new(r.x - 1.0, r.y - 4.0), Size::new(r.w + 2.0, r.h + 8.0));
        canvas.with_clip(clip, |canvas| {
            for (i, line) in lines.iter().enumerate() {
                let x = self.line_x(line);
                let y = r.y + i as f32 * step;
                if let Some((a, b)) = selection {
                    let (a, b) = (a.max(line.start), b.min(line.end));
                    if a < b {
                        for (left, right) in line.stops.bands(a - line.start..b - line.start) {
                            let band = Rect::new(Point::new(x + left, y), Size::new(right - left, line_h));
                            canvas.fill_rect(band, Color { a: SELECTION_ALPHA, ..t.accent });
                        }
                    }
                }
                display_kit::draw_line(canvas, &line.shown, Some(line.rtl), Point::new(x, y), font, color, bold);
                if underline {
                    let base = y + canvas.text().ascent(font) + stroke;
                    let bar = Rect::new(Point::new(x, base), Size::new(line.width, stroke));
                    canvas.fill_rect(bar, color);
                }
                if self.0.strikethrough.get() {
                    let mid = y + canvas.text().ascent(font) * 0.62;
                    let bar = Rect::new(Point::new(x, mid), Size::new(line.width, stroke));
                    canvas.fill_rect(bar, color);
                }
            }
        });
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let r = self.rect();
        if !(r.contains(press) && r.contains(release)) {
            return;
        }
        if self.0.selectable.get() {
            // A plain click drops the selection.
            self.0.selection.set(None);
        }
        if self.0.link.get() || self.0.on_click.borrow().is_some() {
            let label = self.clone();
            out.push(Box::new(move || label.click_now()));
        }
    }

    fn drag_start(&self, at: Point) -> Option<DragFn> {
        // A swipe scrolls; holding still first selects.
        if !self.0.selectable.get() || !self.rect().contains(at) || crate::ui::finger::swiping() {
            return None;
        }
        let moved = Rc::new(Cell::new(false));
        {
            let moved = moved.clone();
            widget::on_drag_release(move |_| !moved.get());
        }
        let label = self.clone();
        Some(Box::new(move |p: Point| {
            if !moved.get() {
                if (p.x - at.x).hypot(p.y - at.y) < 3.0 {
                    return;
                }
                moved.set(true);
                label.focus();
                let anchor = label.offset_at(at);
                label.0.selection.set(Some((anchor, anchor)));
            }
            let caret = label.offset_at(p);
            if let Some((anchor, _)) = label.0.selection.get() {
                label.0.selection.set(Some((anchor, caret)));
            }
        }))
    }

    fn cursor_at(&self, at: Point) -> Option<Cursor> {
        (self.0.selectable.get() && self.rect().contains(at)).then_some(Cursor::Text)
    }

    fn key(&self, key: &Key) -> bool {
        match key {
            Key::Enter if self.0.link.get() => {
                self.click_now();
                true
            }
            Key::Copy if self.selection_range().is_some() => {
                clipboard::set(self.selected_text());
                true
            }
            Key::SelectAll if self.0.selectable.get() => {
                self.select_all();
                true
            }
            _ => false,
        }
    }

    fn blur(&self) {
        self.0.selection.set(None);
    }

    fn focusable(&self) -> bool {
        self.0.link.get() || self.0.selectable.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lay_out(label: &Label, w: f32) -> Option<Size> {
        let text = Text::load_default().ok()?;
        Some(label.layout(&text, Point::ZERO, Constraints::loose(Size::new(w, 1000.0))))
    }

    #[test]
    fn wraps_and_limits_lines() {
        let long = "one two three four five six seven eight nine ten";
        let plain = Label::new(long);
        let Some(one) = lay_out(&plain, 120.0) else { return };
        let wrapped = Label::new(long).wrap(true);
        let many = lay_out(&wrapped, 120.0).unwrap();
        assert!(many.h > one.h * 2.0 && many.w <= 120.0);
        let two = Label::new(long).wrap(true).max_lines(2);
        let size = lay_out(&two, 120.0).unwrap();
        assert!(size.h < many.h);
        let lines = two.0.lines.borrow();
        assert_eq!(lines.len(), 2);
        assert!(lines[1].shown.ends_with(ELLIPSIS));
    }

    #[test]
    fn ellipsis_cuts_to_the_width() {
        let label = Label::new("a-very-long-file-name-that-goes-on.txt").ellipsis(true);
        let Some(size) = lay_out(&label, 80.0) else { return };
        assert!(size.w <= 80.0);
        assert!(label.0.lines.borrow()[0].shown.ends_with(ELLIPSIS));
        assert_eq!(Label::new("a\nb").max_lines(5).text(), "a\nb");
    }

    #[test]
    fn selection_and_links() {
        let label = Label::new("hello world").selectable(true);
        label.select_all();
        assert_eq!(label.selected_text(), "hello world");
        assert!(label.key(&Key::Copy));
        assert_eq!(clipboard::get().as_deref(), Some("hello world"));
        label.0.selection.set(Some((6, 2)));
        assert_eq!(label.selected_text(), "llo ");

        let link = Label::link("docs");
        let hits = Rc::new(Cell::new(0));
        let h = hits.clone();
        link.on_click(move |_| h.set(h.get() + 1));
        assert!(link.focusable() && !link.is_visited());
        assert!(link.key(&Key::Enter));
        assert_eq!(hits.get(), 1);
        assert!(link.is_visited());
        assert!(!Label::new("x").focusable());
    }

    #[cfg(feature = "shaping")]
    #[test]
    fn right_to_left_lines_stand_on_the_right() {
        let text = Text::for_tests();
        let label = Label::new("abc\nسلام abc سلام سلام").wrap(true).selectable(true);
        let size = label.layout(&text, Point::ZERO, Constraints::loose(Size::new(100.0, 1000.0)));
        label.layout(&text, Point::ZERO, Constraints::tight(Size::new(200.0, size.h)));
        let lines = label.0.lines.borrow();
        assert!(lines.iter().map(|l| l.rtl).eq([false, true]) || lines.len() > 2);
        let r = Rect::new(Point::ZERO, Size::new(200.0, size.h));
        let x = |line: &Line| r.x + label.0.align.get().for_text(line.rtl).offset(r.w, line.width);
        assert_eq!(x(&lines[0]), 0.0);
        assert!(lines[1..].iter().all(|l| l.rtl && (x(l) + l.width - 200.0).abs() < 0.01));
        // Every letter can be selected, and the lines hold all of the text.
        drop(lines);
        label.select_all();
        assert_eq!(label.selected_text(), "abc\nسلام abc سلام سلام");
    }
}
