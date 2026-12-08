//! Icons: widgets ask for an `Icon` by name, and the current `IconSet`
//! draws it. Swap the set with `set_icons`, e.g. to one from another package.

use std::cell::RefCell;
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect};
use crate::render::canvas::Canvas;

/// The icons widgets can ask for. More will be added over time, so icon
/// sets should draw anything they don't know with `DefaultIcons`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Icon {
    /// ▸ Something closed that can be opened (e.g. an accordion section).
    ChevronRight,
    /// ▾ Something open that can be closed.
    ChevronDown,
    /// A sun: light mode, daytime.
    Sun,
    /// A crescent moon: dark mode, night.
    Moon,
    /// ☰ Three stacked bars: a menu, or something that collapses/expands.
    Menu,
    /// ⓘ An "i" in a ring: information, details, an inspector.
    Info,
    /// A sharp corner: no rounding.
    CornerSquare,
    /// A slightly rounded corner.
    CornerSmall,
    /// A rounded corner.
    CornerMedium,
    /// A very rounded corner.
    CornerLarge,
    /// Two boxes touching: no gap.
    GapNone,
    /// Two boxes a small gap apart.
    GapSmall,
    /// Two boxes a medium gap apart.
    GapMedium,
    /// Two boxes a large gap apart.
    GapLarge,
    /// ✓ A check mark: done, selected, checked.
    Check,
}

/// Distance from `p` to the edge of a rounded box (negative inside).
fn rounded_box_distance(p: Point, center: Point, half_w: f32, half_h: f32, radius: f32) -> f32 {
    let r = radius.min(half_w).min(half_h);
    let qx = (p.x - center.x).abs() - half_w + r;
    let qy = (p.y - center.y).abs() - half_h + r;
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - r
}

/// Draws icons. Implement this in an icon set package:
///
/// ```ignore
/// struct MyIcons;
/// impl IconSet for MyIcons {
///     fn draw(&self, canvas: &mut Canvas, icon: Icon, area: Rect, color: Color) {
///         match icon {
///             Icon::ChevronRight => { /* your drawing */ }
///             _ => DefaultIcons.draw(canvas, icon, area, color),
///         }
///     }
/// }
/// ```
pub trait IconSet {
    /// Draw `icon` centered in `area`, in `color`.
    fn draw(&self, canvas: &mut Canvas, icon: Icon, area: Rect, color: Color);
}

/// The built-in icons, drawn from simple shapes.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultIcons;

impl IconSet for DefaultIcons {
    fn draw(&self, canvas: &mut Canvas, icon: Icon, area: Rect, color: Color) {
        let (cx, cy) = (area.x + area.w / 2.0, area.y + area.h / 2.0);
        let half = area.w.min(area.h) / 2.0;
        let dist = |p: Point, x: f32, y: f32| ((p.x - x).powi(2) + (p.y - y).powi(2)).sqrt();
        match icon {
            Icon::Sun => {
                // A disc and eight short rays around it.
                canvas.fill_shape(area, color, |p| {
                    let r = dist(p, cx, cy);
                    if r <= half * 0.42 {
                        return true;
                    }
                    if !(half * 0.62..=half * 0.98).contains(&r) {
                        return false;
                    }
                    // Within a thin wedge around one of the 8 ray directions.
                    let angle = (p.y - cy).atan2(p.x - cx);
                    let step = std::f32::consts::FRAC_PI_4;
                    let off = (angle / step - (angle / step).round()).abs() * step;
                    off * r <= half * 0.09
                });
                return;
            }
            Icon::Moon => {
                // A disc with a smaller disc bitten out of its upper right.
                let (bx, by) = (cx + half * 0.45, cy - half * 0.35);
                canvas.fill_shape(area, color, |p| {
                    dist(p, cx, cy) <= half * 0.85 && dist(p, bx, by) > half * 0.68
                });
                return;
            }
            Icon::Menu => {
                // Three horizontal bars.
                let bar = (half * 0.28).max(1.0);
                for dy in [-half * 0.7, 0.0, half * 0.7] {
                    let r = Rect::new(
                        Point::new(cx - half, cy + dy - bar / 2.0),
                        crate::base::geometry::Size::new(2.0 * half, bar),
                    );
                    canvas.fill_rect(r, color);
                }
                return;
            }
            Icon::Info => {
                // A ring, with a dot and a stem inside.
                canvas.fill_shape(area, color, |p| {
                    let r = dist(p, cx, cy);
                    if (half * 0.8..=half * 0.98).contains(&r) {
                        return true;
                    }
                    let stem = (p.x - cx).abs() <= half * 0.1;
                    let dot = dist(p, cx, cy - half * 0.38) <= half * 0.13;
                    dot || (stem && (cy - half * 0.12..=cy + half * 0.5).contains(&p.y))
                });
                return;
            }
            Icon::CornerSquare | Icon::CornerSmall | Icon::CornerMedium | Icon::CornerLarge => {
                // The top-left corner of a box drawn as a line, its rounding
                // growing from none to most of the icon.
                let radius = match icon {
                    Icon::CornerSquare => 0.0,
                    Icon::CornerSmall => 0.35,
                    Icon::CornerMedium => 0.75,
                    _ => 1.3,
                } * half;
                let stroke = (half * 0.24).max(1.2);
                let size = 2.0 * half - stroke;
                // A box twice the icon's size, so only its top-left corner shows.
                let (x0, y0) = (cx - half + stroke / 2.0, cy - half + stroke / 2.0);
                let center = Point::new(x0 + size, y0 + size);
                canvas.fill_shape(area, color, |p| {
                    let inside_icon = p.x <= cx + half && p.y <= cy + half;
                    inside_icon && rounded_box_distance(p, center, size, size, radius).abs() <= stroke / 2.0
                });
                return;
            }
            Icon::GapNone | Icon::GapSmall | Icon::GapMedium | Icon::GapLarge => {
                // Two outlined boxes side by side, the gap between them growing.
                let gap = match icon {
                    Icon::GapNone => 0.0,
                    Icon::GapSmall => 0.2,
                    Icon::GapMedium => 0.45,
                    _ => 0.8,
                } * half;
                let stroke = (half * 0.2).max(1.2);
                let box_w = (2.0 * half - gap - stroke) / 2.0;
                let box_h = 2.0 * half * 0.8 - stroke;
                let radius = half * 0.15;
                let left = Point::new(cx - gap / 2.0 - box_w / 2.0, cy);
                let right = Point::new(cx + gap / 2.0 + box_w / 2.0, cy);
                canvas.fill_shape(area, color, |p| {
                    [left, right].iter().any(|&c| {
                        rounded_box_distance(p, c, box_w / 2.0, box_h / 2.0, radius).abs() <= stroke / 2.0
                    })
                });
                return;
            }
            Icon::Check => {
                // Two strokes: a short one down to the corner, a long one up.
                let width = (half * 0.28).max(1.0);
                let corner = Point::new(cx - half * 0.25, cy + half * 0.5);
                canvas.stroke_line(Point::new(cx - half * 0.75, cy), corner, width, color);
                canvas.stroke_line(corner, Point::new(cx + half * 0.8, cy - half * 0.6), width, color);
                return;
            }
            _ => {}
        }
        let (a, b, c) = match icon {
            Icon::ChevronRight => (
                Point::new(cx - half * 0.6, cy - half),
                Point::new(cx - half * 0.6, cy + half),
                Point::new(cx + half * 0.6, cy),
            ),
            Icon::ChevronDown => (
                Point::new(cx - half, cy - half * 0.6),
                Point::new(cx + half, cy - half * 0.6),
                Point::new(cx, cy + half * 0.6),
            ),
            _ => unreachable!("drawn above"),
        };
        canvas.fill_triangle(a, b, c, color);
    }
}

thread_local! {
    static CURRENT: RefCell<Rc<dyn IconSet>> = RefCell::new(Rc::new(DefaultIcons));
}

/// Use `icons` for every icon from now on.
pub fn set_icons(icons: impl IconSet + 'static) {
    CURRENT.with(|c| *c.borrow_mut() = Rc::new(icons));
}

/// Draw `icon` with the current icon set. What widgets call.
pub fn draw(canvas: &mut Canvas, icon: Icon, area: Rect, color: Color) {
    let icons = CURRENT.with(|c| c.borrow().clone());
    icons.draw(canvas, icon, area, color);
}
