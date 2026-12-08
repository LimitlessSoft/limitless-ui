//! Windows: create one, add widgets to it, show it.
//!
//! ```no_run
//! use limitless_ui::prelude::*;
//!
//! fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     let window = Window::new("Hello");
//!     let list = Stack::vertical().spacing(8.0).padding(24.0);
//!
//!     let button = Button::new("Add button");
//!     button.on_click(|button| {
//!         let list = button.parent();
//!         let n = list.count();
//!         list.add(&Button::new(format!("Button {n}")));
//!     });
//!
//!     list.add(&button);
//!     window.add(&list);
//!     run(window)
//! }
//! ```

use std::cell::{Cell, RefCell};
use std::error::Error;
use std::rc::{Rc, Weak};

use crate::base::geometry::Size;
use crate::platform::runtime;
use crate::ui::container::Container;
use crate::ui::widget::Widget;
use crate::ui::widgets::Panel;

pub const DEFAULT_SIZE: Size = Size::new(640.0, 480.0);

/// A window. Widgets you `add` go in its `Panel`, at the top-left corner;
/// add a `Stack` to lay several out.
///
/// Cloning gives another handle to the same window, not a copy.
#[derive(Clone)]
pub struct Window(Rc<Inner>);

struct Inner {
    title: String,
    size: Cell<Size>,
    content: Panel,
    close_requested: Cell<bool>,
}

/// A link from a widget back to its window that does not keep the window
/// alive. Empty until the widget is added to a window.
#[derive(Clone, Default)]
pub struct WindowRef(Weak<Inner>);

impl WindowRef {
    /// The window, if the widget is in one and it still exists.
    pub fn get(&self) -> Option<Window> {
        self.0.upgrade().map(Window)
    }
}

impl Window {
    pub fn new(title: impl Into<String>) -> Self {
        let window = Window(Rc::new(Inner {
            title: title.into(),
            size: Cell::new(DEFAULT_SIZE),
            content: Panel::new(),
            close_requested: Cell::new(false),
        }));
        window
            .0
            .content
            .children()
            .set_window(WindowRef(Rc::downgrade(&window.0)));
        window
    }

    /// Initial size in logical pixels, for `Window::new("..").size(400.0, 300.0)`.
    pub fn size(self, width: f32, height: f32) -> Self {
        self.0.size.set(Size::new(width, height));
        self
    }

    /// Add a widget to the window's panel (placed at 0,0).
    pub fn add(&self, widget: &dyn Widget) {
        self.0.content.add(widget);
    }

    /// Add a widget at `x`, `y` in the window.
    pub fn add_at(&self, widget: &dyn Widget, x: f32, y: f32) {
        self.0.content.add_at(widget, x, y);
    }

    /// Move a widget that was added to the window.
    pub fn move_to(&self, widget: &dyn Widget, x: f32, y: f32) {
        self.0.content.move_to(widget, x, y);
    }

    /// Number of widgets added so far.
    pub fn count(&self) -> usize {
        self.0.content.count()
    }

    /// Close this window. Closing the main window quits the app.
    pub fn close(&self) {
        self.0.close_requested.set(true);
    }

    pub(crate) fn title(&self) -> &str {
        &self.0.title
    }

    pub(crate) fn initial_size(&self) -> Size {
        self.0.size.get()
    }

    pub(crate) fn content(&self) -> &Panel {
        &self.0.content
    }

    pub(crate) fn close_requested(&self) -> bool {
        self.0.close_requested.get()
    }
}

thread_local! {
    /// Windows passed to `show()` that the runtime has not opened yet.
    static QUEUE: RefCell<Vec<Window>> = const { RefCell::new(Vec::new()) };
}

/// Open `window` next to the main one. Call before `run`, or anywhere while
/// it is running (e.g. in a button's `on_click`).
pub fn show(window: Window) {
    QUEUE.with(|q| q.borrow_mut().push(window));
}

pub(crate) fn take_queued() -> Vec<Window> {
    QUEUE.with(|q| std::mem::take(&mut *q.borrow_mut()))
}

/// Open `main` plus every window passed to `show()`, and block until `main`
/// is closed (which closes the others too).
pub fn run(main: Window) -> Result<(), Box<dyn Error>> {
    runtime::run(main)
}
