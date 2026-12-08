use std::cell::Cell;
use std::rc::Rc;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::container::{Children, Container};
use crate::ui::theme;
use crate::ui::widget::{Action, Align, Constraints, Input, Widget, WidgetBase};
use crate::ui::widgets::stack::{join, split};
use crate::ui::widgets::{Axis, Justify};

/// Puts children left to right, and starts a new line when the next one
/// does not fit (like WinForms' `FlowLayoutPanel`). `Flow::vertical` puts
/// them top to bottom instead, starting a new column at the bottom edge.
///
/// Each line can be spread out with `justify` (which makes the flow as
/// wide as the room it is given), and its children lined up across the
/// line with `align` (centered by default):
///
/// ```ignore
/// // Tags, centered under each other, with more room between lines.
/// let tags = Flow::new().justify(Justify::Center).line_spacing(12.0);
/// ```
///
/// `max_per_line` starts a new line after that many children even if more
/// would fit.
///
/// Cloning gives another handle to the same flow, not a copy.
#[derive(Clone)]
pub struct Flow(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    children: Children,
    /// Direction children are put in before wrapping.
    axis: Axis,
    /// `None`: the theme's spacing.
    spacing: Cell<Option<f32>>,
    /// Gap between lines; `None`: same as `spacing`.
    line_spacing: Cell<Option<f32>>,
    /// `None`: the theme's padding.
    padding: Cell<Option<f32>>,
    justify: Cell<Justify>,
    align: Cell<Align>,
    max_per_line: Cell<Option<usize>>,
}

impl Default for Flow {
    fn default() -> Self {
        Self::new()
    }
}

impl Flow {
    /// Left to right, wrapping down.
    pub fn new() -> Self {
        Self::with_axis(Axis::Horizontal)
    }

    /// Top to bottom, wrapping right. Needs a limited height to wrap.
    pub fn vertical() -> Self {
        Self::with_axis(Axis::Vertical)
    }

    fn with_axis(axis: Axis) -> Self {
        Flow(Rc::new(Inner {
            base: WidgetBase::default(),
            children: Children::default(),
            axis,
            spacing: Cell::new(None),
            line_spacing: Cell::new(None),
            padding: Cell::new(None),
            justify: Cell::new(Justify::Start),
            align: Cell::new(Align::Center),
            max_per_line: Cell::new(None),
        }))
    }

    /// Gap between children, and between lines.
    pub fn spacing(self, spacing: f32) -> Self {
        self.0.spacing.set(Some(spacing));
        self
    }

    /// Gap between lines only (`spacing` then sets the gap within a line).
    pub fn line_spacing(self, spacing: f32) -> Self {
        self.0.line_spacing.set(Some(spacing));
        self
    }

    /// Empty space around all children.
    pub fn padding(self, padding: f32) -> Self {
        self.0.padding.set(Some(padding));
        self
    }

    /// How each line's children are spread along it (default
    /// `Justify::Start`). Anything else makes the flow take all the width
    /// (height, for a vertical flow) it is offered.
    pub fn justify(self, justify: Justify) -> Self {
        self.0.justify.set(justify);
        self
    }

    /// Where children smaller than their line sit across it (default
    /// `Align::Center`: vertically centered in a left-to-right flow).
    pub fn align(self, align: Align) -> Self {
        self.0.align.set(align);
        self
    }

    /// Start a new line after `count` children (at least 1), even if
    /// more would fit.
    pub fn max_per_line(self, count: usize) -> Self {
        self.0.max_per_line.set(Some(count.max(1)));
        self
    }
}

impl Widget for Flow {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let axis = self.0.axis;
        let max = constraints.max;
        let spacing = self.0.spacing.get().unwrap_or(theme::current().spacing);
        let line_gap = self.0.line_spacing.get().unwrap_or(spacing);
        let p = self.0.padding.get().unwrap_or(theme::current().padding);
        let inner = Size::new((max.w - 2.0 * p).max(0.0), (max.h - 2.0 * p).max(0.0));
        let (room_main, _) = split(axis, inner);
        let limit = self.0.max_per_line.get().unwrap_or(usize::MAX);

        // Position within the current line, relative to the padded corner.
        let (mut x, mut y) = (0.0f32, 0.0f32);
        let mut line_height = 0.0f32;
        let mut widest = 0.0f32;
        let mut in_line = 0usize;

        let place = |child: &dyn Widget, main: f32, cross: f32| {
            let offset = join(axis, main, cross);
            let at = Point::new(origin.x + p + offset.w, origin.y + p + offset.h);
            // Offer a whole line's width and the full height, so a child keeps
            // its natural size (and wraps below) rather than shrinking to fit
            // the rest of a line or the space left below; lines that don't
            // fit overflow instead of being squashed onto each other.
            split(axis, child.layout(text, at, Constraints::loose(inner)))
        };

        // First pass: break into lines. Each child's position along its
        // line, its line and its size; and each line's start across, its
        // thickness, how much of it is used and how many children it has.
        let mut placed: Vec<(f32, usize, f32, f32)> = Vec::new();
        let mut lines: Vec<(f32, f32, f32, usize)> = Vec::new();
        self.0.children.for_each(|child| {
            let mut s = place(child, x, y);
            // Doesn't fit (or the line is full) and isn't alone on its line:
            // move to the next line.
            if in_line > 0 && (x + s.0 > room_main || in_line >= limit) {
                lines.push((y, line_height, x - spacing, in_line));
                x = 0.0;
                y += line_height + line_gap;
                line_height = 0.0;
                in_line = 0;
                s = place(child, x, y);
            }
            placed.push((x, lines.len(), s.0, s.1));
            widest = widest.max(x + s.0);
            line_height = line_height.max(s.1);
            x += s.0 + spacing;
            in_line += 1;
        });
        lines.push((y, line_height, (x - spacing).max(0.0), in_line));

        let justify = self.0.justify.get();
        let main_size = if justify != Justify::Start && room_main.is_finite() {
            room_main
        } else {
            widest
        };

        // Second pass: spread each line, and line its children up across
        // it, so a taller child (a combo box next to switches) doesn't
        // leave the others hugging the top.
        let align = self.0.align.get();
        let mut index_in_line = 0usize;
        let mut last_line = usize::MAX;
        let mut i = 0;
        self.0.children.for_each(|child| {
            let (cx, line, _, h) = placed[i];
            i += 1;
            if line != last_line {
                last_line = line;
                index_in_line = 0;
            }
            let (top, height, used, count) = lines[line];
            let (lead, extra) = justify.distribute(main_size, used, count);
            let main = cx + lead + extra * index_in_line as f32;
            let cross = top + align.offset(height, h).round();
            index_in_line += 1;
            if main != cx || cross != top {
                place(child, main, cross);
            }
        });

        let size = constraints.constrain(join(
            axis,
            main_size + 2.0 * p,
            y + line_height + 2.0 * p,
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

impl Container for Flow {
    fn children(&self) -> &Children {
        &self.0.children
    }
}
