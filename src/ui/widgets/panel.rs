use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::container::{Children, Container};
use crate::ui::widget::{Action, Input, Widget, WidgetBase};

/// The simplest container: puts each child at the x/y you give it
/// (0,0 if you use plain `add`), and fills the space it is given.
/// Every window has one.
///
/// The positions belong to the panel, not to the widgets.
///
/// Cloning gives another handle to the same panel, not a copy.
#[derive(Clone, Default)]
pub struct Panel(Rc<Inner>);

#[derive(Default)]
struct Inner {
    base: WidgetBase,
    children: Children,
    /// Child position relative to the panel's top-left corner.
    positions: RefCell<HashMap<WidgetId, Point>>,
}

/// Identifies a widget by the address of its `WidgetBase`, which every
/// handle to that widget shares.
type WidgetId = *const WidgetBase;

fn id_of(widget: &dyn Widget) -> WidgetId {
    widget.base()
}

impl Panel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a widget at `x`, `y` (relative to the panel's top-left corner).
    pub fn add_at(&self, widget: &dyn Widget, x: f32, y: f32) {
        self.add(widget);
        self.move_to(widget, x, y);
    }

    /// Move a widget that is already in this panel.
    pub fn move_to(&self, widget: &dyn Widget, x: f32, y: f32) {
        self.0
            .positions
            .borrow_mut()
            .insert(id_of(widget), Point::new(x, y));
    }

    /// Where a widget sits in this panel (0,0 if never moved).
    pub fn position_of(&self, widget: &dyn Widget) -> Point {
        self.0
            .positions
            .borrow()
            .get(&id_of(widget))
            .copied()
            .unwrap_or(Point::ZERO)
    }
}

impl Widget for Panel {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, max: Size) -> Size {
        let mut positions = self.0.positions.borrow_mut();
        let mut present = Vec::new();
        self.0.children.for_each(|child| {
            let id = id_of(child);
            present.push(id);
            let p = positions.get(&id).copied().unwrap_or(Point::ZERO);
            let child_origin = Point::new(origin.x + p.x, origin.y + p.y);
            let room = Size::new((max.w - p.x).max(0.0), (max.h - p.y).max(0.0));
            child.layout(text, child_origin, room);
        });
        // Forget positions of removed widgets, so a new widget that happens
        // to reuse the same memory does not inherit one.
        positions.retain(|id, _| present.contains(id));

        self.0.base.set_rect(Rect::new(origin, max));
        max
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

impl Container for Panel {
    fn children(&self) -> &Children {
        &self.0.children
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;

    #[test]
    fn positions_follow_the_widget_not_the_handle() {
        let panel = Panel::new();
        let button = Button::new("a");
        panel.add_at(&button, 10.0, 20.0);

        // Another handle to the same button finds the same position.
        let same = button.clone();
        assert_eq!(panel.position_of(&same), Point::new(10.0, 20.0));

        panel.move_to(&same, 5.0, 6.0);
        assert_eq!(panel.position_of(&button), Point::new(5.0, 6.0));

        // A different widget is unaffected.
        assert_eq!(panel.position_of(&Button::new("b")), Point::ZERO);
    }
}
