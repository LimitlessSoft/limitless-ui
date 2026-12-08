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
use crate::ui::chrome::Decorations;
use crate::ui::container::Container;
use crate::ui::widget::{Widget, WidgetBase};
use crate::ui::widgets::Panel;

pub const DEFAULT_SIZE: Size = Size::new(640.0, 480.0);

/// A window icon: straight (not premultiplied) RGBA pixels, row by row.
/// Shown by the desktop in the taskbar, alt-tab list and system title bar.
///
/// Cloning is cheap: the pixels are shared.
#[derive(Clone, Debug)]
pub struct WindowIcon {
    rgba: Rc<[u8]>,
    width: u32,
    height: u32,
}

impl WindowIcon {
    /// `rgba` must hold exactly `width * height * 4` bytes.
    pub fn from_rgba(rgba: impl Into<Vec<u8>>, width: u32, height: u32) -> Result<Self, String> {
        let rgba = rgba.into();
        let expected = width as usize * height as usize * 4;
        if width == 0 || height == 0 || rgba.len() != expected {
            return Err(format!(
                "icon is {width}x{height}, so it needs {expected} bytes of RGBA, got {}",
                rgba.len()
            ));
        }
        Ok(WindowIcon { rgba: rgba.into(), width, height })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }
}

/// A window. Widgets you `add` go in its `Panel`, at the top-left corner;
/// add a `Stack` to lay several out.
///
/// Cloning gives another handle to the same window, not a copy.
#[derive(Clone)]
pub struct Window(Rc<Inner>);

struct Inner {
    title: String,
    size: Cell<Size>,
    icon: RefCell<Option<WindowIcon>>,
    /// `set_icon` was called since the OS window last saw the icon.
    icon_changed: Cell<bool>,
    decorations: RefCell<Decorations>,
    resizable: Cell<bool>,
    /// Decorations or resizable changed since the OS window last saw them.
    chrome_changed: Cell<bool>,
    content: Panel,
    close_requested: Cell<bool>,
    /// The widget key presses go to.
    focused: RefCell<Option<Box<dyn Widget>>>,
    /// Drawn above everything else (e.g. an open combo box list).
    popup: RefCell<Option<Box<dyn Widget>>>,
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
            icon: RefCell::new(None),
            icon_changed: Cell::new(false),
            decorations: RefCell::new(Decorations::System),
            resizable: Cell::new(true),
            chrome_changed: Cell::new(false),
            content: Panel::new(),
            close_requested: Cell::new(false),
            focused: RefCell::new(None),
            popup: RefCell::new(None),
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

    /// The icon the desktop shows for this window. Set before it is shown.
    pub fn icon(self, icon: WindowIcon) -> Self {
        *self.0.icon.borrow_mut() = Some(icon);
        self
    }

    /// Change or remove the icon of a window that may already be open.
    pub fn set_icon(&self, icon: Option<WindowIcon>) {
        *self.0.icon.borrow_mut() = icon;
        self.0.icon_changed.set(true);
    }

    /// Who draws the title bar and border: the desktop environment
    /// (`Decorations::System`, the default), us (`Decorations::Custom`), or
    /// nobody (`Decorations::None`). Set before the window is shown.
    pub fn decorations(self, decorations: Decorations) -> Self {
        *self.0.decorations.borrow_mut() = decorations;
        self
    }

    /// Whether the user can resize the window (default true).
    /// Set before the window is shown.
    pub fn resizable(self, resizable: bool) -> Self {
        self.0.resizable.set(resizable);
        self
    }

    /// Change the decorations of a window that may already be open.
    pub fn set_decorations(&self, decorations: Decorations) {
        *self.0.decorations.borrow_mut() = decorations;
        self.0.chrome_changed.set(true);
    }

    /// Allow or forbid resizing a window that may already be open.
    pub fn set_resizable(&self, resizable: bool) {
        self.0.resizable.set(resizable);
        self.0.chrome_changed.set(true);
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

    /// Take a widget out of the window. Returns false if it was not in it.
    pub fn remove(&self, widget: &dyn Widget) -> bool {
        self.0.content.remove(widget)
    }

    /// Number of widgets added so far.
    pub fn count(&self) -> usize {
        self.0.content.count()
    }

    /// Take focus away from whichever widget has it.
    pub fn clear_focus(&self) {
        *self.0.focused.borrow_mut() = None;
    }

    pub(crate) fn set_focus(&self, widget: Box<dyn Widget>) {
        *self.0.focused.borrow_mut() = Some(widget);
    }

    /// Another handle to the focused widget, if any.
    pub(crate) fn focused(&self) -> Option<Box<dyn Widget>> {
        self.0.focused.borrow().as_ref().map(|w| w.clone_box())
    }

    pub(crate) fn is_focused(&self, base: &WidgetBase) -> bool {
        self.0
            .focused
            .borrow()
            .as_ref()
            .is_some_and(|w| std::ptr::eq(w.base(), base))
    }

    /// Show `widget` above everything else, replacing any open popup. It
    /// gets the window's content area in `layout` (origin and max size) and
    /// places itself in it. A press outside it closes it, as does Escape.
    pub fn open_popup(&self, widget: &dyn Widget) {
        *self.0.popup.borrow_mut() = Some(widget.clone_box());
    }

    /// Close the popup, if one is open.
    pub fn close_popup(&self) {
        // Drop it after the borrow ends: dropping may run arbitrary code.
        let old = self.0.popup.borrow_mut().take();
        drop(old);
    }

    /// Another handle to the open popup, if any.
    pub(crate) fn popup(&self) -> Option<Box<dyn Widget>> {
        self.0.popup.borrow().as_ref().map(|w| w.clone_box())
    }

    /// Whether the open popup is the widget with this `base`.
    pub(crate) fn is_popup(&self, base: &WidgetBase) -> bool {
        self.0
            .popup
            .borrow()
            .as_ref()
            .is_some_and(|w| std::ptr::eq(w.base(), base))
    }

    /// Close this window. Closing the main window quits the app.
    pub fn close(&self) {
        self.0.close_requested.set(true);
    }

    pub(crate) fn title(&self) -> &str {
        &self.0.title
    }

    pub(crate) fn icon_ref(&self) -> std::cell::Ref<'_, Option<WindowIcon>> {
        self.0.icon.borrow()
    }

    /// True once after `set_icon` was called.
    pub(crate) fn take_icon_changed(&self) -> bool {
        self.0.icon_changed.replace(false)
    }

    pub(crate) fn decorations_ref(&self) -> std::cell::Ref<'_, Decorations> {
        self.0.decorations.borrow()
    }

    /// True once after `set_decorations` / `set_resizable` was called.
    pub(crate) fn take_chrome_changed(&self) -> bool {
        self.0.chrome_changed.replace(false)
    }

    pub(crate) fn is_resizable(&self) -> bool {
        self.0.resizable.get()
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
