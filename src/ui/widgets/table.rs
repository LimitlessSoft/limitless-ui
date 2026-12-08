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
use crate::ui::widgets::table_cells::CellState;
use crate::ui::widgets::table_columns::ColumnState;
use crate::ui::widgets::table_data::{self, Line};
use crate::ui::widgets::table_rows::RowFeatures;

pub use crate::ui::widgets::table_columns::TableLayout;

pub(super) const MIN_COLUMN: f32 = 24.0;
/// Bounds for a column's automatic width.
const AUTO_MIN: f32 = 60.0;
const AUTO_MAX: f32 = 400.0;
/// Rows measured for automatic column widths.
const MEASURE_LIMIT: usize = 200;
/// Size of the sort arrow, and the room it takes beside the title.
pub(super) const ARROW: f32 = 8.0;
pub(super) const ARROW_ROOM: f32 = ARROW + 6.0;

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
/// as numbers. Shift+click adds further sort keys. Drag a header's right
/// edge to resize the column (double-click it to fit the content), drag a
/// header to move the column, right-click the header to show or hide
/// columns. Rows are
/// selected like in a `ListView` (Ctrl/Shift with
/// `SelectionMode::Multiple`, arrows, Enter or double-click to activate).
/// Shift+wheel or the bottom scrollbar scrolls sideways when the columns
/// are wider than the table.
///
/// Row indices in the API (`selected_rows`, `on_activate`, ...) are
/// positions in the data as added, whatever the current sort. Likewise
/// column indices are data columns, whatever order they are shown in.
///
/// Cloning gives another handle to the same table, not a copy.
#[derive(Clone)]
pub struct Table(pub(super) Rc<Inner>);

pub(super) struct Column {
    pub(super) title: String,
    /// Set by the user or by dragging; otherwise `auto` is used.
    pub(super) width: Option<f32>,
    auto: f32,
}

impl Column {
    pub(super) fn width(&self) -> f32 {
        self.width.unwrap_or(self.auto)
    }
}

pub(super) struct Inner {
    pub(super) base: WidgetBase,
    pub(super) columns: RefCell<Vec<Column>>,
    pub(super) data: RefCell<Vec<Vec<String>>>,
    /// Display position -> data row.
    pub(super) order: RefCell<Vec<usize>>,
    pub(super) sortable: Cell<bool>,
    /// Selection positions are display positions.
    pub(super) rows: Rows,
    /// The column titles row.
    pub(super) header: Cell<Rect>,
    /// Column visibility, order, sort keys, ... (see `table_columns`).
    pub(super) colx: ColumnState,
    width: Cell<Sizing>,
    height: Cell<Sizing>,
    on_select: RefCell<Option<SelectFn>>,
    on_activate: RefCell<Option<ActivateFn>>,
    /// Stripes, grid lines, pinned rows, footer... (see `table_rows`).
    pub(super) row_features: RowFeatures,
    /// Cell cursor, editing, undo, renderers: see `table_cells`.
    pub(super) cells: CellState,
    /// Filtering, grouping, trees, details, paging, sources: see `table_data`.
    pub(super) data_state: table_data::State,
}

impl Table {
    pub fn new<S: Into<String>>(columns: impl IntoIterator<Item = S>) -> Self {
        let columns: Vec<Column> = columns
            .into_iter()
            .map(|s| Column {
                title: s.into(),
                width: None,
                auto: AUTO_MIN,
            })
            .collect();
        let colx = ColumnState::new(columns.len());
        let table = Table(Rc::new(Inner {
            base: WidgetBase::default(),
            columns: RefCell::new(columns),
            data: RefCell::new(Vec::new()),
            order: RefCell::new(Vec::new()),
            sortable: Cell::new(true),
            rows: Rows::default(),
            header: Cell::new(Rect::default()),
            colx,
            width: Cell::new(Sizing::Fill),
            height: Cell::new(Sizing::Fill),
            on_select: RefCell::new(None),
            on_activate: RefCell::new(None),
            row_features: RowFeatures::default(),
            cells: CellState::default(),
            data_state: table_data::State::default(),
        }));
        table.install_header_menu();
        table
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

    /// Each data column's current width (hidden ones too).
    pub fn column_widths(&self) -> Vec<f32> {
        (0..self.column_count()).map(|c| self.width_of(c)).collect()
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
        self.clear_pins();
        self.0.rows.sel().clear();
        self.0.rows.set_len(self.row_count());
        self.reset_cells();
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

    /// Sort by column `col` alone.
    pub fn sort_by(&self, col: usize, order: SortOrder) {
        if col < self.column_count() {
            self.set_sort_keys([(col, order)]);
        }
    }

    /// The column sorted by first and its order, if any (see `sort_keys`).
    pub fn sort_order(&self) -> Option<(usize, SortOrder)> {
        self.sort_keys().first().copied()
    }

    /// Back to the order rows were added in.
    pub fn clear_sort(&self) {
        self.set_sort_keys([]);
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

    /// The data row at display position `pos` (`None` for group headers
    /// and detail text).
    pub(super) fn row_at_pos(&self, pos: usize) -> Option<usize> {
        self.0.data_state.row_of(pos, &self.0.order.borrow())
    }

    /// The display position of data row `row`, if shown.
    pub(super) fn pos_of_row(&self, row: usize) -> Option<usize> {
        let order = self.0.order.borrow();
        let ds = &self.0.data_state;
        if ds.is_plain() {
            return order.iter().position(|&r| r == row);
        }
        (0..order.len()).find(|&p| ds.row_of(p, &order) == Some(row))
    }

    /// Reorder rows for the current sort keys (then filter, group, page:
    /// see `table_data`; pinned rows first), keeping the same data rows
    /// selected.
    pub(super) fn apply_sort(&self) {
        let i = &self.0;
        let first = self.sort_keys().first().copied();
        let arrange = |order: &mut Vec<usize>| {
            self.sort_rows(order);
            self.pin_to_front(order);
        };
        i.data_state.rebuild(&i.data.borrow(), &arrange, first, &i.order, &i.rows);
        self.update_frozen();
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

    /// Where row chevrons (tree, details) start: the first shown column.
    pub(super) fn lead_x(&self) -> f32 {
        self.spans().first().map_or(self.0.rows.view().x, |s| s.x)
    }

    pub(super) fn fire_select(&self) {
        rows::fire(&self.0.on_select, |f| f(self));
    }

    pub(super) fn fire_activate(&self, pos: usize) {
        let Some(row) = self.row_at_pos(pos) else {
            return;
        };
        rows::fire(&self.0.on_activate, |f| f(self, row));
    }

    pub(super) fn press_row(&self, pos: usize, col: Option<usize>, at: Point) {
        let rows = &self.0.rows;
        let double = rows.double_click(pos);
        if self.press_cell(pos, col, at, double) {
            return;
        }
        if rows.sel().click(pos, modifiers::current()) {
            self.fire_select();
        }
        if double {
            self.fire_activate(pos);
        }
    }

    /// The header was clicked on column `col`: sort by it, or reverse.
    /// With Shift, add it as a further sort key.
    pub(super) fn press_header(&self, col: usize) {
        if !self.0.sortable.get() {
            return;
        }
        self.sort_click(col, modifiers::current().shift);
    }

    /// The data column under `at` in the rows (by x only).
    pub(super) fn column_at(&self, at: Point) -> Option<usize> {
        self.spans_in_view().into_iter().find(|s| at.x >= s.left && at.x < s.x + s.w).map(|s| s.col)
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
        let head_h = rows::row_height(text);
        let row_h = self.body_row_height(head_h);
        let foot_h = self.footer_height(row_h);
        self.measure_gutter(text);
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
        // Column hooks: fit requested columns, extra header row for groups.
        self.apply_fits(text);
        let header_h = head_h * self.header_rows() as f32;
        let filter_h = self.0.data_state.filter_height(row_h);
        let content_w = self.content_width() + self.gutter_w();
        let natural = Size::new(
            content_w + 2.0 * BORDER + rows::SCROLLBAR,
            rows::natural_height(row_h, header_h + filter_h + foot_h),
        );
        let size = rows::size(constraints, self.0.width.get(), self.0.height.get(), natural);
        let r = Rect::new(origin, size);
        self.0.base.set_rect(r);
        let inner = r.inset(BORDER);
        let top = header_h + filter_h;
        let body = rect(inner.x, inner.y + top, inner.w, inner.h - top - foot_h);
        let lines = self.0.order.borrow().len();
        self.0.rows.layout(body, row_h, lines, content_w);
        // Column hook: stretch columns share the room left in the view.
        let stretched = self.stretch(content_w, self.0.rows.view().w);
        if stretched != content_w {
            self.0.rows.layout(body, row_h, lines, stretched);
        }
        let view = self.0.rows.view();
        let title_y = inner.y + header_h - head_h;
        self.0.header.set(rect(inner.x, title_y, view.w, head_h.min(inner.h)));
        let filter = rect(inner.x, inner.y + header_h, view.w, filter_h.min((inner.h - header_h).max(0.0)));
        self.0.data_state.set_filter_rect(filter);
        self.place_footer(inner, view.w, foot_h);
        self.layout_cells(text);
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let focused = self.has_focus();
        let rows = &self.0.rows;
        self.paint_frame(canvas, focused);

        // Shown columns at least partly in view (column hook).
        let shown = self.spans_in_view();
        let data = self.0.data.borrow();
        let order = self.0.order.borrow();
        let cells = self.cell_paint(focused);
        let ds = &self.0.data_state;
        let view = rows.view();
        let lead_x = self.lead_x();
        let first_col = self.spans().first().map(|s| s.col);
        self.begin_row_paint();
        // While loading, a message shows instead of the rows.
        if !self.is_loading() {
            rows.paint(canvas, input, focused, |canvas, pos, r, color| {
                // Group headers and detail text are drawn by `table_data`;
                // data rows may start with chevrons (details, tree).
                let (row, lead) = match ds.line(pos, &order) {
                    Line::Row { row, depth } => {
                        let at = rect(lead_x, r.y, r.w, r.h);
                        (row, ds.paint_lead(canvas, row, depth, at, color))
                    }
                    line => return ds.paint_line(canvas, line, r, view, color),
                };
                for s in &shown {
                    let Some(cell) = ds.cell(&data, row, s.col) else { continue };
                    let lead = if Some(s.col) == first_col { lead } else { 0.0 };
                    let full = rect(s.x + lead, r.y, s.w - lead, r.h);
                    canvas.with_clip(s.clip(r.y, r.h), |canvas| {
                        if self.paint_cell(&cells, canvas, (pos, row, s.col), &cell, full, s.align, color) {
                            self.note_truncated(pos, s.col);
                        }
                    });
                }
                self.paint_row_extras(canvas, pos, r, color);
            });
        }
        drop((data, order));
        self.paint_editor(canvas);
        self.paint_body_extras(canvas, &shown);
        ds.paint_filter_row(canvas, &shown, focused);

        // The header, on top of the rows (column hook).
        self.paint_header(canvas, input, &shown);
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let r = self.rect();
        if !(r.contains(press) && r.contains(release)) {
            return;
        }
        let rows = &self.0.rows;
        let header = self.header_column_at(press).filter(|&c| self.header_column_at(release) == Some(c));
        let row = rows.row_at(press).filter(|&i| rows.row_at(release) == Some(i));
        let row = row.filter(|_| !self.is_loading());
        let col = self.column_at(press).filter(|&c| self.column_at(release) == Some(c));
        let spans = self.spans_in_view();
        let ds = &self.0.data_state;
        let filter = ds.filter_column_at(press, &spans).filter(|&c| ds.filter_column_at(release, &spans) == Some(c));
        let this = self.clone();
        out.push(Box::new(move || {
            this.focus();
            this.focus_filter(filter);
            if let Some(c) = header {
                this.press_header(c);
            } else if let Some(i) = row {
                // Group headers, detail text and chevrons: see `table_data`.
                if !this.press_data(i, release) {
                    this.press_row(i, col, release);
                }
            }
        }));
    }

    fn drag_start(&self, at: Point) -> Option<DragFn> {
        // Column hook: resize, fit or move columns from the header.
        if let Some(drag) = self.header_drag(at) {
            return Some(drag);
        }
        if let Some(drag) = self.reorder_drag_start(at) {
            return Some(drag);
        }
        self.0.rows.drag_start(at)
    }

    fn cursor_at(&self, at: Point) -> Option<Cursor> {
        self.update_cell_tip(at);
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
        if let Some(used) = self.cells_key(key) {
            return used;
        }
        match key {
            Key::Text(typed) => return self.type_to_jump(typed),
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
        self.commit_edit();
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

/// Features from different table modules working together.
#[cfg(test)]
mod combined_tests {
    use crate::prelude::*;

    fn table() -> Table {
        Table::new(["Name", "Team", "Score"]).rows([
            ["ana", "red", "10"],
            ["bo", "blue", "9"],
            ["cy", "red", "100"],
            ["di", "blue", "1.5"],
        ])
    }

    fn lay_out_and_paint(t: &Table, text: &Text) {
        let mut buf = vec![0u32; 500 * 300];
        t.layout(text, Point::ZERO, Constraints::loose(Size::new(500.0, 300.0)));
        let mut canvas = Canvas::new(&mut buf, 500, 300, 1.0, text);
        t.paint(&mut canvas, &Input::default());
    }

    #[test]
    fn sort_keys_column_types_filter_and_pins() {
        let t = table().column_type(2, ColumnType::Number);
        t.set_sort_keys([(1, SortOrder::Ascending), (2, SortOrder::Descending)]);
        assert_eq!(t.display_order(), vec![1, 3, 2, 0]);
        t.pin_row(0, true);
        assert_eq!(t.display_order(), vec![0, 1, 3, 2]);
        t.set_search("blue");
        assert_eq!(t.display_order(), vec![1, 3]);
    }

    #[test]
    fn copy_and_export_follow_hidden_and_moved_columns() {
        let t = table();
        t.set_column_visible(1, false);
        t.set_column_order([2, 0, 1]);
        t.set_selected_rows([0]);
        assert_eq!(t.copy_selection(), "10\tana");
        assert!(t.to_csv().starts_with("Score,Name\n10,ana\n"));
    }

    #[test]
    fn cell_navigation_walks_shown_columns() {
        let t = table().selection_unit(SelectionUnit::Cell);
        t.set_column_order([2, 0, 1]);
        t.set_column_visible(0, false);
        t.set_current_cell(0, 2);
        t.key(&Key::Right);
        assert_eq!(t.current_cell(), Some((0, 1)));
        t.key(&Key::Home);
        assert_eq!(t.current_cell(), Some((0, 2)));
    }

    #[test]
    fn grouping_with_cells_footer_and_paint() {
        let Ok(text) = Text::load_default() else { return };
        let t = table()
            .group_by(Some(1))
            .editable(true)
            .row_numbers(true)
            .striped(true)
            .grid_lines(GridLines::Both)
            .frozen_columns(1)
            .footer(|col, values| (col == 2).then(|| Table::sum(col, values)).flatten());
        lay_out_and_paint(&t, &text);
        // Group headers are not data rows.
        assert_eq!(t.display_order().len(), 4);
        assert_eq!(t.footer_text(2).as_deref(), Some("120.5"));
        assert!(t.edit_cell(0, 0));
        t.key(&Key::Text("x".into()));
        t.key(&Key::Enter);
        assert_eq!(t.cell(0, 0).as_deref(), Some("anax"));
        lay_out_and_paint(&t, &text);
    }

    #[test]
    fn moving_rows_keeps_cell_state_on_the_same_rows() {
        let t = table().editable(true);
        assert!(t.edit_cell(2, 0));
        t.key(&Key::Text("z".into()));
        t.key(&Key::Enter);
        t.move_row(2, 0);
        assert_eq!(t.cell(0, 0).as_deref(), Some("cyz"));
        assert!(t.undo());
        assert_eq!(t.cell(0, 0).as_deref(), Some("cy"));
    }

    struct Big;
    impl TableSource for Big {
        fn row_count(&self) -> usize {
            1_000_000
        }
        fn cell(&self, row: usize, col: usize) -> String {
            format!("{row}:{col}")
        }
    }

    #[test]
    fn source_tables_paint_with_column_and_row_features() {
        let Ok(text) = Text::load_default() else { return };
        let t = Table::with_source(["A", "B"], Big).row_numbers(true).frozen_columns(1).striped(true);
        t.set_column_order([1, 0]);
        lay_out_and_paint(&t, &text);
        t.set_selected_rows([5]);
        assert_eq!(t.copy_selection(), "5:1\t5:0");
    }
}
