//! Containers: widgets that hold other widgets.
//!
//! To make a container, put a `Children` in it, implement `Container`
//! (just `children()`), and return `Some(self)` from `Widget::as_container`.
//! `add`, `remove`, `count` and `clear` then come for free.
//!
//! Hidden children (`widget.set_visible(false)`) are skipped by `for_each`
//! and everything built on it (paint, click, ...), so containers lay out,
//! draw and hit-test only the visible ones without any extra work.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use crate::base::geometry::Point;
use crate::render::canvas::Canvas;
use crate::ui::widget::{Action, Cursor, DragFn, Input, Widget, WidgetBase};
use crate::ui::window::{Window, WindowRef};

/// Anything widgets can be added to (like `IContainer`).
pub trait Container: Widget {
    /// Where the children are stored. The only method to implement.
    fn children(&self) -> &Children;

    /// Add a widget at the end.
    fn add(&self, widget: &dyn Widget) {
        self.children().add(widget);
    }

    /// Take `widget` out of this container. Returns false if it was not in it.
    fn remove(&self, widget: &dyn Widget) -> bool {
        self.children().remove(widget)
    }

    /// Number of children, hidden ones included.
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

    /// Put a widget at `index` (clamped to the end), hidden children counted.
    pub fn insert(&self, index: usize, widget: &dyn Widget) {
        let me = Rc::downgrade(&self.0);
        widget.base().set_parent(me.clone());
        if let Some(container) = widget.as_container() {
            *container.children().0.parent.borrow_mut() = me;
        }
        let mut list = self.0.list.borrow_mut();
        let index = index.min(list.len());
        list.insert(index, widget.clone_box());
    }

    /// Where `widget` is in the list, hidden children counted.
    pub fn index_of(&self, widget: &dyn Widget) -> Option<usize> {
        let target = id_of(widget);
        self.0.list.borrow().iter().position(|c| id_of(c.as_ref()) == target)
    }

    /// Whether this list is `other` or sits inside it (through containers).
    pub fn is_within(&self, other: &Children) -> bool {
        if Rc::ptr_eq(&self.0, &other.0) {
            return true;
        }
        Children::from_weak(&self.0.parent.borrow()).is_some_and(|p| p.is_within(other))
    }

    /// Take `widget` out of the list. Returns false if it was not in it.
    pub fn remove(&self, widget: &dyn Widget) -> bool {
        let target = id_of(widget);
        let removed = {
            let mut list = self.0.list.borrow_mut();
            let Some(i) = list.iter().position(|c| id_of(c.as_ref()) == target) else {
                return false;
            };
            list.remove(i)
        };
        // Keys must not keep going to a widget that is no longer shown.
        if let Some(window) = self.window() {
            if window.is_focused(removed.base()) {
                window.clear_focus();
            }
        }
        detach(removed.as_ref());
        true
    }

    /// Number of children, hidden ones included.
    pub fn count(&self) -> usize {
        self.0.list.borrow().len()
    }

    /// Number of children that are not hidden.
    pub fn visible_count(&self) -> usize {
        self.0
            .list
            .borrow()
            .iter()
            .filter(|c| c.is_visible())
            .count()
    }

    pub fn clear(&self) {
        let removed = std::mem::take(&mut *self.0.list.borrow_mut());
        if let Some(window) = self.window() {
            if removed.iter().any(|c| window.is_focused(c.base())) {
                window.clear_focus();
            }
        }
        for child in &removed {
            detach(child.as_ref());
        }
    }

    /// Run `f` on each visible child in order (hidden ones are skipped).
    pub fn for_each(&self, mut f: impl FnMut(&dyn Widget)) {
        for child in self.0.list.borrow().iter() {
            if child.is_visible() {
                f(child.as_ref());
            }
        }
    }

    /// Run `f` on every child in order, hidden ones included.
    pub fn for_each_all(&self, mut f: impl FnMut(&dyn Widget)) {
        for child in self.0.list.borrow().iter() {
            f(child.as_ref());
        }
    }

    /// Paint every child, then their badges, so a badge sticking out of
    /// one child isn't covered by the next.
    pub fn paint(&self, canvas: &mut Canvas, input: &Input) {
        self.for_each(|child| child.paint(canvas, input));
        self.for_each(|child| {
            if let Some(badge) = child.base().badge() {
                badge.paint_on(child.rect(), canvas, input);
            }
        });
    }

    /// Pass a click to every child.
    pub fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        self.for_each(|child| child.click(press, release, out));
    }

    /// The first child that wants to start a drag at `at`.
    pub fn drag_start(&self, at: Point) -> Option<DragFn> {
        let mut found = None;
        self.for_each(|child| {
            if found.is_none() {
                found = child.drag_start(at);
            }
        });
        found
    }

    /// Offer a wheel turn to each child until one scrolls.
    pub fn scroll(&self, at: Point, delta: f32) -> bool {
        // Go through a copy of the list, not a borrow of it: scrolling may
        // run handlers (e.g. a `NumberBox`'s `on_change`) that change it.
        let children: Vec<Box<dyn Widget>> = self
            .0
            .list
            .borrow()
            .iter()
            .filter(|c| c.is_visible())
            .map(|c| c.clone_box())
            .collect();
        children.iter().any(|child| child.scroll(at, delta))
    }

    /// The first child that wants a particular pointer shape at `at`.
    pub fn cursor_at(&self, at: Point) -> Option<Cursor> {
        let mut found = None;
        self.for_each(|child| {
            if found.is_none() {
                found = child.cursor_at(at);
            }
        });
        found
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

/// Extra data a container keeps per child, such as a `Panel`'s x/y or a
/// `DockPanel`'s side. It belongs to the container, not the widget.
///
/// Children are told apart by the address of their `WidgetBase`, which
/// every handle (clone) to the same widget shares.
pub struct ChildData<T>(RefCell<HashMap<*const WidgetBase, T>>);

impl<T> Default for ChildData<T> {
    fn default() -> Self {
        ChildData(RefCell::new(HashMap::new()))
    }
}

impl<T: Clone> ChildData<T> {
    pub fn get(&self, widget: &dyn Widget) -> Option<T> {
        self.0.borrow().get(&id_of(widget)).cloned()
    }

    pub fn set(&self, widget: &dyn Widget, value: T) {
        self.0.borrow_mut().insert(id_of(widget), value);
    }

    /// Forget data for widgets no longer in `children`, so a new widget that
    /// happens to reuse the same memory does not inherit it. Call from `layout`.
    pub fn forget_removed(&self, children: &Children) {
        let mut present = Vec::new();
        // Hidden children keep their data; they may be shown again.
        children.for_each_all(|child| present.push(id_of(child)));
        self.0.borrow_mut().retain(|id, _| present.contains(id));
    }
}

fn id_of(widget: &dyn Widget) -> *const WidgetBase {
    widget.base()
}

/// Cut a removed widget's links to the list it was in.
fn detach(widget: &dyn Widget) {
    widget.base().set_parent(Weak::new());
    if let Some(container) = widget.as_container() {
        *container.children().0.parent.borrow_mut() = Weak::new();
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
