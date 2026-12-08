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
use crate::base::geometry::{Point, Rect};
use crate::render::canvas::Canvas;
use crate::ui::icons::{self, Icon};
use crate::ui::modifiers;
use crate::ui::theme;
use crate::ui::widget::{Align, Key};
use crate::ui::widgets::table_rows::draw_cell_text;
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

type CopyFn = Box<dyn FnMut(&Table, String)>;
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
    kinds: RefCell<Vec<CellKind>>,
    on_copy: RefCell<Option<CopyFn>>,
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

    /// What to do on Ctrl+C: gets the selection as tab-separated text (see
    /// `copy_selection`), e.g. to put it on the clipboard.
    pub fn on_copy(&self, f: impl FnMut(&Table, String) + 'static) {
        *self.0.cells.on_copy.borrow_mut() = Some(Box::new(f));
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

    /// Forget the cursor (new rows).
    pub(super) fn reset_cells(&self) {
        let s = &self.0.cells;
        s.cursor.set(None);
        s.anchor.set(None);
    }

    /// A key, before the table's own handling. `Some(used)` if it was
    /// handled here.
    pub(super) fn cells_key(&self, key: &Key) -> Option<bool> {
        if let Key::Copy = key {
            let text = self.copy_selection();
            rows::fire(&self.0.cells.on_copy, |f| f(self, text));
            return Some(true);
        }
        if self.cell_mode() {
            return self.cell_nav(key);
        }
        None
    }

    /// A click on display row `pos`, in column `col`, at `at`; `double` if
    /// it completes a double-click. Returns true if handled here (cell
    /// mode; the table then skips its row selection and `on_activate`).
    pub(super) fn press_cell(&self, pos: usize, col: Option<usize>, double: bool) -> bool {
        if !self.cell_mode() {
            return false;
        }
        let Some(col) = col else {
            return false;
        };
        if self.move_cell(pos, col, modifiers::current().shift) {
            self.fire_select();
        }
        if double {
            // Edit the cell if it can be, otherwise activate its row.
            match self.row_at_pos(pos).filter(|_| self.can_edit(col)) {
                Some(row) => self.edit_cell(row, col),
                None => self.fire_activate(pos),
            }
        }
        true
    }

    /// Worked out once before the rows are painted.
    pub(super) fn cell_paint(&self, focused: bool) -> CellPaint {
        let s = &self.0.cells;
        let cell_mode = self.cell_mode();
        CellPaint {
            focused,
            cell_mode,
            sel: if cell_mode { self.selection_box() } else { None },
            cursor: if focused && cell_mode {
                self.cursor_pos()
            } else {
                None
            },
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
        let kind = ctx.kinds.get(col).copied().unwrap_or_default();
        let inner = rect(full.x + PAD_X, full.y, full.w - 2.0 * PAD_X, full.h);
        canvas.with_clip(full, |canvas| cut = draw_content(canvas, kind, text, inner, align, fg, style.bold));
        if ctx.cursor == Some((pos, col)) {
            let c = if selected && ctx.focused { t.on_accent } else { t.accent };
            frame(canvas, full, c);
        }
        cut
    }

    /// After the table's layout: scroll to the cursor's column.
    pub(super) fn layout_cells(&self) {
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
    }

    // ---- inside ----

    pub(super) fn cell_mode(&self) -> bool {
        self.0.cells.unit.get() == SelectionUnit::Cell
    }

    /// Display position of data row `row`, if shown.
    fn pos_of(&self, row: usize) -> Option<usize> {
        self.pos_of_row(row)
    }


    /// Where cell (display position, column) is drawn.
    pub(super) fn cell_rect(&self, pos: usize, col: usize) -> Rect {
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
        if let Some((r, c)) = self.0.editing.get() {
            self.0.editing.set(Some((map(r), c)));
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

    fn text_key(s: &str) -> Key {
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
    fn clicks_select_cells_and_double_click_edits() {
        let Some((t, text)) = laid_out(table().selection_unit(SelectionUnit::Cell).editable(true)) else {
            return;
        };
        click(&t, cell_point(&t, 1, 2));
        assert_eq!(t.current_cell(), Some((1, 2)));
        with_mods(SHIFT, || click(&t, cell_point(&t, 2, 1)));
        assert_eq!(t.selected_cells().len(), 4);
        // A double-click on an editable cell edits it.
        let p = cell_point(&t, 0, 0);
        click(&t, p);
        click(&t, p);
        assert_eq!(t.editing_cell(), Some((0, 0)));
        t.layout(&text, Point::ZERO, Constraints::loose(Size::new(400.0, 300.0)));
        t.key(&text_key("!"));
        t.key(&Key::Enter);
        assert!(t.cell(0, 0).is_some_and(|c| c.ends_with('!')));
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
