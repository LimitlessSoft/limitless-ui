use std::cell::Cell;
use std::rc::Rc;

use crate::ui::chrome::Decorations;
use crate::ui::container::Container;
use crate::ui::widget::{Sizing, Widget};
use crate::ui::widgets::{Accordion, Button, Dock, DockPanel};
use crate::ui::window::{Window, WindowIcon};

/// Width of the left menu as an expanded accordion.
const MENU_WIDTH: f32 = 200.0;

/// How a `PowerWindow`'s left menu looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LeftMenu {
    /// A full-width accordion with a hamburger button that collapses it to
    /// a strip (the default).
    #[default]
    Accordion,
    /// Always a narrow strip of icon squares, like a toolbar.
    Strip,
}

/// A window laid out by a `DockPanel`, with a menu docked on the left.
///
/// The menu stays hidden until the first `add_menu_button`; then it is
/// docked to the left edge and shown. Its look is picked with `left_menu`
/// (default `LeftMenu::Accordion`). Content added with `add` fills the
/// rest; `dock()` gives the panel for docking more (toolbars, status bars).
///
/// ```ignore
/// let window = PowerWindow::new("Editor").size(900.0, 600.0);
/// window.add_menu_button(&Button::new("Files").with_icon(Icon::List));
/// window.add(&editor);
/// show(window.window());
/// ```
///
/// Cloning gives another handle to the same window, not a copy.
#[derive(Clone)]
pub struct PowerWindow(Rc<Inner>);

struct Inner {
    window: Window,
    dock: DockPanel,
    menu: Accordion,
    kind: Cell<LeftMenu>,
}

impl PowerWindow {
    pub fn new(title: impl Into<String>) -> Self {
        let window = Window::new(title);
        let dock = DockPanel::new();
        let menu = Accordion::new().height(Sizing::Fill);
        // Docked first so it takes the full height at the left edge; hidden
        // (and so skipped by the dock) until it has a button.
        menu.set_visible(false);
        dock.add_docked(&menu, Dock::Left);
        window.add(&dock);
        let power = PowerWindow(Rc::new(Inner {
            window,
            dock,
            menu,
            kind: Cell::new(LeftMenu::default()),
        }));
        power.set_left_menu(LeftMenu::default());
        power
    }

    /// Initial size in logical pixels. See `Window::size`.
    pub fn size(self, width: f32, height: f32) -> Self {
        let _ = self.0.window.clone().size(width, height);
        self
    }

    /// See `Window::icon`.
    pub fn icon(self, icon: WindowIcon) -> Self {
        let _ = self.0.window.clone().icon(icon);
        self
    }

    /// See `Window::decorations`.
    pub fn decorations(self, decorations: Decorations) -> Self {
        let _ = self.0.window.clone().decorations(decorations);
        self
    }

    /// How the left menu looks (default `LeftMenu::Accordion`).
    pub fn left_menu(self, kind: LeftMenu) -> Self {
        self.set_left_menu(kind);
        self
    }

    /// Change how the left menu looks, also while the window is open.
    pub fn set_left_menu(&self, kind: LeftMenu) {
        self.0.kind.set(kind);
        let menu = &self.0.menu;
        match kind {
            LeftMenu::Accordion => {
                let _ = menu.clone().collapsible(true).width(Sizing::Fixed(MENU_WIDTH));
                menu.set_collapsed(false);
            }
            LeftMenu::Strip => {
                let _ = menu.clone().collapsible(false);
                menu.set_collapsed(true);
            }
        }
    }

    /// How the left menu looks.
    pub fn left_menu_kind(&self) -> LeftMenu {
        self.0.kind.get()
    }

    /// Add `button` to the left menu, docking and showing the menu if this
    /// is its first button.
    pub fn add_menu_button(&self, button: &Button) {
        self.0.menu.add_button(button);
        self.0.menu.set_visible(true);
    }

    /// Whether the left menu is shown (it is once it has a button).
    pub fn has_menu(&self) -> bool {
        self.0.menu.is_visible()
    }

    /// Add `widget` to fill the space the docked parts leave.
    pub fn add(&self, widget: &dyn Widget) {
        self.0.dock.add(widget);
    }

    /// Dock `widget` to `side`. The left menu was docked first, so it stays
    /// at the window's left edge, outside anything docked here.
    pub fn add_docked(&self, widget: &dyn Widget, side: Dock) {
        self.0.dock.add_docked(widget, side);
    }

    /// The main panel, for anything `add`/`add_docked` don't cover.
    pub fn dock(&self) -> &DockPanel {
        &self.0.dock
    }

    /// The left menu, e.g. to add sections or set icons.
    pub fn menu(&self) -> &Accordion {
        &self.0.menu
    }

    /// The window itself, for `show`, `run` and the rest of its API.
    pub fn window(&self) -> Window {
        self.0.window.clone()
    }
}

impl From<PowerWindow> for Window {
    fn from(power: PowerWindow) -> Window {
        power.window()
    }
}

impl From<&PowerWindow> for Window {
    fn from(power: &PowerWindow) -> Window {
        power.window()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_shows_after_first_button() {
        let window = PowerWindow::new("test");
        assert!(!window.has_menu());
        window.add_menu_button(&Button::new("Home"));
        assert!(window.has_menu());
        assert_eq!(window.dock().dock_of(window.menu()), Dock::Left);
    }

    #[test]
    fn strip_menu_is_collapsed() {
        let window = PowerWindow::new("test").left_menu(LeftMenu::Strip);
        assert!(window.menu().is_collapsed());
        window.set_left_menu(LeftMenu::Accordion);
        assert!(!window.menu().is_collapsed());
    }
}
