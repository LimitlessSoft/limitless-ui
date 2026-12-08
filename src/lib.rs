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
pub use ui::power_window::{MenuKind, PowerWindow};
pub use ui::window::{run, show, Window, WindowIcon};

pub mod prelude {
    pub use crate::base::color::Color;
    pub use crate::base::geometry::{Point, Rect, Size};
    pub use crate::render::bitmap::Bitmap;
    pub use crate::render::canvas::{Canvas, ImageStyle};
    pub use crate::render::text::Text;
    pub use crate::ui::container::{ChildData, Children, Container};
    pub use crate::ui::animation::request_frame;
    pub use crate::ui::chrome::{Decorations, TitleBar};
    pub use crate::ui::clipboard;
    pub use crate::ui::icons::{set_icons, DefaultIcons, Icon, IconSet};
    pub use crate::ui::scale::{self, set_scale};
    pub use crate::ui::syntax::{Syntax, SyntaxColors, TokenKind};
    pub use crate::ui::theme::{
        self, clear_overrides, override_theme, remove_override, set_theme, OverrideId, Theme,
        WindowStyle,
    };
    pub use crate::ui::timer::{after, every, Timer};
    pub use crate::ui::widget::{
        Action, Align, Constraints, Cursor, DragFn, Input, Key, Sizing, Widget, WidgetBase,
    };
    pub use crate::ui::modifiers::{self, Modifiers};
    pub use crate::ui::widgets::{
        Accordion, Alert, AlertKind, AutoComplete, Axis, Badge, BadgeKind, BarList, BarSegment, Button, Calendar, Candle,
        CellKind, CellStyle, Chart, CheckBox, CodeBlock, ColorPicker, ColumnType, ComboBox, Dialog, Dock, DockPanel, Flow,
        GridLines, Grid, IconPosition, Image, ImageFit, Label, ListView, Loader, LoaderKind, Menu,
        MenuItem, NumberBox, Panel, PieChart, ProgressBar, RadarChart, RadioGroup, Rating, ScatterChart, ScatterSeries, ScrollView, SelectionMode,
        SelectionUnit, Separator, Series, Slider, SortOrder, SparkKind, Sparkline, Stack, Switch, SwitchSide, TabPanel,
        Table, TableLayout, TableSource, TextArea, TextBox, Toast, ToastKind, ToastPosition,
        Tooltip, TreeId, TreeItem, TreeView, Date, DatePicker, Weekday,
    };
    pub use crate::ui::power_window::{MenuKind, PowerWindow};
    pub use crate::ui::window::{run, show, Window, WindowIcon, WindowRef};
}
