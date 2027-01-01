//! A light theme for limitless-ui.
//!
//! ```ignore
//! limitless_ui::set_theme(limitless_theme_light::theme());
//! ```

use limitless_ui::prelude::{Color, Shadow, SyntaxColors, Theme, WindowStyle};

/// The light theme. Same sizes as the default, light colors.
pub fn theme() -> Theme {
    Theme {
        background: Color::rgb(0xF4F5F7),
        surface: Color::rgb(0xFFFFFF),
        border: Color::rgb(0xDADDE3),
        hover: Color::rgb(0xC9CDD5),
        accent: Color::rgb(0x3366E0),
        accent_hover: Color::rgb(0x4A79EC),
        accent_pressed: Color::rgb(0x2753BF),
        on_accent: Color::rgb(0xFFFFFF),
        button: Color::rgb(0x1E1F24),
        button_hover: Color::rgb(0x3A3D46),
        button_pressed: Color::rgb(0x000000),
        on_button: Color::rgb(0xFFFFFF),
        text: Color::rgb(0x1E1F24),
        text_dim: Color::rgb(0x6B707C),
        switch_on: Color::rgb(0x1E1F24),
        switch_on_hover: Color::rgb(0x3A3D46),
        switch_knob_on: Color::rgb(0xFFFFFF),
        syntax: SyntaxColors::light(),
        window: WindowStyle::from_colors(
            Color::rgb(0xFFFFFF),
            Color::rgb(0x1E1F24),
            Color::rgb(0xC9CDD5),
            Color::rgb(0xDADDE3),
        ),
        shadow: Shadow::new(2.0, 8.0, Color::rgba(0x000000, 36)),
        popup_shadow: Shadow::new(6.0, 20.0, Color::rgba(0x000000, 60)),
        ..Theme::dark()
    }
}
