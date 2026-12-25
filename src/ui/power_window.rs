use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use crate::ui::chrome::Decorations;
use crate::ui::container::Container;
use crate::ui::widget::{Sizing, Widget};
use crate::ui::widgets::{Accordion, Axis, Button, Dock, DockPanel, Label};
use crate::ui::window::{Window, WindowIcon};

/// Width of a side menu as an expanded accordion.
const MENU_WIDTH: f32 = 200.0;
/// Starting width of a left or right tool panel (drag its edge to resize).
const TOOL_WIDTH: f32 = 260.0;
/// Starting height of the bottom tool panel.
const TOOL_HEIGHT: f32 = 200.0;

/// How a `PowerWindow`'s side menu looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenuKind {
    /// A full-width accordion with a hamburger button that collapses it to
    /// a strip (the default).
    #[default]
    Accordion,
    /// Always a narrow strip of icon squares, like a toolbar.
    Strip,
}

/// A window laid out by a `DockPanel`, with a menu docked on the left,
/// right and bottom.
///
/// Each menu stays hidden until its first button is added
/// (`add_left_button`, `add_right_button`, `add_bottom_button`); then it is
/// shown at its edge. Their look is picked with `left_menu`, `right_menu`
/// and `bottom_menu` (default `MenuKind::Accordion`). The bottom menu spans
/// the full width, under the left and right ones, and as a strip runs left
/// to right. Content added with `add` fills the rest;
/// `dock()` gives the panel for docking more (toolbars, status bars).
///
/// Tool buttons (`add_left_tool`, `add_right_tool`, `add_bottom_tool`)
/// are toggles that open a panel with their content on their menu's side,
/// between the menu and the main content, like an IDE's tool windows. One
/// tool shows per side; turning one on turns the side's other one off.
/// When the menus share a drag group and a tool's button is dragged to
/// another menu, its panel moves to that side.
///
/// ```ignore
/// let window = PowerWindow::new("Editor").size(900.0, 600.0);
/// window.add_left_button(&Button::new("Files").with_icon(Icon::List));
/// window.add_right_button(&Button::new("Outline").with_icon(Icon::Rows));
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
    menus: Rc<Menus>,
}

/// The menus and their tools. Kept alive by the window, so tool buttons
/// keep working after the `PowerWindow` handle is dropped; the buttons
/// hold it weakly, so there is no cycle.
struct Menus {
    left: SideMenu,
    right: SideMenu,
    bottom: SideMenu,
    tools: RefCell<Vec<Tool>>,
}

/// A tool button and what it shows when on.
struct Tool {
    button: Button,
    title: String,
    content: Box<dyn Widget>,
}

/// One side's menu: an accordion, hidden until it has a button.
struct SideMenu {
    accordion: Accordion,
    kind: Cell<MenuKind>,
    /// The bottom menu: full width, as low as it fits, a horizontal strip.
    bottom: bool,
    /// The panel its tools show in, inside the menu; hidden while no tool
    /// on this side is on.
    panel: ToolPanel,
}

/// Title on top, the tool's content filling the rest.
struct ToolPanel {
    dock: DockPanel,
    title: Label,
    /// The content showing, if any.
    showing: RefCell<Option<Box<dyn Widget>>>,
}

impl ToolPanel {
    fn new() -> Self {
        let dock = DockPanel::new().padding(0.0);
        let title = Label::new("");
        dock.add_docked(&title, Dock::Top);
        dock.set_visible(false);
        ToolPanel { dock, title, showing: RefCell::new(None) }
    }

    fn show(&self, tool: Option<&Tool>) {
        let same = match (tool, self.showing.borrow().as_ref()) {
            (Some(t), Some(s)) => std::ptr::eq(t.content.base(), s.base()),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        if let Some(old) = self.showing.borrow_mut().take() {
            self.dock.remove(old.as_ref());
        }
        if let Some(tool) = tool {
            self.title.set_text(tool.title.clone());
            self.dock.add(tool.content.as_ref());
            *self.showing.borrow_mut() = Some(tool.content.clone_box());
        }
        self.dock.set_visible(tool.is_some());
    }
}

impl SideMenu {
    fn new(dock: &DockPanel, side: Dock) -> Self {
        let bottom = matches!(side, Dock::Top | Dock::Bottom);
        let accordion = if bottom {
            Accordion::new().height(Sizing::Fit).strip_axis(Axis::Horizontal)
        } else {
            Accordion::new().height(Sizing::Fill)
        };
        // Hidden (and so skipped by the dock) until it has a button.
        accordion.set_visible(false);
        dock.add_docked(&accordion, side);
        let menu = SideMenu {
            accordion,
            kind: Cell::new(MenuKind::default()),
            bottom,
            panel: ToolPanel::new(),
        };
        menu.set_kind(MenuKind::default());
        menu
    }

    fn set_kind(&self, kind: MenuKind) {
        self.kind.set(kind);
        let menu = &self.accordion;
        match kind {
            MenuKind::Accordion => {
                let width = if self.bottom { Sizing::Fill } else { Sizing::Fixed(MENU_WIDTH) };
                let _ = menu.clone().collapsible(true).width(width);
                menu.set_collapsed(false);
            }
            MenuKind::Strip => {
                let _ = menu.clone().collapsible(false);
                menu.set_collapsed(true);
            }
        }
    }

    fn add_button(&self, button: &Button) {
        self.accordion.add_button(button);
        self.accordion.set_visible(true);
    }
}

impl Menus {
    fn add_tool(self: &Rc<Self>, menu: &SideMenu, button: &Button, content: &dyn Widget) {
        let _ = button.clone().toggle(true);
        let weak = Rc::downgrade(self);
        button.on_click(move |b| {
            if let Some(menus) = weak.upgrade() {
                menus.tool_toggled(b);
            }
        });
        self.tools.borrow_mut().push(Tool {
            button: button.clone(),
            title: button.text(),
            content: content.clone_box(),
        });
        menu.add_button(button);
        // A tool dragged to another menu takes its panel along.
        for menu in self.menus() {
            let weak: Weak<Menus> = Rc::downgrade(self);
            menu.accordion.on_drop(move |_, item| {
                if let Some(menus) = weak.upgrade() {
                    menus.tool_moved(item);
                }
            });
        }
    }

    fn menus(&self) -> [&SideMenu; 3] {
        [&self.left, &self.right, &self.bottom]
    }

    /// The menu `widget` is in.
    fn menu_of(&self, widget: &dyn Widget) -> Option<&SideMenu> {
        self.menus().into_iter().find(|m| m.accordion.has_item(widget))
    }

    /// Turn off every tool on `button`'s side but it, so it is the one shown.
    fn make_only_on(&self, button: &Button) {
        let Some(side) = self.menu_of(button) else { return };
        for tool in self.tools.borrow().iter() {
            let same = std::ptr::eq(tool.button.base(), button.base());
            if !same && side.accordion.has_item(&tool.button) {
                tool.button.set_on(false);
            }
        }
    }

    fn tool_toggled(&self, button: &Button) {
        if button.is_on() {
            self.make_only_on(button);
        }
        self.sync_tools();
    }

    fn tool_moved(&self, item: &dyn Widget) {
        let tools = self.tools.borrow();
        let moved = tools.iter().find(|t| std::ptr::eq(t.button.base(), item.base()));
        if let Some(button) = moved.map(|t| t.button.clone()) {
            drop(tools);
            if button.is_on() {
                self.make_only_on(&button);
            }
        } else {
            drop(tools);
        }
        self.sync_tools();
    }

    /// Show, on each side, the tool there that is on, if any.
    fn sync_tools(&self) {
        let tools = self.tools.borrow();
        for menu in self.menus() {
            let on = tools.iter().find(|t| t.button.is_on() && menu.accordion.has_item(&t.button));
            menu.panel.show(on);
        }
    }

}

impl PowerWindow {
    pub fn new(title: impl Into<String>) -> Self {
        let window = Window::new(title);
        let dock = DockPanel::new();
        // Docked first, so they stay at the outer edges; bottom before left
        // and right, so it spans the full width under them.
        let bottom = SideMenu::new(&dock, Dock::Bottom);
        let left = SideMenu::new(&dock, Dock::Left);
        let right = SideMenu::new(&dock, Dock::Right);
        // Tool panels next, inside the menus; the bottom one last, so it
        // sits under the content between the side ones.
        for (menu, side, size) in [
            (&left, Dock::Left, TOOL_WIDTH),
            (&right, Dock::Right, TOOL_WIDTH),
            (&bottom, Dock::Bottom, TOOL_HEIGHT),
        ] {
            dock.add_docked(&menu.panel.dock, side);
            dock.set_size(&menu.panel.dock, size);
        }
        window.add(&dock);
        let menus = Rc::new(Menus { left, right, bottom, tools: RefCell::new(Vec::new()) });
        window.keep(menus.clone());
        PowerWindow(Rc::new(Inner {
            window,
            dock,
            menus,
        }))
    }

    /// Initial size in logical pixels. See `Window::size`.
    pub fn size(self, width: f32, height: f32) -> Self {
        let _ = self.0.window.clone().size(width, height);
        self
    }

    /// See `Window::min_size`.
    pub fn min_size(self, width: f32, height: f32) -> Self {
        let _ = self.0.window.clone().min_size(width, height);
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

    /// How the left menu looks (default `MenuKind::Accordion`).
    pub fn left_menu(self, kind: MenuKind) -> Self {
        self.set_left_menu(kind);
        self
    }

    /// How the right menu looks (default `MenuKind::Accordion`).
    pub fn right_menu(self, kind: MenuKind) -> Self {
        self.set_right_menu(kind);
        self
    }

    /// How the bottom menu looks (default `MenuKind::Accordion`).
    pub fn bottom_menu(self, kind: MenuKind) -> Self {
        self.set_bottom_menu(kind);
        self
    }

    /// Change how the left menu looks, also while the window is open.
    pub fn set_left_menu(&self, kind: MenuKind) {
        self.0.menus.left.set_kind(kind);
    }

    /// Change how the right menu looks, also while the window is open.
    pub fn set_right_menu(&self, kind: MenuKind) {
        self.0.menus.right.set_kind(kind);
    }

    /// Change how the bottom menu looks, also while the window is open.
    pub fn set_bottom_menu(&self, kind: MenuKind) {
        self.0.menus.bottom.set_kind(kind);
    }

    pub fn bottom_menu_kind(&self) -> MenuKind {
        self.0.menus.bottom.kind.get()
    }

    pub fn left_menu_kind(&self) -> MenuKind {
        self.0.menus.left.kind.get()
    }

    pub fn right_menu_kind(&self) -> MenuKind {
        self.0.menus.right.kind.get()
    }

    /// Add `button` to the left menu, showing the menu if this is its
    /// first button.
    pub fn add_left_button(&self, button: &Button) {
        self.0.menus.left.add_button(button);
    }

    /// Add `button` to the right menu, showing the menu if this is its
    /// first button.
    pub fn add_right_button(&self, button: &Button) {
        self.0.menus.right.add_button(button);
    }

    /// Add `button` to the bottom menu, showing the menu if this is its
    /// first button.
    pub fn add_bottom_button(&self, button: &Button) {
        self.0.menus.bottom.add_button(button);
    }

    /// Add a tool to the left menu: `button` becomes a toggle that shows
    /// `content` in a panel beside the menu. Its `on_click` is taken over.
    pub fn add_left_tool(&self, button: &Button, content: &dyn Widget) {
        self.0.menus.add_tool(&self.0.menus.left, button, content);
    }

    /// Add a tool to the right menu. See `add_left_tool`.
    pub fn add_right_tool(&self, button: &Button, content: &dyn Widget) {
        self.0.menus.add_tool(&self.0.menus.right, button, content);
    }

    /// Add a tool to the bottom menu; its panel opens above the menu.
    /// See `add_left_tool`.
    pub fn add_bottom_tool(&self, button: &Button, content: &dyn Widget) {
        self.0.menus.add_tool(&self.0.menus.bottom, button, content);
    }

    /// Whether the bottom menu is shown (it is once it has a button).
    pub fn has_bottom_menu(&self) -> bool {
        self.0.menus.bottom.accordion.is_visible()
    }

    /// Whether the left menu is shown (it is once it has a button).
    pub fn has_left_menu(&self) -> bool {
        self.0.menus.left.accordion.is_visible()
    }

    /// Whether the right menu is shown (it is once it has a button).
    pub fn has_right_menu(&self) -> bool {
        self.0.menus.right.accordion.is_visible()
    }

    /// The left menu, e.g. to add sections, set icons or a drag group.
    pub fn left_accordion(&self) -> &Accordion {
        &self.0.menus.left.accordion
    }

    /// The right menu, e.g. to add sections, set icons or a drag group.
    pub fn right_accordion(&self) -> &Accordion {
        &self.0.menus.right.accordion
    }

    /// The bottom menu, e.g. to add sections, set icons or a drag group.
    pub fn bottom_accordion(&self) -> &Accordion {
        &self.0.menus.bottom.accordion
    }

    /// Add `widget` to fill the space the docked parts leave.
    pub fn add(&self, widget: &dyn Widget) {
        self.0.dock.add(widget);
    }

    /// Dock `widget` to `side`. The menus were docked first, so they stay
    /// at the window's edges, outside anything docked here.
    pub fn add_docked(&self, widget: &dyn Widget, side: Dock) {
        self.0.dock.add_docked(widget, side);
    }

    /// The main panel, for anything `add`/`add_docked` don't cover.
    pub fn dock(&self) -> &DockPanel {
        &self.0.dock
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
    fn menus_show_after_first_button() {
        let window = PowerWindow::new("test");
        assert!(!window.has_left_menu() && !window.has_right_menu());
        window.add_left_button(&Button::new("Home"));
        assert!(window.has_left_menu() && !window.has_right_menu());
        window.add_right_button(&Button::new("Outline"));
        assert!(window.has_right_menu());
        assert_eq!(window.dock().dock_of(window.left_accordion()), Dock::Left);
        assert_eq!(window.dock().dock_of(window.right_accordion()), Dock::Right);
        assert!(!window.has_bottom_menu());
        window.add_bottom_button(&Button::new("Terminal"));
        assert!(window.has_bottom_menu());
        assert_eq!(window.dock().dock_of(window.bottom_accordion()), Dock::Bottom);
    }

    #[test]
    fn bottom_strip_is_a_row() {
        let Ok(text) = crate::render::text::Text::load_default() else { return };
        let window = PowerWindow::new("test").bottom_menu(MenuKind::Strip);
        let (a, b) = (Button::new("A"), Button::new("B"));
        window.add_bottom_button(&a);
        window.add_bottom_button(&b);
        let menu = window.bottom_accordion();
        let area = crate::ui::widget::Constraints {
            min: crate::base::geometry::Size::new(400.0, 0.0),
            max: crate::base::geometry::Size::new(400.0, 300.0),
        };
        let size = menu.layout(&text, crate::base::geometry::Point::ZERO, area);
        assert_eq!(size.w, 400.0);
        let (ra, rb) = (menu.section_rect(&a), menu.section_rect(&b));
        assert!(rb.x > ra.x && rb.y == ra.y, "squares in a row: {ra:?} {rb:?}");
    }

    #[test]
    fn strip_menu_is_collapsed() {
        let window = PowerWindow::new("test")
            .left_menu(MenuKind::Strip)
            .right_menu(MenuKind::Strip);
        assert!(window.left_accordion().is_collapsed());
        assert!(window.right_accordion().is_collapsed());
        window.set_right_menu(MenuKind::Accordion);
        assert!(!window.right_accordion().is_collapsed());
        assert!(window.left_accordion().is_collapsed());
    }

    #[test]
    fn tool_opens_a_panel_after_the_handle_is_dropped() {
        let Ok(text) = crate::render::text::Text::load_default() else { return };
        use crate::base::geometry::{Point, Size};
        use crate::ui::widget::Constraints;
        let (a, b) = (Button::new("A"), Button::new("B"));
        let (content_a, content_b) = (Label::new("a"), Label::new("b"));
        let main = Label::new("main");
        let window = {
            let power = PowerWindow::new("test").right_menu(MenuKind::Strip);
            power.add_right_tool(&a, &content_a);
            power.add_right_tool(&b, &content_b);
            power.add(&main);
            power.window()
        }; // the PowerWindow handle is gone; the window keeps the tools working
        let layout = || {
            window.begin_layout();
            window.content().layout(&text, Point::ZERO, Constraints::tight(Size::new(800.0, 400.0)));
        };

        a.fire();
        layout();
        assert!(a.is_on());
        assert_eq!(content_a.rect().w, TOOL_WIDTH, "panel shows at its width");
        assert!(main.rect().x + main.rect().w <= content_a.rect().x, "beside the content");

        // One tool per side: B replaces A.
        b.fire();
        layout();
        assert!(!a.is_on() && b.is_on());
        assert_eq!(content_b.rect().w, TOOL_WIDTH);

        // Off again: the content gets the room back.
        b.fire();
        layout();
        assert!(!b.is_on());
        assert!(main.rect().w > 800.0 - TOOL_WIDTH);
    }
}
