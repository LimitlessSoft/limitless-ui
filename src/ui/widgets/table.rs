use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::rc::Rc;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::modifiers;
use crate::ui::theme;
use crate::ui::widget::{
    Action, Constraints, Cursor, DragFn, Input, Key, Sizing, Widget, WidgetBase,
};
use crate::ui::widgets::rows::{self, rect, Rows, SelectionMode, BORDER, PAD_X};
use crate::ui::widgets::table_data::{self, Line};

/// How close to a header edge the pointer must be to resize the column.
const EDGE_GRAB: f32 = 4.0;
const MIN_COLUMN: f32 = 24.0;
/// Bounds for a column's automatic width.
const AUTO_MIN: f32 = 60.0;
const AUTO_MAX: f32 = 400.0;
/// Rows measured for automatic column widths.
const MEASURE_LIMIT: usize = 200;
/// Size of the sort arrow, and the room it takes beside the title.
const ARROW: f32 = 8.0;
const ARROW_ROOM: f32 = ARROW + 6.0;

type SelectFn = Box<dyn FnMut(&Table)>;
type ActivateFn = Box<dyn FnMut(&Table, usize)>;

/// Which way a `Table` column is sorted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortOrder {
    Ascending,
    Descending,
}

/// Rows of text in columns, under a header. Only the rows in view are
/// drawn, so it stays fast with many thousands of rows.
///
/// ```ignore
/// let table = Table::new(["Name", "Size", "Kind"]).rows([
///     ["main.rs", "12", "Rust"],
///     ["README.md", "3", "Markdown"],
/// ]);
/// table.on_select(|t| println!("rows {:?}", t.selected_rows()));
/// ```
///
/// Click a header to sort by that column (again to reverse); numbers sort
/// as numbers. Drag a header's right edge to resize the column. Rows are
/// selected like in a `ListView` (Ctrl/Shift with
/// `SelectionMode::Multiple`, arrows, Enter or double-click to activate).
/// Shift+wheel or the bottom scrollbar scrolls sideways when the columns
/// are wider than the table.
///
/// Row indices in the API (`selected_rows`, `on_activate`, ...) are
/// positions in the data as added, whatever the current sort.
///
/// Cloning gives another handle to the same table, not a copy.
#[derive(Clone)]
pub struct Table(Rc<Inner>);

struct Column {
    title: String,
    /// Set by the user or by dragging; otherwise `auto` is used.
    width: Option<f32>,
    auto: f32,
}

impl Column {
    fn width(&self) -> f32 {
        self.width.unwrap_or(self.auto)
    }
}

struct Inner {
    base: WidgetBase,
    columns: RefCell<Vec<Column>>,
    data: RefCell<Vec<Vec<String>>>,
    /// Display position -> data row.
    order: RefCell<Vec<usize>>,
    sort: Cell<Option<(usize, SortOrder)>>,
    sortable: Cell<bool>,
    /// Selection positions are display positions.
    rows: Rows,
    header: Cell<Rect>,
    width: Cell<Sizing>,
    height: Cell<Sizing>,
    on_select: RefCell<Option<SelectFn>>,
    on_activate: RefCell<Option<ActivateFn>>,
    /// Filtering, grouping, trees, details, paging, sources: see `table_data`.
    data_state: table_data::State,
}

impl Table {
    pub fn new<S: Into<String>>(columns: impl IntoIterator<Item = S>) -> Self {
        let columns = columns
            .into_iter()
            .map(|s| Column {
                title: s.into(),
                width: None,
                auto: AUTO_MIN,
            })
            .collect();
        Table(Rc::new(Inner {
            base: WidgetBase::default(),
            columns: RefCell::new(columns),
            data: RefCell::new(Vec::new()),
            order: RefCell::new(Vec::new()),
            sort: Cell::new(None),
            sortable: Cell::new(true),
            rows: Rows::default(),
            header: Cell::new(Rect::default()),
            width: Cell::new(Sizing::Fill),
            height: Cell::new(Sizing::Fill),
            on_select: RefCell::new(None),
            on_activate: RefCell::new(None),
            data_state: table_data::State::default(),
        }))
    }

    /// Start with these rows (see `set_rows`).
    pub fn rows<R, S>(self, rows: impl IntoIterator<Item = R>) -> Self
    where
        R: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.set_rows(rows);
        self
    }

    /// Fix column `col`'s width (default: fits its title and first rows).
    pub fn column_width(self, col: usize, width: f32) -> Self {
        self.set_column_width(col, width);
        self
    }

    /// Single (default) or multiple selection.
    pub fn selection_mode(self, mode: SelectionMode) -> Self {
        self.0.rows.sel().set_mode(mode);
        self
    }

    /// Whether clicking a header sorts (default true).
    pub fn sortable(self, sortable: bool) -> Self {
        self.0.sortable.set(sortable);
        self
    }

    pub fn width(self, width: Sizing) -> Self {
        self.0.width.set(width);
        self
    }

    pub fn height(self, height: Sizing) -> Self {
        self.0.height.set(height);
        self
    }

    pub fn set_column_width(&self, col: usize, width: f32) {
        if let Some(c) = self.0.columns.borrow_mut().get_mut(col) {
            c.width = Some(width.max(MIN_COLUMN));
        }
    }

    /// Each column's current width.
    pub fn column_widths(&self) -> Vec<f32> {
        self.0.columns.borrow().iter().map(Column::width).collect()
    }

    pub fn column_count(&self) -> usize {
        self.0.columns.borrow().len()
    }

    /// How many data rows there are (from the source, if it has one).
    pub fn row_count(&self) -> usize {
        self.0.data_state.row_count(&self.0.data.borrow())
    }

    /// Row `row`'s cells, in data order.
    pub fn row(&self, row: usize) -> Option<Vec<String>> {
        self.0.data_state.row(&self.0.data.borrow(), row, self.column_count())
    }

    pub fn cell(&self, row: usize, col: usize) -> Option<String> {
        let data = self.0.data.borrow();
        self.0.data_state.cell(&data, row, col).map(|c| c.into_owned())
    }

    /// Replace all rows; clears the selection. The current sort is applied.
    /// Missing cells are blank.
    pub fn set_rows<R, S>(&self, rows: impl IntoIterator<Item = R>)
    where
        R: IntoIterator<Item = S>,
        S: Into<String>,
    {
        *self.0.data.borrow_mut() = rows
            .into_iter()
            .map(|r| r.into_iter().map(Into::into).collect())
            .collect();
        *self.0.order.borrow_mut() = (0..self.row_count()).collect();
        self.0.rows.sel().clear();
        self.0.rows.set_len(self.row_count());
        self.apply_sort();
    }

    /// Add a row at the end of the data (sorted into place if sorted).
    pub fn add_row<S: Into<String>>(&self, cells: impl IntoIterator<Item = S>) {
        let mut data = self.0.data.borrow_mut();
        data.push(cells.into_iter().map(Into::into).collect());
        self.0.order.borrow_mut().push(data.len() - 1);
        self.0.rows.set_len(data.len());
        drop(data);
        self.apply_sort();
    }

    /// Sort by column `col`.
    pub fn sort_by(&self, col: usize, order: SortOrder) {
        if col < self.column_count() {
            self.0.sort.set(Some((col, order)));
            self.apply_sort();
        }
    }

    /// The column sorted by and its order, if any.
    pub fn sort_order(&self) -> Option<(usize, SortOrder)> {
        self.0.sort.get()
    }

    /// Back to the order rows were added in.
    pub fn clear_sort(&self) {
        self.0.sort.set(None);
        self.apply_sort();
    }

    /// The data rows in the order shown (on this page, not inside closed
    /// groups or tree rows; group headers and detail text left out).
    pub fn display_order(&self) -> Vec<usize> {
        self.0.data_state.display_rows(&self.0.order.borrow())
    }

    /// The selected data rows, in display order.
    pub fn selected_rows(&self) -> Vec<usize> {
        let order = self.0.order.borrow();
        let indices = self.0.rows.sel().indices();
        indices.iter().filter_map(|&i| self.0.data_state.row_of(i, &order)).collect()
    }

    /// The data row last clicked or moved to, if it is selected.
    pub fn current_row(&self) -> Option<usize> {
        let sel = self.0.rows.sel();
        let i = sel.cursor().filter(|&i| sel.contains(i))?;
        self.0.data_state.row_of(i, &self.0.order.borrow())
    }

    /// Select these data rows and scroll the first shown into view. Does
    /// not call `on_select`.
    pub fn set_selected_rows(&self, rows: impl IntoIterator<Item = usize>) {
        let inverse = self.inverse();
        let positions: Vec<usize> = rows.into_iter().filter_map(|r| inverse.get(r).copied().flatten()).collect();
        self.0.rows.sel().select(positions);
        if let Some(i) = self.0.rows.sel().cursor() {
            self.0.rows.reveal(i);
        }
    }

    pub fn clear_selection(&self) {
        self.0.rows.sel().clear();
    }

    /// What to do when the user changes the selection.
    pub fn on_select(&self, f: impl FnMut(&Table) + 'static) {
        *self.0.on_select.borrow_mut() = Some(Box::new(f));
    }

    /// What to do on a double-click or Enter. Gets the data row.
    pub fn on_activate(&self, f: impl FnMut(&Table, usize) + 'static) {
        *self.0.on_activate.borrow_mut() = Some(Box::new(f));
    }

    /// Data row -> display position (`None` if not shown).
    pub(super) fn inverse(&self) -> Vec<Option<usize>> {
        self.0.data_state.positions(&self.0.order.borrow(), self.row_count())
    }

    /// Reorder rows for the current sort (then filter, group, page: see
    /// `table_data`), keeping the same data rows selected.
    pub(super) fn apply_sort(&self) {
        let i = &self.0;
        i.data_state.rebuild(&i.data.borrow(), i.sort.get(), &i.order, &i.rows);
        self.page_changed();
    }

    /// The parts `table_data` works with.
    pub(super) fn parts(&self) -> table_data::Parts<'_> {
        table_data::Parts {
            order: &self.0.order,
            rows: &self.0.rows,
            state: &self.0.data_state,
        }
    }

    pub(super) fn fire_select(&self) {
        rows::fire(&self.0.on_select, |f| f(self));
    }

    fn fire_activate(&self, pos: usize) {
        let Some(row) = self.0.data_state.row_of(pos, &self.0.order.borrow()) else {
            return;
        };
        rows::fire(&self.0.on_activate, |f| f(self, row));
    }

    fn press_row(&self, pos: usize) {
        let rows = &self.0.rows;
        let double = rows.double_click(pos);
        if rows.sel().click(pos, modifiers::current()) {
            self.fire_select();
        }
        if double {
            self.fire_activate(pos);
        }
    }

    /// The header was clicked on column `col`: sort by it, or reverse.
    fn press_header(&self, col: usize) {
        if !self.0.sortable.get() {
            return;
        }
        let order = match self.0.sort.get() {
            Some((c, SortOrder::Ascending)) if c == col => SortOrder::Descending,
            _ => SortOrder::Ascending,
        };
        self.sort_by(col, order);
    }

    /// Left edge of each column on screen, plus the right edge of the last.
    fn edges(&self) -> Vec<f32> {
        let mut x = self.0.header.get().x - self.0.rows.scroll_x();
        let mut edges = vec![x];
        for c in self.0.columns.borrow().iter() {
            x += c.width();
            edges.push(x);
        }
        edges
    }

    /// The column whose right edge is under `at` in the header.
    fn edge_at(&self, at: Point) -> Option<usize> {
        if !self.0.header.get().contains(at) {
            return None;
        }
        let edges = self.edges();
        (1..edges.len())
            .rev()
            .find(|&i| (at.x - edges[i]).abs() <= EDGE_GRAB)
            .map(|i| i - 1)
    }

    /// The column under `at` in the header.
    fn header_column_at(&self, at: Point) -> Option<usize> {
        if !self.0.header.get().contains(at) {
            return None;
        }
        let edges = self.edges();
        (0..edges.len() - 1).find(|&i| at.x >= edges[i] && at.x < edges[i + 1])
    }
}

/// Numbers compare as numbers, anything else as case-insensitive text.
pub(super) fn compare(a: &str, b: &str) -> Ordering {
    match (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
        (Ok(x), Ok(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
        _ => a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)),
    }
}

impl Widget for Table {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let font = theme::current().font_size;
        let row_h = rows::row_height(text);
        {
            let data = self.0.data.borrow();
            let ds = &self.0.data_state;
            let sample = ds.row_count(&data).min(MEASURE_LIMIT);
            for (i, col) in self.0.columns.borrow_mut().iter_mut().enumerate() {
                if col.width.is_some() {
                    continue;
                }
                let title = text.measure(&col.title, font).w + ARROW_ROOM;
                let cells = (0..sample)
                    .filter_map(|r| ds.cell(&data, r, i))
                    .map(|s| text.measure(&s, font).w)
                    .fold(title, f32::max);
                col.auto = (cells + 2.0 * PAD_X).clamp(AUTO_MIN, AUTO_MAX);
            }
        }
        let content_w: f32 = self.column_widths().iter().sum();
        let filter_h = self.0.data_state.filter_height(row_h);
        let natural = Size::new(
            content_w + 2.0 * BORDER + rows::SCROLLBAR,
            rows::natural_height(row_h, row_h + filter_h),
        );
        let size = rows::size(constraints, self.0.width.get(), self.0.height.get(), natural);
        let r = Rect::new(origin, size);
        self.0.base.set_rect(r);
        let inner = r.inset(BORDER);
        let top = row_h + filter_h;
        let body = rect(inner.x, inner.y + top, inner.w, inner.h - top);
        let lines = self.0.order.borrow().len();
        self.0.rows.layout(body, row_h, lines, content_w);
        let view = self.0.rows.view();
        self.0.header.set(rect(inner.x, inner.y, view.w, row_h.min(inner.h)));
        let filter = rect(inner.x, inner.y + row_h, view.w, filter_h.min(inner.h - row_h));
        self.0.data_state.set_filter_rect(filter);
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let focused = self.has_focus();
        let rows = &self.0.rows;
        rows.paint_frame(canvas, self.rect(), focused);
        let columns = self.0.columns.borrow();
        let edges = self.edges();
        let view = rows.view();
        let line_h = canvas.text().line_height(t.font_size);

        // Columns at least partly in view.
        let shown: Vec<usize> = (0..columns.len())
            .filter(|&c| edges[c + 1] > view.x && edges[c] < view.x + view.w)
            .collect();
        let data = self.0.data.borrow();
        let order = self.0.order.borrow();
        let ds = &self.0.data_state;
        rows.paint(canvas, input, focused, |canvas, pos, r, color| {
            // Group headers and detail text are drawn by `table_data`; data
            // rows may start with chevrons (details, tree) in column 0.
            let (row, lead) = match ds.line(pos, &order) {
                Line::Row { row, depth } => (row, ds.paint_lead(canvas, row, depth, r, color)),
                line => return ds.paint_line(canvas, line, r, view, color),
            };
            let y = r.y + (r.h - line_h) / 2.0;
            for &c in &shown {
                let Some(cell) = ds.cell(&data, row, c) else { continue };
                let lead = if c == 0 { lead } else { 0.0 };
                let x = edges[c] + PAD_X + lead;
                let cell_rect = rect(x, r.y, edges[c + 1] - edges[c] - 2.0 * PAD_X - lead, r.h);
                canvas.with_clip(cell_rect, |canvas| {
                    canvas.draw_text(&cell, Point::new(cell_rect.x, y), t.font_size, color);
                });
            }
        });
        ds.paint_filter_row(canvas, &edges, &shown, focused);

        // The header, on top of the rows.
        let header = self.0.header.get();
        // Spans the scrollbar too; rounded at the top like the frame.
        let inner = self.rect().inset(BORDER);
        let bar = rect(inner.x, header.y, inner.w, header.h);
        canvas.fill_rounded_rect(bar, t.radius - BORDER, t.border);
        canvas.fill_rect(rect(bar.x, bar.y + bar.h / 2.0, bar.w, bar.h / 2.0), t.border);
        canvas.with_clip(header, |canvas| {
            let hover = input.mouse.and_then(|p| self.header_column_at(p));
            let resizing = input.mouse.and_then(|p| self.edge_at(p));
            let sort = self.0.sort.get();
            for &c in &shown {
                let cell = rect(edges[c], header.y, edges[c + 1] - edges[c], header.h);
                if hover == Some(c) && resizing.is_none() && self.0.sortable.get() {
                    canvas.fill_rect(cell, t.hover);
                }
                // The divider at the right edge.
                let divider = if resizing == Some(c) { t.accent } else { t.surface };
                canvas.fill_rect(rect(cell.x + cell.w - 1.0, cell.y + 4.0, 1.0, cell.h - 8.0), divider);
                let arrow = matches!(sort, Some((s, _)) if s == c);
                let room = if arrow { ARROW_ROOM } else { 0.0 };
                let title = rect(cell.x + PAD_X, cell.y, cell.w - 2.0 * PAD_X - room, cell.h);
                canvas.with_clip(title, |canvas| {
                    let at = Point::new(title.x, cell.y + (cell.h - line_h) / 2.0);
                    canvas.draw_text(&columns[c].title, at, t.font_size, t.text);
                });
                if let Some((_, dir)) = sort.filter(|_| arrow) {
                    let cx = cell.x + cell.w - PAD_X - ARROW / 2.0;
                    let cy = cell.y + cell.h / 2.0;
                    let (h, w) = (ARROW * 0.3, ARROW / 2.0);
                    let (tip, base) = match dir {
                        SortOrder::Ascending => (cy - h, cy + h),
                        SortOrder::Descending => (cy + h, cy - h),
                    };
                    canvas.fill_triangle(
                        Point::new(cx, tip),
                        Point::new(cx - w, base),
                        Point::new(cx + w, base),
                        t.text_dim,
                    );
                }
            }
        });
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let r = self.rect();
        if !(r.contains(press) && r.contains(release)) {
            return;
        }
        let rows = &self.0.rows;
        let header = self.header_column_at(press).filter(|&c| self.header_column_at(release) == Some(c));
        let row = rows.row_at(press).filter(|&i| rows.row_at(release) == Some(i));
        let edges = self.edges();
        let ds = &self.0.data_state;
        let filter = ds.filter_column_at(press, &edges).filter(|&c| ds.filter_column_at(release, &edges) == Some(c));
        let this = self.clone();
        out.push(Box::new(move || {
            this.focus();
            this.focus_filter(filter);
            if let Some(c) = header {
                this.press_header(c);
            } else if let Some(i) = row {
                // Group headers, detail text and chevrons: see `table_data`.
                if !this.press_data(i, release) {
                    this.press_row(i);
                }
            }
        }));
    }

    fn drag_start(&self, at: Point) -> Option<DragFn> {
        if let Some(col) = self.edge_at(at) {
            let start = self.column_widths()[col];
            let this = self.clone();
            return Some(Box::new(move |p: Point| {
                this.set_column_width(col, start + p.x - at.x);
            }));
        }
        self.0.rows.drag_start(at)
    }

    fn cursor_at(&self, at: Point) -> Option<Cursor> {
        self.edge_at(at).map(|_| Cursor::ResizeColumn)
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        self.rect().contains(at) && self.0.rows.wheel(delta)
    }

    fn key(&self, key: &Key) -> bool {
        // The filter row, groups, trees, details and pages: see `table_data`.
        if let Some(handled) = self.data_key(key) {
            return handled;
        }
        match key {
            Key::Enter => {
                let sel = self.0.rows.sel();
                if let Some(pos) = sel.cursor().filter(|&i| sel.contains(i)) {
                    self.fire_activate(pos);
                }
            }
            _ => match self.0.rows.key(key) {
                Some(changed) => {
                    if changed {
                        self.fire_select();
                    }
                }
                None => return false,
            },
        }
        true
    }

    fn blur(&self) {
        self.0.data_state.blur();
    }

    fn focusable(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use crate::prelude::*;

    fn table() -> Table {
        Table::new(["Name", "Size"]).rows([
            ["beta", "10"],
            ["Alpha", "9"],
            ["gamma", "100"],
        ])
    }

    #[test]
    fn sorting_keeps_the_selected_data_rows() {
        let t = table();
        t.set_selected_rows([2]);
        t.sort_by(1, SortOrder::Ascending); // numeric: 9, 10, 100
        assert_eq!(t.display_order(), vec![1, 0, 2]);
        assert_eq!(t.selected_rows(), vec![2]);
        t.sort_by(0, SortOrder::Descending);
        assert_eq!(t.display_order(), vec![2, 0, 1]);
        t.key(&Key::Down); // display position 1 = data row 0
        assert_eq!(t.selected_rows(), vec![0]);
        t.clear_sort();
        assert_eq!(t.display_order(), vec![0, 1, 2]);
        t.add_row(["delta", "1"]);
        assert_eq!(t.row_count(), 4);
    }

    #[test]
    fn header_click_sorts_and_edge_drag_resizes() {
        let Ok(text) = Text::load_default() else { return };
        let t = table().column_width(0, 100.0).column_width(1, 80.0);
        t.layout(&text, Point::ZERO, Constraints::loose(Size::new(400.0, 300.0)));
        let activated = Rc::new(Cell::new(None));
        let a = activated.clone();
        t.on_activate(move |_, row| a.set(Some(row)));
        let click = |p: Point| {
            let mut out = Vec::new();
            t.click(p, p, &mut out);
            out.into_iter().for_each(|a| a());
        };
        let header = Point::new(50.0, 5.0);
        click(header);
        assert_eq!(t.sort_order(), Some((0, SortOrder::Ascending)));
        click(header);
        assert_eq!(t.sort_order(), Some((0, SortOrder::Descending)));

        let edge = Point::new(1.0 + 100.0, 5.0);
        assert_eq!(t.cursor_at(edge), Some(Cursor::ResizeColumn));
        let mut drag = t.drag_start(edge).expect("resize drag");
        drag(Point::new(edge.x + 30.0, 5.0));
        assert_eq!(t.column_widths(), vec![130.0, 80.0]);

        // Double-click the first row shown: "gamma" (data row 2).
        let row_h = t.0.rows.row_h();
        let first = Point::new(20.0, 1.0 + row_h * 1.5);
        click(first);
        click(first);
        assert_eq!(activated.get(), Some(2));
    }
}
