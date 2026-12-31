//! `Table`'s row features and look: stripes, hover, row height, grid lines,
//! empty and loading states, row numbers, pinned rows, a totals footer,
//! tooltips for cut-off cells, dragging rows (or Alt+Up/Down) to reorder
//! them, buttons on the hovered row, a right-click callback and type-to-jump.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::icons::{self, Icon};
use crate::ui::modifiers::{self, Modifiers};
use crate::ui::theme;
use crate::ui::widget::{DragFn, Key, Widget};
use crate::ui::widgets::rows::{self, rect, BORDER, PAD_X};
use crate::ui::widgets::table::{Inner, Table};
use crate::ui::widgets::table_columns::Span;
use crate::ui::widgets::TooltipContent;

/// Keys typed further apart than this start a new type-to-jump prefix.
const TYPE_RESET: Duration = Duration::from_millis(1000);
/// Drawn at the end of text cut short to fit its cell.
const ELLIPSIS: &str = "\u{2026}";
/// Shown instead of the rows while loading.
const LOADING_TEXT: &str = "Loading\u{2026}";

type FooterFn = Box<dyn Fn(usize, &[&str]) -> Option<String>>;
type ReorderFn = Box<dyn FnMut(&Table)>;
type RowContextFn = Box<dyn FnMut(&Table, usize, Point)>;
type RowActionFn = Box<dyn FnMut(&Table, usize, usize)>;

/// Largest and smallest row action button, and the gap between them.
const ACTION_MAX: f32 = 22.0;
const ACTION_MIN: f32 = 12.0;
const ACTION_GAP: f32 = 2.0;

/// Which lines a `Table` draws between its cells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GridLines {
    /// No lines (the default).
    #[default]
    None,
    /// A line under each row.
    Horizontal,
    /// A line between columns.
    Vertical,
    /// Both.
    Both,
}

impl GridLines {
    fn horizontal(self) -> bool {
        matches!(self, GridLines::Horizontal | GridLines::Both)
    }

    fn vertical(self) -> bool {
        matches!(self, GridLines::Vertical | GridLines::Both)
    }
}

/// The state behind `Table`'s row features, kept apart from the rest.
pub(super) struct RowFeatures {
    striped: Cell<bool>,
    grid: Cell<GridLines>,
    bordered: Cell<bool>,
    /// Body row height, if not the theme's.
    row_h: Cell<Option<f32>>,
    empty_text: RefCell<Option<String>>,
    loading: Cell<bool>,
    row_numbers: Cell<bool>,
    /// Width of the row number gutter, from the last layout.
    gutter: Cell<f32>,
    /// Pinned data rows, in the order they were pinned.
    pinned: RefCell<Vec<usize>>,
    footer: RefCell<Option<FooterFn>>,
    footer_rect: Cell<Rect>,
    reorder: Cell<bool>,
    on_reordered: RefCell<Option<ReorderFn>>,
    on_context: RefCell<Option<RowContextFn>>,
    /// Buttons shown on the row under the pointer.
    actions: RefCell<Vec<Icon>>,
    on_action: RefCell<Option<RowActionFn>>,
    /// Cells (display position, column) drawn cut short in the last paint.
    truncated: RefCell<Vec<(usize, usize)>>,
    /// While a cell's text is the tooltip: the tooltip it replaced.
    saved_tip: RefCell<Option<Option<TooltipContent>>>,
    /// Type-to-jump: what was typed, and when the last key came.
    typed: RefCell<String>,
    typed_at: Cell<Option<Instant>>,
}

impl Default for RowFeatures {
    fn default() -> Self {
        RowFeatures {
            striped: Cell::new(false),
            grid: Cell::new(GridLines::None),
            bordered: Cell::new(true),
            row_h: Cell::new(None),
            empty_text: RefCell::new(None),
            loading: Cell::new(false),
            row_numbers: Cell::new(false),
            gutter: Cell::new(0.0),
            pinned: RefCell::new(Vec::new()),
            footer: RefCell::new(None),
            footer_rect: Cell::new(Rect::default()),
            reorder: Cell::new(false),
            on_reordered: RefCell::new(None),
            on_context: RefCell::new(None),
            actions: RefCell::new(Vec::new()),
            on_action: RefCell::new(None),
            truncated: RefCell::new(Vec::new()),
            saved_tip: RefCell::new(None),
            typed: RefCell::new(String::new()),
            typed_at: Cell::new(None),
        }
    }
}

/// For screen readers.
impl Table {
    /// Where the footer is, if there is one.
    pub(super) fn access_footer_rect(&self) -> Option<Rect> {
        self.has_footer().then(|| self.rf().footer_rect.get())
    }

    /// The buttons of the row at `r`, whether the pointer is on it or not.
    pub(super) fn access_actions(&self, r: Rect) -> Vec<(Icon, Rect)> {
        self.rf().actions.borrow().iter().copied().zip(self.action_rects(r)).collect()
    }
}

impl Table {
    fn rf(&self) -> &RowFeatures {
        &self.0.row_features
    }

    /// Give every other row a slightly different background (default off).
    pub fn striped(self, striped: bool) -> Self {
        self.set_striped(striped);
        self
    }

    pub fn set_striped(&self, striped: bool) {
        self.rf().striped.set(striped);
        self.0.rows.set_striped(striped);
    }

    /// Whether the row under the pointer is highlighted (default true).
    pub fn hover_highlight(self, hover: bool) -> Self {
        self.0.rows.set_hover(hover);
        self
    }

    /// Height of each row below the header (default: fits the theme's font).
    pub fn row_height(self, height: f32) -> Self {
        self.set_row_height(Some(height));
        self
    }

    /// Set the row height, or `None` to follow the theme's font.
    pub fn set_row_height(&self, height: Option<f32>) {
        self.rf().row_h.set(height.map(|h| h.max(1.0)));
    }

    /// Lines between rows and/or columns (default none).
    pub fn grid_lines(self, lines: GridLines) -> Self {
        self.set_grid_lines(lines);
        self
    }

    pub fn set_grid_lines(&self, lines: GridLines) {
        self.rf().grid.set(lines);
    }

    /// Whether a border is drawn around the table (default true). Without
    /// one, the border still shows while the table has focus.
    pub fn bordered(self, bordered: bool) -> Self {
        self.rf().bordered.set(bordered);
        self
    }

    /// Text shown in the middle of the table when it has no rows.
    pub fn empty_text(self, text: impl Into<String>) -> Self {
        self.set_empty_text(Some(text.into()));
        self
    }

    pub fn set_empty_text(&self, text: Option<String>) {
        *self.rf().empty_text.borrow_mut() = text;
    }

    /// Show "Loading…" instead of the rows (they can't be clicked meanwhile).
    pub fn set_loading(&self, loading: bool) {
        self.rf().loading.set(loading);
    }

    pub fn is_loading(&self) -> bool {
        self.rf().loading.get()
    }

    /// Show each row's position (from 1) in a narrow column on the left.
    pub fn row_numbers(self, show: bool) -> Self {
        self.rf().row_numbers.set(show);
        self
    }

    /// Keep data row `row` at the top, below the header, whatever the sort
    /// and scroll (`false` lets it go back). Rows stay pinned in the order
    /// they were pinned. `set_rows` unpins every row.
    pub fn pin_row(&self, row: usize, pinned: bool) {
        if row >= self.row_count() {
            return;
        }
        {
            let mut pins = self.rf().pinned.borrow_mut();
            let at = pins.iter().position(|&r| r == row);
            match (at, pinned) {
                (None, true) => pins.push(row),
                (Some(i), false) => {
                    pins.remove(i);
                }
                _ => return,
            }
        }
        self.apply_sort();
    }

    /// The pinned data rows, top first.
    pub fn pinned_rows(&self) -> Vec<usize> {
        self.rf().pinned.borrow().clone()
    }

    /// Add a footer row computing each column's text from its values (in
    /// display order). `None` leaves the column's footer blank. It is
    /// computed on every paint, so keep it cheap.
    ///
    /// ```ignore
    /// table.footer(|col, values| match col {
    ///     0 => Some("Total".into()),
    ///     _ => Table::sum(col, values),
    /// });
    /// ```
    pub fn footer(self, f: impl Fn(usize, &[&str]) -> Option<String> + 'static) -> Self {
        self.set_footer(Some(Box::new(f)));
        self
    }

    /// Set or remove (`None`) the footer row.
    #[allow(clippy::type_complexity)]
    pub fn set_footer(&self, f: Option<Box<dyn Fn(usize, &[&str]) -> Option<String>>>) {
        *self.rf().footer.borrow_mut() = f;
    }

    /// The footer's text for column `col`, if there is a footer.
    /// Without a `footer` function's text for the column, its aggregate
    /// (see `column_aggregate`) if it has one.
    pub fn footer_text(&self, col: usize) -> Option<String> {
        let own = {
            let footer = self.rf().footer.borrow();
            footer.as_ref().and_then(|f| {
                let cells: Vec<String> =
                    self.display_order().into_iter().map(|r| self.cell(r, col).unwrap_or_default()).collect();
                let values: Vec<&str> = cells.iter().map(String::as_str).collect();
                f(col, &values)
            })
        };
        own.or_else(|| self.footer_aggregate(col))
    }

    /// Whether the footer row shows: a `footer` function or an aggregate.
    fn has_footer(&self) -> bool {
        self.rf().footer.borrow().is_some() || self.has_aggregates()
    }

    /// A footer aggregator: the sum of the values that are numbers, or
    /// `None` if none is. Use with `footer`.
    pub fn sum(_col: usize, values: &[&str]) -> Option<String> {
        let numbers: Vec<f64> = values.iter().filter_map(|v| v.trim().parse().ok()).collect();
        if numbers.is_empty() {
            return None;
        }
        let total: f64 = numbers.iter().sum();
        Some(if total.fract() == 0.0 && total.abs() < 1e15 {
            format!("{}", total as i64)
        } else {
            let s = format!("{total:.6}");
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        })
    }

    /// Let the user drag rows to new places (default off). Works only while
    /// the table is not sorted; pinned rows stay put.
    pub fn row_reorder(self, reorder: bool) -> Self {
        self.rf().reorder.set(reorder);
        self
    }

    /// What to do when the user drags a row to a new place; called each
    /// time it moves. `row`, `display_order` etc. reflect the new order.
    pub fn on_rows_reordered(&self, f: impl FnMut(&Table) + 'static) {
        *self.rf().on_reordered.borrow_mut() = Some(Box::new(f));
    }

    /// Move data row `from` to index `to` in the data; the rows between
    /// shift by one. Selection and pins follow their rows. Does not call
    /// `on_rows_reordered`.
    pub fn move_row(&self, from: usize, to: usize) {
        let n = self.row_count();
        if from >= n || to >= n || from == to {
            return;
        }
        let map = |r: usize| {
            if r == from {
                to
            } else if from < to && r > from && r <= to {
                r - 1
            } else if to < from && r >= to && r < from {
                r + 1
            } else {
                r
            }
        };
        {
            let mut data = self.0.data.borrow_mut();
            let row = data.remove(from);
            data.insert(to, row);
        }
        // `apply_sort` keeps the selection on the same data rows, going by
        // the old order, so give that order the new row numbers first.
        for r in self.0.order.borrow_mut().iter_mut() {
            *r = map(*r);
        }
        for r in self.rf().pinned.borrow_mut().iter_mut() {
            *r = map(*r);
        }
        self.remap_cell_rows(&map);
        self.apply_sort();
    }

    /// What to do on a right-click on a row: gets the data row and the
    /// pointer position (e.g. to open a `Menu` there). The row is selected
    /// first if it was not. Replaces a menu set with `Menu::attach`; the
    /// header's column menu stays.
    pub fn on_row_context(&self, f: impl FnMut(&Table, usize, Point) + 'static) {
        *self.rf().on_context.borrow_mut() = Some(Box::new(f));
        let me: Weak<Inner> = Rc::downgrade(&self.0);
        self.0.base.set_context(Some(Rc::new(move |window, at| {
            if let Some(me) = me.upgrade() {
                // The header keeps its own menu.
                let t = Table(me);
                if !t.open_header_menu(window, at) {
                    t.context_press(at);
                }
            }
        })));
    }

    /// Show buttons with these icons at the right end of the row under the
    /// pointer, e.g. edit and delete. Clicking one calls `on_row_action`
    /// (it does not select the row).
    pub fn row_actions(self, icons: impl IntoIterator<Item = Icon>) -> Self {
        *self.rf().actions.borrow_mut() = icons.into_iter().collect();
        self
    }

    /// What to do when a row's button is clicked: gets the data row and
    /// the button's index in `row_actions`.
    pub fn on_row_action(&self, f: impl FnMut(&Table, usize, usize) + 'static) {
        *self.rf().on_action.borrow_mut() = Some(Box::new(f));
    }

    fn context_press(&self, at: Point) {
        if self.is_loading() {
            return;
        }
        let Some(pos) = self.0.rows.row_at(at) else {
            return;
        };
        self.focus();
        let sel = self.0.rows.sel();
        if !sel.contains(pos) && sel.click(pos, Modifiers::default()) {
            self.fire_select();
        }
        let Some(row) = self.row_at_pos(pos) else {
            return;
        };
        rows::fire(&self.rf().on_context, |f| f(self, row, at));
    }

    // Hooks called from table.rs.

    /// Sort hook: put the pinned rows (those shown) first, in pin order.
    pub(super) fn pin_to_front(&self, order: &mut Vec<usize>) {
        let pins = self.rf().pinned.borrow();
        let shown: Vec<usize> = pins.iter().copied().filter(|r| order.contains(r)).collect();
        if !shown.is_empty() {
            order.retain(|r| !pins.contains(r));
            order.splice(0..0, shown.iter().copied());
        }
    }

    /// After a rebuild: the pinned rows leading the display stay put while
    /// scrolling. Only with plain rows (no groups, tree rows or details).
    pub(super) fn update_frozen(&self) {
        let pins = self.rf().pinned.borrow();
        let n = if pins.is_empty() || !self.0.data_state.is_plain() {
            0
        } else {
            self.0.order.borrow().iter().take_while(|r| pins.contains(r)).count()
        };
        self.0.rows.set_frozen(n);
    }

    pub(super) fn clear_pins(&self) {
        self.rf().pinned.borrow_mut().clear();
    }

    /// Layout hook: the body row height, given the header's.
    pub(super) fn body_row_height(&self, header_h: f32) -> f32 {
        self.rf().row_h.get().unwrap_or(header_h)
    }

    /// Layout hook: the footer row's height (0 without a footer).
    pub(super) fn footer_height(&self, row_h: f32) -> f32 {
        if self.has_footer() {
            row_h
        } else {
            0.0
        }
    }

    /// Layout hook: size the row number gutter for the current row count.
    pub(super) fn measure_gutter(&self, text: &Text) {
        let w = if self.rf().row_numbers.get() {
            let digits = self.row_count().max(1).to_string().len();
            text.measure(&"0".repeat(digits), theme::current().font_size).w + 2.0 * PAD_X
        } else {
            0.0
        };
        self.rf().gutter.set(w);
    }

    /// Width of the row number gutter (0 when off).
    pub(super) fn gutter_w(&self) -> f32 {
        self.rf().gutter.get()
    }

    /// Layout hook: the footer goes along the bottom of `inner`.
    pub(super) fn place_footer(&self, inner: Rect, w: f32, h: f32) {
        let h = h.min(inner.h);
        self.rf().footer_rect.set(rect(inner.x, inner.y + inner.h - h, w, h));
    }

    /// Paint hook: the border (if any) and background.
    pub(super) fn paint_frame(&self, canvas: &mut Canvas, focused: bool) {
        if self.rf().bordered.get() || focused {
            self.0.rows.paint_frame(canvas, self.rect(), focused);
        } else {
            let t = theme::current();
            canvas.fill_rounded_rect(self.rect(), t.radius, t.surface);
        }
    }

    /// Paint hook: called before the rows are drawn.
    pub(super) fn begin_row_paint(&self) {
        self.rf().truncated.borrow_mut().clear();
    }

    /// Paint hook: the cell at display position `pos`, column `col` was cut short.
    pub(super) fn note_truncated(&self, pos: usize, col: usize) {
        self.rf().truncated.borrow_mut().push((pos, col));
    }

    /// Paint hook, per row after its cells: row number and line under it.
    pub(super) fn paint_row_extras(&self, canvas: &mut Canvas, pos: usize, r: Rect, color: Color) {
        let t = theme::current();
        let gutter = self.gutter_w();
        if gutter > 0.0 {
            let x = self.0.rows.view().x;
            let number = (pos + 1).to_string();
            let w = canvas.text().measure(&number, t.font_size).w;
            let line_h = canvas.text().line_height(t.font_size);
            let fg = if color == t.text { t.text_dim } else { color };
            let at = Point::new(x + gutter - PAD_X - w, r.y + (r.h - line_h) / 2.0);
            canvas.with_clip(rect(x, r.y, gutter, r.h), |canvas| {
                canvas.draw_text(&number, at, t.font_size, fg);
            });
        }
        if self.rf().grid.get().horizontal() {
            canvas.fill_rect(rect(r.x, r.y + r.h - 1.0, r.w, 1.0), t.border);
        }
    }

    /// Paint hook, after the rows: column lines, the empty or loading
    /// message, and the footer.
    pub(super) fn paint_body_extras(&self, canvas: &mut Canvas, shown: &[Span]) {
        let t = theme::current();
        let rows = &self.0.rows;
        let view = rows.view();
        let loading = self.is_loading();
        // Column lines down to the last row, and one after the gutter.
        let vertical = self.rf().grid.get().vertical();
        if !loading && (vertical || self.gutter_w() > 0.0) {
            let h = (rows.len() as f32 * rows.row_h()).min(view.h);
            canvas.with_clip(view, |canvas| {
                if self.gutter_w() > 0.0 {
                    canvas.fill_rect(rect(view.x + self.gutter_w() - 1.0, view.y, 1.0, h), t.border);
                }
                if vertical {
                    for s in shown {
                        canvas.with_clip(s.clip(view.y, h), |canvas| {
                            canvas.fill_rect(rect(s.x + s.w - 1.0, view.y, 1.0, h), t.border);
                        });
                    }
                }
            });
        }
        let message = if loading {
            Some(LOADING_TEXT.to_string())
        } else if rows.len() == 0 {
            self.rf().empty_text.borrow().clone()
        } else {
            None
        };
        if let Some(message) = message {
            let size = canvas.text().measure(&message, t.font_size);
            let at = Point::new(view.x + ((view.w - size.w) / 2.0).max(PAD_X), view.y + (view.h - size.h) / 2.0);
            canvas.with_clip(view, |canvas| {
                canvas.draw_text(&message, at, t.font_size, t.text_dim);
            });
        }
        self.paint_footer(canvas, shown);
    }

    fn paint_footer(&self, canvas: &mut Canvas, shown: &[Span]) {
        let footer = self.rf().footer_rect.get();
        if !self.has_footer() || footer.h <= 0.0 {
            return;
        }
        let t = theme::current();
        // Spans the scrollbar too; rounded at the bottom like the frame.
        let inner = self.rect().inset(BORDER);
        let bar = rect(inner.x, footer.y, inner.w, footer.h);
        canvas.fill_rounded_rect(bar, t.radius - BORDER, t.border);
        canvas.fill_rect(rect(bar.x, bar.y, bar.w, bar.h / 2.0), t.border);
        let line_h = canvas.text().line_height(t.font_size);
        let y = footer.y + (footer.h - line_h) / 2.0;
        canvas.with_clip(footer, |canvas| {
            for s in shown {
                let Some(text) = self.footer_text(s.col) else { continue };
                let cell = rect(s.x + PAD_X, footer.y, s.w - 2.0 * PAD_X, footer.h);
                canvas.with_clip(s.clip(footer.y, footer.h), |canvas| {
                    canvas.with_clip(cell, |canvas| {
                        let w = canvas.text().measure(&text, t.font_size).w.min(cell.w);
                        draw_cell_text(canvas, &text, Point::new(s.text_x(cell, w), y), cell.w, t.text);
                    });
                });
            }
        });
    }

    /// The body cell (display position, column) at `at`, if any.
    fn cell_at(&self, at: Point) -> Option<(usize, usize)> {
        let pos = self.0.rows.row_at(at)?;
        let col = self.spans_in_view().into_iter().find(|s| at.x >= s.left && at.x < s.x + s.w)?.col;
        Some((pos, col))
    }

    /// Pointer hook: over a cell drawn cut short, its full text becomes the
    /// table's tooltip; elsewhere the table's own tooltip (if any) is back.
    pub(super) fn update_cell_tip(&self, at: Point) {
        let full =
            self.cell_at(at).filter(|cell| self.rf().truncated.borrow().contains(cell)).and_then(|(pos, col)| {
                let row = self.row_at_pos(pos)?;
                self.display_text(row, col)
            });
        let base = &self.0.base;
        let mut saved = self.rf().saved_tip.borrow_mut();
        match full {
            Some(text) => {
                if saved.is_none() {
                    *saved = Some(base.tooltip());
                }
                base.set_tooltip(Some(TooltipContent::Text(text.into())));
            }
            None => {
                if let Some(own) = saved.take() {
                    base.set_tooltip(own);
                }
            }
        }
    }

    /// Drag hook: a press on a row starts moving it, when reordering is on
    /// and the table is not sorted. The press selects the row as a click
    /// would (a drag is not also a click).
    pub(super) fn reorder_drag_start(&self, at: Point) -> Option<DragFn> {
        let m = modifiers::current();
        // Not while sorted, or with groups, tree rows or details showing.
        if !self.can_reorder() || m.shift || m.command() || m.alt {
            return None;
        }
        let rows = self.0.rows.clone();
        let pos = rows.row_at(at)?;
        if pos < rows.frozen() {
            return None;
        }
        self.focus();
        self.press_row(pos, self.column_at(at));
        let this = self.clone();
        let mut current = pos;
        Some(Box::new(move |p: Point| {
            let view = rows.view();
            let y = p.y.clamp(view.y + rows.frozen() as f32 * rows.row_h(), view.y + view.h - 1.0);
            let Some(target) = rows.row_at(Point::new(view.x + 1.0, y)) else {
                return;
            };
            let target = target.max(rows.frozen());
            if target != current {
                this.move_display(current, target);
                current = target;
                rows.reveal(target);
                rows::fire(&this.rf().on_reordered, |f| f(&this));
            }
        }))
    }

    /// Move the row shown at `from` to where `to` is shown.
    fn move_display(&self, from: usize, to: usize) {
        let (a, b) = {
            match (self.row_at_pos(from), self.row_at_pos(to)) {
                (Some(a), Some(b)) => (a, b),
                _ => return,
            }
        };
        self.move_row(a, b);
    }

    /// Key hook: Alt+Up/Down move the current row up or down one place,
    /// when rows can be reordered (as for dragging).
    pub(super) fn reorder_key(&self, key: &Key) -> Option<bool> {
        let m = modifiers::current();
        if !m.alt || !matches!(key, Key::Up | Key::Down) || !self.can_reorder() {
            return None;
        }
        let rows = &self.0.rows;
        let pos = rows.sel().cursor().filter(|&p| rows.sel().contains(p))?;
        let target = if matches!(key, Key::Up) { pos.checked_sub(1)? } else { pos + 1 };
        if pos < rows.frozen() || target < rows.frozen() || target >= rows.len() {
            return Some(true);
        }
        self.move_display(pos, target);
        rows.reveal(target);
        rows::fire(&self.rf().on_reordered, |f| f(self));
        Some(true)
    }

    /// Whether rows can be moved now: reordering is on, the table is not
    /// sorted, and no groups, tree rows or details show.
    fn can_reorder(&self) -> bool {
        self.rf().reorder.get() && self.sort_keys().is_empty() && self.0.data_state.is_plain() && !self.is_loading()
    }

    /// The row action buttons in row rect `r`, right to left from the
    /// view's right edge.
    fn action_rects(&self, r: Rect) -> Vec<Rect> {
        let n = self.rf().actions.borrow().len();
        let view = self.0.rows.view();
        let size = (r.h - 6.0).clamp(ACTION_MIN, ACTION_MAX).min(r.h);
        let y = r.y + (r.h - size) / 2.0;
        let right = view.x + view.w - PAD_X / 2.0;
        (0..n).map(|i| rect(right - (n - i) as f32 * (size + ACTION_GAP) + ACTION_GAP, y, size, size)).collect()
    }

    /// The row action button under `at`, as (display position, index).
    pub(super) fn row_action_at(&self, at: Point) -> Option<(usize, usize)> {
        if self.rf().actions.borrow().is_empty() || self.is_loading() {
            return None;
        }
        let pos = self.0.rows.row_at(at)?;
        self.row_at_pos(pos)?;
        let r = self.0.rows.row_rect(pos);
        self.action_rects(r).iter().position(|b| b.contains(at)).map(|i| (pos, i))
    }

    pub(super) fn fire_row_action(&self, pos: usize, index: usize) {
        if let Some(row) = self.row_at_pos(pos) {
            rows::fire(&self.rf().on_action, |f| f(self, row, index));
        }
    }

    /// Paint hook: the row action buttons on row rect `r`, under the
    /// pointer at `mouse`.
    pub(super) fn paint_row_actions(&self, canvas: &mut Canvas, r: Rect, mouse: Point) {
        let icons = self.rf().actions.borrow().clone();
        if icons.is_empty() || self.0.rows.row_at(mouse).and_then(|p| self.row_at_pos(p)).is_none() {
            return;
        }
        let t = theme::current();
        let buttons = self.action_rects(r);
        let (Some(first), Some(last)) = (buttons.first(), buttons.last()) else { return };
        let back =
            rect(first.x - ACTION_GAP, first.y - 1.0, last.x + last.w - first.x + 2.0 * ACTION_GAP, first.h + 2.0);
        canvas.with_clip(self.0.rows.view(), |canvas| {
            canvas.fill_rounded_rect(back, t.radius.min(back.h / 2.0), t.surface);
            for (b, icon) in buttons.iter().zip(icons) {
                let lit = b.contains(mouse);
                if lit {
                    canvas.fill_rounded_rect(*b, t.radius.min(b.h / 2.0), t.hover);
                }
                let color = if lit { t.text } else { t.text_dim };
                icons::draw(canvas, icon, b.inset(b.w * 0.22), color);
            }
        });
    }

    /// The column type-to-jump matches against.
    fn jump_column(&self) -> usize {
        self.shown_order().first().copied().unwrap_or(0)
    }

    /// Key hook: typed text jumps to the next row whose first column starts
    /// with what was typed in the last second. Returns whether it was used.
    pub(super) fn type_to_jump(&self, s: &str) -> bool {
        let len = self.0.rows.len();
        if s.chars().any(char::is_control) || len == 0 || self.is_loading() {
            return false;
        }
        let now = crate::ui::animation::now();
        let fresh = self.rf().typed_at.get().is_none_or(|t| now.duration_since(t) > TYPE_RESET);
        self.rf().typed_at.set(Some(now));
        let prefix = {
            let mut typed = self.rf().typed.borrow_mut();
            if fresh {
                typed.clear();
            }
            typed.push_str(&s.to_lowercase());
            typed.clone()
        };
        // One key (or the same one again and again) moves on to the next
        // match; a longer prefix may stay on the current row.
        let mut chars = prefix.chars();
        let first = chars.next().unwrap_or_default();
        let repeat = chars.all(|c| c == first);
        let (needle, skip) = if repeat { (first.to_string(), 1) } else { (prefix, 0) };
        let cursor = self.0.rows.sel().cursor().map_or(len - 1, |c| c.min(len - 1));
        let start = if self.0.rows.sel().cursor().is_none() { 0 } else { (cursor + skip) % len };
        let col = self.jump_column();
        let found = (0..len).map(|k| (start + k) % len).find(|&pos| {
            self.row_at_pos(pos)
                .and_then(|r| self.cell(r, col))
                .is_some_and(|cell| cell.to_lowercase().starts_with(&needle))
        });
        if let Some(pos) = found {
            self.0.rows.reveal(pos);
            if self.0.rows.sel().move_to(pos, false) {
                self.fire_select();
            }
        }
        true
    }
}

/// Draw `s` at `at`, cut short with "…" if wider than `w`. Returns whether
/// it was cut.
pub(super) fn draw_cell_text(canvas: &mut Canvas, s: &str, at: Point, w: f32, color: Color) -> bool {
    let size = theme::current().font_size;
    let text = canvas.text();
    if text.measure(s, size).w <= w {
        canvas.draw_text(s, at, size, color);
        return false;
    }
    let room = w - text.measure(ELLIPSIS, size).w;
    let mut used = 0.0;
    let mut end = 0;
    let mut buf = [0u8; 4];
    for (i, c) in s.char_indices() {
        used += text.measure(c.encode_utf8(&mut buf), size).w;
        if used > room {
            break;
        }
        end = i + c.len_utf8();
    }
    let cut = format!("{}{ELLIPSIS}", s[..end].trim_end());
    canvas.draw_text(&cut, at, size, color);
    true
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use crate::prelude::*;

    fn table() -> Table {
        Table::new(["Name", "Size"]).rows([["beta", "10"], ["Alpha", "9"], ["gamma", "100"], ["delta", "1.5"]])
    }

    fn lay_out(t: &Table, text: &Text) {
        t.layout(text, Point::ZERO, Constraints::loose(Size::new(400.0, 300.0)));
    }

    fn click(t: &Table, p: Point) {
        let mut out = Vec::new();
        t.click(p, p, &mut out);
        out.into_iter().for_each(|a| a());
    }

    #[test]
    fn striped_and_hover_settings() {
        let t = table().striped(true).hover_highlight(false);
        assert!(t.0.row_features.striped.get());
        t.set_striped(false);
        assert!(!t.0.row_features.striped.get());
    }

    #[test]
    fn row_height_sets_body_rows_only() {
        let Ok(text) = Text::load_default() else { return };
        let t = table().row_height(40.0);
        lay_out(&t, &text);
        assert_eq!(t.0.rows.row_h(), 40.0);
        let header = t.0.header.get().h;
        assert!(header < 40.0, "the header keeps the theme's height");
        t.set_row_height(None);
        lay_out(&t, &text);
        assert_eq!(t.0.rows.row_h(), header);
    }

    #[test]
    fn grid_lines_and_border() {
        assert!(GridLines::Both.horizontal() && GridLines::Both.vertical());
        assert!(!GridLines::Horizontal.vertical() && !GridLines::Vertical.horizontal());
        assert!(!GridLines::None.horizontal());
        let t = table().grid_lines(GridLines::Vertical).bordered(false);
        assert_eq!(t.0.row_features.grid.get(), GridLines::Vertical);
        assert!(!t.0.row_features.bordered.get());
    }

    use super::GridLines;

    #[test]
    fn loading_blocks_row_clicks_and_empty_text_is_kept() {
        let Ok(text) = Text::load_default() else { return };
        let t = table().empty_text("No rows");
        assert_eq!(t.0.row_features.empty_text.borrow().as_deref(), Some("No rows"));
        lay_out(&t, &text);
        let row = Point::new(20.0, 1.0 + t.0.rows.row_h() * 1.5);
        t.set_loading(true);
        assert!(t.is_loading());
        click(&t, row);
        assert!(t.selected_rows().is_empty());
        assert!(!t.key(&Key::Text("b".into())));
        t.set_loading(false);
        click(&t, row);
        assert_eq!(t.selected_rows(), vec![0]);
    }

    #[test]
    fn row_numbers_make_a_gutter() {
        let Ok(text) = Text::load_default() else { return };
        let t = table().column_width(0, 100.0).row_numbers(true);
        lay_out(&t, &text);
        let gutter = t.gutter_w();
        assert!(gutter > 0.0);
        assert_eq!(t.spans()[0].x, 1.0 + gutter);
        // The header still sorts by the column right of the gutter.
        click(&t, Point::new(1.0 + gutter + 10.0, 5.0));
        assert_eq!(t.sort_order(), Some((0, SortOrder::Ascending)));
    }

    #[test]
    fn pinned_rows_stay_on_top_through_sorting() {
        let t = table();
        t.pin_row(2, true);
        assert_eq!(t.display_order(), vec![2, 0, 1, 3]);
        t.set_selected_rows([1]);
        t.sort_by(0, SortOrder::Ascending); // Alpha, beta, delta (gamma pinned)
        assert_eq!(t.display_order(), vec![2, 1, 0, 3]);
        assert_eq!(t.selected_rows(), vec![1]);
        t.pin_row(3, true);
        assert_eq!(t.pinned_rows(), vec![2, 3]);
        assert_eq!(t.display_order(), vec![2, 3, 1, 0]);
        assert_eq!(t.0.rows.frozen(), 2);
        t.pin_row(2, false);
        assert_eq!(t.display_order(), vec![3, 1, 0, 2]);
        t.set_rows([["x", "1"]]);
        assert!(t.pinned_rows().is_empty());
    }

    #[test]
    fn footer_sums_numeric_columns() {
        assert_eq!(Table::sum(0, &["1", "2", "x", ""]), Some("3".into()));
        assert_eq!(Table::sum(0, &["1.25", "2"]), Some("3.25".into()));
        assert_eq!(Table::sum(0, &["a"]), None);
        let t = table().footer(|col, values| match col {
            0 => Some(format!("{} rows", values.len())),
            _ => Table::sum(col, values),
        });
        assert_eq!(t.footer_text(0).as_deref(), Some("4 rows"));
        assert_eq!(t.footer_text(1).as_deref(), Some("120.5"));
        let Ok(text) = Text::load_default() else { return };
        lay_out(&t, &text);
        let footer = t.0.row_features.footer_rect.get();
        assert!(footer.h > 0.0);
        assert!(t.0.rows.view().y + t.0.rows.view().h <= footer.y);
    }

    #[test]
    fn truncated_cells_show_their_text_as_a_tooltip() {
        let Ok(text) = Text::load_default() else { return };
        let mut buf = vec![0u32; 400 * 300];
        let t = Table::new(["Name"]).rows([["a very long name that cannot fit"], ["short"]]).column_width(0, 60.0);
        Tooltip::attach(&t, "own");
        lay_out(&t, &text);
        let mut canvas = Canvas::new(&mut buf, 400, 300, 1.0, &text);
        t.paint(&mut canvas, &Input::default());
        let row_h = t.0.rows.row_h();
        let long = Point::new(20.0, 1.0 + row_h * 1.5);
        let short = Point::new(20.0, 1.0 + row_h * 2.5);
        t.cursor_at(long);
        assert_eq!(Tooltip::text(&t).as_deref(), Some("a very long name that cannot fit"));
        t.cursor_at(short);
        assert_eq!(Tooltip::text(&t).as_deref(), Some("own"));
    }

    #[test]
    fn dragging_a_row_reorders_the_data() {
        let Ok(text) = Text::load_default() else { return };
        let t = table().row_reorder(true);
        lay_out(&t, &text);
        let count = Rc::new(Cell::new(0));
        let c = count.clone();
        t.on_rows_reordered(move |_| c.set(c.get() + 1));
        let row_h = t.0.rows.row_h();
        let at = |i: usize| Point::new(20.0, 1.0 + row_h * (i as f32 + 1.5));
        let mut drag = t.drag_start(at(0)).expect("row drag");
        assert_eq!(t.selected_rows(), vec![0], "the press selects");
        drag(at(2));
        assert_eq!(count.get(), 1);
        assert_eq!(t.cell(2, 0).as_deref(), Some("beta"));
        assert_eq!(t.cell(0, 0).as_deref(), Some("Alpha"));
        assert_eq!(t.selected_rows(), vec![2], "selection follows the row");
        // Sorted: no reordering.
        t.sort_by(0, SortOrder::Ascending);
        assert!(t.drag_start(at(0)).is_none());
        t.clear_sort();
        // Pins follow their rows.
        t.pin_row(3, true);
        t.move_row(3, 0);
        assert_eq!(t.pinned_rows(), vec![0]);
        assert_eq!(t.cell(0, 0).as_deref(), Some("delta"));
    }

    #[test]
    fn alt_arrows_move_the_current_row() {
        let t = table().row_reorder(true);
        let count = Rc::new(Cell::new(0));
        let c = count.clone();
        t.on_rows_reordered(move |_| c.set(c.get() + 1));
        t.set_selected_rows([1]);
        let alt = Modifiers { alt: true, ..Modifiers::default() };
        modifiers::set(alt);
        assert!(t.key(&Key::Up));
        assert_eq!(t.cell(0, 0).as_deref(), Some("Alpha"));
        assert_eq!(t.selected_rows(), vec![0], "the selection follows");
        assert!(t.key(&Key::Up), "at the top: nothing moves");
        assert!(t.key(&Key::Down));
        assert!(t.key(&Key::Down));
        assert_eq!(t.cell(2, 0).as_deref(), Some("Alpha"));
        modifiers::set(Modifiers::default());
        assert_eq!(count.get(), 3);
        // Sorted: Alt+Down is an ordinary Down.
        t.sort_by(0, SortOrder::Ascending);
        modifiers::set(alt);
        t.key(&Key::Down);
        modifiers::set(Modifiers::default());
        assert_eq!(count.get(), 3);
    }

    #[test]
    fn row_action_buttons_on_hover() {
        let Ok(text) = Text::load_default() else { return };
        let t = table().row_actions([Icon::Copy, Icon::Close]);
        lay_out(&t, &text);
        let got = Rc::new(Cell::new(None));
        let g = got.clone();
        t.on_row_action(move |_, row, i| g.set(Some((row, i))));
        let row_h = t.0.rows.row_h();
        let r = t.0.rows.row_rect(2);
        let buttons = t.action_rects(r);
        assert_eq!(buttons.len(), 2);
        let close = Point::new(buttons[1].x + buttons[1].w / 2.0, buttons[1].y + buttons[1].h / 2.0);
        assert_eq!(t.row_action_at(close), Some((2, 1)));
        assert!(t.drag_start(close).is_none(), "no drag from a button");
        click(&t, close);
        assert_eq!(got.get(), Some((2, 1)));
        assert!(t.selected_rows().is_empty(), "a button does not select");
        // Painted while hovered.
        let mut buf = vec![0u32; 400 * 300];
        let mut canvas = Canvas::new(&mut buf, 400, 300, 1.0, &text);
        let input = Input { mouse: Some(close), ..Input::default() };
        t.paint(&mut canvas, &input);
        click(&t, Point::new(20.0, 1.0 + row_h * 1.5));
        assert_eq!(t.selected_rows(), vec![0]);
    }

    #[test]
    fn right_click_selects_and_reports_the_row() {
        let Ok(text) = Text::load_default() else { return };
        let t = table();
        lay_out(&t, &text);
        let got = Rc::new(RefCell::new(None));
        let g = got.clone();
        t.on_row_context(move |t, row, at| *g.borrow_mut() = Some((row, at, t.selected_rows())));
        let row_h = t.0.rows.row_h();
        let at = Point::new(20.0, 1.0 + row_h * 2.5);
        t.context_press(at);
        assert_eq!(*got.borrow(), Some((1, at, vec![1])));
        assert!(t.0.base.context().is_some());
    }

    #[test]
    fn typing_jumps_to_matching_rows() {
        let t = Table::new(["Name"]).rows([["apple"], ["banana"], ["blueberry"], ["cherry"], ["bean"]]);
        let typed = |s: &str| t.key(&Key::Text(s.into()));
        assert!(typed("b"));
        assert_eq!(t.selected_rows(), vec![1]);
        assert!(typed("b"), "the same key again moves on");
        assert_eq!(t.selected_rows(), vec![2]);
        assert!(typed("e")); // "bbe"? no: a new prefix "bbe" matches nothing
        assert_eq!(t.selected_rows(), vec![2]);
        // After a pause the prefix starts over.
        t.0.row_features.typed_at.set(crate::ui::animation::now().checked_sub(std::time::Duration::from_secs(2)));
        typed("b");
        typed("e");
        assert_eq!(t.selected_rows(), vec![4]);
        t.0.row_features.typed_at.set(None);
        typed("C");
        assert_eq!(t.selected_rows(), vec![3], "case does not matter");
    }
}
