//! The data side of `Table`: typed columns, filtering and search, grouping,
//! tree rows, detail rows, paging and virtual data sources.
//!
//! All of it is expressed through the table's display order. Data rows are
//! sorted, then filtered, then arranged as a tree or in groups, then paged;
//! the result is a list of display lines (data rows, group headers and the
//! lines of open detail text), one per display position. Selection stays
//! keyed by data row: only data-row lines count as selected rows.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect};
use crate::render::canvas::Canvas;
use crate::render::clusters;
use crate::render::line::Beside;
use crate::ui::icons::{self, Icon};
use crate::ui::modifiers;
use crate::ui::theme;
use crate::ui::widget::{Align, Key, TextInput};
use crate::ui::widgets::rows::{self, rect, Rows, PAD_X};
use crate::ui::widgets::table::{compare, SortOrder, Table};
use crate::ui::widgets::table_columns::Span;
use crate::ui::widgets::table_format::Condition;

/// How far each tree level is indented; also the room for a chevron.
const INDENT: f32 = 16.0;
const CHEVRON: f32 = 8.0;
/// Fewest and most row heights an open detail area takes.
const DETAIL_MIN: usize = 2;
const DETAIL_MAX: usize = 8;

type FilterFn = Box<dyn Fn(&[String]) -> bool>;
type SummaryFn = Box<dyn Fn(&str, &[usize]) -> String>;
type DetailsFn = Box<dyn Fn(usize) -> Option<String>>;
type PageFn = Box<dyn FnMut(&Table, usize)>;

/// What kind of values a `Table` column holds. Decides how it sorts and
/// which alignment suits it (see `default_align`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColumnType {
    /// Text, compared case-insensitively; cells that are all numbers
    /// still compare as numbers.
    #[default]
    Text,
    /// Numbers (`,` and `_` separators allowed). Cells that are not
    /// numbers sort after those that are.
    Number,
    /// Dates written `YYYY-MM-DD` (anything after a space or `T`, such as a
    /// time, breaks ties). Cells that are not dates sort after those that are.
    Date,
    /// Yes/no values: `true`, `yes`, `y`, `on`, `1`, `x`, `✓` and `✔` (any
    /// case) are true, anything else false. False sorts before true.
    Bool,
}

impl ColumnType {
    /// The alignment that usually suits this kind of value: numbers to the
    /// end, yes/no values centred, the rest at the start.
    pub fn default_align(self) -> Align {
        match self {
            ColumnType::Text | ColumnType::Date => Align::Start,
            ColumnType::Number => Align::End,
            ColumnType::Bool => Align::Center,
        }
    }

    /// Order two cells of this type, ascending.
    pub fn compare(self, a: &str, b: &str) -> Ordering {
        match self {
            ColumnType::Text => compare(a, b),
            ColumnType::Number => by_key(a, b, parse_number),
            ColumnType::Date => by_key(a, b, parse_date).then_with(|| a.trim().cmp(b.trim())),
            ColumnType::Bool => parse_bool(a).cmp(&parse_bool(b)),
        }
    }
}

/// Compare by a parsed key; cells without one go last, compared as text.
fn by_key<K: PartialOrd>(a: &str, b: &str, key: impl Fn(&str) -> Option<K>) -> Ordering {
    match (key(a), key(b)) {
        (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => compare(a, b),
    }
}

pub(super) fn parse_number(s: &str) -> Option<f64> {
    let s = s.trim().replace([',', '_'], "");
    s.parse::<f64>().ok().filter(|v| !v.is_nan())
}

pub(super) fn parse_date(s: &str) -> Option<(i32, u32, u32)> {
    let date = s.trim().split([' ', 'T']).next()?;
    let mut parts = date.split('-');
    let y = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    let d: u32 = parts.next()?.parse().ok()?;
    let valid = parts.next().is_none() && (1..=12).contains(&m) && (1..=31).contains(&d);
    valid.then_some((y, m, d))
}

fn parse_bool(s: &str) -> bool {
    matches!(s.trim().to_lowercase().as_str(), "true" | "yes" | "y" | "on" | "1" | "x" | "✓" | "✔")
}

/// Rows of a `Table` that are fetched on demand instead of stored: only
/// the rows in view (and a few at the top, to size the columns) are asked
/// for, so a source can have millions of rows.
///
/// ```ignore
/// struct Squares;
/// impl TableSource for Squares {
///     fn row_count(&self) -> usize { 1_000_000 }
///     fn cell(&self, row: usize, col: usize) -> String {
///         if col == 0 { row.to_string() } else { (row * row).to_string() }
///     }
/// }
/// let table = Table::with_source(["n", "n²"], Squares);
/// ```
pub trait TableSource {
    /// How many rows there are.
    fn row_count(&self) -> usize;
    /// The text of row `row`, column `col`.
    fn cell(&self, row: usize, col: usize) -> String;
}

/// What a display position shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Line {
    /// A data row, `depth` levels down a tree.
    Row { row: usize, depth: usize },
    /// The header of group `.0` (an index into `State::groups`).
    Group(usize),
    /// Part `slot` of `slots` of the detail text under `row`.
    Detail { row: usize, slot: usize, slots: usize },
}

/// Rows sharing a value in the grouped column.
struct Group {
    value: String,
    /// The group's data rows that pass the filter, in display order.
    rows: Vec<usize>,
}

/// What a display position showed before a rebuild, to find it again.
enum Shown {
    Row(usize),
    Group(String),
}

/// Where a row's chevrons go, from the left of its first column (plus
/// half the padding), and how much room they take before the text.
struct Lead {
    details: Option<f32>,
    tree: Option<f32>,
    width: f32,
}

/// The parts of a `Table` the data features work with.
pub(super) struct Parts<'a> {
    /// Display position -> data row (for group headers: their first row;
    /// for detail lines: the row they belong to).
    pub order: &'a RefCell<Vec<usize>>,
    pub rows: &'a Rows,
    pub state: &'a State,
}

/// Everything `Table` keeps for its data features.
#[derive(Default)]
pub(super) struct State {
    source: RefCell<Option<Box<dyn TableSource>>>,
    types: RefCell<Vec<ColumnType>>,
    filter: RefCell<Option<FilterFn>>,
    search: RefCell<String>,
    filter_row: Cell<bool>,
    /// The filter row's text, by column.
    filters: RefCell<Vec<String>>,
    /// The filter row field being typed in.
    filter_focus: Cell<Option<usize>>,
    /// Value filters (header menu), by column.
    conditions: RefCell<HashMap<usize, Condition>>,
    filter_rect: Cell<Rect>,
    group_col: Cell<Option<usize>>,
    /// Group values whose rows are hidden.
    collapsed: RefCell<HashSet<String>>,
    group_summary: RefCell<Option<SummaryFn>>,
    groups: RefCell<Vec<Group>>,
    /// Each data row's parent, for a tree.
    parents: RefCell<Vec<Option<usize>>>,
    has_tree: Cell<bool>,
    /// Tree rows whose children show.
    expanded: RefCell<HashSet<usize>>,
    /// Whether each data row has children that pass the filter.
    has_children: RefCell<Vec<bool>>,
    details: RefCell<Option<DetailsFn>>,
    details_open: RefCell<HashSet<usize>>,
    page_size: Cell<Option<usize>>,
    page: Cell<usize>,
    page_count: Cell<usize>,
    /// The page `on_page_change` last heard about.
    page_told: Cell<usize>,
    on_page_change: RefCell<Option<PageFn>>,
    /// One per display position; empty when every line is a plain row
    /// (then `order` alone says which).
    lines: RefCell<Vec<Line>>,
    /// Data rows that pass the filter, on every page.
    matched: Cell<usize>,
}

impl State {
    pub fn row_count(&self, data: &[Vec<String>]) -> usize {
        match &*self.source.borrow() {
            Some(source) => source.row_count(),
            None => data.len(),
        }
    }

    /// The text of a cell, from the rows or the source.
    pub fn cell<'a>(&self, data: &'a [Vec<String>], row: usize, col: usize) -> Option<Cow<'a, str>> {
        match &*self.source.borrow() {
            Some(source) => (row < source.row_count()).then(|| Cow::Owned(source.cell(row, col))),
            None => data.get(row)?.get(col).map(|s| Cow::Borrowed(s.as_str())),
        }
    }

    /// All of a row's cells, `columns` of them for a source.
    pub fn row(&self, data: &[Vec<String>], row: usize, columns: usize) -> Option<Vec<String>> {
        match &*self.source.borrow() {
            Some(source) => (row < source.row_count()).then(|| (0..columns).map(|c| source.cell(row, c)).collect()),
            None => data.get(row).cloned(),
        }
    }

    /// What display position `pos` shows.
    pub fn line(&self, pos: usize, order: &[usize]) -> Line {
        let lines = self.lines.borrow();
        match lines.get(pos) {
            Some(&line) if !lines.is_empty() => line,
            _ => Line::Row { row: order.get(pos).copied().unwrap_or(usize::MAX), depth: 0 },
        }
    }

    /// The data row at display position `pos`, if it shows one (not a
    /// group header or detail text).
    /// Every line is a plain data row (no groups, tree or details).
    pub fn is_plain(&self) -> bool {
        self.lines.borrow().is_empty()
    }

    pub fn row_of(&self, pos: usize, order: &[usize]) -> Option<usize> {
        match self.line(pos, order) {
            Line::Row { row, .. } if pos < order.len() => Some(row),
            _ => None,
        }
    }

    /// The data rows shown, top to bottom.
    pub fn display_rows(&self, order: &[usize]) -> Vec<usize> {
        if self.lines.borrow().is_empty() {
            return order.to_vec();
        }
        (0..order.len()).filter_map(|pos| self.row_of(pos, order)).collect()
    }

    /// Data row -> display position, for the `n` data rows.
    pub fn positions(&self, order: &[usize], n: usize) -> Vec<Option<usize>> {
        let mut inv = vec![None; n];
        let lines = self.lines.borrow();
        for (pos, &row) in order.iter().enumerate() {
            let is_row = lines.is_empty() || matches!(lines.get(pos), Some(Line::Row { .. }));
            if is_row && row < n {
                inv[row] = Some(pos);
            }
        }
        inv
    }

    pub(super) fn column_type(&self, col: usize) -> ColumnType {
        self.types.borrow().get(col).copied().unwrap_or_default()
    }

    pub(super) fn is_source(&self) -> bool {
        self.source.borrow().is_some()
    }

    /// Whether rows show as a tree: parents were set, and the table is not
    /// grouped or backed by a source.
    fn tree_on(&self) -> bool {
        self.has_tree.get() && self.group_col.get().is_none() && !self.is_source()
    }

    fn has_children(&self, row: usize) -> bool {
        self.has_children.borrow().get(row).copied().unwrap_or(false)
    }

    fn parent(&self, row: usize) -> Option<usize> {
        self.parents.borrow().get(row).copied().flatten()
    }

    fn detail_text(&self, row: usize) -> Option<String> {
        self.details.borrow().as_ref().and_then(|f| f(row))
    }

    /// Rebuild the display lines (and `order`) from the data, keeping the
    /// same data rows and group headers selected where they still show.
    pub fn rebuild(
        &self,
        data: &[Vec<String>],
        arrange: &dyn Fn(&mut Vec<usize>),
        sort: Option<(usize, SortOrder)>,
        order: &RefCell<Vec<usize>>,
        rows: &Rows,
    ) {
        let old_order = std::mem::take(&mut *order.borrow_mut());
        let old_lines = std::mem::take(&mut *self.lines.borrow_mut());
        let old_groups = std::mem::take(&mut *self.groups.borrow_mut());
        let n = self.row_count(data);

        // Sort, filter, then arrange as a tree or in groups.
        let mut list: Vec<usize>;
        let mut depths: Vec<usize> = Vec::new();
        let mut group_of: Vec<usize> = Vec::new();
        let mut groups: Vec<Group> = Vec::new();
        self.has_children.borrow_mut().clear();
        if self.is_source() {
            list = (0..n).collect();
            self.matched.set(n);
        } else {
            // Sort keys (and pinned rows first): see `Table::apply_sort`.
            let mut sorted: Vec<usize> = (0..n).collect();
            arrange(&mut sorted);
            let matches = self.matcher();
            if self.tree_on() {
                (list, depths) = self.tree(data, &sorted, &matches);
            } else {
                list = sorted.into_iter().filter(|&r| matches(&data[r])).collect();
                self.matched.set(list.len());
            }
            if let Some(col) = self.group_col.get() {
                (list, group_of, groups) = self.group(data, col, sort, &list);
            }
        }

        // Then page.
        let total = list.len();
        let size = self.page_size.get();
        let count = size.map_or(1, |s| total.div_ceil(s).max(1));
        self.page_count.set(count);
        self.page.set(self.page.get().min(count - 1));
        let range = size.map_or(0..total, |s| {
            let start = self.page.get() * s;
            start..(start + s).min(total)
        });

        // Then lay out the lines.
        let details = self.details.borrow().is_some() && !self.details_open.borrow().is_empty();
        let (new_order, lines) = if depths.is_empty() && groups.is_empty() && !details {
            let shown = if range == (0..total) { list } else { list[range].to_vec() };
            (shown, Vec::new())
        } else {
            let collapsed = self.collapsed.borrow();
            let open = self.details_open.borrow();
            let mut order = Vec::new();
            let mut lines = Vec::new();
            for i in range.clone() {
                if !groups.is_empty() {
                    let g = group_of[i];
                    if i == range.start || group_of[i - 1] != g {
                        lines.push(Line::Group(g));
                        order.push(groups[g].rows[0]);
                    }
                    if collapsed.contains(&groups[g].value) {
                        continue;
                    }
                }
                let row = list[i];
                lines.push(Line::Row { row, depth: depths.get(i).copied().unwrap_or(0) });
                order.push(row);
                if details && open.contains(&row) {
                    if let Some(text) = self.detail_text(row) {
                        let slots = text.lines().count().clamp(DETAIL_MIN, DETAIL_MAX);
                        for slot in 0..slots {
                            lines.push(Line::Detail { row, slot, slots });
                            order.push(row);
                        }
                    }
                }
            }
            (order, lines)
        };
        let len = new_order.len();
        *order.borrow_mut() = new_order;
        *self.lines.borrow_mut() = lines;
        *self.groups.borrow_mut() = groups;

        // Keep the selection on the same rows and group headers.
        let sel = rows.sel();
        if sel.cursor().is_some() || !sel.indices().is_empty() {
            let new_pos = self.positions(&order.borrow(), n);
            let group_pos: HashMap<String, usize> = {
                let lines = self.lines.borrow();
                let groups = self.groups.borrow();
                lines
                    .iter()
                    .enumerate()
                    .filter_map(|(pos, l)| match l {
                        Line::Group(g) => Some((groups[*g].value.clone(), pos)),
                        _ => None,
                    })
                    .collect()
            };
            let shown = |pos: usize| -> Option<Shown> {
                if old_lines.is_empty() {
                    return old_order.get(pos).map(|&r| Shown::Row(r));
                }
                match old_lines.get(pos)? {
                    Line::Row { row, .. } => Some(Shown::Row(*row)),
                    Line::Group(g) => Some(Shown::Group(old_groups.get(*g)?.value.clone())),
                    Line::Detail { .. } => None,
                }
            };
            sel.remap(|pos| match shown(pos)? {
                Shown::Row(r) => new_pos.get(r).copied().flatten(),
                Shown::Group(v) => group_pos.get(&v).copied(),
            });
        }
        rows.set_len(len);
    }

    /// Whether a row's cells pass the filter function, the search and the
    /// filter row.
    pub(super) fn matcher(&self) -> impl Fn(&[String]) -> bool + '_ {
        let search = self.search.borrow().to_lowercase();
        let fields: Vec<(usize, String)> = self
            .filters
            .borrow()
            .iter()
            .enumerate()
            .filter(|(_, f)| !f.is_empty())
            .map(|(c, f)| (c, f.to_lowercase()))
            .collect();
        let conditions: Vec<(usize, Condition)> =
            self.conditions.borrow().iter().map(|(&c, f)| (c, f.clone())).collect();
        let filter = self.filter.borrow();
        move |cells: &[String]| {
            filter.as_ref().is_none_or(|f| f(cells))
                && conditions.iter().all(|(c, f)| f.matches(cells.get(*c).map_or("", String::as_str)))
                && (search.is_empty() || cells.iter().any(|c| c.to_lowercase().contains(&search)))
                && fields.iter().all(|(c, f)| cells.get(*c).is_some_and(|v| v.to_lowercase().contains(f)))
        }
    }

    fn filtering(&self) -> bool {
        self.filter.borrow().is_some()
            || !self.search.borrow().is_empty()
            || self.filters.borrow().iter().any(|f| !f.is_empty())
            || !self.conditions.borrow().is_empty()
    }

    /// Whether column `col` has a value filter (the header shows a mark).
    pub(super) fn has_value_filter(&self, col: usize) -> bool {
        self.conditions.borrow().contains_key(&col)
    }

    /// The rows as a tree, children under their parents in sorted order:
    /// those that match, and their ancestors. Returns rows and depths.
    fn tree(
        &self,
        data: &[Vec<String>],
        sorted: &[usize],
        matches: &impl Fn(&[String]) -> bool,
    ) -> (Vec<usize>, Vec<usize>) {
        let n = data.len();
        let parent = |r: usize| self.parent(r).filter(|&p| p < n && p != r);
        let mut children = vec![Vec::new(); n];
        let mut roots = Vec::new();
        for &r in sorted {
            match parent(r) {
                Some(p) => children[p].push(r),
                None => roots.push(r),
            }
        }
        let keep = if self.filtering() {
            let mut keep = vec![false; n];
            for (r, row) in data.iter().enumerate() {
                if matches(row) {
                    let mut up = Some(r);
                    while let Some(a) = up.filter(|&a| !keep[a]) {
                        keep[a] = true;
                        up = parent(a);
                    }
                }
            }
            keep
        } else {
            vec![true; n]
        };
        self.matched.set(keep.iter().filter(|&&k| k).count());
        *self.has_children.borrow_mut() = children.iter().map(|c| c.iter().any(|&c| keep[c])).collect();
        let expanded = self.expanded.borrow();
        let (mut list, mut depths) = (Vec::new(), Vec::new());
        let mut stack: Vec<(usize, usize)> = roots.iter().rev().map(|&r| (r, 0)).collect();
        while let Some((r, depth)) = stack.pop() {
            if !keep[r] {
                continue;
            }
            list.push(r);
            depths.push(depth);
            if expanded.contains(&r) {
                stack.extend(children[r].iter().rev().map(|&c| (c, depth + 1)));
            }
        }
        (list, depths)
    }

    /// `list` in groups by column `col`'s value. Groups are ordered by
    /// value (reversed when sorted descending by `col`); rows keep their
    /// order within a group. Returns the rows, each one's group, and the
    /// groups.
    fn group(
        &self,
        data: &[Vec<String>],
        col: usize,
        sort: Option<(usize, SortOrder)>,
        list: &[usize],
    ) -> (Vec<usize>, Vec<usize>, Vec<Group>) {
        let mut index: HashMap<&str, usize> = HashMap::new();
        let mut groups: Vec<Group> = Vec::new();
        for &r in list {
            let value = data[r].get(col).map_or("", String::as_str);
            let g = *index.entry(value).or_insert_with(|| {
                groups.push(Group { value: value.to_string(), rows: Vec::new() });
                groups.len() - 1
            });
            groups[g].rows.push(r);
        }
        let ty = self.column_type(col);
        groups.sort_by(|a, b| ty.compare(&a.value, &b.value));
        if sort == Some((col, SortOrder::Descending)) {
            groups.reverse();
        }
        let mut rows = Vec::with_capacity(list.len());
        let mut group_of = Vec::with_capacity(list.len());
        for (g, group) in groups.iter().enumerate() {
            rows.extend_from_slice(&group.rows);
            group_of.extend(std::iter::repeat_n(g, group.rows.len()));
        }
        (rows, group_of, groups)
    }

    /// A group header's text: "Value (count)", then any summary.
    fn group_label(&self, g: usize) -> String {
        let groups = self.groups.borrow();
        let Some(group) = groups.get(g) else {
            return String::new();
        };
        let value = if group.value.is_empty() { "(blank)" } else { &group.value };
        let mut label = format!("{value} ({})", group.rows.len());
        if let Some(f) = &*self.group_summary.borrow() {
            let summary = f(&group.value, &group.rows);
            if !summary.is_empty() {
                label.push_str("   ");
                label.push_str(&summary);
            }
        }
        label
    }

    /// Group `g`'s data rows that pass the filter.
    pub(super) fn group_rows(&self, g: usize) -> Vec<usize> {
        self.groups.borrow().get(g).map(|g| g.rows.clone()).unwrap_or_default()
    }

    /// Where group `g`'s header label ends, in a view starting at `view.x`.
    pub(super) fn group_label_end(&self, canvas: &Canvas, g: usize, view: Rect) -> f32 {
        let w = canvas.text().measure(&self.group_label(g), theme::current().font_size).w;
        view.x + PAD_X / 2.0 + INDENT + 2.0 + w
    }

    fn lead(&self, row: usize, depth: usize) -> Lead {
        let mut lead = Lead { details: None, tree: None, width: 0.0 };
        if self.details.borrow().is_some() {
            lead.details = self.detail_text(row).map(|_| lead.width);
            lead.width += INDENT;
        }
        if self.tree_on() {
            lead.width += depth as f32 * INDENT;
            lead.tree = self.has_children(row).then_some(lead.width);
            lead.width += INDENT;
        }
        lead
    }

    // --- Layout and painting ---

    /// Height of the filter row (zero when hidden).
    pub fn filter_height(&self, row_h: f32) -> f32 {
        if self.filter_row.get() {
            row_h
        } else {
            0.0
        }
    }

    pub fn set_filter_rect(&self, r: Rect) {
        self.filter_rect.set(r);
    }

    /// Draw a data row's chevrons (details, tree) at the left of its first
    /// column, whose row rect is `r`. Returns the room they take.
    pub fn paint_lead(&self, canvas: &mut Canvas, row: usize, depth: usize, r: Rect, color: Color) -> f32 {
        let lead = self.lead(row, depth);
        let x = r.x + PAD_X / 2.0;
        if let Some(at) = lead.details {
            let open = self.details_open.borrow().contains(&row);
            chevron(canvas, x + at, r, open, color);
        }
        if let Some(at) = lead.tree {
            let open = self.expanded.borrow().contains(&row);
            chevron(canvas, x + at, r, open, color);
        }
        lead.width
    }

    /// Draw a group header or a line of detail text in row rect `r`.
    pub fn paint_line(&self, canvas: &mut Canvas, line: Line, r: Rect, view: Rect, color: Color) {
        let t = theme::current();
        let line_h = canvas.text().line_height(t.font_size);
        let y = r.y + (r.h - line_h) / 2.0;
        match line {
            Line::Row { .. } => {}
            Line::Group(g) => {
                let open =
                    self.groups.borrow().get(g).is_some_and(|group| !self.collapsed.borrow().contains(&group.value));
                let x = view.x + PAD_X / 2.0;
                chevron(canvas, x, r, open, color);
                let label = self.group_label(g);
                canvas.draw_text(&label, Point::new(x + INDENT + 2.0, y), t.font_size, color);
                canvas.fill_rect(rect(view.x, r.y + r.h - 1.0, view.w, 1.0), t.border);
            }
            Line::Detail { row, slot, slots } => {
                // Covers any hover or selection: detail text is not a row.
                let band = rect(view.x, r.y, view.w, r.h);
                canvas.fill_rect(band, t.background);
                canvas.fill_rect(rect(view.x + PAD_X, r.y, 2.0, r.h), t.accent);
                let Some(text) = self.detail_text(row) else { return };
                let mut lines = text.lines().skip(slot);
                let Some(mut shown) = lines.next().map(str::to_string) else { return };
                if slot + 1 == slots && lines.next().is_some() {
                    shown.push('…');
                }
                canvas.with_clip(band, |canvas| {
                    let at = Point::new(view.x + PAD_X + INDENT, y);
                    canvas.draw_text(&shown, at, t.font_size, t.text);
                });
            }
        }
    }

    /// Draw the filter row: one text field per column in `shown`.
    pub fn paint_filter_row(&self, canvas: &mut Canvas, shown: &[Span], focused: bool) {
        let band = self.filter_rect.get();
        if !self.filter_row.get() || band.h <= 0.0 {
            return;
        }
        let t = theme::current();
        let line_h = canvas.text().line_height(t.font_size);
        let filters = self.filters.borrow();
        let editing = self.filter_focus.get().filter(|_| focused);
        canvas.fill_rect(band, t.surface);
        canvas.fill_rect(rect(band.x, band.y + band.h - 1.0, band.w, 1.0), t.border);
        canvas.with_clip(band, |canvas| {
            for s in shown {
                let c = s.col;
                let field = rect(s.x + 2.0, band.y + 2.0, s.w - 4.0, band.h - 4.0);
                let edge = if editing == Some(c) { t.accent } else { t.border };
                let radius = t.radius.min(field.h / 2.0);
                canvas.fill_rounded_rect(field, radius, edge);
                canvas.fill_rounded_rect(field.inset(1.0), (radius - 1.0).max(0.0), t.background);
                let text = filters.get(c).map_or("", String::as_str);
                let inner = rect(field.x + PAD_X / 2.0, field.y, field.w - PAD_X, field.h);
                let y = field.y + (field.h - line_h) / 2.0;
                canvas.with_clip(inner, |canvas| {
                    if text.is_empty() && editing != Some(c) {
                        canvas.draw_text("Filter", Point::new(inner.x, y), t.font_size, t.text_dim);
                    } else {
                        canvas.draw_text(text, Point::new(inner.x, y), t.font_size, t.text);
                    }
                    if editing == Some(c) {
                        let stops = canvas.text().stops(text, None, t.font_size);
                        let x = inner.x + stops.x_of(text.len(), Beside::Previous);
                        canvas.fill_rect(rect(x, y, 1.0, line_h), t.text);
                    }
                });
            }
        });
    }

    /// The column whose filter field is under `at`.
    pub fn filter_column_at(&self, at: Point, shown: &[Span]) -> Option<usize> {
        if !self.filter_row.get() || !self.filter_rect.get().contains(at) {
            return None;
        }
        shown.iter().find(|s| at.x >= s.left && at.x < s.x + s.w).map(|s| s.col)
    }

    /// The filter row field being typed in, for on-screen keyboards.
    pub fn text_input(&self) -> Option<TextInput> {
        let col = self.filter_focus.get()?;
        let text = self.filters.borrow().get(col).cloned().unwrap_or_default();
        let end = text.len();
        Some(TextInput { text, selection: end..end, area: self.filter_rect.get(), ..TextInput::default() })
    }

    /// Focus left the table: stop typing in the filter row.
    pub fn blur(&self) {
        self.filter_focus.set(None);
    }
}

/// A chevron in the `INDENT`-wide slot at `x` of row rect `r`.
fn chevron(canvas: &mut Canvas, x: f32, r: Rect, open: bool, color: Color) {
    let t = theme::current();
    let icon = if open { Icon::ChevronDown } else { Icon::ChevronRight };
    let area = rect(x + (INDENT - CHEVRON) / 2.0, r.y + (r.h - CHEVRON) / 2.0, CHEVRON, CHEVRON);
    let tint = if color == t.text { t.text_dim } else { color };
    icons::draw(canvas, icon, area, tint);
}

/// What a toggle acted on, to select it if the selection would be lost.
enum Target {
    Row(usize),
    Group(String),
}

/// For screen readers.
impl State {
    /// Whether what is under a row (its tree children, or else its details)
    /// shows; `None` if there is nothing under it.
    pub(super) fn access_open(&self, row: usize) -> Option<bool> {
        if self.tree_on() && self.has_children(row) {
            return Some(self.expanded.borrow().contains(&row));
        }
        let details = self.details.borrow().is_some() && self.detail_text(row).is_some();
        details.then(|| self.details_open.borrow().contains(&row))
    }

    pub(super) fn access_details(&self, row: usize) -> String {
        self.detail_text(row).unwrap_or_default()
    }

    pub(super) fn access_filters(&self) -> Option<(Rect, Option<usize>)> {
        self.filter_row.get().then(|| (self.filter_rect.get(), self.filter_focus.get()))
    }
}

/// For screen readers.
impl Table {
    pub(super) fn access_group(&self, g: usize) -> (String, bool) {
        let state = self.parts().state;
        let value = state.groups.borrow().get(g).map(|g| g.value.clone()).unwrap_or_default();
        (state.group_label(g), self.is_group_expanded(&value))
    }

    /// Open or close what is under `row`, as its chevron does.
    pub(super) fn access_expand(&self, row: usize, open: bool) {
        let state = self.parts().state;
        if state.tree_on() && state.has_children(row) {
            self.toggle(Target::Row(row), |t| t.set_row_expanded(row, open));
        } else {
            self.toggle(Target::Row(row), |t| t.set_details_open(row, open));
        }
    }
}

/// Typed columns, filtering, grouping, tree rows, detail rows, data
/// sources and paging.
impl Table {
    /// A table whose rows come from `source` instead of being stored: only
    /// the rows in view are fetched, so it can have millions of rows.
    ///
    /// Sorting, filtering (`set_filter`, `set_search`, the filter row),
    /// grouping and tree rows do not apply to a source: rows show in the
    /// source's order. Selection, detail rows and paging work. Call
    /// `source_changed` when the source's rows change.
    pub fn with_source<S: Into<String>>(
        columns: impl IntoIterator<Item = S>,
        source: impl TableSource + 'static,
    ) -> Self {
        let table = Table::new(columns).sortable(false);
        *table.parts().state.source.borrow_mut() = Some(Box::new(source));
        table.apply_sort();
        table
    }

    /// The source's rows changed (count or content): show them again,
    /// keeping the selection where the rows still exist.
    pub fn source_changed(&self) {
        self.apply_sort();
    }

    /// Set what kind of values column `col` holds (see `set_column_type`).
    pub fn column_type(self, col: usize, ty: ColumnType) -> Self {
        self.set_column_type(col, ty);
        self
    }

    /// Set what kind of values column `col` holds, which decides how it
    /// sorts (default `ColumnType::Text`).
    pub fn set_column_type(&self, col: usize, ty: ColumnType) {
        {
            let mut types = self.parts().state.types.borrow_mut();
            if types.len() <= col {
                types.resize(col + 1, ColumnType::default());
            }
            types[col] = ty;
        }
        self.apply_sort();
    }

    /// Each column's type.
    pub fn column_types(&self) -> Vec<ColumnType> {
        let s = self.parts().state;
        (0..self.column_count()).map(|c| s.column_type(c)).collect()
    }

    /// Show only rows for which `filter` returns true (given the row's
    /// cells); `None` shows every row. Works with `set_search` and the
    /// filter row: a row must pass all of them.
    pub fn set_filter(&self, filter: Option<impl Fn(&[String]) -> bool + 'static>) {
        *self.parts().state.filter.borrow_mut() = filter.map(|f| Box::new(f) as FilterFn);
        self.apply_sort();
    }

    /// Remove the filter function (same as `set_filter(None)`).
    pub fn clear_filter(&self) {
        *self.parts().state.filter.borrow_mut() = None;
        self.apply_sort();
    }

    /// Show only rows with a cell containing `text`, ignoring case. Empty
    /// text shows every row.
    pub fn set_search(&self, text: impl Into<String>) {
        *self.parts().state.search.borrow_mut() = text.into();
        self.apply_sort();
    }

    /// The text searched for.
    pub fn search(&self) -> String {
        self.parts().state.search.borrow().clone()
    }

    /// Show a row of text fields under the header, one per column (see
    /// `set_filter_row`).
    pub fn filter_row(self, show: bool) -> Self {
        self.set_filter_row(show);
        self
    }

    /// Show or hide a row of text fields under the header, one per column:
    /// only rows whose cell contains a field's text (ignoring case) show.
    /// Click a field to type in it; Left/Right move between fields,
    /// Delete clears one, Enter/Escape/Down go back to the rows. Hiding
    /// the row keeps its filters (see `set_column_filter`).
    pub fn set_filter_row(&self, show: bool) {
        let s = self.parts().state;
        s.filter_row.set(show);
        if !show {
            s.filter_focus.set(None);
        }
    }

    /// Set the filter row's text for column `col` (it applies even while
    /// the filter row is hidden).
    pub fn set_column_filter(&self, col: usize, text: impl Into<String>) {
        {
            let mut filters = self.parts().state.filters.borrow_mut();
            if filters.len() <= col {
                filters.resize(col + 1, String::new());
            }
            filters[col] = text.into();
        }
        self.apply_sort();
    }

    /// The filter row's text for column `col`.
    pub fn column_filter(&self, col: usize) -> String {
        self.parts().state.filters.borrow().get(col).cloned().unwrap_or_default()
    }

    /// Show only rows whose column `col` passes `condition` (see
    /// `set_value_filter`).
    pub fn value_filter(self, col: usize, condition: Condition) -> Self {
        self.set_value_filter(col, Some(condition));
        self
    }

    /// Show only rows whose column `col` passes `condition` (`None`
    /// removes it). Works with every other filter. The column's header
    /// shows a funnel while it has one; its header menu (right-click) can
    /// pick the values to show.
    pub fn set_value_filter(&self, col: usize, condition: Option<Condition>) {
        {
            let mut conds = self.parts().state.conditions.borrow_mut();
            match condition {
                Some(c) if col < self.column_count() => conds.insert(col, c),
                _ => conds.remove(&col),
            };
        }
        self.apply_sort();
    }

    /// The value filters, by column.
    pub fn value_filters(&self) -> Vec<(usize, Condition)> {
        let mut v: Vec<(usize, Condition)> =
            self.parts().state.conditions.borrow().iter().map(|(&c, f)| (c, f.clone())).collect();
        v.sort_by_key(|(c, _)| *c);
        v
    }

    /// Remove every value filter.
    pub fn clear_value_filters(&self) {
        self.parts().state.conditions.borrow_mut().clear();
        self.apply_sort();
    }

    /// The different values in column `col` (every row, filtered or not),
    /// ordered as the column sorts. Empty for a table made `with_source`.
    pub fn column_values(&self, col: usize) -> Vec<String> {
        let data = self.0.data.borrow();
        let mut seen = HashSet::new();
        let mut values: Vec<String> =
            data.iter().map(|r| r.get(col).cloned().unwrap_or_default()).filter(|v| seen.insert(v.clone())).collect();
        let ty = self.parts().state.column_type(col);
        values.sort_by(|a, b| ty.compare(a, b));
        values
    }

    /// Show or hide `value` in column `col`'s value filter, as ticking it
    /// in the header menu does.
    pub fn toggle_filter_value(&self, col: usize, value: &str) {
        let all = self.column_values(col);
        let mut keep = match self.parts().state.conditions.borrow().get(&col) {
            Some(Condition::OneOf(v)) => v.clone(),
            _ => all.clone(),
        };
        match keep.iter().position(|v| v == value) {
            Some(i) => {
                keep.remove(i);
            }
            None => keep.push(value.to_string()),
        }
        let every = all.iter().all(|v| keep.contains(v));
        self.set_value_filter(col, (!every).then_some(Condition::OneOf(keep)));
    }

    /// How many data rows pass the filter, search and filter row (with a
    /// tree, their ancestors count too), on every page, whether or not
    /// they are inside a closed group or tree row.
    pub fn visible_row_count(&self) -> usize {
        self.parts().state.matched.get()
    }

    /// Group rows by column `col`'s value (see `set_group_by`).
    pub fn group_by(self, col: Option<usize>) -> Self {
        self.set_group_by(col);
        self
    }

    /// Group rows by column `col`'s value, under a header row "Value
    /// (count)" that opens and closes its group (click it, or Left/Right/
    /// Enter on it). Groups are ordered by value; while grouped, tree rows
    /// show flat. `None` ungroups.
    pub fn set_group_by(&self, col: Option<usize>) {
        self.parts().state.group_col.set(col.filter(|&c| c < self.column_count()));
        self.apply_sort();
    }

    /// The column rows are grouped by, if any.
    pub fn grouped_by(&self) -> Option<usize> {
        self.parts().state.group_col.get()
    }

    /// Open or close the group whose value is `value` (groups start open).
    pub fn set_group_expanded(&self, value: &str, expanded: bool) {
        {
            let mut collapsed = self.parts().state.collapsed.borrow_mut();
            if expanded {
                collapsed.remove(value);
            } else {
                collapsed.insert(value.to_string());
            }
        }
        self.apply_sort();
    }

    pub fn is_group_expanded(&self, value: &str) -> bool {
        !self.parts().state.collapsed.borrow().contains(value)
    }

    /// Text added to each group header after "Value (count)": `f` gets the
    /// group's value and its data rows (those passing the filter). Called
    /// whenever a header is drawn.
    pub fn group_summary(&self, f: impl Fn(&str, &[usize]) -> String + 'static) {
        *self.parts().state.group_summary.borrow_mut() = Some(Box::new(f));
    }

    /// Make data row `row` a child of `parent` (`None`: top level), which
    /// turns the table into a tree: children show, indented, under their
    /// parent while it is expanded, and a chevron in the first column opens
    /// and closes it (as do Right and Left). Children sort among their
    /// siblings. A parent that is `row` itself or one of its descendants is
    /// refused.
    pub fn set_row_parent(&self, row: usize, parent: Option<usize>) {
        let s = self.parts().state;
        {
            let mut parents = s.parents.borrow_mut();
            let mut up = parent;
            let mut steps = 0;
            while let Some(a) = up {
                if a == row || steps > parents.len() {
                    return;
                }
                up = parents.get(a).copied().flatten();
                steps += 1;
            }
            if parents.len() <= row {
                parents.resize(row + 1, None);
            }
            parents[row] = parent;
            s.has_tree.set(parents.iter().any(Option::is_some));
        }
        self.apply_sort();
    }

    /// Data row `row`'s parent in the tree.
    pub fn row_parent(&self, row: usize) -> Option<usize> {
        self.parts().state.parent(row)
    }

    /// Show or hide a tree row's children (rows start closed).
    pub fn set_row_expanded(&self, row: usize, expanded: bool) {
        {
            let mut set = self.parts().state.expanded.borrow_mut();
            if expanded {
                set.insert(row);
            } else {
                set.remove(&row);
            }
        }
        self.apply_sort();
    }

    pub fn is_row_expanded(&self, row: usize) -> bool {
        self.parts().state.expanded.borrow().contains(&row)
    }

    /// Text that can open under a data row: rows for which `f` returns
    /// `Some` get a chevron at the left of their first column that shows
    /// the text below the row, across the table, a few rows tall (one per
    /// line of text, at least 2, at most 8). Right/Left also open and close
    /// it. `f` is called for the rows in view as they are drawn.
    pub fn row_details(&self, f: impl Fn(usize) -> Option<String> + 'static) {
        *self.parts().state.details.borrow_mut() = Some(Box::new(f));
        self.apply_sort();
    }

    /// Show or hide data row `row`'s detail text (see `row_details`).
    pub fn set_details_open(&self, row: usize, open: bool) {
        {
            let mut set = self.parts().state.details_open.borrow_mut();
            if open {
                set.insert(row);
            } else {
                set.remove(&row);
            }
        }
        self.apply_sort();
    }

    pub fn is_details_open(&self, row: usize) -> bool {
        self.parts().state.details_open.borrow().contains(&row)
    }

    /// Show at most `size` rows at a time (see `set_page_size`).
    pub fn page_size(self, size: Option<usize>) -> Self {
        self.set_page_size(size);
        self
    }

    /// Show the rows `size` at a time, one page at a time (`None`, the
    /// default, shows all). Pages count data rows after filtering, with
    /// rows inside closed tree rows left out (group headers are extra).
    /// Ctrl+PageDown/PageUp turn the page.
    pub fn set_page_size(&self, size: Option<usize>) {
        self.parts().state.page_size.set(size.filter(|&s| s > 0));
        self.apply_sort();
    }

    /// Show page `page` (from 0; past the last shows the last). Selected
    /// rows not on it are no longer selected.
    pub fn set_page(&self, page: usize) {
        let p = self.parts();
        let page = page.min(p.state.page_count.get().saturating_sub(1));
        if page != p.state.page.get() {
            p.state.page.set(page);
            p.rows.reveal(0);
            self.apply_sort();
        }
    }

    /// The page shown, from 0.
    pub fn page(&self) -> usize {
        self.parts().state.page.get()
    }

    /// How many pages there are (at least 1).
    pub fn page_count(&self) -> usize {
        self.parts().state.page_count.get().max(1)
    }

    /// What to do when the page shown changes (by `set_page`, the keyboard,
    /// or because filtering left fewer pages). Gets the new page.
    pub fn on_page_change(&self, f: impl FnMut(&Table, usize) + 'static) {
        *self.parts().state.on_page_change.borrow_mut() = Some(Box::new(f));
    }

    /// Call `on_page_change` if the page moved since it was last called.
    pub(super) fn page_changed(&self) {
        let s = self.parts().state;
        let page = s.page.get();
        if s.page_told.replace(page) != page {
            rows::fire(&s.on_page_change, |f| f(self, page));
        }
    }

    // --- Input ---

    /// Start typing in filter field `col`, or stop (`None`).
    pub(super) fn focus_filter(&self, col: Option<usize>) {
        self.parts().state.filter_focus.set(col);
    }

    /// A click on display position `pos` at `at`, for group headers,
    /// detail text and chevrons. Returns whether it was handled (if not,
    /// the row is selected as usual).
    pub(super) fn press_data(&self, pos: usize, at: Point) -> bool {
        let p = self.parts();
        let line = p.state.line(pos, &p.order.borrow());
        match line {
            Line::Group(g) => {
                self.toggle_group(g, None);
                true
            }
            Line::Detail { .. } => true,
            Line::Row { row, depth } => {
                let lead = p.state.lead(row, depth);
                let x = self.lead_x() + PAD_X / 2.0;
                let hit = |off: Option<f32>| off.is_some_and(|o| at.x >= x + o && at.x < x + o + INDENT);
                if hit(lead.details) {
                    let open = self.is_details_open(row);
                    self.toggle(Target::Row(row), |t| t.set_details_open(row, !open));
                    true
                } else if hit(lead.tree) {
                    let open = self.is_row_expanded(row);
                    self.toggle(Target::Row(row), |t| t.set_row_expanded(row, !open));
                    true
                } else {
                    false
                }
            }
        }
    }

    /// Open or close group `g`, or set it open if `open` is given.
    fn toggle_group(&self, g: usize, open: Option<bool>) -> bool {
        let Some(value) = self.parts().state.groups.borrow().get(g).map(|g| g.value.clone()) else {
            return false;
        };
        let now = self.is_group_expanded(&value);
        let open = open.unwrap_or(!now);
        if open == now {
            return false;
        }
        self.toggle(Target::Group(value.clone()), |t| t.set_group_expanded(&value, open));
        true
    }

    /// Run `change` (which opens or closes something). If that hides every
    /// selected row, select `target` instead; call `on_select` if the
    /// selected rows changed.
    fn toggle(&self, target: Target, change: impl FnOnce(&Table)) {
        let p = self.parts();
        let before = self.selected_rows();
        let had = !p.rows.sel().indices().is_empty();
        change(self);
        if had && p.rows.sel().indices().is_empty() {
            let pos = match &target {
                Target::Row(r) => self.inverse().get(*r).copied().flatten(),
                Target::Group(v) => {
                    let groups = p.state.groups.borrow();
                    let lines = p.state.lines.borrow();
                    lines.iter().position(|l| matches!(l, Line::Group(g) if groups[*g].value == *v))
                }
            };
            if let Some(pos) = pos {
                p.rows.sel().select([pos]);
            }
        }
        if self.selected_rows() != before {
            self.fire_select();
        }
    }

    /// Keys for the data features: typing in the filter row, turning
    /// pages, opening and closing groups, tree rows and details, and
    /// stepping over detail text. `None` if the key is not for them.
    pub(super) fn data_key(&self, key: &Key) -> Option<bool> {
        let p = self.parts();
        let s = p.state;
        if let Some(col) = s.filter_focus.get() {
            return self.filter_key(col, key);
        }
        if s.page_size.get().is_some() && modifiers::current().command() {
            let page = s.page.get();
            match key {
                Key::PageDown => {
                    self.set_page(page + 1);
                    return Some(true);
                }
                Key::PageUp => {
                    self.set_page(page.saturating_sub(1));
                    return Some(true);
                }
                _ => {}
            }
        }
        let cursor = p.rows.sel().cursor();
        let line = cursor.map(|pos| s.line(pos, &p.order.borrow()));
        match (key, line) {
            (Key::Enter, Some(Line::Group(g))) => {
                self.toggle_group(g, None);
                return Some(true);
            }
            (Key::Right, Some(Line::Group(g))) => {
                self.toggle_group(g, Some(true));
                return Some(true);
            }
            (Key::Left, Some(Line::Group(g))) => {
                self.toggle_group(g, Some(false));
                return Some(true);
            }
            (Key::Right, Some(Line::Row { row, depth })) => {
                let lead = s.lead(row, depth);
                if lead.tree.is_some() {
                    if self.is_row_expanded(row) {
                        // To the first child.
                        let pos = cursor? + 1;
                        if let Some(Line::Row { .. }) = (pos < p.rows.len()).then(|| s.line(pos, &p.order.borrow())) {
                            self.go_to(pos);
                        }
                    } else {
                        self.toggle(Target::Row(row), |t| t.set_row_expanded(row, true));
                    }
                    return Some(true);
                }
                if lead.details.is_some() && !self.is_details_open(row) {
                    self.toggle(Target::Row(row), |t| t.set_details_open(row, true));
                    return Some(true);
                }
            }
            (Key::Left, Some(Line::Row { row, .. })) => {
                if s.tree_on() && s.has_children(row) && self.is_row_expanded(row) {
                    self.toggle(Target::Row(row), |t| t.set_row_expanded(row, false));
                    return Some(true);
                }
                if self.is_details_open(row) {
                    self.toggle(Target::Row(row), |t| t.set_details_open(row, false));
                    return Some(true);
                }
                let up = if s.tree_on() {
                    s.parent(row).and_then(|parent| self.inverse().get(parent).copied().flatten())
                } else {
                    // To the group header above.
                    (0..cursor?).rev().find(|&i| matches!(s.line(i, &p.order.borrow()), Line::Group(_)))
                };
                if let Some(pos) = up {
                    self.go_to(pos);
                    return Some(true);
                }
            }
            _ => {}
        }
        self.step_over_details(key)
    }

    /// Move the cursor to `pos` as an arrow key would.
    fn go_to(&self, pos: usize) {
        if self.parts().rows.go_to(pos) == Some(true) {
            self.fire_select();
        }
    }

    /// While detail text shows, the arrow keys skip it.
    fn step_over_details(&self, key: &Key) -> Option<bool> {
        let p = self.parts();
        let s = p.state;
        let any = s.lines.borrow().iter().any(|l| matches!(l, Line::Detail { .. }));
        let down = match key {
            Key::Down | Key::PageDown | Key::Home => true,
            Key::Up | Key::PageUp | Key::End => false,
            _ => return None,
        };
        if !any {
            return None;
        }
        let mut changed = p.rows.key(key)?;
        let is_detail = |pos: usize| matches!(s.line(pos, &p.order.borrow()), Line::Detail { .. });
        if let Some(mut pos) = p.rows.sel().cursor().filter(|&c| is_detail(c)) {
            let len = p.rows.len();
            let next =
                |pos: usize, down: bool| if down { (pos + 1 < len).then_some(pos + 1) } else { pos.checked_sub(1) };
            let mut dir = down;
            loop {
                match next(pos, dir) {
                    Some(n) if is_detail(n) => pos = n,
                    Some(n) => {
                        pos = n;
                        break;
                    }
                    None if dir == down => dir = !dir,
                    None => break,
                }
            }
            changed |= p.rows.go_to(pos).unwrap_or(false);
        }
        if changed {
            self.fire_select();
        }
        Some(true)
    }

    /// A key while typing in filter field `col`.
    fn filter_key(&self, col: usize, key: &Key) -> Option<bool> {
        let s = self.parts().state;
        let last = self.column_count().saturating_sub(1);
        let edited = {
            let mut filters = s.filters.borrow_mut();
            if filters.len() <= col {
                filters.resize(col + 1, String::new());
            }
            let field = &mut filters[col];
            match key {
                Key::Text(t) => {
                    field.extend(t.chars().filter(|c| !c.is_control()));
                    true
                }
                Key::Edit(edit) => {
                    edit.apply_to(field);
                    true
                }
                Key::Backspace => clusters::pop(field),
                Key::Delete => !std::mem::take(field).is_empty(),
                Key::Left => {
                    s.filter_focus.set(Some(col.saturating_sub(1)));
                    false
                }
                Key::Right => {
                    s.filter_focus.set(Some((col + 1).min(last)));
                    false
                }
                Key::Tab => {
                    // Let focus move on.
                    s.filter_focus.set(None);
                    return None;
                }
                Key::Escape | Key::Enter | Key::Down => {
                    s.filter_focus.set(None);
                    false
                }
                _ => false,
            }
        };
        if edited {
            let before = self.selected_rows();
            self.apply_sort();
            if self.selected_rows() != before {
                self.fire_select();
            }
        }
        Some(true)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::Line;
    use crate::prelude::*;
    use crate::render::canvas::Canvas;

    fn people() -> Table {
        Table::new(["Name", "Team", "Age", "Joined", "Active"]).rows([
            ["Ann", "red", "34", "2021-03-04", "yes"],
            ["bob", "blue", "9", "2019-12-01", "no"],
            ["Cid", "red", "100", "2020-01-15", "true"],
            ["dee", "green", "x", "2022-07-30", ""],
        ])
    }

    fn click(t: &Table, p: Point) {
        let mut out = Vec::new();
        t.click(p, p, &mut out);
        out.into_iter().for_each(|a| a());
    }

    #[test]
    fn filter_search_and_column_filters_combine() {
        let t = people();
        t.set_selected_rows([2]);
        t.set_search("RED");
        assert_eq!(t.display_order(), vec![0, 2]);
        assert_eq!(t.selected_rows(), vec![2], "selection follows the data row");
        t.set_filter(Some(|cells: &[String]| cells[0].len() == 3 && cells[0] != "Ann"));
        assert_eq!(t.display_order(), vec![2]);
        assert_eq!(t.visible_row_count(), 1);
        t.clear_filter();
        t.set_search("");
        t.set_column_filter(1, "e");
        assert_eq!(t.display_order(), vec![0, 1, 2, 3]);
        t.set_column_filter(0, "D");
        assert_eq!(t.display_order(), vec![2, 3]);
        assert_eq!(t.column_filter(0), "D");
        t.sort_by(0, SortOrder::Descending);
        assert_eq!(t.display_order(), vec![3, 2], "sort, then filter");
        t.set_search("nobody");
        assert_eq!(t.visible_row_count(), 0);
        assert!(t.selected_rows().is_empty());
    }

    #[test]
    fn value_filters_and_group_aggregates() {
        let t = people().column_type(2, ColumnType::Number);
        assert_eq!(t.column_values(1), vec!["blue", "green", "red"]);
        t.set_value_filter(2, Some(Condition::Above(20.0)));
        assert_eq!(t.display_order(), vec![0, 2]);
        t.toggle_filter_value(1, "red");
        assert_eq!(t.display_order(), Vec::<usize>::new());
        assert_eq!(t.value_filters().len(), 2);
        t.toggle_filter_value(1, "red"); // every value again: no filter
        assert_eq!(t.value_filters().len(), 1);
        t.clear_value_filters();
        assert_eq!(t.display_order(), vec![0, 1, 2, 3]);

        // Aggregates under the group headers; it paints.
        let Ok(text) = Text::load_default() else { return };
        let t = people().group_by(Some(1)).column_aggregate(2, Aggregate::Sum).column_width(0, 200.0);
        assert_eq!(t.parts().state.group_rows(2), vec![0, 2]);
        t.layout(&text, Point::ZERO, Constraints::loose(Size::new(600.0, 300.0)));
        let mut buf = vec![0; 600 * 300];
        let mut canvas = Canvas::new(&mut buf, 600, 300, 1.0, &text);
        t.paint(&mut canvas, &Input::default());
        assert_eq!(t.footer_text(2).as_deref(), Some("Sum 143"));
    }

    #[test]
    fn typing_in_the_filter_row() {
        let Ok(text) = Text::load_default() else { return };
        let t = people().filter_row(true).column_width(0, 100.0).column_width(1, 80.0);
        t.layout(&text, Point::ZERO, Constraints::loose(Size::new(500.0, 300.0)));
        let row_h = t.parts().rows.row_h();
        // The filter row sits under the header; rows start below it.
        assert_eq!(t.parts().rows.view().y, 1.0 + 2.0 * row_h);
        click(&t, Point::new(120.0, 1.0 + row_h * 1.5)); // Team's field
        t.key(&Key::Text("Re".into()));
        assert_eq!(t.display_order(), vec![0, 2, 3], "red, red, green");
        t.key(&Key::Backspace);
        t.key(&Key::Backspace);
        t.key(&Key::Text("bl".into()));
        assert_eq!(t.display_order(), vec![1]);
        t.key(&Key::Left); // to Name's field
        t.key(&Key::Text("q".into()));
        assert_eq!(t.visible_row_count(), 0);
        t.key(&Key::Delete);
        t.key(&Key::Escape);
        t.key(&Key::Down); // back to moving through rows
        assert_eq!(t.selected_rows(), vec![1]);
        assert_eq!(t.column_filter(0), "");

        // It draws without trouble.
        let mut buf = vec![0; 500 * 300];
        let mut canvas = Canvas::new(&mut buf, 500, 300, 1.0, &text);
        t.paint(&mut canvas, &Input::default());
    }

    #[test]
    fn typed_columns_sort_by_type() {
        let t = people().column_type(2, ColumnType::Number);
        t.sort_by(2, SortOrder::Ascending);
        assert_eq!(t.display_order(), vec![1, 0, 2, 3], "not a number: last");
        t.set_column_type(3, ColumnType::Date);
        t.sort_by(3, SortOrder::Ascending);
        assert_eq!(t.display_order(), vec![1, 2, 0, 3]);
        t.set_column_type(4, ColumnType::Bool);
        t.sort_by(4, SortOrder::Ascending);
        assert_eq!(t.display_order(), vec![1, 3, 0, 2], "false before true");
        assert_eq!(t.column_types()[4], ColumnType::Bool);
        assert_eq!(t.column_types()[0], ColumnType::Text);
        assert_eq!(ColumnType::Number.default_align(), Align::End);
        assert_eq!(ColumnType::Text.default_align(), Align::Start);
        assert_eq!(ColumnType::Bool.default_align(), Align::Center);
        let date = ColumnType::Date;
        assert_eq!(date.compare("2020-02-01", "2020-10-01"), std::cmp::Ordering::Less);
        assert_eq!(date.compare("2020-02-01 10:00", "2020-02-01 09:00"), std::cmp::Ordering::Greater);
        assert_eq!(ColumnType::Number.compare("1,000", "999"), std::cmp::Ordering::Greater);
    }

    #[test]
    fn grouping_shows_headers_that_open_and_close() {
        let t = people().group_by(Some(1));
        t.group_summary(|_, rows| format!("{} rows", rows.len()));
        // Groups by value: blue, green, red.
        assert_eq!(t.display_order(), vec![1, 3, 0, 2]);
        let p = t.parts();
        assert_eq!(p.order.borrow().len(), 7, "3 headers + 4 rows");
        assert_eq!(p.state.line(0, &p.order.borrow()), Line::Group(0));
        assert_eq!(p.state.group_label(2), "red (2)   2 rows");

        t.set_selected_rows([2]);
        t.set_group_expanded("red", false);
        assert!(!t.is_group_expanded("red"));
        assert_eq!(t.display_order(), vec![1, 3]);
        assert!(t.selected_rows().is_empty());
        t.set_group_expanded("red", true);
        t.sort_by(1, SortOrder::Descending);
        assert_eq!(t.display_order(), vec![0, 2, 3, 1]);

        // Keys: Down to the first header, Left closes it, Right opens it.
        t.clear_selection();
        t.key(&Key::Down);
        t.key(&Key::Left);
        assert!(!t.is_group_expanded("red"));
        t.key(&Key::Enter);
        assert!(t.is_group_expanded("red"));
        t.key(&Key::Down);
        assert_eq!(t.selected_rows(), vec![0]);
        t.key(&Key::Left); // up to the header
        assert!(t.selected_rows().is_empty());
        t.set_group_by(None);
        t.clear_sort();
        assert_eq!(t.display_order(), vec![0, 1, 2, 3]);
    }

    #[test]
    fn clicking_a_group_header_toggles_it() {
        let Ok(text) = Text::load_default() else { return };
        let t = people().group_by(Some(1));
        t.layout(&text, Point::ZERO, Constraints::loose(Size::new(500.0, 300.0)));
        let row_h = t.parts().rows.row_h();
        click(&t, Point::new(50.0, 1.0 + row_h * 1.5)); // "blue" header
        assert!(!t.is_group_expanded("blue"));
        assert!(t.selected_rows().is_empty(), "a header click does not select");
        let mut buf = vec![0; 500 * 300];
        let mut canvas = Canvas::new(&mut buf, 500, 300, 1.0, &text);
        t.paint(&mut canvas, &Input::default());
    }

    fn tree() -> Table {
        // src (0) > main.rs (1), lib.rs (2) > util.rs (3); docs (4)
        let t = Table::new(["Name"]).rows([["src"], ["main.rs"], ["lib.rs"], ["util.rs"], ["docs"]]);
        t.set_row_parent(1, Some(0));
        t.set_row_parent(2, Some(0));
        t.set_row_parent(3, Some(2));
        t
    }

    #[test]
    fn tree_rows_open_and_close() {
        let t = tree();
        assert_eq!(t.display_order(), vec![0, 4]);
        t.set_row_expanded(0, true);
        t.sort_by(0, SortOrder::Ascending);
        assert_eq!(t.display_order(), vec![4, 0, 2, 1], "children sort among siblings");
        t.set_row_parent(0, Some(3)); // would make a loop: refused
        assert_eq!(t.row_parent(0), None);

        t.clear_sort();
        t.set_selected_rows([0]);
        t.key(&Key::Right); // src is open: to its first child, main.rs
        assert_eq!(t.selected_rows(), vec![1]);
        t.key(&Key::Down); // lib.rs
        t.key(&Key::Right); // opens lib.rs
        assert!(t.is_row_expanded(2));
        assert_eq!(t.display_order(), vec![0, 1, 2, 3, 4]);
        t.key(&Key::Left); // closes lib.rs
        t.key(&Key::Left); // lib.rs is closed: up to src
        assert_eq!(t.selected_rows(), vec![0]);
        t.set_selected_rows([1]);
        t.set_row_expanded(0, false);
        assert_eq!(t.display_order(), vec![0, 4]);

        // Searching shows matches with their ancestors.
        t.set_row_expanded(0, true);
        t.set_row_expanded(2, true);
        t.set_search("util");
        assert_eq!(t.display_order(), vec![0, 2, 3]);
        assert_eq!(t.visible_row_count(), 3);
    }

    #[test]
    fn tree_chevron_click_toggles() {
        let Ok(text) = Text::load_default() else { return };
        let t = tree();
        t.layout(&text, Point::ZERO, Constraints::loose(Size::new(300.0, 300.0)));
        let row_h = t.parts().rows.row_h();
        click(&t, Point::new(1.0 + 4.0 + 8.0, 1.0 + row_h * 1.5));
        assert!(t.is_row_expanded(0));
        assert!(t.selected_rows().is_empty(), "the chevron does not select");
        let mut buf = vec![0; 300 * 300];
        let mut canvas = Canvas::new(&mut buf, 300, 300, 1.0, &text);
        t.paint(&mut canvas, &Input::default());
    }

    #[test]
    fn detail_rows_open_under_their_row() {
        let t = people();
        t.row_details(|row| (row != 3).then(|| format!("Row {row}\nmore\nand more")));
        t.set_details_open(0, true);
        let p = t.parts();
        assert_eq!(p.order.borrow().len(), 4 + 3, "three lines of text");
        assert_eq!(t.display_order(), vec![0, 1, 2, 3], "detail lines are not rows");
        assert_eq!(p.state.line(1, &p.order.borrow()), Line::Detail { row: 0, slot: 0, slots: 3 });

        // Arrow keys step over the detail text.
        t.set_selected_rows([0]);
        t.key(&Key::Down);
        assert_eq!(t.selected_rows(), vec![1]);
        t.key(&Key::Up);
        assert_eq!(t.selected_rows(), vec![0]);
        t.key(&Key::Left); // closes the details
        assert!(!t.is_details_open(0));
        t.key(&Key::Right);
        assert!(t.is_details_open(0));
        t.set_selected_rows([3]);
        t.key(&Key::Right); // row 3 has no details
        assert!(!t.is_details_open(3));
    }

    #[test]
    fn detail_chevron_click_toggles() {
        let Ok(text) = Text::load_default() else { return };
        let t = people();
        t.row_details(|row| Some(format!("about {row}")));
        t.layout(&text, Point::ZERO, Constraints::loose(Size::new(500.0, 300.0)));
        let row_h = t.parts().rows.row_h();
        click(&t, Point::new(1.0 + 4.0 + 8.0, 1.0 + row_h * 1.5));
        assert!(t.is_details_open(0));
        assert_eq!(t.parts().order.borrow().len(), 4 + 2, "at least two rows tall");
        let mut buf = vec![0; 500 * 300];
        let mut canvas = Canvas::new(&mut buf, 500, 300, 1.0, &text);
        t.paint(&mut canvas, &Input::default());
    }

    struct Big {
        fetched: Rc<Cell<usize>>,
    }

    impl TableSource for Big {
        fn row_count(&self) -> usize {
            1_000_000
        }
        fn cell(&self, row: usize, col: usize) -> String {
            self.fetched.set(self.fetched.get() + 1);
            format!("r{row}c{col}")
        }
    }

    #[test]
    fn a_source_fetches_only_rows_in_view() {
        let fetched = Rc::new(Cell::new(0));
        let start = std::time::Instant::now();
        let t = Table::with_source(["A", "B"], Big { fetched: fetched.clone() });
        assert_eq!(t.row_count(), 1_000_000);
        assert_eq!(t.cell(999_999, 1).as_deref(), Some("r999999c1"));
        assert_eq!(t.row(5), Some(vec!["r5c0".to_string(), "r5c1".to_string()]));
        t.set_search("zzz"); // does not apply to sources
        assert_eq!(t.visible_row_count(), 1_000_000);
        t.set_selected_rows([500_000]);
        assert_eq!(t.selected_rows(), vec![500_000]);
        t.key(&Key::Down);
        assert_eq!(t.selected_rows(), vec![500_001]);

        let Ok(text) = Text::load_default() else { return };
        t.layout(&text, Point::ZERO, Constraints::loose(Size::new(400.0, 300.0)));
        fetched.set(0);
        let mut buf = vec![0; 400 * 300];
        let mut canvas = Canvas::new(&mut buf, 400, 300, 1.0, &text);
        t.paint(&mut canvas, &Input::default());
        assert!(fetched.get() > 0 && fetched.get() <= 2 * 30, "fetched {}", fetched.get());
        assert!(start.elapsed().as_secs_f32() < 2.0, "took {:?}", start.elapsed());
    }

    #[test]
    fn paging_shows_one_page_at_a_time() {
        let t = Table::new(["n"]).rows((0..10).map(|i| [i.to_string()])).page_size(Some(4));
        let pages = Rc::new(Cell::new(None));
        let pg = pages.clone();
        t.on_page_change(move |_, page| pg.set(Some(page)));
        assert_eq!(t.page_count(), 3);
        assert_eq!(t.display_order(), vec![0, 1, 2, 3]);
        t.set_selected_rows([1]);
        t.set_page(2);
        assert_eq!(t.page(), 2);
        assert_eq!(pages.get(), Some(2));
        assert_eq!(t.display_order(), vec![8, 9]);
        assert!(t.selected_rows().is_empty());
        t.set_page(99);
        assert_eq!(t.page(), 2, "past the end: the last page");
        // Filtering leaves fewer pages.
        t.set_filter(Some(|c: &[String]| c[0].parse::<u32>().unwrap() < 5));
        assert_eq!(t.page_count(), 2);
        assert_eq!(t.page(), 1);
        assert_eq!(pages.get(), Some(1));
        assert_eq!(t.display_order(), vec![4]);
        t.set_page_size(None);
        assert_eq!(t.page_count(), 1);
        assert_eq!(t.display_order(), vec![0, 1, 2, 3, 4]);
        // Pages of a source.
        let s = Table::with_source(["A"], Big { fetched: Rc::default() }).page_size(Some(100));
        assert_eq!(s.page_count(), 10_000);
        s.set_page(3);
        assert_eq!(s.display_order().first(), Some(&300));
    }
}
