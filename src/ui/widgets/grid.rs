use std::cell::Cell;
use std::rc::Rc;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::container::{Children, Container};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Widget, WidgetBase};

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
/// Cloning gives another handle to the same grid, not a copy.
#[derive(Clone)]
pub struct Grid(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    children: Children,
    columns: usize,
    /// `None`: the theme's spacing.
    spacing: Cell<Option<f32>>,
    /// `None`: the theme's padding.
    padding: Cell<Option<f32>>,
}

impl Grid {
    /// A grid with `columns` columns (at least 1).
    pub fn new(columns: usize) -> Self {
        Grid(Rc::new(Inner {
            base: WidgetBase::default(),
            children: Children::default(),
            columns: columns.max(1),
            spacing: Cell::new(None),
            padding: Cell::new(None),
        }))
    }

    /// Gap between cells, both across and down.
    pub fn spacing(self, spacing: f32) -> Self {
        self.0.spacing.set(Some(spacing));
        self
    }

    /// Empty space around all cells.
    pub fn padding(self, padding: f32) -> Self {
        self.0.padding.set(Some(padding));
        self
    }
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

impl Widget for Grid {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let max = constraints.max;
        let spacing = self.0.spacing.get().unwrap_or(theme::current().spacing);
        let p = self.0.padding.get().unwrap_or(theme::current().padding);
        let inner = Size::new((max.w - 2.0 * p).max(0.0), (max.h - 2.0 * p).max(0.0));
        let count = self.0.children.visible_count();
        let columns = self.0.columns.min(count.max(1));
        let rows = count.div_ceil(columns);

        // Pass 1: measure every child to find column widths and row heights.
        let mut widths = vec![0.0f32; columns];
        let mut heights = vec![0.0f32; rows];
        let mut i = 0;
        self.0.children.for_each(|child| {
            let s = child.layout(text, origin, Constraints::loose(inner));
            widths[i % columns] = widths[i % columns].max(s.w);
            heights[i / columns] = heights[i / columns].max(s.h);
            i += 1;
        });

        // Pass 2: place each child in its cell.
        let xs = offsets(&widths, spacing);
        let ys = offsets(&heights, spacing);
        let mut i = 0;
        self.0.children.for_each(|child| {
            let (c, r) = (i % columns, i / columns);
            let at = Point::new(origin.x + p + xs[c], origin.y + p + ys[r]);
            child.layout(
                text,
                at,
                Constraints::loose(Size::new(widths[c], heights[r])),
            );
            i += 1;
        });

        let size = constraints.constrain(Size::new(
            total(&widths, spacing) + 2.0 * p,
            total(&heights, spacing) + 2.0 * p,
        ));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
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
