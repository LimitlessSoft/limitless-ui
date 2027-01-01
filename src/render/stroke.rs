//! Soft shadows, and lines through several points: the types `Canvas`
//! takes, and the geometry behind them.
//!
//! A stroked path is cut into `Piece`s (a straight segment, or the corner
//! between two), each a simple test per pixel. A pixel's coverage is the
//! largest of any piece, so overlapping pieces don't show through a
//! translucent color. `tiles` sorts the pieces into 32x32 pixel tiles; both
//! renderers draw tile by tile and only look at the pieces that reach it.

use std::hash::{Hash, Hasher};

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect};

/// A soft shadow behind a box, like CSS `box-shadow`; see
/// `Canvas::draw_shadow`.
///
/// ```
/// use limitless_ui::prelude::*;
/// // 6px down, softly blurred, a third of black.
/// let shadow = Shadow::new(6.0, 20.0, Color::rgba(0x000000, 85));
/// // A ring of light around the box.
/// let glow = Shadow::new(0.0, 16.0, Color::rgb(0x4F7DF3)).spread(2.0);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    /// How far it is moved from the box.
    pub offset: Point,
    /// How soft the edge is; 0 is sharp. As in CSS, the edge fades over
    /// about this distance to either side.
    pub blur: f32,
    /// How much bigger than the box it is on every side (negative: smaller).
    pub spread: f32,
    /// With its alpha: how strong the shadow is.
    pub color: Color,
}

impl Shadow {
    /// No shadow at all.
    pub const NONE: Shadow = Shadow::new(0.0, 0.0, Color::rgba(0x000000, 0));

    /// A shadow `down` pixels below the box.
    pub const fn new(down: f32, blur: f32, color: Color) -> Self {
        Shadow { offset: Point::new(0.0, down), blur, spread: 0.0, color }
    }

    pub const fn offset(self, x: f32, y: f32) -> Self {
        Shadow { offset: Point::new(x, y), ..self }
    }

    pub const fn spread(self, spread: f32) -> Self {
        Shadow { spread, ..self }
    }

    /// Fainter by `k` (0..=1), e.g. while what casts it fades in.
    pub fn faded(self, k: f32) -> Self {
        let a = (self.color.a as f32 * k.clamp(0.0, 1.0)) as u8;
        Shadow { color: Color { a, ..self.color }, ..self }
    }

    /// Every distance `k` times as big.
    pub fn scaled(self, k: f32) -> Self {
        Shadow {
            offset: Point::new(self.offset.x * k, self.offset.y * k),
            blur: self.blur * k,
            spread: self.spread * k,
            ..self
        }
    }

    /// How far the blur reaches to either side of the edge. The fade is a
    /// polynomial with the spread of the Gaussian CSS uses (a standard
    /// deviation of half the blur), but which really ends.
    pub(crate) fn reach(&self) -> f32 {
        self.blur.max(0.0) * 1.323
    }

    /// The box that casts it, moved and grown: the middle of the fade.
    pub(crate) fn cast(&self, r: Rect) -> Rect {
        let s = self.spread;
        Rect { x: r.x + self.offset.x - s, y: r.y + self.offset.y - s, w: r.w + 2.0 * s, h: r.h + 2.0 * s }
    }
}

/// A shadow in physical pixels, ready to evaluate. The shader's
/// `shadow_cov` does the same.
///
/// The edge fades with the distance to a rounded rectangle whose corners
/// are rounder than the box's by an amount that depends on the blur, which
/// is what a blur does to a corner (within a few percent of a real one).
#[derive(Clone, Copy, Debug)]
pub(crate) struct ShadowShape {
    pub rect: (f32, f32, f32, f32),
    /// Corner radius of the fade.
    pub rad: f32,
    /// Half the width of the fade.
    pub reach: f32,
    /// Makes the strength in the middle what a blur leaves there: all of it,
    /// or less when the blur is bigger than the box.
    pub peak: f32,
}

impl ShadowShape {
    pub fn new(rect: (f32, f32, f32, f32), radius: f32, reach: f32) -> Self {
        let (w, h) = (rect.2 - rect.0, rect.3 - rect.1);
        // Never sharper than a pixel: that is the antialiasing.
        let reach = reach.max(0.5);
        let rad = radius.hypot(0.68 * reach).min(w / 2.0).min(h / 2.0);
        let middle = |size: f32| 2.0 * smoother(0.5 + size / (4.0 * reach)) - 1.0;
        let mut shape = ShadowShape { rect, rad, reach, peak: 1.0 };
        shape.peak = middle(w) * middle(h) / shape.at(-rad);
        shape
    }

    /// The smaller side of the box.
    pub fn thickness(&self) -> f32 {
        (self.rect.2 - self.rect.0).min(self.rect.3 - self.rect.1)
    }

    /// Strength (0..=1) at signed distance `d` from the fade's middle.
    #[inline(always)]
    pub fn at(&self, d: f32) -> f32 {
        let k = 0.5 / self.reach;
        (smoother((self.reach - d) * k) - smoother((self.reach - d - self.thickness()) * k)) * self.peak
    }
}

/// 0 to 1 with a slow start and end.
#[inline(always)]
fn smoother(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// How a stroke ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LineCap {
    /// Straight, right at the end point.
    #[default]
    Butt,
    /// A half circle around the end point.
    Round,
    /// Straight, half the width past the end point.
    Square,
}

/// How two segments of a stroke meet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LineJoin {
    /// A sharp corner; cut off like `Bevel` where it would stick out more
    /// than twice the stroke's width.
    #[default]
    Miter,
    Round,
    /// The corner cut off.
    Bevel,
}

/// Dashes along a line. On a closed path (and around a rounded rectangle)
/// the lengths are adjusted a little so that a whole number of dashes fits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dash {
    /// Length of a dash.
    pub on: f32,
    /// Length of the gap after it. Round and square caps reach into it.
    pub off: f32,
    /// Move the dashes along the line, e.g. to animate them.
    pub offset: f32,
}

impl Dash {
    pub const fn new(on: f32, off: f32) -> Self {
        Dash { on, off, offset: 0.0 }
    }

    pub const fn offset(self, offset: f32) -> Self {
        Dash { offset, ..self }
    }

    pub(crate) fn hash_into(&self, h: &mut impl Hasher) {
        (self.on.to_bits(), self.off.to_bits(), self.offset.to_bits()).hash(h);
    }

    /// In physical pixels; `None` when that leaves nothing to see but a
    /// solid line.
    pub(crate) fn scaled(&self, s: f32) -> Option<Dash> {
        let d = Dash { on: self.on.max(0.0) * s, off: self.off * s, offset: self.offset * s };
        (d.off > 0.0 && d.on + d.off >= 1.0 && d.offset.is_finite()).then_some(d)
    }
}

/// How `Canvas::stroke_polyline` draws a line.
///
/// ```
/// use limitless_ui::prelude::*;
/// let thin = Stroke::new(1.0);
/// let dashed = Stroke::new(2.0).dashed(6.0, 4.0);
/// let dotted = Stroke::new(3.0).cap(LineCap::Round).dashed(0.0, 7.0);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub width: f32,
    pub cap: LineCap,
    pub join: LineJoin,
    pub dash: Option<Dash>,
}

impl Stroke {
    /// A solid line with straight ends and sharp corners.
    pub const fn new(width: f32) -> Self {
        Stroke { width, cap: LineCap::Butt, join: LineJoin::Miter, dash: None }
    }

    pub const fn cap(self, cap: LineCap) -> Self {
        Stroke { cap, ..self }
    }

    pub const fn join(self, join: LineJoin) -> Self {
        Stroke { join, ..self }
    }

    pub const fn dash(self, dash: Dash) -> Self {
        Stroke { dash: Some(dash), ..self }
    }

    /// Dashes `on` long with gaps of `off`.
    pub const fn dashed(self, on: f32, off: f32) -> Self {
        self.dash(Dash::new(on, off))
    }

    pub(crate) fn hash_into(&self, h: &mut impl Hasher) {
        (self.width.to_bits(), self.cap, self.join).hash(h);
        if let Some(d) = &self.dash {
            d.hash_into(h);
        }
    }

    /// How far from the points it can draw.
    pub(crate) fn overhang(&self) -> f32 {
        let k = match (self.join, self.cap) {
            (LineJoin::Miter, _) => MITER_LIMIT,
            (_, LineCap::Square) => std::f32::consts::SQRT_2,
            _ => 1.0,
        };
        self.width / 2.0 * k
    }
}

/// Miter joins may reach this many half widths from the corner.
const MITER_LIMIT: f32 = 4.0;

/// Pieces meet along lines where both have the same coverage; let them
/// overlap by this much so that rounding can't leave a gap.
const SLACK: f32 = 0.01;

type P = (f32, f32);

fn sub(a: P, b: P) -> P {
    (a.0 - b.0, a.1 - b.1)
}

fn dot(a: P, b: P) -> f32 {
    a.0 * b.0 + a.1 * b.1
}

fn len(a: P) -> f32 {
    dot(a, a).sqrt()
}

fn sat(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

/// How a segment ends. The numbers are the shader's.
const JOINED: f32 = 0.0;
const BUTT: f32 = 1.0;
const ROUND: f32 = 2.0;

/// Part of a stroke, in physical pixels, as two rows of numbers for the
/// shader (`piece_cov`):
/// - a segment: `[a.x, a.y, b.x, b.y]`, `[end at a, end at b, 0, 0]`
/// - the outside of a corner: `[corner.x, corner.y, u.x, u.y]`,
///   `[v.x, v.y, 1 miter or 2 bevel, side]`, with `u` and `v` the
///   directions in and out, and `side` 1 if the outside is on the left of
///   `u` (as seen on screen: y grows down), else -1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Piece {
    pub rows: [[f32; 4]; 2],
    /// Every pixel it can touch: x0, y0, x1, y1.
    bounds: (f32, f32, f32, f32),
}

impl Piece {
    fn segment(a: P, b: P, ends: (f32, f32), half: f32) -> Piece {
        let pad = half + 1.0;
        let bounds = (a.0.min(b.0) - pad, a.1.min(b.1) - pad, a.0.max(b.0) + pad, a.1.max(b.1) + pad);
        Piece { rows: [[a.0, a.1, b.0, b.1], [ends.0, ends.1, 0.0, 0.0]], bounds }
    }

    /// The corner at `at` between directions `u` and `v`; `None` if it is
    /// (nearly) straight.
    fn corner(at: P, u: P, v: P, join: LineJoin, half: f32) -> Option<Piece> {
        let cross = u.0 * v.1 - u.1 * v.0;
        let cos = dot(u, v);
        if cos > 0.0 && cross.abs() * half < SLACK {
            return None;
        }
        // The outside is opposite to where the line turns.
        let side = if cross > 0.0 { 1.0 } else { -1.0 };
        // Cosine of half the turn: the miter's tip is `half / c` away.
        let c = ((1.0 + cos) / 2.0).max(0.0).sqrt();
        let miter = join == LineJoin::Miter && c * MITER_LIMIT >= 1.0;
        let pad = if miter { half / c } else { half } + 1.0;
        let kind = if miter { 1.0 } else { 2.0 };
        Some(Piece {
            rows: [[at.0, at.1, u.0, u.1], [v.0, v.1, kind, side]],
            bounds: (at.0 - pad, at.1 - pad, at.0 + pad, at.1 + pad),
        })
    }

    /// Raise `cov` (a `TILE` x `TILE` buffer whose first pixel is at
    /// `origin`) to this piece's coverage within `clip`.
    pub fn draw(&self, half: f32, cov: &mut [f32], origin: (usize, usize), clip: (usize, usize, usize, usize)) {
        let b = self.bounds;
        let (x0, y0) = ((b.0.max(0.0) as usize).max(clip.0), (b.1.max(0.0) as usize).max(clip.1));
        let (x1, y1) = ((b.2.max(0.0).ceil() as usize).min(clip.2), (b.3.max(0.0).ceil() as usize).min(clip.3));
        let [[px, py, qx, qy], [s, t, kind, side]] = self.rows;
        if kind == 0.0 {
            let (dx, dy) = (qx - px, qy - py);
            let l = (dx * dx + dy * dy).sqrt();
            let u = if l > 0.0 { (dx / l, dy / l) } else { (1.0, 0.0) };
            // Only pixels this near the line, along a row, can be hit.
            let near = if dy.abs() > 1e-3 { (half + 1.0) * l / dy.abs() } else { f32::INFINITY };
            for y in y0..y1 {
                let cy = y as f32 + 0.5 - py;
                let (mut rx0, mut rx1) = (x0, x1);
                if near.is_finite() {
                    let mid = px + cy * dx / dy;
                    rx0 = rx0.max((mid - near).floor().max(0.0) as usize);
                    rx1 = rx1.min((mid + near).ceil().max(0.0) as usize);
                }
                let row = (y - origin.1) * TILE;
                for x in rx0..rx1 {
                    let d = (x as f32 + 0.5 - px, cy);
                    let along = dot(d, u);
                    let c = end_cov(along, s, d, half).min(end_cov(l - along, t, (d.0 - dx, d.1 - dy), half));
                    let c = c.min(sat(half - (d.1 * u.0 - d.0 * u.1).abs() + 0.5));
                    let to = &mut cov[row + x - origin.0];
                    *to = to.max(c);
                }
            }
            return;
        }
        let (u, v) = ((qx, qy), (s, t));
        let (nu, nv) = ((u.1 * side, -u.0 * side), (v.1 * side, -v.0 * side));
        let sum = (nu.0 + nv.0, nu.1 + nv.1);
        let l = len(sum);
        let mid = if l > 1e-3 { (sum.0 / l, sum.1 / l) } else { u };
        for y in y0..y1 {
            let row = (y - origin.1) * TILE;
            for x in x0..x1 {
                let d = (x as f32 + 0.5 - px, y as f32 + 0.5 - py);
                if dot(d, u) < -SLACK || dot(d, v) > SLACK {
                    continue;
                }
                let mut m = (half - dot(d, nu)).min(half - dot(d, nv));
                if kind == 2.0 {
                    m = m.min(half * l / 2.0 - dot(d, mid));
                }
                let to = &mut cov[row + x - origin.0];
                *to = to.max(sat(m + 0.5));
            }
        }
    }

    /// Whether it can touch the tile (`TILE` square) at `x`, `y`.
    fn reaches(&self, x: f32, y: f32, half: f32) -> bool {
        let [[ax, ay, bx, by], [_, _, kind, _]] = self.rows;
        if kind != 0.0 {
            return true;
        }
        let h = TILE as f32 / 2.0;
        let (c, d) = ((x + h - ax, y + h - ay), (bx - ax, by - ay));
        let l2 = dot(d, d);
        let t = if l2 > 0.0 { (dot(c, d) / l2).clamp(0.0, 1.0) } else { 0.0 };
        // From the tile's middle to its corner, and the antialiasing.
        len((c.0 - t * d.0, c.1 - t * d.1)) <= (half + 1.0) * std::f32::consts::SQRT_2 + h * std::f32::consts::SQRT_2
    }
}

/// Coverage as far as one end of a segment decides it: `along` is how far
/// inside the end the pixel is, `d` where it is seen from the end point.
#[inline(always)]
fn end_cov(along: f32, end: f32, d: P, half: f32) -> f32 {
    if end == BUTT {
        sat(along + 0.5)
    } else if along >= -SLACK {
        1.0
    } else if end == ROUND {
        sat(half - len(d) + 0.5)
    } else {
        0.0
    }
}

/// Tile edge in physical pixels.
pub(crate) const TILE: usize = 32;

/// The pieces that reach one tile, as `order[from..to]` in `Tiles`.
pub(crate) struct Tile {
    /// Its top-left pixel.
    pub x: usize,
    pub y: usize,
    pub from: usize,
    pub to: usize,
}

pub(crate) struct Tiles {
    pub tiles: Vec<Tile>,
    pub order: Vec<u32>,
}

/// Sort `pieces` into the tiles they reach within `clip` (physical).
pub(crate) fn tiles(pieces: &[Piece], half: f32, clip: (usize, usize, usize, usize)) -> Tiles {
    let mut hits: Vec<(u32, u32, u32)> = Vec::new();
    if clip.0 < clip.2 && clip.1 < clip.3 {
        for (i, p) in pieces.iter().enumerate() {
            let b = p.bounds;
            if b.2 <= clip.0 as f32 || b.3 <= clip.1 as f32 || b.0 >= clip.2 as f32 || b.1 >= clip.3 as f32 {
                continue;
            }
            let (x0, y0) = ((b.0.max(0.0) as usize).max(clip.0) / TILE, (b.1.max(0.0) as usize).max(clip.1) / TILE);
            let (x1, y1) = ((b.2 as usize).min(clip.2 - 1) / TILE, (b.3 as usize).min(clip.3 - 1) / TILE);
            for ty in y0..=y1 {
                for tx in x0..=x1 {
                    if p.reaches((tx * TILE) as f32, (ty * TILE) as f32, half) {
                        hits.push((ty as u32, tx as u32, i as u32));
                    }
                }
            }
        }
    }
    hits.sort_unstable();
    let mut tiles: Vec<Tile> = Vec::new();
    for (n, &(ty, tx, _)) in hits.iter().enumerate() {
        let (x, y) = (tx as usize * TILE, ty as usize * TILE);
        match tiles.last_mut() {
            Some(t) if t.x == x && t.y == y => t.to = n + 1,
            _ => tiles.push(Tile { x, y, from: n, to: n + 1 }),
        }
    }
    Tiles { tiles, order: hits.into_iter().map(|h| h.2).collect() }
}

/// A path in physical pixels, to be cut into pieces.
struct Path {
    points: Vec<P>,
    closed: bool,
    /// Distance along the path of each point, and last of the end.
    at: Vec<f32>,
}

impl Path {
    fn new(points: impl Iterator<Item = P>, closed: bool) -> Option<Path> {
        let mut all: Vec<P> = Vec::with_capacity(points.size_hint().0);
        for p in points {
            if !p.0.is_finite() || !p.1.is_finite() {
                return None;
            }
            if all.last().is_none_or(|&l| len(sub(p, l)) > 1e-3) {
                all.push(p);
            }
        }
        if closed && all.len() > 1 && len(sub(all[0], all[all.len() - 1])) <= 1e-3 {
            all.pop();
        }
        let closed = closed && all.len() > 2;
        let mut at = Vec::with_capacity(all.len() + 1);
        let mut d = 0.0;
        for (i, &p) in all.iter().enumerate() {
            if i > 0 {
                d += len(sub(p, all[i - 1]));
            }
            at.push(d);
        }
        if closed {
            at.push(d + len(sub(all[0], all[all.len() - 1])));
        }
        (!all.is_empty()).then_some(Path { points: all, closed, at })
    }

    fn total(&self) -> f32 {
        self.at[self.at.len() - 1]
    }

    /// The part from `from` to `to` along the path (`from` within it; on a
    /// closed path `to` may be up to one round further), into `out`.
    fn part(&self, from: f32, to: f32, out: &mut Vec<P>) {
        out.clear();
        let n = self.points.len();
        let point = |i: usize| self.points[i % n];
        // Distance of point `i`, counting on past the end when closed.
        let turn = self.at.len() - 1;
        let at = |i: usize| if self.closed { self.at[i % turn] + (i / turn) as f32 * self.total() } else { self.at[i] };
        let last = if self.closed { 2 * turn } else { turn };
        let on = |i: usize, d: f32| {
            let (a, b, da, db) = (point(i), point(i + 1), at(i), at(i + 1));
            let t = if db > da { ((d - da) / (db - da)).clamp(0.0, 1.0) } else { 0.0 };
            (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
        };
        let mut i = self.at[..turn].partition_point(|&d| d <= from).saturating_sub(1);
        out.push(on(i, from));
        i += 1;
        while i < last && at(i) < to {
            out.push(point(i));
            i += 1;
        }
        out.push(on(i - 1, to));
    }
}

/// Cut the line through `points` (physical) into pieces, leaving out those
/// outside `clip`.
struct Cutter {
    half: f32,
    cap: LineCap,
    join: LineJoin,
    clip: (f32, f32, f32, f32),
    out: Vec<Piece>,
}

impl Cutter {
    fn push(&mut self, p: Piece) {
        let (b, c) = (p.bounds, self.clip);
        if b.0 < c.2 && b.2 > c.0 && b.1 < c.3 && b.3 > c.1 {
            self.out.push(p);
        }
    }

    fn line(&mut self, points: &[P], closed: bool) {
        let n = points.len();
        let end = if self.cap == LineCap::Round { ROUND } else { BUTT };
        // A single point, or a dash of no length: only its caps show.
        if n == 1 || (n == 2 && len(sub(points[1], points[0])) < 1e-3) {
            let (p, h) = (points[0], self.half);
            match self.cap {
                LineCap::Butt => {}
                LineCap::Round => self.push(Piece::segment(p, p, (ROUND, ROUND), h)),
                LineCap::Square => {
                    // In the direction of the line, if that is known.
                    let d = sub(points[n - 1], p);
                    let l = len(d);
                    let u = if l > 0.0 { (d.0 / l * h, d.1 / l * h) } else { (h, 0.0) };
                    self.push(Piece::segment(sub(p, u), (p.0 + u.0, p.1 + u.1), (BUTT, BUTT), h));
                }
            }
            return;
        }
        let segments = if closed { n } else { n - 1 };
        let dir = |i: usize| {
            let d = sub(points[(i + 1) % n], points[i % n]);
            let l = len(d).max(1e-6);
            (d.0 / l, d.1 / l)
        };
        for i in 0..segments {
            let (mut a, mut b, u) = (points[i], points[(i + 1) % n], dir(i));
            let (first, last) = (!closed && i == 0, !closed && i + 1 == segments);
            if self.cap == LineCap::Square {
                let h = self.half;
                if first {
                    a = (a.0 - u.0 * h, a.1 - u.1 * h);
                }
                if last {
                    b = (b.0 + u.0 * h, b.1 + u.1 * h);
                }
            }
            let round = self.join == LineJoin::Round;
            let ends = (if first { end } else { JOINED }, if last { end } else { [JOINED, ROUND][round as usize] });
            self.push(Piece::segment(a, b, ends, self.half));
            if !last && !round {
                if let Some(p) = Piece::corner(points[(i + 1) % n], u, dir(i + 1), self.join, self.half) {
                    self.push(p);
                }
            }
        }
    }

    /// The part of `path` in each `(from, to)` of `dashes`.
    fn dashes(&mut self, path: &Path, dashes: impl Iterator<Item = (f32, f32)>) {
        let mut part = Vec::new();
        for (from, to) in dashes {
            if to - from < 1e-3 && self.cap == LineCap::Butt {
                continue;
            }
            // Long enough to have a direction, for square caps.
            path.part(from, to.max(from + 0.01), &mut part);
            self.line(&part, false);
        }
    }
}

/// Pieces of a line through `points` (logical; `s` physical pixels per
/// logical one).
pub(crate) fn polyline(points: &[Point], closed: bool, stroke: &Stroke, s: f32, clip: Clip) -> Vec<Piece> {
    let half = stroke.width / 2.0 * s;
    let mut cut = Cutter { half, cap: stroke.cap, join: stroke.join, clip, out: Vec::new() };
    let Some(path) = Path::new(points.iter().map(|p| (p.x * s, p.y * s)), closed) else {
        return cut.out;
    };
    let total = path.total();
    match stroke
        .dash
        .as_ref()
        .and_then(|d| d.scaled(s))
        .filter(|d| total > 0.0 && total <= MOST_DASHES * (d.on + d.off))
    {
        None => cut.line(&path.points, path.closed),
        Some(mut dash) => {
            if path.closed {
                let period = dash.on + dash.off;
                let k = total / ((total / period).round().max(1.0) * period);
                dash.on *= k;
                dash.off *= k;
            }
            let period = dash.on + dash.off;
            let start = dash.offset.rem_euclid(period);
            // A closed path has whole dashes only; an open one starts and
            // ends wherever the pattern is.
            let n =
                if path.closed { (total / period).round() } else { ((total - start) / period).floor() + 1.0 } as i64;
            let first = if path.closed { 0 } else { -1 };
            let closed = path.closed;
            let spans = (first..n).filter_map(|i| {
                let from = start + i as f32 * period;
                if closed {
                    let from = from.rem_euclid(total);
                    return Some((from, from + dash.on));
                }
                if dash.on == 0.0 {
                    return (from >= 0.0 && from <= total).then_some((from, from));
                }
                let (from, to) = (from.max(0.0), (from + dash.on).min(total));
                (from < to).then_some((from, to))
            });
            cut.dashes(&path, spans);
        }
    }
    cut.out
}

/// A line with more dashes than this is drawn solid.
const MOST_DASHES: f32 = 100_000.0;

/// Physical x0, y0, x1, y1.
pub(crate) type Clip = (f32, f32, f32, f32);

/// Pieces of a dashed outline of `r` (physical), `width` thick, inside its
/// edge. Every side has a dash centered on each corner it ends in, so all
/// corners look alike. `sides` (left, top, right, bottom) picks which sides
/// to draw; a side goes halfway around the corners next to it.
pub(crate) fn dashed_rect(r: Clip, radius: f32, width: f32, dash: Dash, sides: [bool; 4], clip: Clip) -> Vec<Piece> {
    let half = width / 2.0;
    let join = if radius > 0.0 { LineJoin::Round } else { LineJoin::Miter };
    let mut cut = Cutter { half, cap: LineCap::Butt, join, clip, out: Vec::new() };
    if 2.0 * (r.2 - r.0 + r.3 - r.1) > MOST_DASHES * (dash.on + dash.off) {
        return cut.out;
    }
    // The middle of the line.
    let (x0, y0, x1, y1) = (r.0 + half, r.1 + half, r.2 - half, r.3 - half);
    let rad = (radius - half).max(0.0);
    // The two halves of each corner arc, clockwise from top left: first the
    // one that ends the side before, then the one that starts the next.
    let arcs: Vec<[Vec<P>; 2]> = [(x0, y0, 1.0, 1.0), (x1, y0, -1.0, 1.0), (x1, y1, -1.0, -1.0), (x0, y1, 1.0, -1.0)]
        .iter()
        .enumerate()
        .map(|(i, &(x, y, sx, sy))| {
            let (cx, cy) = (x + sx * rad, y + sy * rad);
            // Flat enough: within a twentieth of a pixel of the arc.
            let n = if rad > 0.0 {
                let step = 2.0 * (1.0 - (0.05 / rad).min(0.5)).acos();
                ((std::f32::consts::FRAC_PI_4 / step).ceil() as usize).clamp(1, 32)
            } else {
                0
            };
            let half = |from: usize| {
                let start = std::f32::consts::PI * (1.0 + 0.5 * i as f32);
                (from..=from + n)
                    .map(|k| {
                        let a = start + std::f32::consts::FRAC_PI_4 * k as f32 / n.max(1) as f32;
                        (cx + rad * a.cos(), cy + rad * a.sin())
                    })
                    .collect::<Vec<P>>()
            };
            [half(0), half(n)]
        })
        .collect();
    // Sides clockwise from the top one, each from corner to corner.
    let side = |i: usize| arcs[i][1].iter().chain(&arcs[(i + 1) % 4][0]).copied();
    // Dash and period that put a whole number of periods on a side.
    let period = dash.on + dash.off;
    let fit = |l: f32| {
        let n = (l / period).round().max(1.0);
        (n as usize, l / n, dash.on * l / (n * period))
    };
    let clockwise = [sides[1], sides[2], sides[3], sides[0]];
    if clockwise == [true; 4] {
        let Some(path) = Path::new((0..4).flat_map(side), true).filter(|p| p.closed) else {
            return cut.out;
        };
        let total = path.total();
        let lengths: Vec<f32> = (0..4).map(|i| Path::new(side(i), false).map_or(0.0, |p| p.total())).collect();
        let mut spans = Vec::new();
        let mut start = 0.0;
        for i in 0..4 {
            let (n, step, on) = fit(lengths[i]);
            let (_, _, before) = fit(lengths[(i + 3) % 4]);
            for k in 0..n {
                let at = start + k as f32 * step;
                let from = (at - if k == 0 { before } else { on } / 2.0 + dash.offset).rem_euclid(total);
                spans.push((from, from + if k == 0 { (before + on) / 2.0 } else { on }));
            }
            start += lengths[i];
        }
        cut.dashes(&path, spans.into_iter());
        return cut.out;
    }
    for (i, _) in clockwise.iter().enumerate().filter(|(_, on)| **on) {
        // Without the arcs, a side is as long as the box.
        let mut points: Vec<P> = side(i).collect();
        if rad == 0.0 {
            let (a, b) = (points[0], points[points.len() - 1]);
            let l = len(sub(b, a)).max(1e-6);
            let u = ((b.0 - a.0) / l * half, (b.1 - a.1) / l * half);
            points = vec![sub(a, u), (b.0 + u.0, b.1 + u.1)];
        }
        let Some(path) = Path::new(points.into_iter(), false) else { continue };
        let total = path.total();
        let (n, step, on) = fit(total);
        let offset = dash.offset.rem_euclid(step);
        let spans = (-1..=n as i64).filter_map(|k| {
            let at = k as f32 * step + offset;
            let (from, to) = ((at - on / 2.0).max(0.0), (at + on / 2.0).min(total));
            (from < to).then_some((from, to))
        });
        cut.dashes(&path, spans);
    }
    cut.out
}

/// How far inside (positive: inside) the inner edge of a border whose
/// sides are `w` (left, top, right, bottom) thick the point `c` is, for a
/// box `r` with corner radius `rad`. The inner corners are quarter
/// ellipses, as in CSS. The shader's `hole_depth`.
#[inline]
pub(crate) fn hole_depth(c: P, r: Clip, rad: f32, w: [f32; 4]) -> f32 {
    let i = (r.0 + w[0], r.1 + w[1], r.2 - w[2], r.3 - w[3]);
    // Depth from the straight edges, and the corner this is nearest to:
    // its radii and how far the point is into it.
    let (dx0, dx1, dy0, dy1) = (c.0 - i.0, i.2 - c.0, c.1 - i.1, i.3 - c.1);
    let (dx, rx) = if dx0 < dx1 { (dx0, (rad - w[0]).max(0.0)) } else { (dx1, (rad - w[2]).max(0.0)) };
    let (dy, ry) = if dy0 < dy1 { (dy0, (rad - w[1]).max(0.0)) } else { (dy1, (rad - w[3]).max(0.0)) };
    if rx > 0.0 && ry > 0.0 && dx < rx && dy < ry {
        // Distance to the ellipse, to first order.
        let (px, py) = (rx - dx, ry - dy);
        let k0 = (px * px / (rx * rx) + py * py / (ry * ry)).sqrt();
        let k1 = (px * px / (rx * rx * rx * rx) + py * py / (ry * ry * ry * ry)).sqrt();
        return if k1 > 0.0 { k0 * (1.0 - k0) / k1 } else { rx.min(ry) };
    }
    dx.min(dy)
}
