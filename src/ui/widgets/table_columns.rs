//! `Table` column features: hiding, reordering, freezing, fitting, width
//! limits and stretching, alignment, grouped headers, multi-column sorting
//! with custom comparisons, the header menu (sort, filter by value, group,
//! fit, freeze, hide, choose columns), and saving/restoring the column
//! layout.

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::fmt;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::base::geometry::{Point, Rect};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::icons::Icon;
use crate::ui::theme;
use crate::ui::widget::{Align, DragFn, Input, Widget};
use crate::ui::widgets::menu::{Menu, MenuItem};
use crate::ui::widgets::rows::{rect, BORDER, PAD_X};
use crate::ui::widgets::table::{SortOrder, Table, ARROW, ARROW_ROOM, MIN_COLUMN};
use crate::ui::window::Window;

/// How close to a header edge the pointer must be to resize the column.
const EDGE_GRAB: f32 = 4.0;
/// Two presses on the same header edge within this time fit the column.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// How far a header must be dragged before it starts to move.
const DRAG_THRESHOLD: f32 = 4.0;
/// Size of the sort priority digits, relative to the font.
const RANK_SCALE: f32 = 0.75;
/// Size of the funnel on a filtered column's header, and its room.
const FUNNEL: f32 = 9.0;
const FUNNEL_ROOM: f32 = FUNNEL + 5.0;
/// Most values the header menu's filter list offers.
const FILTER_VALUES: usize = 40;

type SortFn = Rc<dyn Fn(&str, &str) -> Ordering>;

/// A saved column layout of a `Table`: widths, order, visibility and sort.
/// Get one with `Table::layout_state`, put it back with
/// `Table::set_layout_state`. `to_string` and `parse` turn it into text and
/// back, e.g. to keep it in a settings file:
///
/// ```text
/// widths=120,auto,80
/// order=2,0,1
/// visible=1,1,0
/// sort=1a,0d
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableLayout {
    /// Each data column's width; `None` sizes it automatically.
    pub widths: Vec<Option<f32>>,
    /// Data columns in the order shown, left to right (hidden ones too).
    pub order: Vec<usize>,
    /// Whether each data column is shown.
    pub visible: Vec<bool>,
    /// Sort keys, most important first.
    pub sort: Vec<(usize, SortOrder)>,
}

impl TableLayout {
    /// Read the text `to_string` writes. Unknown lines are ignored, missing
    /// ones stay empty (and leave that part of a table as it is).
    pub fn parse(s: &str) -> Result<TableLayout, String> {
        fn list<T>(v: &str, item: impl Fn(&str) -> Option<T>) -> Result<Vec<T>, String> {
            v.split(',')
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(|p| item(p).ok_or_else(|| format!("bad value {p:?}")))
                .collect()
        }
        let mut layout = TableLayout::default();
        for line in s.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let Some((key, value)) = line.split_once('=') else {
                return Err(format!("bad line {line:?}"));
            };
            match key.trim() {
                "widths" => {
                    layout.widths = list(value, |p| match p {
                        "auto" => Some(None),
                        _ => p.parse::<f32>().ok().filter(|w| w.is_finite()).map(Some),
                    })?
                }
                "order" => layout.order = list(value, |p| p.parse().ok())?,
                "visible" => {
                    layout.visible = list(value, |p| match p {
                        "1" => Some(true),
                        "0" => Some(false),
                        _ => None,
                    })?
                }
                "sort" => {
                    layout.sort = list(value, |p| {
                        let dir = match p.chars().last()? {
                            'a' => SortOrder::Ascending,
                            'd' => SortOrder::Descending,
                            _ => return None,
                        };
                        Some((p[..p.len() - 1].parse().ok()?, dir))
                    })?
                }
                _ => {}
            }
        }
        Ok(layout)
    }
}

impl fmt::Display for TableLayout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let join = |items: Vec<String>| items.join(",");
        let widths = self.widths.iter().map(|w| w.map_or("auto".into(), |w| w.to_string()));
        writeln!(f, "widths={}", join(widths.collect()))?;
        writeln!(f, "order={}", join(self.order.iter().map(usize::to_string).collect()))?;
        let visible = self.visible.iter().map(|&v| if v { "1" } else { "0" }.to_string());
        writeln!(f, "visible={}", join(visible.collect()))?;
        let sort = self.sort.iter().map(|&(c, dir)| {
            format!("{c}{}", if dir == SortOrder::Ascending { 'a' } else { 'd' })
        });
        writeln!(f, "sort={}", join(sort.collect()))
    }
}

/// Per-column settings beside the title and width.
struct Extra {
    visible: bool,
    min: f32,
    max: f32,
    /// Share of the leftover width (0: none).
    stretch: f32,
    /// Width added by stretching in the last layout.
    extra: f32,
    align: Align,
    sort_fn: Option<SortFn>,
}

impl Default for Extra {
    fn default() -> Self {
        Extra {
            visible: true,
            min: 0.0,
            max: f32::INFINITY,
            stretch: 0.0,
            extra: 0.0,
            align: Align::Start,
            sort_fn: None,
        }
    }
}

/// The column state a `Table` keeps for these features.
pub(super) struct ColumnState {
    extras: RefCell<Vec<Extra>>,
    /// Data columns in display order (hidden ones included).
    order: RefCell<Vec<usize>>,
    frozen: Cell<usize>,
    groups: RefCell<Vec<(String, Range<usize>)>>,
    /// Sort keys, most important first.
    sort: RefCell<Vec<(usize, SortOrder)>>,
    /// Columns to fit to their content in the next layout.
    fits: RefCell<Vec<usize>>,
    movable: Cell<bool>,
    menu: Cell<bool>,
    /// The column being dragged to a new place.
    dragging: Cell<Option<usize>>,
    last_edge_press: Cell<Option<(Instant, usize)>>,
}

impl ColumnState {
    pub fn new(count: usize) -> Self {
        ColumnState {
            extras: RefCell::new((0..count).map(|_| Extra::default()).collect()),
            order: RefCell::new((0..count).collect()),
            frozen: Cell::new(0),
            groups: RefCell::new(Vec::new()),
            sort: RefCell::new(Vec::new()),
            fits: RefCell::new(Vec::new()),
            movable: Cell::new(true),
            menu: Cell::new(true),
            dragging: Cell::new(None),
            last_edge_press: Cell::new(None),
        }
    }
}

/// A shown column's place on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Span {
    /// The data column.
    pub col: usize,
    pub x: f32,
    pub w: f32,
    /// Stays put while scrolling sideways.
    pub frozen: bool,
    pub align: Align,
    /// The part not hidden under the frozen columns.
    pub left: f32,
}

impl Span {
    /// The part of the column that shows, between `y` and `y + h`.
    pub fn clip(&self, y: f32, h: f32) -> Rect {
        rect(self.left, y, self.x + self.w - self.left, h)
    }

    /// Where to draw text `w` wide in `room` (already inside the padding).
    pub fn text_x(&self, room: Rect, w: f32) -> f32 {
        room.x + self.align.offset(room.w, w)
    }
}

/// A press on a column title, followed while the button is held.
struct HeaderPress {
    table: Table,
    col: usize,
    at: Point,
    last: Point,
    moved: bool,
}

impl Drop for HeaderPress {
    /// The press ended. If the header was not dragged, it was a click.
    fn drop(&mut self) {
        self.table.0.colx.dragging.set(None);
        if !self.moved && self.table.header_column_at(self.last) == Some(self.col) {
            self.table.focus();
            self.table.press_header(self.col);
        }
    }
}

impl Table {
    // ---- Builders ------------------------------------------------------

    /// Keep the first `n` shown columns in place while scrolling sideways.
    pub fn frozen_columns(self, n: usize) -> Self {
        self.set_frozen_columns(n);
        self
    }

    /// Column `col` never gets narrower than `width`.
    pub fn column_min_width(self, col: usize, width: f32) -> Self {
        self.set_column_min_width(col, width);
        self
    }

    /// Column `col` never gets wider than `width`.
    pub fn column_max_width(self, col: usize, width: f32) -> Self {
        self.set_column_max_width(col, width);
        self
    }

    /// Let column `col` take a `weight` share of the width the columns
    /// leave free (see `set_column_stretch`).
    pub fn column_stretch(self, col: usize, weight: f32) -> Self {
        self.set_column_stretch(col, weight);
        self
    }

    /// Align column `col`'s cells and title (default `Align::Start`).
    pub fn column_align(self, col: usize, align: Align) -> Self {
        self.set_column_align(col, align);
        self
    }

    /// Add a header row label spanning data columns `cols` (see
    /// `add_header_group`).
    pub fn header_group(self, label: impl Into<String>, cols: Range<usize>) -> Self {
        self.add_header_group(label, cols);
        self
    }

    /// Compare column `col`'s cells with `f` when sorting, instead of the
    /// default (numbers as numbers, text ignoring case).
    pub fn column_sort_fn(self, col: usize, f: impl Fn(&str, &str) -> Ordering + 'static) -> Self {
        self.set_column_sort_fn(col, f);
        self
    }

    /// Whether headers can be dragged to reorder columns (default true).
    pub fn columns_movable(self, movable: bool) -> Self {
        self.0.colx.movable.set(movable);
        self
    }

    /// Whether right-clicking the header opens the column menu (default
    /// true): on a title it can sort, filter by value, group by, fit,
    /// freeze and hide that column; anywhere it can show and hide columns.
    /// `Menu::attach` on the table replaces it.
    pub fn column_menu(self, enabled: bool) -> Self {
        self.0.colx.menu.set(enabled);
        self
    }

    // ---- Visibility and order -------------------------------------------

    /// Show or hide data column `col`. Its cells are kept.
    pub fn set_column_visible(&self, col: usize, visible: bool) {
        if let Some(e) = self.0.colx.extras.borrow_mut().get_mut(col) {
            e.visible = visible;
        }
    }

    /// Whether data column `col` is shown (false if there is no such column).
    pub fn column_visible(&self, col: usize) -> bool {
        self.0.colx.extras.borrow().get(col).is_some_and(|e| e.visible)
    }

    /// Data columns in the order shown, left to right (hidden ones too).
    pub fn column_order(&self) -> Vec<usize> {
        self.0.colx.order.borrow().clone()
    }

    /// Show the data columns in this order. Invalid and repeated indices
    /// are skipped; columns left out follow in their current order.
    pub fn set_column_order(&self, order: impl IntoIterator<Item = usize>) {
        let count = self.column_count();
        let mut new: Vec<usize> = Vec::with_capacity(count);
        for c in order {
            if c < count && !new.contains(&c) {
                new.push(c);
            }
        }
        for &c in self.0.colx.order.borrow().iter() {
            if !new.contains(&c) {
                new.push(c);
            }
        }
        *self.0.colx.order.borrow_mut() = new;
    }

    pub fn set_frozen_columns(&self, n: usize) {
        self.0.colx.frozen.set(n);
    }

    /// How many shown columns stay in place while scrolling sideways.
    pub fn frozen_column_count(&self) -> usize {
        self.0.colx.frozen.get()
    }

    // ---- Widths ---------------------------------------------------------

    pub fn set_column_min_width(&self, col: usize, width: f32) {
        if let Some(e) = self.0.colx.extras.borrow_mut().get_mut(col) {
            e.min = width.max(0.0);
        }
    }

    pub fn set_column_max_width(&self, col: usize, width: f32) {
        if let Some(e) = self.0.colx.extras.borrow_mut().get_mut(col) {
            e.max = width.max(0.0);
        }
    }

    /// When the shown columns are narrower than the table, the width left
    /// over is shared among stretch columns by `weight` (0: no stretch).
    /// A stretch column's own width (set or automatic) is its minimum.
    pub fn set_column_stretch(&self, col: usize, weight: f32) {
        if let Some(e) = self.0.colx.extras.borrow_mut().get_mut(col) {
            e.stretch = weight.max(0.0);
        }
    }

    /// Fit column `col` to its title and every cell, in the next layout.
    /// Double-clicking a header's right edge does this too.
    pub fn fit_column(&self, col: usize) {
        if col < self.column_count() {
            self.0.colx.fits.borrow_mut().push(col);
        }
    }

    // ---- Alignment and groups -----------------------------------------

    pub fn set_column_align(&self, col: usize, align: Align) {
        if let Some(e) = self.0.colx.extras.borrow_mut().get_mut(col) {
            e.align = align;
        }
    }

    /// How column `col`'s cells are aligned.
    pub fn column_alignment(&self, col: usize) -> Align {
        self.0.colx.extras.borrow().get(col).map_or(Align::Start, |e| e.align)
    }

    /// Add a label in an extra header row above the titles, spanning data
    /// columns `cols`. Where reordering splits them up, each run of
    /// neighbouring columns gets the label.
    pub fn add_header_group(&self, label: impl Into<String>, cols: Range<usize>) {
        self.0.colx.groups.borrow_mut().push((label.into(), cols));
    }

    /// The header groups: label and data columns.
    pub fn header_groups(&self) -> Vec<(String, Range<usize>)> {
        self.0.colx.groups.borrow().clone()
    }

    /// Remove every header group (and the extra header row).
    pub fn clear_header_groups(&self) {
        self.0.colx.groups.borrow_mut().clear();
    }

    // ---- Sorting --------------------------------------------------------

    /// The columns sorted by, most important first. Shift+click a header
    /// to add one.
    pub fn sort_keys(&self) -> Vec<(usize, SortOrder)> {
        self.0.colx.sort.borrow().clone()
    }

    /// Sort by these columns: rows equal in the first are ordered by the
    /// second, and so on. Invalid and repeated columns are skipped.
    pub fn set_sort_keys(&self, keys: impl IntoIterator<Item = (usize, SortOrder)>) {
        let count = self.column_count();
        let mut new: Vec<(usize, SortOrder)> = Vec::new();
        for (c, dir) in keys {
            if c < count && !new.iter().any(|k| k.0 == c) {
                new.push((c, dir));
            }
        }
        *self.0.colx.sort.borrow_mut() = new;
        self.apply_sort();
    }

    pub fn set_column_sort_fn(&self, col: usize, f: impl Fn(&str, &str) -> Ordering + 'static) {
        if let Some(e) = self.0.colx.extras.borrow_mut().get_mut(col) {
            e.sort_fn = Some(Rc::new(f));
        }
        self.apply_sort();
    }

    // ---- Saving the layout --------------------------------------------

    /// The column widths, order, visibility and sort, to restore later.
    pub fn layout_state(&self) -> TableLayout {
        let extras = self.0.colx.extras.borrow();
        TableLayout {
            widths: self.0.columns.borrow().iter().map(|c| c.width).collect(),
            order: self.column_order(),
            visible: extras.iter().map(|e| e.visible).collect(),
            sort: self.sort_keys(),
        }
    }

    /// Put back a layout from `layout_state`. Parts that are empty are left
    /// alone; entries for columns this table lacks are ignored.
    pub fn set_layout_state(&self, layout: &TableLayout) {
        for (c, w) in self.0.columns.borrow_mut().iter_mut().zip(&layout.widths) {
            c.width = w.map(|w| w.max(MIN_COLUMN));
        }
        if !layout.order.is_empty() {
            self.set_column_order(layout.order.iter().copied());
        }
        for (c, &v) in layout.visible.iter().enumerate() {
            self.set_column_visible(c, v);
        }
        self.set_sort_keys(layout.sort.iter().copied());
    }

    // ---- Internals: geometry -------------------------------------------

    /// Column `col`'s own width, within its limits (no stretch).
    pub(super) fn base_width(&self, col: usize) -> f32 {
        let w = self.0.columns.borrow().get(col).map_or(0.0, |c| c.width());
        let extras = self.0.colx.extras.borrow();
        let Some(e) = extras.get(col) else { return w };
        w.max(e.min).min(e.max.max(e.min))
    }

    /// Column `col`'s width on screen.
    pub(super) fn width_of(&self, col: usize) -> f32 {
        let extra = self.0.colx.extras.borrow().get(col).map_or(0.0, |e| e.extra);
        self.base_width(col) + extra
    }

    /// Shown data columns, in display order.
    pub(super) fn shown_order(&self) -> Vec<usize> {
        let extras = self.0.colx.extras.borrow();
        let order = self.0.colx.order.borrow();
        order.iter().copied().filter(|&c| extras.get(c).is_some_and(|e| e.visible)).collect()
    }

    /// Width of the shown columns, without stretch.
    pub(super) fn content_width(&self) -> f32 {
        self.shown_order().into_iter().map(|c| self.base_width(c)).sum()
    }

    /// Header rows: the titles, plus one for groups if there are any.
    pub(super) fn header_rows(&self) -> usize {
        if self.0.colx.groups.borrow().is_empty() {
            1
        } else {
            2
        }
    }

    /// Share the room `view_w` leaves beside `content_w` among stretch
    /// columns. Returns the new content width.
    pub(super) fn stretch(&self, content_w: f32, view_w: f32) -> f32 {
        let shown = self.shown_order();
        let bases: Vec<f32> = (0..self.column_count()).map(|c| self.base_width(c)).collect();
        let mut extras = self.0.colx.extras.borrow_mut();
        for e in extras.iter_mut() {
            e.extra = 0.0;
        }
        let mut free = view_w - content_w;
        // Columns still able to grow; those that hit their maximum drop out.
        let mut open: Vec<usize> = shown.into_iter().filter(|&c| extras[c].stretch > 0.0).collect();
        while free > 0.5 && !open.is_empty() {
            let total: f32 = open.iter().map(|&c| extras[c].stretch).sum();
            let mut used = 0.0;
            let mut capped = false;
            for &c in &open {
                let e = &mut extras[c];
                let room = (e.max - bases[c] - e.extra).max(0.0);
                let add = (free * e.stretch / total).min(room);
                capped |= add >= room;
                e.extra += add;
                used += add;
            }
            free -= used;
            if !capped {
                break;
            }
            open.retain(|&c| extras[c].max - bases[c] - extras[c].extra > 0.5);
        }
        content_w + extras.iter().map(|e| e.extra).sum::<f32>()
    }

    /// Where the scrolling columns start on screen: right of the frozen ones.
    fn frozen_edge(&self) -> f32 {
        let view = self.0.rows.view();
        let n = self.0.colx.frozen.get();
        view.x + self.gutter_w() + self.shown_order().into_iter().take(n).map(|c| self.width_of(c)).sum::<f32>()
    }

    /// Every shown column's place on screen, in display order.
    pub(super) fn spans(&self) -> Vec<Span> {
        let view = self.0.rows.view();
        let scroll = self.0.rows.scroll_x();
        let frozen_n = self.0.colx.frozen.get();
        let edge = self.frozen_edge();
        // The row number gutter (if any) stays at the left, like a frozen column.
        let mut x = self.gutter_w();
        let mut spans = Vec::new();
        for (i, col) in self.shown_order().into_iter().enumerate() {
            let w = self.width_of(col);
            let frozen = i < frozen_n;
            let sx = view.x + x - if frozen { 0.0 } else { scroll };
            spans.push(Span {
                col,
                x: sx,
                w,
                frozen,
                align: self.column_alignment(col),
                left: if frozen { sx } else { sx.max(edge) },
            });
            x += w;
        }
        spans
    }

    /// The shown columns at least partly in view.
    pub(super) fn spans_in_view(&self) -> Vec<Span> {
        let view = self.0.rows.view();
        self.spans()
            .into_iter()
            .filter(|s| s.x + s.w > s.left && s.left < view.x + view.w && s.x + s.w > view.x)
            .collect()
    }

    /// Both header rows (groups and titles), across the scrollbar too.
    fn header_area(&self) -> Rect {
        let header = self.0.header.get();
        let inner = self.rect().inset(BORDER);
        let extra = (self.header_rows() - 1) as f32 * header.h;
        rect(inner.x, header.y - extra, inner.w, header.h + extra)
    }

    /// The column whose right edge is under `at` in the header.
    pub(super) fn edge_at(&self, at: Point) -> Option<usize> {
        if !self.0.header.get().contains(at) {
            return None;
        }
        let spans = self.spans_in_view();
        // Frozen edges win: scrolling columns slide under them.
        let near = |s: &&Span| {
            let edge = s.x + s.w;
            edge >= s.left && (at.x - edge).abs() <= EDGE_GRAB
        };
        let frozen = spans.iter().rev().filter(|s| s.frozen).find(near);
        frozen.or_else(|| spans.iter().rev().find(near)).map(|s| s.col)
    }

    /// The data column under `at` in the header.
    pub(super) fn header_column_at(&self, at: Point) -> Option<usize> {
        if !self.0.header.get().contains(at) {
            return None;
        }
        self.spans_in_view()
            .iter()
            .find(|s| at.x >= s.left && at.x < s.x + s.w)
            .map(|s| s.col)
    }

    // ---- Internals: sorting --------------------------------------------

    /// Order data rows `order` by the sort keys (stable: ties keep their order).
    pub(super) fn sort_rows(&self, order: &mut [usize]) {
        let keys = self.0.colx.sort.borrow();
        if keys.is_empty() {
            return;
        }
        let extras = self.0.colx.extras.borrow();
        let fns: Vec<Option<SortFn>> =
            keys.iter().map(|&(c, _)| extras.get(c).and_then(|e| e.sort_fn.clone())).collect();
        let data = self.0.data.borrow();
        order.sort_by(|&a, &b| {
            for (&(col, dir), f) in keys.iter().zip(&fns) {
                let cell = |r: usize| data[r].get(col).map_or("", String::as_str);
                let o = match f {
                    Some(f) => f(cell(a), cell(b)),
                    None => self.0.data_state.column_type(col).compare(cell(a), cell(b)),
                };
                let o = if dir == SortOrder::Descending { o.reverse() } else { o };
                if o != Ordering::Equal {
                    return o;
                }
            }
            Ordering::Equal
        });
    }

    /// A header click on `col`: sort by it alone, or reverse it. With
    /// `add` (Shift held), add it as the next sort key, or reverse it
    /// where it is.
    pub(super) fn sort_click(&self, col: usize, add: bool) {
        let mut keys = self.sort_keys();
        let flip = |d: SortOrder| match d {
            SortOrder::Ascending => SortOrder::Descending,
            SortOrder::Descending => SortOrder::Ascending,
        };
        if add {
            match keys.iter_mut().find(|k| k.0 == col) {
                Some(k) => k.1 = flip(k.1),
                None => keys.push((col, SortOrder::Ascending)),
            }
        } else {
            let dir = match keys.first() {
                Some(&(c, SortOrder::Ascending)) if c == col => SortOrder::Descending,
                _ => SortOrder::Ascending,
            };
            keys = vec![(col, dir)];
        }
        self.set_sort_keys(keys);
    }

    // ---- Internals: layout ---------------------------------------------

    /// Fit the columns `fit_column` asked for.
    pub(super) fn apply_fits(&self, text: &Text) {
        let fits = std::mem::take(&mut *self.0.colx.fits.borrow_mut());
        if fits.is_empty() {
            return;
        }
        let font = theme::current().font_size;
        let data = self.0.data.borrow();
        let mut columns = self.0.columns.borrow_mut();
        for col in fits {
            let Some(column) = columns.get_mut(col) else { continue };
            let title = text.measure(&column.title, font).w + ARROW_ROOM + self.rank_room(text);
            let cells = data
                .iter()
                .filter_map(|r| r.get(col))
                .map(|s| text.measure(&self.format_text(col, s), font).w)
                .fold(title, f32::max);
            column.width = Some((cells + 2.0 * PAD_X).max(MIN_COLUMN));
        }
    }

    /// Room for a sort priority digit beside the arrow.
    fn rank_room(&self, text: &Text) -> f32 {
        if self.0.colx.sort.borrow().len() > 1 {
            text.measure("9", theme::current().font_size * RANK_SCALE).w + 2.0
        } else {
            0.0
        }
    }

    // ---- Internals: input ----------------------------------------------

    /// A press in the header: resize from an edge (double press: fit),
    /// or drag the column to a new place (a press without a drag sorts).
    pub(super) fn header_drag(&self, at: Point) -> Option<DragFn> {
        if let Some(col) = self.edge_at(at) {
            let now = crate::ui::animation::now();
            let last = self.0.colx.last_edge_press.get();
            if last.is_some_and(|(t, c)| c == col && now.duration_since(t) < DOUBLE_CLICK) {
                self.0.colx.last_edge_press.set(None);
                self.fit_column(col);
                return Some(Box::new(|_| {}));
            }
            self.0.colx.last_edge_press.set(Some((now, col)));
            let start = self.base_width(col);
            let this = self.clone();
            return Some(Box::new(move |p: Point| {
                this.set_column_width(col, start + p.x - at.x);
            }));
        }
        if !self.0.colx.movable.get() {
            return None;
        }
        let col = self.header_column_at(at)?;
        let mut press = HeaderPress {
            table: self.clone(),
            col,
            at,
            last: at,
            moved: false,
        };
        Some(Box::new(move |p: Point| {
            press.last = p;
            if !press.moved && (p.x - press.at.x).abs() < DRAG_THRESHOLD {
                return;
            }
            press.moved = true;
            press.table.drag_column_to(press.col, p.x);
        }))
    }

    /// Column `col` is dragged with the pointer at `x`: past the middle of
    /// a neighbour, it swaps places with it.
    fn drag_column_to(&self, col: usize, x: f32) {
        self.0.colx.dragging.set(Some(col));
        let y = self.0.header.get().y + 1.0;
        let Some(target) = self.header_column_at(Point::new(x, y)).filter(|&t| t != col) else {
            return;
        };
        let spans = self.spans();
        let (Some(from), Some(to)) = (
            spans.iter().position(|s| s.col == col),
            spans.iter().position(|s| s.col == target),
        ) else {
            return;
        };
        let mid = spans[to].x + spans[to].w / 2.0;
        if (to > from && x < mid) || (to < from && x > mid) {
            return;
        }
        let mut order = self.0.colx.order.borrow_mut();
        let (Some(a), Some(b)) = (
            order.iter().position(|&c| c == col),
            order.iter().position(|&c| c == target),
        ) else {
            return;
        };
        order.remove(a);
        order.insert(b, col);
    }

    /// Open the show/hide menu on a right-click in the header.
    pub(super) fn install_header_menu(&self) {
        let weak = Rc::downgrade(&self.0);
        self.0.base.set_context(Some(Rc::new(move |window: &Window, at: Point| {
            let Some(inner) = weak.upgrade() else { return };
            Table(inner).open_header_menu(window, at);
        })));
    }

    /// Open the header menu if `at` is in the header (and the menu is on).
    /// Returns whether it did.
    pub(super) fn open_header_menu(&self, window: &Window, at: Point) -> bool {
        if !self.0.colx.menu.get() || !self.header_area().contains(at) {
            return false;
        }
        self.header_menu(self.header_column_at(at)).open_at(window, at);
        true
    }

    /// The header menu: actions for column `col` (if the pointer is on a
    /// title), then the column chooser.
    pub(super) fn header_menu(&self, col: Option<usize>) -> Menu {
        let Some(col) = col else {
            return self.columns_menu();
        };
        let menu = Menu::new();
        let weak = Rc::downgrade(&self.0);
        // An item running `f` on the table.
        let item = |text: &str, f: Box<dyn Fn(&Table)>| {
            let weak = weak.clone();
            MenuItem::new(text).on_click(move || {
                if let Some(inner) = weak.upgrade() {
                    f(&Table(inner));
                }
            })
        };
        let source = self.0.data_state.is_source();
        if self.0.sortable.get() && !source {
            let sorted = self.sort_keys().iter().find(|k| k.0 == col).map(|k| k.1);
            let mut up = item("Sort ascending", Box::new(move |t| t.sort_by(col, SortOrder::Ascending)));
            let mut down = item("Sort descending", Box::new(move |t| t.sort_by(col, SortOrder::Descending)));
            match sorted {
                Some(SortOrder::Ascending) => up = up.icon(Icon::Check),
                Some(SortOrder::Descending) => down = down.icon(Icon::Check),
                None => {}
            }
            menu.add_item(up);
            menu.add_item(down);
            menu.add_item(item("Clear sort", Box::new(|t| t.clear_sort())).enabled(!self.sort_keys().is_empty()));
            menu.add_separator();
        }
        if !source {
            menu.add_item(MenuItem::new("Filter").submenu(self.filter_menu(col)));
            let filtered = self.0.data_state.has_value_filter(col);
            menu.add_item(item("Clear filter", Box::new(move |t| t.set_value_filter(col, None))).enabled(filtered));
            let grouped = self.grouped_by() == Some(col);
            menu.add_item(if grouped {
                item("Stop grouping", Box::new(|t| t.set_group_by(None)))
            } else {
                item("Group by this column", Box::new(move |t| t.set_group_by(Some(col))))
            });
            menu.add_separator();
        }
        menu.add_item(item("Fit column", Box::new(move |t| t.fit_column(col))));
        menu.add_item(item("Fit all columns", Box::new(|t| (0..t.column_count()).for_each(|c| t.fit_column(c)))));
        let place = self.shown_order().iter().position(|&c| c == col).unwrap_or(0);
        menu.add_item(item("Freeze up to here", Box::new(move |t| t.set_frozen_columns(place + 1))));
        menu.add_item(item("Unfreeze", Box::new(|t| t.set_frozen_columns(0))).enabled(self.frozen_column_count() > 0));
        let shown = self.shown_order().len();
        menu.add_item(item("Hide column", Box::new(move |t| t.set_column_visible(col, false))).enabled(shown > 1));
        menu.add_separator();
        menu.add_item(MenuItem::new("Columns").submenu(self.columns_menu()));
        menu
    }

    /// Column `col`'s values, each checked if its rows show; picking one
    /// shows or hides its rows.
    fn filter_menu(&self, col: usize) -> Menu {
        let menu = Menu::new();
        let values = self.column_values(col);
        let filter = self.value_filters().into_iter().find(|f| f.0 == col).map(|f| f.1);
        for value in values.into_iter().take(FILTER_VALUES) {
            let shown = filter.as_ref().is_none_or(|f| f.matches(&value));
            let label = if value.trim().is_empty() { "(blank)".to_string() } else { self.format_text(col, &value) };
            let weak = Rc::downgrade(&self.0);
            let mut item = MenuItem::new(label).on_click(move || {
                if let Some(inner) = weak.upgrade() {
                    Table(inner).toggle_filter_value(col, &value);
                }
            });
            if shown {
                item = item.icon(Icon::Check);
            }
            menu.add_item(item);
        }
        menu
    }

    /// A menu with every column, checked if shown; picking one toggles it.
    /// The last shown column cannot be hidden. "Show all columns" at the end.
    pub(super) fn columns_menu(&self) -> Menu {
        let menu = Menu::new();
        let shown = self.shown_order().len();
        let columns = self.0.columns.borrow();
        for col in self.column_order() {
            let visible = self.column_visible(col);
            let weak = Rc::downgrade(&self.0);
            let mut item = MenuItem::new(columns[col].title.clone())
                .enabled(!(visible && shown <= 1))
                .on_click(move || {
                    if let Some(inner) = weak.upgrade() {
                        Table(inner).set_column_visible(col, !visible);
                    }
                });
            if visible {
                item = item.icon(Icon::Check);
            }
            menu.add_item(item);
        }
        drop(columns);
        let weak = Rc::downgrade(&self.0);
        let hidden = self.column_count() > shown;
        menu.add_separator();
        menu.add_item(MenuItem::new("Show all columns").enabled(hidden).on_click(move || {
            if let Some(inner) = weak.upgrade() {
                let t = Table(inner);
                (0..t.column_count()).for_each(|c| t.set_column_visible(c, true));
            }
        }));
        menu
    }

    // ---- Internals: painting -------------------------------------------

    /// Draw the header rows (groups and titles) over the rows.
    pub(super) fn paint_header(&self, canvas: &mut Canvas, input: &Input, shown: &[Span]) {
        let t = theme::current();
        let header = self.0.header.get();
        let area = self.header_area();
        // Rounded at the top like the frame.
        canvas.fill_rounded_rect(area, t.radius - BORDER, t.border);
        canvas.fill_rect(rect(area.x, area.y + area.h / 2.0, area.w, area.h / 2.0), t.border);
        let line_h = canvas.text().line_height(t.font_size);
        if self.header_rows() > 1 {
            let row = rect(header.x, area.y, header.w, header.h);
            canvas.with_clip(row, |canvas| self.paint_groups(canvas, row, line_h));
        }
        let columns = self.0.columns.borrow();
        let keys = self.sort_keys();
        let rank_size = t.font_size * RANK_SCALE;
        let rank_room = self.rank_room(canvas.text());
        canvas.with_clip(header, |canvas| {
            let hover = input.mouse.and_then(|p| self.header_column_at(p));
            let resizing = input.mouse.and_then(|p| self.edge_at(p));
            let dragging = self.0.colx.dragging.get();
            for s in shown {
                let cell = rect(s.x, header.y, s.w, header.h);
                canvas.with_clip(s.clip(header.y, header.h), |canvas| {
                    let lit = hover == Some(s.col) && resizing.is_none() && self.0.sortable.get();
                    if dragging == Some(s.col) || (dragging.is_none() && lit) {
                        canvas.fill_rect(cell, t.hover);
                    }
                    // The divider at the right edge.
                    let divider = if resizing == Some(s.col) { t.accent } else { t.surface };
                    canvas.fill_rect(rect(cell.x + cell.w - 1.0, cell.y + 4.0, 1.0, cell.h - 8.0), divider);
                    let rank = keys.iter().position(|k| k.0 == s.col);
                    let mut room = if rank.is_some() { ARROW_ROOM + rank_room } else { 0.0 };
                    if self.0.data_state.has_value_filter(s.col) {
                        let x = cell.x + cell.w - PAD_X - room - FUNNEL;
                        funnel(canvas, Point::new(x, cell.y + (cell.h - FUNNEL) / 2.0), t.accent);
                        room += FUNNEL_ROOM;
                    }
                    let title = rect(cell.x + PAD_X, cell.y, cell.w - 2.0 * PAD_X - room, cell.h);
                    let name = &columns[s.col].title;
                    canvas.with_clip(title, |canvas| {
                        let x = s.text_x(title, canvas.text().measure(name, t.font_size).w);
                        let at = Point::new(x, cell.y + (cell.h - line_h) / 2.0);
                        canvas.draw_text(name, at, t.font_size, t.text);
                    });
                    let Some(rank) = rank else { return };
                    let cx = cell.x + cell.w - PAD_X - ARROW / 2.0;
                    let cy = cell.y + cell.h / 2.0;
                    let (h, w) = (ARROW * 0.3, ARROW / 2.0);
                    let (tip, base) = match keys[rank].1 {
                        SortOrder::Ascending => (cy - h, cy + h),
                        SortOrder::Descending => (cy + h, cy - h),
                    };
                    canvas.fill_triangle(
                        Point::new(cx, tip),
                        Point::new(cx - w, base),
                        Point::new(cx + w, base),
                        t.text_dim,
                    );
                    if keys.len() > 1 {
                        let digit = (rank + 1).to_string();
                        let dh = canvas.text().line_height(rank_size);
                        let at = Point::new(cx - w - rank_room, cy - dh / 2.0);
                        canvas.draw_text(&digit, at, rank_size, t.text_dim);
                    }
                });
            }
        });
    }

    /// The group labels, each over its run of neighbouring columns.
    fn paint_groups(&self, canvas: &mut Canvas, row: Rect, line_h: f32) {
        let t = theme::current();
        let groups = self.0.colx.groups.borrow();
        let group_of = |col: usize| groups.iter().position(|(_, r)| r.contains(&col));
        let spans = self.spans();
        let mut i = 0;
        while i < spans.len() {
            let g = group_of(spans[i].col);
            let mut j = i + 1;
            while j < spans.len() && group_of(spans[j].col) == g && spans[j].frozen == spans[i].frozen {
                j += 1;
            }
            if let Some(g) = g {
                let (first, last) = (spans[i], spans[j - 1]);
                let cell = rect(first.x, row.y, last.x + last.w - first.x, row.h);
                let clip = rect(first.left, row.y, cell.x + cell.w - first.left, row.h);
                canvas.with_clip(clip, |canvas| {
                    canvas.fill_rect(rect(cell.x + cell.w - 1.0, cell.y + 4.0, 1.0, cell.h - 8.0), t.surface);
                    canvas.fill_rect(rect(cell.x + 4.0, cell.y + cell.h - 1.0, cell.w - 8.0, 1.0), t.surface);
                    let label = &groups[g].0;
                    let room = rect(cell.x + PAD_X, cell.y, cell.w - 2.0 * PAD_X, cell.h);
                    canvas.with_clip(room, |canvas| {
                        let w = canvas.text().measure(label, t.font_size).w;
                        let x = room.x + Align::Center.offset(room.w, w);
                        let at = Point::new(x, cell.y + (cell.h - line_h) / 2.0);
                        canvas.draw_text(label, at, t.font_size, t.text_dim);
                    });
                });
            }
            i = j;
        }
    }
}

/// A small funnel (a filtered column's mark) with its top left at `at`.
fn funnel(canvas: &mut Canvas, at: Point, color: crate::base::color::Color) {
    let (w, h) = (FUNNEL, FUNNEL);
    canvas.fill_triangle(
        Point::new(at.x, at.y),
        Point::new(at.x + w, at.y),
        Point::new(at.x + w / 2.0, at.y + h * 0.6),
        color,
    );
    canvas.fill_rect(rect(at.x + w / 2.0 - 1.0, at.y + h * 0.45, 2.0, h * 0.55), color);
}

#[cfg(test)]
mod tests {
    use super::{Span, TableLayout};
    use crate::prelude::*;

    fn table() -> Table {
        Table::new(["Name", "Size", "Kind"]).rows([
            ["beta", "10", "b"],
            ["Alpha", "9", "a"],
            ["gamma", "10", "a"],
        ])
    }

    fn lay_out(t: &Table, text: &Text, w: f32) {
        t.layout(text, Point::ZERO, Constraints::loose(Size::new(w, 300.0)));
    }

    fn with_shift(f: impl FnOnce()) {
        modifiers::set(Modifiers {
            shift: true,
            ..Modifiers::default()
        });
        f();
        modifiers::set(Modifiers::default());
    }

    #[test]
    fn hidden_columns_take_no_room() {
        let Ok(text) = Text::load_default() else { return };
        let t = table().column_width(0, 100.0).column_width(1, 80.0).column_width(2, 60.0);
        t.set_column_visible(0, false);
        assert!(!t.column_visible(0));
        assert!(t.column_visible(1));
        assert!(!t.column_visible(9));
        lay_out(&t, &text, 400.0);
        assert_eq!(t.content_width(), 140.0);
        // The first shown column is now "Size".
        assert_eq!(t.header_column_at(Point::new(50.0, 5.0)), Some(1));
        // The chooser lists every column, hidden ones too, then "Show all".
        assert_eq!(t.columns_menu().count(), 5);
        assert!(t.header_menu(Some(1)).count() > 10);
        t.set_column_visible(0, true);
        assert!(t.column_visible(0));
    }

    #[test]
    fn dragging_a_header_moves_the_column() {
        let Ok(text) = Text::load_default() else { return };
        let t = table().column_width(0, 100.0).column_width(1, 80.0).column_width(2, 60.0);
        lay_out(&t, &text, 400.0);
        assert_eq!(t.column_order(), vec![0, 1, 2]);
        let mut drag = t.drag_start(Point::new(20.0, 5.0)).expect("header drag");
        drag(Point::new(120.0, 5.0)); // not yet past the middle of "Size"
        assert_eq!(t.column_order(), vec![0, 1, 2]);
        drag(Point::new(150.0, 5.0));
        assert_eq!(t.column_order(), vec![1, 0, 2]);
        drop(drag);
        assert_eq!(t.sort_order(), None, "a drag is not a click");
        // Data columns keep their indices.
        assert_eq!(t.cell(0, 1).as_deref(), Some("10"));

        // A press without a drag sorts by the column under it ("Size").
        drop(t.drag_start(Point::new(20.0, 5.0)).expect("header press"));
        assert_eq!(t.sort_order(), Some((1, SortOrder::Ascending)));

        t.set_column_order([2, 2, 7]);
        assert_eq!(t.column_order(), vec![2, 1, 0]);
        let t = table().columns_movable(false);
        lay_out(&t, &text, 400.0);
        assert!(t.drag_start(Point::new(20.0, 5.0)).is_none());
    }

    #[test]
    fn frozen_columns_stay_put() {
        let Ok(text) = Text::load_default() else { return };
        let t = table()
            .column_width(0, 100.0)
            .column_width(1, 100.0)
            .column_width(2, 100.0)
            .frozen_columns(1);
        assert_eq!(t.frozen_column_count(), 1);
        lay_out(&t, &text, 200.0);
        with_shift(|| assert!(t.scroll(Point::new(50.0, 50.0), -50.0)));
        let spans = t.spans();
        let x0 = spans[0].x;
        assert_eq!(spans[1].x, x0 + 50.0);
        assert_eq!(spans[1].left, x0 + 100.0, "slides under the frozen column");
        assert!(spans[0].frozen && !spans[1].frozen);
        // The frozen column covers what scrolled under it.
        assert_eq!(t.header_column_at(Point::new(x0 + 60.0, 5.0)), Some(0));
        assert_eq!(t.header_column_at(Point::new(x0 + 120.0, 5.0)), Some(1));
    }

    #[test]
    fn double_click_on_an_edge_fits_the_column() {
        let Ok(text) = Text::load_default() else { return };
        let t = table().column_width(0, 30.0).column_width(1, 80.0);
        t.add_row(["a much longer name than the rest", "1", "c"]);
        lay_out(&t, &text, 600.0);
        let edge = Point::new(1.0 + 30.0, 5.0);
        drop(t.drag_start(edge));
        drop(t.drag_start(edge));
        lay_out(&t, &text, 600.0);
        let font = theme::current().font_size;
        let want = text.measure("a much longer name than the rest", font).w + 16.0;
        assert!((t.column_widths()[0] - want).abs() < 0.5);
    }

    #[test]
    fn min_max_and_stretch_widths() {
        let Ok(text) = Text::load_default() else { return };
        let t = table()
            .column_width(0, 100.0)
            .column_width(1, 80.0)
            .column_width(2, 60.0)
            .column_min_width(0, 150.0)
            .column_max_width(2, 40.0);
        assert_eq!(t.column_widths(), vec![150.0, 80.0, 40.0]);

        let t = table()
            .column_width(0, 100.0)
            .column_width(1, 80.0)
            .column_width(2, 60.0)
            .column_stretch(1, 1.0)
            .column_stretch(2, 3.0)
            .column_max_width(2, 100.0);
        lay_out(&t, &text, 402.0); // 400 inside the border; no scrollbars
        // 160 free: 40 for "Size", 120 for "Kind" but it stops at 100
        // (+40); the rest goes to "Size".
        assert_eq!(t.column_widths(), vec![100.0, 200.0, 100.0]);
        // No room left over: no stretch.
        lay_out(&t, &text, 202.0);
        assert_eq!(t.column_widths(), vec![100.0, 80.0, 60.0]);
    }

    #[test]
    fn alignment_places_text() {
        let t = table().column_align(1, Align::End);
        assert_eq!(t.column_alignment(1), Align::End);
        assert_eq!(t.column_alignment(0), Align::Start);
        t.set_column_align(0, Align::Center);
        let span = Span {
            col: 0,
            x: 0.0,
            w: 100.0,
            frozen: false,
            align: t.column_alignment(0),
            left: 0.0,
        };
        let room = Rect::new(Point::new(10.0, 0.0), Size::new(80.0, 20.0));
        assert_eq!(span.text_x(room, 20.0), 40.0);
    }

    #[test]
    fn header_groups_add_a_header_row() {
        let Ok(text) = Text::load_default() else { return };
        let t = table().column_width(0, 100.0).header_group("File", 0..2);
        assert_eq!(t.header_groups(), vec![("File".to_string(), 0..2)]);
        lay_out(&t, &text, 400.0);
        let row_h = t.0.rows.row_h();
        assert_eq!(t.0.header.get().y, 1.0 + row_h);
        assert_eq!(t.0.rows.view().y, 1.0 + 2.0 * row_h);
        // The group row holds no column titles.
        assert_eq!(t.header_column_at(Point::new(50.0, 5.0)), None);
        let mut out = Vec::new();
        let p = Point::new(50.0, 5.0 + row_h);
        t.click(p, p, &mut out);
        out.into_iter().for_each(|a| a());
        assert_eq!(t.sort_order(), Some((0, SortOrder::Ascending)));
        t.clear_header_groups();
        assert_eq!(t.header_rows(), 1);
    }

    #[test]
    fn shift_click_adds_sort_keys() {
        let t = table();
        t.sort_by(1, SortOrder::Descending); // 10, 10, 9: ties keep data order
        assert_eq!(t.display_order(), vec![0, 2, 1]);
        with_shift(|| t.press_header(2));
        assert_eq!(t.sort_keys(), vec![(1, SortOrder::Descending), (2, SortOrder::Ascending)]);
        assert_eq!(t.display_order(), vec![2, 0, 1]);
        with_shift(|| t.press_header(2)); // reverses it in place
        assert_eq!(t.sort_keys()[1], (2, SortOrder::Descending));
        assert_eq!(t.sort_order(), Some((1, SortOrder::Descending)));
        t.press_header(0); // a plain click starts over
        assert_eq!(t.sort_keys(), vec![(0, SortOrder::Ascending)]);
        t.set_sort_keys([(2, SortOrder::Ascending), (2, SortOrder::Descending), (9, SortOrder::Ascending)]);
        assert_eq!(t.sort_keys(), vec![(2, SortOrder::Ascending)]);
        t.clear_sort();
        assert!(t.sort_keys().is_empty());
    }

    #[test]
    fn custom_sort_function() {
        // Longest name first when ascending; ties keep data order.
        let t = table().column_sort_fn(0, |a: &str, b: &str| b.len().cmp(&a.len()));
        t.sort_by(0, SortOrder::Ascending);
        assert_eq!(t.display_order(), vec![1, 2, 0]);
    }

    #[test]
    fn layout_state_round_trips() {
        let t = table().column_width(1, 90.5);
        t.set_column_order([2, 0, 1]);
        t.set_column_visible(0, false);
        t.set_sort_keys([(1, SortOrder::Descending), (0, SortOrder::Ascending)]);
        let state = t.layout_state();
        let text = state.to_string();
        assert_eq!(text, "widths=auto,90.5,auto\norder=2,0,1\nvisible=0,1,1\nsort=1d,0a\n");
        assert_eq!(TableLayout::parse(&text), Ok(state.clone()));
        assert!(TableLayout::parse("widths=wide").is_err());
        assert!(TableLayout::parse("nonsense").is_err());

        let u = table();
        u.set_layout_state(&state);
        assert_eq!(u.layout_state(), state);
        assert_eq!(u.display_order(), t.display_order());
    }
}
