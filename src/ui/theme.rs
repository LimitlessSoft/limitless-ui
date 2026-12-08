//! Colors and sizes every widget reads when it lays out and draws.
//!
//! The current theme can be swapped at any time with `set_theme`, e.g. to a
//! theme from another package. Widgets that were not given an explicit color
//! or spacing follow the theme.

use std::cell::RefCell;
use std::rc::Rc;

use crate::base::color::Color;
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
            font_size: 16.0,
            radius: 8.0,
            spacing: 8.0,
            padding: 12.0,
        }
    }
}

impl Default for Theme {
    fn default() -> Self {
        Theme::dark()
    }
}

thread_local! {
    static CURRENT: RefCell<Rc<Theme>> = RefCell::new(Rc::new(Theme::dark()));
}

/// The theme in use.
pub fn current() -> Rc<Theme> {
    CURRENT.with(|t| t.borrow().clone())
}

/// Switch every widget to `theme`. Windows repaint after the current event;
/// call it before `run` to start with it.
pub fn set_theme(theme: Theme) {
    CURRENT.with(|t| *t.borrow_mut() = Rc::new(theme));
}
