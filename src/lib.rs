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

pub use ui::icons::set_icons;
pub use ui::scale::set_scale;
pub use ui::theme::{clear_overrides, override_theme, remove_override, set_theme};
pub use ui::window::{run, show, Window, WindowIcon};

pub mod prelude {
    pub use crate::base::color::Color;
    pub use crate::base::geometry::{Point, Rect, Size};
    pub use crate::render::canvas::Canvas;
    pub use crate::render::text::Text;
    pub use crate::ui::container::{ChildData, Children, Container};
    pub use crate::ui::animation::request_frame;
    pub use crate::ui::chrome::{Decorations, TitleBar};
    pub use crate::ui::icons::{set_icons, DefaultIcons, Icon, IconSet};
    pub use crate::ui::scale::{self, set_scale};
    pub use crate::ui::syntax::{Syntax, SyntaxColors, TokenKind};
    pub use crate::ui::theme::{
        self, clear_overrides, override_theme, remove_override, set_theme, OverrideId, Theme,
    };
    pub use crate::ui::timer::{every, Timer};
    pub use crate::ui::widget::{
        Action, Align, Constraints, Cursor, DragFn, Input, Key, Sizing, Widget, WidgetBase,
    };
    pub use crate::ui::widgets::{
        Accordion, Axis, Button, Candle, Chart, ComboBox, IconPosition, Dock, DockPanel, Flow, Grid, Label, Panel, Series, Stack, Switch, SwitchSide, TabPanel,
        TextArea, TextBox,
    };
    pub use crate::ui::window::{run, show, Window, WindowIcon, WindowRef};
}
