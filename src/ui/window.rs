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
//!     run(window, &[Backend::Vulkan, Backend::Gl, Backend::Cpu])
//! }
//! ```

use std::cell::{Cell, RefCell};
use std::error::Error;

use crate::platform::backend::Backend;
use std::rc::{Rc, Weak};

use crate::base::geometry::{Point, Rect, Size};
use crate::platform::runtime;
use crate::platform::simulator::{self, Owner};
use crate::ui::chrome::Decorations;
use crate::ui::container::Container;
use crate::ui::modifiers;
use crate::ui::theme;
use crate::ui::widget::{self, ContextFn, Cursor, Key, Widget, WidgetBase, WidgetClone};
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
    min_size: Cell<Option<Size>>,
    icon: RefCell<Option<WindowIcon>>,
    /// `set_icon` was called since the OS window last saw the icon.
    icon_changed: Cell<bool>,
    /// `None`: follow the theme (`Theme::window.decorations`).
    decorations: RefCell<Option<Decorations>>,
    resizable: Cell<bool>,
    /// Decorations or resizable changed since the OS window last saw them.
    chrome_changed: Cell<bool>,
    content: Panel,
    close_requested: Cell<bool>,
    /// `bring_to_front` was called since the runtime last looked.
    front_requested: Cell<bool>,
    /// The widget key presses go to.
    focused: RefCell<Option<Box<dyn Widget>>>,
    /// The widget that had focus when the mouse button went down: a press
    /// drops focus, and the widget is told it lost it (`blur`) only if the
    /// click does not give focus back to it.
    press_focus: RefCell<Option<Box<dyn Widget>>>,
    /// Drawn above the content, bottom to top: open combo box lists,
    /// menus, dialogs.
    layers: RefCell<Vec<LayerEntry>>,
    /// Toast notifications, above the layers.
    toasts: ToastStack,
    /// The hover tooltip, above everything.
    tooltip: TooltipLayer,
    /// The layout pass the window was last laid out in.
    layout_pass: Cell<u64>,
    /// State that lives as long as the window, e.g. what a `PowerWindow`'s
    /// buttons act on after the `PowerWindow` handle is gone.
    kept: RefCell<Vec<Rc<dyn std::any::Any>>>,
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
            min_size: Cell::new(None),
            icon: RefCell::new(None),
            icon_changed: Cell::new(false),
            decorations: RefCell::new(None),
            resizable: Cell::new(true),
            chrome_changed: Cell::new(false),
            content: Panel::new(),
            close_requested: Cell::new(false),
            front_requested: Cell::new(false),
            focused: RefCell::new(None),
            press_focus: RefCell::new(None),
            layers: RefCell::new(Vec::new()),
            toasts: ToastStack::new(),
            tooltip: TooltipLayer::new(),
            layout_pass: Cell::new(0),
            kept: RefCell::new(Vec::new()),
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

    /// The smallest the user can make the window, in logical pixels, so its
    /// content always fits. Grows and shrinks with the UI scale, but never
    /// past the screen.
    pub fn min_size(self, width: f32, height: f32) -> Self {
        self.set_min_size(Some(Size::new(width, height)));
        self
    }

    /// Change or remove (`None`) the smallest size of a window that may
    /// already be open.
    pub fn set_min_size(&self, size: Option<Size>) {
        self.0.min_size.set(size);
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
    /// (`Decorations::System`), us (`Decorations::Custom`), or nobody
    /// (`Decorations::None`). Without this the window follows the theme
    /// (`Theme::window.decorations`, by default our own title bar).
    pub fn decorations(self, decorations: Decorations) -> Self {
        *self.0.decorations.borrow_mut() = Some(decorations);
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
        *self.0.decorations.borrow_mut() = Some(decorations);
        self.0.chrome_changed.set(true);
    }

    /// Drop decorations set on this window, so it follows the theme again.
    pub fn follow_theme_decorations(&self) {
        *self.0.decorations.borrow_mut() = None;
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
        let old = self.0.focused.borrow_mut().take();
        // Told after the borrow ends: `blur` may run arbitrary code.
        if let Some(old) = old {
            old.blur();
        }
    }

    pub(crate) fn set_focus(&self, widget: Box<dyn Widget>) {
        let old = self.0.focused.replace(Some(widget));
        if let Some(old) = old.filter(|old| !self.is_focused(old.base())) {
            old.blur();
        }
    }

    /// A mouse press: drop focus for now, without telling the widget yet
    /// (the click may give it focus back). See `settle_focus`.
    pub(crate) fn drop_focus_for_press(&self) {
        self.settle_focus();
        let old = self.0.focused.borrow_mut().take();
        *self.0.press_focus.borrow_mut() = old;
    }

    /// After a press is over: if the widget that had focus before it did
    /// not get it back, tell it (`blur`).
    pub(crate) fn settle_focus(&self) {
        let old = self.0.press_focus.borrow_mut().take();
        if let Some(old) = old.filter(|old| !self.is_focused(old.base())) {
            old.blur();
        }
    }

    /// Send a key press to whoever should get it: every key to an open
    /// menu; Escape to an open popup (closing it); otherwise to the focused
    /// widget first. Keys it does not use: Tab / Shift+Tab move focus,
    /// Escape goes to an open dialog or else drops focus, and other keys go
    /// to an open dialog when nothing has focus.
    pub(crate) fn dispatch_key(&self, key: &Key) {
        let focused = self.focused();
        match self.top_layer() {
            Some((menu, Layer::Menu)) => {
                menu.key(key);
            }
            Some((popup, Layer::Popup)) if *key == Key::Escape => {
                self.close_layer(popup.base());
            }
            top => {
                if focused.as_ref().is_some_and(|f| f.key(key)) {
                    return;
                }
                match top {
                    _ if *key == Key::Tab => {
                        self.focus_next(!modifiers::current().shift);
                    }
                    Some((dialog, Layer::Modal)) if *key == Key::Escape || focused.is_none() => {
                        dialog.key(key);
                    }
                    _ if *key == Key::Escape => self.clear_focus(),
                    _ => {}
                }
            }
        }
    }

    /// Move focus to the next focusable widget in tree order (the previous
    /// one if `forward` is false), wrapping around. Inside an open dialog,
    /// only its widgets take part. Closes open popups and menus. Returns
    /// whether there was anything to focus.
    pub(crate) fn focus_next(&self, forward: bool) -> bool {
        let root = {
            let layers = self.0.layers.borrow();
            match layers.iter().rposition(|l| l.kind == Layer::Modal) {
                Some(i) => layers[i].widget.clone_box(),
                None => self.0.content.clone_box(),
            }
        };
        let mut list = Vec::new();
        self.collect_focusable(root.as_ref(), &mut list);
        if list.is_empty() {
            return false;
        }
        let n = list.len();
        let current = list.iter().position(|w| self.is_focused(w.base()));
        let next = match (current, forward) {
            (Some(i), true) => (i + 1) % n,
            (Some(i), false) => (i + n - 1) % n,
            (None, true) => 0,
            (None, false) => n - 1,
        };
        self.close_transient_layers();
        self.set_focus(list.swap_remove(next));
        true
    }

    /// Focusable widgets in and under `widget`, in tree order. Hidden ones
    /// and those not laid out last time (e.g. on an inactive tab) are skipped.
    fn collect_focusable(&self, widget: &dyn Widget, out: &mut Vec<Box<dyn Widget>>) {
        if !widget.is_visible() || !widget.base().laid_out_since(self.0.layout_pass.get()) {
            return;
        }
        if widget.focusable() {
            out.push(widget.clone_box());
        }
        if let Some(container) = widget.as_container() {
            container
                .children()
                .for_each(|child| self.collect_focusable(child, out));
        }
    }

    /// Another handle to the focused widget, if any.
    pub(crate) fn focused(&self) -> Option<Box<dyn Widget>> {
        self.0.focused.borrow().as_ref().map(|w| w.clone_box())
    }

    /// The widget being typed into: the focused one, also while a press
    /// that may give focus back to it is held.
    pub(crate) fn typing_in(&self) -> Option<Box<dyn Widget>> {
        self.focused().or_else(|| self.0.press_focus.borrow().as_ref().map(|w| w.clone_box()))
    }

    /// Scroll `widget` and everything it is in so that `area` of it shows.
    pub(crate) fn scroll_to_show(&self, widget: &WidgetBase, area: Rect) {
        fn show(at: &dyn Widget, widget: &WidgetBase, area: Rect) -> bool {
            let mut found = std::ptr::eq(at.base(), widget);
            if let (false, Some(container)) = (found, at.as_container()) {
                container.children().for_each(|child| found = found || show(child, widget, area));
            }
            if found {
                at.scroll_to_show(area);
            }
            found
        }
        if !show(&self.0.content, widget, area) {
            for (layer, _) in self.layers() {
                show(layer.as_ref(), widget, area);
            }
        }
    }

    /// Whether all of `area`, inside `widget`, shows in the last layout: in
    /// `free` and in every container it is in.
    pub(crate) fn shows_area(&self, widget: &WidgetBase, area: Rect, free: Rect) -> bool {
        // From the top of what shows of `at` to its bottom, if `widget` is
        // in it.
        fn visible(at: &dyn Widget, widget: &WidgetBase, (top, bottom): (f32, f32)) -> Option<(f32, f32)> {
            let r = at.rect();
            let part = (top.max(r.y), bottom.min(r.y + r.h));
            if std::ptr::eq(at.base(), widget) {
                return Some(part);
            }
            let mut found = None;
            at.as_container()?.children().for_each(|child| found = found.or_else(|| visible(child, widget, part)));
            found
        }
        let all = (free.y, free.y + free.h);
        let part = visible(&self.0.content, widget, all)
            .or_else(|| self.layers().iter().find_map(|(layer, _)| visible(layer.as_ref(), widget, all)));
        // Half a pixel of rounding doesn't matter.
        part.is_some_and(|(top, bottom)| top <= area.y + 0.5 && bottom >= area.y + area.h - 0.5)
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
                    .map(|content| (base as *const WidgetBase as usize, content))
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

    /// Whether both handles are to the same window.
    /// Keep `state` alive for as long as this window is.
    pub(crate) fn keep(&self, state: Rc<dyn std::any::Any>) {
        self.0.kept.borrow_mut().push(state);
    }

    pub(crate) fn same(&self, other: &Window) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    /// Whether the widget was laid out in this window's last layout (and so
    /// is on screen where its rect says, not on e.g. an inactive tab).
    pub(crate) fn shows(&self, base: &WidgetBase) -> bool {
        base.laid_out_since(self.0.layout_pass.get())
    }

    /// Close this window. Closing the main window quits the app.
    pub fn close(&self) {
        self.0.close_requested.set(true);
    }

    /// Get the user to this window, because it needs an answer: un-minimize
    /// it, put it in front with the keyboard focus, and until it has that,
    /// mark it as asking for attention (e.g. a flashing taskbar button).
    /// Does nothing if it has the focus already.
    ///
    /// Use it sparingly: it interrupts whatever the user is doing. Desktops
    /// may refuse to put a window in front. On Wayland apps can't at all, nor
    /// un-minimize one: there it only asks for attention, and the desktop
    /// decides what to make of that. Phones ignore it.
    pub fn bring_to_front(&self) {
        self.0.front_requested.set(true);
    }

    /// True once after `bring_to_front` was called.
    pub(crate) fn take_front_requested(&self) -> bool {
        self.0.front_requested.replace(false)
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

    /// The decorations in effect: the window's own, or the theme's. Phones
    /// have no title bars.
    pub(crate) fn decorations_now(&self) -> Decorations {
        if cfg!(any(target_os = "android", target_os = "ios")) {
            return Decorations::System;
        }
        self.0
            .decorations
            .borrow()
            .clone()
            .unwrap_or_else(|| theme::current().window.decorations.clone())
    }

    /// True once after `set_decorations` / `set_resizable` was called.
    pub(crate) fn take_chrome_changed(&self) -> bool {
        self.0.chrome_changed.replace(false)
    }

    pub(crate) fn is_resizable(&self) -> bool {
        self.0.resizable.get()
    }

    /// The size to open with: at least the smallest one.
    pub(crate) fn initial_size(&self) -> Size {
        let (size, min) = (self.0.size.get(), self.min_size_now().unwrap_or_default());
        Size::new(size.w.max(min.w), size.h.max(min.h))
    }

    pub(crate) fn min_size_now(&self) -> Option<Size> {
        self.0.min_size.get()
    }

    pub(crate) fn content(&self) -> &Panel {
        &self.0.content
    }

    pub(crate) fn close_requested(&self) -> bool {
        self.0.close_requested.get()
    }
}

thread_local! {
    /// Windows passed to `show()` that the runtime has not opened yet, and
    /// the app that did.
    static QUEUE: RefCell<Vec<(Owner, Window)>> = const { RefCell::new(Vec::new()) };

    static APP_ID: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Tell Linux desktops which app the windows belong to: the name of its
/// `.desktop` file, without the ending. They then show its icon and name,
/// and group its windows. (It is the Wayland app ID and the X11 window
/// class, `StartupWMClass` in the file.) Call before `run`; windows already
/// open keep theirs. Other systems don't need it and ignore it.
pub fn set_app_id(id: impl Into<String>) {
    APP_ID.with(|a| *a.borrow_mut() = Some(id.into()));
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn app_id() -> Option<String> {
    APP_ID.with(|a| a.borrow().clone())
}

/// Open `window` next to the main one. Call before `run`, or anywhere while
/// it is running (e.g. in a button's `on_click`).
pub fn show(window: Window) {
    QUEUE.with(|q| q.borrow_mut().push((simulator::owner(), window)));
}

pub(crate) fn take_queued() -> Vec<Window> {
    QUEUE.with(|q| q.borrow_mut().drain(..).map(|(_, window)| window).collect())
}

/// The ones `owner` passed to `show()`, or nobody in particular did.
pub(crate) fn take_queued_by(owner: Owner) -> Vec<Window> {
    let nobody = Owner::default();
    QUEUE.with(|q| {
        let mut queue = q.borrow_mut();
        let (taken, left) = queue.drain(..).partition(|(by, _)| *by == owner || *by == nobody);
        *queue = left;
        let taken: Vec<(Owner, Window)> = taken;
        taken.into_iter().map(|(_, window)| window).collect()
    })
}

/// Open `main` plus every window passed to `show()`, and block until `main`
/// is closed (which closes the others too).
///
/// `backends` lists how to draw, most wanted first; the first that works
/// on this machine draws every window. An empty list means
/// `Backend::ALL` (GPU first, CPU last). For example:
///
/// ```ignore
/// run(window, &[Backend::Vulkan, Backend::Gl, Backend::Cpu])?;
/// ```
pub fn run(main: Window, backends: &[Backend]) -> Result<(), Box<dyn Error>> {
    runtime::run(main, backends)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use crate::prelude::*;
    use crate::ui::modifiers::{self, Modifiers};

    #[test]
    fn blur_runs_when_focus_moves_away() {
        let window = Window::new("test");
        let a = NumberBox::new();
        let b = TextBox::new();
        let list = Stack::vertical();
        list.add(&a);
        list.add(&b);
        window.add(&list);

        // Typed text is applied once focus moves to another widget.
        a.focus();
        a.key(&Key::End);
        a.key(&Key::Text("7".into()));
        assert_eq!(a.get(), 0.0);
        b.focus();
        assert_eq!(a.get(), 7.0);

        // A press drops focus, but a click that gives it back is no blur.
        a.focus();
        a.key(&Key::Text("1".into()));
        window.drop_focus_for_press();
        a.focus();
        window.settle_focus();
        assert_eq!((a.get(), a.text().as_str()), (7.0, "71"));
        // A press elsewhere is.
        window.drop_focus_for_press();
        window.settle_focus();
        assert_eq!(a.get(), 71.0);

        // Removing the focused widget blurs it too.
        a.focus();
        a.key(&Key::Backspace);
        list.remove(&a);
        assert_eq!(a.get(), 7.0);
        assert!(window.focused().is_none());
    }

    #[test]
    fn opens_at_least_as_large_as_the_smallest_size() {
        let window = Window::new("test").size(300.0, 900.0).min_size(400.0, 500.0);
        assert_eq!(window.initial_size(), Size::new(400.0, 900.0));
        window.set_min_size(None);
        assert_eq!(window.initial_size(), Size::new(300.0, 900.0));
    }

    #[test]
    fn escape_goes_to_the_focused_widget_first() {
        let window = Window::new("test");
        let n = NumberBox::new().value(3.0);
        window.add(&n);
        n.focus();
        window.dispatch_key(&Key::Text("9".into()));
        assert_eq!(n.text(), "39");
        // First Escape undoes the typing, the second drops focus.
        window.dispatch_key(&Key::Escape);
        assert_eq!((n.get(), n.text().as_str()), (3.0, "3"));
        assert!(n.has_focus());
        window.dispatch_key(&Key::Escape);
        assert!(!n.has_focus());
    }

    #[test]
    fn tab_cycles_focus_and_skips_hidden_widgets() {
        let window = Window::new("test");
        let list = Stack::vertical();
        let a = Button::new("a");
        let label = Label::new("not focusable");
        let b = CheckBox::new("b");
        let hidden = TextBox::new();
        let notes = TextArea::new();
        for w in [&a as &dyn Widget, &label, &b, &hidden, &notes] {
            list.add(w);
        }
        hidden.set_visible(false);
        window.add(&list);

        window.dispatch_key(&Key::Tab);
        assert!(a.has_focus());
        window.dispatch_key(&Key::Tab);
        assert!(b.has_focus());
        window.dispatch_key(&Key::Tab);
        assert!(notes.has_focus());
        // A text area keeps Tab (it indents); Ctrl+Tab leaves it.
        window.dispatch_key(&Key::Tab);
        assert!(notes.has_focus());
        assert_eq!(notes.text(), "    ");
        modifiers::set(Modifiers { ctrl: true, ..Modifiers::default() });
        window.dispatch_key(&Key::Tab);
        assert!(a.has_focus(), "wraps around");
        modifiers::set(Modifiers { shift: true, ..Modifiers::default() });
        window.dispatch_key(&Key::Tab);
        modifiers::set(Modifiers::default());
        assert!(notes.has_focus());

        // Inside a dialog, Tab stays in it.
        let field = TextBox::new();
        let dialog = Dialog::new("d").content(&field).buttons(["Cancel", "OK"]);
        dialog.show(&window);
        let mut seen = Vec::new();
        for _ in 0..4 {
            window.dispatch_key(&Key::Tab);
            seen.push(field.has_focus());
            assert!(!a.has_focus() && !b.has_focus() && !notes.has_focus());
        }
        assert_eq!(seen, vec![true, false, false, true]);
        // Escape still closes the dialog when the field does not use it.
        window.dispatch_key(&Key::Escape);
        assert!(!window.has_modal());
        assert!(notes.has_focus(), "focus goes back");
    }

    #[test]
    fn a_handler_may_change_the_list_a_scrolled_number_box_is_in() {
        let Ok(text) = Text::load_default() else { return };
        let window = Window::new("test");
        let list = Stack::vertical();
        let n = NumberBox::new();
        list.add(&n);
        window.add(&list);
        let calls = Rc::new(Cell::new(0));
        let c = calls.clone();
        n.on_change(move |n, _| {
            c.set(c.get() + 1);
            n.parent().add(&Label::new("added while scrolling"));
        });
        window.begin_layout();
        window
            .content()
            .layout(&text, Point::ZERO, Constraints::tight(Size::new(400.0, 300.0)));
        n.focus();
        let r = n.rect();
        assert!(window.scroll(Point::new(r.x + 5.0, r.y + 5.0), 40.0));
        assert_eq!((n.get(), calls.get(), list.count()), (1.0, 1, 2));
    }
}
