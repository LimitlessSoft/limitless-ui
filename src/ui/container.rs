//! Containers: widgets that hold other widgets.
//!
//! To make a container, put a `Children` in it, implement `Container`
//! (just `children()`), and return `Some(self)` from `Widget::as_container`.
//! `add`, `count` and `clear` then come for free.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::base::geometry::Point;
use crate::render::canvas::Canvas;
use crate::ui::widget::{Action, Input, Widget};
use crate::ui::window::{Window, WindowRef};

/// Anything widgets can be added to (like `IContainer`).
pub trait Container: Widget {
    /// Where the children are stored. The only method to implement.
    fn children(&self) -> &Children;

    /// Add a widget at the end.
    fn add(&self, widget: &dyn Widget) {
        self.children().add(widget);
    }

    /// Number of children.
    fn count(&self) -> usize {
        self.children().count()
    }

    /// Remove all children.
    fn clear(&self) {
        self.children().clear();
    }
}

/// The child list every container embeds. Also what `widget.parent()`
/// returns: the list the widget is in.
///
/// Cloning gives another handle to the same list, not a copy.
#[derive(Clone, Default)]
pub struct Children(Rc<Inner>);

#[derive(Default)]
pub(crate) struct Inner {
    list: RefCell<Vec<Box<dyn Widget>>>,
    /// The list the owning container is in; empty for a window's root.
    parent: RefCell<Weak<Inner>>,
    /// Set only on a window's root list.
    window: RefCell<WindowRef>,
}

impl Children {
    /// Add a widget at the end.
    pub fn add(&self, widget: &dyn Widget) {
        let me = Rc::downgrade(&self.0);
        widget.base().set_parent(me.clone());
        if let Some(container) = widget.as_container() {
            *container.children().0.parent.borrow_mut() = me;
        }
        self.0.list.borrow_mut().push(widget.clone_box());
    }

    pub fn count(&self) -> usize {
        self.0.list.borrow().len()
    }

    pub fn clear(&self) {
        self.0.list.borrow_mut().clear();
    }

    /// Run `f` on each child in order.
    pub fn for_each(&self, mut f: impl FnMut(&dyn Widget)) {
        for child in self.0.list.borrow().iter() {
            f(child.as_ref());
        }
    }

    /// Paint every child.
    pub fn paint(&self, canvas: &mut Canvas, input: &Input) {
        self.for_each(|child| child.paint(canvas, input));
    }

    /// Pass a click to every child.
    pub fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        self.for_each(|child| child.click(press, release, out));
    }

    /// The window this list is in, walking up through parent containers.
    pub fn window(&self) -> Option<Window> {
        if let Some(window) = self.0.window.borrow().get() {
            return Some(window);
        }
        Children::from_weak(&self.0.parent.borrow())?.window()
    }

    pub(crate) fn from_weak(weak: &Weak<Inner>) -> Option<Children> {
        weak.upgrade().map(Children)
    }

    pub(crate) fn set_window(&self, window: WindowRef) {
        *self.0.window.borrow_mut() = window;
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;

    #[test]
    fn widget_finds_parent_and_window_through_nested_containers() {
        let window = Window::new("test");
        let list = Stack::vertical();
        let button = Button::new("a");

        // Button goes into the stack before the stack is in the window.
        list.add(&button);
        window.add(&list);

        assert_eq!(button.parent().count(), 1);
        assert_eq!(window.count(), 1);
        button.window().close();
        assert!(window.close_requested());

        // A widget added through `parent()` lands in the same stack.
        button.parent().add(&Button::new("b"));
        assert_eq!(list.count(), 2);
    }
}
