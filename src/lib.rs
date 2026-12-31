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

#[cfg(target_os = "android")]
pub use platform::android;
pub use platform::backend::{active_backend, set_backends, set_vsync, simulate_gpu_loss, vsync, Backend};
#[doc(hidden)]
pub use platform::offscreen::Offscreen;
#[doc(hidden)]
pub use platform::simulator::{Screen, Simulator};
pub use ui::icons::set_icons;
pub use ui::power_window::{MenuKind, PowerWindow};
pub use ui::scale::set_scale;
pub use ui::theme::{clear_overrides, override_theme, remove_override, set_theme};
pub use ui::window::{run, set_app_id, show, Window, WindowIcon};

pub mod prelude {
    pub use crate::base::color::Color;
    pub use crate::base::geometry::{Point, Rect, Size};
    pub use crate::platform::backend::{active_backend, set_backends, set_vsync, simulate_gpu_loss, vsync, Backend};
    pub use crate::render::bitmap::Bitmap;
    pub use crate::render::canvas::{Arc, Canvas, ImageStyle, Paint, Stops};
    pub use crate::render::frame::Frame;
    pub use crate::render::stroke::{Dash, LineCap, LineJoin, Shadow, Stroke};
    pub use crate::render::text::Text;
    pub use crate::ui::access::{
        AccessAction, AccessChild, AccessItem, AccessLive, AccessNode, AccessRange, AccessRole, AccessScroll,
        AccessText, AccessTree,
    };
    pub use crate::ui::animation::{frames_drawn, request_frame};
    pub use crate::ui::caret::set_caret_blink;
    pub use crate::ui::chrome::{Decorations, TitleBar};
    pub use crate::ui::clipboard;
    pub use crate::ui::container::{ChildData, Children, Container};
    pub use crate::ui::icons::{set_icons, DefaultIcons, Icon, IconSet};
    pub use crate::ui::modifiers::{self, Modifiers};
    pub use crate::ui::power_window::{MenuKind, PowerWindow};
    pub use crate::ui::scale::{self, set_scale};
    pub use crate::ui::style::{Border, BorderStyle, BoxShadow};
    pub use crate::ui::syntax::{Syntax, SyntaxColors, TokenKind};
    pub use crate::ui::theme::{
        self, clear_overrides, override_theme, remove_override, set_theme, OverrideId, Theme, WindowStyle,
    };
    pub use crate::ui::timer::{after, every, every_frame, Timer};
    pub use crate::ui::wake::{on_wake, Waker};
    pub use crate::ui::widget::{
        Action, Align, Constraints, Cursor, DragFn, Input, Key, Sizing, TextEdit, TextInput, TextKind, Widget,
        WidgetBase,
    };
    pub use crate::ui::widgets::MatchMode;
    pub use crate::ui::widgets::{
        Accordion, Alert, AlertKind, AutoComplete, Axis, Badge, BadgeKind, BarList, BarSegment, Button, Calendar,
        Candle, CellKind, CellStyle, Chart, CheckBox, CodeBlock, ColorPicker, ColumnType, ComboBox, Date, DatePicker,
        Dialog, Dock, DockPanel, Flow, Grid, GridLines, IconPosition, Image, ImageFit, Label, ListView, Loader,
        LoaderKind, Menu, MenuItem, NumberBox, Panel, PieChart, ProgressBar, RadarChart, RadioGroup, Rating,
        ScatterChart, ScatterSeries, ScrollView, SelectionMode, SelectionUnit, Separator, Series, Slider, SortOrder,
        SparkKind, Sparkline, Stack, Switch, SwitchSide, TabPanel, Table, TableLayout, TableSource, TextArea, TextBox,
        Toast, ToastKind, ToastPosition, Tooltip, TreeId, TreeItem, TreeView, Weekday,
    };
    pub use crate::ui::widgets::{Aggregate, CellFormat, Condition, FormatRule};
    pub use crate::ui::widgets::{
        AlertStyle, Avatar, AvatarGroup, AvatarShape, AvatarStatus, BadgeSize, Breadcrumbs, EmptyState, Kbd,
        SeparatorStyle, Stat,
    };
    pub use crate::ui::widgets::{
        AspectRatio, Card, Center, Expander, GridTrack, GroupBox, Justify, ScrollBars, SplitPane, Splitter,
    };
    pub use crate::ui::widgets::{
        ButtonGroup, ButtonVariant, CheckGroup, CheckState, ControlSize, GroupMode, SplitButton,
    };
    pub use crate::ui::widgets::{CalendarView, DatePreset, Locale, ParseDateError, Time, TimePicker};
    pub use crate::ui::widgets::{ChartHit, Marker, StackMode};
    pub use crate::ui::widgets::{DialogKind, DialogSize, Drawer, DrawerSide, MenuBar, Placement, Popover};
    pub use crate::ui::widgets::{Drawing, NavColors, NavItem};
    pub use crate::ui::widgets::{DropPosition, ListItem};
    pub use crate::ui::widgets::{FunnelChart, Gauge, Heatmap, ScatterHit};
    pub use crate::ui::widgets::{ProgressKind, ProgressLabel, ProgressRing, RangeSlider, Skeleton, ThumbLabel};
    pub use crate::ui::widgets::{TabPosition, TabStyle};
    pub use crate::ui::window::{run, set_app_id, show, Window, WindowIcon, WindowRef};
}
