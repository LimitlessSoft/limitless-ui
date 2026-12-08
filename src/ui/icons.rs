//! Icons: widgets ask for an `Icon` by name, and the current `IconSet`
//! draws it. Swap the set with `set_icons`, e.g. to one from another package.

use std::cell::RefCell;
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;

/// The icons widgets can ask for. More will be added over time, so icon
/// sets should draw anything they don't know with `DefaultIcons`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Icon {
    /// ▸ Something closed that can be opened (e.g. an accordion section).
    ChevronRight,
    /// ◂ Back, or the previous item (e.g. a calendar's previous month).
    ChevronLeft,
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
    /// A "T": text, a label.
    Text,
    /// A framed picture with hills and a sun.
    Image,
    /// A box with a tab on its top edge.
    Tabs,
    /// Two header bars with an open section between: an accordion.
    Rows,
    /// A box with a scrollbar.
    Scroll,
    /// A line between two blocks.
    Separator,
    /// A rounded button.
    Button,
    /// An on/off switch.
    Toggle,
    /// A selected radio button.
    Radio,
    /// "#": numbers.
    Hash,
    /// A calendar page.
    Calendar,
    /// "</>": code.
    Code,
    /// A bulleted list.
    List,
    /// A speech bubble.
    Tooltip,
    /// A dialog box with a button.
    Dialog,
    /// A bell: notifications.
    Bell,
    /// A bar chart.
    Chart,
    /// A window with a title bar.
    Window,
    /// "+": add, new.
    Plus,
    /// A plain frame.
    Frame,
    /// A box split into panes: layout, containers.
    Layout,
    /// A text field with a caret.
    Input,
    /// Two stacked boxes: layers, overlays.
    Layers,
    /// A grid with a header row: tables.
    Table,
    /// ★ A solid five-pointed star: a rating, a favorite.
    Star,
    /// ♥ A solid heart: a like, a favorite.
    Heart,
    /// ⚠ A triangle with "!": a warning.
    Warning,
    /// ⓧ A ring with an "×" inside: an error.
    Error,
    /// × Two crossed strokes: close, dismiss.
    Close,
    /// ◌ Three quarters of a ring: loading, busy.
    Loader,
    /// A rising line: a line chart.
    LineChart,
    /// A filled area under a line: an area chart.
    AreaChart,
    /// Horizontal bars of falling length: a ranked bar list.
    BarList,
    /// One bar split into parts: shares of a whole.
    BarSegment,
    /// A disc with one slice pulled out: a pie chart.
    PieChart,
    /// A ring with a gap: a donut chart.
    DonutChart,
    /// A filled shape inside a pentagon: a radar chart.
    RadarChart,
    /// Scattered dots: a scatter chart.
    ScatterChart,
    /// A thin zigzag ending in a dot: a sparkline.
    Sparkline,
    /// ⧉ Two overlapping sheets: copy to the clipboard.
    Copy,
    /// A magnifying glass: search.
    Search,
    /// An open eye: show hidden text (a password).
    Eye,
    /// A crossed-out eye: hide the text again.
    EyeOff,
    /// A folder with a tab: a directory in a file tree.
    Folder,
    /// A sheet with a folded corner: a file.
    File,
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
        if draw_more(canvas, icon, area, color) {
            return;
        }
        let (a, b, c) = match icon {
            Icon::ChevronRight => (
                Point::new(cx - half * 0.6, cy - half),
                Point::new(cx - half * 0.6, cy + half),
                Point::new(cx + half * 0.6, cy),
            ),
            Icon::ChevronLeft => (
                Point::new(cx + half * 0.6, cy - half),
                Point::new(cx + half * 0.6, cy + half),
                Point::new(cx - half * 0.6, cy),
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

/// The newer, mostly outlined icons. Returns false for icons drawn elsewhere.
fn draw_more(canvas: &mut Canvas, icon: Icon, area: Rect, color: Color) -> bool {
    use crate::base::geometry::Size;
    let (cx, cy) = (area.x + area.w / 2.0, area.y + area.h / 2.0);
    let h = area.w.min(area.h) / 2.0;
    let sw = (h * 0.2).max(1.2);
    let at = |x: f32, y: f32| Point::new(cx + x * h, cy + y * h);
    let dist = |p: Point, q: Point| ((p.x - q.x).powi(2) + (p.y - q.y).powi(2)).sqrt();
    // Is `p` on the outline of a rounded box (center and half sizes in units of `h`)?
    let outline = move |p: Point, x: f32, y: f32, hw: f32, hh: f32, r: f32| {
        rounded_box_distance(p, at(x, y), hw * h, hh * h, r * h).abs() <= sw / 2.0
    };
    let inside = move |p: Point, x: f32, y: f32, hw: f32, hh: f32, r: f32| {
        rounded_box_distance(p, at(x, y), hw * h, hh * h, r * h) <= 0.0
    };
    let line = |canvas: &mut Canvas, x0: f32, y0: f32, x1: f32, y1: f32| {
        canvas.stroke_line(at(x0, y0), at(x1, y1), sw, color);
    };
    match icon {
        Icon::Text => {
            canvas.stroke_line(at(-0.75, -0.75), at(0.75, -0.75), sw * 1.3, color);
            canvas.stroke_line(at(0.0, -0.75), at(0.0, 0.85), sw * 1.3, color);
        }
        Icon::Image => {
            canvas.fill_shape(area, color, |p| outline(p, 0.0, 0.0, 0.9, 0.75, 0.15));
            canvas.fill_triangle(at(-0.65, 0.55), at(-0.15, -0.15), at(0.35, 0.55), color);
            canvas.fill_triangle(at(0.0, 0.55), at(0.33, 0.12), at(0.66, 0.55), color);
            canvas.fill_shape(area, color, |p| dist(p, at(0.4, -0.3)) <= 0.17 * h);
        }
        Icon::Tabs => {
            canvas.fill_shape(area, color, |p| {
                outline(p, 0.0, 0.22, 0.9, 0.65, 0.12)
                    || (outline(p, -0.5, -0.65, 0.4, 0.22, 0.1) && p.y <= cy - 0.43 * h)
                    || inside(p, -0.5, -0.32, 0.4, 0.12, 0.0)
            });
        }
        Icon::Rows => {
            canvas.fill_shape(area, color, |p| {
                inside(p, 0.0, -0.72, 0.9, 0.22, 0.12)
                    || outline(p, 0.15, 0.0, 0.75, 0.3, 0.1)
                    || inside(p, 0.0, 0.72, 0.9, 0.22, 0.12)
            });
        }
        Icon::Scroll => {
            canvas.fill_shape(area, color, |p| outline(p, 0.0, 0.0, 0.9, 0.85, 0.15));
            for y in [-0.4, 0.0, 0.4] {
                line(canvas, -0.5, y, 0.1, y);
            }
            canvas.stroke_line(at(0.52, -0.45), at(0.52, 0.0), sw * 1.3, color);
        }
        Icon::Separator => {
            canvas.fill_shape(area, color, |p| {
                inside(p, 0.0, -0.62, 0.65, 0.22, 0.1) || inside(p, 0.0, 0.62, 0.65, 0.22, 0.1)
            });
            line(canvas, -0.95, 0.0, 0.95, 0.0);
        }
        Icon::Button => {
            canvas.fill_shape(area, color, |p| outline(p, 0.0, 0.0, 0.92, 0.55, 0.3));
            line(canvas, -0.4, 0.0, 0.4, 0.0);
        }
        Icon::Toggle => {
            canvas.fill_shape(area, color, |p| {
                outline(p, 0.0, 0.0, 0.92, 0.52, 0.52) || dist(p, at(0.4, 0.0)) <= 0.28 * h
            });
        }
        Icon::Radio => {
            canvas.fill_shape(area, color, |p| {
                let r = dist(p, at(0.0, 0.0));
                (r - 0.85 * h).abs() <= sw / 2.0 || r <= 0.38 * h
            });
        }
        Icon::Hash => {
            line(canvas, -0.15, -0.85, -0.4, 0.85);
            line(canvas, 0.4, -0.85, 0.15, 0.85);
            line(canvas, -0.8, -0.32, 0.85, -0.32);
            line(canvas, -0.85, 0.32, 0.8, 0.32);
        }
        Icon::Calendar => {
            canvas.fill_shape(area, color, |p| {
                outline(p, 0.0, 0.1, 0.9, 0.8, 0.15)
                    || (inside(p, 0.0, 0.1, 0.9, 0.8, 0.15) && p.y <= cy - 0.3 * h)
            });
            line(canvas, -0.45, -0.95, -0.45, -0.6);
            line(canvas, 0.45, -0.95, 0.45, -0.6);
            canvas.fill_shape(area, color, |p| {
                [(-0.4, 0.15), (0.0, 0.15), (0.4, 0.15), (-0.4, 0.5), (0.0, 0.5)]
                    .iter()
                    .any(|&(x, y)| dist(p, at(x, y)) <= 0.12 * h)
            });
        }
        Icon::Code => {
            line(canvas, -0.4, -0.55, -0.9, 0.0);
            line(canvas, -0.9, 0.0, -0.4, 0.55);
            line(canvas, 0.4, -0.55, 0.9, 0.0);
            line(canvas, 0.9, 0.0, 0.4, 0.55);
            line(canvas, 0.15, -0.75, -0.15, 0.75);
        }
        Icon::List => {
            for y in [-0.6, 0.0, 0.6] {
                canvas.fill_shape(area, color, |p| dist(p, at(-0.75, y)) <= 0.15 * h);
                line(canvas, -0.35, y, 0.9, y);
            }
        }
        Icon::Tooltip => {
            canvas.fill_shape(area, color, |p| {
                let gap = (p.x - cx).abs() <= 0.25 * h && p.y > cy;
                outline(p, 0.0, -0.2, 0.92, 0.58, 0.2) && !gap
            });
            line(canvas, -0.27, 0.38, 0.0, 0.85);
            line(canvas, 0.0, 0.85, 0.27, 0.38);
        }
        Icon::Dialog => {
            canvas.fill_shape(area, color, |p| {
                outline(p, 0.0, 0.0, 0.92, 0.8, 0.15) || inside(p, 0.4, 0.4, 0.3, 0.14, 0.08)
            });
            line(canvas, -0.92, -0.35, 0.92, -0.35);
        }
        Icon::Bell => {
            canvas.fill_shape(area, color, |p| {
                let dome = dist(p, at(0.0, -0.15)) <= 0.58 * h && p.y <= cy - 0.15 * h;
                let body = (p.x - cx).abs() <= 0.58 * h && (cy - 0.15 * h..=cy + 0.45 * h).contains(&p.y);
                let lip = (p.x - cx).abs() <= 0.88 * h && (cy + 0.4 * h..=cy + 0.6 * h).contains(&p.y);
                let clapper = dist(p, at(0.0, 0.8)) <= 0.18 * h;
                let nub = dist(p, at(0.0, -0.8)) <= 0.13 * h;
                dome || body || lip || clapper || nub
            });
        }
        Icon::Chart => {
            for (x, top) in [(-0.6, 0.1), (0.0, -0.8), (0.6, -0.3)] {
                let r = Rect::new(
                    at(x - 0.18, top),
                    Size::new(0.36 * h, (0.85 - top) * h),
                );
                canvas.fill_rounded_rect(r, 0.06 * h, color);
            }
        }
        Icon::Window => {
            canvas.fill_shape(area, color, |p| {
                outline(p, 0.0, 0.0, 0.92, 0.8, 0.15)
                    || (inside(p, 0.0, 0.0, 0.92, 0.8, 0.15) && p.y <= cy - 0.35 * h)
            });
        }
        Icon::Plus => {
            canvas.stroke_line(at(0.0, -0.8), at(0.0, 0.8), sw * 1.2, color);
            canvas.stroke_line(at(-0.8, 0.0), at(0.8, 0.0), sw * 1.2, color);
        }
        Icon::Frame => {
            canvas.fill_shape(area, color, |p| outline(p, 0.0, 0.0, 0.9, 0.75, 0.15));
        }
        Icon::Layout => {
            canvas.fill_shape(area, color, |p| outline(p, 0.0, 0.0, 0.92, 0.85, 0.15));
            line(canvas, -0.25, -0.85, -0.25, 0.85);
            line(canvas, -0.25, 0.0, 0.92, 0.0);
        }
        Icon::Input => {
            canvas.fill_shape(area, color, |p| outline(p, 0.0, 0.0, 0.92, 0.55, 0.15));
            line(canvas, -0.45, -0.28, -0.45, 0.28);
        }
        Icon::Layers => {
            canvas.fill_shape(area, color, |p| {
                (outline(p, 0.25, -0.25, 0.65, 0.55, 0.15) && !inside(p, -0.2, 0.25, 0.75, 0.65, 0.2))
                    || inside(p, -0.2, 0.25, 0.65, 0.55, 0.15)
            });
        }
        Icon::Table => {
            canvas.fill_shape(area, color, |p| outline(p, 0.0, 0.0, 0.9, 0.8, 0.15));
            line(canvas, -0.9, -0.3, 0.9, -0.3);
            line(canvas, -0.9, 0.25, 0.9, 0.25);
            line(canvas, -0.2, -0.8, -0.2, 0.8);
        }
        Icon::Star => {
            // Ten corners alternating between the outer and inner radius,
            // starting at the top; nudged down so it sits centered.
            let corners: Vec<Point> = (0..10)
                .map(|i| {
                    let r = if i % 2 == 0 { 1.0 } else { 0.42 };
                    let a = std::f32::consts::PI * (i as f32 / 5.0 - 0.5);
                    at(r * a.cos(), r * a.sin() + 0.1)
                })
                .collect();
            canvas.fill_shape(area, color, |p| {
                // Even-odd ray cast.
                let mut inside = false;
                for (i, a) in corners.iter().enumerate() {
                    let b = corners[(i + 1) % corners.len()];
                    if (a.y > p.y) != (b.y > p.y)
                        && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y)
                    {
                        inside = !inside;
                    }
                }
                inside
            });
        }
        Icon::Heart => {
            // The curve (x² + y² - 1)³ = x²y³, scaled to fill the square.
            canvas.fill_shape(area, color, |p| {
                let x = (p.x - cx) / h * 1.16;
                let y = (cy - p.y) / h * 1.13 + 0.12;
                (x * x + y * y - 1.0).powi(3) - x * x * y * y * y <= 0.0
            });
        }
        Icon::Warning => {
            // A triangle outline, with a stem and a dot inside.
            let (top, left, right) = (at(0.0, -0.9), at(-0.95, 0.8), at(0.95, 0.8));
            canvas.stroke_line(top, left, sw, color);
            canvas.stroke_line(left, right, sw, color);
            canvas.stroke_line(right, top, sw, color);
            canvas.stroke_line(at(0.0, -0.35), at(0.0, 0.22), sw, color);
            canvas.fill_shape(area, color, |p| dist(p, at(0.0, 0.5)) <= 0.12 * h);
        }
        Icon::Error => {
            canvas.fill_shape(area, color, |p| (dist(p, at(0.0, 0.0)) - 0.85 * h).abs() <= sw / 2.0);
            line(canvas, -0.35, -0.35, 0.35, 0.35);
            line(canvas, -0.35, 0.35, 0.35, -0.35);
        }
        Icon::Close => {
            line(canvas, -0.7, -0.7, 0.7, 0.7);
            line(canvas, -0.7, 0.7, 0.7, -0.7);
        }
        Icon::Loader => {
            // A ring with its upper-right quarter missing.
            canvas.fill_shape(area, color, |p| {
                (dist(p, at(0.0, 0.0)) - 0.8 * h).abs() <= sw / 2.0 && !(p.x > cx && p.y < cy)
            });
        }
        Icon::LineChart => {
            let pts = [at(-0.9, 0.55), at(-0.35, -0.05), at(0.15, 0.3), at(0.9, -0.6)];
            for w in pts.windows(2) {
                canvas.stroke_line(w[0], w[1], sw, color);
            }
            line(canvas, -0.95, 0.9, 0.95, 0.9);
        }
        Icon::AreaChart => {
            let top = [at(-0.95, 0.2), at(-0.35, -0.35), at(0.15, 0.05), at(0.95, -0.7)];
            let mut shape = top.to_vec();
            shape.extend([at(0.95, 0.9), at(-0.95, 0.9)]);
            canvas.fill_shape(area, Color { a: color.a / 2, ..color }, |p| in_polygon(p, &shape));
            for w in top.windows(2) {
                canvas.stroke_line(w[0], w[1], sw, color);
            }
        }
        Icon::BarList => {
            for (y, len) in [(-0.6, 1.8), (0.0, 1.2), (0.6, 0.65)] {
                let r = Rect::new(at(-0.9, y - 0.2), Size::new(len * h, 0.4 * h));
                canvas.fill_rounded_rect(r, 0.08 * h, color);
            }
        }
        Icon::BarSegment => {
            for (x0, x1) in [(-0.95, -0.2), (-0.05, 0.4), (0.55, 0.95)] {
                let r = Rect::new(at(x0, -0.25), Size::new((x1 - x0) * h, 0.5 * h));
                canvas.fill_rounded_rect(r, 0.1 * h, color);
            }
            canvas.fill_triangle(at(0.05, -0.8), at(0.35, -0.8), at(0.2, -0.5), color);
        }
        Icon::PieChart => {
            // Three quarters of a disc, and the last quarter pulled out.
            let (c, out) = (at(-0.08, 0.08), at(0.08, -0.08));
            canvas.fill_shape(area, color, |p| {
                let main = dist(p, c) <= 0.82 * h && !(p.x > c.x && p.y < c.y);
                let slice = dist(p, out) <= 0.82 * h && p.x > out.x && p.y < out.y;
                main || slice
            });
        }
        Icon::DonutChart => {
            // A thick ring with a short gap at the top right.
            canvas.fill_shape(area, color, |p| {
                let d = dist(p, at(0.0, 0.0));
                let a = (p.y - cy).atan2(p.x - cx);
                (0.48 * h..=0.9 * h).contains(&d) && !(-1.35..=-0.85).contains(&a)
            });
        }
        Icon::RadarChart => {
            let corner = |r: f32, i: usize| {
                let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * i as f32 / 5.0;
                at(r * a.cos(), r * a.sin() + 0.08)
            };
            let outer: Vec<Point> = (0..=5).map(|i| corner(0.95, i % 5)).collect();
            for w in outer.windows(2) {
                canvas.stroke_line(w[0], w[1], sw * 0.8, color);
            }
            let inner: Vec<Point> = [0.7, 0.45, 0.6, 0.3, 0.55]
                .iter()
                .enumerate()
                .map(|(i, &r)| corner(r, i))
                .collect();
            canvas.fill_shape(area, color, |p| in_polygon(p, &inner));
        }
        Icon::ScatterChart => {
            for (x, y) in [(-0.7, 0.55), (-0.3, 0.1), (0.0, 0.6), (0.25, -0.3), (0.7, -0.65), (0.65, 0.15)] {
                canvas.fill_shape(area, color, |p| dist(p, at(x, y)) <= 0.18 * h);
            }
        }
        Icon::Sparkline => {
            let pts = [at(-0.95, 0.2), at(-0.6, -0.3), at(-0.25, 0.4), at(0.1, -0.1), at(0.4, 0.15), at(0.7, -0.45)];
            for w in pts.windows(2) {
                canvas.stroke_line(w[0], w[1], sw * 0.8, color);
            }
            canvas.fill_shape(area, color, |p| dist(p, at(0.7, -0.45)) <= 0.2 * h);
        }
        Icon::Copy => {
            // The front sheet, and the back one peeking out above-left of it.
            canvas.fill_shape(area, color, |p| {
                let front = outline(p, 0.2, 0.2, 0.6, 0.65, 0.15);
                let back = outline(p, -0.2, -0.2, 0.6, 0.65, 0.15)
                    && !inside(p, 0.2, 0.2, 0.6, 0.65, 0.15);
                front || back
            });
        }
        Icon::Folder => {
            // A body, and a tab sticking up at its top left.
            canvas.fill_shape(area, color, |p| {
                outline(p, 0.0, 0.12, 0.9, 0.62, 0.12)
                    || (outline(p, -0.5, -0.55, 0.4, 0.2, 0.1) && p.y <= cy - 0.5 * h)
            });
        }
        Icon::File => {
            // A sheet whose top right corner is folded over.
            canvas.fill_shape(area, color, |p| {
                let fold = (p.x - cx) / h + (cy - p.y) / h > 1.07;
                (outline(p, 0.0, 0.0, 0.62, 0.9, 0.12) && !fold)
                    || ((p.x - cx) / h + (cy - p.y) / h - 1.07).abs() <= sw / (2.0 * h) * 1.4
                        && p.x <= cx + 0.62 * h
                        && p.y >= cy - 0.9 * h
            });
        }
        Icon::Search => {
            // A ring with a handle to the lower right.
            canvas.fill_shape(area, color, |p| (dist(p, at(-0.18, -0.18)) - 0.58 * h).abs() <= sw / 2.0);
            line(canvas, 0.25, 0.25, 0.85, 0.85);
        }
        Icon::Eye | Icon::EyeOff => {
            // An almond outline with a round pupil; crossed out for EyeOff.
            canvas.fill_shape(area, color, |p| {
                let (dx, dy) = ((p.x - cx) / h, (p.y - cy) / h);
                let lid = 0.6 * (1.0 - (dx / 0.95).powi(2));
                let ring = dx.abs() <= 0.95 && (dy.abs() - lid).abs() <= sw / h * 0.6;
                ring || dist(p, at(0.0, 0.0)) <= 0.26 * h
            });
            if icon == Icon::EyeOff {
                line(canvas, -0.8, 0.8, 0.8, -0.8);
            }
        }
        _ => return false,
    }
    true
}

/// Whether `p` is inside the polygon `corners` (even-odd rule).
fn in_polygon(p: Point, corners: &[Point]) -> bool {
    let mut inside = false;
    for (i, a) in corners.iter().enumerate() {
        let b = corners[(i + 1) % corners.len()];
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y) {
            inside = !inside;
        }
    }
    inside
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
    // An icon only depends on the set, which icon, where and what color, so
    // partial redraws can skip it when those stay the same. Strokes may
    // poke a little past `area`.
    let pad = area.w.max(area.h) * 0.25 + 1.0;
    let bounds = Rect::new(Point::new(area.x - pad, area.y - pad), Size::new(area.w + 2.0 * pad, area.h + 2.0 * pad));
    let set = Rc::as_ptr(&icons) as *const () as usize;
    let key = (set, icon, area.x.to_bits(), area.y.to_bits(), area.w.to_bits(), area.h.to_bits(), color.r, color.g, color.b, color.a);
    canvas.keyed(bounds, key, |canvas| icons.draw(canvas, icon, area, color));
}
