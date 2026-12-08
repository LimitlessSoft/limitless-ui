//! Window decorations ("chrome"): the title bar, its buttons, and the border.
//!
//! ```no_run
//! use limitless_ui::prelude::*;
//!
//! let window = Window::new("Custom chrome").decorations(Decorations::Custom(
//!     TitleBar::new()
//!         .height(36.0)
//!         .background(Color::rgb(0x15161A))
//!         .center_title(true)
//!         .maximize(false),
//! ));
//! ```

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::ui::theme;

/// Width of each title bar button.
const BUTTON_W: f32 = 46.0;
/// How far in from the window edge the resize handles reach.
const EDGE: f32 = 6.0;
/// Corners are easier to grab: their handles reach further along the edges.
const CORNER: f32 = 14.0;
/// Space left of the title text.
const TITLE_PAD: f32 = 12.0;

/// Who draws the window's title bar and border.
#[derive(Clone, Debug, Default)]
pub enum Decorations {
    /// The desktop environment's own title bar and border (the default).
    #[default]
    System,
    /// No OS decorations; we draw this title bar ourselves.
    Custom(TitleBar),
    /// No title bar or border at all. The window can still be resized from
    /// its edges if it is resizable, but not moved by the user.
    None,
}

/// Looks and buttons of a title bar drawn by `Decorations::Custom`.
#[derive(Clone, Debug)]
pub struct TitleBar {
    height: f32,
    // Colors left `None` follow the current theme.
    background: Option<Color>,
    text: Option<Color>,
    center_title: bool,
    minimize: bool,
    maximize: bool,
    close: bool,
    button_hover: Option<Color>,
    close_hover: Color,
    show_border: bool,
    border: Option<Color>,
}

impl Default for TitleBar {
    fn default() -> Self {
        Self {
            height: 32.0,
            background: None,
            text: None,
            center_title: false,
            minimize: true,
            maximize: true,
            close: true,
            button_hover: None,
            close_hover: Color::rgb(0xE81123),
            show_border: true,
            border: None,
        }
    }
}

impl TitleBar {
    pub fn new() -> Self {
        Self::default()
    }

    /// Height in logical pixels (default 32).
    pub fn height(mut self, height: f32) -> Self {
        self.height = height.max(0.0);
        self
    }

    pub fn background(mut self, color: Color) -> Self {
        self.background = Some(color);
        self
    }

    /// Color of the title and the button icons.
    pub fn text_color(mut self, color: Color) -> Self {
        self.text = Some(color);
        self
    }

    /// Center the title instead of putting it at the left.
    pub fn center_title(mut self, center: bool) -> Self {
        self.center_title = center;
        self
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

    /// Background of the minimize/maximize buttons under the pointer.
    pub fn button_hover(mut self, color: Color) -> Self {
        self.button_hover = Some(color);
        self
    }

    /// Background of the close button under the pointer (default red).
    pub fn close_hover(mut self, color: Color) -> Self {
        self.close_hover = color;
        self
    }

    /// Color of the 1px border around the window (default: the theme's).
    /// Hidden while the window is maximized.
    pub fn border(mut self, color: Color) -> Self {
        self.border = Some(color);
        self.show_border = true;
        self
    }

    /// Draw no border around the window.
    pub fn no_border(mut self) -> Self {
        self.show_border = false;
        self
    }

    fn border_width(&self, maximized: bool) -> f32 {
        if self.show_border && !maximized {
            1.0
        } else {
            0.0
        }
    }

    /// The buttons that are shown, right to left, with their rects.
    /// Maximize is hidden while the window is not resizable.
    fn buttons(&self, size: Size, maximized: bool, resizable: bool) -> Vec<(ChromeButton, Rect)> {
        let b = self.border_width(maximized);
        let mut right = size.w - b;
        let mut out = Vec::new();
        for (button, shown) in [
            (ChromeButton::Close, self.close),
            (ChromeButton::Maximize, self.maximize && resizable),
            (ChromeButton::Minimize, self.minimize),
        ] {
            if shown {
                right -= BUTTON_W;
                out.push((
                    button,
                    Rect::new(Point::new(right, b), Size::new(BUTTON_W, self.height)),
                ));
            }
        }
        out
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

    /// Where the window's widgets go, inside the title bar and border.
    pub(crate) fn content_rect(&self, size: Size, maximized: bool) -> Rect {
        match self {
            Decorations::Custom(bar) => {
                let b = bar.border_width(maximized);
                Rect::new(
                    Point::new(b, b + bar.height),
                    Size::new(
                        (size.w - 2.0 * b).max(0.0),
                        (size.h - 2.0 * b - bar.height).max(0.0),
                    ),
                )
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
            let b = bar.border_width(maximized);
            if at.y >= b && at.y < b + bar.height {
                for (button, rect) in bar.buttons(size, maximized, resizable) {
                    if rect.contains(at) {
                        return Hit::Button(button);
                    }
                }
                return Hit::Caption;
            }
        }
        Hit::Content
    }

    /// Draw the title bar and border. `mouse` is the pointer position (for
    /// hover), `pressed` the title bar button held down, if any.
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
        let fg = bar.text.unwrap_or(theme.text);
        let b = bar.border_width(maximized);
        let bar_rect = Rect::new(Point::new(b, b), Size::new(size.w - 2.0 * b, bar.height));
        canvas.fill_rect(bar_rect, bar.background.unwrap_or(theme.surface));

        let buttons = bar.buttons(size, maximized, resizable);
        let buttons_w = buttons.len() as f32 * BUTTON_W;

        // Title, clipped so it never runs under the buttons.
        let text = canvas.text();
        let measured = text.measure(title, theme.font_size);
        let x = if bar.center_title {
            (size.w - measured.w) / 2.0
        } else {
            b + TITLE_PAD
        };
        let y = b + (bar.height - measured.h) / 2.0;
        let clip = Rect::new(
            bar_rect.origin(),
            Size::new((bar_rect.w - buttons_w).max(0.0), bar.height),
        );
        canvas.with_clip(clip, |c| {
            c.draw_text(title, Point::new(x, y), theme.font_size, fg);
        });

        for (button, rect) in buttons {
            let hovered = mouse.is_some_and(|m| rect.contains(m));
            if hovered || pressed == Some(button) {
                let bg = if button == ChromeButton::Close {
                    bar.close_hover
                } else {
                    bar.button_hover.unwrap_or(theme.hover)
                };
                canvas.fill_rect(rect, bg);
            }
            let icon = if button == ChromeButton::Close && hovered {
                Color::rgb(0xFFFFFF)
            } else {
                fg
            };
            paint_icon(canvas, button, rect, maximized, icon);
        }

        if b > 0.0 {
            let color = bar.border.unwrap_or(theme.border);
            let (w, h) = (size.w, size.h);
            canvas.fill_rect(Rect::new(Point::ZERO, Size::new(w, 1.0)), color);
            canvas.fill_rect(
                Rect::new(Point::new(0.0, h - 1.0), Size::new(w, 1.0)),
                color,
            );
            canvas.fill_rect(Rect::new(Point::ZERO, Size::new(1.0, h)), color);
            canvas.fill_rect(
                Rect::new(Point::new(w - 1.0, 0.0), Size::new(1.0, h)),
                color,
            );
        }
    }
}

fn edge_at(at: Point, size: Size) -> Option<Edge> {
    let near = |d: f32, reach: f32| d >= 0.0 && d < reach;
    let (left, right, top, bottom) = (at.x, size.w - at.x, at.y, size.h - at.y);
    // Corners first: within EDGE of one side and CORNER of the other.
    let corner =
        |a: f32, b: f32| (near(a, EDGE) && near(b, CORNER)) || (near(a, CORNER) && near(b, EDGE));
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
fn paint_icon(
    canvas: &mut Canvas,
    button: ChromeButton,
    rect: Rect,
    maximized: bool,
    color: Color,
) {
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
            outline(
                canvas,
                Rect::new(Point::new(x, y + 2.0), Size::new(S - 2.0, S - 2.0)),
                color,
            );
            canvas.fill_rect(
                Rect::new(Point::new(x + 2.0, y), Size::new(S - 2.0, 1.0)),
                color,
            );
            canvas.fill_rect(
                Rect::new(Point::new(x + S - 1.0, y), Size::new(1.0, S - 2.0)),
                color,
            );
        }
        ChromeButton::Maximize => {
            outline(canvas, Rect::new(Point::new(x, y), Size::new(S, S)), color);
        }
        ChromeButton::Close => {
            line(
                canvas,
                Point::new(x, y),
                Point::new(x + S, y + S),
                1.0,
                color,
            );
            line(
                canvas,
                Point::new(x + S, y),
                Point::new(x, y + S),
                1.0,
                color,
            );
        }
    }
}

fn outline(canvas: &mut Canvas, r: Rect, color: Color) {
    canvas.fill_rect(Rect::new(Point::new(r.x, r.y), Size::new(r.w, 1.0)), color);
    canvas.fill_rect(
        Rect::new(Point::new(r.x, r.y + r.h - 1.0), Size::new(r.w, 1.0)),
        color,
    );
    canvas.fill_rect(Rect::new(Point::new(r.x, r.y), Size::new(1.0, r.h)), color);
    canvas.fill_rect(
        Rect::new(Point::new(r.x + r.w - 1.0, r.y), Size::new(1.0, r.h)),
        color,
    );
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
