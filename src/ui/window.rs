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

use crate::base::geometry::{Point, Size};
use crate::platform::runtime;
use crate::ui::chrome::Decorations;
use crate::ui::container::Container;
use crate::ui::widget::{self, ContextFn, Cursor, Widget, WidgetBase, WidgetClone};
use crate::ui::widgets::{Panel, ToastStack, TooltipLayer};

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
    /// Drawn above the content, bottom to top: open combo box lists,
    /// menus, dialogs.
    layers: RefCell<Vec<LayerEntry>>,
    /// Toast notifications, above the layers.
    toasts: ToastStack,
    /// The hover tooltip, above everything.
    tooltip: TooltipLayer,
    /// The layout pass the window was last laid out in.
    layout_pass: Cell<u64>,
}

/// What kind of thing a window layer is, which decides how it gets input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Layer {
    /// Closes on a press outside it or on Escape (a combo box list).
    /// Other keys go to the focused widget.
    Popup,
    /// Like `Popup`, but gets every key press itself (a menu).
    Menu,
    /// Blocks input to everything below it, and gets Escape (a dialog).
    /// Other keys go to the focused widget, or to it if none.
    Modal,
}

struct LayerEntry {
    widget: Box<dyn Widget>,
    kind: Layer,
}

/// Who gets a mouse press in the window's content area.
pub(crate) enum PressTarget {
    /// The window's widgets.
    Content,
    /// A layer (popup, menu or dialog).
    Layer(Box<dyn Widget>, Layer),
    /// Nobody: the press closed popups, or a dialog blocks it.
    Blocked,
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
            layers: RefCell::new(Vec::new()),
            toasts: ToastStack::new(),
            tooltip: TooltipLayer::new(),
            layout_pass: Cell::new(0),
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

    /// Show `widget` above everything else, replacing any open popup or
    /// menu (but not a dialog: inside one, the popup opens above it). It
    /// gets the window's content area in `layout` (origin and max size) and
    /// places itself in it. A press outside it closes it, as does Escape.
    pub fn open_popup(&self, widget: &dyn Widget) {
        self.close_popup();
        self.push_layer(widget, Layer::Popup);
    }

    /// Close the open popup or menu (with its submenus), if any. Dialogs
    /// stay open.
    pub fn close_popup(&self) {
        self.close_transient_layers();
    }

    /// Whether a dialog is open.
    pub fn has_modal(&self) -> bool {
        self.0.layers.borrow().iter().any(|l| l.kind == Layer::Modal)
    }

    /// Put `widget` on top of the layer stack, closing nothing.
    pub(crate) fn push_layer(&self, widget: &dyn Widget, kind: Layer) {
        self.0.layers.borrow_mut().push(LayerEntry {
            widget: widget.clone_box(),
            kind,
        });
    }

    /// Close the layer showing the widget with this `base`, and every layer
    /// above it. Returns false if it was not open.
    pub(crate) fn close_layer(&self, base: &WidgetBase) -> bool {
        let removed = {
            let mut layers = self.0.layers.borrow_mut();
            let Some(i) = layers
                .iter()
                .position(|l| std::ptr::eq(l.widget.base(), base))
            else {
                return false;
            };
            layers.split_off(i)
        };
        // Dropped after the borrow ends: dropping may run arbitrary code.
        drop(removed);
        true
    }

    /// Close the popups and menus above the topmost dialog (all of them if
    /// no dialog is open). Returns whether any were open.
    pub(crate) fn close_transient_layers(&self) -> bool {
        let removed = {
            let mut layers = self.0.layers.borrow_mut();
            let keep = layers
                .iter()
                .rposition(|l| l.kind == Layer::Modal)
                .map_or(0, |i| i + 1);
            layers.split_off(keep)
        };
        let any = !removed.is_empty();
        drop(removed);
        any
    }

    /// Another handle to the topmost layer, if any.
    #[cfg(test)]
    pub(crate) fn popup(&self) -> Option<Box<dyn Widget>> {
        self.top_layer().map(|(w, _)| w)
    }

    /// The topmost layer and its kind.
    pub(crate) fn top_layer(&self) -> Option<(Box<dyn Widget>, Layer)> {
        self.0
            .layers
            .borrow()
            .last()
            .map(|l| (l.widget.clone_box(), l.kind))
    }

    /// Handles to every layer, bottom to top.
    pub(crate) fn layers(&self) -> Vec<(Box<dyn Widget>, Layer)> {
        self.0
            .layers
            .borrow()
            .iter()
            .map(|l| (l.widget.clone_box(), l.kind))
            .collect()
    }

    /// Whether the widget with this `base` is shown in a layer.
    pub(crate) fn is_popup(&self, base: &WidgetBase) -> bool {
        self.0
            .layers
            .borrow()
            .iter()
            .any(|l| std::ptr::eq(l.widget.base(), base))
    }

    /// Who gets the pointer at `at`: `Some(i)` for layer `i`, `None` for
    /// the content, `Some(usize::MAX)` for nobody (no pointer, or a dialog
    /// is in the way). Popups that do not contain `at` let it through.
    pub(crate) fn pointer_owner(&self, at: Option<Point>) -> Option<usize> {
        let Some(at) = at else {
            return Some(usize::MAX);
        };
        let layers = self.0.layers.borrow();
        for (i, l) in layers.iter().enumerate().rev() {
            if l.widget.rect().contains(at) {
                return Some(i);
            }
            if l.kind == Layer::Modal {
                return Some(usize::MAX);
            }
        }
        None
    }

    /// The widget tree the pointer at `at` is over: a layer, or the content.
    fn root_at(&self, at: Point) -> Option<Box<dyn Widget>> {
        match self.pointer_owner(Some(at)) {
            None => Some(self.0.content.clone_box()),
            Some(i) => self.0.layers.borrow().get(i).map(|l| l.widget.clone_box()),
        }
    }

    /// Route a press at `at`: popups it is outside of close, then it goes
    /// to the topmost layer containing it, or to the content if no popup
    /// was open.
    pub(crate) fn press_target(&self, at: Point) -> PressTarget {
        let mut closed = false;
        loop {
            match self.top_layer() {
                None if closed => return PressTarget::Blocked,
                None => return PressTarget::Content,
                Some((widget, kind)) if widget.rect().contains(at) => {
                    return PressTarget::Layer(widget, kind)
                }
                Some((_, Layer::Modal)) => return PressTarget::Blocked,
                Some((widget, _)) => {
                    self.close_layer(widget.base());
                    closed = true;
                }
            }
        }
    }

    /// The pointer shape wanted at `at`.
    pub(crate) fn cursor_at(&self, at: Point) -> Option<Cursor> {
        self.root_at(at)?.cursor_at(at)
    }

    /// Offer a wheel turn at `at` to whatever is under it.
    pub(crate) fn scroll(&self, at: Point, delta: f32) -> bool {
        self.root_at(at).is_some_and(|root| root.scroll(at, delta))
    }

    /// A right-click at `at`: popups it is outside of close, and the
    /// handler of the innermost widget under it that has one is returned.
    pub(crate) fn context_at(&self, at: Point) -> Option<ContextFn> {
        let root = match self.press_target(at) {
            PressTarget::Content => self.0.content.clone_box(),
            PressTarget::Layer(widget, _) => widget,
            PressTarget::Blocked => self.root_at(at)?,
        };
        self.find_at(root.as_ref(), at, &|base| base.context())
    }

    /// The innermost visible widget under `at` in `root` for which `get`
    /// returns something (the last child wins where children overlap).
    /// Widgets not laid out in the window's last layout are skipped.
    fn find_at<T>(
        &self,
        root: &dyn Widget,
        at: Point,
        get: &dyn Fn(&WidgetBase) -> Option<T>,
    ) -> Option<T> {
        let base = root.base();
        if !root.is_visible()
            || !base.laid_out_since(self.0.layout_pass.get())
            || !base.rect().contains(at)
        {
            return None;
        }
        if let Some(container) = root.as_container() {
            let mut found = None;
            container.children().for_each(|child| {
                if let Some(v) = self.find_at(child, at, get) {
                    found = Some(v);
                }
            });
            if found.is_some() {
                return found;
            }
        }
        get(base)
    }

    /// The pointer moved to `at` (`None`: it left the window, or a drag
    /// started): show or hide the tooltip.
    pub(crate) fn pointer_moved(&self, at: Option<Point>) {
        let target = at.and_then(|at| {
            let root = self.root_at(at)?;
            self.find_at(root.as_ref(), at, &|base| {
                base.tooltip()
                    .map(|text| (base as *const WidgetBase as usize, text))
            })
        });
        self.0.tooltip.hover(target, at.unwrap_or_default());
    }

    /// Hide the tooltip until the pointer moves to another widget.
    pub(crate) fn hide_tooltip(&self) {
        self.0.tooltip.suppress();
    }

    pub(crate) fn tooltip(&self) -> &TooltipLayer {
        &self.0.tooltip
    }

    pub(crate) fn toasts(&self) -> &ToastStack {
        &self.0.toasts
    }

    /// Call before laying the window out.
    pub(crate) fn begin_layout(&self) {
        self.0.layout_pass.set(widget::next_layout_pass());
    }

    /// A link to this window that does not keep it alive.
    pub(crate) fn downgrade(&self) -> WindowRef {
        WindowRef(Rc::downgrade(&self.0))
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
