use std::cell::{Cell, RefCell};
use std::rc::Weak;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::container::{self, Children, Container};
use crate::ui::window::Window;

/// Pointer state the runtime tracks and hands to `paint`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    /// Current pointer position (logical px), if inside the window.
    pub mouse: Option<Point>,
    /// Where the left button went down, while it is held.
    pub pressed_at: Option<Point>,
}

/// Something to run after a click (e.g. a button's `on_click`).
/// Run later, once the runtime has let go of the widget tree.
pub type Action = Box<dyn FnOnce()>;

/// What every widget has: the container it is in, and where it was laid out.
#[derive(Default)]
pub struct WidgetBase {
    parent: RefCell<Weak<container::Inner>>,
    rect: Cell<Rect>,
}

impl WidgetBase {
    pub fn rect(&self) -> Rect {
        self.rect.get()
    }

    pub fn set_rect(&self, rect: Rect) {
        self.rect.set(rect);
    }

    pub(crate) fn set_parent(&self, parent: Weak<container::Inner>) {
        *self.parent.borrow_mut() = parent;
    }
}

/// Anything that can be put in a window or container.
pub trait Widget: WidgetClone {
    /// The shared part every widget has. Usually `&self.0.base`.
    fn base(&self) -> &WidgetBase;

    /// Size yourself within `max`, place children, remember your rect.
    fn layout(&self, text: &Text, origin: Point, max: Size) -> Size;

    /// Draw yourself using the rect computed in `layout`.
    fn paint(&self, canvas: &mut Canvas, input: &Input);

    /// A full click happened (press and release). Push an action if it was yours.
    fn click(&self, _press: Point, _release: Point, _out: &mut Vec<Action>) {}

    /// Containers return `Some(self)`.
    fn as_container(&self) -> Option<&dyn Container> {
        None
    }

    /// The children of the container this widget is in.
    ///
    /// Panics if the widget has not been added anywhere.
    fn parent(&self) -> Children {
        Children::from_weak(&self.base().parent.borrow()).expect("widget is not in a container")
    }

    /// The window this widget is in.
    ///
    /// Panics if the widget is not (yet) inside a window.
    fn window(&self) -> Window {
        Children::from_weak(&self.base().parent.borrow())
            .and_then(|parent| parent.window())
            .expect("widget is not in a window")
    }

    /// Where this widget was placed in the last layout.
    fn rect(&self) -> Rect {
        self.base().rect()
    }
}

/// Lets containers store their own copy of a widget handle.
/// Implemented automatically for every `Widget + Clone`.
pub trait WidgetClone {
    fn clone_box(&self) -> Box<dyn Widget>;
}

impl<T: Widget + Clone + 'static> WidgetClone for T {
    fn clone_box(&self) -> Box<dyn Widget> {
        Box::new(self.clone())
    }
}
