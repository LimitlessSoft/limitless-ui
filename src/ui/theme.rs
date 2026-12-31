//! Colors and sizes every widget reads when it lays out and draws.
//!
//! The current theme can be swapped at any time with `set_theme`, e.g. to a
//! theme from another package. Parts of it can be changed while running with
//! `override_theme`; overrides stay in place across `set_theme`. Widgets that
//! were not given an explicit color or spacing follow the theme.

use std::cell::RefCell;
use std::rc::Rc;

use crate::base::color::Color;
use crate::render::stroke::Shadow;
use crate::ui::chrome::{Decorations, TitleBar};
use crate::ui::syntax::SyntaxColors;

/// A complete look. Start from `Theme::dark()` (the default) and change what
/// you need: `Theme { accent: Color::rgb(0xE0457B), ..Theme::dark() }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// Window background.
    pub background: Color,
    /// Raised areas: text boxes, accordion and tab panel backgrounds.
    pub surface: Color,
    /// Edges, accordion headers, unselected tabs.
    pub border: Color,
    /// Hover highlight for things drawn in `border`.
    pub hover: Color,
    /// Focus rings, the selected tab's underline, selected list items.
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_pressed: Color,
    /// Text drawn on `accent`.
    pub on_accent: Color,
    /// Button background, and its hover and pressed colors.
    pub button: Color,
    pub button_hover: Color,
    pub button_pressed: Color,
    /// Button labels.
    pub on_button: Color,
    pub text: Color,
    /// Hints, placeholders, unselected tab titles, icons.
    pub text_dim: Color,
    /// Track of a switch that is on, and its hover color.
    pub switch_on: Color,
    pub switch_on_hover: Color,
    /// Knob of a switch that is on (off knobs use `on_accent`).
    pub switch_knob_on: Color,
    /// Code colors for `TextArea::syntax`.
    pub syntax: SyntaxColors,
    /// Who draws windows' title bars by default, and how ours look.
    pub window: WindowStyle,
    /// Shadow of cards, and of panels and stacks with `shadow(true)`.
    pub shadow: Shadow,
    /// Shadow of what floats above the page: menus, drop-downs, tooltips,
    /// dialogs, toasts, things being dragged.
    pub popup_shadow: Shadow,

    pub font_size: f32,
    /// Corner radius of buttons, panels, text boxes...
    pub radius: f32,
    /// Default gap between children in containers.
    pub spacing: f32,
    /// Default space inside the edges of `Grid`, `Flow` and `DockPanel`.
    pub padding: f32,
}

impl Theme {
    /// The built-in dark theme.
    pub fn dark() -> Self {
        Theme {
            background: Color::rgb(0x1E1F24),
            surface: Color::rgb(0x2A2C33),
            border: Color::rgb(0x3A3D46),
            hover: Color::rgb(0x474B56),
            accent: Color::rgb(0x4F7DF3),
            accent_hover: Color::rgb(0x6A92F6),
            accent_pressed: Color::rgb(0x3A63CF),
            on_accent: Color::rgb(0xFFFFFF),
            button: Color::rgb(0x555A66),
            button_hover: Color::rgb(0x626774),
            button_pressed: Color::rgb(0x40434D),
            on_button: Color::rgb(0xECEDEF),
            text: Color::rgb(0xECEDEF),
            text_dim: Color::rgb(0x8B8F99),
            switch_on: Color::rgb(0xECEDEF),
            switch_on_hover: Color::rgb(0xFFFFFF),
            switch_knob_on: Color::rgb(0x1E1F24),
            syntax: SyntaxColors::dark(),
            window: WindowStyle::from_colors(
                Color::rgb(0x2A2C33),
                Color::rgb(0xECEDEF),
                Color::rgb(0x474B56),
                Color::rgb(0x3A3D46),
            ),
            shadow: Shadow::new(2.0, 8.0, Color::rgba(0x000000, 90)),
            popup_shadow: Shadow::new(6.0, 20.0, Color::rgba(0x000000, 130)),
            font_size: 16.0,
            radius: 8.0,
            spacing: 8.0,
            padding: 12.0,
        }
    }
}

/// Who draws windows' title bars, and how windows drawn by us
/// (`Decorations::Custom`) look: the title bar and the border around the
/// window. A window's own `decorations` and `TitleBar` settings win over
/// these.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowStyle {
    /// Decorations of every window that does not set its own
    /// (`Window::decorations`). Default: our own title bar,
    /// `Decorations::Custom(TitleBar::new())`.
    pub decorations: Decorations,
    /// Title bar height in logical pixels.
    pub title_bar_height: f32,
    /// Title bar background.
    pub title_bar: Color,
    /// Title text and the minimize/maximize/close glyphs.
    pub title_text: Color,
    /// Center the title instead of putting it at the left.
    pub center_title: bool,
    /// Width of each title bar button.
    pub button_width: f32,
    /// Background of the minimize/maximize buttons under the pointer.
    pub button_hover: Color,
    /// Background of the close button under the pointer.
    pub close_hover: Color,
    /// The close glyph while the close button is under the pointer.
    pub on_close_hover: Color,
    /// Width of the border around the window; 0 for none. Hidden while
    /// the window is maximized.
    pub border_width: f32,
    pub border: Color,
}

impl WindowStyle {
    /// The usual look built from a theme's colors: a `surface` title bar,
    /// `text` title, `hover` buttons, a 1px `border`, red close button.
    pub fn from_colors(surface: Color, text: Color, hover: Color, border: Color) -> Self {
        WindowStyle {
            decorations: Decorations::Custom(TitleBar::new()),
            title_bar_height: 32.0,
            title_bar: surface,
            title_text: text,
            center_title: false,
            button_width: 46.0,
            button_hover: hover,
            close_hover: Color::rgb(0xE81123),
            on_close_hover: Color::rgb(0xFFFFFF),
            border_width: 1.0,
            border,
        }
    }
}

impl Default for Theme {
    fn default() -> Self {
        Theme::dark()
    }
}

/// A change applied on top of whatever theme is set.
type Override = Box<dyn Fn(&mut Theme)>;

struct State {
    /// The theme last given to `set_theme`.
    base: Rc<Theme>,
    /// Applied to `base` in order, every time it changes.
    overrides: Vec<(u64, Override)>,
    next_id: u64,
    /// `base` with `overrides` applied; what widgets read.
    effective: Rc<Theme>,
}

impl State {
    fn rebuild(&mut self) {
        let mut theme = (*self.base).clone();
        for (_, f) in &self.overrides {
            f(&mut theme);
        }
        self.effective = Rc::new(theme);
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State {
        base: Rc::new(Theme::dark()),
        overrides: Vec::new(),
        next_id: 0,
        effective: Rc::new(Theme::dark()),
    });
}

/// The theme in use: the one from `set_theme` with every override applied.
pub fn current() -> Rc<Theme> {
    STATE.with(|s| s.borrow().effective.clone())
}

/// The theme last given to `set_theme`, without overrides.
pub fn base() -> Rc<Theme> {
    STATE.with(|s| s.borrow().base.clone())
}

/// Switch every widget to `theme`. Overrides from `override_theme` are
/// applied on top of it. Windows repaint after the current event; call it
/// before `run` to start with it.
pub fn set_theme(theme: Theme) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.base = Rc::new(theme);
        s.rebuild();
    });
}

/// Handle to an override added with `override_theme`; pass it to
/// `remove_override` to undo it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OverrideId(u64);

/// Change part of the theme while running, and keep the change when the
/// theme is switched with `set_theme`:
///
/// ```ignore
/// let square = override_theme(|t| t.radius = 0.0);
/// set_theme(limitless_themes::midnight()); // still square
/// remove_override(square);                 // midnight's own radius again
/// ```
///
/// Overrides run in the order they were added, so a later one wins.
pub fn override_theme(f: impl Fn(&mut Theme) + 'static) -> OverrideId {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let id = s.next_id;
        s.next_id += 1;
        s.overrides.push((id, Box::new(f)));
        s.rebuild();
        OverrideId(id)
    })
}

/// Undo one override. Does nothing if it was already removed.
pub fn remove_override(id: OverrideId) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let before = s.overrides.len();
        s.overrides.retain(|(i, _)| *i != id.0);
        if s.overrides.len() != before {
            s.rebuild();
        }
    });
}

/// Undo every override, back to the plain theme from `set_theme`.
pub fn clear_overrides() {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        if !s.overrides.is_empty() {
            s.overrides.clear();
            s.rebuild();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_survive_theme_switch_and_can_be_removed() {
        let mut light = Theme::dark();
        light.radius = 3.0;
        light.background = Color::rgb(0xFFFFFF);

        let square = override_theme(|t| t.radius = 0.0);
        let big = override_theme(|t| t.font_size = 20.0);
        assert_eq!(current().radius, 0.0);

        set_theme(light.clone());
        assert_eq!(current().radius, 0.0);
        assert_eq!(current().font_size, 20.0);
        assert_eq!(current().background, light.background);
        assert_eq!(base().radius, 3.0);

        remove_override(square);
        assert_eq!(current().radius, 3.0);
        assert_eq!(current().font_size, 20.0);

        remove_override(big);
        remove_override(big);
        assert_eq!(*current(), light);

        override_theme(|t| t.spacing = 1.0);
        override_theme(|t| t.spacing = 2.0);
        assert_eq!(current().spacing, 2.0);
        clear_overrides();
        assert_eq!(*current(), light);
    }
}
