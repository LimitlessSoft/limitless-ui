use std::cell::Cell;
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::theme;
use crate::ui::container::{Children, Container};
use crate::ui::widget::{Action, Input, Widget, WidgetBase};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

/// Puts its children one after another: top to bottom (`Stack::vertical`)
/// or left to right (`Stack::horizontal`).
///
/// Cloning gives another handle to the same stack, not a copy.
#[derive(Clone)]
pub struct Stack(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    axis: Axis,
    children: Children,
    spacing: Cell<f32>,
    padding: Cell<f32>,
    background: Cell<Option<Color>>,
}

impl Stack {
    pub fn vertical() -> Self {
        Self::new(Axis::Vertical)
    }

    pub fn horizontal() -> Self {
        Self::new(Axis::Horizontal)
    }

    pub fn new(axis: Axis) -> Self {
        Stack(Rc::new(Inner {
            base: WidgetBase::default(),
            axis,
            children: Children::default(),
            spacing: Cell::new(0.0),
            padding: Cell::new(0.0),
            background: Cell::new(None),
        }))
    }

    /// Gap between children.
    pub fn spacing(self, spacing: f32) -> Self {
        self.0.spacing.set(spacing);
        self
    }

    /// Empty space around all children.
    pub fn padding(self, padding: f32) -> Self {
        self.0.padding.set(padding);
        self
    }

    pub fn background(self, color: Color) -> Self {
        self.0.background.set(Some(color));
        self
    }
}

impl Widget for Stack {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, max: Size) -> Size {
        let axis = self.0.axis;
        let spacing = self.0.spacing.get();
        let p = self.0.padding.get();
        let inner = Size::new((max.w - 2.0 * p).max(0.0), (max.h - 2.0 * p).max(0.0));
        let mut main = 0.0f32;
        let mut cross = 0.0f32;

        let mut first = true;
        self.0.children.for_each(|child| {
            if !first {
                main += spacing;
            }
            first = false;
            let (child_origin, remaining) = match axis {
                Axis::Vertical => (
                    Point::new(origin.x + p, origin.y + p + main),
                    Size::new(inner.w, (inner.h - main).max(0.0)),
                ),
                Axis::Horizontal => (
                    Point::new(origin.x + p + main, origin.y + p),
                    Size::new((inner.w - main).max(0.0), inner.h),
                ),
            };
            let s = child.layout(text, child_origin, remaining);
            match axis {
                Axis::Vertical => {
                    main += s.h;
                    cross = cross.max(s.w);
                }
                Axis::Horizontal => {
                    main += s.w;
                    cross = cross.max(s.h);
                }
            }
        });

        let size = match axis {
            Axis::Vertical => Size::new(cross + 2.0 * p, main + 2.0 * p),
            Axis::Horizontal => Size::new(main + 2.0 * p, cross + 2.0 * p),
        };
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        if let Some(bg) = self.0.background.get() {
            canvas.fill_rounded_rect(self.rect(), theme::RADIUS, bg);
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

impl Container for Stack {
    fn children(&self) -> &Children {
        &self.0.children
    }
}
