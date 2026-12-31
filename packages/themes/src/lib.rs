//! A collection of extra themes for limitless-ui.
//!
//! ```ignore
//! limitless_ui::set_theme(limitless_themes::midnight());
//! // Or pick by name from the full list:
//! for (name, theme) in limitless_themes::ALL { /* ... */ }
//! ```
//!
//! Each theme is a small `Palette`; hover, pressed and contrast colors are
//! derived from it, so a new theme is a handful of hex values.

use limitless_ui::prelude::{Color, Shadow, SyntaxColors, Theme, WindowStyle};

/// The few colors a theme is built from.
struct Palette {
    /// Dark themes get lighter hovers; light themes get darker ones.
    dark: bool,
    background: u32,
    surface: u32,
    border: u32,
    accent: u32,
    text: u32,
    text_dim: u32,
    /// keyword, types, function, string, number, comment
    syntax: [u32; 6],
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color { r: l(a.r, b.r), g: l(a.g, b.g), b: l(a.b, b.b), a: 255 }
}

fn luminance(c: Color) -> f32 {
    (0.2126 * c.r as f32 + 0.7152 * c.g as f32 + 0.0722 * c.b as f32) / 255.0
}

/// The built-in theme with shadows faint enough for a light background.
fn light_shadows() -> Theme {
    Theme {
        shadow: Shadow::new(2.0, 8.0, Color::rgba(0x000000, 36)),
        popup_shadow: Shadow::new(6.0, 20.0, Color::rgba(0x000000, 60)),
        ..Theme::dark()
    }
}

/// Anything a theme entry can be written as: a `Palette` (colors derived)
/// or a full `Theme` (every color picked by hand).
trait Build {
    fn build(self) -> Theme;
}

impl Build for Theme {
    fn build(self) -> Theme {
        self
    }
}

impl Build for Palette {
    fn build(self) -> Theme {
        let c = Color::rgb;
        let (bg, surface, border, accent, text) =
            (c(self.background), c(self.surface), c(self.border), c(self.accent), c(self.text));
        let white = c(0xFFFFFF);
        let black = c(0x000000);
        // Toward the text color = "more prominent" in both dark and light themes.
        let lift = |x: Color, t: f32| mix(x, text, t);
        let on_accent = if luminance(accent) > 0.55 { bg } else { white };
        let (accent_hover, accent_pressed) = if self.dark {
            (mix(accent, white, 0.15), mix(accent, black, 0.18))
        } else {
            (mix(accent, white, 0.12), mix(accent, black, 0.15))
        };
        let button = lift(border, 0.18);
        let [keyword, types, function, string, number, comment] = self.syntax.map(c);
        let hover = lift(border, 0.12);
        Theme {
            background: bg,
            surface,
            border,
            hover,
            accent,
            accent_hover,
            accent_pressed,
            on_accent,
            button,
            button_hover: lift(button, 0.12),
            button_pressed: mix(button, bg, 0.35),
            on_button: text,
            text,
            text_dim: c(self.text_dim),
            switch_on: accent,
            switch_on_hover: accent_hover,
            switch_knob_on: on_accent,
            syntax: SyntaxColors { keyword, types, function, string, number, comment },
            window: WindowStyle::from_colors(surface, text, hover, border),
            ..if self.dark { Theme::dark() } else { light_shadows() }
        }
    }
}

/// Short for `Color::rgb`, for hand-written themes.
const fn c(hex: u32) -> Color {
    Color::rgb(hex)
}

macro_rules! themes {
    ($($(#[$doc:meta])* $fn:ident $name:literal => $palette:expr;)*) => {
        $( $(#[$doc])* pub fn $fn() -> Theme { $palette.build() } )*
        /// Every theme in this crate, with a display name.
        pub const ALL: &[(&str, fn() -> Theme)] = &[$(($name, $fn)),*];
    };
}

themes! {
    // ---- Dark ----
    /// Deep navy with a soft blue accent.
    midnight "Midnight" => Palette { dark: true,
        background: 0x0F1424, surface: 0x182036, border: 0x263150, accent: 0x7AA2FF,
        text: 0xDCE4FA, text_dim: 0x7D8BB0,
        syntax: [0xC49BFF, 0x6CD4E0, 0x9CC2FF, 0xA6D98A, 0xFFB86B, 0x56627F] };
    /// Dark green with a leafy accent.
    forest "Forest" => Palette { dark: true,
        background: 0x161D19, surface: 0x1F2923, border: 0x2E3B33, accent: 0x5FBF7F,
        text: 0xE3ECE5, text_dim: 0x84968A,
        syntax: [0xE0A85C, 0x7FD1B9, 0xC8E07A, 0xA8D88A, 0xF0C674, 0x5E7466] };
    /// Near-black with a hot pink accent.
    neon "Neon" => Palette { dark: true,
        background: 0x0B0B10, surface: 0x14141C, border: 0x24242F, accent: 0xFF3FA4,
        text: 0xF2F2F7, text_dim: 0x8A8AA0,
        syntax: [0xFF3FA4, 0x3FE0FF, 0xB7FF3F, 0xFFD23F, 0xA97BFF, 0x55556A] };
    /// Deep purple with a lavender accent.
    amethyst "Amethyst" => Palette { dark: true,
        background: 0x1A1425, surface: 0x241C33, border: 0x352A4A, accent: 0xB48CF2,
        text: 0xEDE6F7, text_dim: 0x9284A8,
        syntax: [0xF28CC6, 0x8CD9F2, 0xB48CF2, 0xA6E3A1, 0xF2C28C, 0x6A5C80] };
    /// Warm brown-black with an amber accent.
    ember "Ember" => Palette { dark: true,
        background: 0x1C1612, surface: 0x27201A, border: 0x3A2F26, accent: 0xF0A040,
        text: 0xF0E6DA, text_dim: 0x9C8B7A,
        syntax: [0xF07850, 0xE8C070, 0xF0A040, 0xB8C87A, 0xE89AC0, 0x6E5F52] };
    /// Blue-green deep sea with a cyan accent.
    ocean "Ocean" => Palette { dark: true,
        background: 0x0E1C22, surface: 0x15272F, border: 0x223A45, accent: 0x3CC8D8,
        text: 0xDDEFF2, text_dim: 0x7A9AA3,
        syntax: [0x5EA8FF, 0x3CC8D8, 0x8EE0C0, 0xF0D080, 0xF09A80, 0x4E6A73] };
    /// Plain grays, no tint, white accent.
    graphite "Graphite" => Palette { dark: true,
        background: 0x181818, surface: 0x222222, border: 0x333333, accent: 0xE0E0E0,
        text: 0xE8E8E8, text_dim: 0x888888,
        syntax: [0xFFFFFF, 0xC0C0C0, 0xD8D8D8, 0xA8A8A8, 0xB8B8B8, 0x666666] };
    /// Dark red-black with a crimson accent.
    crimson "Crimson" => Palette { dark: true,
        background: 0x1A1214, surface: 0x251A1D, border: 0x3A272C, accent: 0xE0485A,
        text: 0xF2E4E6, text_dim: 0x9E8286,
        syntax: [0xE0485A, 0xF0A0A8, 0xF0C080, 0xC0D890, 0xD0A0F0, 0x6E5459] };
    /// Indigo night with a gold accent.
    royal "Royal" => Palette { dark: true,
        background: 0x14152A, surface: 0x1D1F3A, border: 0x2C2F54, accent: 0xE8C25A,
        text: 0xE6E7F7, text_dim: 0x8A8DB5,
        syntax: [0xE8C25A, 0x8AB4F8, 0xC9A0FF, 0x9ED89A, 0xF29A7A, 0x5A5E8A] };
    /// Green-on-black terminal.
    terminal "Terminal" => Palette { dark: true,
        background: 0x050A05, surface: 0x0B140B, border: 0x163016, accent: 0x33FF66,
        text: 0x9CFFB0, text_dim: 0x4E9A5E,
        syntax: [0x33FF66, 0x66FFCC, 0xCCFF66, 0xFFE066, 0x66CCFF, 0x2E6B3A] };
    /// Muted slate blue-gray with a teal accent.
    slate "Slate" => Palette { dark: true,
        background: 0x1E242C, surface: 0x272F39, border: 0x37424F, accent: 0x5FB3B3,
        text: 0xD8DEE6, text_dim: 0x8592A3,
        syntax: [0xC594C5, 0x5FB3B3, 0x6699CC, 0x99C794, 0xF99157, 0x65737E] };
    /// Coffee browns with a caramel accent.
    mocha "Mocha" => Palette { dark: true,
        background: 0x211A17, surface: 0x2C2320, border: 0x40332E, accent: 0xD49A6A,
        text: 0xEDE0D6, text_dim: 0xA08C80,
        syntax: [0xE07A7A, 0xD4B06A, 0xD49A6A, 0xA8C080, 0xC0A0E0, 0x75625A] };
    /// Pure black for OLED screens, blue accent.
    oled "OLED" => Palette { dark: true,
        background: 0x000000, surface: 0x0A0A0A, border: 0x1C1C1C, accent: 0x4F8CFF,
        text: 0xF5F5F5, text_dim: 0x8A8A8A,
        syntax: [0xC678DD, 0x4EC9B0, 0xDCDCAA, 0xCE9178, 0xB5CEA8, 0x5C6370] };
    /// Retro purple-pink dusk.
    synthwave "Synthwave" => Palette { dark: true,
        background: 0x221836, surface: 0x2C2048, border: 0x40305F, accent: 0xFF7EDB,
        text: 0xF4ECFF, text_dim: 0x9E8DC0,
        syntax: [0xFEDE5D, 0x36F9F6, 0xFF7EDB, 0xFF8B39, 0xF97E72, 0x7A6A9E] };

    // ---- Light ----
    /// Warm paper with a brown-orange accent.
    sepia "Sepia" => Palette { dark: false,
        background: 0xF3EBDD, surface: 0xFBF6EC, border: 0xDDD0B8, accent: 0xB0602A,
        text: 0x3B2F23, text_dim: 0x8A7A66,
        syntax: [0x9A3A8A, 0x2A7A7A, 0x7A5A1A, 0xA03A2A, 0x3A7A3A, 0xA09078] };
    /// Cool light blue-gray with a blue accent.
    arctic "Arctic" => Palette { dark: false,
        background: 0xEEF3F8, surface: 0xFFFFFF, border: 0xD3DEEA, accent: 0x2F7FD8,
        text: 0x1C2A3A, text_dim: 0x6A7D92,
        syntax: [0x7A3FD0, 0x1E8AA0, 0x2F5FB0, 0x2E8A4E, 0xC0602A, 0x8FA2B5] };
    /// Soft pink with a rose accent.
    blossom "Blossom" => Palette { dark: false,
        background: 0xFBF0F3, surface: 0xFFFFFF, border: 0xF0D6DE, accent: 0xD9467A,
        text: 0x3A2230, text_dim: 0x9A7888,
        syntax: [0xB0307A, 0x307AA0, 0x8A4AB0, 0x3A8A5A, 0xC06A2A, 0xB898A8] };
    /// Pale green with a moss accent.
    mint "Mint" => Palette { dark: false,
        background: 0xEEF7F1, surface: 0xFFFFFF, border: 0xD0E6D8, accent: 0x2E9A5E,
        text: 0x1E3326, text_dim: 0x6A8A76,
        syntax: [0x7A3FB0, 0x1E7A8A, 0x2E6A9A, 0x2E8A4E, 0xB0602A, 0x8FAA98] };
    /// Bright sunny cream with an orange accent.
    citrus "Citrus" => Palette { dark: false,
        background: 0xFFF8E6, surface: 0xFFFFFF, border: 0xF0E0B0, accent: 0xE07A10,
        text: 0x33280E, text_dim: 0x8F7F55,
        syntax: [0xC0302A, 0x2A7A9A, 0x8A5A0A, 0x3A8A2A, 0x9A3AB0, 0xB0A07A] };
    /// Soft lilac with a violet accent.
    lavender "Lavender" => Palette { dark: false,
        background: 0xF3F0FA, surface: 0xFFFFFF, border: 0xDDD5F0, accent: 0x7A4FD8,
        text: 0x2A2240, text_dim: 0x7D7399,
        syntax: [0x7A4FD8, 0x2A8AA0, 0xB0408A, 0x3A8A5A, 0xC0602A, 0xA59CBF] };
    /// Black on white, maximum contrast.
    paper "Paper" => Palette { dark: false,
        background: 0xFFFFFF, surface: 0xFFFFFF, border: 0xC8C8C8, accent: 0x000000,
        text: 0x000000, text_dim: 0x555555,
        syntax: [0x000000, 0x333333, 0x000000, 0x444444, 0x222222, 0x888888] };
    /// Sand and terracotta.
    desert "Desert" => Palette { dark: false,
        background: 0xF2E6D4, surface: 0xFAF3E8, border: 0xE0CBAE, accent: 0xC0583A,
        text: 0x3A2A1C, text_dim: 0x8F7659,
        syntax: [0xA0402A, 0x3A7A70, 0x8A6A2A, 0x5A8A3A, 0x8A4A9A, 0xB09A7E] };
    /// White with a different bright hue for every role: violet accent,
    /// coral buttons, green switches, sky-blue edges.
    colorful "Colorful" => Theme {
        background: c(0xF7F5FF),
        surface: c(0xFFFFFF),
        border: c(0xB9DDF7),
        hover: c(0x8CC8F2),
        accent: c(0x7B3FF2),
        accent_hover: c(0x9160F5),
        accent_pressed: c(0x6128D6),
        on_accent: c(0xFFFFFF),
        button: c(0xFF6B4A),
        button_hover: c(0xFF8566),
        button_pressed: c(0xE04E2E),
        on_button: c(0xFFFFFF),
        text: c(0x2B2350),
        text_dim: c(0x7A70A8),
        switch_on: c(0x22B573),
        switch_on_hover: c(0x3CC889),
        switch_knob_on: c(0xFFFFFF),
        syntax: SyntaxColors {
            keyword: c(0xC0268A),
            types: c(0x0E86B8),
            function: c(0x7B3FF2),
            string: c(0x1E9A5A),
            number: c(0xE0631A),
            comment: c(0xA49CC8),
        },
        // Violet title bar, like the accent.
        window: WindowStyle {
            title_bar: c(0x7B3FF2),
            title_text: c(0xFFFFFF),
            button_hover: c(0x9160F5),
            ..WindowStyle::from_colors(c(0xFFFFFF), c(0x2B2350), c(0x8CC8F2), c(0x7B3FF2))
        },
        ..light_shadows()
    };
}
