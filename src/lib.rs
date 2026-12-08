//! limitless-ui: a GUI toolkit that draws every pixel itself.
//!
//! Layers (bottom to top):
//! - `base`     – plain data types: colors, points, sizes, rects
//! - `render`   – our own rasterizer (`Canvas`) and font/glyph cache (`Text`)
//! - `ui`       – `Window`, the `Widget` trait, built-in widgets, theme
//! - `platform` – window + input (winit) and a raw pixel buffer (softbuffer)

pub mod base;
pub mod platform;
pub mod render;
pub mod ui;

pub use ui::window::{run, show, Window};

pub mod prelude {
    pub use crate::base::color::Color;
    pub use crate::base::geometry::{Point, Rect, Size};
    pub use crate::render::canvas::Canvas;
    pub use crate::render::text::Text;
    pub use crate::ui::theme;
    pub use crate::ui::container::{Children, Container};
    pub use crate::ui::widget::{Action, Input, Widget, WidgetBase};
    pub use crate::ui::widgets::{Axis, Button, Label, Panel, Stack};
    pub use crate::ui::window::{run, show, Window, WindowRef};
}
