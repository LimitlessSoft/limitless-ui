use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::rc::Rc;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessAction, AccessNode, AccessRole, AccessText};
use crate::ui::modifiers;
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Cursor, DragFn, Input, Key, Sizing, TextInput, Widget, WidgetBase};
use crate::ui::widgets::editor::Editor;
use crate::ui::widgets::rows::{self, rect, Rows, SelectionMode, BORDER, PAD_X, PAD_Y};
use crate::ui::widgets::table_cells::CellState;
use crate::ui::widgets::table_columns::{ColumnState, Span};
use crate::ui::widgets::table_data::{self, Line};
use crate::ui::widgets::table_format::FormatState;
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
type EditFn = Box<dyn FnMut(&Table, usize, usize, &str) -> bool>;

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
/// header to move the column, right-click a title for the column menu
/// (sort, filter by value, group, fit, freeze, hide, choose columns).
/// Rows are
/// selected like in a `ListView` (Ctrl/Shift with
/// `SelectionMode::Multiple`, arrows, Enter or double-click to activate).
/// Shift+wheel or the bottom scrollbar scrolls sideways when the columns
/// are wider than the table.
///
/// Row indices in the API (`selected_rows`, `on_activate`, ...) are
/// positions in the data as added, whatever the current sort. Likewise
/// column indices are data columns, whatever order they are shown in.
///
/// With `editable(true)` cells can be changed in place:
///
/// ```ignore
/// let table = Table::new(["Item", "Qty"]).rows([["Apples", "3"]])
///     .editable(true)
///     .column_editable(0, false); // names stay fixed
/// table.on_edit(|_, row, col, text| {
///     println!("row {row} col {col} -> {text}");
///     text.parse::<u32>().is_ok() // false keeps the old text
/// });
/// ```
///
/// Click a cell to make it current (Left/Right move between cells), then
/// double-click, press Enter or just start typing to edit it. Enter keeps
/// the new text, Escape drops it, Tab/Shift+Tab keep it and edit the
/// next/previous editable cell, Up/Down keep it and move rows. Clicking
/// elsewhere or leaving the table also keeps it. While editing is on,
/// Enter and double-click edit instead of calling `on_activate`, except on
/// columns that are not editable. Ctrl+Enter keeps the text in every
/// selected cell. When not editing: Ctrl+V pastes tab-separated blocks
/// (e.g. from a spreadsheet), Ctrl+X cuts, Delete clears, and Ctrl+Z /
/// Ctrl+Y undo and redo (see `undo`, `paste_text`, `fill_down`).
///
/// Values can be shown formatted (`column_format`), styled by rules
/// (`format_rule`) and summed up in the footer and group rows
/// (`column_aggregate`); see `CellFormat`, `FormatRule` and `Aggregate`.
///
/// Cloning gives another handle to the same table, not a copy.
#[derive(Clone)]
pub struct Table(pub(super) Rc<Inner>);

pub(super) struct Column {
    pub(super) title: String,
    /// Whether its cells can be edited when the table is editable.
    editable: bool,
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
    /// Cell cursor and selection, copying, renderers: see `table_cells`.
    pub(super) cells: CellState,
    editable: Cell<bool>,
    /// The current column in row mode: where Enter or typing starts editing.
    col: Cell<usize>,
    /// The cell being edited: (data row, column).
    pub(super) editing: Cell<Option<(usize, usize)>>,
    pub(super) editor: Editor,
    pub(super) on_edit: RefCell<Option<EditFn>>,
    /// Filtering, grouping, trees, details, paging, sources: see `table_data`.
    pub(super) data_state: table_data::State,
    /// Formats, conditional formats, aggregates and find: see `table_format`.
    pub(super) fmt: FormatState,
}

impl Table {
    pub fn new<S: Into<String>>(columns: impl IntoIterator<Item = S>) -> Self {
        let columns: Vec<Column> = columns
            .into_iter()
            .map(|s| Column { title: s.into(), editable: true, width: None, auto: AUTO_MIN })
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
            editable: Cell::new(false),
            col: Cell::new(0),
            editing: Cell::new(None),
            editor: {
                let editor = Editor::new(false, 1);
                editor.set_padding(PAD_X, PAD_Y);
                editor
            },
            on_edit: RefCell::new(None),
            data_state: table_data::State::default(),
            fmt: FormatState::default(),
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

    /// Let the user edit cells (default false). See the type docs.
    pub fn editable(self, editable: bool) -> Self {
        self.set_editable(editable);
        self
    }

    /// Whether column `col`'s cells can be edited when the table is
    /// editable (default true).
    pub fn column_editable(self, col: usize, editable: bool) -> Self {
        if let Some(c) = self.0.columns.borrow_mut().get_mut(col) {
            c.editable = editable;
        }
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

    /// Turn cell editing on or off. Turning it off keeps an edit in progress.
    pub fn set_editable(&self, editable: bool) {
        if !editable {
            self.commit_edit();
        }
        self.0.editable.set(editable);
    }

    pub fn is_editable(&self) -> bool {
        self.0.editable.get()
    }

    /// Change one cell's text (re-sorting and re-filtering). Does not call
    /// `on_edit`. Adds blank cells if the row is short. Does nothing for a
    /// table made `with_source`.
    pub fn set_cell(&self, row: usize, col: usize, text: impl Into<String>) {
        {
            let mut data = self.0.data.borrow_mut();
            let Some(cells) = data.get_mut(row) else { return };
            if cells.len() <= col {
                cells.resize(col + 1, String::new());
            }
            cells[col] = text.into();
        }
        self.apply_sort();
    }

    /// Start editing a cell, as if the user had double-clicked it. Does
    /// nothing if the table or column is not editable, or the row is not
    /// shown. The table must have focus for typing to reach it (see `focus`).
    pub fn edit_cell(&self, row: usize, col: usize) {
        self.commit_edit();
        if !self.can_edit(col) || row >= self.row_count() {
            return;
        }
        let Some(pos) = self.pos_of_row(row) else { return };
        self.0.col.set(col);
        self.0.rows.reveal(pos);
        self.0.editor.set_text(self.cell(row, col).unwrap_or_default());
        self.0.editor.caret_to_end();
        self.0.editing.set(Some((row, col)));
    }

    /// The cell being edited, as (data row, column).
    pub fn editing_cell(&self) -> Option<(usize, usize)> {
        self.0.editing.get()
    }

    /// Keep the text being edited, as Enter does.
    pub fn commit_edit(&self) {
        let Some((row, col)) = self.0.editing.take() else { return };
        let text = self.0.editor.text();
        // Through `on_edit`, and kept for undo: see `table_cells`.
        let done = self.apply_edits(vec![(row, col, text)], false);
        self.record_edits(done);
    }

    /// Drop the text being edited, as Escape does.
    pub fn cancel_edit(&self) {
        self.0.editing.set(None);
    }

    /// What to do when the user changes a cell: gets the data row, column
    /// and new text. Return false to reject it and keep the old text.
    pub fn on_edit(&self, f: impl FnMut(&Table, usize, usize, &str) -> bool + 'static) {
        *self.0.on_edit.borrow_mut() = Some(Box::new(f));
    }

    /// Replace all rows; clears the selection. The current sort is applied.
    /// Missing cells are blank.
    pub fn set_rows<R, S>(&self, rows: impl IntoIterator<Item = R>)
    where
        R: IntoIterator<Item = S>,
        S: Into<String>,
    {
        *self.0.data.borrow_mut() = rows.into_iter().map(|r| r.into_iter().map(Into::into).collect()).collect();
        *self.0.order.borrow_mut() = (0..self.row_count()).collect();
        self.clear_pins();
        self.0.rows.sel().clear();
        self.0.rows.set_len(self.row_count());
        self.reset_cells();
        self.0.editing.set(None);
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
        table_data::Parts { order: &self.0.order, rows: &self.0.rows, state: &self.0.data_state }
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

    pub(super) fn press_row(&self, pos: usize, col: Option<usize>) {
        let rows = &self.0.rows;
        let double = rows.double_click(pos);
        // Cell mode: see `table_cells`.
        if self.press_cell(pos, col, double) {
            return;
        }
        if let Some(c) = col {
            self.0.col.set(c);
        }
        if rows.sel().click(pos, modifiers::current()) {
            self.fire_select();
        }
        if double {
            match col.filter(|&c| self.can_edit(c)).zip(self.row_at_pos(pos)) {
                Some((c, row)) => self.edit_cell(row, c),
                None => self.fire_activate(pos),
            }
        }
    }

    pub(super) fn can_edit(&self, col: usize) -> bool {
        self.0.editable.get() && self.0.columns.borrow().get(col).is_some_and(|c| c.editable)
    }

    /// The next (`dir` 1) or previous (-1) editable cell after `(pos, col)`,
    /// in display order, moving across the shown columns then down (over
    /// data rows only). Returns (position, column).
    fn next_editable(&self, pos: usize, col: usize, dir: isize) -> Option<(usize, usize)> {
        let shown = self.shown_order();
        let cols = shown.len() as isize;
        let i = shown.iter().position(|&c| c == col)? as isize;
        let total = self.0.order.borrow().len() as isize * cols;
        let mut at = pos as isize * cols + i;
        loop {
            at += dir;
            if at < 0 || at >= total {
                return None;
            }
            let (p, c) = ((at / cols) as usize, shown[(at % cols) as usize]);
            if self.can_edit(c) && self.row_at_pos(p).is_some() {
                return Some((p, c));
            }
        }
    }

    /// The current column in row mode, among the shown ones.
    fn current_col(&self) -> Option<usize> {
        let shown = self.shown_order();
        let col = self.0.col.get();
        shown.contains(&col).then_some(col).or(shown.first().copied())
    }

    /// Keys while a cell is being edited.
    fn edit_key(&self, key: &Key) -> bool {
        match key {
            Key::Escape => self.cancel_edit(),
            // Ctrl+Enter: the text goes into every selected cell.
            Key::Enter if modifiers::current().command() => {
                let text = self.0.editor.text();
                self.cancel_edit();
                self.fill_selection(&text);
            }
            Key::Enter => self.commit_edit(),
            Key::Tab => {
                let Some((row, col)) = self.0.editing.get() else { return false };
                self.commit_edit();
                let Some(pos) = self.pos_of_row(row) else { return true };
                let dir = if modifiers::current().shift { -1 } else { 1 };
                if let Some((p, c)) = self.next_editable(pos, col, dir) {
                    if self.cell_mode() {
                        self.set_current_cell(self.row_at_pos(p).unwrap_or(row), c);
                    } else if self.0.rows.sel().move_to(p, false) {
                        self.fire_select();
                    }
                    if let Some(r) = self.row_at_pos(p) {
                        self.edit_cell(r, c);
                    }
                }
            }
            Key::Up | Key::Down | Key::PageUp | Key::PageDown => {
                self.commit_edit();
                return self.key(key);
            }
            _ => {
                self.0.editor.key(key);
            }
        }
        true
    }

    /// Keys for an editable table that is not editing yet: Left/Right pick
    /// the column (row mode), Enter or typing starts editing. `None` if not
    /// one of those.
    fn cell_key(&self, key: &Key) -> Option<bool> {
        // The cell keys would edit: the current cell (cell mode), or the
        // current row's current column.
        let target = || {
            if self.cell_mode() {
                self.current_cell()
            } else {
                Some((self.current_row()?, self.current_col()?))
            }
        };
        match key {
            Key::Left | Key::Right if !self.cell_mode() => {
                let shown = self.shown_order();
                let i = shown.iter().position(|&c| Some(c) == self.current_col())?;
                let i = if matches!(key, Key::Left) { i.saturating_sub(1) } else { (i + 1).min(shown.len() - 1) };
                self.0.col.set(shown[i]);
            }
            Key::Enter => {
                let (row, col) = target().filter(|&(_, c)| self.can_edit(c))?;
                self.edit_cell(row, col);
            }
            Key::Text(_) => {
                let (row, col) = target().filter(|&(_, c)| self.can_edit(c))?;
                self.edit_cell(row, col);
                self.0.editor.set_text(String::new());
                self.0.editor.key(key);
            }
            _ => return None,
        }
        Some(true)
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

/// What kind of part a table's key is of. Below that: the data row (or the
/// group) in 32 bits, and the column in 16.
const HEADER: u64 = 1 << 56;
const FOOTER: u64 = 2 << 56;
const LINE: u64 = 3 << 56;
const GROUP: u64 = 4 << 56;
const DETAIL: u64 = 5 << 56;
const CELL: u64 = 6 << 56;
const ACTION: u64 = 7 << 56;
const FILTER: u64 = 8 << 56;
const EDITOR: u64 = 9 << 56;

fn part_key(kind: u64, row: usize, col: usize) -> u64 {
    kind | (row as u64 & 0xffff_ffff) << 16 | (col as u64 & 0xffff)
}

/// For screen readers.
impl Table {
    fn access_header(&self, spans: &[Span]) -> AccessNode {
        let header = self.0.header.get();
        let mut node = AccessNode::new(AccessRole::Row).rect(header).cell(0, 0);
        let columns = self.0.columns.borrow();
        let keys = self.sort_keys();
        for (at, span) in spans.iter().enumerate() {
            let mut cell = AccessNode::new(AccessRole::ColumnHeader)
                .name(&columns[span.col].title)
                .rect(rect(span.x, header.y, span.w, header.h))
                .cell(0, at)
                .sort(keys.iter().find(|(col, _)| *col == span.col).map(|(_, order)| *order));
            cell.clickable = self.0.sortable.get();
            node.push_part(part_key(HEADER, 1, span.col), cell);
        }
        node
    }

    fn access_footer(&self, row: usize, spans: &[Span]) -> AccessNode {
        let area = self.access_footer_rect().unwrap_or_default();
        let mut node = AccessNode::new(AccessRole::Row).name("Totals").rect(area).cell(row, 0);
        for (at, span) in spans.iter().enumerate() {
            if let Some(text) = self.footer_text(span.col) {
                let cell = AccessNode::new(AccessRole::Cell).name(text).cell(row, at);
                node.push_part(part_key(FOOTER, 1, span.col), cell.rect(rect(span.x, area.y, span.w, area.h)));
            }
        }
        node
    }

    /// The fields under the titles; `on`: the one being typed in.
    fn access_filter_row(&self, area: Rect, on: Option<usize>, spans: &[Span]) -> AccessNode {
        let mut node = AccessNode::new(AccessRole::Group).name("Filters").rect(area);
        let columns = self.0.columns.borrow();
        for span in spans {
            let text = self.column_filter(span.col);
            let field = AccessNode::new(AccessRole::TextField)
                .name(format!("Filter {}", columns[span.col].title))
                .rect(rect(span.x, area.y, span.w, area.h))
                .text(AccessText { caret: text.len(), anchor: text.len(), text, rows: Vec::new() })
                .active(on == Some(span.col))
                .focusable()
                .clickable()
                .editable();
            node.push_part(part_key(FILTER, 1, span.col), field);
        }
        node
    }

    /// The node of display position `pos`, and its key.
    fn access_line(&self, pos: usize, spans: &[Span]) -> (u64, AccessNode) {
        let rows = &self.0.rows;
        let (r, sel) = (rows.row_rect(pos), rows.sel());
        let current = sel.cursor() == Some(pos);
        let ds = &self.0.data_state;
        let node = AccessNode::new(AccessRole::Row).rect(r).cell(pos + 1, 0).focusable();
        let (row, depth) = match ds.line(pos, &self.0.order.borrow()) {
            Line::Row { row, depth } => (row, depth),
            Line::Group(g) => {
                let (name, open) = self.access_group(g);
                return (part_key(GROUP, g, 0), node.name(name).expanded(open).active(current).clickable());
            }
            Line::Detail { row, slot, slots } => {
                let text = ds.access_details(row);
                let node = node.rect(rect(r.x, r.y - slot as f32 * r.h, r.w, r.h * slots as f32));
                return (part_key(DETAIL, row, 0), node.name(text).active(current));
            }
        };
        let by_cell = self.cell_mode();
        let mut node = node.active(current && !by_cell).clickable();
        if !by_cell {
            node = node.selected(sel.contains(pos));
        }
        if let Some(open) = ds.access_open(row) {
            node = node.expanded(open).level(depth + 1);
        }
        let (cells, on) = if by_cell { (self.selected_cells(), self.current_cell()) } else { (Vec::new(), None) };
        for (at, span) in spans.iter().enumerate() {
            let Some(text) = self.display_text(row, span.col) else { continue };
            let mut cell = AccessNode::new(AccessRole::Cell)
                .name(text)
                .rect(rect(span.x, r.y, span.w, r.h))
                .cell(pos + 1, at)
                .active(on == Some((row, span.col)))
                .clickable();
            cell.editable = self.can_edit(span.col);
            if by_cell {
                cell = cell.selected(cells.contains(&(row, span.col))).focusable();
            }
            if self.0.editing.get() == Some((row, span.col)) {
                let editor = self.0.editor.access_node(AccessRole::TextField).active(true);
                cell.push_part(part_key(EDITOR, 0, 0), editor.rect(cell.rect.unwrap_or(r)).focusable());
                node.active = false;
            }
            node.push_part(part_key(CELL, row, span.col), cell);
        }
        for (i, (icon, at)) in self.access_actions(r).into_iter().enumerate() {
            let button = AccessNode::new(AccessRole::Button).name(format!("{icon:?}")).rect(at).clickable();
            node.push_part(part_key(ACTION, row, i), button);
        }
        (part_key(LINE, row, 0), node)
    }

    fn access_do(&self, key: u64, action: &AccessAction) -> bool {
        let (kind, row, col) = (key & 0xff << 56, (key >> 16 & 0xffff_ffff) as usize, (key & 0xffff) as usize);
        let order = self.0.order.borrow().clone();
        let ds = &self.0.data_state;
        let pos = match kind {
            EDITOR => return self.0.editor.access_action(action),
            FILTER => {
                match action {
                    AccessAction::SetText(text) => self.set_column_filter(col, text.clone()),
                    AccessAction::Click | AccessAction::Focus => {
                        self.focus();
                        self.commit_edit();
                        self.focus_filter(Some(col));
                    }
                    _ => return false,
                }
                return true;
            }
            LINE | CELL | ACTION => self.pos_of_row(row),
            GROUP => (0..order.len()).find(|&p| matches!(ds.line(p, &order), Line::Group(g) if g == row)),
            DETAIL => (0..order.len()).find(|&p| matches!(ds.line(p, &order), Line::Detail { row: r, .. } if r == row)),
            _ => return false,
        };
        let Some(pos) = pos else { return false };
        let col = (kind == CELL).then_some(col);
        match (action, col) {
            (AccessAction::ScrollIntoView, _) => self.0.rows.reveal(pos),
            (AccessAction::SetText(text), Some(col)) => {
                self.commit_edit();
                return self.edit_cells([(row, col, text.clone())]) > 0;
            }
            (AccessAction::Click, _) if kind == ACTION => {
                self.focus();
                self.commit_edit();
                self.fire_row_action(pos, (key & 0xffff) as usize);
            }
            (AccessAction::Expand | AccessAction::Collapse, _) if kind == LINE => {
                self.commit_edit();
                self.access_expand(row, *action == AccessAction::Expand);
            }
            // Opens and closes it.
            (AccessAction::Click | AccessAction::Expand | AccessAction::Collapse, _) if kind == GROUP => {
                self.focus();
                self.commit_edit();
                self.press_data(pos, self.0.rows.row_rect(pos).origin());
            }
            (AccessAction::Click, _) => {
                self.focus();
                self.commit_edit();
                self.0.rows.reveal(pos);
                self.press_row(pos, col);
            }
            (AccessAction::Focus, Some(col)) if self.cell_mode() => {
                self.focus();
                self.commit_edit();
                self.set_current_cell(row, col);
            }
            (AccessAction::Focus, _) => {
                self.focus();
                self.commit_edit();
                if self.0.rows.go_to(pos) == Some(true) {
                    self.fire_select();
                }
            }
            _ => return false,
        }
        true
    }
}

impl Widget for Table {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    /// The rows in view and what is in them. See `access_line`.
    fn access_node(&self) -> Option<AccessNode> {
        let rows = &self.0.rows;
        let lines = self.0.order.borrow().len();
        let spans = self.spans();
        let footer = self.access_footer_rect().is_some();
        let mut node = rows
            .access_rows(AccessNode::new(AccessRole::Table))
            .table_size(lines + 1 + usize::from(footer), spans.len())
            .busy(self.is_loading());
        node.push_part(HEADER, self.access_header(&spans));
        if let Some((area, on)) = self.0.data_state.access_filters() {
            node.push_part(FILTER, self.access_filter_row(area, on, &spans));
        }
        let mut last = None;
        if !self.is_loading() {
            for pos in rows.access_range() {
                let (key, line) = self.access_line(pos, &spans);
                // Detail text takes several positions.
                if last != Some(key) {
                    node.push_part(key, line);
                }
                last = Some(key);
            }
        }
        if footer {
            node.push_part(FOOTER, self.access_footer(lines + 1, &spans));
        }
        Some(node)
    }

    fn access_action(&self, part: Option<u64>, action: &AccessAction) -> bool {
        match part {
            Some(key) => self.access_do(key, action),
            None => self.0.rows.access_scroll(action),
        }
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
                    .map(|s| text.measure(&self.format_text(i, &s), font).w)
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
        self.layout_cells();
        // The editor over the cell being edited.
        if let Some((row, col)) = self.0.editing.get() {
            let cell = self.pos_of_row(row).map(|p| self.cell_rect(p, col)).filter(|c| c.w > 0.0);
            match cell {
                Some(cell) => {
                    self.0.editor.set_width(cell.w);
                    self.0.editor.layout(text, cell.origin(), Constraints::tight(Size::new(cell.w, cell.h)));
                }
                None => self.0.editing.set(None),
            }
        }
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
        self.begin_format_paint();
        let hover = input.mouse.and_then(|p| rows.row_at(p).map(|pos| (pos, p)));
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
                    line => {
                        ds.paint_line(canvas, line, r, view, color);
                        if let Line::Group(g) = line {
                            self.paint_group_aggregates(canvas, g, r, &shown, color);
                        }
                        return;
                    }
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
                if let Some((_, at)) = hover.filter(|h| h.0 == pos) {
                    self.paint_row_actions(canvas, r, at);
                }
            });
        }
        drop((data, order));
        // The current cell (row mode), or the editor over the cell being edited.
        if self.0.editable.get() {
            let t = theme::current();
            canvas.with_clip(view, |canvas| {
                if self.0.editing.get().is_some() {
                    self.0.editor.paint(canvas, true);
                } else if let Some(pos) = rows.sel().cursor().filter(|_| focused && !self.cell_mode()) {
                    let col = self.current_col().filter(|&c| self.can_edit(c));
                    if let Some(c) = col.map(|col| self.cell_rect(pos, col)).filter(|c| c.w > 0.0) {
                        let line = t.on_accent;
                        canvas.fill_rect(rect(c.x, c.y, c.w, 1.0), line);
                        canvas.fill_rect(rect(c.x, c.y + c.h - 1.0, c.w, 1.0), line);
                        canvas.fill_rect(rect(c.x, c.y, 1.0, c.h), line);
                        canvas.fill_rect(rect(c.x + c.w - 1.0, c.y, 1.0, c.h), line);
                    }
                }
            });
        }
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
        let in_editor = self.0.editing.get().is_some() && self.0.editor.base.rect().contains(release);
        let action = self.row_action_at(press).filter(|&a| self.row_action_at(release) == Some(a));
        let this = self.clone();
        out.push(Box::new(move || {
            this.focus();
            // A row's hover button: see `table_rows`.
            if let Some((pos, index)) = action {
                this.commit_edit();
                this.fire_row_action(pos, index);
                return;
            }
            if in_editor {
                this.0.editor.place_caret(release);
                return;
            }
            this.commit_edit();
            this.focus_filter(filter);
            if let Some(c) = header {
                this.press_header(c);
            } else if let Some(i) = row {
                // Group headers, detail text and chevrons: see `table_data`.
                if !this.press_data(i, release) {
                    this.press_row(i, col);
                }
            }
        }));
    }

    fn drag_start(&self, at: Point) -> Option<DragFn> {
        // Column hook: resize, fit or move columns from the header.
        if let Some(drag) = self.header_drag(at) {
            return Some(drag);
        }
        if self.row_action_at(at).is_some() {
            return None;
        }
        if let Some(drag) = self.reorder_drag_start(at) {
            return Some(drag);
        }
        self.0.rows.drag_start(at)
    }

    fn cursor_at(&self, at: Point) -> Option<Cursor> {
        if self.0.editing.get().is_some() && self.0.editor.base.rect().contains(at) {
            return Some(Cursor::Text);
        }
        self.update_cell_tip(at);
        self.edge_at(at).map(|_| Cursor::ResizeColumn)
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        self.rect().contains(at) && self.0.rows.wheel(delta)
    }

    fn key(&self, key: &Key) -> bool {
        // The filter row, groups, trees, details and pages: see `table_data`.
        if self.0.editing.get().is_some() {
            return self.edit_key(key);
        }
        // Alt+Up/Down move the current row: see `table_rows`.
        if let Some(used) = self.reorder_key(key) {
            return used;
        }
        if let Some(handled) = self.data_key(key) {
            return handled;
        }
        if self.0.editable.get() {
            if let Some(used) = self.cell_key(key) {
                return used;
            }
        }
        // Copying and cell mode: see `table_cells`.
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

    fn text_input(&self) -> Option<TextInput> {
        if self.0.editing.get().is_some() {
            return self.0.editor.text_input();
        }
        self.0.data_state.text_input()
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
        Table::new(["Name", "Size"]).rows([["beta", "10"], ["Alpha", "9"], ["gamma", "100"]])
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

    #[test]
    fn editing_cells() {
        let t = table().editable(true).column_editable(0, false);
        let edits = Rc::new(Cell::new(0));
        let e = edits.clone();
        // Only numbers are accepted in "Size".
        t.on_edit(move |_, _, _, text| {
            e.set(e.get() + 1);
            text.parse::<u32>().is_ok()
        });
        let keys = |keys: &[Key]| keys.iter().for_each(|k| assert!(t.key(k)));
        t.set_selected_rows([0]);

        // Column 0 is not editable: Enter falls back to activating.
        keys(&[Key::Enter]);
        assert_eq!(t.editing_cell(), None);

        // Typing on the current cell replaces its text.
        keys(&[Key::Right, Key::Text("4".into()), Key::Text("2".into()), Key::Enter]);
        assert_eq!(t.cell(0, 1).as_deref(), Some("42"));

        // Escape drops the edit; Enter edits from the old text.
        keys(&[Key::Enter, Key::Text("7".into()), Key::Escape]);
        assert_eq!(t.cell(0, 1).as_deref(), Some("42"));
        keys(&[Key::Enter, Key::Backspace, Key::Enter]);
        assert_eq!(t.cell(0, 1).as_deref(), Some("4"));

        // Rejected by on_edit: the old text stays.
        keys(&[Key::Text("x".into()), Key::Enter]);
        assert_eq!(t.cell(0, 1).as_deref(), Some("4"));
        assert_eq!(edits.get(), 3);

        // Tab keeps the text and moves to the next editable cell, skipping
        // column 0 of the next row.
        keys(&[Key::Text("5".into()), Key::Tab]);
        assert_eq!(t.cell(0, 1).as_deref(), Some("5"));
        assert_eq!(t.editing_cell(), Some((1, 1)));
        assert_eq!(t.selected_rows(), vec![1]);

        // Committing a sorted column re-sorts.
        t.cancel_edit();
        t.sort_by(1, SortOrder::Ascending); // 5, 9, 100
        assert_eq!(t.display_order(), vec![0, 1, 2]);
        t.edit_cell(2, 1);
        keys(&[Key::Backspace, Key::Backspace, Key::Enter]); // "100" -> "1"
        assert_eq!(t.display_order(), vec![2, 0, 1]);

        // Not editable: typing does nothing to cells.
        t.set_editable(false);
        t.key(&Key::Text("9".into()));
        assert_eq!(t.editing_cell(), None);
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
    fn grouping_with_editing_footer_and_paint() {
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
        t.edit_cell(0, 0);
        assert_eq!(t.editing_cell(), Some((0, 0)));
        lay_out_and_paint(&t, &text);
        t.key(&Key::Text("x".into()));
        t.key(&Key::Enter);
        assert_eq!(t.cell(0, 0).as_deref(), Some("anax"));
        lay_out_and_paint(&t, &text);
    }

    #[test]
    fn editing_follows_shown_columns_and_cell_mode() {
        let t = table().editable(true).column_editable(0, false);
        t.set_column_order([2, 0, 1]);
        t.set_selected_rows([0]);
        // Row mode: Right from the first shown column (2) goes to 0, then 1.
        t.key(&Key::Right);
        t.key(&Key::Right);
        t.key(&Key::Text("g".into()));
        t.key(&Key::Enter);
        assert_eq!(t.cell(0, 1).as_deref(), Some("g"));
        // Tab skips the read-only column 0 and moves on in shown order.
        t.edit_cell(0, 2);
        t.key(&Key::Tab);
        assert_eq!(t.editing_cell(), Some((0, 1)));
        t.cancel_edit();
        // Cell mode: typing edits the current cell.
        let t = table().editable(true).selection_unit(SelectionUnit::Cell);
        t.set_current_cell(1, 2);
        t.key(&Key::Text("7".into()));
        t.key(&Key::Enter);
        assert_eq!(t.cell(1, 2).as_deref(), Some("7"));
    }

    #[test]
    fn moving_rows_keeps_the_edit_on_the_same_row() {
        let t = table().editable(true);
        t.edit_cell(2, 0);
        t.move_row(2, 0);
        assert_eq!(t.editing_cell(), Some((0, 0)));
        t.key(&Key::Text("z".into()));
        t.key(&Key::Enter);
        assert_eq!(t.cell(0, 0).as_deref(), Some("cyz"));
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
