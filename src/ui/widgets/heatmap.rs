use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::chart_kit;
use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::AccessNode;
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Sizing, Widget, WidgetBase};

use super::chart_kit::{mix, paint_tip, pick_size, plain_format, rect, small_font, text_on, Format, PAD};

/// Size used for `Sizing::Fit`, or when the parent offers unlimited room.
const NATURAL: Size = Size::new(440.0, 260.0);
/// Space between cells.
const GAP: f32 = 2.0;
/// Space between the row labels and the cells.
const LABEL_GAP: f32 = 8.0;
/// Height of the color scale bar under the cells.
const SCALE_H: f32 = 8.0;

type ClickFn = Box<dyn FnMut(&Heatmap, usize, usize, f32)>;

/// A grid of cells colored by value: rows down the side, columns along
/// the bottom, e.g. activity per weekday and hour. Missing values
/// (`f32::NAN`) are left blank. A color scale under the grid shows which
/// color means what; hovering a cell shows its value.
///
/// ```ignore
/// let map = Heatmap::new()
///     .rows(["Mon", "Tue", "Wed"])
///     .columns(["9h", "12h", "15h", "18h"])
///     .values(vec![
///         vec![3.0, 8.0, 6.0, 2.0],
///         vec![4.0, 9.0, 7.0, 1.0],
///         vec![2.0, 6.0, 9.0, 3.0],
///     ]);
/// map.on_click(|_, row, col, v| println!("{row},{col}: {v}"));
/// ```
///
/// Colors run from `low` to `high` (default: the surface to the theme
/// accent); `.colors(..)` and `.range(..)` change them. Width and height:
/// `Sizing::Fill` (default), `Sizing::Fixed(px)`, or `Sizing::Fit` (440 x 260).
///
/// Cloning gives another handle to the same heatmap, not a copy.
#[derive(Clone)]
pub struct Heatmap(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    rows: RefCell<Vec<String>>,
    columns: RefCell<Vec<String>>,
    values: RefCell<Vec<Vec<f32>>>,
    colors: Cell<Option<(Color, Color)>>,
    range: Cell<Option<(f32, f32)>>,
    show_values: Cell<bool>,
    legend: Cell<bool>,
    format: RefCell<Format>,
    width: Cell<Sizing>,
    height: Cell<Sizing>,
    on_click: RefCell<Option<ClickFn>>,
    last: RefCell<Option<Frame>>,
}

impl Default for Heatmap {
    fn default() -> Self {
        Self::new()
    }
}

/// Where the cells go.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Frame {
    /// The area of all cells.
    grid: Rect,
    rows: usize,
    cols: usize,
    lo: f32,
    hi: f32,
    /// Top of the color scale, if shown.
    scale_y: Option<f32>,
}

impl Frame {
    fn cell(&self, row: usize, col: usize) -> Rect {
        let (w, h) = (self.grid.w / self.cols.max(1) as f32, self.grid.h / self.rows.max(1) as f32);
        rect(self.grid.x + w * col as f32, self.grid.y + h * row as f32, w - GAP, h - GAP)
    }

    /// `(row, column)` of the cell at `p`.
    fn cell_at(&self, p: Point) -> Option<(usize, usize)> {
        if self.rows == 0 || self.cols == 0 || !self.grid.contains(p) {
            return None;
        }
        let col = ((p.x - self.grid.x) / (self.grid.w / self.cols as f32)) as usize;
        let row = ((p.y - self.grid.y) / (self.grid.h / self.rows as f32)) as usize;
        Some((row.min(self.rows - 1), col.min(self.cols - 1)))
    }

    /// Where `v` falls between the ends, 0..=1.
    fn t(&self, v: f32) -> f32 {
        ((v - self.lo) / (self.hi - self.lo).max(1e-6)).clamp(0.0, 1.0)
    }
}

impl Heatmap {
    pub fn new() -> Self {
        Heatmap(Rc::new(Inner {
            base: WidgetBase::default(),
            rows: RefCell::new(Vec::new()),
            columns: RefCell::new(Vec::new()),
            values: RefCell::new(Vec::new()),
            colors: Cell::new(None),
            range: Cell::new(None),
            show_values: Cell::new(false),
            legend: Cell::new(true),
            format: RefCell::new(plain_format()),
            width: Cell::new(Sizing::Fill),
            height: Cell::new(Sizing::Fill),
            on_click: RefCell::new(None),
            last: RefCell::new(None),
        }))
    }

    pub fn width(self, sizing: Sizing) -> Self {
        self.0.width.set(sizing);
        self
    }

    pub fn height(self, sizing: Sizing) -> Self {
        self.0.height.set(sizing);
        self
    }

    /// Names of the rows, top to bottom.
    pub fn rows<S: Into<String>>(self, rows: impl IntoIterator<Item = S>) -> Self {
        *self.0.rows.borrow_mut() = rows.into_iter().map(Into::into).collect();
        self
    }

    /// Names of the columns, left to right.
    pub fn columns<S: Into<String>>(self, columns: impl IntoIterator<Item = S>) -> Self {
        *self.0.columns.borrow_mut() = columns.into_iter().map(Into::into).collect();
        self
    }

    /// The values, one inner list per row.
    pub fn values(self, values: Vec<Vec<f32>>) -> Self {
        self.set_values(values);
        self
    }

    /// Colors of the lowest and highest values; values between blend.
    pub fn colors(self, low: Color, high: Color) -> Self {
        self.0.colors.set(Some((low, high)));
        self
    }

    /// The values the colors run between (default: the data's smallest
    /// and largest). Values outside take the end colors.
    pub fn range(self, min: f32, max: f32) -> Self {
        self.0.range.set(Some((min.min(max), max.max(min))));
        self
    }

    /// Write each value in its cell, when it fits (default false).
    pub fn show_values(self, show: bool) -> Self {
        self.0.show_values.set(show);
        self
    }

    /// Show the color scale under the cells (default true).
    pub fn legend(self, show: bool) -> Self {
        self.0.legend.set(show);
        self
    }

    /// How values are written, e.g. `|v| format!("{v:.0}%")`.
    pub fn format(self, f: impl Fn(f32) -> String + 'static) -> Self {
        *self.0.format.borrow_mut() = Rc::new(f);
        self
    }

    /// What to do when a cell is clicked. The function gets this heatmap,
    /// the cell's row and column, and its value.
    pub fn on_click(&self, f: impl FnMut(&Heatmap, usize, usize, f32) + 'static) {
        *self.0.on_click.borrow_mut() = Some(Box::new(f));
    }

    pub fn set_values(&self, values: Vec<Vec<f32>>) {
        *self.0.values.borrow_mut() = values;
    }

    /// Change one cell, e.g. for live data.
    pub fn set_value(&self, row: usize, col: usize, value: f32) {
        let mut values = self.0.values.borrow_mut();
        if values.len() <= row {
            values.resize(row + 1, Vec::new());
        }
        let r = &mut values[row];
        if r.len() <= col {
            r.resize(col + 1, f32::NAN);
        }
        r[col] = value;
    }

    /// The value at `row`, `col` (`NAN` if there is none).
    pub fn value(&self, row: usize, col: usize) -> f32 {
        self.0.values.borrow().get(row).and_then(|r| r.get(col)).copied().unwrap_or(f32::NAN)
    }

    fn row_name(&self, i: usize) -> String {
        self.0.rows.borrow().get(i).cloned().unwrap_or_default()
    }

    fn column_name(&self, i: usize) -> String {
        self.0.columns.borrow().get(i).cloned().unwrap_or_default()
    }

    fn color_ends(&self) -> (Color, Color) {
        self.0.colors.get().unwrap_or_else(|| {
            let theme = theme::current();
            (mix(theme.surface, theme.accent, 0.08), theme.accent)
        })
    }

    /// Smallest and largest finite value.
    fn extent(&self) -> (f32, f32) {
        if let Some(r) = self.0.range.get() {
            return r;
        }
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for &v in self.0.values.borrow().iter().flatten().filter(|v| v.is_finite()) {
            lo = lo.min(v);
            hi = hi.max(v);
        }
        if lo.is_finite() {
            (lo, hi)
        } else {
            (0.0, 1.0)
        }
    }

    fn frame(&self, text: &Text) -> Frame {
        let r = self.rect();
        let font = small_font();
        let lh = text.line_height(font);
        let values = self.0.values.borrow();
        let rows = values.len().max(self.0.rows.borrow().len());
        let cols = values.iter().map(Vec::len).max().unwrap_or(0).max(self.0.columns.borrow().len());
        let label_w = self.0.rows.borrow().iter().map(|n| text.measure(n, font).w).fold(0.0, f32::max);
        let left = r.x + PAD + if label_w > 0.0 { label_w + LABEL_GAP } else { 0.0 };
        let has_cols = !self.0.columns.borrow().is_empty();
        let legend = self.0.legend.get();
        let bottom =
            r.y + r.h - PAD - if has_cols { lh + 4.0 } else { 0.0 } - if legend { SCALE_H + lh + 10.0 } else { 0.0 };
        let grid = rect(left, r.y + PAD, (r.x + r.w - PAD - left + GAP).max(1.0), (bottom - r.y - PAD + GAP).max(1.0));
        let (lo, hi) = self.extent();
        Frame { grid, rows, cols, lo, hi, scale_y: legend.then_some(r.y + r.h - PAD - SCALE_H - lh - 2.0) }
    }

    fn fire_click(&self, row: usize, col: usize) {
        let Some(mut f) = self.0.on_click.borrow_mut().take() else { return };
        f(self, row, col, self.value(row, col));
        let mut slot = self.0.on_click.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }

    fn paint_scale(&self, canvas: &mut Canvas, f: &Frame) {
        let Some(y) = f.scale_y else { return };
        let theme = theme::current();
        let (low, high) = self.color_ends();
        let text = canvas.text();
        let font = small_font();
        let w = f.grid.w.min(220.0);
        let x = f.grid.x + f.grid.w - GAP - w;
        // One thin column per pixel, blending along the bar.
        let steps = w.max(1.0) as usize;
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            canvas.fill_rect(rect(x + k as f32, y, 1.0, SCALE_H), mix(low, high, t));
        }
        let format = self.0.format.borrow().clone();
        let (a, b) = (format(f.lo), format(f.hi));
        let ty = y + SCALE_H + 2.0;
        canvas.draw_text(&a, Point::new(x, ty), font, theme.text_dim);
        let bw = text.measure(&b, font).w;
        canvas.draw_text(&b, Point::new(x + w - bw, ty), font, theme.text_dim);
    }
}

impl Widget for Heatmap {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let format = self.0.format.borrow();
        let mut lines = Vec::new();
        for (i, row) in self.0.values.borrow().iter().enumerate() {
            let name = self.row_name(i);
            let name = if name.is_empty() { format!("Row {}", i + 1) } else { name };
            lines.push(chart_kit::access_values(&name, row, &|v| format(v)));
        }
        Some(chart_kit::access_chart("Heatmap", lines))
    }

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let size = pick_size(self.0.width.get(), self.0.height.get(), constraints, NATURAL);
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let theme = theme::current();
        let f = self.frame(canvas.text());
        *self.0.last.borrow_mut() = Some(f);
        let hovered = input.mouse.and_then(|m| f.cell_at(m));
        let (low, high) = self.color_ends();
        let format = self.0.format.borrow().clone();
        let font = small_font();
        let text = canvas.text();
        let lh = text.line_height(font);
        canvas.with_clip(self.rect(), |canvas| {
            for row in 0..f.rows {
                for col in 0..f.cols {
                    let cell = f.cell(row, col);
                    let v = self.value(row, col);
                    if !v.is_finite() {
                        canvas.fill_rounded_rect(cell, 2.0, theme.border);
                        continue;
                    }
                    let color = mix(low, high, f.t(v));
                    if hovered == Some((row, col)) {
                        canvas.fill_rounded_rect(
                            rect(cell.x - 1.5, cell.y - 1.5, cell.w + 3.0, cell.h + 3.0),
                            3.0,
                            theme.text,
                        );
                    }
                    canvas.fill_rounded_rect(cell, 2.0, color);
                    if self.0.show_values.get() {
                        let label = format(v);
                        let w = text.measure(&label, font).w;
                        if w + 4.0 <= cell.w && lh <= cell.h {
                            let at = Point::new(cell.x + (cell.w - w) / 2.0, cell.y + (cell.h - lh) / 2.0);
                            canvas.draw_text(&label, at, font, text_on(color));
                        }
                    }
                }
            }
            // Row names down the left, column names along the bottom
            // (skipping some when they would overlap).
            let row_h = f.grid.h / f.rows.max(1) as f32;
            let every_row = ((lh + 2.0) / row_h).ceil().max(1.0) as usize;
            for row in (0..f.rows).step_by(every_row) {
                let name = self.row_name(row);
                let w = text.measure(&name, font).w;
                let y = f.grid.y + row_h * row as f32 + (row_h - GAP - lh) / 2.0;
                let c = if hovered.is_some_and(|h| h.0 == row) { theme.text } else { theme.text_dim };
                canvas.draw_text(&name, Point::new(f.grid.x - LABEL_GAP - w, y), font, c);
            }
            let col_w = f.grid.w / f.cols.max(1) as f32;
            let widest = (0..f.cols).map(|c| text.measure(&self.column_name(c), font).w).fold(0.0, f32::max);
            let every_col = ((widest + 6.0) / col_w).ceil().max(1.0) as usize;
            for col in (0..f.cols).step_by(every_col) {
                let name = self.column_name(col);
                let w = text.measure(&name, font).w;
                let x = f.grid.x + col_w * col as f32 + (col_w - GAP - w) / 2.0;
                let c = if hovered.is_some_and(|h| h.1 == col) { theme.text } else { theme.text_dim };
                canvas.draw_text(&name, Point::new(x, f.grid.y + f.grid.h + 2.0), font, c);
            }
            self.paint_scale(canvas, &f);
            if let (Some((row, col)), Some(mouse)) = (hovered, input.mouse) {
                let v = self.value(row, col);
                let title = [self.row_name(row), self.column_name(col)]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ");
                let value = if v.is_finite() { format(v) } else { "no value".into() };
                let mut rows = Vec::new();
                if !title.is_empty() {
                    rows.push((None, title));
                }
                rows.push((v.is_finite().then(|| mix(low, high, f.t(v))), value));
                paint_tip(canvas, self.rect(), mouse, &rows);
            }
        });
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        if self.0.on_click.borrow().is_none() {
            return;
        }
        let Some(f) = *self.0.last.borrow() else { return };
        if let (Some(cell), true) = (f.cell_at(release), f.cell_at(press) == f.cell_at(release)) {
            let map = self.clone();
            out.push(Box::new(move || map.fire_click(cell.0, cell.1)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_are_found_by_position() {
        let f = Frame { grid: rect(0.0, 0.0, 100.0, 50.0), rows: 2, cols: 4, lo: 0.0, hi: 10.0, scale_y: None };
        assert_eq!(f.cell_at(Point::new(30.0, 30.0)), Some((1, 1)));
        assert_eq!(f.cell_at(Point::new(130.0, 30.0)), None);
        assert_eq!(f.cell(1, 1), rect(25.0, 25.0, 25.0 - GAP, 25.0 - GAP));
        assert_eq!(f.t(5.0), 0.5);
        assert_eq!(f.t(50.0), 1.0);
    }

    #[test]
    fn set_value_grows_the_grid() {
        let map = Heatmap::new().values(vec![vec![1.0]]);
        map.set_value(2, 1, 7.0);
        assert_eq!(map.value(2, 1), 7.0);
        assert!(map.value(2, 0).is_nan());
        assert_eq!(map.extent(), (1.0, 7.0));
    }
}
