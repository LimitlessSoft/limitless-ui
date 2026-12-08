//! `Table` cells: the cell cursor and cell selection, moving between cells
//! with the keyboard, editing in place (with undo and redo), copy and
//! paste, CSV/TSV export, cell renderers and per-cell styles.
//!
//! Cells are named by data row (as in the rest of the `Table` API) and
//! column. The cursor is kept by data row, so it stays on the same row
//! when the table is sorted.

use std::cell::{Cell, RefCell};
use std::ops::RangeInclusive;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::icons::{self, Icon};
use crate::ui::modifiers;
use crate::ui::theme;
use crate::ui::widget::{Align, Constraints, Key};
use crate::ui::widgets::table_rows::draw_cell_text;
use crate::ui::widgets::editor::Editor as TextEditor;
use crate::ui::widgets::rows::{self, rect, PAD_X};
use crate::ui::widgets::Table;

/// Whether clicks and arrow keys in a `Table` select whole rows or cells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SelectionUnit {
    /// Whole rows, as in a `ListView` (the default).
    #[default]
    Row,
    /// Cells: a click selects one, Shift+click and Shift+arrows select a
    /// rectangle, Ctrl+A all of them.
    Cell,
}

/// How the cells of a `Table` column are edited (see `Table::column_editor`).
#[derive(Clone, Debug, PartialEq)]
pub enum CellEditor {
    /// Any text, typed into a box drawn in the cell.
    Text,
    /// A number, kept within `min..=max`. Up/Down add or take away `step`
    /// while editing; text that is not a number is not accepted.
    Number { min: f64, max: f64, step: f64 },
    /// "true" or "false", flipped by clicking the box, Space, F2 or a
    /// double-click.
    Check,
    /// One of these. While editing, Up/Down (or Left/Right, Space, a click)
    /// go through them, and typing picks the first that starts with it.
    Choice(Vec<String>),
    /// Not editable.
    ReadOnly,
}

/// How the cells of a `Table` column are drawn (see `Table::column_kind`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CellKind {
    /// The text (the default).
    #[default]
    Text,
    /// A checkbox, checked when the text is "true". Clicking the box flips
    /// it when the table is editable.
    Check,
    /// A bar filled by the cell's number, from 0 to 100. Text that is not a
    /// number is shown as it is.
    Progress,
    /// The `Icon` named by the text ("check", "info", "chevron-right", ...;
    /// case, spaces, dashes and underscores are ignored), or the text if
    /// no icon has that name.
    Icon,
}

/// How one cell looks, from `Table::cell_style`. Parts left unset keep the
/// table's look. Selected cells keep their selection colors.
///
/// ```ignore
/// let warn = CellStyle::new().color(Color::rgb(0xcc3333)).bold(true);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CellStyle {
    /// Text color.
    pub color: Option<Color>,
    /// Fill behind the cell.
    pub background: Option<Color>,
    /// Draw the text bold.
    pub bold: bool,
}

impl CellStyle {
    /// No changes from the table's look.
    pub fn new() -> Self {
        Self::default()
    }

    /// Text color.
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    /// Fill behind the cell.
    pub fn background(mut self, color: Color) -> Self {
        self.background = Some(color);
        self
    }

    /// Draw the text bold.
    pub fn bold(mut self, bold: bool) -> Self {
        self.bold = bold;
        self
    }
}

type EditFn = Box<dyn FnMut(&Table, usize, usize, &str, &str) -> bool>;
type CopyFn = Box<dyn FnMut(&Table, String)>;
type PasteFn = Box<dyn FnMut(&Table) -> Option<String>>;
type StyleFn = Box<dyn Fn(usize, usize, &str) -> Option<CellStyle>>;

/// Size of a drawn checkbox at most, and the height of a progress bar.
const CHECK_MAX: f32 = 16.0;
const BAR_H: f32 = 6.0;
/// How far the second pass of bold text is shifted.
const BOLD_SHIFT: f32 = 0.7;
/// Every icon a `CellKind::Icon` cell can name.
const ICONS: [Icon; 15] = [
    Icon::ChevronRight,
    Icon::ChevronDown,
    Icon::Sun,
    Icon::Moon,
    Icon::Menu,
    Icon::Info,
    Icon::CornerSquare,
    Icon::CornerSmall,
    Icon::CornerMedium,
    Icon::CornerLarge,
    Icon::GapNone,
    Icon::GapSmall,
    Icon::GapMedium,
    Icon::GapLarge,
    Icon::Check,
];

/// One cell changed by an edit, paste, undo or redo.
struct Change {
    row: usize,
    col: usize,
    old: String,
    new: String,
}

/// What is being typed into the cell being edited.
enum EditInput {
    /// A text box; with `(min, max, step)` for a number.
    Text(Box<TextEditor>, Option<(f64, f64, f64)>),
    /// The choices and the one shown.
    Choice(Vec<String>, usize),
}

/// The cell being edited (data row, column).
struct Edit {
    row: usize,
    col: usize,
    input: EditInput,
}

/// A `Table`'s cell state.
#[derive(Default)]
pub(super) struct CellState {
    unit: Cell<SelectionUnit>,
    /// (data row, column) the keyboard moves from. In row mode only the
    /// column is used (the row is the row cursor).
    cursor: Cell<Option<(usize, usize)>>,
    /// Where a Shift range starts (cell mode).
    anchor: Cell<Option<(usize, usize)>>,
    /// Scroll this column into view on the next layout.
    reveal_col: Cell<Option<usize>>,
    editable: Cell<bool>,
    /// By column; `None` (or missing): from the column's kind.
    editors: RefCell<Vec<Option<CellEditor>>>,
    kinds: RefCell<Vec<CellKind>>,
    edit: RefCell<Option<Edit>>,
    /// Where the cell being edited is, from the last layout.
    edit_rect: Cell<Rect>,
    undo: RefCell<Vec<Vec<Change>>>,
    redo: RefCell<Vec<Vec<Change>>>,
    on_edit: RefCell<Option<EditFn>>,
    on_copy: RefCell<Option<CopyFn>>,
    on_paste: RefCell<Option<PasteFn>>,
    style: RefCell<Option<StyleFn>>,
}

/// What `paint_cell` needs to know, worked out once per paint.
pub(super) struct CellPaint {
    focused: bool,
    cell_mode: bool,
    /// Selected display positions and columns (cell mode).
    sel: Option<(RangeInclusive<usize>, Vec<usize>)>,
    /// The cursor cell (display position, column), outlined.
    cursor: Option<(usize, usize)>,
    /// The cell being edited (data row, column): its editor is drawn instead.
    editing: Option<(usize, usize)>,
    kinds: Vec<CellKind>,
}

impl Table {
    // ---- settings ----

    /// Select whole rows (default) or cells. In cell mode, `selected_cells`
    /// and `current_cell` tell what is selected; `selected_rows` is empty.
    pub fn selection_unit(self, unit: SelectionUnit) -> Self {
        self.0.cells.unit.set(unit);
        self.0.rows.sel().clear();
        self
    }

    /// Whether cells can be edited (default false). Start editing with a
    /// double-click, F2 or by typing; Enter keeps the change, Escape drops
    /// it, Tab keeps it and moves to the next cell. While not editable, a
    /// double-click calls `on_activate`.
    pub fn editable(self, editable: bool) -> Self {
        self.set_editable(editable);
        self
    }

    /// How column `col` is edited (default: `CellEditor::Check` for a
    /// `CellKind::Check` column, otherwise `CellEditor::Text`).
    pub fn column_editor(self, col: usize, editor: CellEditor) -> Self {
        let mut editors = self.0.cells.editors.borrow_mut();
        if editors.len() <= col {
            editors.resize(col + 1, None);
        }
        editors[col] = Some(editor);
        drop(editors);
        self
    }

    /// How column `col`'s cells are drawn (default `CellKind::Text`).
    pub fn column_kind(self, col: usize, kind: CellKind) -> Self {
        let mut kinds = self.0.cells.kinds.borrow_mut();
        if kinds.len() <= col {
            kinds.resize(col + 1, CellKind::Text);
        }
        kinds[col] = kind;
        drop(kinds);
        self
    }

    /// Style cells: `f(data row, column, text)` returns how the cell looks,
    /// or `None` for the default. Return the same style for every column
    /// of a row to style the whole row.
    pub fn cell_style(self, f: impl Fn(usize, usize, &str) -> Option<CellStyle> + 'static) -> Self {
        *self.0.cells.style.borrow_mut() = Some(Box::new(f));
        self
    }

    /// Allow editing or not; turning it off drops an edit in progress.
    pub fn set_editable(&self, editable: bool) {
        self.0.cells.editable.set(editable);
        if !editable {
            self.cancel_edit();
        }
    }

    pub fn is_editable(&self) -> bool {
        self.0.cells.editable.get()
    }

    /// Called before an edit (or paste, undo, redo) changes a cell, with
    /// the data row, column, old and new text. Return false to refuse it.
    pub fn on_edit(&self, f: impl FnMut(&Table, usize, usize, &str, &str) -> bool + 'static) {
        *self.0.cells.on_edit.borrow_mut() = Some(Box::new(f));
    }

    /// What to do on Ctrl+C: gets the selection as tab-separated text (see
    /// `copy_selection`), e.g. to put it on the clipboard.
    pub fn on_copy(&self, f: impl FnMut(&Table, String) + 'static) {
        *self.0.cells.on_copy.borrow_mut() = Some(Box::new(f));
    }

    /// Where Ctrl+V gets its text (e.g. the clipboard); it is pasted with
    /// `paste`. Only used while the table is editable.
    pub fn on_paste(&self, f: impl FnMut(&Table) -> Option<String> + 'static) {
        *self.0.cells.on_paste.borrow_mut() = Some(Box::new(f));
    }

    // ---- selection ----

    /// The selected cells as (data row, column), row by row in display
    /// order. In row mode: every cell of the selected rows.
    pub fn selected_cells(&self) -> Vec<(usize, usize)> {
        let (positions, cols) = self.selected_block();
        positions
            .into_iter()
            .filter_map(|p| self.row_at_pos(p))
            .flat_map(|r| cols.iter().map(move |&c| (r, c)))
            .collect()
    }

    /// The cell the keyboard moves from, as (data row, column). In row mode:
    /// the current row and the column last clicked or moved to.
    pub fn current_cell(&self) -> Option<(usize, usize)> {
        let (pos, col) = self.cursor_pos()?;
        Some((self.row_at_pos(pos)?, col))
    }

    /// Move the cursor to (data row, column) and select that cell (that row
    /// in row mode). Does not call `on_select`.
    pub fn set_current_cell(&self, row: usize, col: usize) {
        if let Some(pos) = self.pos_of(row).filter(|_| col < self.column_count()) {
            self.move_cell(pos, col, false);
        }
    }

    // ---- editing ----

    /// Start editing (data row, column), as F2 would. A check cell is
    /// flipped at once. Returns false if the cell can't be edited.
    pub fn edit_cell(&self, row: usize, col: usize) -> bool {
        self.commit_edit();
        let Some(pos) = self.pos_of(row) else {
            return false;
        };
        if col < self.column_count() && self.move_cell(pos, col, false) {
            self.fire_select();
        }
        self.begin_edit(pos, col, None)
    }

    /// Whether a cell is being edited.
    pub fn is_editing(&self) -> bool {
        self.0.cells.edit.borrow().is_some()
    }

    /// Keep the edit in progress, as Enter does. Returns whether a cell
    /// changed (not if the text is unchanged, not a number in a number
    /// column, or refused by `on_edit`).
    pub fn commit_edit(&self) -> bool {
        let Some(edit) = self.0.cells.edit.borrow_mut().take() else {
            return false;
        };
        let new = match edit.input {
            EditInput::Text(editor, None) => editor.text(),
            EditInput::Text(editor, Some((min, max, _))) => match parse_number(&editor.text()) {
                Some(v) => format_number(v.clamp(min, max)),
                None => return false,
            },
            EditInput::Choice(items, i) => items[i].clone(),
        };
        self.apply(vec![(edit.row, edit.col, new)])
    }

    /// Drop the edit in progress, as Escape does. Returns whether there was one.
    pub fn cancel_edit(&self) -> bool {
        self.0.cells.edit.borrow_mut().take().is_some()
    }

    /// Take back the last edit or paste (Ctrl+Z). Each cell goes through
    /// `on_edit`; refused ones stay as they are. Returns whether there was
    /// anything to undo.
    pub fn undo(&self) -> bool {
        self.cancel_edit();
        let Some(group) = self.0.cells.undo.borrow_mut().pop() else {
            return false;
        };
        for c in group.iter().rev() {
            self.replay(c.row, c.col, &c.old);
        }
        self.0.cells.redo.borrow_mut().push(group);
        self.apply_sort();
        true
    }

    /// Do again what `undo` took back (Ctrl+Y, Ctrl+Shift+Z). Returns
    /// whether there was anything to redo.
    pub fn redo(&self) -> bool {
        self.cancel_edit();
        let Some(group) = self.0.cells.redo.borrow_mut().pop() else {
            return false;
        };
        for c in &group {
            self.replay(c.row, c.col, &c.new);
        }
        self.0.cells.undo.borrow_mut().push(group);
        self.apply_sort();
        true
    }

    pub fn can_undo(&self) -> bool {
        !self.0.cells.undo.borrow().is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.0.cells.redo.borrow().is_empty()
    }

    // ---- copy, paste, export ----

    /// The selection as tab-separated text: one line per row (display
    /// order), cells separated by tabs. Tabs and newlines inside cells
    /// become spaces. What Ctrl+C passes to `on_copy`.
    pub fn copy_selection(&self) -> String {
        let (positions, cols) = self.selected_block();
        positions
            .iter()
            .filter_map(|&p| self.row_at_pos(p))
            .map(|row| {
                cols.iter()
                    .map(|&c| tsv_field(&self.cell(row, c).unwrap_or_default()))
                    .collect::<Vec<_>>()
                    .join("\t")
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Fill cells from tab-separated text, starting at the current cell (or
    /// the first) and going right and down in display order. Values a
    /// column's editor would not accept, and read-only columns, are
    /// skipped; text past the table's edges is dropped. One step to undo.
    /// Only while editable. Returns whether any cell changed.
    pub fn paste(&self, text: &str) -> bool {
        if !self.is_editable() {
            return false;
        }
        self.commit_edit();
        // Columns go right in display order, over the shown ones.
        let shown = self.shown_order();
        let len = self.0.rows.len();
        let Some(&first) = shown.first() else {
            return false;
        };
        let (p0, c0) = self.cursor_pos().unwrap_or((0, first));
        let Some(i0) = self.shown_index(c0) else {
            return false;
        };
        if p0 >= len {
            return false;
        }
        // Display position -> data row (None for group headers, details).
        let order: Vec<Option<usize>> = (0..len).map(|p| self.row_at_pos(p)).collect();
        let mut edits = Vec::new();
        let mut end = (p0, i0);
        for (i, line) in text.lines().enumerate() {
            let p = p0 + i;
            if p >= len {
                break;
            }
            for (j, value) in line.split('\t').enumerate() {
                let Some(&c) = shown.get(i0 + j) else {
                    break;
                };
                end = (end.0.max(p), end.1.max(i0 + j));
                if let (Some(row), Some(v)) = (order[p], self.accept(c, value)) {
                    edits.push((row, c, v));
                }
            }
        }
        if self.cell_mode() {
            if let (Some(a), Some(b)) = (order[p0], order[end.0]) {
                self.0.cells.anchor.set(Some((a, c0)));
                self.0.cells.cursor.set(Some((b, shown[end.1])));
            }
        }
        self.apply(edits)
    }

    /// The table as CSV: the column titles, then every row shown, in
    /// display order. Fields with commas, quotes or line breaks are quoted.
    /// Lines end with "\n".
    pub fn to_csv(&self) -> String {
        self.export(',', csv_field)
    }

    /// The table as tab-separated text, like `to_csv` (tabs and newlines in
    /// cells become spaces).
    pub fn to_tsv(&self) -> String {
        self.export('\t', tsv_field)
    }

    // ---- hooks used by table.rs ----

    /// Forget the cursor, the edit and the undo history (new rows).
    pub(super) fn reset_cells(&self) {
        let s = &self.0.cells;
        s.cursor.set(None);
        s.anchor.set(None);
        s.edit.borrow_mut().take();
        s.undo.borrow_mut().clear();
        s.redo.borrow_mut().clear();
    }

    /// A key, before the table's own handling. `Some(used)` if it was
    /// handled here.
    pub(super) fn cells_key(&self, key: &Key) -> Option<bool> {
        if self.is_editing() {
            return Some(self.edit_key(key));
        }
        let editable = self.is_editable();
        match key {
            Key::Undo => {
                self.undo();
                return Some(true);
            }
            Key::Redo => {
                self.redo();
                return Some(true);
            }
            Key::Copy => {
                let text = self.copy_selection();
                rows::fire(&self.0.cells.on_copy, |f| f(self, text));
                return Some(true);
            }
            Key::Paste if editable => {
                let mut text = None;
                rows::fire(&self.0.cells.on_paste, |f| text = f(self));
                if let Some(text) = text {
                    self.paste(&text);
                }
                return Some(true);
            }
            Key::F2 if editable => {
                let (p, c) = self.cursor_pos()?;
                return Some(self.begin_edit(p, c, None));
            }
            Key::Text(s) if editable => {
                let (p, c) = self.cursor_pos()?;
                return Some(self.begin_edit(p, c, Some(s)));
            }
            _ => {}
        }
        if self.cell_mode() {
            return self.cell_nav(key);
        }
        // Row mode: Left/Right pick the column F2 and typing edit.
        let dir: isize = match key {
            Key::Left if editable => -1,
            Key::Right if editable => 1,
            _ => return None,
        };
        let (p, c) = self.cursor_pos()?;
        let shown = self.shown_order();
        let i = self.shown_index(c)?.saturating_add_signed(dir).min(shown.len() - 1);
        self.move_cell(p, shown[i], false);
        Some(true)
    }

    /// A click on display row `pos`, in column `col`, at `at`; `double` if
    /// it completes a double-click. Returns true if handled here (the
    /// table then skips its row selection and `on_activate`).
    pub(super) fn press_cell(&self, pos: usize, col: Option<usize>, at: Point, double: bool) -> bool {
        let row = self.row_at_pos(pos);
        let editing = self.0.cells.edit.borrow().as_ref().map(|e| (e.row, e.col));
        if let Some(e) = editing {
            if row.zip(col) == Some(e) {
                self.edit_click(at);
                return true;
            }
            self.commit_edit();
        }
        let Some(col) = col else {
            return false;
        };
        let on_box = self.is_editable()
            && self.kind_of(col) == CellKind::Check
            && self.editor_of(col) == CellEditor::Check
            && check_rect(self.cell_rect(pos, col)).contains(at);
        if self.cell_mode() {
            if self.move_cell(pos, col, modifiers::current().shift) {
                self.fire_select();
            }
            if on_box {
                self.begin_edit(pos, col, None);
            } else if double && !self.begin_edit(pos, col, None) {
                self.fire_activate(pos);
            }
            return true;
        }
        self.0.cells.cursor.set(row.map(|r| (r, col)));
        if on_box {
            self.begin_edit(pos, col, None);
        } else if double && self.begin_edit(pos, col, None) {
            return true;
        }
        false
    }

    /// Worked out once before the rows are painted.
    pub(super) fn cell_paint(&self, focused: bool) -> CellPaint {
        let s = &self.0.cells;
        let cell_mode = self.cell_mode();
        CellPaint {
            focused,
            cell_mode,
            sel: if cell_mode { self.selection_box() } else { None },
            cursor: if focused && (cell_mode || self.is_editable()) {
                self.cursor_pos()
            } else {
                None
            },
            editing: s.edit.borrow().as_ref().map(|e| (e.row, e.col)),
            kinds: s.kinds.borrow().clone(),
        }
    }

    /// Draw one cell: `at` is (display position, data row, column), `full`
    /// the whole cell and `fg` the row's text color.
    pub(super) fn paint_cell(
        &self,
        ctx: &CellPaint,
        canvas: &mut Canvas,
        at: (usize, usize, usize),
        text: &str,
        full: Rect,
        align: Align,
        fg: Color,
    ) -> bool {
        let t = theme::current();
        let (pos, row, col) = at;
        let selected = ctx
            .sel
            .as_ref()
            .is_some_and(|(p, c)| p.contains(&pos) && c.contains(&col));
        let row_selected = !ctx.cell_mode && self.0.rows.sel().contains(pos);
        let mut fg = fg;
        if selected {
            canvas.fill_rect(full, if ctx.focused { t.accent } else { t.hover });
            fg = if ctx.focused { t.on_accent } else { t.text };
        }
        let style = self.0.cells.style.borrow();
        let style = style.as_ref().and_then(|f| f(row, col, text)).unwrap_or_default();
        if !selected && !row_selected {
            if let Some(bg) = style.background {
                canvas.fill_rect(full, bg);
            }
            fg = style.color.unwrap_or(fg);
        }
        let mut cut = false;
        if ctx.editing != Some((row, col)) {
            let kind = ctx.kinds.get(col).copied().unwrap_or_default();
            let inner = rect(full.x + PAD_X, full.y, full.w - 2.0 * PAD_X, full.h);
            canvas.with_clip(full, |canvas| cut = draw_content(canvas, kind, text, inner, align, fg, style.bold));
        }
        if ctx.cursor == Some((pos, col)) {
            let c = if selected && ctx.focused { t.on_accent } else { t.accent };
            frame(canvas, full, c);
        }
        cut
    }

    /// Draw the editor over the cell being edited.
    pub(super) fn paint_editor(&self, canvas: &mut Canvas) {
        let s = &self.0.cells;
        let edit = s.edit.borrow();
        let Some(edit) = edit.as_ref() else {
            return;
        };
        let r = s.edit_rect.get();
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let t = theme::current();
        canvas.with_clip(self.0.rows.view(), |canvas| match &edit.input {
            EditInput::Text(editor, _) => editor.paint(canvas, true),
            EditInput::Choice(items, i) => {
                canvas.fill_rounded_rect(r, t.radius, t.accent);
                canvas.fill_rounded_rect(r.inset(1.5), t.radius - 1.5, t.surface);
                let arrow = 10.0;
                let inner = rect(r.x + PAD_X, r.y, r.w - 2.0 * PAD_X - arrow - 4.0, r.h);
                draw_content(canvas, CellKind::Text, &items[*i], inner, Align::Start, t.text, false);
                let a = rect(r.x + r.w - PAD_X - arrow, r.y + (r.h - arrow) / 2.0, arrow, arrow);
                icons::draw(canvas, Icon::ChevronDown, a, t.text_dim);
            }
        });
    }

    /// After the table's layout: scroll to the cursor's column and place
    /// the editor.
    pub(super) fn layout_cells(&self, text: &Text) {
        let s = &self.0.cells;
        if let Some(col) = s.reveal_col.take() {
            // In content coordinates; frozen columns never scroll, and
            // scrolling ones must clear the frozen area on the left.
            let view = self.0.rows.view();
            let scroll = self.0.rows.scroll_x();
            if let Some(s) = self.spans().into_iter().find(|s| s.col == col && !s.frozen) {
                let left = s.x - view.x + scroll;
                let frozen = self.spans().iter().filter(|s| s.frozen).map(|s| s.w).sum::<f32>() + self.gutter_w();
                self.0.rows.reveal_x(left - frozen, left + s.w);
            }
        }
        let edit = s.edit.borrow();
        let Some(edit) = edit.as_ref() else {
            return;
        };
        let Some(pos) = self.pos_of(edit.row).filter(|_| edit.col < self.column_count()) else {
            s.edit_rect.set(Rect::default());
            return;
        };
        let r = self.cell_rect(pos, edit.col);
        s.edit_rect.set(r);
        if let EditInput::Text(editor, _) = &edit.input {
            let line_h = text.line_height(theme::current().font_size);
            editor.set_padding(PAD_X, ((r.h - line_h) / 2.0).max(0.0));
            editor.set_width(r.w);
            editor.layout(text, r.origin(), Constraints::tight(Size::new(r.w, r.h)));
        }
    }

    // ---- inside ----

    fn cell_mode(&self) -> bool {
        self.0.cells.unit.get() == SelectionUnit::Cell
    }

    /// Display position of data row `row`, if shown.
    fn pos_of(&self, row: usize) -> Option<usize> {
        self.pos_of_row(row)
    }

    fn kind_of(&self, col: usize) -> CellKind {
        self.0.cells.kinds.borrow().get(col).copied().unwrap_or_default()
    }

    fn editor_of(&self, col: usize) -> CellEditor {
        match self.0.cells.editors.borrow().get(col) {
            Some(Some(editor)) => editor.clone(),
            _ if self.kind_of(col) == CellKind::Check => CellEditor::Check,
            _ => CellEditor::Text,
        }
    }

    /// Where cell (display position, column) is drawn.
    fn cell_rect(&self, pos: usize, col: usize) -> Rect {
        let rows = &self.0.rows;
        match self.spans().into_iter().find(|s| s.col == col) {
            Some(s) => rect(s.x, rows.row_rect(pos).y, s.w, rows.row_h()),
            None => Rect::default(),
        }
    }

    /// The cursor as (display position, column).
    fn cursor_pos(&self) -> Option<(usize, usize)> {
        let cols = self.shown_order();
        let first = *cols.first()?;
        let fix = |c: usize| if cols.contains(&c) { c } else { first };
        let cursor = self.0.cells.cursor.get();
        if self.cell_mode() {
            let (row, col) = cursor?;
            return Some((self.pos_of(row)?, fix(col)));
        }
        let sel = self.0.rows.sel();
        let pos = sel.cursor().filter(|&i| sel.contains(i))?;
        Some((pos, cursor.map_or(first, |c| fix(c.1))))
    }

    /// Where data column `col` is among the shown columns.
    fn shown_index(&self, col: usize) -> Option<usize> {
        self.shown_order().iter().position(|&c| c == col)
    }

    /// The shown columns between data columns `a` and `b`, in display order.
    fn shown_between(&self, a: usize, b: usize) -> Vec<usize> {
        let cols = self.shown_order();
        let (Some(i), Some(j)) = (cols.iter().position(|&c| c == a), cols.iter().position(|&c| c == b)) else {
            return Vec::new();
        };
        cols[i.min(j)..=i.max(j)].to_vec()
    }

    /// After a row was moved in the data: keep the cursor, edit and undo
    /// history on the same rows.
    pub(super) fn remap_cell_rows(&self, map: &dyn Fn(usize) -> usize) {
        let s = &self.0.cells;
        s.cursor.set(s.cursor.get().map(|(r, c)| (map(r), c)));
        s.anchor.set(s.anchor.get().map(|(r, c)| (map(r), c)));
        if let Some(e) = s.edit.borrow_mut().as_mut() {
            e.row = map(e.row);
        }
        for step in s.undo.borrow_mut().iter_mut().chain(s.redo.borrow_mut().iter_mut()) {
            for ch in step.iter_mut() {
                ch.row = map(ch.row);
            }
        }
    }

    /// Selected display positions and columns in cell mode: the rectangle
    /// between the anchor and the cursor.
    fn selection_box(&self) -> Option<(RangeInclusive<usize>, Vec<usize>)> {
        let (p, c) = self.cursor_pos()?;
        let anchor = self.0.cells.anchor.get();
        let (ap, ac) = anchor
            .and_then(|(r, ac)| Some((self.pos_of(r)?, ac)))
            .filter(|&(_, ac)| self.shown_index(ac).is_some())
            .unwrap_or((p, c));
        Some((ap.min(p)..=ap.max(p), self.shown_between(ac, c)))
    }

    /// Selected display positions and the columns to take from each.
    fn selected_block(&self) -> (Vec<usize>, Vec<usize>) {
        if self.cell_mode() {
            match self.selection_box() {
                Some((p, c)) => (p.collect(), c),
                None => (Vec::new(), Vec::new()),
            }
        } else {
            let cols = self.shown_order();
            let positions = if cols.is_empty() { Vec::new() } else { self.0.rows.sel().indices() };
            (positions, cols)
        }
    }

    /// Move the cursor to (display position, column); `extend` keeps the
    /// anchor (Shift). Scrolls it into view. Returns whether the selection
    /// changed.
    fn move_cell(&self, pos: usize, col: usize, extend: bool) -> bool {
        let s = &self.0.cells;
        let Some(row) = self.row_at_pos(pos) else {
            return false;
        };
        let before = (s.cursor.get(), s.anchor.get());
        s.cursor.set(Some((row, col)));
        if !extend || s.anchor.get().is_none() {
            s.anchor.set(Some((row, col)));
        }
        s.reveal_col.set(Some(col));
        self.0.rows.reveal(pos);
        if self.cell_mode() {
            before != (s.cursor.get(), s.anchor.get())
        } else {
            self.0.rows.sel().move_to(pos, extend)
        }
    }

    /// The cell after (or before) the cursor, row by row; `None` past the ends.
    fn next_cell(&self, forward: bool) -> Option<(usize, usize)> {
        let shown = self.shown_order();
        let (len, cols) = (self.0.rows.len(), shown.len());
        if len == 0 || cols == 0 {
            return None;
        }
        let Some((p, c)) = self.cursor_pos() else {
            return forward.then_some((0, shown[0]));
        };
        let i = p * cols + self.shown_index(c)?;
        let j = if forward { i + 1 } else { i.checked_sub(1)? };
        (j < len * cols).then_some((j / cols, shown[j % cols]))
    }

    /// Arrows, Tab, Home/End (Ctrl: whole table), PageUp/PageDown, Ctrl+A
    /// and Enter in cell mode.
    fn cell_nav(&self, key: &Key) -> Option<bool> {
        let shown = self.shown_order();
        let len = self.0.rows.len();
        if len == 0 || shown.is_empty() {
            return None;
        }
        let (first, last) = (shown[0], shown[shown.len() - 1]);
        let m = modifiers::current();
        let cur = self.cursor_pos();
        let (p, c) = cur.unwrap_or((0, first));
        let ci = self.shown_index(c).unwrap_or(0);
        let page = self.0.rows.page();
        let to = match key {
            Key::Enter => {
                if let Some((p, _)) = cur {
                    self.fire_activate(p);
                }
                return Some(true);
            }
            Key::Tab => {
                let (p, c) = self.next_cell(!m.shift)?;
                if self.move_cell(p, c, false) {
                    self.fire_select();
                }
                return Some(true);
            }
            Key::SelectAll => {
                let s = &self.0.cells;
                let rows = self.display_order();
                let (Some(&top), Some(&bottom)) = (rows.first(), rows.last()) else {
                    return Some(true);
                };
                let before = (s.cursor.get(), s.anchor.get());
                s.anchor.set(Some((top, first)));
                s.cursor.set(Some((bottom, last)));
                let changed = before != (s.cursor.get(), s.anchor.get());
                if changed {
                    self.fire_select();
                }
                return Some(true);
            }
            Key::Left => (p, shown[ci.saturating_sub(1)]),
            Key::Right => (p, shown[(ci + 1).min(shown.len() - 1)]),
            Key::Up => (p.saturating_sub(1), c),
            Key::Down => ((p + 1).min(len - 1), c),
            Key::PageUp => (p.saturating_sub(page), c),
            Key::PageDown => ((p + page).min(len - 1), c),
            Key::Home if m.command() => (0, first),
            Key::Home => (p, first),
            Key::End if m.command() => (len - 1, last),
            Key::End => (p, last),
            _ => return None,
        };
        let (p, c) = if cur.is_some() { to } else { (0, first) };
        if self.move_cell(p, c, m.shift) {
            self.fire_select();
        }
        Some(true)
    }

    /// Start editing (display position, column). `typed`: the text that
    /// started it, which replaces the cell's text. Returns false if the
    /// cell can't be edited.
    fn begin_edit(&self, pos: usize, col: usize, typed: Option<&str>) -> bool {
        if !self.is_editable() || col >= self.column_count() {
            return false;
        }
        let Some(row) = self.row_at_pos(pos) else {
            return false;
        };
        let old = self.cell(row, col).unwrap_or_default();
        let input = match self.editor_of(col) {
            CellEditor::ReadOnly => return false,
            CellEditor::Check => {
                if typed.is_some_and(|t| t != " ") {
                    return false;
                }
                let new = if is_true(&old) { "false" } else { "true" };
                self.apply(vec![(row, col, new.to_string())]);
                return true;
            }
            editor @ (CellEditor::Text | CellEditor::Number { .. }) => {
                let number = match editor {
                    CellEditor::Number { min, max, step } => Some((min.min(max), max.max(min), step)),
                    _ => None,
                };
                let e = Box::new(TextEditor::new(false, 1));
                match typed {
                    Some(t) => {
                        let t = if number.is_some() { numeric(t) } else { t.to_string() };
                        if t.is_empty() {
                            return false;
                        }
                        e.key(&Key::Text(t));
                    }
                    None => {
                        e.set_text(old);
                        e.key(&Key::End);
                    }
                }
                EditInput::Text(e, number)
            }
            CellEditor::Choice(items) => {
                if items.is_empty() {
                    return false;
                }
                let mut i = items.iter().position(|x| *x == old).unwrap_or(0);
                if let Some(t) = typed {
                    i = first_match(&items, t).unwrap_or(i);
                }
                EditInput::Choice(items, i)
            }
        };
        *self.0.cells.edit.borrow_mut() = Some(Edit { row, col, input });
        self.0.cells.reveal_col.set(Some(col));
        self.0.rows.reveal(pos);
        true
    }

    /// A key while editing. Every key is used, so none leaves the table.
    fn edit_key(&self, key: &Key) -> bool {
        match key {
            Key::Escape | Key::Undo => {
                self.cancel_edit();
                return true;
            }
            Key::Enter => {
                self.commit_edit();
                return true;
            }
            Key::Tab => {
                self.commit_edit();
                if let Some((p, c)) = self.next_cell(!modifiers::current().shift) {
                    if self.move_cell(p, c, false) {
                        self.fire_select();
                    }
                }
                return true;
            }
            _ => {}
        }
        let mut edit = self.0.cells.edit.borrow_mut();
        let Some(edit) = edit.as_mut() else {
            return false;
        };
        match &mut edit.input {
            EditInput::Text(e, Some((min, max, step))) => match key {
                Key::Up | Key::Down => {
                    let dir = if *key == Key::Up { 1.0 } else { -1.0 };
                    let v = parse_number(&e.text()).unwrap_or(0.0);
                    e.set_text(format_number((v + dir * *step).clamp(*min, *max)));
                    e.key(&Key::End);
                }
                Key::Text(t) => {
                    let t = numeric(t);
                    if !t.is_empty() {
                        e.key(&Key::Text(t));
                    }
                }
                other => {
                    e.key(other);
                }
            },
            EditInput::Text(e, None) => {
                e.key(key);
            }
            EditInput::Choice(items, i) => {
                let n = items.len();
                match key {
                    Key::Up | Key::Left => *i = (*i + n - 1) % n,
                    Key::Down | Key::Right => *i = (*i + 1) % n,
                    Key::Text(t) if t == " " => *i = (*i + 1) % n,
                    Key::Text(t) => *i = first_match(items, t).unwrap_or(*i),
                    _ => {}
                }
            }
        }
        true
    }

    /// A click inside the cell being edited.
    fn edit_click(&self, at: Point) {
        if let Some(edit) = self.0.cells.edit.borrow_mut().as_mut() {
            match &mut edit.input {
                EditInput::Text(e, _) => e.place_caret(at),
                EditInput::Choice(items, i) => *i = (*i + 1) % items.len(),
            }
        }
    }

    /// The value pasted text `value` gives column `col`, or `None` if its
    /// editor does not accept it.
    fn accept(&self, col: usize, value: &str) -> Option<String> {
        match self.editor_of(col) {
            CellEditor::ReadOnly => None,
            CellEditor::Text => Some(value.to_string()),
            CellEditor::Number { min, max, .. } => {
                parse_number(value).map(|v| format_number(v.clamp(min.min(max), max.max(min))))
            }
            CellEditor::Check => {
                let v = value.trim();
                (v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("false"))
                    .then(|| v.to_lowercase())
            }
            CellEditor::Choice(items) => items.iter().find(|x| *x == value).cloned(),
        }
    }

    /// Ask `on_edit` whether cell (row, col) may change from `old` to `new`.
    fn ask(&self, row: usize, col: usize, old: &str, new: &str) -> bool {
        let mut ok = true;
        rows::fire(&self.0.cells.on_edit, |f| ok = f(self, row, col, old, new));
        ok
    }

    fn write(&self, row: usize, col: usize, value: &str) {
        let mut data = self.0.data.borrow_mut();
        let Some(cells) = data.get_mut(row) else {
            return;
        };
        if cells.len() <= col {
            cells.resize(col + 1, String::new());
        }
        cells[col] = value.to_string();
    }

    /// Change cells (data row, column, new text) as one undo step, each
    /// one if `on_edit` agrees. Returns whether any changed.
    fn apply(&self, edits: Vec<(usize, usize, String)>) -> bool {
        let mut group = Vec::new();
        for (row, col, new) in edits {
            if row >= self.row_count() {
                continue;
            }
            let old = self.cell(row, col).unwrap_or_default();
            if old == new || !self.ask(row, col, &old, &new) {
                continue;
            }
            self.write(row, col, &new);
            group.push(Change { row, col, old, new });
        }
        if group.is_empty() {
            return false;
        }
        self.0.cells.undo.borrow_mut().push(group);
        self.0.cells.redo.borrow_mut().clear();
        self.apply_sort();
        true
    }

    /// Set a cell back (or forward) for undo/redo, if `on_edit` agrees.
    fn replay(&self, row: usize, col: usize, to: &str) {
        let now = self.cell(row, col).unwrap_or_default();
        if now != to && self.ask(row, col, &now, to) {
            self.write(row, col, to);
        }
    }

    fn export(&self, sep: char, field: fn(&str) -> String) -> String {
        let line = |cells: Vec<String>| {
            let mut s = cells.join(&sep.to_string());
            s.push('\n');
            s
        };
        // The shown columns, in display order.
        let shown = self.shown_order();
        let titles: Vec<String> = {
            let columns = self.0.columns.borrow();
            shown.iter().map(|&c| field(&columns[c].title)).collect()
        };
        let mut out = line(titles);
        for r in self.display_order() {
            out += &line(shown.iter().map(|&c| field(&self.cell(r, c).unwrap_or_default())).collect());
        }
        out
    }
}

/// Draw a cell's content of kind `kind` in `area` (the cell less padding).
/// Returns whether text was cut short (drawn with "…").
fn draw_content(canvas: &mut Canvas, kind: CellKind, text: &str, area: Rect, align: Align, fg: Color, bold: bool) -> bool {
    let t = theme::current();
    match kind {
        CellKind::Check => {
            let b = check_rect(rect(area.x - PAD_X, area.y, area.w + 2.0 * PAD_X, area.h));
            let radius = (t.radius / 2.0).min(b.w / 4.0);
            if is_true(text) {
                canvas.fill_rounded_rect(b, radius, t.switch_on);
                icons::draw(canvas, Icon::Check, b.inset(b.w * 0.2), t.switch_knob_on);
            } else {
                canvas.fill_rounded_rect(b, radius, t.border);
                canvas.fill_rounded_rect(b.inset(1.5), radius - 1.5, t.background);
            }
            return false;
        }
        CellKind::Progress => {
            if let Some(v) = parse_number(text) {
                let track = rect(area.x, area.y + (area.h - BAR_H) / 2.0, area.w, BAR_H);
                canvas.fill_rounded_rect(track, BAR_H / 2.0, t.border);
                let w = track.w * (v as f32 / 100.0).clamp(0.0, 1.0);
                if w > 0.0 {
                    let bar = rect(track.x, track.y, w, BAR_H);
                    let color = if fg == t.on_accent { t.on_accent } else { t.accent };
                    canvas.fill_rounded_rect(bar, (BAR_H / 2.0).min(w / 2.0), color);
                }
                return false;
            }
        }
        CellKind::Icon => {
            if let Some(icon) = icon_named(text) {
                let size = (area.h - 8.0).clamp(8.0, CHECK_MAX);
                let r = rect(area.x, area.y + (area.h - size) / 2.0, size, size);
                icons::draw(canvas, icon, r, fg);
                return false;
            }
        }
        CellKind::Text => {}
    }
    let line_h = canvas.text().line_height(t.font_size);
    let w = canvas.text().measure(text, t.font_size).w.min(area.w);
    let at = Point::new(area.x + align.offset(area.w, w), area.y + (area.h - line_h) / 2.0);
    let mut cut = false;
    canvas.with_clip(area, |canvas| {
        cut = draw_cell_text(canvas, text, at, area.w, fg);
        if bold {
            draw_cell_text(canvas, text, Point::new(at.x + BOLD_SHIFT, at.y), area.w, fg);
        }
    });
    cut
}

/// A one-pixel frame just inside `r`.
fn frame(canvas: &mut Canvas, r: Rect, c: Color) {
    canvas.fill_rect(rect(r.x, r.y, r.w, 1.0), c);
    canvas.fill_rect(rect(r.x, r.y + r.h - 1.0, r.w, 1.0), c);
    canvas.fill_rect(rect(r.x, r.y, 1.0, r.h), c);
    canvas.fill_rect(rect(r.x + r.w - 1.0, r.y, 1.0, r.h), c);
}

/// The checkbox of a check cell `cell`.
fn check_rect(cell: Rect) -> Rect {
    let size = (cell.h - 8.0).clamp(8.0, CHECK_MAX);
    rect(cell.x + PAD_X, cell.y + (cell.h - size) / 2.0, size, size)
}

fn is_true(s: &str) -> bool {
    s.trim().eq_ignore_ascii_case("true")
}

/// The icon called `name`, ignoring case, spaces, dashes and underscores.
fn icon_named(name: &str) -> Option<Icon> {
    let key: String = name
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_lowercase();
    if key.is_empty() {
        return None;
    }
    ICONS
        .iter()
        .copied()
        .find(|i| format!("{i:?}").to_lowercase() == key)
}

fn parse_number(s: &str) -> Option<f64> {
    s.trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

/// Shortest text for `v`, without float noise like 0.30000000000000004.
fn format_number(v: f64) -> String {
    // `+ 0.0` turns -0 into 0.
    let v = (v * 1e9).round() / 1e9 + 0.0;
    format!("{v}")
}

/// Only the characters a number can have.
fn numeric(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | ',' | 'e' | 'E'))
        .collect()
}

/// The first of `items` starting with `typed`, ignoring case.
fn first_match(items: &[String], typed: &str) -> Option<usize> {
    let typed = typed.to_lowercase();
    items.iter().position(|x| x.to_lowercase().starts_with(&typed))
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn tsv_field(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::icon_named;
    use crate::prelude::*;

    fn table() -> Table {
        Table::new(["Name", "Qty", "Done"]).rows([
            ["apple", "3", "false"],
            ["pear", "10", "true"],
            ["fig", "7", "false"],
        ])
    }

    fn keys(t: &Table, keys: &[Key]) {
        for k in keys {
            t.key(k);
        }
    }

    fn text(s: &str) -> Key {
        Key::Text(s.into())
    }

    fn with_mods(m: Modifiers, f: impl FnOnce()) {
        modifiers::set(m);
        f();
        modifiers::set(Modifiers::default());
    }

    const SHIFT: Modifiers = Modifiers { shift: true, ctrl: false, alt: false, logo: false };
    const CTRL: Modifiers = Modifiers { shift: false, ctrl: true, alt: false, logo: false };

    fn click(t: &Table, p: Point) {
        let mut out = Vec::new();
        t.click(p, p, &mut out);
        out.into_iter().for_each(|a| a());
    }

    /// Middle of cell (display position, column) after layout.
    fn cell_point(t: &Table, pos: usize, col: usize) -> Point {
        let r = t.cell_rect(pos, col);
        Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0)
    }

    fn laid_out(t: Table) -> Option<(Table, Text)> {
        let text = Text::load_default().ok()?;
        let t = t.column_width(0, 100.0).column_width(1, 80.0).column_width(2, 80.0);
        t.layout(&text, Point::ZERO, Constraints::loose(Size::new(400.0, 300.0)));
        Some((t, text))
    }

    #[test]
    fn cell_selection_with_keys_and_shift() {
        let t = table().selection_unit(SelectionUnit::Cell);
        let fired = Rc::new(RefCell::new(0));
        let f = fired.clone();
        t.on_select(move |_| *f.borrow_mut() += 1);
        assert_eq!(t.current_cell(), None);
        keys(&t, &[Key::Down]); // from nothing: the first cell
        assert_eq!(t.current_cell(), Some((0, 0)));
        keys(&t, &[Key::Right, Key::Down]);
        assert_eq!(t.current_cell(), Some((1, 1)));
        assert_eq!(t.selected_cells(), vec![(1, 1)]);
        with_mods(SHIFT, || keys(&t, &[Key::Down, Key::Right]));
        assert_eq!(t.selected_cells(), vec![(1, 1), (1, 2), (2, 1), (2, 2)]);
        assert!(t.selected_rows().is_empty());
        assert_eq!(*fired.borrow(), 5);
        // The cursor follows its data row when sorted.
        t.sort_by(0, SortOrder::Ascending); // apple, fig, pear
        assert_eq!(t.current_cell(), Some((2, 2)));
        keys(&t, &[Key::SelectAll]);
        assert_eq!(t.selected_cells().len(), 9);
    }

    #[test]
    fn keys_move_between_cells() {
        let t = table().selection_unit(SelectionUnit::Cell);
        t.set_current_cell(1, 1);
        keys(&t, &[Key::End]);
        assert_eq!(t.current_cell(), Some((1, 2)));
        keys(&t, &[Key::Home]);
        assert_eq!(t.current_cell(), Some((1, 0)));
        with_mods(CTRL, || keys(&t, &[Key::End]));
        assert_eq!(t.current_cell(), Some((2, 2)));
        // Tab at the last cell is left to the window (focus moves on).
        assert!(!t.key(&Key::Tab));
        with_mods(CTRL, || keys(&t, &[Key::Home]));
        assert_eq!(t.current_cell(), Some((0, 0)));
        keys(&t, &[Key::Tab, Key::Tab, Key::Tab]); // wraps to the next row
        assert_eq!(t.current_cell(), Some((1, 0)));
        with_mods(SHIFT, || keys(&t, &[Key::Tab]));
        assert_eq!(t.current_cell(), Some((0, 2)));
        assert_eq!(t.selected_cells(), vec![(0, 2)], "Shift+Tab does not extend");
    }

    #[test]
    fn editing_with_f2_typing_enter_escape_and_tab() {
        let t = table().selection_unit(SelectionUnit::Cell).editable(true);
        t.set_current_cell(0, 0);
        keys(&t, &[Key::F2]);
        assert!(t.is_editing());
        keys(&t, &[text("s"), Key::Enter]);
        assert_eq!(t.cell(0, 0).as_deref(), Some("apples"));
        assert!(!t.is_editing());

        // Typing replaces; Escape drops it.
        keys(&t, &[text("x"), Key::Escape]);
        assert_eq!(t.cell(0, 0).as_deref(), Some("apples"));

        // Tab keeps the edit and moves on.
        keys(&t, &[text("plum"), Key::Tab]);
        assert_eq!(t.cell(0, 0).as_deref(), Some("plum"));
        assert_eq!(t.current_cell(), Some((0, 1)));

        // Not editable: typing does nothing.
        t.set_editable(false);
        keys(&t, &[text("9")]);
        assert!(!t.is_editing());
        assert_eq!(t.cell(0, 1).as_deref(), Some("3"));
    }

    #[test]
    fn on_edit_can_refuse() {
        let t = table().editable(true);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let log = seen.clone();
        t.on_edit(move |_, row, col, old, new| {
            log.borrow_mut().push((row, col, old.to_string(), new.to_string()));
            !new.is_empty()
        });
        t.set_selected_rows([1]); // row mode: column 0 by default
        keys(&t, &[Key::F2, Key::Backspace, Key::Backspace, Key::Backspace, Key::Backspace, Key::Enter]);
        assert_eq!(t.cell(1, 0).as_deref(), Some("pear"), "refused");
        keys(&t, &[Key::Right, text("12"), Key::Enter]);
        assert_eq!(t.cell(1, 1).as_deref(), Some("12"));
        assert_eq!(seen.borrow().len(), 2);
        assert_eq!(seen.borrow()[1], (1, 1, "10".into(), "12".into()));
    }

    #[test]
    fn number_check_and_choice_editors() {
        let t = table()
            .selection_unit(SelectionUnit::Cell)
            .editable(true)
            .column_editor(0, CellEditor::Choice(vec!["apple".into(), "fig".into(), "pear".into()]))
            .column_editor(1, CellEditor::Number { min: 0.0, max: 10.0, step: 0.5 })
            .column_kind(2, CellKind::Check);

        t.set_current_cell(0, 1);
        keys(&t, &[text("4a2"), Key::Enter]); // letters dropped, then clamped
        assert_eq!(t.cell(0, 1).as_deref(), Some("10"));
        keys(&t, &[Key::F2, Key::Down, Key::Down, Key::Enter]);
        assert_eq!(t.cell(0, 1).as_deref(), Some("9"));
        keys(&t, &[Key::F2, Key::Backspace, text("-"), Key::Enter]);
        assert_eq!(t.cell(0, 1).as_deref(), Some("9"), "not a number: kept");

        // A check column toggles at once with Space or F2.
        t.set_current_cell(0, 2);
        keys(&t, &[text(" ")]);
        assert_eq!(t.cell(0, 2).as_deref(), Some("true"));
        assert!(!t.is_editing());
        keys(&t, &[Key::F2]);
        assert_eq!(t.cell(0, 2).as_deref(), Some("false"));

        // Choices: Down goes to the next, typing picks by first letter.
        t.set_current_cell(0, 0);
        keys(&t, &[Key::F2, Key::Down, Key::Enter]);
        assert_eq!(t.cell(0, 0).as_deref(), Some("fig"));
        keys(&t, &[text("p"), Key::Enter]);
        assert_eq!(t.cell(0, 0).as_deref(), Some("pear"));
    }

    #[test]
    fn undo_and_redo() {
        let t = table().selection_unit(SelectionUnit::Cell).editable(true);
        t.set_current_cell(2, 0);
        keys(&t, &[text("kiwi"), Key::Enter]);
        keys(&t, &[text("lime"), Key::Enter]);
        assert_eq!(t.cell(2, 0).as_deref(), Some("lime"));
        keys(&t, &[Key::Undo]);
        assert_eq!(t.cell(2, 0).as_deref(), Some("kiwi"));
        keys(&t, &[Key::Undo]);
        assert_eq!(t.cell(2, 0).as_deref(), Some("fig"));
        assert!(!t.undo());
        keys(&t, &[Key::Redo]);
        assert_eq!(t.cell(2, 0).as_deref(), Some("kiwi"));
        assert!(t.can_redo());
        // A new edit clears what could be redone.
        keys(&t, &[text("plum"), Key::Enter]);
        assert!(!t.can_redo());
        assert!(t.undo());
        assert_eq!(t.cell(2, 0).as_deref(), Some("kiwi"));
    }

    #[test]
    fn copy_and_paste() {
        let t = table()
            .selection_unit(SelectionUnit::Cell)
            .editable(true)
            .column_editor(1, CellEditor::Number { min: 0.0, max: 100.0, step: 1.0 });
        let copied = Rc::new(RefCell::new(String::new()));
        let c = copied.clone();
        t.on_copy(move |_, s| *c.borrow_mut() = s);
        t.set_current_cell(0, 0);
        with_mods(SHIFT, || keys(&t, &[Key::Down, Key::Right]));
        keys(&t, &[Key::Copy]);
        assert_eq!(*copied.borrow(), "apple\t3\npear\t10");

        // Paste from the current cell; the bad number is skipped, the
        // extra column and row are dropped. One undo step.
        t.on_paste(|_| Some("4\ty\tz\nnope\tw\n\nr\n".into()));
        t.set_current_cell(1, 1);
        keys(&t, &[Key::Paste]);
        assert_eq!(t.row(1).unwrap(), ["pear", "4", "y"]);
        assert_eq!(t.row(2).unwrap(), ["fig", "7", "w"]);
        assert_eq!(t.selected_cells().len(), 4, "the pasted block is selected");
        t.undo();
        assert_eq!(t.row(1).unwrap(), ["pear", "10", "true"]);
        assert_eq!(t.row(2).unwrap(), ["fig", "7", "false"]);

        // Row mode copies whole rows; read-only tables don't paste.
        let t = table();
        t.set_selected_rows([2]);
        assert_eq!(t.copy_selection(), "fig\t7\tfalse");
        assert!(!t.paste("a"));
    }

    #[test]
    fn export_csv_and_tsv() {
        let t = Table::new(["Name", "Note"]).rows([["a,b", "say \"hi\""], ["c", "two\nlines"]]);
        assert_eq!(
            t.to_csv(),
            "Name,Note\n\"a,b\",\"say \"\"hi\"\"\"\nc,\"two\nlines\"\n"
        );
        t.sort_by(0, SortOrder::Descending);
        assert_eq!(t.to_tsv(), "Name\tNote\nc\ttwo lines\na,b\tsay \"hi\"\n");
    }

    #[test]
    fn clicks_select_cells_edit_and_toggle() {
        let Some((t, font)) = laid_out(
            table()
                .selection_unit(SelectionUnit::Cell)
                .column_kind(2, CellKind::Check),
        ) else {
            return;
        };
        let activated = Rc::new(RefCell::new(None));
        let a = activated.clone();
        t.on_activate(move |_, row| *a.borrow_mut() = Some(row));
        click(&t, cell_point(&t, 0, 1));
        assert_eq!(t.current_cell(), Some((0, 1)));
        with_mods(SHIFT, || click(&t, cell_point(&t, 1, 2)));
        assert_eq!(t.selected_cells(), vec![(0, 1), (0, 2), (1, 1), (1, 2)]);

        // Not editable: double-click activates.
        click(&t, cell_point(&t, 2, 0));
        click(&t, cell_point(&t, 2, 0));
        assert_eq!(*activated.borrow(), Some(2));

        // Editable: double-click edits instead; clicking elsewhere keeps it.
        t.set_editable(true);
        *activated.borrow_mut() = None;
        click(&t, cell_point(&t, 1, 0));
        click(&t, cell_point(&t, 1, 0));
        assert!(t.is_editing());
        assert_eq!(*activated.borrow(), None);
        t.layout(&font, Point::ZERO, Constraints::loose(Size::new(400.0, 300.0)));
        keys(&t, &[Key::End, text("!")]);
        click(&t, cell_point(&t, 0, 0));
        assert!(!t.is_editing());
        assert_eq!(t.cell(1, 0).as_deref(), Some("pear!"));

        // A click on a check cell's box flips it.
        let r = t.cell_rect(0, 2);
        click(&t, Point::new(r.x + 8.0 + 4.0, r.y + r.h / 2.0));
        assert_eq!(t.cell(0, 2).as_deref(), Some("true"));
    }

    #[test]
    fn renderers_and_styles_paint() {
        let Some((t, text)) = laid_out(
            table()
                .column_kind(1, CellKind::Progress)
                .column_kind(2, CellKind::Check)
                .cell_style(|row, _, _| {
                    (row == 1).then(|| CellStyle::new().background(Color::rgb(0xff0000)).bold(true))
                }),
        ) else {
            return;
        };
        assert_eq!(icon_named("chevron-right"), Some(Icon::ChevronRight));
        assert_eq!(icon_named("Info"), Some(Icon::Info));
        assert_eq!(icon_named("nothing"), None);

        let (w, h) = (400, 300);
        let mut buf = vec![0u32; w * h];
        let mut canvas = Canvas::new(&mut buf, w, h, 1.0, &text);
        let input = Input::default();
        t.paint(&mut canvas, &input);
        // Row 1 (pear) has a red background; look left of its text.
        let r = t.cell_rect(1, 0);
        let (x, y) = ((r.x + 3.0) as usize, (r.y + 2.0) as usize);
        assert_eq!(buf[y * w + x], Color::rgb(0xff0000).pack());
    }
}
