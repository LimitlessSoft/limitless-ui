//! Window decorations ("chrome"): the title bar, its buttons, and the border.
//!
//! Its look comes from the theme (`Theme::window`); a `TitleBar` picks
//! which buttons are shown and can override the theme for one window.
//!
//! ```no_run
//! use limitless_ui::prelude::*;
//!
//! // Every custom title bar: taller, centered.
//! override_theme(|t| {
//!     t.window.title_bar_height = 36.0;
//!     t.window.center_title = true;
//! });
//! // This one: no maximize button and its own background.
//! let window = Window::new("Custom chrome").decorations(Decorations::Custom(
//!     TitleBar::new().background(Color::rgb(0x15161A)).maximize(false),
//! ));
//! ```

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::ui::access::TitleButton;
use crate::ui::theme::{self, WindowStyle};

/// How far in from the window edge the resize handles reach.
const EDGE: f32 = 6.0;
/// Corners are easier to grab: their handles reach further along the edges.
const CORNER: f32 = 14.0;
/// Space left of the title text.
const TITLE_PAD: f32 = 12.0;

/// Who draws the window's title bar and border. Windows that don't pick
/// follow the theme (`Theme::window.decorations`).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Decorations {
    /// The desktop environment's own title bar and border.
    #[default]
    System,
    /// No OS decorations; we draw this title bar ourselves.
    Custom(TitleBar),
    /// No title bar or border at all. The window can still be resized from
    /// its edges if it is resizable, but not moved by the user.
    None,
}

/// Buttons of a title bar drawn by `Decorations::Custom`, and changes to
/// the theme's look (`Theme::window`) for this one window. Anything not set
/// here follows the current theme.
#[derive(Clone, Debug, PartialEq)]
pub struct TitleBar {
    minimize: bool,
    maximize: bool,
    close: bool,
    height: Option<f32>,
    background: Option<Color>,
    text: Option<Color>,
    center_title: Option<bool>,
    button_hover: Option<Color>,
    close_hover: Option<Color>,
    border_width: Option<f32>,
    border: Option<Color>,
}

impl Default for TitleBar {
    fn default() -> Self {
        Self {
            minimize: true,
            maximize: true,
            close: true,
            height: None,
            background: None,
            text: None,
            center_title: None,
            button_hover: None,
            close_hover: None,
            border_width: None,
            border: None,
        }
    }
}

impl TitleBar {
    pub fn new() -> Self {
        Self::default()
    }

    /// Show the minimize button (default true).
    pub fn minimize(mut self, show: bool) -> Self {
        self.minimize = show;
        self
    }

    /// Show the maximize/restore button (default true).
    pub fn maximize(mut self, show: bool) -> Self {
        self.maximize = show;
        self
    }

    /// Show the close button (default true).
    pub fn close(mut self, show: bool) -> Self {
        self.close = show;
        self
    }

    /// Height in logical pixels, instead of the theme's.
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height.max(0.0));
        self
    }

    /// Background, instead of the theme's.
    pub fn background(mut self, color: Color) -> Self {
        self.background = Some(color);
        self
    }

    /// Color of the title and the button icons, instead of the theme's.
    pub fn text_color(mut self, color: Color) -> Self {
        self.text = Some(color);
        self
    }

    /// Center the title (or not), instead of following the theme.
    pub fn center_title(mut self, center: bool) -> Self {
        self.center_title = Some(center);
        self
    }

    /// Background of the minimize/maximize buttons under the pointer.
    pub fn button_hover(mut self, color: Color) -> Self {
        self.button_hover = Some(color);
        self
    }

    /// Background of the close button under the pointer.
    pub fn close_hover(mut self, color: Color) -> Self {
        self.close_hover = Some(color);
        self
    }

    /// Color of the border around the window, instead of the theme's.
    /// Shows a 1px border if the theme has none.
    pub fn border(mut self, color: Color) -> Self {
        self.border = Some(color);
        if self.border_width.is_none_or(|w| w <= 0.0) {
            self.border_width = Some(1.0);
        }
        self
    }

    /// Draw no border around the window.
    pub fn no_border(mut self) -> Self {
        self.border_width = Some(0.0);
        self
    }

    /// The theme's window look with this bar's changes applied.
    fn style(&self) -> WindowStyle {
        let mut s = theme::current().window.clone();
        if let Some(v) = self.height {
            s.title_bar_height = v;
        }
        if let Some(v) = self.background {
            s.title_bar = v;
        }
        if let Some(v) = self.text {
            s.title_text = v;
        }
        if let Some(v) = self.center_title {
            s.center_title = v;
        }
        if let Some(v) = self.button_hover {
            s.button_hover = v;
        }
        if let Some(v) = self.close_hover {
            s.close_hover = v;
        }
        if let Some(v) = self.border_width {
            s.border_width = v;
        }
        if let Some(v) = self.border {
            s.border = v;
        }
        s.title_bar_height = s.title_bar_height.max(0.0);
        s.border_width = s.border_width.max(0.0);
        s
    }

    /// The buttons that are shown, right to left, with their rects.
    /// Maximize is hidden while the window is not resizable.
    fn buttons(&self, style: &WindowStyle, size: Size, maximized: bool, resizable: bool) -> Vec<(ChromeButton, Rect)> {
        let b = border_width(style, maximized);
        let mut right = size.w - b;
        let mut out = Vec::new();
        for (button, shown) in [
            (ChromeButton::Close, self.close),
            (ChromeButton::Maximize, self.maximize && resizable),
            (ChromeButton::Minimize, self.minimize),
        ] {
            if shown {
                right -= style.button_width;
                out.push((
                    button,
                    Rect::new(Point::new(right, b), Size::new(style.button_width, style.title_bar_height)),
                ));
            }
        }
        out
    }
}

/// The border is hidden while the window is maximized.
fn border_width(style: &WindowStyle, maximized: bool) -> f32 {
    if maximized {
        0.0
    } else {
        style.border_width
    }
}

/// A button in a custom title bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChromeButton {
    Minimize,
    Maximize,
    Close,
}

/// A window edge or corner the user can drag to resize.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edge {
    N,
    S,
    E,
    W,
    NE,
    NW,
    SE,
    SW,
}

/// What part of the window a point is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hit {
    Resize(Edge),
    /// The title bar outside its buttons: drag to move, double-click to maximize.
    Caption,
    Button(ChromeButton),
    Content,
}

impl Decorations {
    pub(crate) fn is_system(&self) -> bool {
        matches!(self, Decorations::System)
    }

    /// These without a minimize button.
    #[cfg(any(test, target_os = "macos"))]
    pub(crate) fn without_minimize(self) -> Self {
        match self {
            Decorations::Custom(bar) => Decorations::Custom(bar.minimize(false)),
            other => other,
        }
    }

    /// Where the window's widgets go, inside the title bar and border.
    pub(crate) fn content_rect(&self, size: Size, maximized: bool) -> Rect {
        match self {
            Decorations::Custom(bar) => {
                let style = bar.style();
                let (b, h) = (border_width(&style, maximized), style.title_bar_height);
                Rect::new(Point::new(b, b + h), Size::new((size.w - 2.0 * b).max(0.0), (size.h - 2.0 * b - h).max(0.0)))
            }
            _ => Rect::new(Point::ZERO, size),
        }
    }

    pub(crate) fn hit(&self, at: Point, size: Size, maximized: bool, resizable: bool) -> Hit {
        if self.is_system() {
            return Hit::Content;
        }
        if resizable && !maximized {
            if let Some(edge) = edge_at(at, size) {
                return Hit::Resize(edge);
            }
        }
        if let Decorations::Custom(bar) = self {
            let style = bar.style();
            let b = border_width(&style, maximized);
            if at.y >= b && at.y < b + style.title_bar_height {
                for (button, rect) in bar.buttons(&style, size, maximized, resizable) {
                    if rect.contains(at) {
                        return Hit::Button(button);
                    }
                }
                return Hit::Caption;
            }
        }
        Hit::Content
    }

    /// The title bar's buttons as screen readers get them, from the left.
    pub(crate) fn access_buttons(
        &self,
        size: Size,
        maximized: bool,
        resizable: bool,
    ) -> Vec<(ChromeButton, TitleButton)> {
        let Decorations::Custom(bar) = self else { return Vec::new() };
        let buttons = bar.buttons(&bar.style(), size, maximized, resizable).into_iter().rev();
        let named = buttons.map(|(button, rect)| {
            let name = match button {
                ChromeButton::Minimize => "Minimize",
                ChromeButton::Maximize if maximized => "Restore",
                ChromeButton::Maximize => "Maximize",
                ChromeButton::Close => "Close",
            };
            (button, TitleButton { name, rect })
        });
        named.collect()
    }

    /// Draw the title bar and border. `mouse` is the pointer position (for
    /// hover), `pressed` the title bar button held down, if any.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paint(
        &self,
        canvas: &mut Canvas,
        title: &str,
        size: Size,
        maximized: bool,
        resizable: bool,
        mouse: Option<Point>,
        pressed: Option<ChromeButton>,
    ) {
        let Decorations::Custom(bar) = self else {
            return;
        };
        let theme = theme::current();
        let style = bar.style();
        let fg = style.title_text;
        let b = border_width(&style, maximized);
        let height = style.title_bar_height;
        let bar_rect = Rect::new(Point::new(b, b), Size::new(size.w - 2.0 * b, height));
        canvas.fill_rect(bar_rect, style.title_bar);

        let buttons = bar.buttons(&style, size, maximized, resizable);
        let buttons_w = buttons.len() as f32 * style.button_width;

        // Title, clipped so it never runs under the buttons.
        let text = canvas.text();
        let measured = text.measure(title, theme.font_size);
        let x = if style.center_title { (size.w - measured.w) / 2.0 } else { b + TITLE_PAD };
        let y = b + (height - measured.h) / 2.0;
        let clip = Rect::new(bar_rect.origin(), Size::new((bar_rect.w - buttons_w).max(0.0), height));
        canvas.with_clip(clip, |c| {
            c.draw_text(title, Point::new(x, y), theme.font_size, fg);
        });

        for (button, rect) in buttons {
            let hovered = mouse.is_some_and(|m| rect.contains(m));
            let close = button == ChromeButton::Close;
            if hovered || pressed == Some(button) {
                let bg = if close { style.close_hover } else { style.button_hover };
                canvas.fill_rect(rect, bg);
            }
            let icon = if close && hovered { style.on_close_hover } else { fg };
            paint_icon(canvas, button, rect, maximized, icon);
        }

        if b > 0.0 {
            let color = style.border;
            let (w, h) = (size.w, size.h);
            canvas.fill_rect(Rect::new(Point::ZERO, Size::new(w, b)), color);
            canvas.fill_rect(Rect::new(Point::new(0.0, h - b), Size::new(w, b)), color);
            canvas.fill_rect(Rect::new(Point::ZERO, Size::new(b, h)), color);
            canvas.fill_rect(Rect::new(Point::new(w - b, 0.0), Size::new(b, h)), color);
        }
    }
}

fn edge_at(at: Point, size: Size) -> Option<Edge> {
    let near = |d: f32, reach: f32| d >= 0.0 && d < reach;
    let (left, right, top, bottom) = (at.x, size.w - at.x, at.y, size.h - at.y);
    // Corners first: within EDGE of one side and CORNER of the other.
    let corner = |a: f32, b: f32| (near(a, EDGE) && near(b, CORNER)) || (near(a, CORNER) && near(b, EDGE));
    if corner(top, left) {
        Some(Edge::NW)
    } else if corner(top, right) {
        Some(Edge::NE)
    } else if corner(bottom, left) {
        Some(Edge::SW)
    } else if corner(bottom, right) {
        Some(Edge::SE)
    } else if near(top, EDGE) {
        Some(Edge::N)
    } else if near(bottom, EDGE) {
        Some(Edge::S)
    } else if near(left, EDGE) {
        Some(Edge::W)
    } else if near(right, EDGE) {
        Some(Edge::E)
    } else {
        None
    }
}

/// The minimize / maximize / restore / close glyph, 10px, centered in `rect`.
fn paint_icon(canvas: &mut Canvas, button: ChromeButton, rect: Rect, maximized: bool, color: Color) {
    const S: f32 = 10.0;
    let cx = (rect.x + rect.w / 2.0).round();
    let cy = (rect.y + rect.h / 2.0).round();
    let (x, y) = (cx - S / 2.0, cy - S / 2.0);
    match button {
        ChromeButton::Minimize => {
            canvas.fill_rect(Rect::new(Point::new(x, cy), Size::new(S, 1.0)), color);
        }
        ChromeButton::Maximize if maximized => {
            // Restore: a square with another peeking out behind it.
            outline(canvas, Rect::new(Point::new(x, y + 2.0), Size::new(S - 2.0, S - 2.0)), color);
            canvas.fill_rect(Rect::new(Point::new(x + 2.0, y), Size::new(S - 2.0, 1.0)), color);
            canvas.fill_rect(Rect::new(Point::new(x + S - 1.0, y), Size::new(1.0, S - 2.0)), color);
        }
        ChromeButton::Maximize => {
            outline(canvas, Rect::new(Point::new(x, y), Size::new(S, S)), color);
        }
        ChromeButton::Close => {
            line(canvas, Point::new(x, y), Point::new(x + S, y + S), 1.0, color);
            line(canvas, Point::new(x + S, y), Point::new(x, y + S), 1.0, color);
        }
    }
}

fn outline(canvas: &mut Canvas, r: Rect, color: Color) {
    canvas.fill_rect(Rect::new(Point::new(r.x, r.y), Size::new(r.w, 1.0)), color);
    canvas.fill_rect(Rect::new(Point::new(r.x, r.y + r.h - 1.0), Size::new(r.w, 1.0)), color);
    canvas.fill_rect(Rect::new(Point::new(r.x, r.y), Size::new(1.0, r.h)), color);
    canvas.fill_rect(Rect::new(Point::new(r.x + r.w - 1.0, r.y), Size::new(1.0, r.h)), color);
}

/// A straight line `width` thick, as two triangles.
fn line(canvas: &mut Canvas, a: Point, b: Point, width: f32, color: Color) {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len = (dx * dx + dy * dy).sqrt().max(f32::EPSILON);
    let (nx, ny) = (-dy / len * width / 2.0, dx / len * width / 2.0);
    let p1 = Point::new(a.x + nx, a.y + ny);
    let p2 = Point::new(a.x - nx, a.y - ny);
    let p3 = Point::new(b.x - nx, b.y - ny);
    let p4 = Point::new(b.x + nx, b.y + ny);
    canvas.fill_triangle(p1, p2, p3, color);
    canvas.fill_triangle(p1, p3, p4, color);
}
