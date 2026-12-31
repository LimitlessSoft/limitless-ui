//! What `ListView`, `Table` and `TreeView` share: fixed-height rows that
//! scroll (wheel and scrollbars), drawing only the rows in view, and a
//! selection that follows clicks (with Ctrl/Shift) and arrow keys.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::clusters;
use crate::render::line::{Beside, Stops};
use crate::render::text::{self, Text};
use crate::ui::access::{AccessAction, AccessNode};
use crate::ui::animation::FrameClock;
use crate::ui::caret::Blink;
use crate::ui::finger;
use crate::ui::modifiers::{self, Modifiers};
use crate::ui::theme;
use crate::ui::widget::{Constraints, DragFn, Input, Key, Sizing};
use crate::ui::widgets::{Axis, CheckState};

/// Space left and right of a row's text.
pub(super) const PAD_X: f32 = 8.0;
/// Space above and below a row's text.
pub(super) const PAD_Y: f32 = 4.0;
/// Width of the frame drawn around the rows.
pub(super) const BORDER: f32 = 1.0;
/// Thickness of a scrollbar, and the shortest its thumb gets.
const BAR: f32 = 10.0;
const THUMB_MIN: f32 = 20.0;
/// Two clicks on the same row within this time are a double-click.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// Rows shown when there is no height to fill.
const NATURAL_ROWS: f32 = 8.0;

/// Whether one row or several can be selected at once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SelectionMode {
    /// One row at a time.
    #[default]
    Single,
    /// Any number: Ctrl+click toggles a row, Shift+click and Shift+arrows
    /// select a range.
    Multiple,
}

/// Height of one row with the theme's font.
pub(super) fn row_height(text: &Text) -> f32 {
    text.line_height(theme::current().font_size) + 2.0 * PAD_Y
}

/// Size from `width`/`height` sizing, falling back to `natural` when told
/// to fill an unbounded space.
pub(super) fn size(c: Constraints, width: Sizing, height: Sizing, natural: Size) -> Size {
    let pick = |sizing: Sizing, max: f32, natural: f32| match sizing {
        Sizing::Fill if max.is_finite() => max,
        Sizing::Fixed(v) => v,
        _ => natural,
    };
    c.constrain(Size::new(pick(width, c.max.w, natural.w), pick(height, c.max.h, natural.h)))
}

/// Natural height for `row_h` rows plus `extra` (e.g. a header).
pub(super) fn natural_height(row_h: f32, extra: f32) -> f32 {
    NATURAL_ROWS * row_h + extra + 2.0 * BORDER
}

/// Width to leave for a vertical scrollbar.
pub(super) const SCROLLBAR: f32 = BAR;

pub(super) fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(Point::new(x, y), Size::new(w.max(0.0), h.max(0.0)))
}

/// Run the handler in `slot`, taken out while it runs so it may replace itself.
pub(super) fn fire<F: ?Sized>(slot: &RefCell<Option<Box<F>>>, call: impl FnOnce(&mut F)) {
    let Some(mut f) = slot.borrow_mut().take() else {
        return;
    };
    call(&mut f);
    let mut slot = slot.borrow_mut();
    if slot.is_none() {
        *slot = Some(f);
    }
}

/// Which rows are selected, by position. Also tracks the cursor (the row
/// the keyboard moves from) and the anchor (where a Shift range starts).
#[derive(Default)]
pub(super) struct Selection {
    mode: Cell<SelectionMode>,
    set: RefCell<BTreeSet<usize>>,
    anchor: Cell<Option<usize>>,
    cursor: Cell<Option<usize>>,
}

impl Selection {
    fn multi(&self) -> bool {
        self.mode.get() == SelectionMode::Multiple
    }

    /// Switch modes; going to `Single` keeps only the cursor row.
    pub fn set_mode(&self, mode: SelectionMode) {
        self.mode.set(mode);
        if mode == SelectionMode::Single {
            let keep = self.cursor.get().filter(|i| self.contains(*i));
            let keep = keep.or_else(|| self.set.borrow().first().copied());
            self.replace(keep.into_iter().collect());
        }
    }

    fn replace(&self, new: BTreeSet<usize>) -> bool {
        let changed = *self.set.borrow() != new;
        *self.set.borrow_mut() = new;
        changed
    }

    pub fn contains(&self, i: usize) -> bool {
        self.set.borrow().contains(&i)
    }

    /// Selected positions, in order.
    pub fn indices(&self) -> Vec<usize> {
        self.set.borrow().iter().copied().collect()
    }

    /// The row the keyboard moves from: the last one clicked or moved to.
    pub fn cursor(&self) -> Option<usize> {
        self.cursor.get()
    }

    /// The row clicked with modifiers `m`. Returns whether the selection changed.
    pub fn click(&self, i: usize, m: Modifiers) -> bool {
        self.cursor.set(Some(i));
        if self.multi() && m.shift {
            let a = self.anchor.get().unwrap_or(i);
            let range: BTreeSet<usize> = (a.min(i)..=a.max(i)).collect();
            let new = if m.command() { self.set.borrow().union(&range).copied().collect() } else { range };
            return self.replace(new);
        }
        self.anchor.set(Some(i));
        if self.multi() && m.command() {
            let mut set = self.set.borrow_mut();
            if !set.remove(&i) {
                set.insert(i);
            }
            return true;
        }
        self.replace(BTreeSet::from([i]))
    }

    /// The keyboard moved to `i`; `extend` (Shift held) selects the range
    /// from the anchor in multiple mode.
    pub fn move_to(&self, i: usize, extend: bool) -> bool {
        let m = Modifiers { shift: extend, ..Modifiers::default() };
        self.click(i, m)
    }

    /// Select exactly `indices` (only the first in single mode).
    pub fn select(&self, indices: impl IntoIterator<Item = usize>) -> bool {
        let mut new: BTreeSet<usize> = indices.into_iter().collect();
        if !self.multi() {
            new = new.first().copied().into_iter().collect();
        }
        let first = new.first().copied();
        self.cursor.set(first);
        self.anchor.set(first);
        self.replace(new)
    }

    /// Select the rows in `0..len` that `ok` says yes to, keeping the
    /// cursor (multiple mode only).
    pub fn select_all_where(&self, len: usize, ok: impl Fn(usize) -> bool) -> bool {
        if !self.multi() {
            return false;
        }
        if self.anchor.get().is_none() {
            self.anchor.set(Some(0));
        }
        self.replace((0..len).filter(|&i| ok(i)).collect())
    }

    pub fn clear(&self) -> bool {
        self.cursor.set(None);
        self.anchor.set(None);
        self.replace(BTreeSet::new())
    }

    /// Move every position through `f`, dropping those it maps to `None`.
    pub fn remap(&self, f: impl Fn(usize) -> Option<usize>) -> bool {
        self.cursor.set(self.cursor.get().and_then(&f));
        self.anchor.set(self.anchor.get().and_then(&f));
        let new = self.set.borrow().iter().filter_map(|&i| f(i)).collect();
        self.replace(new)
    }
}

/// The scrolling rows inside a list-like widget. Cloning gives another
/// handle to the same state (so drags can hold on to it).
#[derive(Clone, Default)]
pub(super) struct Rows(Rc<State>);

#[derive(Default)]
struct State {
    /// Where rows and scrollbars go.
    area: Cell<Rect>,
    /// Where rows show: `area` minus the scrollbars.
    view: Cell<Rect>,
    row_h: Cell<f32>,
    len: Cell<usize>,
    /// Width of the rows' content; wider than the view adds a horizontal bar.
    content_w: Cell<f32>,
    scroll_x: Cell<f32>,
    scroll_y: Cell<f32>,
    /// Scroll this row into view on the next layout.
    reveal: Cell<Option<usize>>,
    last_click: Cell<Option<(Instant, usize)>>,
    sel: Selection,
    /// The first rows stay in place at the top while the rest scroll.
    frozen: Cell<usize>,
    /// Every other row gets a slightly different background.
    striped: Cell<bool>,
    /// Don't highlight the row under the pointer.
    no_hover: Cell<bool>,
}

impl Rows {
    pub fn sel(&self) -> &Selection {
        &self.0.sel
    }

    pub fn len(&self) -> usize {
        self.0.len.get()
    }

    /// The number of rows changed: drops selected rows past the end.
    pub fn set_len(&self, len: usize) {
        self.0.len.set(len);
        self.0.sel.remap(|i| (i < len).then_some(i));
    }

    pub fn row_h(&self) -> f32 {
        self.0.row_h.get()
    }

    pub fn view(&self) -> Rect {
        self.0.view.get()
    }

    pub fn scroll_x(&self) -> f32 {
        self.0.scroll_x.get()
    }

    pub fn scroll_y(&self) -> f32 {
        self.0.scroll_y.get()
    }

    /// Keep the first `n` rows in place at the top while the rest scroll.
    pub fn set_frozen(&self, n: usize) {
        self.0.frozen.set(n);
    }

    /// How many rows stay in place at the top (never more than there are).
    pub fn frozen(&self) -> usize {
        self.0.frozen.get().min(self.len())
    }

    /// Give every other row a slightly different background.
    pub fn set_striped(&self, striped: bool) {
        self.0.striped.set(striped);
    }

    /// Whether the row under the pointer is highlighted (default true).
    pub fn set_hover(&self, hover: bool) {
        self.0.no_hover.set(!hover);
    }

    /// Height of the frozen rows at the top of the view.
    fn frozen_h(&self) -> f32 {
        (self.frozen() as f32 * self.row_h()).min(self.view().h)
    }

    /// Place the rows (and any scrollbars they need) in `area`.
    pub fn layout(&self, area: Rect, row_h: f32, len: usize, content_w: f32) {
        let s = &self.0;
        s.area.set(area);
        s.row_h.set(row_h);
        s.content_w.set(content_w);
        self.set_len(len);
        let content_h = len as f32 * row_h;
        let mut vbar = content_h > area.h;
        let hbar = content_w > area.w - if vbar { BAR } else { 0.0 };
        if hbar && !vbar {
            vbar = content_h > area.h - BAR;
        }
        let w = area.w - if vbar { BAR } else { 0.0 };
        let h = area.h - if hbar { BAR } else { 0.0 };
        s.view.set(rect(area.x, area.y, w, h));
        if let Some(i) = s.reveal.take().filter(|&i| i >= self.frozen()) {
            let top = (i - self.frozen()) as f32 * row_h;
            let view_h = self.view().h;
            let y = s.scroll_y.get();
            if top < y {
                s.scroll_y.set(top);
            } else if top + row_h > y + view_h {
                s.scroll_y.set(top + row_h - view_h);
            }
        }
        self.clamp();
    }

    fn max_y(&self) -> f32 {
        (self.len() as f32 * self.row_h() - self.view().h).max(0.0)
    }

    fn max_x(&self) -> f32 {
        (self.0.content_w.get() - self.view().w).max(0.0)
    }

    fn clamp(&self) {
        let s = &self.0;
        s.scroll_y.set(s.scroll_y.get().clamp(0.0, self.max_y()));
        s.scroll_x.set(s.scroll_x.get().clamp(0.0, self.max_x()));
    }

    /// Scroll row `i` into view on the next layout.
    pub fn reveal(&self, i: usize) {
        self.0.reveal.set(Some(i));
    }

    /// Scroll sideways just enough to show content `left..right` (measured
    /// from the content's left edge). Uses the last layout's view.
    pub fn reveal_x(&self, left: f32, right: f32) {
        let s = &self.0;
        let w = self.view().w;
        let x = s.scroll_x.get();
        let x = if right - left > w || left < x {
            left
        } else if right > x + w {
            right - w
        } else {
            x
        };
        s.scroll_x.set(x.clamp(0.0, self.max_x()));
    }

    /// The row at `p`, if `p` is over one.
    pub fn row_at(&self, p: Point) -> Option<usize> {
        let view = self.view();
        if !view.contains(p) || self.row_h() <= 0.0 {
            return None;
        }
        let frozen = self.frozen();
        if p.y < view.y + self.frozen_h() {
            let i = ((p.y - view.y) / self.row_h()) as usize;
            return (i < frozen).then_some(i);
        }
        let i = ((p.y - view.y + self.scroll_y()) / self.row_h()) as usize;
        (i >= frozen && i < self.len()).then_some(i)
    }

    /// The scrolling rows at least partly in view: the only ones drawn
    /// (besides the frozen ones).
    pub fn visible(&self) -> Range<usize> {
        let h = self.row_h();
        if h <= 0.0 {
            return 0..0;
        }
        let y = self.scroll_y();
        let first = (y / h) as usize + self.frozen();
        let last = ((y + self.view().h) / h).ceil() as usize;
        first.min(self.len())..last.min(self.len())
    }

    /// Where row `i` is drawn (it may be outside the view). Spans the
    /// content width, shifted by the horizontal scroll.
    pub fn row_rect(&self, i: usize) -> Rect {
        let view = self.view();
        let h = self.row_h();
        let w = self.0.content_w.get().max(view.w);
        let scroll = if i < self.frozen() { 0.0 } else { self.scroll_y() };
        rect(view.x - self.scroll_x(), view.y + i as f32 * h - scroll, w, h)
    }

    /// The wheel turned by `delta` (positive: up); Shift scrolls sideways.
    /// Returns whether anything moved.
    pub fn wheel(&self, delta: f32) -> bool {
        let s = &self.0;
        let (cell, max) = match finger::scroll_axis(self.max_x() > 0.0, true) {
            Some(Axis::Vertical) => (&s.scroll_y, self.max_y()),
            Some(Axis::Horizontal) => (&s.scroll_x, self.max_x()),
            None => return false,
        };
        let old = cell.get();
        cell.set((old - delta).clamp(0.0, max));
        cell.get() != old
    }

    fn vbar(&self) -> Option<Rect> {
        let (area, view) = (self.0.area.get(), self.view());
        (view.w < area.w).then(|| rect(view.x + view.w, area.y, BAR, view.h))
    }

    fn hbar(&self) -> Option<Rect> {
        let (area, view) = (self.0.area.get(), self.view());
        (view.h < area.h).then(|| rect(area.x, view.y + view.h, view.w, BAR))
    }

    /// Start and length of a thumb along a track.
    fn thumb(track: (f32, f32), view: f32, content: f32, scroll: f32) -> (f32, f32) {
        let (start, len) = track;
        let thumb = (len * view / content.max(1.0)).max(THUMB_MIN).min(len);
        let max = (content - view).max(1.0);
        (start + (len - thumb) * (scroll / max).clamp(0.0, 1.0), thumb)
    }

    fn vthumb(&self, bar: Rect) -> Rect {
        let content = self.len() as f32 * self.row_h();
        let (y, h) = Self::thumb((bar.y, bar.h), self.view().h, content, self.scroll_y());
        rect(bar.x + 2.0, y, bar.w - 4.0, h)
    }

    fn hthumb(&self, bar: Rect) -> Rect {
        let content = self.0.content_w.get();
        let (x, w) = Self::thumb((bar.x, bar.w), self.view().w, content, self.scroll_x());
        rect(x, bar.y + 2.0, w, bar.h - 4.0)
    }

    /// A press on a scrollbar: the thumb follows the pointer. A press beside
    /// the thumb first jumps it there.
    pub fn drag_start(&self, at: Point) -> Option<DragFn> {
        let vertical = if self.vbar().is_some_and(|r| r.contains(at)) {
            true
        } else if self.hbar().is_some_and(|r| r.contains(at)) {
            false
        } else {
            return None;
        };
        let pick = move |p: Point| if vertical { p.y } else { p.x };
        let (bar, thumb) = if vertical {
            let bar = self.vbar()?;
            (bar, self.vthumb(bar))
        } else {
            let bar = self.hbar()?;
            (bar, self.hthumb(bar))
        };
        let (track_start, track_len, thumb_start, thumb_len) =
            if vertical { (bar.y, bar.h, thumb.y, thumb.h) } else { (bar.x, bar.w, thumb.x, thumb.w) };
        let grab = if thumb.contains(at) { pick(at) - thumb_start } else { thumb_len / 2.0 };
        let rows = self.clone();
        let follow = move |p: Point| {
            let room = (track_len - thumb_len).max(1.0);
            let t = ((pick(p) - grab - track_start) / room).clamp(0.0, 1.0);
            let (cell, max) =
                if vertical { (&rows.0.scroll_y, rows.max_y()) } else { (&rows.0.scroll_x, rows.max_x()) };
            cell.set(t * max);
        };
        follow(at);
        Some(Box::new(follow))
    }

    /// Record a click on row `i`; true if it completes a double-click.
    pub fn double_click(&self, i: usize) -> bool {
        let now = crate::ui::animation::now();
        let last = self.0.last_click.get();
        if last.is_some_and(|(t, j)| j == i && now.duration_since(t) < DOUBLE_CLICK) {
            self.0.last_click.set(None);
            return true;
        }
        self.0.last_click.set(Some((now, i)));
        false
    }

    /// Up/Down/PageUp/PageDown/Home/End move the cursor (Shift extends in
    /// multiple mode); Ctrl+A selects every row in multiple mode. Returns
    /// `Some(selection changed)` if the key was one of those.
    pub fn key(&self, key: &Key) -> Option<bool> {
        self.key_where(key, |_| true)
    }

    /// Like `key`, but only rows `ok` says yes to can be moved to or
    /// selected (e.g. not section headers): a move that lands on another
    /// row goes on past it.
    pub fn key_where(&self, key: &Key, ok: impl Fn(usize) -> bool) -> Option<bool> {
        let len = self.len();
        if len == 0 {
            return None;
        }
        let cursor = self.sel().cursor().map(|c| c.min(len - 1));
        let (to, forward) = match key {
            Key::Up => (cursor.map_or(0, |c| c.saturating_sub(1)), cursor.is_none()),
            Key::Down => (cursor.map_or(0, |c| (c + 1).min(len - 1)), true),
            Key::PageUp => (cursor.map_or(0, |c| c.saturating_sub(self.page())), cursor.is_none()),
            Key::PageDown => (cursor.map_or(0, |c| (c + self.page()).min(len - 1)), true),
            Key::Home => (0, true),
            Key::End => (len - 1, false),
            Key::SelectAll if self.sel().multi() => {
                return Some(self.sel().select_all_where(len, &ok));
            }
            _ => return None,
        };
        let ahead = |from: usize| -> Option<usize> {
            if forward {
                (from..len).find(|&i| ok(i))
            } else {
                (0..=from).rev().find(|&i| ok(i))
            }
        };
        let behind = |from: usize| -> Option<usize> {
            if forward {
                (0..from).rev().find(|&i| ok(i))
            } else {
                (from + 1..len).find(|&i| ok(i))
            }
        };
        match ahead(to).or_else(|| behind(to)) {
            Some(to) => self.go_to(to),
            None => Some(false),
        }
    }

    /// Rows PageUp/PageDown move: one view's worth, less one, at least one.
    pub fn page(&self) -> usize {
        let h = self.row_h();
        if h <= 0.0 {
            return 1;
        }
        ((self.view().h / h).floor() as usize).saturating_sub(1).max(1)
    }

    /// Move the cursor to `i` as an arrow key would.
    pub fn go_to(&self, i: usize) -> Option<bool> {
        self.reveal(i);
        Some(self.sel().move_to(i, modifiers::current().shift))
    }

    /// The gap between rows nearest `p`, from 0 (above the first row) to
    /// `len` (below the last): where a dragged row would be dropped.
    pub fn gap_at(&self, p: Point) -> usize {
        let h = self.row_h();
        if h <= 0.0 {
            return 0;
        }
        let y = (p.y - self.view().y + self.scroll_y()) / h;
        (y.round().max(0.0) as usize).min(self.len())
    }

    /// While dragging, scroll a little when `p` is near the top or bottom
    /// edge of the view. Returns whether anything moved.
    pub fn edge_scroll(&self, p: Point) -> bool {
        let view = self.view();
        let h = self.row_h();
        let dy = if p.y < view.y + h / 2.0 {
            -h / 2.0
        } else if p.y > view.y + view.h - h / 2.0 {
            h / 2.0
        } else {
            return false;
        };
        let old = self.scroll_y();
        self.0.scroll_y.set((old + dy).clamp(0.0, self.max_y()));
        self.scroll_y() != old
    }

    /// A line across the view at gap `gap` (see `gap_at`), where a dragged
    /// row would land.
    pub fn paint_drop_line(&self, canvas: &mut Canvas, gap: usize, indent: f32) {
        let t = theme::current();
        let view = self.view();
        let y = self.row_rect(gap).y;
        canvas.with_clip(view, |canvas| {
            canvas.fill_rect(rect(view.x + indent, y - 1.0, view.w - indent, 2.0), t.accent);
            let dot = rect(view.x + indent, y - 3.0, 6.0, 6.0);
            canvas.fill_rounded_rect(dot, 3.0, t.accent);
        });
    }

    /// `message` in the middle of the view, dimmed: shown when there are
    /// no rows.
    pub fn paint_empty(&self, canvas: &mut Canvas, message: &str) {
        if message.is_empty() {
            return;
        }
        let t = theme::current();
        let view = self.view();
        let size = canvas.text().measure(message, t.font_size);
        let at = Point::new(view.x + (view.w - size.w).max(0.0) / 2.0, view.y + (view.h - size.h) / 2.0);
        canvas.with_clip(view, |canvas| canvas.draw_text(message, at, t.font_size, t.text_dim));
    }

    /// The border and background behind the rows.
    pub fn paint_frame(&self, canvas: &mut Canvas, outer: Rect, focused: bool) {
        let t = theme::current();
        let edge = if focused { t.accent } else { t.border };
        canvas.fill_rounded_rect(outer, t.radius, edge);
        canvas.fill_rounded_rect(outer.inset(BORDER), t.radius - BORDER, t.surface);
    }

    /// Draw the rows in view: each one's background (selected, hovered,
    /// striped), then `draw(canvas, index, row rect, text color)` for its
    /// content. Frozen rows are drawn last, over the scrolling ones.
    pub fn paint(
        &self,
        canvas: &mut Canvas,
        input: &Input,
        focused: bool,
        mut draw: impl FnMut(&mut Canvas, usize, Rect, Color),
    ) {
        let t = theme::current();
        let view = self.view();
        let hover = input.mouse.and_then(|p| self.row_at(p)).filter(|_| !self.0.no_hover.get());
        let cursor = self.sel().cursor();
        let outline = focused && self.sel().multi();
        let stripe = self.0.striped.get().then(|| mix(t.surface, t.border, 0.45));
        let frozen_h = self.frozen_h();
        let scrolling = rect(view.x, view.y + frozen_h, view.w, view.h - frozen_h);
        let bands = [(scrolling, self.visible()), (rect(view.x, view.y, view.w, frozen_h), 0..self.frozen())];
        for (band, range) in bands {
            canvas.with_clip(band, |canvas| {
                for i in range {
                    let r = self.row_rect(i);
                    let selected = self.sel().contains(i);
                    let (bg, fg) = if selected && focused {
                        (Some(t.accent), t.on_accent)
                    } else if selected {
                        (Some(t.hover), t.text)
                    } else if hover == Some(i) {
                        (Some(t.border), t.text)
                    } else {
                        (stripe.filter(|_| i % 2 == 1), t.text)
                    };
                    if let Some(bg) = bg {
                        canvas.fill_rect(r, bg);
                    }
                    if outline && cursor == Some(i) {
                        // A thin frame shows where the keyboard is.
                        let c = if selected { t.on_accent } else { t.accent };
                        let line = |canvas: &mut Canvas, r: Rect| canvas.fill_rect(r, c);
                        line(canvas, rect(view.x, r.y, view.w, 1.0));
                        line(canvas, rect(view.x, r.y + r.h - 1.0, view.w, 1.0));
                        line(canvas, rect(view.x, r.y, 1.0, r.h));
                        line(canvas, rect(view.x + view.w - 1.0, r.y, 1.0, r.h));
                    }
                    draw(canvas, i, r, fg);
                }
            });
        }
        self.paint_scrollbars(canvas, input);
    }

    fn paint_scrollbars(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let held = |bar: Rect| {
            input.mouse.is_some_and(|p| bar.contains(p)) || input.pressed_at.is_some_and(|p| bar.contains(p))
        };
        if let Some(bar) = self.vbar() {
            let c = if held(bar) { t.text_dim } else { t.hover };
            let thumb = self.vthumb(bar);
            canvas.fill_rounded_rect(thumb, thumb.w / 2.0, c);
        }
        if let Some(bar) = self.hbar() {
            let c = if held(bar) { t.text_dim } else { t.hover };
            let thumb = self.hthumb(bar);
            canvas.fill_rounded_rect(thumb, thumb.h / 2.0, c);
        }
    }
}

/// `a` moved `k` (0 to 1) of the way toward `b`.
pub(super) fn mix(a: Color, b: Color, k: f32) -> Color {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k).round() as u8;
    Color { r: m(a.r, b.r), g: m(a.g, b.g), b: m(a.b, b.b), a: m(a.a, b.a) }
}

/// The check box state for a plain checked/unchecked flag.
pub(super) fn check_state(checked: bool) -> CheckState {
    if checked {
        CheckState::Checked
    } else {
        CheckState::Unchecked
    }
}

/// Beside of the check box drawn in rows.
pub(super) const CHECK: f32 = 14.0;
/// Space between the parts of a row: check box, icon, text.
pub(super) const GAP: f32 = 6.0;

/// A small check box in `area`, styled like `Checkbox`.
pub(super) fn paint_check(canvas: &mut Canvas, area: Rect, state: CheckState) {
    let t = theme::current();
    let radius = (t.radius / 2.0).min(CHECK / 4.0);
    canvas.fill_rounded_rect(area, radius, t.text_dim);
    if state == CheckState::Unchecked {
        canvas.fill_rounded_rect(area.inset(1.0), radius - 1.0, t.background);
        return;
    }
    canvas.fill_rounded_rect(area, radius, t.switch_on);
    let mark = area.inset(CHECK * 0.2);
    if state == CheckState::Indeterminate {
        let h = (CHECK * 0.14).max(1.5);
        let dash = rect(mark.x, mark.y + (mark.h - h) / 2.0, mark.w, h);
        canvas.fill_rounded_rect(dash, h / 2.0, t.switch_knob_on);
    } else {
        crate::ui::icons::draw(canvas, crate::ui::icons::Icon::Check, mark, t.switch_knob_on);
    }
}

/// Where `needle` first appears in `hay`, ignoring case, as a byte range
/// of `hay`. `None` for an empty needle.
pub(super) fn find_ci(hay: &str, needle: &str) -> Option<Range<usize>> {
    let needle: Vec<char> = needle.chars().flat_map(char::to_lowercase).collect();
    if needle.is_empty() {
        return None;
    }
    let chars: Vec<(usize, char)> = hay.char_indices().collect();
    for start in 0..chars.len() {
        let mut k = 0;
        for &(at, c) in &chars[start..] {
            for lc in c.to_lowercase() {
                if k < needle.len() && lc == needle[k] {
                    k += 1;
                } else if k < needle.len() {
                    k = usize::MAX;
                    break;
                }
            }
            if k == usize::MAX {
                break;
            }
            if k == needle.len() {
                return Some(chars[start].0..at + c.len_utf8());
            }
        }
    }
    None
}

/// Draw `s` at `at`, with the part in `mark` (a byte range, see `find_ci`)
/// on a tinted background: a filter match.
pub(super) fn draw_marked(
    canvas: &mut Canvas,
    s: &str,
    at: Point,
    size: f32,
    color: Color,
    mark: Option<Range<usize>>,
) {
    if let Some(m) = mark.filter(|m| m.end <= s.len()) {
        let t = theme::current();
        let text = canvas.text();
        let bands = text.stops(s, None, size).bands(m);
        let h = text.line_height(size);
        let tint = Color { a: 110, ..t.accent };
        for (left, right) in bands {
            canvas.fill_rounded_rect(rect(at.x + left - 1.0, at.y, right - left + 2.0, h), 3.0, tint);
        }
    }
    canvas.draw_text(s, at, size, color);
}

/// Typing quickly jumps to the next row starting with the typed text.
const TYPE_AHEAD: Duration = Duration::from_millis(900);

/// Collects typed characters for jump-to-row search.
#[derive(Default)]
pub(super) struct TypeAhead {
    typed: RefCell<String>,
    last: Cell<Option<Instant>>,
}

/// For screen readers.
impl Rows {
    /// The rows they get: the ones in view, and one more on either side, so
    /// that going from row to row scrolls on.
    pub fn access_range(&self) -> impl Iterator<Item = usize> {
        let (frozen, view) = (self.frozen().min(self.len()), self.visible());
        (0..frozen).chain(view.start.saturating_sub(1).max(frozen)..(view.end + 1).min(self.len()))
    }

    /// Say in `node`, the list's, how far it is scrolled and what can be
    /// selected.
    pub fn access_rows(&self, node: AccessNode) -> AccessNode {
        node.scroll_y(self.scroll_y(), self.max_y())
            .scroll_x(self.scroll_x(), self.max_x())
            .multiselect(self.sel().multi())
    }

    pub fn access_scroll(&self, action: &AccessAction) -> bool {
        let (cell, by) = match action {
            AccessAction::Scroll(Axis::Horizontal, by) => (&self.0.scroll_x, by),
            AccessAction::Scroll(Axis::Vertical, by) => (&self.0.scroll_y, by),
            _ => return false,
        };
        cell.set(cell.get() + by);
        self.clamp();
        true
    }
}

impl TypeAhead {
    /// End the search: the next key starts a new one.
    pub fn reset(&self) {
        self.typed.borrow_mut().clear();
    }

    /// Whether a search is under way, so a space belongs to it.
    pub fn is_typing(&self) -> bool {
        self.last.get().is_some_and(|t| t.frame_elapsed() < TYPE_AHEAD) && !self.typed.borrow().is_empty()
    }

    /// `s` was typed: the row to jump to, given the cursor, the number of
    /// rows and each row's label (`None` for rows that cannot be picked).
    pub fn find(
        &self,
        s: &str,
        cursor: Option<usize>,
        len: usize,
        label: impl Fn(usize) -> Option<String>,
    ) -> Option<usize> {
        if !self.is_typing() {
            self.typed.borrow_mut().clear();
        }
        self.typed.borrow_mut().push_str(s);
        self.last.set(Some(crate::ui::animation::now()));
        find_prefix(&self.typed.borrow(), cursor, len, label)
    }
}

/// The first row from the cursor on whose label starts with `prefix`
/// (ignoring case), wrapping around. The same letter typed again moves on
/// to the next row starting with it.
pub(super) fn find_prefix(
    prefix: &str,
    cursor: Option<usize>,
    len: usize,
    label: impl Fn(usize) -> Option<String>,
) -> Option<usize> {
    let lower = prefix.to_lowercase();
    let first = lower.chars().next()?;
    let (needle, start) = if lower.chars().all(|c| c == first) {
        (first.to_string(), cursor.map_or(0, |c| c + 1))
    } else {
        (lower, cursor.unwrap_or(0))
    };
    (0..len).map(|k| (start + k) % len).find(|&i| label(i).is_some_and(|s| s.to_lowercase().starts_with(&needle)))
}

/// What a key did to an `InlineEdit`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EditKey {
    /// Enter: keep the new text.
    Commit,
    /// Escape: keep the old text.
    Cancel,
    /// The text or caret changed.
    Edited,
    /// Not an editing key.
    Ignored,
}

/// One line of text edited in place of a row's text (renaming).
#[derive(Default)]
pub(super) struct InlineEdit {
    text: RefCell<String>,
    /// Byte position of the caret.
    caret: Cell<usize>,
    /// Which character it stands beside, where both directions meet.
    side: Cell<Beside>,
    /// Where it can be, as last painted; `None` once the text changed.
    stops: RefCell<Option<Stops>>,
    /// The whole text is selected: typing replaces it.
    all: Cell<bool>,
    blink: Blink,
}

impl InlineEdit {
    /// Start editing `text`, all of it selected.
    pub fn start(&self, text: &str) {
        *self.text.borrow_mut() = text.to_string();
        self.caret.set(text.len());
        self.side.set(Beside::default());
        self.stops.take();
        self.all.set(true);
        self.blink.stop();
    }

    pub fn text(&self) -> String {
        self.text.borrow().clone()
    }

    fn clear_if_all(&self) -> bool {
        if self.all.replace(false) {
            self.text.borrow_mut().clear();
            self.caret.set(0);
            return true;
        }
        false
    }

    /// Where Left (or `right`) takes the caret: past the character on that
    /// side of it, on screen.
    fn step(&self, right: bool) -> (usize, Beside) {
        let text = self.text.borrow();
        let caret = self.caret.get();
        if let Some(stops) = self.stops.borrow().as_ref().filter(|s| !s.is_ltr()) {
            return stops.step(caret, self.side.get(), right).unwrap_or((caret, self.side.get()));
        }
        let to = if right != text::is_rtl(&text) {
            caret + clusters::first(&text[caret..]).len()
        } else {
            caret - clusters::last(&text[..caret]).len()
        };
        (to, Beside::default())
    }

    pub fn key(&self, key: &Key) -> EditKey {
        let len = self.text.borrow().len();
        let caret = self.caret.get();
        if matches!(key, Key::Text(_) | Key::Backspace | Key::Delete) {
            self.stops.take();
        }
        if !matches!(key, Key::Left | Key::Right) {
            self.side.set(Beside::default());
        }
        let prev = || clusters::last(&self.text.borrow()[..caret]).len();
        let next = || clusters::first(&self.text.borrow()[caret..]).len();
        match key {
            Key::Enter => return EditKey::Commit,
            Key::Escape => return EditKey::Cancel,
            Key::Text(s) => {
                self.clear_if_all();
                let s: String = s.chars().filter(|c| !c.is_control()).collect();
                self.text.borrow_mut().insert_str(self.caret.get(), &s);
                self.caret.set(self.caret.get() + s.len());
            }
            Key::Backspace => {
                if !self.clear_if_all() && caret > 0 {
                    let n = prev();
                    self.text.borrow_mut().replace_range(caret - n..caret, "");
                    self.caret.set(caret - n);
                }
            }
            Key::Delete => {
                if !self.clear_if_all() && caret < len {
                    let n = next();
                    self.text.borrow_mut().replace_range(caret..caret + n, "");
                }
            }
            Key::Left | Key::Right => {
                let right = *key == Key::Right;
                let (to, side) = if self.all.replace(false) {
                    let end = right != text::is_rtl(&self.text.borrow());
                    (if end { len } else { 0 }, Beside::default())
                } else {
                    self.step(right)
                };
                self.caret.set(to);
                self.side.set(side);
            }
            Key::Home => {
                self.all.set(false);
                self.caret.set(0);
            }
            Key::End => {
                self.all.set(false);
                self.caret.set(len);
            }
            Key::SelectAll => self.all.set(true),
            // Keep other keys (Tab, arrows, shortcuts) from acting on the rows.
            Key::Up | Key::Down | Key::PageUp | Key::PageDown => {}
            _ => return EditKey::Ignored,
        }
        EditKey::Edited
    }

    /// A text box over `area` showing the text and caret.
    pub fn paint(&self, canvas: &mut Canvas, area: Rect) {
        let t = theme::current();
        let size = t.font_size;
        canvas.fill_rounded_rect(area, 4.0, t.accent);
        canvas.fill_rounded_rect(area.inset(1.0), 3.0, t.background);
        let inner = area.inset(3.0);
        let text = self.text.borrow();
        let stops = canvas.text().stops(&text, None, size);
        let caret_x = stops.x_of(self.caret.get(), self.side.get());
        let full_w = stops.width;
        let line_h = canvas.text().line_height(size);
        let shift = if stops.rtl {
            // Against the right edge, unless the caret would be out of view.
            (full_w - inner.w + 2.0).min(caret_x)
        } else {
            // Keep the caret in view when the text is wider than the box.
            (caret_x - inner.w + 2.0).max(0.0)
        };
        *self.stops.borrow_mut() = Some(stops);
        let y = area.y + (area.h - line_h) / 2.0;
        canvas.with_clip(inner, |canvas| {
            if self.all.get() && !text.is_empty() {
                let sel = rect(inner.x - shift, y, full_w, line_h);
                canvas.fill_rect(sel, Color { a: 120, ..t.accent });
            }
            canvas.draw_text(&text, Point::new(inner.x - shift, y), size, t.text);
            if !self.all.get() && self.blink.shows(self.caret.get(), text.len()) {
                canvas.fill_rect(rect(inner.x - shift + caret_x, y, 1.5, line_h), t.text);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mods(shift: bool, ctrl: bool) -> Modifiers {
        Modifiers { shift, ctrl, ..Modifiers::default() }
    }

    #[test]
    fn single_selection_keeps_one() {
        let s = Selection::default();
        assert!(s.click(2, mods(false, false)));
        assert!(s.click(4, mods(true, true)));
        assert_eq!(s.indices(), vec![4]);
        assert!(!s.click(4, mods(false, false)));
    }

    #[test]
    fn multiple_selection_with_ctrl_and_shift() {
        let s = Selection::default();
        s.set_mode(SelectionMode::Multiple);
        s.click(2, mods(false, false));
        s.click(5, mods(true, false));
        assert_eq!(s.indices(), vec![2, 3, 4, 5]);
        s.click(8, mods(false, true));
        assert_eq!(s.indices(), vec![2, 3, 4, 5, 8]);
        s.click(3, mods(false, true)); // toggles off
        assert_eq!(s.indices(), vec![2, 4, 5, 8]);
        s.click(1, mods(true, false)); // range from the new anchor (3)
        assert_eq!(s.indices(), vec![1, 2, 3]);
        assert!(s.move_to(0, true));
        assert_eq!(s.indices(), vec![0, 1, 2, 3]);
        s.set_mode(SelectionMode::Single);
        assert_eq!(s.indices(), vec![0]);
    }

    #[test]
    fn only_rows_in_view_are_visible() {
        let rows = Rows::default();
        rows.layout(rect(0.0, 0.0, 100.0, 95.0), 10.0, 1000, 0.0);
        assert_eq!(rows.visible(), 0..10);
        assert!(rows.view().w < 100.0, "room for a scrollbar");
        assert!(rows.wheel(-55.0));
        assert_eq!(rows.visible(), 5..15);
        assert_eq!(rows.row_at(Point::new(5.0, 1.0)), Some(5));
        rows.reveal(999);
        rows.layout(rect(0.0, 0.0, 100.0, 95.0), 10.0, 1000, 0.0);
        assert_eq!(rows.visible().end, 1000);
        assert!(!rows.wheel(-10.0), "already at the bottom");
    }

    #[test]
    fn dragging_the_scrollbar_scrolls() {
        let rows = Rows::default();
        rows.layout(rect(0.0, 0.0, 100.0, 100.0), 10.0, 100, 0.0);
        let mut drag = rows.drag_start(Point::new(95.0, 5.0)).expect("on the bar");
        drag(Point::new(95.0, 200.0));
        assert_eq!(rows.scroll_y(), 900.0);
        drag(Point::new(95.0, -50.0));
        assert_eq!(rows.scroll_y(), 0.0);
        assert!(rows.drag_start(Point::new(5.0, 5.0)).is_none());
    }

    #[test]
    fn keys_move_the_cursor() {
        let rows = Rows::default();
        rows.set_len(3);
        assert_eq!(rows.key(&Key::Down), Some(true));
        assert_eq!(rows.sel().indices(), vec![0]);
        rows.key(&Key::End);
        assert_eq!(rows.key(&Key::Down), Some(false));
        assert_eq!(rows.sel().indices(), vec![2]);
        assert_eq!(rows.key(&Key::Left), None);
        rows.set_len(2);
        assert!(rows.sel().indices().is_empty());
    }

    #[test]
    fn page_keys_and_select_all() {
        let rows = Rows::default();
        // 10 rows fit: a page is 9.
        rows.layout(rect(0.0, 0.0, 100.0, 100.0), 10.0, 100, 0.0);
        rows.key(&Key::PageDown);
        assert_eq!(rows.sel().indices(), vec![0], "from nothing: the first row");
        rows.key(&Key::PageDown);
        rows.key(&Key::PageDown);
        assert_eq!(rows.sel().cursor(), Some(18));
        rows.key(&Key::PageUp);
        assert_eq!(rows.sel().indices(), vec![9]);
        rows.key(&Key::End);
        rows.key(&Key::PageDown);
        assert_eq!(rows.sel().cursor(), Some(99));
        rows.key(&Key::Home);
        rows.key(&Key::PageUp);
        assert_eq!(rows.sel().cursor(), Some(0));

        // Ctrl+A only means something with multiple selection.
        assert_eq!(rows.key(&Key::SelectAll), None);
        rows.sel().set_mode(SelectionMode::Multiple);
        assert_eq!(rows.key(&Key::SelectAll), Some(true));
        assert_eq!(rows.sel().indices().len(), 100);
        assert_eq!(rows.key(&Key::SelectAll), Some(false));
    }

    #[test]
    fn keys_skip_rows_that_cannot_be_picked() {
        let rows = Rows::default();
        rows.layout(rect(0.0, 0.0, 100.0, 100.0), 10.0, 6, 0.0);
        let ok = |i: usize| i != 0 && i != 3;
        assert_eq!(rows.key_where(&Key::Down, ok), Some(true));
        assert_eq!(rows.sel().indices(), vec![1], "row 0 is skipped");
        rows.key_where(&Key::Down, ok);
        rows.key_where(&Key::Down, ok);
        assert_eq!(rows.sel().indices(), vec![4], "row 3 is skipped");
        rows.key_where(&Key::Home, ok);
        assert_eq!(rows.sel().indices(), vec![1]);
        assert_eq!(rows.key_where(&Key::Up, ok), Some(false), "nothing above row 1");
        rows.sel().set_mode(SelectionMode::Multiple);
        rows.key_where(&Key::SelectAll, ok);
        assert_eq!(rows.sel().indices(), vec![1, 2, 4, 5]);
        assert_eq!(rows.gap_at(Point::new(5.0, 14.0)), 1);
        assert_eq!(rows.gap_at(Point::new(5.0, 500.0)), 6);
    }

    #[test]
    fn case_insensitive_find() {
        assert_eq!(find_ci("Hello World", "world"), Some(6..11));
        assert_eq!(find_ci("Straße", "SSE"), None);
        assert_eq!(find_ci("ÉCOLE", "école"), Some(0..6));
        assert_eq!(find_ci("abc", ""), None);
        assert_eq!(find_ci("aab", "ab"), Some(1..3));
    }

    #[test]
    fn type_ahead_finds_and_cycles() {
        let names = ["Apple", "Banana", "Blueberry", "Cherry", "Avocado"];
        let label = |i: usize| names.get(i).map(|s| s.to_string());
        assert_eq!(find_prefix("b", None, 5, label), Some(1));
        assert_eq!(find_prefix("b", Some(1), 5, label), Some(2), "same letter: next one");
        assert_eq!(find_prefix("bb", Some(2), 5, label), Some(1), "wraps around");
        assert_eq!(find_prefix("bl", Some(1), 5, label), Some(2));
        assert_eq!(find_prefix("av", Some(0), 5, label), Some(4));
        assert_eq!(find_prefix("z", Some(0), 5, label), None);
        let ta = TypeAhead::default();
        assert_eq!(ta.find("c", None, 5, label), Some(3));
        assert!(ta.is_typing());
        assert_eq!(ta.find("h", Some(3), 5, label), Some(3), "\"ch\" still matches Cherry");
    }

    #[test]
    fn inline_edit_keys() {
        let e = InlineEdit::default();
        e.start("old.rs");
        assert_eq!(e.key(&Key::Text("n".into())), EditKey::Edited);
        assert_eq!(e.text(), "n", "typing replaces the selected text");
        e.key(&Key::Text("ew.rs".into()));
        e.key(&Key::Home);
        e.key(&Key::Delete);
        e.key(&Key::Text("N".into()));
        assert_eq!(e.text(), "New.rs");
        e.key(&Key::End);
        e.key(&Key::Left);
        e.key(&Key::Backspace);
        assert_eq!(e.text(), "New.s");
        assert_eq!(e.key(&Key::Enter), EditKey::Commit);
        assert_eq!(e.key(&Key::Escape), EditKey::Cancel);
        assert_eq!(e.key(&Key::Tab), EditKey::Ignored);
    }

    #[test]
    fn frozen_rows_stay_at_the_top() {
        let rows = Rows::default();
        rows.set_frozen(2);
        rows.layout(rect(0.0, 0.0, 100.0, 100.0), 10.0, 100, 0.0);
        assert!(rows.wheel(-55.0));
        // Frozen rows do not move; the rest scroll under them.
        assert_eq!(rows.row_at(Point::new(5.0, 5.0)), Some(0));
        assert_eq!(rows.row_at(Point::new(5.0, 15.0)), Some(1));
        assert_eq!(rows.row_at(Point::new(5.0, 21.0)), Some(7));
        assert_eq!(rows.row_rect(1).y, 10.0);
        assert_eq!(rows.visible().start, 7);
        // Revealing a frozen row does not scroll; a scrolled-away one does.
        rows.reveal(0);
        rows.layout(rect(0.0, 0.0, 100.0, 100.0), 10.0, 100, 0.0);
        assert_eq!(rows.scroll_y(), 55.0);
        rows.reveal(2);
        rows.layout(rect(0.0, 0.0, 100.0, 100.0), 10.0, 100, 0.0);
        assert_eq!(rows.scroll_y(), 0.0);
        assert_eq!(rows.row_at(Point::new(5.0, 25.0)), Some(2));
    }

    #[cfg(feature = "shaping")]
    #[test]
    fn inline_edit_follows_the_screen() {
        let font = crate::render::text::Text::for_tests();
        let e = InlineEdit::default();
        // Where the caret is after painting.
        let x = || {
            let mut pixels = vec![0; 300 * 30];
            e.paint(&mut Canvas::new(&mut pixels, 300, 30, 1.0, &font), rect(0.0, 0.0, 300.0, 30.0));
            e.stops.borrow().as_ref().unwrap().x_of(e.caret.get(), e.side.get())
        };
        for s in ["abc سلام 12 def", "سلام abc שלום"] {
            e.start(s);
            x();
            e.key(&Key::Left);
            let mut at = vec![x()];
            for _ in s.chars() {
                e.key(&Key::Right);
                at.push(x());
            }
            assert!(at.windows(2).all(|p| p[0] < p[1]), "{s}: {at:?}");
            e.key(&Key::Right);
            assert_eq!(x(), at[at.len() - 1]);
        }
        e.start("नमस्ते");
        e.key(&Key::End);
        e.key(&Key::Backspace);
        assert_eq!(e.text(), "नम");
    }
}
