use std::cell::Cell;
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::theme;
use crate::ui::widget::{Constraints, Input, Widget, WidgetBase};
use crate::ui::widgets::Axis;

/// A thin line between groups of widgets: horizontal (`Separator::horizontal`,
/// for vertical stacks and menus) or vertical (`Separator::vertical`, for
/// toolbars). Drawn in the theme's `border` color unless given one.
///
/// ```ignore
/// let menu = Stack::vertical().width(Sizing::Fixed(160.0)).content_width(Sizing::Fill);
/// menu.add(&Button::new("Open"));
/// menu.add(&Separator::horizontal());
/// menu.add(&Button::new("Quit"));
/// ```
///
/// It takes all the length it is offered (the width of a horizontal one),
/// so in a stack that sizes itself to its children (`Sizing::Fit`) it makes
/// the stack as wide as it can be. Give the stack a size, or the separator
/// a `length`.
///
/// Cloning gives another handle to the same separator, not a copy.
#[derive(Clone)]
pub struct Separator(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    axis: Axis,
    thickness: Cell<f32>,
    /// Empty space on each side of the line, across it.
    margin: Cell<f32>,
    /// `None`: all the length offered.
    length: Cell<Option<f32>>,
    /// `None`: the theme's `border`.
    color: Cell<Option<Color>>,
}

impl Separator {
    /// A line running left to right.
    pub fn horizontal() -> Self {
        Self::new(Axis::Horizontal)
    }

    /// A line running top to bottom.
    pub fn vertical() -> Self {
        Self::new(Axis::Vertical)
    }

    pub fn new(axis: Axis) -> Self {
        Separator(Rc::new(Inner {
            base: WidgetBase::default(),
            axis,
            thickness: Cell::new(1.0),
            margin: Cell::new(4.0),
            length: Cell::new(None),
            color: Cell::new(None),
        }))
    }

    /// How thick the line is (default 1).
    pub fn thickness(self, thickness: f32) -> Self {
        self.0.thickness.set(thickness.max(0.0));
        self
    }

    /// Empty space on each side of the line (default 4), on top of the
    /// container's own spacing.
    pub fn margin(self, margin: f32) -> Self {
        self.0.margin.set(margin.max(0.0));
        self
    }

    /// A fixed length instead of all the room offered.
    pub fn length(self, length: f32) -> Self {
        self.0.length.set(Some(length.max(0.0)));
        self
    }

    pub fn color(self, color: Color) -> Self {
        self.0.color.set(Some(color));
        self
    }
}

impl Widget for Separator {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let across = self.0.thickness.get() + 2.0 * self.0.margin.get();
        let (min, max) = match self.0.axis {
            Axis::Horizontal => (constraints.min.w, constraints.max.w),
            Axis::Vertical => (constraints.min.h, constraints.max.h),
        };
        // Unlimited room (e.g. in a sideways `ScrollView`): as short as allowed.
        let length = self
            .0
            .length
            .get()
            .unwrap_or(if max.is_finite() { max } else { min });
        let size = constraints.constrain(match self.0.axis {
            Axis::Horizontal => Size::new(length, across),
            Axis::Vertical => Size::new(across, length),
        });
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, _input: &Input) {
        let r = self.rect();
        let t = self.0.thickness.get();
        let line = match self.0.axis {
            Axis::Horizontal => Rect::new(
                Point::new(r.x, r.y + (r.h - t) / 2.0),
                Size::new(r.w, t),
            ),
            Axis::Vertical => Rect::new(
                Point::new(r.x + (r.w - t) / 2.0, r.y),
                Size::new(t, r.h),
            ),
        };
        let color = self.0.color.get().unwrap_or(theme::current().border);
        canvas.fill_rect(line, color);
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;

    fn lay_out(root: &dyn Widget, w: f32, h: f32) -> Option<Size> {
        let text = Text::load_default().ok()?;
        Some(root.layout(&text, Point::ZERO, Constraints::loose(Size::new(w, h))))
    }

    #[test]
    fn horizontal_spans_a_menu_and_vertical_a_toolbar() {
        let menu = Stack::vertical()
            .width(Sizing::Fixed(160.0))
            .content_width(Sizing::Fill)
            .spacing(0.0);
        let line = Separator::horizontal().margin(3.0).thickness(2.0);
        menu.add(&Button::new("a"));
        menu.add(&line);
        if lay_out(&menu, 500.0, 500.0).is_none() {
            return;
        }
        assert_eq!(line.rect().w, 160.0);
        assert_eq!(line.rect().h, 8.0);

        let bar = Stack::horizontal().height(Sizing::Fixed(30.0)).spacing(0.0);
        let line = Separator::vertical();
        bar.add(&line);
        lay_out(&bar, 500.0, 500.0);
        assert_eq!((line.rect().w, line.rect().h), (9.0, 30.0));

        let short = Separator::horizontal().length(20.0);
        lay_out(&short, 500.0, 500.0);
        assert_eq!(short.rect().w, 20.0);
    }
}
