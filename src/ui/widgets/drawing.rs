use std::rc::Rc;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessNode, AccessRole};
use crate::ui::widget::{Constraints, Input, Widget, WidgetBase};

type DrawFn = dyn Fn(&mut Canvas, Rect);

/// A picture you draw yourself, in code: a logo, a diagram, an
/// illustration. It stays sharp at any scale, unlike an `Image`.
///
/// ```ignore
/// let light = Drawing::new(24.0, 60.0, |canvas, area| {
///     canvas.fill_rounded_rect(area, 6.0, Color::rgb(0x2A2C33));
///     let middle = Point::new(area.x + area.w / 2.0, area.y + 14.0);
///     canvas.fill_circle(middle, 7.0, Color::rgb(0xF85149));
/// });
/// ```
///
/// The function runs whenever the widget is painted, and gets the rect the
/// widget has in the window; nothing it draws outside that shows. To put
/// widgets on top of it, add both to a `Panel`. For something the user can
/// click or type in, implement `Widget` instead.
///
/// Cloning gives another handle to the same drawing, not a copy.
#[derive(Clone)]
pub struct Drawing(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    size: Size,
    draw: Box<DrawFn>,
}

impl Drawing {
    /// A drawing of this size, made by `draw`.
    pub fn new(width: f32, height: f32, draw: impl Fn(&mut Canvas, Rect) + 'static) -> Self {
        Drawing(Rc::new(Inner {
            base: WidgetBase::default(),
            size: Size::new(width.max(0.0), height.max(0.0)),
            draw: Box::new(draw),
        }))
    }
}

impl Widget for Drawing {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    /// Only you know what it shows: see `accessible_name`.
    fn access_node(&self) -> Option<AccessNode> {
        Some(AccessNode::new(AccessRole::Image))
    }

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let size = constraints.constrain(self.0.size);
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, _input: &Input) {
        let r = self.rect();
        canvas.with_clip(r, |canvas| (self.0.draw)(canvas, r));
    }
}
