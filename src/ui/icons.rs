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
            Icon::Sun | Icon::Moon | Icon::Menu | Icon::Info => unreachable!("drawn above"),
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
