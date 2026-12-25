use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::container::{ChildData, Children, Container};
use crate::ui::theme;
use crate::ui::widget::{Action, Align, Constraints, Input, Widget, WidgetBase};

/// How wide a `Grid` column (or how tall a row) is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum GridTrack {
    /// As big as its biggest child (the default).
    #[default]
    Auto,
    /// Exactly this many logical pixels.
    Fixed(f32),
    /// A share of the room the other tracks leave, in proportion to the
    /// weight (like CSS `fr`): two `Weight(1.0)` columns split it equally.
    /// Acts like `Auto` when the room is unlimited (e.g. in a ScrollView).
    Weight(f32),
}

/// Puts children in a table with a fixed number of columns, filling it
/// row by row. Each column is as wide as its widest child, each row as tall
/// as its tallest.
///
/// ```ignore
/// let grid = Grid::new(3).spacing(8.0);
/// for i in 1..=9 {
///     grid.add(&Button::new(format!("{i}")));
/// }
/// ```
///
/// A child can span several cells (`add_span` / `set_span`) or be put in a
/// particular cell (`add_cell` / `set_cell`); the others fill the free
/// cells in order, skipping taken ones:
///
/// ```ignore
/// let form = Grid::new(2).column(1, GridTrack::Weight(1.0));
/// form.add(&Label::new("Name"));
/// form.add(&name_box);
/// form.add_span(&notes, 2, 1); // a whole row
/// ```
///
/// Column widths and row heights can be set per track (`column`, `row`):
/// `GridTrack::Auto`, `Fixed(px)` or `Weight(w)` for a share of the rest.
/// `Grid::auto_columns(min)` instead fits as many equal columns of at least
/// `min` px as there is room for, so the grid reflows as it resizes.
///
/// Children sit at the top-left of their cell unless `cell_align` or
/// `fill_cells` says otherwise; `lines(true)` draws a border around each
/// child's cell.
///
/// Cloning gives another handle to the same grid, not a copy.
#[derive(Clone)]
pub struct Grid(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    children: Children,
    columns: Cell<usize>,
    /// Set by `auto_columns`: the smallest column width.
    auto_min: Cell<Option<f32>>,
    column_tracks: RefCell<Vec<GridTrack>>,
    row_tracks: RefCell<Vec<GridTrack>>,
    /// For columns and rows not given a track of their own.
    default_column: Cell<GridTrack>,
    default_row: Cell<GridTrack>,
    /// (columns, rows) a child spans.
    spans: ChildData<(usize, usize)>,
    /// (column, row) a child was put in.
    cells: ChildData<(usize, usize)>,
    /// `None`: the theme's spacing.
    spacing: Cell<Option<f32>>,
    /// Gap between rows; `None`: same as `spacing`.
    row_spacing: Cell<Option<f32>>,
    /// `None`: the theme's padding.
    padding: Cell<Option<f32>>,
    h_align: Cell<Align>,
    v_align: Cell<Align>,
    fill_cells: Cell<bool>,
    lines: Cell<bool>,
    line_color: Cell<Option<Color>>,
    /// Each placed child's cell area in the last layout (for `lines`).
    cell_rects: RefCell<Vec<Rect>>,
    /// (columns, rows) in the last layout.
    shape: Cell<(usize, usize)>,
}

impl Grid {
    /// A grid with `columns` columns (at least 1).
    pub fn new(columns: usize) -> Self {
        Grid(Rc::new(Inner {
            base: WidgetBase::default(),
            children: Children::default(),
            columns: Cell::new(columns.max(1)),
            auto_min: Cell::new(None),
            column_tracks: RefCell::new(Vec::new()),
            row_tracks: RefCell::new(Vec::new()),
            default_column: Cell::new(GridTrack::Auto),
            default_row: Cell::new(GridTrack::Auto),
            spans: ChildData::default(),
            cells: ChildData::default(),
            spacing: Cell::new(None),
            row_spacing: Cell::new(None),
            padding: Cell::new(None),
            h_align: Cell::new(Align::Start),
            v_align: Cell::new(Align::Start),
            fill_cells: Cell::new(false),
            lines: Cell::new(false),
            line_color: Cell::new(None),
            cell_rects: RefCell::new(Vec::new()),
            shape: Cell::new((0, 0)),
        }))
    }

    /// A grid with as many equal columns as fit, each at least `min_width`
    /// px wide; the columns stretch to fill the width, and children fill
    /// their cells. Inside unlimited width (a horizontal ScrollView) it
    /// falls back to one column.
    pub fn auto_columns(min_width: f32) -> Self {
        let grid = Grid::new(1).fill_cells(true);
        grid.0.auto_min.set(Some(min_width.max(1.0)));
        grid
    }

    /// Gap between cells, both across and down.
    pub fn spacing(self, spacing: f32) -> Self {
        self.0.spacing.set(Some(spacing));
        self
    }

    /// Gap between rows only (`spacing` then sets the gap between columns).
    pub fn row_spacing(self, spacing: f32) -> Self {
        self.0.row_spacing.set(Some(spacing));
        self
    }

    /// Empty space around all cells.
    pub fn padding(self, padding: f32) -> Self {
        self.0.padding.set(Some(padding));
        self
    }

    /// Size column `index` (from 0) this way (default `GridTrack::Auto`).
    pub fn column(self, index: usize, track: GridTrack) -> Self {
        set_track(&self.0.column_tracks, index, track);
        self
    }

    /// Size row `index` (from 0) this way (default `GridTrack::Auto`).
    pub fn row(self, index: usize, track: GridTrack) -> Self {
        set_track(&self.0.row_tracks, index, track);
        self
    }

    /// Size every column not set with `column` or `columns` this way
    /// (default `GridTrack::Auto`).
    pub fn default_column(self, track: GridTrack) -> Self {
        self.0.default_column.set(track);
        self
    }

    /// Size every row not set with `row` this way (default
    /// `GridTrack::Auto`): `default_row(GridTrack::Fixed(40.0))` makes
    /// them all 40px tall, however many there are.
    pub fn default_row(self, track: GridTrack) -> Self {
        self.0.default_row.set(track);
        self
    }

    /// Size every column, first to last, as listed (the rest get the
    /// `default_column`).
    pub fn columns(self, tracks: impl IntoIterator<Item = GridTrack>) -> Self {
        *self.0.column_tracks.borrow_mut() = tracks.into_iter().collect();
        self
    }

    /// Change the number of columns (at least 1).
    pub fn set_columns(&self, columns: usize) {
        self.0.columns.set(columns.max(1));
    }

    /// Where children sit in a cell bigger than them: `h` across, `v` down
    /// (default top-left).
    pub fn cell_align(self, h: Align, v: Align) -> Self {
        self.0.h_align.set(h);
        self.0.v_align.set(v);
        self
    }

    /// Stretch every child over its whole cell (default false).
    pub fn fill_cells(self, on: bool) -> Self {
        self.0.fill_cells.set(on);
        self
    }

    /// Draw a thin border around each child's cell, in the middle of the
    /// gaps (default false).
    pub fn lines(self, on: bool) -> Self {
        self.0.lines.set(on);
        self
    }

    /// Color of the `lines` (default: the theme's border color).
    pub fn line_color(self, color: Color) -> Self {
        self.0.line_color.set(Some(color));
        self
    }

    /// Add a widget spanning `columns` columns and `rows` rows.
    pub fn add_span(&self, widget: &dyn Widget, columns: usize, rows: usize) {
        self.add(widget);
        self.set_span(widget, columns, rows);
    }

    /// Make a child span `columns` columns and `rows` rows (each at least 1;
    /// more columns than the grid has are cut to fit).
    pub fn set_span(&self, widget: &dyn Widget, columns: usize, rows: usize) {
        self.0.spans.set(widget, (columns.max(1), rows.max(1)));
    }

    /// Add a widget in the cell at `column`, `row` (from 0).
    pub fn add_cell(&self, widget: &dyn Widget, column: usize, row: usize) {
        self.add(widget);
        self.set_cell(widget, column, row);
    }

    /// Put a child in the cell at `column`, `row` (from 0) instead of the
    /// next free one. Children may overlap if put in the same cell.
    pub fn set_cell(&self, widget: &dyn Widget, column: usize, row: usize) {
        self.0.cells.set(widget, (column, row));
    }

    /// (columns, rows) a child spans (1, 1 unless `set_span` was used).
    pub fn span_of(&self, widget: &dyn Widget) -> (usize, usize) {
        self.0.spans.get(widget).unwrap_or((1, 1))
    }

    /// The number of columns and rows in the last layout.
    pub fn shape(&self) -> (usize, usize) {
        self.0.shape.get()
    }
}

fn set_track(tracks: &RefCell<Vec<GridTrack>>, index: usize, track: GridTrack) {
    let mut tracks = tracks.borrow_mut();
    if tracks.len() <= index {
        tracks.resize(index + 1, GridTrack::Auto);
    }
    tracks[index] = track;
}

/// Where each cell starts, given the cell sizes: 0, a+gap, a+gap+b+gap, ...
fn offsets(sizes: &[f32], gap: f32) -> Vec<f32> {
    let mut at = 0.0;
    sizes
        .iter()
        .map(|s| {
            let start = at;
            at += s + gap;
            start
        })
        .collect()
}

/// Total length of cells plus the gaps between them.
fn total(sizes: &[f32], gap: f32) -> f32 {
    sizes.iter().sum::<f32>() + gap * sizes.len().saturating_sub(1) as f32
}

/// An item to place: the cell it was put in, if any, and the (columns,
/// rows) it spans.
type Placement = (Option<(usize, usize)>, (usize, usize));

/// Find a cell for every item in a grid `columns` wide. Items put in a
/// cell go there; the others take the first free cells, in order, row by
/// row. Returns each item's (column, row), and the number of rows.
pub(crate) fn place(items: &[Placement], columns: usize) -> (Vec<(usize, usize)>, usize) {
    let columns = columns.max(1);
    let mut taken: Vec<Vec<bool>> = Vec::new();
    let mark = |taken: &mut Vec<Vec<bool>>, c: usize, r: usize, (sc, sr): (usize, usize)| {
        if taken.len() < r + sr {
            taken.resize(r + sr, vec![false; columns]);
        }
        for row in &mut taken[r..r + sr] {
            for cell in &mut row[c..(c + sc).min(columns)] {
                *cell = true;
            }
        }
    };
    let span = |(sc, sr): (usize, usize)| (sc.clamp(1, columns), sr.max(1));
    let mut out = vec![(0, 0); items.len()];
    // Fixed cells first, so the others flow around them.
    for (i, (cell, s)) in items.iter().enumerate() {
        if let Some((c, r)) = *cell {
            let s = span(*s);
            let c = c.min(columns - s.0);
            mark(&mut taken, c, r, s);
            out[i] = (c, r);
        }
    }
    let free = |taken: &Vec<Vec<bool>>, c: usize, r: usize, (sc, sr): (usize, usize)| {
        (r..r + sr).all(|row| (c..c + sc).all(|col| !taken.get(row).is_some_and(|t| t[col])))
    };
    let mut cursor = 0usize; // row * columns + column
    for (i, (cell, s)) in items.iter().enumerate() {
        if cell.is_some() {
            continue;
        }
        let s = span(*s);
        loop {
            let (c, r) = (cursor % columns, cursor / columns);
            if c + s.0 <= columns && free(&taken, c, r, s) {
                mark(&mut taken, c, r, s);
                out[i] = (c, r);
                cursor += s.0;
                break;
            }
            cursor += 1;
        }
    }
    let rows = taken.len();
    (out, rows)
}

/// Sizes of `count` tracks: `natural` holds the biggest single-cell child
/// in each; `spanning` the (first, count, size) of children over several,
/// whose extra need is shared by the `Auto` tracks they cross. `room` is
/// the length the tracks and `gap`s may use (infinite: unlimited).
fn track_sizes(
    tracks: &[GridTrack],
    default: GridTrack,
    natural: &[f32],
    spanning: &[(usize, usize, f32)],
    gap: f32,
    room: f32,
) -> Vec<f32> {
    let count = natural.len();
    let track = |i: usize| tracks.get(i).copied().unwrap_or(default);
    let weighted = |i: usize| room.is_finite() && matches!(track(i), GridTrack::Weight(w) if w > 0.0);
    let mut sizes: Vec<f32> = (0..count)
        .map(|i| match track(i) {
            GridTrack::Fixed(px) => px,
            _ if weighted(i) => 0.0,
            _ => natural[i],
        })
        .collect();
    // Weighted tracks share what is left.
    let weights: f32 = (0..count)
        .filter(|&i| weighted(i))
        .map(|i| match track(i) {
            GridTrack::Weight(w) => w,
            _ => 0.0,
        })
        .sum();
    if weights > 0.0 {
        let used: f32 = sizes.iter().sum::<f32>() + gap * count.saturating_sub(1) as f32;
        let left = (room - used).max(0.0);
        for (i, size) in sizes.iter_mut().enumerate() {
            if let (true, GridTrack::Weight(w)) = (weighted(i), track(i)) {
                *size = left * w / weights;
            }
        }
    }
    // Children spanning several tracks: grow the Auto ones they cross.
    for &(first, n, need) in spanning {
        let range = first..(first + n).min(count);
        let have: f32 = sizes[range.clone()].iter().sum::<f32>() + gap * (n.saturating_sub(1)) as f32;
        let autos: Vec<usize> = range
            .filter(|&i| track(i) == GridTrack::Auto || (matches!(track(i), GridTrack::Weight(_)) && !weighted(i)))
            .collect();
        if need > have && !autos.is_empty() {
            let more = (need - have) / autos.len() as f32;
            for i in autos {
                sizes[i] += more;
            }
        }
    }
    sizes
}

impl Widget for Grid {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let max = constraints.max;
        self.0.spans.forget_removed(&self.0.children);
        self.0.cells.forget_removed(&self.0.children);
        let col_gap = self.0.spacing.get().unwrap_or(theme::current().spacing);
        let row_gap = self.0.row_spacing.get().unwrap_or(col_gap);
        let p = self.0.padding.get().unwrap_or(theme::current().padding);
        let inner = Size::new((max.w - 2.0 * p).max(0.0), (max.h - 2.0 * p).max(0.0));

        let mut kids: Vec<Box<dyn Widget>> = Vec::new();
        self.0.children.for_each(|child| kids.push(child.clone_box()));
        let count = kids.len();

        // How many columns, and how they are sized.
        let auto = self.0.auto_min.get();
        let (columns, column_tracks) = match auto {
            Some(min) if inner.w.is_finite() => {
                let n = (((inner.w + col_gap) / (min + col_gap)).floor() as usize).max(1);
                (n, vec![GridTrack::Weight(1.0); n])
            }
            Some(_) => (1, Vec::new()),
            None => {
                let n = self.0.columns.get();
                // A plain grid with fewer children than columns shrinks.
                let has_tracks = !self.0.column_tracks.borrow().is_empty();
                let spans = kids
                    .iter()
                    .any(|k| self.0.spans.get(k.as_ref()).is_some() || self.0.cells.get(k.as_ref()).is_some());
                let n = if has_tracks || spans { n } else { n.min(count.max(1)) };
                (n, self.0.column_tracks.borrow().clone())
            }
        };
        let items: Vec<_> = kids.iter().map(|k| (self.0.cells.get(k.as_ref()), self.span_of(k.as_ref()))).collect();
        let (cells, rows) = place(&items, columns);
        let spans: Vec<(usize, usize)> =
            items.iter().map(|(_, (c, r))| ((*c).clamp(1, columns), (*r).max(1))).collect();

        // Pass 1: column widths, from children's natural widths.
        let mut natural_w = vec![0.0f32; columns];
        let mut spanning_w = Vec::new();
        let mut measured = Vec::with_capacity(count);
        for (i, kid) in kids.iter().enumerate() {
            let s = kid.layout(text, origin, Constraints::loose(inner));
            measured.push(s);
            let ((c, _), (sc, _)) = (cells[i], spans[i]);
            if sc == 1 {
                natural_w[c] = natural_w[c].max(s.w);
            } else {
                spanning_w.push((c, sc, s.w));
            }
        }
        let default_column = if auto.is_some() { GridTrack::Weight(1.0) } else { self.0.default_column.get() };
        let widths = track_sizes(&column_tracks, default_column, &natural_w, &spanning_w, col_gap, inner.w);
        let xs = offsets(&widths, col_gap);
        let span_len = |sizes: &[f32], first: usize, n: usize, gap: f32| {
            let end = (first + n).min(sizes.len());
            sizes[first..end].iter().sum::<f32>() + gap * (end - first).saturating_sub(1) as f32
        };

        // Pass 2: row heights, measuring again at the column widths (text
        // that wraps gets taller in a narrower column).
        let mut natural_h = vec![0.0f32; rows];
        let mut spanning_h = Vec::new();
        for (i, kid) in kids.iter().enumerate() {
            let ((c, r), (sc, sr)) = (cells[i], spans[i]);
            let w = span_len(&widths, c, sc, col_gap);
            let s = if (w - measured[i].w).abs() > 0.01 {
                kid.layout(text, origin, Constraints::loose(Size::new(w, inner.h)))
            } else {
                measured[i]
            };
            if sr == 1 {
                natural_h[r] = natural_h[r].max(s.h);
            } else {
                spanning_h.push((r, sr, s.h));
            }
        }
        let heights = track_sizes(
            &self.0.row_tracks.borrow(),
            self.0.default_row.get(),
            &natural_h,
            &spanning_h,
            row_gap,
            inner.h,
        );
        let ys = offsets(&heights, row_gap);

        // Pass 3: place each child in its cell.
        let (h_align, v_align, fill) = (self.0.h_align.get(), self.0.v_align.get(), self.0.fill_cells.get());
        let mut rects = Vec::with_capacity(count);
        for (i, kid) in kids.iter().enumerate() {
            let ((c, r), (sc, sr)) = (cells[i], spans[i]);
            let cell = Rect::new(
                Point::new(origin.x + p + xs[c], origin.y + p + ys[r]),
                Size::new(span_len(&widths, c, sc, col_gap), span_len(&heights, r, sr, row_gap)),
            );
            rects.push(cell);
            let room = Size::new(cell.w, cell.h);
            let c = if fill { Constraints::tight(room) } else { Constraints::loose(room) };
            let s = kid.layout(text, cell.origin(), c);
            let (dx, dy) = (h_align.offset(cell.w, s.w), v_align.offset(cell.h, s.h));
            if dx != 0.0 || dy != 0.0 {
                kid.layout(text, Point::new(cell.x + dx, cell.y + dy), c);
            }
        }
        *self.0.cell_rects.borrow_mut() = rects;
        self.0.shape.set((columns, rows));

        // Weighted columns take all the width there is.
        let size =
            constraints.constrain(Size::new(total(&widths, col_gap) + 2.0 * p, total(&heights, row_gap) + 2.0 * p));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        if self.0.lines.get() {
            let t = theme::current();
            let color = self.0.line_color.get().unwrap_or(t.border);
            let col_gap = self.0.spacing.get().unwrap_or(t.spacing);
            let row_gap = self.0.row_spacing.get().unwrap_or(col_gap);
            for cell in self.0.cell_rects.borrow().iter() {
                let (dx, dy) = (col_gap / 2.0, row_gap / 2.0);
                let outer = Rect::new(
                    Point::new((cell.x - dx).floor(), (cell.y - dy).floor()),
                    Size::new((cell.w + col_gap).round(), (cell.h + row_gap).round()),
                );
                for edge in [
                    Rect::new(outer.origin(), Size::new(outer.w, 1.0)),
                    Rect::new(Point::new(outer.x, outer.y + outer.h - 1.0), Size::new(outer.w, 1.0)),
                    Rect::new(outer.origin(), Size::new(1.0, outer.h)),
                    Rect::new(Point::new(outer.x + outer.w - 1.0, outer.y), Size::new(1.0, outer.h)),
                ] {
                    canvas.fill_rect(edge, color);
                }
            }
        }
        self.0.children.paint(canvas, input);
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        self.0.children.click(press, release, out);
    }

    fn as_container(&self) -> Option<&dyn Container> {
        Some(self)
    }
}

impl Container for Grid {
    fn children(&self) -> &Children {
        &self.0.children
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_skips_taken_cells_and_wraps_spans() {
        // 3 columns: a 2-wide item, then two singles, then a 3-wide one.
        let items = [(None, (2, 1)), (None, (1, 1)), (None, (1, 1)), (None, (3, 1))];
        let (cells, rows) = place(&items, 3);
        assert_eq!(cells, vec![(0, 0), (2, 0), (0, 1), (0, 2)]);
        assert_eq!(rows, 3);

        // A fixed 2x2 block in the top-left; others flow around it.
        let items = [(None, (1, 1)), (Some((0, 0)), (2, 2)), (None, (1, 1)), (None, (1, 1))];
        let (cells, rows) = place(&items, 3);
        assert_eq!(cells, vec![(2, 0), (0, 0), (2, 1), (0, 2)]);
        assert_eq!(rows, 3);
    }

    #[test]
    fn weighted_tracks_share_the_rest() {
        let tracks = [GridTrack::Fixed(100.0), GridTrack::Weight(1.0), GridTrack::Weight(3.0)];
        let sizes = track_sizes(&tracks, GridTrack::Auto, &[10.0, 10.0, 10.0], &[], 10.0, 520.0);
        // 520 - 100 - 2 gaps = 400 left: 100 and 300.
        assert_eq!(sizes, vec![100.0, 100.0, 300.0]);
        // Unlimited room: weights act like Auto.
        let sizes = track_sizes(&tracks, GridTrack::Auto, &[10.0, 20.0, 30.0], &[], 10.0, f32::INFINITY);
        assert_eq!(sizes, vec![100.0, 20.0, 30.0]);
    }
}
