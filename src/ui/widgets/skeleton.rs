use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::ui::animation::FrameClock;
use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::animation::request_frame;
use crate::ui::theme;
use crate::ui::widget::{Constraints, Input, Widget, WidgetBase};

/// One pass of the shimmer across the placeholder.
const SHIMMER: Duration = Duration::from_millis(1600);
/// Half the width of the shimmer's bright band.
const BAND: f32 = 60.0;
/// How many slices the band is drawn in; more is smoother.
const SLICES: usize = 12;
/// Default width of a rect or text placeholder.
const WIDTH: f32 = 240.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shape {
    Rect,
    Circle,
    /// This many lines of text, the last one shorter.
    Text(u32),
}

/// A gray placeholder in the shape of content that is still loading, with
/// a soft shimmer passing over it.
///
/// ```ignore
/// let card = Stack::horizontal();
/// card.add(&Skeleton::circle(40.0));
/// card.add(&Skeleton::text(3).width(220.0));
/// ```
///
/// Swap it for the real content once it arrives (e.g. `set_visible(false)`
/// on the skeleton and `true` on the content).
///
/// Cloning gives another handle to the same skeleton, not a copy.
#[derive(Clone)]
pub struct Skeleton(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    shape: Shape,
    width: Cell<f32>,
    height: Cell<f32>,
    /// `None` = from the shape.
    radius: Cell<Option<f32>>,
    /// `Some(start)` while shimmering.
    animated: Cell<Option<Instant>>,
}

impl Skeleton {
    fn with(shape: Shape, w: f32, h: f32) -> Self {
        Skeleton(Rc::new(Inner {
            base: WidgetBase::default(),
            shape,
            width: Cell::new(w.max(0.0)),
            height: Cell::new(h.max(0.0)),
            radius: Cell::new(None),
            animated: Cell::new(Some(crate::ui::animation::now())),
        }))
    }

    /// A rounded box, e.g. for an image or a button.
    pub fn rect(width: f32, height: f32) -> Self {
        Self::with(Shape::Rect, width, height)
    }

    /// A circle `diameter` across, e.g. for an avatar.
    pub fn circle(diameter: f32) -> Self {
        Self::with(Shape::Circle, diameter, diameter)
    }

    /// `lines` lines of text at the theme's font size (the last one
    /// shorter), 240 wide.
    pub fn text(lines: u32) -> Self {
        Self::with(Shape::Text(lines.max(1)), WIDTH, 0.0)
    }

    /// Width in logical pixels.
    pub fn width(self, width: f32) -> Self {
        self.0.width.set(width.max(0.0));
        self
    }

    /// Corner radius, instead of the shape's own.
    pub fn radius(self, radius: f32) -> Self {
        self.0.radius.set(Some(radius.max(0.0)));
        self
    }

    /// Shimmer (the default) or stay still.
    pub fn animated(self, on: bool) -> Self {
        self.set_animated(on);
        self
    }

    pub fn set_animated(&self, on: bool) {
        if on != self.is_animated() {
            self.0.animated.set(on.then(Instant::now));
        }
    }

    pub fn is_animated(&self) -> bool {
        self.0.animated.get().is_some()
    }

    /// Height of one text line, and the space between lines.
    fn line() -> (f32, f32) {
        let f = theme::current().font_size;
        (f * 0.75, f * 0.6)
    }

    /// The blocks to draw within `r`, with their corner radius.
    fn blocks(&self, r: Rect) -> Vec<(Rect, f32)> {
        let custom = self.0.radius.get();
        match self.0.shape {
            Shape::Rect => vec![(r, custom.unwrap_or(theme::current().radius / 2.0))],
            Shape::Circle => {
                let d = r.w.min(r.h);
                let c = Rect::new(Point::new(r.x + (r.w - d) / 2.0, r.y + (r.h - d) / 2.0), Size::new(d, d));
                vec![(c, custom.unwrap_or(d / 2.0))]
            }
            Shape::Text(n) => {
                let (h, gap) = Self::line();
                (0..n)
                    .map(|i| {
                        let w = if i + 1 == n && n > 1 { r.w * 0.6 } else { r.w };
                        let y = r.y + i as f32 * (h + gap);
                        (Rect::new(Point::new(r.x, y), Size::new(w, h)), custom.unwrap_or(h / 2.0))
                    })
                    .collect()
            }
        }
    }
}

/// Where the shimmer's band is centered, `t` into a pass over `width`:
/// it starts fully left of the box and ends fully right of it.
fn band_center(t: Duration, x: f32, width: f32) -> f32 {
    let p = (t.as_secs_f32() / SHIMMER.as_secs_f32()).fract();
    x - BAND + (width + 2.0 * BAND) * p
}

/// `color` with its alpha scaled by `k` (0..=1).
fn fade(color: Color, k: f32) -> Color {
    Color { a: (color.a as f32 * k.clamp(0.0, 1.0)) as u8, ..color }
}

impl Widget for Skeleton {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let natural = match self.0.shape {
            Shape::Text(n) => {
                let (h, gap) = Self::line();
                Size::new(self.0.width.get(), n as f32 * h + (n - 1) as f32 * gap)
            }
            _ => Size::new(self.0.width.get(), self.0.height.get()),
        };
        let size = constraints.constrain(natural);
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, _input: &Input) {
        let theme = theme::current();
        let r = self.rect();
        let blocks = self.blocks(r);
        for &(b, radius) in &blocks {
            canvas.fill_rounded_rect(b, radius, theme.border);
        }
        let Some(start) = self.0.animated.get() else { return };
        request_frame();
        // A bright band sweeping across every block at once, drawn as
        // slices that fade towards its edges.
        let center = band_center(start.frame_elapsed(), r.x, r.w);
        let slice = 2.0 * BAND / SLICES as f32;
        for i in 0..SLICES {
            let x = center - BAND + i as f32 * slice;
            let k = 1.0 - ((x + slice / 2.0 - center).abs() / BAND);
            let strip = Rect::new(Point::new(x, r.y), Size::new(slice, r.h));
            for &(b, radius) in &blocks {
                canvas.with_clip(strip, |c| c.fill_rounded_rect(b, radius, fade(theme.hover, k * 0.8)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{band_center, Skeleton, BAND, SHIMMER};
    use crate::prelude::*;

    #[test]
    fn shapes_lay_out_as_asked() {
        let c = Skeleton::circle(40.0);
        let blocks = c.blocks(Rect::new(Point::ZERO, Size::new(60.0, 40.0)));
        assert_eq!(blocks[0].0, Rect::new(Point::new(10.0, 0.0), Size::new(40.0, 40.0)));
        assert_eq!(blocks[0].1, 20.0);

        let t = Skeleton::text(3).width(100.0);
        let lines = t.blocks(Rect::new(Point::ZERO, Size::new(100.0, 60.0)));
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].0.w, 100.0);
        assert!((lines[2].0.w - 60.0).abs() < 1e-3);
        assert!(lines[1].0.y > lines[0].0.y);
        assert_eq!(Skeleton::rect(10.0, 10.0).radius(3.0).blocks(Rect::default())[0].1, 3.0);
    }

    #[test]
    fn shimmer_crosses_the_box() {
        assert_eq!(band_center(Duration::ZERO, 0.0, 100.0), -BAND);
        let mid = band_center(SHIMMER / 2, 0.0, 100.0);
        assert!((mid - 50.0).abs() < 0.5);
        let s = Skeleton::rect(10.0, 10.0).animated(false);
        assert!(!s.is_animated());
    }
}
