//! Partial redraws. A `Frame` keeps the last picture of a window and, each
//! time it is drawn, paints in two passes:
//!
//! 1. Record: the paint function runs against a canvas that draws nothing
//!    and only hashes every operation into the 32x32 pixel tiles it touches.
//! 2. Rasterize: tiles whose hash differs from last frame are dirty; they
//!    are grouped into a few rectangles and the paint function runs once per
//!    rectangle, clipped to it.
//!
//! Since the rasterizer is deterministic, a tile whose operations did not
//! change has the same pixels, so it is skipped. Nothing outside the canvas
//! has to report what changed. Set `LIMITLESS_UI_FULL_REDRAW=1` to redraw
//! everything every frame.

use std::hash::Hasher;

use crate::render::canvas::Canvas;
use crate::render::text::Text;

/// Tile edge in physical pixels.
pub const TILE: usize = 32;

/// At most this many rectangles are rasterized per frame; more get merged.
const MAX_RECTS: usize = 6;

/// A fast, non-cryptographic hasher (the "Fx" multiply-rotate hash).
#[derive(Default, Clone, Copy)]
pub(crate) struct FxHasher(u64);

impl Hasher for FxHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        let mut chunks = bytes.chunks_exact(8);
        for c in &mut chunks {
            self.write_u64(u64::from_le_bytes(c.try_into().unwrap()));
        }
        for &b in chunks.remainder() {
            self.write_u64(b as u64);
        }
    }

    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }

    fn write_u32(&mut self, n: u32) {
        self.write_u64(n as u64)
    }

    fn write_u8(&mut self, n: u8) {
        self.write_u64(n as u64)
    }

    fn write_usize(&mut self, n: usize) {
        self.write_u64(n as u64)
    }
}

/// Per-tile hashes of the operations drawn there, in order.
pub(crate) struct Recorder {
    cols: usize,
    rows: usize,
    tiles: Vec<u64>,
    nonce: u64,
}

impl Recorder {
    fn reset(&mut self, width: usize, height: usize, nonce: u64) {
        self.cols = width.div_ceil(TILE);
        self.rows = height.div_ceil(TILE);
        self.tiles.clear();
        self.tiles.resize(self.cols * self.rows, 0);
        self.nonce = nonce;
    }

    /// A value that differs every frame, for operations that can't be
    /// compared (closures): their tiles are always dirty.
    pub(crate) fn nonce(&self) -> u64 {
        self.nonce
    }

    /// Mix operation hash `h` into the tiles under physical box `b`
    /// (x0, y0, x1, y1), end exclusive, not empty.
    pub(crate) fn add(&mut self, b: (usize, usize, usize, usize), h: u64) {
        let (tx0, ty0) = (b.0 / TILE, b.1 / TILE);
        let tx1 = ((b.2 - 1) / TILE).min(self.cols - 1);
        let ty1 = ((b.3 - 1) / TILE).min(self.rows - 1);
        for ty in ty0..=ty1 {
            for t in &mut self.tiles[ty * self.cols + tx0..=ty * self.cols + tx1] {
                *t = (t.rotate_left(5) ^ h).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
            }
        }
    }
}

/// A rectangle of physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PxRect {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

/// What changed since the last frame, found by hashing every drawing
/// operation into tiles (the record pass in the module docs). Both
/// renderers use it: `Frame` on the CPU, the GPU renderer for its
/// persistent per-window picture.
pub(crate) struct Damage {
    width: usize,
    height: usize,
    scale: f32,
    /// Tile hashes of the current picture; empty when it must be redrawn
    /// whole.
    tiles: Vec<u64>,
    rec: Recorder,
    frames: u64,
    full_redraw: bool,
}

impl Damage {
    pub(crate) fn new() -> Self {
        Damage {
            width: 0,
            height: 0,
            scale: 0.0,
            tiles: Vec::new(),
            rec: Recorder { cols: 0, rows: 0, tiles: Vec::new(), nonce: 0 },
            frames: 0,
            full_redraw: std::env::var_os("LIMITLESS_UI_FULL_REDRAW").is_some_and(|v| v != "0"),
        }
    }

    /// Redraw everything next time.
    pub(crate) fn invalidate(&mut self) {
        self.tiles.clear();
    }

    /// Record what `paint` draws at this size and scale and return the
    /// rectangles that differ from last time (all of it after a change of
    /// size or scale, or `invalidate`), clipped to the picture. Empty:
    /// nothing changed. The caller must then redraw those rectangles.
    pub(crate) fn dirty(
        &mut self,
        width: usize,
        height: usize,
        scale: f32,
        text: &Text,
        paint: &mut impl FnMut(&mut Canvas),
    ) -> Vec<PxRect> {
        if width == 0 || height == 0 {
            return Vec::new();
        }
        if width != self.width || height != self.height || scale != self.scale || self.full_redraw {
            self.width = width;
            self.height = height;
            self.scale = scale;
            self.tiles.clear();
        }
        self.frames += 1;
        self.rec.reset(width, height, self.frames);
        {
            let mut canvas = Canvas::recorder(&mut self.rec, width, height, scale, text);
            paint(&mut canvas);
        }
        let rects = if self.tiles.len() == self.rec.tiles.len() {
            dirty_rects(&self.tiles, &self.rec.tiles, self.rec.cols, self.rec.rows)
        } else {
            vec![(0, 0, self.rec.cols, self.rec.rows)]
        };
        std::mem::swap(&mut self.tiles, &mut self.rec.tiles);
        rects
            .into_iter()
            .map(|(x0, y0, x1, y1)| {
                let (x0, y0) = (x0 * TILE, y0 * TILE);
                let (x1, y1) = ((x1 * TILE).min(width), (y1 * TILE).min(height));
                PxRect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
            })
            .collect()
    }
}

/// The last picture of a window, redrawn in part; see the module docs.
pub struct Frame {
    width: usize,
    height: usize,
    pixels: Vec<u32>,
    damage: Damage,
}

impl Default for Frame {
    fn default() -> Self {
        Self::new()
    }
}

impl Frame {
    pub fn new() -> Self {
        Frame { width: 0, height: 0, pixels: Vec::new(), damage: Damage::new() }
    }

    /// Redraw everything next time.
    pub fn invalidate(&mut self) {
        self.damage.invalidate();
    }

    /// The picture, `width * height` pixels as 0RGB.
    pub fn pixels(&self) -> &[u32] {
        &self.pixels
    }

    pub fn width(&self) -> usize {
        self.width
    }

    /// Bring the picture up to date with what `paint` draws at this size and
    /// scale, and return the rectangles that were redrawn (empty: nothing
    /// changed). `paint` runs once to record and once per redrawn rectangle,
    /// so it must draw the same thing each time.
    pub fn render(
        &mut self,
        width: usize,
        height: usize,
        scale: f32,
        text: &Text,
        mut paint: impl FnMut(&mut Canvas),
    ) -> Vec<PxRect> {
        if width == 0 || height == 0 {
            return Vec::new();
        }
        if width != self.width || height != self.height {
            // `Damage` sees the new size too and redraws everything.
            self.width = width;
            self.height = height;
            self.pixels.clear();
            self.pixels.resize(width * height, 0);
        }
        let rects = self.damage.dirty(width, height, scale, text, &mut paint);
        if rects == [PxRect { x: 0, y: 0, w: width, h: height }] {
            // Redrawn whole: start from black, as a new picture does.
            self.pixels.fill(0);
        }
        for r in &rects {
            let clip = (r.x, r.y, r.x + r.w, r.y + r.h);
            let mut canvas = Canvas::new_clipped(&mut self.pixels, width, height, scale, text, clip);
            paint(&mut canvas);
        }
        rects
    }
}

/// Group the tiles that differ between `old` and `new` into at most
/// `MAX_RECTS` rectangles, in tiles: (x0, y0, x1, y1), end exclusive.
fn dirty_rects(old: &[u64], new: &[u64], cols: usize, rows: usize) -> Vec<(usize, usize, usize, usize)> {
    let mut done: Vec<(usize, usize, usize, usize)> = Vec::new();
    // Rectangles still growing downward, from the previous row's runs.
    let mut open: Vec<(usize, usize, usize, usize)> = Vec::new();
    for ty in 0..rows {
        let row = ty * cols;
        let mut runs = Vec::new();
        let mut tx = 0;
        while tx < cols {
            if old[row + tx] == new[row + tx] {
                tx += 1;
                continue;
            }
            let start = tx;
            while tx < cols && old[row + tx] != new[row + tx] {
                tx += 1;
            }
            runs.push((start, tx));
        }
        let mut next = Vec::new();
        for (x0, x1) in runs {
            match open.iter().position(|r| r.0 == x0 && r.2 == x1) {
                Some(i) => {
                    let r = open.swap_remove(i);
                    next.push((r.0, r.1, r.2, ty + 1));
                }
                None => next.push((x0, ty, x1, ty + 1)),
            }
        }
        done.append(&mut open);
        open = next;
    }
    done.append(&mut open);

    let area = |r: (usize, usize, usize, usize)| (r.2 - r.0) * (r.3 - r.1);
    let union = |a: (usize, usize, usize, usize), b: (usize, usize, usize, usize)| {
        (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))
    };
    if done.len() > 64 {
        // Scattered changes: one box around them all.
        let all = done.iter().copied().reduce(union).unwrap();
        return vec![all];
    }
    // Merge the pair that wastes the least area until few enough remain.
    while done.len() > MAX_RECTS {
        let mut best = (usize::MAX, 0, 1);
        for i in 0..done.len() {
            for j in i + 1..done.len() {
                let u = union(done[i], done[j]);
                let waste = area(u).saturating_sub(area(done[i]) + area(done[j]));
                if waste < best.0 {
                    best = (waste, i, j);
                }
            }
        }
        let (_, i, j) = best;
        let b = done.swap_remove(j);
        done[i] = union(done[i], b);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base::color::Color;
    use crate::base::geometry::{Point, Rect, Size};

    fn font() -> Text {
        Text::from_bytes(include_bytes!("../../tests/fonts/DejaVuSans.ttf").to_vec()).unwrap()
    }

    fn scene(c: &mut Canvas, x: f32) {
        c.clear(Color::rgb(0x202020));
        c.fill_rounded_rect(Rect::new(Point::new(10.0, 10.0), Size::new(100.0, 40.0)), 6.0, Color::rgb(0x3366FF));
        c.draw_text("Hello", Point::new(20.0, 20.0), 14.0, Color::rgb(0xFFFFFF));
        c.fill_circle(Point::new(x, 150.0), 10.0, Color::rgb(0xFF0000));
    }

    #[test]
    fn first_frame_is_full_then_nothing_then_only_the_change() {
        let text = font();
        let mut f = Frame::new();
        let r = f.render(300, 200, 1.0, &text, |c| scene(c, 50.0));
        assert_eq!(r, vec![PxRect { x: 0, y: 0, w: 300, h: 200 }]);
        assert!(f.render(300, 200, 1.0, &text, |c| scene(c, 50.0)).is_empty());
        let r = f.render(300, 200, 1.0, &text, |c| scene(c, 250.0));
        let covered: usize = r.iter().map(|r| r.w * r.h).sum();
        assert!(covered < 300 * 200 / 2, "{r:?}");
    }

    #[test]
    fn partial_redraw_matches_full_redraw() {
        let text = font();
        let mut f = Frame::new();
        f.render(300, 200, 1.0, &text, |c| scene(c, 50.0));
        f.render(300, 200, 1.0, &text, |c| scene(c, 250.0));
        let mut full = vec![0u32; 300 * 200];
        scene(&mut Canvas::new(&mut full, 300, 200, 1.0, &text), 250.0);
        assert!(f.pixels() == &full[..]);
    }

    #[test]
    fn dirty_tiles_merge_into_rects() {
        let old = vec![0u64; 16];
        let mut new = old.clone();
        // 4x4 tiles; a 2x2 block changes.
        for i in [5, 6, 9, 10] {
            new[i] = 1;
        }
        assert_eq!(dirty_rects(&old, &new, 4, 4), vec![(1, 1, 3, 3)]);
    }
}
