//! Paints glyphs made of colored shapes (the `COLR` table, versions 0 and
//! 1): outlines filled with a color or gradient, moved around, and layers
//! blended together.

use std::rc::Rc;

use ab_glyph_rasterizer::{point, Point, Rasterizer};
use ttf_parser::colr::{ClipBox, CompositeMode, GradientExtend, GradientStopsIter, Paint, Painter};
use ttf_parser::{Face, GlyphId, OutlineBuilder, RgbaColor, Transform};

use super::Picture;
use crate::render::bitmap::Bitmap;

/// Red, green, blue (each times alpha) and alpha, 0 to 1.
type Rgba = [f32; 4];

/// How much of each pixel is painted, 0 to 1. `None`: all of every one.
type Mask = Option<Rc<Vec<f32>>>;

/// Larger pictures (in pixels a side) than this are not made.
const LARGEST: f32 = 4096.0;

pub(super) fn draw(face: &Face, glyph: GlyphId, px: f32) -> Option<Picture> {
    let em = f32::from(face.units_per_em());
    let scale = px / em;
    // Without a box: around where a glyph usually is.
    let bounds = face.tables().colr?.clip_box(glyph, face.variation_coordinates()).unwrap_or(ClipBox {
        x_min: -0.25 * em,
        y_min: -0.5 * em,
        x_max: f32::from(face.glyph_hor_advance(glyph)?) + 0.25 * em,
        y_max: 1.25 * em,
    });
    let (left, top) = ((bounds.x_min * scale).floor(), (-bounds.y_max * scale).floor());
    let (w, h) = ((bounds.x_max * scale).ceil() - left, (-bounds.y_min * scale).ceil() - top);
    if !(1.0..=LARGEST).contains(&w) || !(1.0..=LARGEST).contains(&h) {
        return None;
    }
    let (width, height) = (w as usize, h as usize);
    let mut paint = Painting {
        face,
        width,
        height,
        // Fonts count upward.
        transforms: vec![Transform::new(scale, 0.0, 0.0, -scale, -left, -top)],
        outline: None,
        clips: vec![None],
        layers: vec![(vec![[0.0; 4]; width * height], CompositeMode::SourceOver)],
    };
    face.paint_color_glyph(glyph, 0, RgbaColor::new(0, 0, 0, 255), &mut paint)?;

    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let pixels = paint.layers[0].0.iter().flat_map(|&[r, g, b, a]| {
        let color = |v: f32| byte(v / a.max(0.0001));
        [color(r), color(g), color(b), byte(a)]
    });
    Some(Picture { bitmap: Bitmap::from_rgba(width, height, pixels.collect()), x: left as i32, y: top as i32 })
}

struct Painting<'a, 'f> {
    face: &'a Face<'f>,
    width: usize,
    height: usize,
    /// From font units to pixels; the last one counts.
    transforms: Vec<Transform>,
    /// The latest outline, until it is used.
    outline: Option<Mask>,
    /// What may be painted on; the last one counts.
    clips: Vec<Mask>,
    /// Pictures to blend into the one before, and how.
    layers: Vec<(Vec<Rgba>, CompositeMode)>,
}

impl Painting<'_, '_> {
    fn transform(&self) -> Transform {
        self.transforms[self.transforms.len() - 1]
    }

    fn clip(&self) -> Mask {
        self.clips[self.clips.len() - 1].clone()
    }

    /// The current clip, narrowed to the latest outline.
    fn clip_to_outline(&mut self) -> Mask {
        match (self.outline.take().flatten(), self.clip()) {
            (Some(a), Some(b)) => Some(Rc::new(a.iter().zip(&*b).map(|(a, b)| a * b).collect())),
            (a, b) => a.or(b),
        }
    }

    /// Fill what `mask` leaves with the color `at` gives for places in font
    /// units.
    fn fill(&mut self, mask: Mask, at: impl Fn(f32, f32) -> Rgba) {
        let Some(back) = inverse(self.transform()) else { return };
        let Some((layer, _)) = self.layers.last_mut() else { return };
        for (i, under) in layer.iter_mut().enumerate() {
            let cover = mask.as_ref().map_or(1.0, |m| m[i]);
            if cover <= 0.0 {
                continue;
            }
            let (x, y) = ((i % self.width) as f32 + 0.5, (i / self.width) as f32 + 0.5);
            let over = at(back.a * x + back.c * y + back.e, back.b * x + back.d * y + back.f).map(|v| v * cover);
            *under = blend(*under, over, CompositeMode::SourceOver);
        }
    }
}

impl<'f> Painter<'f> for Painting<'_, 'f> {
    fn outline_glyph(&mut self, glyph: GlyphId) {
        let mut shape = Shape {
            transform: self.transform(),
            // Two more columns, for what is to the right of the picture.
            raster: Rasterizer::new(self.width + 2, self.height),
            start: point(0.0, 0.0),
            at: point(0.0, 0.0),
            right: (self.width + 1) as f32,
        };
        self.face.outline_glyph(glyph, &mut shape);
        let mut mask = vec![0.0; self.width * self.height];
        shape.raster.for_each_pixel_2d(|x, y, cover| {
            if (x as usize) < self.width {
                mask[y as usize * self.width + x as usize] = cover.min(1.0);
            }
        });
        self.outline = Some(Some(Rc::new(mask)));
    }

    fn paint(&mut self, paint: Paint<'f>) {
        // Version 0 fills the outline without making it the clip.
        let mask = self.clip_to_outline();
        let coords = self.face.variation_coordinates();
        match paint {
            Paint::Solid(color) => {
                let color = premultiplied(color);
                self.fill(mask, |_, _| color);
            }
            Paint::LinearGradient(g) => {
                let ramp = Ramp::new(g.stops(0, coords), g.extend);
                // The colors run from point 0 to 1, but at a right angle to
                // the line from 0 to 2.
                let (nx, ny) = (g.y2 - g.y0, g.x0 - g.x2);
                let length = (g.x1 - g.x0) * nx + (g.y1 - g.y0) * ny;
                if length != 0.0 {
                    self.fill(mask, |x, y| ramp.at(((x - g.x0) * nx + (y - g.y0) * ny) / length));
                }
            }
            Paint::RadialGradient(g) => {
                let ramp = Ramp::new(g.stops(0, coords), g.extend);
                let circles = (g.x0, g.y0, g.r0, g.x1, g.y1, g.r1);
                self.fill(mask, |x, y| between_circles(circles, x, y).map_or([0.0; 4], |t| ramp.at(t)));
            }
            Paint::SweepGradient(g) => {
                let ramp = Ramp::new(g.stops(0, coords), g.extend);
                // Half turns, against the clock.
                let turn = g.end_angle - g.start_angle;
                if turn != 0.0 {
                    self.fill(mask, |x, y| {
                        let angle = (y - g.center_y).atan2(x - g.center_x) / std::f32::consts::PI;
                        ramp.at((angle.rem_euclid(2.0) - g.start_angle) / turn)
                    });
                }
            }
        }
    }

    fn push_clip(&mut self) {
        let clip = self.clip_to_outline();
        self.clips.push(clip);
    }

    /// The glyph's own box: the picture is no larger.
    fn push_clip_box(&mut self, _: ClipBox) {
        self.clips.push(self.clip());
    }

    fn pop_clip(&mut self) {
        self.clips.pop();
    }

    fn push_layer(&mut self, mode: CompositeMode) {
        self.layers.push((vec![[0.0; 4]; self.width * self.height], mode));
        // The clip applies to the layer when it is blended, not to what is
        // painted in it.
        self.clips.push(None);
    }

    fn pop_layer(&mut self) {
        self.clips.pop();
        let clip = self.clip();
        let Some((over, mode)) = self.layers.pop() else { return };
        let Some((under, _)) = self.layers.last_mut() else { return };
        for (i, (under, over)) in under.iter_mut().zip(over).enumerate() {
            let cover = clip.as_ref().map_or(1.0, |m| m[i]);
            let new = blend(*under, over, mode);
            for (old, new) in under.iter_mut().zip(new) {
                *old += (new - *old) * cover;
            }
        }
    }

    fn push_transform(&mut self, transform: Transform) {
        self.transforms.push(Transform::combine(self.transform(), transform));
    }

    fn pop_transform(&mut self) {
        self.transforms.pop();
    }
}

fn inverse(t: Transform) -> Option<Transform> {
    let det = t.a * t.d - t.b * t.c;
    let (a, b, c, d) = (t.d / det, -t.b / det, -t.c / det, t.a / det);
    let back = Transform::new(a, b, c, d, -(a * t.e + c * t.f), -(b * t.e + d * t.f));
    (det != 0.0 && det.is_finite()).then_some(back)
}

fn premultiplied(c: RgbaColor) -> Rgba {
    let a = f32::from(c.alpha) / 255.0;
    [c.red, c.green, c.blue, 255].map(|v| f32::from(v) / 255.0 * a)
}

/// `over` on `under`.
fn blend(under: Rgba, over: Rgba, mode: CompositeMode) -> Rgba {
    use CompositeMode as M;
    let (au, ao) = (under[3], over[3]);
    // How much of `over` and of `under` stays.
    let (keep_over, keep_under) = match mode {
        M::Clear => (0.0, 0.0),
        M::Source => (1.0, 0.0),
        M::Destination => (0.0, 1.0),
        M::DestinationOver => (1.0 - au, 1.0),
        M::SourceIn => (au, 0.0),
        M::DestinationIn => (0.0, ao),
        M::SourceOut => (1.0 - au, 0.0),
        M::DestinationOut => (0.0, 1.0 - ao),
        M::SourceAtop => (au, 1.0 - ao),
        M::DestinationAtop => (1.0 - au, ao),
        M::Xor => (1.0 - au, 1.0 - ao),
        M::Plus => (1.0, 1.0),
        _ => (1.0, 1.0 - ao),
    };
    // Where both are, some modes mix their colors.
    let mix: Option<fn(f32, f32) -> f32> = match mode {
        M::Multiply => Some(|u, o| u * o),
        M::Screen => Some(|u, o| u + o - u * o),
        M::Overlay => Some(|u, o| if u <= 0.5 { 2.0 * u * o } else { 1.0 - 2.0 * (1.0 - u) * (1.0 - o) }),
        M::SoftLight => Some(|u, o| {
            if o <= 0.5 {
                return u - (1.0 - 2.0 * o) * u * (1.0 - u);
            }
            let d = if u <= 0.25 { ((16.0 * u - 12.0) * u + 4.0) * u } else { u.sqrt() };
            u + (2.0 * o - 1.0) * (d - u)
        }),
        _ => None,
    };
    let mut out = [0.0; 4];
    for (i, out) in out.iter_mut().enumerate() {
        let (u, o) = (under[i], over[i]);
        *out = match mix {
            Some(mix) if i < 3 && au > 0.0 && ao > 0.0 => {
                o * (1.0 - au) + u * (1.0 - ao) + au * ao * mix(u / au, o / ao)
            }
            _ => (o * keep_over + u * keep_under).min(1.0),
        };
    }
    out
}

/// The colors along a gradient.
struct Ramp {
    stops: Vec<(f32, Rgba)>,
    extend: GradientExtend,
}

impl Ramp {
    fn new(stops: GradientStopsIter, extend: GradientExtend) -> Self {
        let mut stops: Vec<_> = stops.map(|s| (s.stop_offset, premultiplied(s.color))).collect();
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        Ramp { stops, extend }
    }

    fn at(&self, t: f32) -> Rgba {
        let (Some(&(first, start)), Some(&(last, end))) = (self.stops.first(), self.stops.last()) else {
            return [0.0; 4];
        };
        let length = last - first;
        let t = match self.extend {
            GradientExtend::Repeat if length > 0.0 => first + (t - first).rem_euclid(length),
            GradientExtend::Reflect if length > 0.0 => {
                let back = (t - first).rem_euclid(2.0 * length);
                first + back.min(2.0 * length - back)
            }
            _ => t,
        };
        // The first stop past `t`.
        match self.stops.iter().position(|s| s.0 > t) {
            Some(0) => start,
            Some(i) => {
                let ((t0, c0), (t1, c1)) = (self.stops[i - 1], self.stops[i]);
                let k = (t - t0) / (t1 - t0);
                std::array::from_fn(|i| c0[i] + (c1[i] - c0[i]) * k)
            }
            None => end,
        }
    }
}

/// How far from the first circle (0) to the second (1) the one through
/// `x`, `y` is, of all the circles in between and beyond. The farthest one,
/// as it is on top. Circles are center and radius.
fn between_circles((x0, y0, r0, x1, y1, r1): (f32, f32, f32, f32, f32, f32), x: f32, y: f32) -> Option<f32> {
    let (dx, dy, dr) = (x1 - x0, y1 - y0, r1 - r0);
    let (px, py) = (x - x0, y - y0);
    // Solve |p - t * d| = r0 + t * dr for t.
    let a = dx * dx + dy * dy - dr * dr;
    let b = px * dx + py * dy + r0 * dr;
    let c = px * px + py * py - r0 * r0;
    let real = |t: f32| t.is_finite() && r0 + t * dr >= 0.0;
    if a.abs() < 1e-6 {
        return Some(c / (2.0 * b)).filter(|t| real(*t));
    }
    let root = (b * b - a * c).sqrt(); // NaN if there is none
    let (t, u) = ((b + root) / a, (b - root) / a);
    [t.max(u), t.min(u)].into_iter().find(|t| real(*t))
}

/// Turns an outline into how much of each pixel it covers.
struct Shape {
    transform: Transform,
    raster: Rasterizer,
    start: Point,
    at: Point,
    /// Everything farther right is moved here, and everything left of the
    /// picture to its edge: `raster` doesn't expect any of it.
    right: f32,
}

impl Shape {
    fn place(&self, x: f32, y: f32) -> Point {
        let t = self.transform;
        point(t.a * x + t.c * y + t.e, t.b * x + t.d * y + t.f)
    }

    fn line(&mut self, to: Point) {
        let from = std::mem::replace(&mut self.at, to);
        // Cut it where it crosses an edge.
        let mut cuts = [0.0, 1.0, 1.0, 1.0];
        let mut n = 1;
        for edge in [0.0, self.right] {
            let t = (edge - from.x) / (to.x - from.x);
            if t > 0.0 && t < 1.0 {
                cuts[n] = t;
                n += 1;
            }
        }
        cuts.sort_by(f32::total_cmp);
        let along = |t: f32| {
            let x = from.x + (to.x - from.x) * t;
            point(x.clamp(0.0, self.right), from.y + (to.y - from.y) * t)
        };
        for pair in cuts[..=n].windows(2) {
            self.raster.draw_line(along(pair[0]), along(pair[1]));
        }
    }

    /// A curve in as many lines as `bend`, how far it is from straight, asks for.
    fn curve(&mut self, bend: f32, at: impl Fn(f32) -> Point) {
        let n = (1.0 + (3.0 * bend).sqrt()).min(64.0) as usize;
        for i in 1..=n {
            self.line(at(i as f32 / n as f32));
        }
    }
}

impl OutlineBuilder for Shape {
    fn move_to(&mut self, x: f32, y: f32) {
        self.at = self.place(x, y);
        self.start = self.at;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.line(self.place(x, y));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, b, c) = (self.at, self.place(x1, y1), self.place(x, y));
        self.curve((a.x - 2.0 * b.x + c.x).hypot(a.y - 2.0 * b.y + c.y), |t| {
            let (i, j, k) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
            point(a.x * i + b.x * j + c.x * k, a.y * i + b.y * j + c.y * k)
        });
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, c, d) = (self.at, self.place(x1, y1), self.place(x2, y2), self.place(x, y));
        let bend =
            (a.x - 2.0 * b.x + c.x).hypot(a.y - 2.0 * b.y + c.y) + (b.x - 2.0 * c.x + d.x).hypot(b.y - 2.0 * c.y + d.y);
        self.curve(bend, |t| {
            let u = 1.0 - t;
            let (i, j, k, l) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            point(a.x * i + b.x * j + c.x * k + d.x * l, a.y * i + b.y * j + c.y * k + d.y * l)
        });
    }

    fn close(&mut self) {
        self.line(self.start);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_blend() {
        let (red, half_blue) = ([1.0, 0.0, 0.0, 1.0], [0.0, 0.0, 0.5, 0.5]);
        assert_eq!(blend(red, half_blue, CompositeMode::SourceOver), [0.5, 0.0, 0.5, 1.0]);
        assert_eq!(blend(red, half_blue, CompositeMode::SourceIn), half_blue);
        assert_eq!(blend([0.0; 4], red, CompositeMode::SourceIn), [0.0; 4]);
        assert_eq!(blend(red, half_blue, CompositeMode::DestinationOut), [0.5, 0.0, 0.0, 0.5]);
        assert_eq!(blend(red, [0.5, 0.5, 0.5, 1.0], CompositeMode::Multiply), [0.5, 0.0, 0.0, 1.0]);
        assert_eq!(blend([0.0; 4], red, CompositeMode::SoftLight), red, "nothing below to mix with");
    }

    #[test]
    fn gradients_find_their_place() {
        // Around one center, from radius 0 to 10.
        let around = (5.0, 5.0, 0.0, 5.0, 5.0, 10.0);
        assert_eq!(between_circles(around, 5.0, 10.0), Some(0.5));
        assert_eq!(between_circles(around, 5.0, 25.0), Some(2.0));
        // Two equal circles make a tube: nothing beside it.
        let tube = (0.0, 0.0, 1.0, 10.0, 0.0, 1.0);
        assert_eq!(between_circles(tube, 5.0, 3.0), None);
        assert_eq!(between_circles(tube, 6.0, 1.0), Some(0.6));

        let stops = vec![(0.0, [0.0; 4]), (0.5, [1.0; 4])];
        let at = |extend, t| Ramp { stops: stops.clone(), extend }.at(t)[0];
        assert_eq!(at(GradientExtend::Pad, 0.25), 0.5);
        assert_eq!(at(GradientExtend::Pad, 7.0), 1.0);
        assert_eq!(at(GradientExtend::Repeat, 0.625), 0.25);
        assert_eq!(at(GradientExtend::Reflect, 0.625), 0.75);
    }

    #[test]
    fn shapes_past_the_edges_stay_out_of_other_rows() {
        let mut shape = Shape {
            transform: Transform::default(),
            raster: Rasterizer::new(6, 4),
            start: point(0.0, 0.0),
            at: point(0.0, 0.0),
            right: 5.0,
        };
        // Far wider than the picture of 4 by 4, in its rows 1 and 2.
        shape.move_to(-20.0, 1.0);
        shape.line_to(30.0, 1.0);
        shape.line_to(20.0, 3.0);
        shape.line_to(-30.0, 3.0);
        shape.close();
        shape.raster.for_each_pixel_2d(|x, y, cover| {
            let want = if y == 1 || y == 2 { 1.0 } else { 0.0 };
            assert!(x >= 4 || (cover - want).abs() < 0.001, "{cover} at {x}, {y}");
        });
    }
}
