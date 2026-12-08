use std::cell::Cell;
use std::rc::Rc;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::container::{Children, Container};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Widget, WidgetBase};

/// Puts children left to right, and starts a new line when the next one
/// does not fit (like WinForms' `FlowLayoutPanel`).
///
/// Cloning gives another handle to the same flow, not a copy.
#[derive(Clone)]
pub struct Flow(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    children: Children,
    /// `None`: the theme's spacing.
    spacing: Cell<Option<f32>>,
    /// `None`: the theme's padding.
    padding: Cell<Option<f32>>,
}

impl Default for Flow {
    fn default() -> Self {
        Self::new()
    }
}

impl Flow {
    pub fn new() -> Self {
        Flow(Rc::new(Inner {
            base: WidgetBase::default(),
            children: Children::default(),
            spacing: Cell::new(None),
            padding: Cell::new(None),
        }))
    }

    /// Gap between children, and between lines.
    pub fn spacing(self, spacing: f32) -> Self {
        self.0.spacing.set(Some(spacing));
        self
    }

    /// Empty space around all children.
    pub fn padding(self, padding: f32) -> Self {
        self.0.padding.set(Some(padding));
        self
    }
}

impl Widget for Flow {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let max = constraints.max;
        let spacing = self.0.spacing.get().unwrap_or(theme::current().spacing);
        let p = self.0.padding.get().unwrap_or(theme::current().padding);
        let inner = Size::new((max.w - 2.0 * p).max(0.0), (max.h - 2.0 * p).max(0.0));

        // Position within the current line, relative to the padded corner.
        let (mut x, mut y) = (0.0f32, 0.0f32);
        let mut line_height = 0.0f32;
        let mut widest = 0.0f32;

        let place = |child: &dyn Widget, x: f32, y: f32| {
            let at = Point::new(origin.x + p + x, origin.y + p + y);
            // Offer a whole line's width and the full height, so a child keeps
            // its natural size (and wraps below) rather than shrinking to fit
            // the rest of a line or the space left below; lines that don't
            // fit overflow instead of being squashed onto each other.
            let room = inner;
            child.layout(text, at, Constraints::loose(room))
        };

        // First pass: break into lines. Each child's x, line and height,
        // and each line's top and height.
        let mut placed: Vec<(f32, usize, f32)> = Vec::new();
        let mut lines: Vec<(f32, f32)> = Vec::new();
        self.0.children.for_each(|child| {
            let mut s = place(child, x, y);
            // Doesn't fit and isn't alone on its line: move to the next line.
            if x > 0.0 && x + s.w > inner.w {
                lines.push((y, line_height));
                x = 0.0;
                y += line_height + spacing;
                line_height = 0.0;
                s = place(child, x, y);
            }
            placed.push((x, lines.len(), s.h));
            widest = widest.max(x + s.w);
            line_height = line_height.max(s.h);
            x += s.w + spacing;
        });
        lines.push((y, line_height));

        // Second pass: center each child vertically within its line, so a
        // taller child (a combo box next to switches) doesn't leave the
        // others hugging the top.
        let mut i = 0;
        self.0.children.for_each(|child| {
            let (cx, line, h) = placed[i];
            i += 1;
            let (top, height) = lines[line];
            let offset = ((height - h) / 2.0).round();
            if offset > 0.0 {
                place(child, cx, top + offset);
            }
        });

        let size = constraints.constrain(Size::new(widest + 2.0 * p, y + line_height + 2.0 * p));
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
