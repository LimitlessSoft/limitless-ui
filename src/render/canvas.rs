//! Our own rasterizer. Takes logical coordinates, writes physical pixels.
//!
//! Everything drawn is plain data (shapes, paints, text, images), so a frame
//! can also be *recorded* instead of rasterized: see `render::frame`, which
//! uses that to redraw only the parts of the window that changed. The only
//! exception is `fill_shape`, which takes a Rust closure; wrap such drawing
//! in `keyed` so a recording can tell when it changes.

use std::f32::consts::{FRAC_PI_2, TAU};
use std::hash::{Hash, Hasher};
use std::ops::Range;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect};
use crate::render::bitmap::Bitmap;
use crate::render::clusters;
#[cfg(feature = "emoji")]
use crate::render::emoji::Picture;
use crate::render::frame::{FxHasher, Recorder};
use crate::render::list::{kind, Cmd, DisplayList, Inst, TexKey, Upload, DATA_TEX};
use crate::render::stroke::{self, hole_depth, Dash, Shadow, ShadowShape, Stroke, TILE};
use crate::render::text::{Glyph, GlyphRef, Piece, Text};

/// Polygons with more corners than this are drawn as masks on the GPU.
const POLYGON_MAX: usize = 1024;

pub struct Canvas<'a> {
    /// The pixels; empty while recording.
    buf: &'a mut [u32],
    /// Set while recording instead of drawing.
    rec: Option<&'a mut Recorder>,
    /// Set while building a GPU display list instead of drawing.
    list: Option<&'a mut DisplayList>,
    width: usize,
    height: usize,
    /// `buf` holds the pixels from (`ox`, `oy`) on, `stride` per row.
    stride: usize,
    ox: usize,
    oy: usize,
    scale: f32,
    text: &'a Text,
    /// Physical pixels outside this box are not touched: (x0, y0, x1, y1), end exclusive.
    clip: (usize, usize, usize, usize),
    /// Multiplies the alpha of everything drawn (0..=1).
    opacity: f32,
}

/// What fills a shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    Solid(Color),
    /// Colors blend along the line from `from` to `to` (logical); before
    /// `from` and after `to` the end colors continue.
    Linear {
        from: Point,
        to: Point,
        stops: Stops,
    },
    /// A checkerboard of `cell`-sized squares, `a` at `origin`.
    Checker {
        origin: Point,
        cell: f32,
        a: Color,
        b: Color,
    },
    /// Diagonal stripes (top-left to bottom-right): every `period` logical
    /// pixels along x, the first half is `color`, the rest left clear.
    /// `offset` slides them along.
    Stripes {
        period: f32,
        offset: f32,
        color: Color,
    },
}

/// Up to `Stops::MAX` gradient colors at positions 0..=1, in order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stops {
    len: u8,
    items: [(f32, Color); Stops::MAX],
}

impl Stops {
    pub const MAX: usize = 8;

    /// Panics without stops or with more than `Stops::MAX`.
    pub fn new(stops: &[(f32, Color)]) -> Self {
        assert!(!stops.is_empty() && stops.len() <= Self::MAX, "1..=8 gradient stops");
        let mut items = [(0.0, Color::rgba(0, 0)); Self::MAX];
        items[..stops.len()].copy_from_slice(stops);
        Stops { len: stops.len() as u8, items }
    }

    /// `n` colors spread evenly from 0 to 1.
    pub fn even(colors: &[Color]) -> Self {
        let n = colors.len();
        let stops: Vec<(f32, Color)> =
            colors.iter().enumerate().map(|(i, &c)| (if n > 1 { i as f32 / (n - 1) as f32 } else { 0.0 }, c)).collect();
        Self::new(&stops)
    }

    pub fn as_slice(&self) -> &[(f32, Color)] {
        &self.items[..self.len as usize]
    }

    fn at(&self, t: f32) -> Color {
        let s = self.as_slice();
        if t <= s[0].0 {
            return s[0].1;
        }
        for w in s.windows(2) {
            let ((t0, a), (t1, b)) = (w[0], w[1]);
            if t <= t1 {
                let k = if t1 > t0 { (t - t0) / (t1 - t0) } else { 1.0 };
                let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k + 0.5) as u8;
                return Color { r: mix(a.r, b.r), g: mix(a.g, b.g), b: mix(a.b, b.b), a: mix(a.a, b.a) };
            }
        }
        s[s.len() - 1].1
    }
}

impl Paint {
    /// A two-color gradient from `from` to `to`.
    pub fn linear(from: Point, to: Point, a: Color, b: Color) -> Self {
        Paint::Linear { from, to, stops: Stops::even(&[a, b]) }
    }

    /// The color at logical point `p`; `scale` is physical pixels per
    /// logical one (for antialiasing stripe edges).
    fn at(&self, p: Point, scale: f32) -> Color {
        match *self {
            Paint::Solid(c) => c,
            Paint::Linear { from, to, ref stops } => {
                let (dx, dy) = (to.x - from.x, to.y - from.y);
                let len2 = dx * dx + dy * dy;
                let t = if len2 > 0.0 { ((p.x - from.x) * dx + (p.y - from.y) * dy) / len2 } else { 0.0 };
                stops.at(t)
            }
            Paint::Checker { origin, cell, a, b } => {
                let cell = cell.max(1e-3);
                let i = ((p.x - origin.x) / cell).floor() as i64 + ((p.y - origin.y) / cell).floor() as i64;
                if i.rem_euclid(2) == 0 {
                    a
                } else {
                    b
                }
            }
            Paint::Stripes { period, offset, color } => {
                let period = period.max(1e-3);
                let t = (p.x - p.y - offset).rem_euclid(period);
                let half = period / 2.0;
                // Distance to the nearest stripe edge, along x - y; positive inside.
                let d = if t < half { t.min(half - t) } else { -(t - half).min(period - t) };
                let cov = (d * scale / std::f32::consts::SQRT_2 + 0.5).clamp(0.0, 1.0);
                Color { a: (color.a as f32 * cov + 0.5) as u8, ..color }
            }
        }
    }

    fn hash_into(&self, h: &mut FxHasher) {
        match *self {
            Paint::Solid(c) => (0u8, pack(c)).hash(h),
            Paint::Linear { from, to, ref stops } => {
                (1u8, bits(from), bits(to)).hash(h);
                for (t, c) in stops.as_slice() {
                    (t.to_bits(), pack(*c)).hash(h);
                }
            }
            Paint::Checker { origin, cell, a, b } => (2u8, bits(origin), cell.to_bits(), pack(a), pack(b)).hash(h),
            Paint::Stripes { period, offset, color } => (3u8, period.to_bits(), offset.to_bits(), pack(color)).hash(h),
        }
    }
}

impl From<Color> for Paint {
    fn from(c: Color) -> Self {
        Paint::Solid(c)
    }
}

/// A ring, a disc, or a piece of one: everything between radii `inner` and
/// `outer` around `center` whose angle is within `sweep` of `start`
/// (radians, 0 pointing right, growing clockwise on screen).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arc {
    pub center: Point,
    pub outer: f32,
    /// 0 for a disc or pie slice.
    pub inner: f32,
    pub start: f32,
    /// `TAU` or more: the whole ring.
    pub sweep: f32,
    /// Round both ends (half circles on the middle of the band).
    pub round_caps: bool,
    /// Keep this far (logical) from both straight edges, e.g. the gap
    /// between pie slices.
    pub inset: f32,
}

impl Arc {
    /// A whole ring `width` thick, centered on radius `radius`.
    pub fn ring(center: Point, radius: f32, width: f32) -> Self {
        Arc {
            center,
            outer: radius + width / 2.0,
            inner: (radius - width / 2.0).max(0.0),
            start: 0.0,
            sweep: TAU,
            round_caps: false,
            inset: 0.0,
        }
    }

    /// Part of `ring`, from `start` over `sweep`.
    pub fn stroke(center: Point, radius: f32, width: f32, start: f32, sweep: f32) -> Self {
        Arc { start, sweep, ..Arc::ring(center, radius, width) }
    }

    pub fn with_round_caps(self) -> Self {
        Arc { round_caps: true, ..self }
    }
}

impl<'a> Canvas<'a> {
    pub fn new(buf: &'a mut [u32], width: usize, height: usize, scale: f32, text: &'a Text) -> Self {
        assert_eq!(buf.len(), width * height);
        Self {
            buf,
            rec: None,
            list: None,
            width,
            height,
            stride: width,
            ox: 0,
            oy: 0,
            scale,
            text,
            clip: (0, 0, width, height),
            opacity: 1.0,
        }
    }

    /// Draw only inside physical pixels `clip` (x0, y0, x1, y1).
    pub(crate) fn new_clipped(
        buf: &'a mut [u32],
        width: usize,
        height: usize,
        scale: f32,
        text: &'a Text,
        clip: (usize, usize, usize, usize),
    ) -> Self {
        Self::new(buf, width, height, scale, text).clipped(clip)
    }

    /// This canvas, drawing only inside physical pixels `clip` (x0, y0,
    /// x1, y1) and the clip it already had.
    pub(crate) fn clipped(mut self, clip: (usize, usize, usize, usize)) -> Self {
        let old = self.clip;
        let x0 = clip.0.max(old.0);
        let y0 = clip.1.max(old.1);
        self.clip = (x0, y0, clip.2.min(old.2).max(x0), clip.3.min(old.3).max(y0));
        self
    }

    /// A canvas that draws nothing and only notes what would be drawn where.
    pub(crate) fn recorder(rec: &'a mut Recorder, width: usize, height: usize, scale: f32, text: &'a Text) -> Self {
        Self {
            buf: &mut [],
            rec: Some(rec),
            list: None,
            width,
            height,
            stride: width,
            ox: 0,
            oy: 0,
            scale,
            text,
            clip: (0, 0, width, height),
            opacity: 1.0,
        }
    }

    /// A canvas that draws nothing and adds GPU commands to `list`.
    pub(crate) fn display_list(
        list: &'a mut DisplayList,
        width: usize,
        height: usize,
        scale: f32,
        text: &'a Text,
    ) -> Self {
        Self {
            buf: &mut [],
            rec: None,
            list: Some(list),
            width,
            height,
            stride: width,
            ox: 0,
            oy: 0,
            scale,
            text,
            clip: (0, 0, width, height),
            opacity: 1.0,
        }
    }

    /// A canvas over just the pixels `x0..x0 + w`, `y0..y0 + h` of a bigger
    /// picture; `buf` holds only those (`w * h`).
    pub(crate) fn region(
        buf: &'a mut [u32],
        x0: usize,
        y0: usize,
        w: usize,
        h: usize,
        scale: f32,
        text: &'a Text,
    ) -> Self {
        assert_eq!(buf.len(), w * h);
        Self {
            buf,
            rec: None,
            list: None,
            width: x0 + w,
            height: y0 + h,
            stride: w,
            ox: x0,
            oy: y0,
            scale,
            text,
            clip: (x0, y0, x0 + w, y0 + h),
            opacity: 1.0,
        }
    }

    /// Index in `buf` of the start of physical row `y` (before `ox`).
    #[inline(always)]
    fn row(&self, y: usize) -> usize {
        (y - self.oy) * self.stride
    }

    /// The font, for measuring text before drawing it.
    pub fn text(&self) -> &'a Text {
        self.text
    }

    /// Whether this canvas only records (draws nothing). Painting code
    /// never needs this; it is for drawing helpers with their own caches.
    pub fn is_recording(&self) -> bool {
        self.rec.is_some()
    }

    /// Run `draw` with drawing limited to `r` (and to any clip already active).
    pub fn with_clip(&mut self, r: Rect, draw: impl FnOnce(&mut Self)) {
        let old = self.clip;
        let s = self.scale;
        let to_px = |v: f32| (v * s).max(0.0) as usize;
        let x0 = to_px(r.x.floor()).max(old.0);
        let y0 = to_px(r.y.floor()).max(old.1);
        let x1 = to_px((r.x + r.w).ceil()).min(old.2).max(x0);
        let y1 = to_px((r.y + r.h).ceil()).min(old.3).max(y0);
        self.clip = (x0, y0, x1, y1);
        draw(self);
        self.clip = old;
    }

    /// Run `draw` with everything it draws `factor` times larger, measured
    /// from the canvas's top-left corner: a point at (x, y) lands where
    /// (x * factor, y * factor) is outside. Text and shapes stay sharp.
    pub fn with_scale(&mut self, factor: f32, draw: impl FnOnce(&mut Self)) {
        let old = self.scale;
        self.scale = old * factor;
        draw(self);
        self.scale = old;
    }

    /// Run `draw` with everything it draws faded by `opacity` (0..=1),
    /// on top of any fade already active.
    pub fn with_opacity(&mut self, opacity: f32, draw: impl FnOnce(&mut Self)) {
        let old = self.opacity;
        self.opacity = old * opacity.clamp(0.0, 1.0);
        draw(self);
        self.opacity = old;
    }

    /// Drawing whose result depends only on `key` and stays inside `area`
    /// (it is clipped to it). A recording notes the key instead of running
    /// `draw`, so this is how closure-based drawing like `fill_shape` keeps
    /// partial redraws working. Icons are drawn this way.
    pub fn keyed(&mut self, area: Rect, key: impl Hash, draw: impl Fn(&mut Canvas<'_>)) {
        if self.note_logical(area, |h| key.hash(h)) {
            return;
        }
        if self.list.is_some() {
            let s = self.scale;
            let b = (area.x * s, area.y * s, (area.x + area.w) * s, (area.y + area.h) * s);
            self.push_mask(b, (21u8, key), |c| c.with_clip(area, |c| draw(c)));
            return;
        }
        self.with_clip(area, |c| draw(c));
    }

    pub fn clear(&mut self, c: Color) {
        let (x0, y0, x1, y1) = self.clip;
        if self.note_px((x0, y0, x1, y1), |h| (10u8, pack(c)).hash(h)) {
            return;
        }
        if self.list.is_some() {
            let r = [x0 as f32, y0 as f32, x1 as f32, y1 as f32];
            let color = [c.r as f32 / 255.0, c.g as f32 / 255.0, c.b as f32 / 255.0, 1.0];
            self.push(Inst { rect: r, color, p: r, k: [kind::RECT, 0, 0, 0], ..Inst::default() }, 0);
            return;
        }
        let p = c.pack();
        for y in y0..y1 {
            let row = self.row(y) - self.ox;
            self.buf[row + x0..row + x1].fill(p);
        }
    }

    // ----- display lists (GPU) -----

    /// `c` as straight 0..=1 floats, faded by the current opacity.
    fn rgba(&self, c: Color) -> [f32; 4] {
        [c.r as f32 / 255.0, c.g as f32 / 255.0, c.b as f32 / 255.0, c.a as f32 / 255.0 * self.opacity]
    }

    /// Add `inst` to the display list, scissored to the current clip.
    fn push(&mut self, inst: Inst, tex: TexKey) {
        let (x0, y0, x1, y1) = self.clip;
        let r = inst.rect;
        if x0 >= x1 || y0 >= y1 || r[2] <= x0 as f32 || r[0] >= x1 as f32 || r[3] <= y0 as f32 || r[1] >= y1 as f32 {
            return;
        }
        if let Some(list) = &mut self.list {
            list.cmds.push(Cmd { inst, tex, clip: (x0 as u32, y0 as u32, x1 as u32, y1 as u32) });
        }
    }

    /// For the display list: the instance color, `k[3]` and texture that
    /// draw `paint`. A solid color is the color itself, `k[3]` 0 and no
    /// texture; any other paint goes into the frame's data table (`k[3]`
    /// is its row + 1, the texture `DATA_TEX`) and the color is white
    /// faded by the opacity. The shader then works out each pixel's color
    /// like `Paint::at`. `None` when the table is full.
    ///
    /// Rows of four floats (all values stay exact: small integers, the
    /// paint's own floats, color channels as 0..=255): first
    /// `[kind (1 linear, 2 checker, 3 stripes), stop count, scale, 0]`,
    /// then per kind: linear `[from.x, from.y, to.x, to.y]`, the stop
    /// positions four per row, then one row per stop color; checker
    /// `[origin.x, origin.y, cell, 0]` and the colors `a`, `b`; stripes
    /// `[period, offset, 0, 0]` and the color.
    fn gpu_paint(&mut self, paint: &Paint) -> Option<([f32; 4], u32, TexKey)> {
        let c = |c: Color| [c.r as f32, c.g as f32, c.b as f32, c.a as f32];
        let mut rows = [[0f32; 4]; 4 + Stops::MAX];
        let s = self.scale;
        let n = match *paint {
            Paint::Solid(col) => return Some((self.rgba(col), 0, 0)),
            Paint::Linear { from, to, ref stops } => {
                let st = stops.as_slice();
                let ts = st.len().div_ceil(4);
                rows[0] = [1.0, st.len() as f32, s, 0.0];
                rows[1] = [from.x, from.y, to.x, to.y];
                for (i, &(t, col)) in st.iter().enumerate() {
                    rows[2 + i / 4][i % 4] = t;
                    rows[2 + ts + i] = c(col);
                }
                2 + ts + st.len()
            }
            Paint::Checker { origin, cell, a, b } => {
                rows[0] = [2.0, 0.0, s, 0.0];
                rows[1] = [origin.x, origin.y, cell.max(1e-3), 0.0];
                rows[2] = c(a);
                rows[3] = c(b);
                4
            }
            Paint::Stripes { period, offset, color } => {
                rows[0] = [3.0, 0.0, s, 0.0];
                rows[1] = [period.max(1e-3), offset, 0.0, 0.0];
                rows[2] = c(color);
                3
            }
        };
        let at = self.list.as_mut()?.push_data(rows[..n].iter().copied())?;
        Some(([1.0, 1.0, 1.0, self.opacity], at + 1, DATA_TEX))
    }

    /// For the display list: rasterize `draw` on the CPU into a texture
    /// covering physical box `b` (cached under `key`) and draw that.
    fn push_mask(&mut self, b: (f32, f32, f32, f32), key: impl Hash, draw: impl Fn(&mut Canvas<'_>)) {
        let x0 = (b.0 - 1.0).floor().max(0.0) as usize;
        let y0 = (b.1 - 1.0).floor().max(0.0) as usize;
        let x1 = ((b.2 + 1.0).ceil().max(0.0) as usize).min(self.width);
        let y1 = ((b.3 + 1.0).ceil().max(0.0) as usize).min(self.height);
        let (cx0, cy0, cx1, cy1) = self.clip;
        if x0 >= x1 || y0 >= y1 || x1 <= cx0 || x0 >= cx1 || y1 <= cy0 || y0 >= cy1 {
            return;
        }
        // Opacity is drawn into the mask, as the CPU applies it: to each
        // shape, not to the group (overlapping shapes show through).
        let opacity = self.opacity;
        let mut h = FxHasher::default();
        (key, x0, y0, x1, y1, self.scale.to_bits(), opacity.to_bits()).hash(&mut h);
        let key = h.finish() | 1; // never 0, which means "no texture"
        let (scale, text) = (self.scale, self.text);
        let Some(list) = &mut self.list else { return };
        if !list.has_texture(key) {
            let (w, h) = (x1 - x0, y1 - y0);
            // Drawn over black and over white: from the two results follow
            // both the coverage and the (premultiplied) color.
            let mut black = vec![0u32; w * h];
            let mut white = vec![0xFF_FFFFu32; w * h];
            for buf in [&mut black, &mut white] {
                let mut c = Canvas::region(buf, x0, y0, w, h, scale, text);
                c.opacity = opacity;
                draw(&mut c);
            }
            let mut rgba = Vec::with_capacity(w * h * 4);
            for (&b, &wh) in black.iter().zip(&white) {
                let ch = |v: u32, sh: u32| ((v >> sh) & 0xFF) as i32;
                let a = 255 - (ch(wh, 8) - ch(b, 8)).clamp(0, 255);
                rgba.extend_from_slice(&[ch(b, 16) as u8, ch(b, 8) as u8, ch(b, 0) as u8, a as u8]);
            }
            list.add_texture(Upload { key, width: w as u32, height: h as u32, rgba });
        }
        let (x0, y0, x1, y1) = (x0 as f32, y0 as f32, x1 as f32, y1 as f32);
        let inst = Inst {
            rect: [x0, y0, x1, y1],
            color: [1.0, 1.0, 1.0, 1.0],
            p: [x0, y0, 0.0, 0.0],
            k: [kind::MASK, 0, 0, 0],
            ..Inst::default()
        };
        self.push(inst, key);
    }

    // ----- recording -----

    /// In record mode, note an operation covering the physical box
    /// `b` (clipped here), identified by what `key` hashes, and return
    /// true: the caller then skips drawing.
    fn note_px(&mut self, b: (usize, usize, usize, usize), key: impl FnOnce(&mut FxHasher)) -> bool {
        let Some(rec) = &mut self.rec else {
            return false;
        };
        let (cx0, cy0, cx1, cy1) = self.clip;
        let b = (b.0.max(cx0), b.1.max(cy0), b.2.min(cx1), b.3.min(cy1));
        if b.0 >= b.2 || b.1 >= b.3 {
            return true;
        }
        let mut h = FxHasher::default();
        key(&mut h);
        (self.clip, self.opacity.to_bits()).hash(&mut h);
        rec.add(b, h.finish());
        true
    }

    /// `note_px` for a logical rectangle, grown by a pixel for antialiasing.
    fn note_logical(&mut self, r: Rect, key: impl FnOnce(&mut FxHasher)) -> bool {
        if !self.is_recording() {
            return false;
        }
        let s = self.scale;
        let b = (
            (r.x * s - 1.0).floor().max(0.0) as usize,
            (r.y * s - 1.0).floor().max(0.0) as usize,
            ((r.x + r.w) * s + 1.0).ceil().max(0.0) as usize,
            ((r.y + r.h) * s + 1.0).ceil().max(0.0) as usize,
        );
        self.note_px(b, key)
    }

    // ----- rasterizing helpers -----

    /// Physical pixel box covering `x0..x1`, `y0..y1` (physical floats),
    /// within the clip. `None` if empty.
    fn px_box(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> Option<(usize, usize, usize, usize)> {
        let (cx0, cy0, cx1, cy1) = self.clip;
        let px0 = (x0.floor().max(0.0) as usize).max(cx0);
        let py0 = (y0.floor().max(0.0) as usize).max(cy0);
        let px1 = (x1.ceil().max(0.0) as usize).min(cx1);
        let py1 = (y1.ceil().max(0.0) as usize).min(cy1);
        (px0 < px1 && py0 < py1).then_some((px0, py0, px1, py1))
    }

    /// Alpha-blend `c` into pixel index `i` with extra `coverage` (0..=1).
    /// The caller keeps `i` inside the clip.
    #[inline(always)]
    fn blend_at(&mut self, i: usize, c: Color, coverage: f32) {
        let a = (c.a as f32 / 255.0) * coverage * self.opacity;
        if a <= 0.0 {
            return;
        }
        let buf = &mut *self.buf;
        if a >= 1.0 {
            buf[i] = c.pack();
            return;
        }
        let a = (a * 256.0 + 0.5) as u32;
        let na = 256 - a;
        let dst = buf[i];
        let mix = |s: u8, d: u32| (s as u32 * a + d * na + 128) >> 8;
        buf[i] = (mix(c.r, (dst >> 16) & 0xFF) << 16) | (mix(c.g, (dst >> 8) & 0xFF) << 8) | mix(c.b, dst & 0xFF);
    }

    /// Fill `bx` (physical) with `paint`, each pixel weighted by
    /// `coverage(cx, cy)` at its center (physical).
    fn fill_coverage(&mut self, bx: (usize, usize, usize, usize), paint: &Paint, coverage: impl Fn(f32, f32) -> f32) {
        let (x0, y0, x1, y1) = bx;
        let s = self.scale;
        let solid = match paint {
            Paint::Solid(c) => Some(*c),
            _ => None,
        };
        for py in y0..y1 {
            let cy = py as f32 + 0.5;
            let row = self.row(py);
            for px in x0..x1 {
                let cx = px as f32 + 0.5;
                let cov = coverage(cx, cy);
                if cov > 0.0 {
                    let c = solid.unwrap_or_else(|| paint.at(Point::new(cx / s, cy / s), s));
                    self.blend_at(row + px - self.ox, c, cov);
                }
            }
        }
    }

    // ----- shapes -----

    /// Fill whatever part of `area` the `inside` test accepts (logical
    /// coordinates), antialiased with 4x4 samples per pixel. For one-off
    /// shapes the others can't make. A closure can't be recorded, so
    /// outside `keyed` this area is redrawn every frame.
    pub fn fill_shape(&mut self, area: Rect, color: Color, inside: impl Fn(Point) -> bool) {
        if self.is_recording() {
            let nonce = self.rec.as_ref().map_or(0, |r| r.nonce());
            self.note_logical(area, |h| (11u8, nonce).hash(h));
            return;
        }
        if let Some(list) = &self.list {
            // A closure can't be compared: a new texture every frame.
            let s = self.scale;
            let b = (area.x * s, area.y * s, (area.x + area.w) * s, (area.y + area.h) * s);
            let key = (11u8, list.frame, list.cmds.len());
            self.push_mask(b, key, |c| c.fill_shape_px(area, color, &inside));
            return;
        }
        self.fill_shape_px(area, color, &inside);
    }

    fn fill_shape_px(&mut self, area: Rect, color: Color, inside: &dyn Fn(Point) -> bool) {
        let s = self.scale;
        let Some((x0, y0, x1, y1)) = self.px_box(area.x * s, area.y * s, (area.x + area.w) * s, (area.y + area.h) * s)
        else {
            return;
        };
        const N: usize = 4;
        for py in y0..y1 {
            for px in x0..x1 {
                let mut hits = 0;
                for sy in 0..N {
                    for sx in 0..N {
                        let x = (px as f32 + (sx as f32 + 0.5) / N as f32) / s;
                        let y = (py as f32 + (sy as f32 + 0.5) / N as f32) / s;
                        if inside(Point::new(x, y)) {
                            hits += 1;
                        }
                    }
                }
                if hits > 0 {
                    self.blend_at(self.row(py) + px - self.ox, color, hits as f32 / (N * N) as f32);
                }
            }
        }
    }

    /// Fill between two polylines `top` and `bottom` (logical, each sorted
    /// by x; either may be the lower one) from `top`'s first x to its last.
    /// Past its ends a line keeps its end height. One pass per pixel
    /// column, so it stays cheap for big areas like chart fills.
    /// Antialiased vertically along the edges and horizontally at the ends.
    pub fn fill_area(&mut self, top: &[Point], bottom: &[Point], paint: impl Into<Paint>) {
        let paint = paint.into();
        if top.len() < 2 || bottom.is_empty() {
            return;
        }
        let (x0, x1) = (top[0].x, top[top.len() - 1].x);
        if self.is_recording() {
            let (mut y0, mut y1) = (f32::INFINITY, f32::NEG_INFINITY);
            for p in top.iter().chain(bottom) {
                y0 = y0.min(p.y);
                y1 = y1.max(p.y);
            }
            let area = Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
            self.note_logical(area, |h| {
                12u8.hash(h);
                paint.hash_into(h);
                top.len().hash(h);
                top.iter().chain(bottom).for_each(|p| bits(*p).hash(h));
            });
            return;
        }
        if self.list.is_some() && self.area_on_gpu(top, bottom, &paint) {
            return;
        }
        if self.list.is_some() {
            // Only when the frame's paint table is full.
            let (mut y0, mut y1) = (f32::INFINITY, f32::NEG_INFINITY);
            for p in top.iter().chain(bottom) {
                y0 = y0.min(p.y);
                y1 = y1.max(p.y);
            }
            let s = self.scale;
            let mut h = FxHasher::default();
            12u8.hash(&mut h);
            paint.hash_into(&mut h);
            top.len().hash(&mut h);
            top.iter().chain(bottom).for_each(|p| bits(*p).hash(&mut h));
            self.push_mask((x0 * s, y0 * s, x1 * s, y1 * s), h.finish(), |c| c.fill_area(top, bottom, paint));
            return;
        }
        let s = self.scale;
        let (cx0, cy0, cx1, cy1) = self.clip;
        let (fx0, fx1) = (x0 * s, x1 * s);
        let px0 = (fx0.floor().max(0.0) as usize).max(cx0);
        let px1 = (fx1.ceil().max(0.0) as usize).min(cx1);
        let solid = match paint {
            Paint::Solid(c) => Some(c),
            _ => None,
        };
        let (mut ti, mut bi) = (0, 0);
        for px in px0..px1 {
            let cov_x = ((px as f32 + 1.0).min(fx1) - (px as f32).max(fx0)).clamp(0.0, 1.0);
            if cov_x <= 0.0 {
                continue;
            }
            let x = (px as f32 + 0.5) / s;
            let (a, b) = (walk_y(top, &mut ti, x), walk_y(bottom, &mut bi, x));
            let (t, bt) = (a.min(b) * s, a.max(b) * s);
            let py0 = (t.floor().max(0.0) as usize).max(cy0);
            let py1 = (bt.ceil().max(0.0) as usize).min(cy1);
            for py in py0..py1 {
                let cov_y = ((py as f32 + 1.0).min(bt) - (py as f32).max(t)).clamp(0.0, 1.0);
                let c = solid.unwrap_or_else(|| paint.at(Point::new(x, (py as f32 + 0.5) / s), s));
                self.blend_at(self.row(py) + px - self.ox, c, cov_x * cov_y);
            }
        }
    }

    /// `fill_area` as GPU instances, one per stretch between breakpoints of
    /// `top` and `bottom`, so nothing is rasterized on the CPU. Returns
    /// false (draw it as a mask) when the frame's paint table is full.
    fn area_on_gpu(&mut self, top: &[Point], bottom: &[Point], paint: &Paint) -> bool {
        let s = self.scale;
        let Some((color, pref, tex)) = self.gpu_paint(paint) else {
            return false;
        };
        let k = [kind::AREA, 0, 0, pref];
        let (x0, x1) = (top[0].x, top[top.len() - 1].x);
        let (fx0, fx1) = (x0 * s, x1 * s);
        // Breakpoints: every x where either line bends, within the area.
        let mut xs: Vec<f32> = top.iter().chain(bottom).map(|p| p.x).filter(|&x| x > x0 && x < x1).collect();
        xs.push(x0);
        xs.push(x1);
        xs.sort_unstable_by(f32::total_cmp);
        xs.dedup();
        let (first_col, end_col) = (fx0.floor().max(0.0), (fx1.ceil()).min(self.width as f32));
        let (mut ti, mut bi) = (0, 0);
        let mut ya = (walk_y(top, &mut ti, x0), walk_y(bottom, &mut bi, x0));
        for (n, w) in xs.windows(2).enumerate() {
            let (xa, xb) = (w[0], w[1]);
            let yb = (walk_y(top, &mut ti, xb), walk_y(bottom, &mut bi, xb));
            // Columns whose centers fall in [xa, xb); the first and last
            // stretch also take the area's partly covered end columns.
            let col0 = if n == 0 { first_col } else { (xa * s - 0.5).ceil() };
            let col1 = if n + 2 == xs.len() { end_col } else { (xb * s - 0.5).ceil() };
            if col0 < col1 {
                let lo = ya.0.min(ya.1).min(yb.0).min(yb.1) * s;
                let hi = ya.0.max(ya.1).max(yb.0).max(yb.1) * s;
                let inst = Inst {
                    rect: [col0, lo.floor(), col1, hi.ceil()],
                    color,
                    p: [xa * s, ya.0 * s, xb * s, yb.0 * s],
                    q: [ya.1 * s, yb.1 * s, fx0, fx1],
                    k,
                    ..Inst::default()
                };
                self.push(inst, tex);
            }
            ya = yb;
        }
        true
    }

    /// Antialiased straight line from `a` to `b`, `width` thick, with round
    /// ends (logical coordinates).
    pub fn stroke_line(&mut self, a: Point, b: Point, width: f32, color: Color) {
        let r = width / 2.0;
        let area = Rect {
            x: a.x.min(b.x) - r,
            y: a.y.min(b.y) - r,
            w: (a.x - b.x).abs() + width,
            h: (a.y - b.y).abs() + width,
        };
        if self.note_logical(area, |h| (13u8, bits(a), bits(b), width.to_bits(), pack(color)).hash(h)) {
            return;
        }
        if self.list.is_some() {
            let s = self.scale;
            let pr = r * s;
            let rect = [area.x * s - 1.0, area.y * s - 1.0, (area.x + area.w) * s + 1.0, (area.y + area.h) * s + 1.0];
            let inst = Inst {
                rect,
                color: self.rgba(color),
                p: [a.x * s, a.y * s, b.x * s, b.y * s],
                q: [pr, 0.0, 0.0, 0.0],
                k: [kind::LINE, 0, 0, 0],
                ..Inst::default()
            };
            self.push(inst, 0);
            return;
        }
        let s = self.scale;
        let Some((x0, y0, x1, y1)) = self.px_box(area.x * s, area.y * s, (area.x + area.w) * s, (area.y + area.h) * s)
        else {
            return;
        };
        let (ax, ay, bx, by, r) = (a.x * s, a.y * s, b.x * s, b.y * s, r * s);
        let (dx, dy) = (bx - ax, by - ay);
        let len2 = dx * dx + dy * dy;
        // Only pixels within `reach` of the line along a row can be hit.
        let len = len2.sqrt();
        let reach = if dy.abs() > 1e-3 { (r + 1.0) * len / dy.abs() } else { f32::INFINITY };
        for py in y0..y1 {
            let cy = py as f32 + 0.5;
            let (mut rx0, mut rx1) = (x0, x1);
            if reach.is_finite() {
                let mid = ax + (cy - ay) * dx / dy;
                rx0 = rx0.max((mid - reach).floor().max(0.0) as usize);
                rx1 = rx1.min((mid + reach).ceil().max(0.0) as usize);
            }
            let row = self.row(py);
            for px in rx0..rx1 {
                let cx = px as f32 + 0.5;
                let t = if len2 > 0.0 { (((cx - ax) * dx + (cy - ay) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
                let (qx, qy) = (ax + t * dx - cx, ay + t * dy - cy);
                let cov = (r - (qx * qx + qy * qy).sqrt() + 0.5).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_at(row + px - self.ox, color, cov);
                }
            }
        }
    }

    /// Antialiased filled triangle (corners in logical coordinates, any order).
    pub fn fill_triangle(&mut self, a: Point, b: Point, c: Point, color: Color) {
        let area = bounds(&[a, b, c]);
        if self.note_logical(area, |h| (14u8, bits(a), bits(b), bits(c), pack(color)).hash(h)) {
            return;
        }
        if self.list.is_some() {
            let s = self.scale;
            // Exactly the pixels the CPU visits (`px_box`): near a sharp
            // corner, coverage reaches past the triangle's bounds.
            let rect = [
                (area.x * s).floor(),
                (area.y * s).floor(),
                ((area.x + area.w) * s).ceil(),
                ((area.y + area.h) * s).ceil(),
            ];
            let inst = Inst {
                rect,
                color: self.rgba(color),
                p: [a.x * s, a.y * s, b.x * s, b.y * s],
                q: [c.x * s, c.y * s, 0.0, 0.0],
                k: [kind::TRIANGLE, 0, 0, 0],
                ..Inst::default()
            };
            self.push(inst, 0);
            return;
        }
        let s = self.scale;
        let Some(bx) = self.px_box(area.x * s, area.y * s, (area.x + area.w) * s, (area.y + area.h) * s) else {
            return;
        };
        let [a, b, c] = [a, b, c].map(|p| (p.x * s, p.y * s));
        let area2 = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
        if area2.abs() < 1e-6 {
            return;
        }
        let sign = area2.signum();
        // Each edge as a unit normal line: distance = nx*x + ny*y + k, positive inside.
        let edge = |p: (f32, f32), q: (f32, f32)| {
            let (ex, ey) = (q.0 - p.0, q.1 - p.1);
            let l = (ex * ex + ey * ey).sqrt().max(1e-6);
            let (nx, ny) = (-ey / l * sign, ex / l * sign);
            (nx, ny, -(nx * p.0 + ny * p.1))
        };
        let es = [edge(a, b), edge(b, c), edge(c, a)];
        self.fill_coverage(bx, &Paint::Solid(color), |x, y| {
            let mut d = f32::INFINITY;
            for (nx, ny, k) in es {
                d = d.min(nx * x + ny * y + k);
            }
            (d + 0.5).clamp(0.0, 1.0)
        });
    }

    /// Fill a closed polygon (logical corners, even-odd rule), antialiased
    /// with 4x4 samples per pixel.
    pub fn fill_polygon(&mut self, corners: &[Point], color: Color) {
        if corners.len() < 3 {
            return;
        }
        let area = bounds(corners);
        if self.note_logical(area, |h| {
            15u8.hash(h);
            pack(color).hash(h);
            corners.iter().for_each(|p| bits(*p).hash(h));
        }) {
            return;
        }
        if self.list.is_some() {
            let s = self.scale;
            // Corners (physical, as below) two per data row; the shader
            // takes the same 4x4 samples with the same even-odd test.
            // Huge polygons would make every pixel loop over too many
            // edges: those become masks, as does a full data table.
            let rows = corners.chunks(2).map(|p| {
                let (x1, y1) = p.get(1).map_or((0.0, 0.0), |q| (q.x * s, q.y * s));
                [p[0].x * s, p[0].y * s, x1, y1]
            });
            let at =
                if corners.len() <= POLYGON_MAX { self.list.as_mut().and_then(|l| l.push_data(rows)) } else { None };
            if let Some(at) = at {
                let (x0, y0) = ((area.x * s).floor(), (area.y * s).floor());
                let (x1, y1) = (((area.x + area.w) * s).ceil(), ((area.y + area.h) * s).ceil());
                let inst = Inst {
                    rect: [x0, y0, x1, y1],
                    color: self.rgba(color),
                    k: [kind::POLYGON, at, corners.len() as u32, 0],
                    ..Inst::default()
                };
                self.push(inst, DATA_TEX);
                return;
            }
            let mut h = FxHasher::default();
            (15u8, pack(color)).hash(&mut h);
            corners.iter().for_each(|p| bits(*p).hash(&mut h));
            let b = (area.x * s, area.y * s, (area.x + area.w) * s, (area.y + area.h) * s);
            self.push_mask(b, h.finish(), |c| c.fill_polygon(corners, color));
            return;
        }
        let s = self.scale;
        let Some((x0, y0, x1, y1)) = self.px_box(area.x * s, area.y * s, (area.x + area.w) * s, (area.y + area.h) * s)
        else {
            return;
        };
        let pts: Vec<(f32, f32)> = corners.iter().map(|p| (p.x * s, p.y * s)).collect();
        const N: usize = 4;
        let mut xs: Vec<f32> = Vec::new();
        let mut hits = vec![0u8; x1 - x0];
        for py in y0..y1 {
            hits.fill(0);
            for sy in 0..N {
                // Crossings of this sample row with the edges.
                let y = py as f32 + (sy as f32 + 0.5) / N as f32;
                xs.clear();
                for (i, &(ax, ay)) in pts.iter().enumerate() {
                    let (bx, by) = pts[(i + 1) % pts.len()];
                    if (ay > y) != (by > y) {
                        xs.push(ax + (y - ay) * (bx - ax) / (by - ay));
                    }
                }
                xs.sort_by(f32::total_cmp);
                for pair in xs.as_chunks::<2>().0 {
                    for (px, hit) in (x0..x1).zip(hits.iter_mut()) {
                        for sx in 0..N {
                            let x = px as f32 + (sx as f32 + 0.5) / N as f32;
                            if x >= pair[0] && x < pair[1] {
                                *hit += 1;
                            }
                        }
                    }
                }
            }
            let row = self.row(py);
            for (px, &hit) in (x0..x1).zip(hits.iter()) {
                if hit > 0 {
                    self.blend_at(row + px - self.ox, color, hit as f32 / (N * N) as f32);
                }
            }
        }
    }

    /// Antialiased disc.
    pub fn fill_circle(&mut self, center: Point, radius: f32, color: Color) {
        self.fill_arc(Arc { inner: 0.0, ..Arc::ring(center, radius / 2.0, radius) }, color);
    }

    /// Antialiased ring, arc, disc or pie slice; see `Arc`.
    pub fn fill_arc(&mut self, arc: Arc, color: Color) {
        let r = arc.outer;
        if r <= 0.0 || arc.inner >= arc.outer || arc.sweep <= 0.0 {
            return;
        }
        let c = arc.center;
        let area = Rect { x: c.x - r, y: c.y - r, w: 2.0 * r, h: 2.0 * r };
        if self.note_logical(area, |h| {
            (16u8, bits(c), arc.outer.to_bits(), arc.inner.to_bits(), arc.start.to_bits()).hash(h);
            (arc.sweep.to_bits(), arc.round_caps, arc.inset.to_bits(), pack(color)).hash(h);
        }) {
            return;
        }
        if self.list.is_some() {
            let s = self.scale;
            let rect = [(c.x - r) * s - 1.0, (c.y - r) * s - 1.0, (c.x + r) * s + 1.0, (c.y + r) * s + 1.0];
            let full = arc.sweep >= TAU - 1e-4;
            let inst = Inst {
                rect,
                color: self.rgba(color),
                p: [c.x * s, c.y * s, arc.outer * s, arc.inner * s],
                q: [arc.start, arc.sweep.min(TAU), arc.inset * s, 0.0],
                k: [kind::ARC, full as u32, (arc.round_caps && !full) as u32, 0],
                ..Inst::default()
            };
            self.push(inst, 0);
            return;
        }
        let s = self.scale;
        let Some(bx) = self.px_box((c.x - r) * s, (c.y - r) * s, (c.x + r) * s, (c.y + r) * s) else {
            return;
        };
        let (ccx, ccy, outer, inner, inset) = (c.x * s, c.y * s, arc.outer * s, arc.inner * s, arc.inset * s);
        let full = arc.sweep >= TAU - 1e-4;
        let (start, sweep) = (arc.start, arc.sweep.min(TAU));
        // Round caps: discs on the middle of the band at both ends.
        let (mid, half) = ((outer + inner) / 2.0, (outer - inner) / 2.0);
        let cap = |a: f32| (ccx + mid * a.cos(), ccy + mid * a.sin());
        let caps = (arc.round_caps && !full).then(|| (cap(start), cap(start + sweep)));
        // Distance from a point `d` from the center, `da` radians from a
        // straight edge, to that edge's ray.
        let ray = |d: f32, da: f32| if da >= FRAC_PI_2 { f32::INFINITY } else { d * da.sin() };
        self.fill_coverage(bx, &Paint::Solid(color), |x, y| {
            let (dx, dy) = (x - ccx, y - ccy);
            let d = (dx * dx + dy * dy).sqrt();
            let mut cov = (outer - d + 0.5).clamp(0.0, 1.0);
            if inner > 0.0 {
                cov = cov.min((d - inner + 0.5).clamp(0.0, 1.0));
            }
            if !full && cov > 0.0 {
                let rel = (dy.atan2(dx) - start).rem_euclid(TAU);
                let sd = if rel <= sweep {
                    ray(d, rel).min(ray(d, sweep - rel))
                } else {
                    let (past, before) = (rel - sweep, TAU - rel);
                    let out = |da: f32| if da >= FRAC_PI_2 { d } else { d * da.sin() };
                    -out(past).min(out(before))
                };
                cov = cov.min((sd - inset + 0.5).clamp(0.0, 1.0));
            }
            if let Some(((hx, hy), (tx, ty))) = caps {
                for (px, py) in [(hx, hy), (tx, ty)] {
                    let e = ((x - px).powi(2) + (y - py).powi(2)).sqrt();
                    cov = cov.max((half - e + 0.5).clamp(0.0, 1.0));
                }
            }
            cov
        });
    }

    pub fn fill_rect(&mut self, r: Rect, c: Color) {
        self.fill_rounded_rect(r, 0.0, c);
    }

    /// Antialiased rounded rectangle.
    pub fn fill_rounded_rect(&mut self, r: Rect, radius: f32, paint: impl Into<Paint>) {
        let paint = paint.into();
        if self.note_logical(r, |h| {
            (17u8, bits_rect(r), radius.to_bits()).hash(h);
            paint.hash_into(h);
        }) {
            return;
        }
        let s = self.scale;
        let (x0, y0, x1, y1) = (r.x * s, r.y * s, (r.x + r.w) * s, (r.y + r.h) * s);
        let rad = (radius * s).min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
        if self.list.is_some() {
            if x1 <= x0 || y1 <= y0 {
                return;
            }
            match self.gpu_paint(&paint) {
                Some((color, pref, tex)) => {
                    let inst = Inst {
                        rect: [x0 - 1.0, y0 - 1.0, x1 + 1.0, y1 + 1.0],
                        color,
                        p: [x0, y0, x1, y1],
                        q: [rad, 0.0, 0.0, 0.0],
                        k: [kind::RECT, 0, 0, pref],
                        ..Inst::default()
                    };
                    self.push(inst, tex);
                }
                None => {
                    // The frame's paint table is full.
                    let mut h = FxHasher::default();
                    (17u8, bits_rect(r), radius.to_bits()).hash(&mut h);
                    paint.hash_into(&mut h);
                    self.push_mask((x0, y0, x1, y1), h.finish(), |c| c.fill_rounded_rect(r, radius, paint));
                }
            }
            return;
        }
        let Some((px0, py0, px1, py1)) = self.px_box(x0, y0, x1, y1) else {
            return;
        };
        // Pixels fully inside the straight middle of a row, when the paint
        // is one opaque color, are plain stores.
        let opaque = match paint {
            Paint::Solid(c) if c.a == 255 && self.opacity >= 1.0 => Some(c.pack()),
            _ => None,
        };
        let solid = match paint {
            Paint::Solid(c) => Some(c),
            _ => None,
        };
        let (in_x0, in_x1) = ((x0 + rad).ceil() as usize, (x1 - rad).floor().max(0.0) as usize);
        let (full_x0, full_x1) =
            ((x0.ceil().max(0.0) as usize).max(in_x0).max(px0), in_x1.min(x1.floor().max(0.0) as usize).min(px1));
        for py in py0..py1 {
            let cy = py as f32 + 0.5;
            let cov_y = (cy - y0 + 0.5).min(y1 - cy + 0.5).clamp(0.0, 1.0);
            let qy = if cy < y0 + rad {
                y0 + rad - cy
            } else if cy > y1 - rad {
                cy - (y1 - rad)
            } else {
                0.0
            };
            let row = self.row(py);
            // The run of this row where coverage is exactly 1.
            let (run0, run1) =
                if cov_y >= 1.0 && qy <= 0.0 && full_x0 < full_x1 { (full_x0, full_x1) } else { (px1, px1) };
            if let (Some(p), true) = (opaque, run0 < run1) {
                self.buf[row + run0 - self.ox..row + run1 - self.ox].fill(p);
            }
            for px in px0..px1 {
                if opaque.is_some() && px >= run0 && px < run1 {
                    continue; // already stored above
                }
                let cx = px as f32 + 0.5;
                let mut cov = (cx - x0 + 0.5).min(x1 - cx + 0.5).clamp(0.0, 1.0).min(cov_y);
                if rad > 0.0 && qy > 0.0 {
                    let qx = if cx < x0 + rad {
                        x0 + rad - cx
                    } else if cx > x1 - rad {
                        cx - (x1 - rad)
                    } else {
                        0.0
                    };
                    if qx > 0.0 {
                        let d = (qx * qx + qy * qy).sqrt();
                        cov = cov.min((rad - d + 0.5).clamp(0.0, 1.0));
                    }
                }
                if cov > 0.0 {
                    let c = solid.unwrap_or_else(|| paint.at(Point::new(cx / s, cy / s), s));
                    self.blend_at(row + px - self.ox, c, cov);
                }
            }
        }
    }

    /// Antialiased rounded outline `width` thick, inside the edge of `r`.
    /// Leaves the middle untouched.
    pub fn stroke_rounded_rect(&mut self, r: Rect, radius: f32, width: f32, paint: impl Into<Paint>) {
        let paint = paint.into();
        if r.w <= 0.0 || r.h <= 0.0 || width <= 0.0 {
            return;
        }
        if self.note_logical(r, |h| {
            (18u8, bits_rect(r), radius.to_bits(), width.to_bits()).hash(h);
            paint.hash_into(h);
        }) {
            return;
        }
        let s = self.scale;
        let o = (r.x * s, r.y * s, (r.x + r.w) * s, (r.y + r.h) * s);
        let rad = (radius * s).min((o.2 - o.0) / 2.0).min((o.3 - o.1) / 2.0).max(0.0);
        let w = (width * s).min((o.2 - o.0) / 2.0).min((o.3 - o.1) / 2.0);
        let i = (o.0 + w, o.1 + w, o.2 - w, o.3 - w);
        let irad = (rad - w).max(0.0);
        if self.list.is_some() {
            match self.gpu_paint(&paint) {
                Some((color, pref, tex)) => {
                    let inst = Inst {
                        rect: [o.0 - 1.0, o.1 - 1.0, o.2 + 1.0, o.3 + 1.0],
                        color,
                        p: [o.0, o.1, o.2, o.3],
                        q: [rad, w, 0.0, 0.0],
                        k: [kind::STROKE, 0, 0, pref],
                        ..Inst::default()
                    };
                    self.push(inst, tex);
                }
                None => {
                    // The frame's paint table is full.
                    let mut h = FxHasher::default();
                    (18u8, bits_rect(r), radius.to_bits(), width.to_bits()).hash(&mut h);
                    paint.hash_into(&mut h);
                    self.push_mask(o, h.finish(), |c| c.stroke_rounded_rect(r, radius, width, paint));
                }
            }
            return;
        }
        let Some((px0, py0, px1, py1)) = self.px_box(o.0, o.1, o.2, o.3) else {
            return;
        };
        let solid = match paint {
            Paint::Solid(c) => Some(c),
            _ => None,
        };
        // Within this box no pixel is touched (comfortably inside the hole).
        let pad = irad + 1.0;
        let hole = (i.0 + pad, i.1 + pad, i.2 - pad, i.3 - pad);
        for py in py0..py1 {
            let cy = py as f32 + 0.5;
            let row = self.row(py);
            let skip = if cy > hole.1 && cy < hole.3 && hole.0 < hole.2 {
                (hole.0.ceil().max(0.0) as usize, hole.2.floor().max(0.0) as usize)
            } else {
                (px1, px1)
            };
            let mut px = px0;
            while px < px1 {
                if px >= skip.0 && px < skip.1 {
                    px = skip.1;
                    continue;
                }
                let cx = px as f32 + 0.5;
                let outer = (0.5 - sdf_rrect(cx, cy, o, rad)).clamp(0.0, 1.0);
                let inner =
                    if i.0 < i.2 && i.1 < i.3 { (0.5 + sdf_rrect(cx, cy, i, irad)).clamp(0.0, 1.0) } else { 1.0 };
                let cov = outer.min(inner);
                if cov > 0.0 {
                    let c = solid.unwrap_or_else(|| paint.at(Point::new(cx / s, cy / s), s));
                    self.blend_at(row + px - self.ox, c, cov);
                }
                px += 1;
            }
        }
    }

    /// The soft shadow of a rounded rectangle `r`, drawn before the box that
    /// casts it. Like CSS `box-shadow`, only outside `r`: a translucent box
    /// doesn't show its own shadow, and what the box covers costs nothing.
    pub fn draw_shadow(&mut self, r: Rect, radius: f32, shadow: Shadow) {
        let cast = shadow.cast(r);
        if r.w <= 0.0 || r.h <= 0.0 || cast.w <= 0.0 || cast.h <= 0.0 || shadow.color.a == 0 {
            return;
        }
        let reach = shadow.reach();
        let area = Rect { x: cast.x - reach, y: cast.y - reach, w: cast.w + 2.0 * reach, h: cast.h + 2.0 * reach };
        if self.note_logical(area, |h| {
            (22u8, bits_rect(r), radius.to_bits(), bits(shadow.offset)).hash(h);
            (shadow.blur.to_bits(), shadow.spread.to_bits(), pack(shadow.color)).hash(h);
        }) {
            return;
        }
        let s = self.scale;
        let px = |r: Rect| (r.x * s, r.y * s, (r.x + r.w) * s, (r.y + r.h) * s);
        let hole = px(r);
        let hole_rad = (radius * s).min((hole.2 - hole.0) / 2.0).min((hole.3 - hole.1) / 2.0).max(0.0);
        // Square corners stay square, as in CSS.
        let cast_rad = if radius > 0.0 { (radius + shadow.spread).max(0.0) * s } else { 0.0 };
        let shape = ShadowShape::new(px(cast), cast_rad, reach * s);
        let (sx0, sy0, sx1, sy1) = shape.rect;
        let h = shape.reach;
        let outer = (sx0 - h, sy0 - h, sx1 + h, sy1 + h);
        if self.list.is_some() {
            let inst = Inst {
                rect: [outer.0.floor(), outer.1.floor(), outer.2.ceil(), outer.3.ceil()],
                color: self.rgba(shadow.color),
                p: [sx0, sy0, sx1, sy1],
                q: [shape.rad, h, hole_rad, shape.peak],
                r: [hole.0, hole.1, hole.2, hole.3],
                k: [kind::SHADOW, 0, 0, 0],
            };
            self.push(inst, 0);
            return;
        }
        let Some((px0, py0, px1, py1)) = self.px_box(outer.0, outer.1, outer.2, outer.3) else {
            return;
        };
        // The strength depends only on the distance to a rounded rectangle:
        // beside its straight sides that is the same in every row, so those
        // rows share one table, and only the corners are worked out pixel
        // by pixel. In 256ths, as `blend_at` counts.
        let alpha = shadow.color.a as f32 / 255.0 * self.opacity * 256.0;
        let amount = |d: f32| (shape.at(d) * alpha + 0.5) as u32;
        // How far past the start of a corner, along one axis.
        let past = |c: f32, lo: f32, hi: f32| ((lo + shape.rad) - c).max(c - (hi - shape.rad)).max(0.0);
        let cols: Vec<f32> = (px0..px1).map(|px| past(px as f32 + 0.5, sx0, sx1)).collect();
        let sides: Vec<u32> = cols.iter().map(|qx| amount(qx - shape.rad)).collect();
        let mut corners = vec![0u32; cols.len()];
        let to_px = |v: f32| (v.max(0.0) as usize).clamp(px0, px1);
        for py in py0..py1 {
            let cy = py as f32 + 0.5;
            let qy = past(cy, sy0, sy1);
            let row = if qy > 0.0 {
                for (a, qx) in corners.iter_mut().zip(&cols) {
                    *a = amount((qx * qx + qy * qy).sqrt() - shape.rad);
                }
                &corners
            } else {
                &sides
            };
            // Pixels `skip.0..skip.1` are inside the box, and between them
            // and `rim` the shadow may be partly hidden by its edge.
            let (mut rim, mut skip) = ((px1, px1), (px1, px1));
            let depth = (cy - hole.1).min(hole.3 - cy);
            if depth > 0.5 {
                rim = (to_px(hole.0), to_px(hole.2.ceil()));
                skip = (rim.1, rim.1);
                if depth > 1.5 {
                    // From here on in, the box's edge is 1.5 pixels away.
                    let (rad, up) = ((hole_rad - 1.5).max(0.0), (hole_rad - depth).max(0.0));
                    let dx = if up > 0.0 { hole_rad - (rad * rad - up * up).max(0.0).sqrt() } else { 1.5 };
                    let (a, b) = (to_px((hole.0 + dx + 0.5).ceil()), to_px((hole.2 - dx - 0.5).floor()));
                    if a < b {
                        skip = (a, b);
                    }
                }
            }
            let at = self.row(py) - self.ox;
            for (from, to) in [(px0, rim.0), (rim.1, px1)] {
                if from < to {
                    blend_run(&mut self.buf[at + from..at + to], &row[from - px0..to - px0], shadow.color);
                }
            }
            for (from, to) in [(rim.0, skip.0), (skip.1, rim.1)] {
                for px in from..to {
                    let show = (sdf_rrect(px as f32 + 0.5, cy, hole, hole_rad) + 1.5).clamp(0.0, 1.0);
                    let a = (row[px - px0] as f32 * show + 0.5) as u32;
                    blend_run(&mut self.buf[at + px..at + px + 1], &[a], shadow.color);
                }
            }
        }
    }

    /// Like `stroke_rounded_rect`, with a width for each side: `[left, top,
    /// right, bottom]`, 0 for none. Between two sides the line narrows or
    /// widens around the corner, as in CSS.
    pub fn stroke_rounded_rect_sides(&mut self, r: Rect, radius: f32, widths: [f32; 4], paint: impl Into<Paint>) {
        let paint = paint.into();
        if r.w <= 0.0 || r.h <= 0.0 || widths.iter().all(|&w| w <= 0.0) {
            return;
        }
        let key = (23u8, bits_rect(r), radius.to_bits(), widths.map(f32::to_bits));
        if self.note_logical(r, |h| {
            key.hash(h);
            paint.hash_into(h);
        }) {
            return;
        }
        let s = self.scale;
        let o = (r.x * s, r.y * s, (r.x + r.w) * s, (r.y + r.h) * s);
        let rad = (radius * s).min((o.2 - o.0) / 2.0).min((o.3 - o.1) / 2.0).max(0.0);
        let w = widths.map(|w| w.max(0.0) * s);
        if self.list.is_some() {
            match self.gpu_paint(&paint) {
                Some((color, pref, tex)) => {
                    let inst = Inst {
                        rect: [o.0 - 1.0, o.1 - 1.0, o.2 + 1.0, o.3 + 1.0],
                        color,
                        p: [o.0, o.1, o.2, o.3],
                        q: [rad, 0.0, 0.0, 0.0],
                        r: w,
                        k: [kind::SIDES, 0, 0, pref],
                    };
                    self.push(inst, tex);
                }
                None => {
                    // The frame's paint table is full.
                    let mut h = FxHasher::default();
                    key.hash(&mut h);
                    paint.hash_into(&mut h);
                    self.push_mask(o, h.finish(), |c| c.stroke_rounded_rect_sides(r, radius, widths, paint));
                }
            }
            return;
        }
        let Some((px0, py0, px1, py1)) = self.px_box(o.0, o.1, o.2, o.3) else {
            return;
        };
        let coverage = |cx: f32, cy: f32| {
            let outer = (0.5 - sdf_rrect(cx, cy, o, rad)).clamp(0.0, 1.0);
            (outer - (0.5 + hole_depth((cx, cy), o, rad, w)).clamp(0.0, 1.0)).max(0.0)
        };
        // Within this box no pixel is touched (comfortably inside the hole).
        let pad = |w: f32| w.max(rad) + 1.0;
        let px = |v: f32| (v.max(0.0) as usize).clamp(px0, px1);
        let hole = (px((o.0 + pad(w[0])).ceil()), px((o.2 - pad(w[2])).floor()));
        let rows = (o.1 + pad(w[1]), o.3 - pad(w[3]));
        for py in py0..py1 {
            let cy = py as f32 + 0.5;
            let inside = cy > rows.0 && cy < rows.1 && hole.0 < hole.1;
            let spans = if inside { [(px0, hole.0), (hole.1, px1)] } else { [(px0, px1), (px1, px1)] };
            for (from, to) in spans {
                self.fill_coverage((from, py, to, py + 1), &paint, coverage);
            }
        }
    }

    /// A dashed `stroke_rounded_rect`. Every corner gets a dash around it,
    /// and the lengths are adjusted a little so that a whole number of
    /// dashes fits each side.
    pub fn stroke_dashed_rounded_rect(
        &mut self,
        r: Rect,
        radius: f32,
        width: f32,
        dash: Dash,
        paint: impl Into<Paint>,
    ) {
        self.stroke_dashed_sides(r, radius, width, dash, [true; 4], paint.into());
    }

    /// `stroke_dashed_rounded_rect` of only some sides: left, top, right,
    /// bottom.
    pub(crate) fn stroke_dashed_sides(
        &mut self,
        r: Rect,
        radius: f32,
        width: f32,
        dash: Dash,
        sides: [bool; 4],
        paint: Paint,
    ) {
        if r.w <= 0.0 || r.h <= 0.0 || width <= 0.0 {
            return;
        }
        let s = self.scale;
        let Some(px_dash) = dash.scaled(s) else {
            let widths = sides.map(|on| if on { width } else { 0.0 });
            return self.stroke_rounded_rect_sides(r, radius, widths, paint);
        };
        let key = (24u8, bits_rect(r), radius.to_bits(), width.to_bits(), sides);
        let hash = |h: &mut FxHasher| {
            key.hash(h);
            dash.hash_into(h);
            paint.hash_into(h);
        };
        if self.note_logical(r, hash) {
            return;
        }
        let o = (r.x * s, r.y * s, (r.x + r.w) * s, (r.y + r.h) * s);
        let room = ((o.2 - o.0) / 2.0).min((o.3 - o.1) / 2.0);
        let (rad, w) = ((radius * s).min(room).max(0.0), (width * s).min(room));
        let pieces = stroke::dashed_rect(o, rad, w, px_dash, sides, self.clip_px());
        if !self.draw_pieces(&pieces, w / 2.0, &paint) {
            let mut h = FxHasher::default();
            hash(&mut h);
            self.push_mask(o, h.finish(), |c| c.stroke_dashed_sides(r, radius, width, dash, sides, paint));
        }
    }

    /// A line through `points` (logical), `closed` back to the first one or
    /// not, with the ends, corners and dashes of `stroke`. Where a
    /// translucent line crosses itself it doesn't get darker.
    ///
    /// ```no_run
    /// # use limitless_ui::prelude::*;
    /// # fn draw(canvas: &mut Canvas, a: Point, b: Point, c: Point) {
    /// // A dashed line.
    /// canvas.stroke_polyline(&[a, b], false, Stroke::new(1.0).dashed(4.0, 3.0), Color::rgb(0x808080));
    /// // The outline of a triangle.
    /// canvas.stroke_polyline(&[a, b, c], true, Stroke::new(2.0).join(LineJoin::Round), Color::rgb(0x3366FF));
    /// # }
    /// ```
    pub fn stroke_polyline(&mut self, points: &[Point], closed: bool, stroke: Stroke, paint: impl Into<Paint>) {
        let paint = paint.into();
        if points.is_empty() || stroke.width <= 0.0 {
            return;
        }
        let hash = |h: &mut FxHasher| {
            (25u8, closed).hash(h);
            points.iter().for_each(|p| bits(*p).hash(h));
            stroke.hash_into(h);
            paint.hash_into(h);
        };
        let b = bounds(points);
        let pad = stroke.overhang();
        let area = Rect { x: b.x - pad, y: b.y - pad, w: b.w + 2.0 * pad, h: b.h + 2.0 * pad };
        if self.note_logical(area, hash) {
            return;
        }
        let s = self.scale;
        let pieces = stroke::polyline(points, closed, &stroke, s, self.clip_px());
        if !self.draw_pieces(&pieces, stroke.width / 2.0 * s, &paint) {
            let mut h = FxHasher::default();
            hash(&mut h);
            let b = (area.x * s, area.y * s, (area.x + area.w) * s, (area.y + area.h) * s);
            self.push_mask(b, h.finish(), |c| c.stroke_polyline(points, closed, stroke, paint));
        }
    }

    fn clip_px(&self) -> stroke::Clip {
        let c = self.clip;
        (c.0 as f32, c.1 as f32, c.2 as f32, c.3 as f32)
    }

    /// Draw a stroke's pieces (`half` its width, physical), tile by tile.
    /// Returns false, having drawn nothing, when the GPU frame's data table
    /// is full: draw it as a mask then.
    fn draw_pieces(&mut self, pieces: &[stroke::Piece], half: f32, paint: &Paint) -> bool {
        let sorted = stroke::tiles(pieces, half, self.clip);
        if self.list.is_some() {
            let Some((color, pref, _)) = self.gpu_paint(paint) else {
                return false;
            };
            let rows: Vec<[f32; 4]> = sorted.order.iter().flat_map(|&i| pieces[i as usize].rows).collect();
            let Some(at) = self.list.as_mut().and_then(|l| l.push_data(rows.into_iter())) else {
                return false;
            };
            for t in &sorted.tiles {
                let (x, y) = (t.x as f32, t.y as f32);
                let inst = Inst {
                    rect: [x, y, x + TILE as f32, y + TILE as f32],
                    color,
                    q: [half, 0.0, 0.0, 0.0],
                    k: [kind::PIECES, at + 2 * t.from as u32, (t.to - t.from) as u32, pref],
                    ..Inst::default()
                };
                self.push(inst, DATA_TEX);
            }
            return true;
        }
        let s = self.scale;
        let mut cov = [0f32; TILE * TILE];
        for t in &sorted.tiles {
            let c = self.clip;
            let clip = (t.x.max(c.0), t.y.max(c.1), (t.x + TILE).min(c.2), (t.y + TILE).min(c.3));
            cov.fill(0.0);
            for &i in &sorted.order[t.from..t.to] {
                pieces[i as usize].draw(half, &mut cov, (t.x, t.y), clip);
            }
            for py in clip.1..clip.3 {
                let row = self.row(py);
                for px in clip.0..clip.2 {
                    let cov = cov[(py - t.y) * TILE + px - t.x];
                    if cov > 0.0 {
                        let color = match paint {
                            Paint::Solid(c) => *c,
                            _ => paint.at(Point::new((px as f32 + 0.5) / s, (py as f32 + 0.5) / s), s),
                        };
                        self.blend_at(row + px - self.ox, color, cov);
                    }
                }
            }
        }
        true
    }

    /// Draw one line of text; `pos` is the top-left corner of the line box.
    pub fn draw_text(&mut self, s: &str, pos: Point, size: f32, c: Color) {
        self.draw_line(s, None, pos, size, c, &[]);
    }

    /// `draw_text`, reading from right to left if `rtl` (`None`: as its
    /// first letter does), with the bytes in `colors` (in order, not
    /// overlapping) in a color of their own.
    pub(crate) fn draw_line(
        &mut self,
        s: &str,
        rtl: Option<bool>,
        pos: Point,
        size: f32,
        c: Color,
        colors: &[(Range<usize>, Color)],
    ) {
        if s.is_empty() {
            return;
        }
        if self.is_recording() {
            let m = self.text.measure(s, size);
            // Glyphs may reach a little past the line box.
            let pad = size * 0.5;
            let area = Rect { x: pos.x - pad, y: pos.y - pad, w: m.w + 2.0 * pad, h: m.h + 2.0 * pad };
            self.note_logical(area, |h| {
                (19u8, s, bits(pos), size.to_bits(), pack(c)).hash(h);
                if rtl.is_some() || !colors.is_empty() {
                    rtl.hash(h);
                    colors.iter().for_each(|(range, c)| (range, pack(*c)).hash(h));
                }
            });
            return;
        }
        let text = self.text;
        let px = size * self.scale;
        let baseline = (pos.y * self.scale + text.ascent(px)).round() as i32;
        let mut pen = pos.x * self.scale;
        let (_, cy0, cx1, cy1) = self.clip;
        let (cy0, cx1, cy1) = (cy0 as i32, cx1 as i32, cy1 as i32);
        // The whole line is above or below the clip: nothing to draw.
        let line_top = (pos.y * self.scale) as i32 - px as i32;
        let line_bottom = (pos.y * self.scale + px * 2.0) as i32;
        if line_bottom < cy0 || line_top >= cy1 {
            return;
        }
        // Past this, all is right of the clip.
        let right = cx1 + px as i32;
        let color_at = |at: usize| {
            let i = colors.partition_point(|(range, _)| range.end <= at);
            colors.get(i).filter(|(range, _)| range.contains(&at)).map_or(c, |(_, c)| *c)
        };
        if rtl != Some(true) && clusters::is_plain(s) {
            for (at, ch) in s.char_indices() {
                if pen as i32 >= right {
                    return;
                }
                let c = if colors.is_empty() { c } else { color_at(at) };
                let (glyph, w) = text.look(ch, None);
                if !self.draw_glyph(glyph, px, (pen.round() as i32, baseline), c) {
                    return;
                }
                pen += w * px;
            }
            return;
        }
        for placed in &text.line(s, rtl).glyphs {
            let x = pen + placed.x * px;
            if x as i32 >= right {
                continue;
            }
            let at = (x.round() as i32, (baseline as f32 - placed.y * px).round() as i32);
            let c = color_at(placed.at);
            match placed.piece {
                Piece::Glyph(glyph) => {
                    if !self.draw_glyph(glyph, px, at, c) {
                        return;
                    }
                }
                #[cfg(feature = "emoji")]
                Piece::Emoji(emoji) => {
                    if let Some(picture) = text.picture(emoji, px) {
                        self.draw_picture(&picture, at, c.a);
                    }
                }
            }
        }
    }

    /// Draw a glyph with the pen at `pen` (physical). False if the GPU has no
    /// room for it: the renderer makes some and records everything again.
    fn draw_glyph(&mut self, glyph: GlyphRef, px: f32, pen: (i32, i32), c: Color) -> bool {
        let g = self.text.glyph_of(glyph, px);
        let m = &g.metrics;
        let gx = pen.0 + m.xmin;
        let gy = pen.1 - m.height as i32 - m.ymin;
        let color = self.rgba(c);
        let Some(list) = &mut self.list else {
            self.blend_glyph(&g, (gx, gy), c);
            return true;
        };
        let slot = match list.glyphs.get(&(glyph, px.to_bits())) {
            Some(slot) => *slot,
            None => {
                let slot = if m.width == 0 || m.height == 0 {
                    None
                } else {
                    match list.alloc_glyph(m.width as u32, m.height as u32) {
                        Some(slot) => Some(slot),
                        None => return false, // atlas full
                    }
                };
                if let Some(slot) = slot {
                    list.glyph_uploads.push((slot, g.coverage.clone()));
                }
                list.glyphs.insert((glyph, px.to_bits()), slot);
                slot
            }
        };
        let Some((ax, ay, w, h)) = slot else { return true };
        let (gx, gy) = (gx as f32, gy as f32);
        let inst = Inst {
            rect: [gx, gy, gx + w as f32, gy + h as f32],
            color,
            p: [ax as f32, ay as f32, gx, gy],
            k: [kind::GLYPH, 0, 0, 0],
            ..Inst::default()
        };
        self.push(inst, 0);
        true
    }

    /// Draw a character's bitmap with its top left corner at `x`, `y`
    /// (physical).
    fn blend_glyph(&mut self, g: &Glyph, (x, y): (i32, i32), c: Color) {
        let (cx0, cy0, cx1, cy1) = self.clip;
        let (width, height) = (g.metrics.width, g.metrics.height as i32);
        let (col0, col1) = ((cx0 as i32 - x).max(0), (cx1 as i32 - x).min(width as i32));
        let (row0, row1) = ((cy0 as i32 - y).max(0), (cy1 as i32 - y).min(height));
        for row in row0..row1 {
            let to = self.row((y + row) as usize);
            for col in col0..col1 {
                let cov = g.coverage[row as usize * width + col as usize];
                if cov > 0 {
                    self.blend_at(to + (x + col) as usize - self.ox, c, cov as f32 / 255.0);
                }
            }
        }
    }

    /// Draw an emoji pixel by pixel, with the pen at `pen` (physical).
    #[cfg(feature = "emoji")]
    fn draw_picture(&mut self, picture: &Picture, pen: (i32, i32), alpha: u8) {
        let at = |v: i32| v as f32 / self.scale;
        let (w, h) = (picture.bitmap.width() as i32, picture.bitmap.height() as i32);
        let dest = Rect { x: at(pen.0 + picture.x), y: at(pen.1 + picture.y), w: at(w), h: at(h) };
        let style = ImageStyle { opacity: f32::from(alpha) / 255.0, smooth: false, ..ImageStyle::default() };
        self.draw_image(&picture.bitmap, dest, style);
    }

    /// Draw `image` stretched over `dest` (logical coordinates), alpha-blended.
    /// Scaled images are filtered per `style.smooth`; see `ImageStyle`.
    pub fn draw_image(&mut self, image: &Bitmap, dest: Rect, style: ImageStyle) {
        let (iw, ih) = (image.width(), image.height());
        if iw == 0 || ih == 0 || dest.w <= 0.0 || dest.h <= 0.0 || style.opacity <= 0.0 {
            return;
        }
        let shown = match style.clip {
            Some(m) => {
                let x0 = dest.x.max(m.x);
                let y0 = dest.y.max(m.y);
                Rect {
                    x: x0,
                    y: y0,
                    w: ((dest.x + dest.w).min(m.x + m.w) - x0).max(0.0),
                    h: ((dest.y + dest.h).min(m.y + m.h) - y0).max(0.0),
                }
            }
            None => dest,
        };
        if self.note_logical(shown, |h| {
            (20u8, image.content_hash(), bits_rect(dest), style.opacity.to_bits(), style.smooth).hash(h);
            (style.clip.map(bits_rect), style.radius.to_bits()).hash(h);
        }) {
            return;
        }
        let s = self.scale;
        let d = (dest.x * s, dest.y * s, (dest.x + dest.w) * s, (dest.y + dest.h) * s);
        let m = style.clip.unwrap_or(dest);
        let m = (m.x * s, m.y * s, (m.x + m.w) * s, (m.y + m.h) * s);
        let rad = (style.radius * s).min((m.2 - m.0) / 2.0).min((m.3 - m.1) / 2.0).max(0.0);

        let Some((px0, py0, px1, py1)) = self.px_box(d.0.max(m.0), d.1.max(m.1), d.2.min(m.2), d.3.min(m.3)) else {
            return;
        };

        // Image pixels per physical pixel; above 1 (shrinking) take several
        // bilinear samples per pixel so detail averages instead of aliasing.
        let (sx, sy) = (iw as f32 / (d.2 - d.0), ih as f32 / (d.3 - d.1));
        let taps = |k: f32| if style.smooth { (k.ceil() as usize).clamp(1, 4) } else { 1 };
        let (nx, ny) = (taps(sx), taps(sy));
        if self.list.is_some() {
            let key = (image.content_hash() ^ 0x1111_2222_3333_4444) | 1;
            let Some(list) = &mut self.list else { return };
            if !list.has_texture(key) {
                // Premultiplied, as the shader expects.
                let rgba = image
                    .pixels()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .flat_map(|p| {
                        let a = p[3] as u32;
                        let pm = |c: u8| ((c as u32 * a + 127) / 255) as u8;
                        [pm(p[0]), pm(p[1]), pm(p[2]), p[3]]
                    })
                    .collect();
                list.add_texture(Upload { key, width: iw as u32, height: ih as u32, rgba });
            }
            let inst = Inst {
                rect: [px0 as f32, py0 as f32, px1 as f32, py1 as f32],
                color: [1.0, 1.0, 1.0, 1.0],
                p: [d.0, d.1, d.2, d.3],
                q: [m.0, m.1, m.2, m.3],
                r: [rad, iw as f32, ih as f32, style.opacity.min(1.0) * self.opacity],
                k: [kind::IMAGE, style.smooth as u32, nx as u32, ny as u32],
            };
            self.push(inst, key);
            return;
        }
        let opacity = style.opacity.min(1.0);

        // Work out once where each column and row samples (`nx` / `ny`
        // taps each), then average those samples per pixel.
        let data = image.pixels();
        let at = |v: f32, size: usize| -> (usize, usize, f32) {
            let max = size as isize - 1;
            if style.smooth {
                let f = v - 0.5;
                let i = f.floor();
                let (a, b) = ((i as isize).clamp(0, max), (i as isize + 1).clamp(0, max));
                (a as usize, b as usize, f - i)
            } else {
                let i = (v.floor() as isize).clamp(0, max) as usize;
                (i, i, 0.0)
            }
        };
        let cols: Vec<(usize, usize, f32)> = (px0..px1)
            .flat_map(|px| (0..nx).map(move |t| (px as f32 + (t as f32 + 0.5) / nx as f32 - d.0) * sx))
            .map(|u| at(u, iw))
            .collect();
        let fetch = |x: usize, y: usize| -> [f32; 4] {
            let i = (y * iw + x) * 4;
            let a = data[i + 3] as f32 / 255.0;
            [data[i] as f32 * a, data[i + 1] as f32 * a, data[i + 2] as f32 * a, a]
        };
        let n = (nx * ny) as f32;
        let mut rows = [(0usize, 0usize, 0.0f32); 4];
        for py in py0..py1 {
            let cy = py as f32 + 0.5;
            for (t, r) in rows.iter_mut().enumerate().take(ny) {
                *r = at((py as f32 + (t as f32 + 0.5) / ny as f32 - d.1) * sy, ih);
            }
            let row = self.row(py);
            for (k, px) in (px0..px1).enumerate() {
                let cx = px as f32 + 0.5;
                let cov = rect_coverage(cx, cy, d, 0.0).min(rect_coverage(cx, cy, m, rad));
                if cov <= 0.0 {
                    continue;
                }
                let mut acc = [0.0f32; 4];
                for &(y0, y1, ty) in &rows[..ny] {
                    for &(x0, x1, tx) in &cols[k * nx..(k + 1) * nx] {
                        let p = if style.smooth {
                            let (p00, p10, p01, p11) = (fetch(x0, y0), fetch(x1, y0), fetch(x0, y1), fetch(x1, y1));
                            std::array::from_fn::<f32, 4, _>(|i| {
                                let top = p00[i] + (p10[i] - p00[i]) * tx;
                                let bottom = p01[i] + (p11[i] - p01[i]) * tx;
                                top + (bottom - top) * ty
                            })
                        } else {
                            fetch(x0, y0)
                        };
                        acc.iter_mut().zip(p).for_each(|(a, p)| *a += p);
                    }
                }
                let a = acc[3] / n;
                if a <= 0.0 {
                    continue;
                }
                let un = |c: f32| (c / n / a + 0.5).clamp(0.0, 255.0) as u8;
                let color = Color { r: un(acc[0]), g: un(acc[1]), b: un(acc[2]), a: 255 };
                self.blend_at(row + px - self.ox, color, cov * a * opacity);
            }
        }
    }
}

/// Options for `Canvas::draw_image`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageStyle {
    /// Multiplies the image's own alpha (0..=1).
    pub opacity: f32,
    /// Bilinear filtering (and averaging when shrinking); false: nearest pixel.
    pub smooth: bool,
    /// Draw only inside this rectangle (logical); `None`: the destination rect.
    pub clip: Option<Rect>,
    /// Corner radius of that clip rectangle (antialiased).
    pub radius: f32,
}

impl Default for ImageStyle {
    fn default() -> Self {
        ImageStyle { opacity: 1.0, smooth: true, clip: None, radius: 0.0 }
    }
}

fn pack(c: Color) -> u32 {
    (c.r as u32) << 24 | (c.g as u32) << 16 | (c.b as u32) << 8 | c.a as u32
}

fn bits(p: Point) -> (u32, u32) {
    (p.x.to_bits(), p.y.to_bits())
}

fn bits_rect(r: Rect) -> (u32, u32, u32, u32) {
    (r.x.to_bits(), r.y.to_bits(), r.w.to_bits(), r.h.to_bits())
}

fn bounds(points: &[Point]) -> Rect {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
    for p in points {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
}

/// Blend `c` into `dst`, `amounts` 256ths of it per pixel; the same mix as
/// `Canvas::blend_at`, over a run.
#[inline]
fn blend_run(dst: &mut [u32], amounts: &[u32], c: Color) {
    let (r, g, b) = (c.r as u32, c.g as u32, c.b as u32);
    for (d, &a) in dst.iter_mut().zip(amounts) {
        let na = 256 - a;
        let mix = |s: u32, d: u32| (s * a + d * na + 128) >> 8;
        *d = (mix(r, (*d >> 16) & 0xFF) << 16) | (mix(g, (*d >> 8) & 0xFF) << 8) | mix(b, *d & 0xFF);
    }
}

/// Height of polyline `line` (sorted by x) at `x`; `i` remembers where the
/// last lookup ended, for scanning left to right.
fn walk_y(line: &[Point], i: &mut usize, x: f32) -> f32 {
    while *i < line.len() && line[*i].x < x {
        *i += 1;
    }
    if *i == 0 {
        return line[0].y;
    }
    if *i >= line.len() {
        return line[line.len() - 1].y;
    }
    let (a, b) = (line[*i - 1], line[*i]);
    let t = if b.x > a.x { (x - a.x) / (b.x - a.x) } else { 0.0 };
    a.y + (b.y - a.y) * t
}

/// Signed distance (physical) from `cx`, `cy` to the rounded rectangle
/// `r` = (x0, y0, x1, y1) with corner radius `rad`; negative inside.
#[inline]
fn sdf_rrect(cx: f32, cy: f32, r: (f32, f32, f32, f32), rad: f32) -> f32 {
    let (hx, hy) = ((r.2 - r.0) / 2.0, (r.3 - r.1) / 2.0);
    let qx = (cx - (r.0 + hx)).abs() - (hx - rad);
    let qy = (cy - (r.1 + hy)).abs() - (hy - rad);
    let out = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    out + qx.max(qy).min(0.0) - rad
}

/// How much of the physical pixel centered at `cx`, `cy` lies inside the
/// rounded rectangle `r` = (x0, y0, x1, y1), approximately (0..=1).
#[inline]
fn rect_coverage(cx: f32, cy: f32, r: (f32, f32, f32, f32), rad: f32) -> f32 {
    let (x0, y0, x1, y1) = r;
    let mut cov = (cx - x0 + 0.5).min(x1 - cx + 0.5).min(cy - y0 + 0.5).min(y1 - cy + 0.5).clamp(0.0, 1.0);
    if rad > 0.0 {
        let q = |c: f32, lo: f32, hi: f32| (lo + rad - c).max(c - (hi - rad)).max(0.0);
        let (qx, qy) = (q(cx, x0, x1), q(cy, y0, y1));
        if qx > 0.0 && qy > 0.0 {
            let dist = (qx * qx + qy * qy).sqrt();
            cov = cov.min((rad - dist + 0.5).clamp(0.0, 1.0));
        }
    }
    cov
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::stroke::{LineCap, LineJoin};

    fn font() -> Text {
        Text::from_bytes(include_bytes!("../../tests/fonts/DejaVuSans.ttf").to_vec()).unwrap()
    }

    #[test]
    fn rect_fast_path_matches_edges() {
        let text = font();
        let mut buf = vec![0u32; 20 * 20];
        let mut c = Canvas::new(&mut buf, 20, 20, 1.0, &text);
        c.fill_rect(Rect { x: 2.0, y: 2.0, w: 10.0, h: 5.0 }, Color::rgb(0xFF0000));
        assert_eq!(buf[3 * 20 + 5], 0xFF0000);
        assert_eq!(buf[3 * 20 + 1], 0);
        assert_eq!(buf[3 * 20 + 12], 0);
        assert_eq!(buf[7 * 20 + 5], 0);
    }

    #[test]
    fn rect_respects_clip() {
        let text = font();
        let mut buf = vec![0u32; 20 * 20];
        let mut c = Canvas::new_clipped(&mut buf, 20, 20, 1.0, &text, (0, 0, 5, 20));
        c.fill_rect(Rect { x: 0.0, y: 0.0, w: 20.0, h: 20.0 }, Color::rgb(0xFFFFFF));
        assert_eq!(buf[4], 0xFFFFFF);
        assert_eq!(buf[5], 0);
    }

    #[test]
    fn ring_leaves_center_and_outside() {
        let text = font();
        let mut buf = vec![0u32; 40 * 40];
        let mut c = Canvas::new(&mut buf, 40, 40, 1.0, &text);
        c.fill_arc(Arc::ring(Point::new(20.0, 20.0), 15.0, 4.0), Color::rgb(0x00FF00));
        assert_eq!(buf[20 * 40 + 20], 0, "center");
        assert_eq!(buf[20 * 40 + 35], 0x00FF00, "on the ring");
        assert_eq!(buf[0], 0, "corner");
    }

    #[test]
    fn half_arc_covers_one_side() {
        let text = font();
        let mut buf = vec![0u32; 40 * 40];
        let mut c = Canvas::new(&mut buf, 40, 40, 1.0, &text);
        // From pointing right, clockwise half a turn: the bottom half.
        c.fill_arc(Arc::stroke(Point::new(20.0, 20.0), 15.0, 4.0, 0.0, std::f32::consts::PI), Color::rgb(0x0000FF));
        assert_eq!(buf[35 * 40 + 20], 0x0000FF);
        assert_eq!(buf[5 * 40 + 20], 0);
    }

    #[test]
    fn stroke_rect_leaves_middle() {
        let text = font();
        let mut buf = vec![0u32; 30 * 30];
        let mut c = Canvas::new(&mut buf, 30, 30, 1.0, &text);
        c.stroke_rounded_rect(Rect { x: 0.0, y: 0.0, w: 30.0, h: 30.0 }, 6.0, 2.0, Color::rgb(0xFFFFFF));
        assert_eq!(buf[15 * 30], 0xFFFFFF);
        assert_eq!(buf[15 * 30 + 15], 0);
        assert_eq!(buf[0], 0, "rounded corner");
    }

    /// Display-list kinds `draw` produces, with whether each has a paint.
    fn recorded(list: &mut DisplayList, draw: impl Fn(&mut Canvas)) -> Vec<(u32, bool)> {
        let text = font();
        list.begin();
        draw(&mut Canvas::display_list(list, 100, 100, 1.5, &text));
        list.cmds.iter().map(|c| (c.inst.k[0], c.inst.k[3] != 0)).collect()
    }

    #[test]
    fn paints_and_polygons_go_native_until_the_table_is_full() {
        let r = Rect { x: 5.0, y: 5.0, w: 40.0, h: 30.0 };
        let stripes = Paint::Stripes { period: 6.0, offset: 0.0, color: Color::rgb(0xFF0000) };
        let tri = [Point::new(5.0, 5.0), Point::new(50.0, 10.0), Point::new(20.0, 50.0)];
        let draw = |c: &mut Canvas| {
            c.fill_rounded_rect(r, 4.0, stripes);
            c.stroke_rounded_rect(r, 4.0, 2.0, stripes);
            c.fill_area(&[Point::new(5.0, 5.0), Point::new(50.0, 9.0)], &[Point::new(5.0, 40.0)], stripes);
            c.fill_polygon(&tri, Color::rgb(0x00FF00));
            c.stroke_rounded_rect_sides(r, 4.0, [2.0, 0.0, 0.0, 0.0], stripes);
            c.stroke_polyline(&tri[..2], false, Stroke::new(2.0), stripes);
        };
        let mut list = DisplayList::default();
        let native = recorded(&mut list, draw);
        let paints = [(kind::RECT, true), (kind::STROKE, true), (kind::AREA, true), (kind::POLYGON, false)];
        assert_eq!(native[..4], paints);
        assert_eq!(native[4], (kind::SIDES, true));
        assert!(native.len() > 5 && native[5..].iter().all(|&n| n == (kind::PIECES, true)));
        // A polygon with too many corners is a mask.
        let many: Vec<Point> =
            (0..=POLYGON_MAX).map(|i| Point::new(5.0 + (i % 40) as f32, 5.0 + (i / 40) as f32)).collect();
        assert_eq!(recorded(&mut list, |c| c.fill_polygon(&many, Color::rgb(0xFF0000))), [(kind::MASK, false)]);
        // A full table: everything is a mask.
        let full = |c: &mut Canvas| {
            c.list.as_mut().unwrap().data.resize(crate::render::list::DATA_MAX, [0.0; 4]);
            draw(c);
        };
        assert!(recorded(&mut list, full).iter().all(|&(k, _)| k == kind::MASK));
    }

    /// `draw` on a white `w` x `h` picture, as how dark each pixel got.
    fn darkness(w: usize, h: usize, draw: impl Fn(&mut Canvas)) -> Vec<u32> {
        let text = font();
        let mut buf = vec![0xFF_FFFF; w * h];
        draw(&mut Canvas::new(&mut buf, w, h, 1.0, &text));
        buf.iter().map(|p| 255 - (p & 0xFF)).collect()
    }

    fn at(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    const BLACK: Color = Color::rgb(0x000000);

    #[test]
    fn shadow_is_soft_outside_and_absent_under_the_box() {
        let d = darkness(100, 100, |c| {
            c.draw_shadow(at(30.0, 30.0, 40.0, 40.0), 6.0, Shadow::new(0.0, 10.0, BLACK));
        });
        // Fades outward from half strength at the edge to nothing.
        let row: Vec<u32> = (0..30).map(|x| d[50 * 100 + x]).collect();
        assert!(row.windows(2).all(|w| w[0] <= w[1]), "{row:?}");
        assert!((110..130).contains(&row[29]), "{row:?}");
        assert_eq!(row[15], 0, "ends");
        assert!(row[18] > 0, "but not too soon");
        // The box covers these, so they are left alone.
        assert_eq!(d[50 * 100 + 50], 0);
        assert_eq!(d[33 * 100 + 35], 0);
        // Rounder than the box at the corner, and the same at all four.
        assert!(d[29 * 100 + 29] < row[29] / 2);
        for (x, y) in [(70, 29), (29, 70), (70, 70)] {
            assert_eq!(d[y * 100 + x], d[29 * 100 + 29]);
        }
    }

    #[test]
    fn shadow_is_close_to_a_real_blur() {
        // The strength of the shadow against a blur by a Gaussian with the
        // standard deviation CSS would use, summed up numerically.
        // The last one is a box thinner than its blur.
        for (w, h, blur, most) in [
            (80.0f32, 60.0f32, 20.0f32, 0.05),
            (60.0, 60.0, 8.0, 0.05),
            (100.0, 30.0, 20.0, 0.07),
            (40.0, 24.0, 24.0, 0.10),
        ] {
            let sigma = blur / 2.0;
            let shape = ShadowShape::new((0.0, 0.0, w, h), 0.0, Shadow::new(0.0, blur, BLACK).reach());
            let share = |x: f32, size: f32| {
                let steps = 400;
                (0..steps)
                    .map(|i| (i as f32 + 0.5) / steps as f32 * size - x)
                    .map(|d| (-d * d / (2.0 * sigma * sigma)).exp())
                    .sum::<f32>()
                    * (size / steps as f32)
                    / (sigma * TAU.sqrt())
            };
            let mut worst = 0.0f32;
            for y in -20..(h as i32 / 2) {
                for x in -20..(w as i32 / 2) {
                    let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
                    // Under the box nobody sees it.
                    if x > 0.0 && y > 0.0 {
                        continue;
                    }
                    let real = share(x, w) * share(y, h);
                    worst = worst.max((shape.at(sdf_rrect(x, y, shape.rect, shape.rad)) - real).abs());
                }
            }
            eprintln!("{w} x {h}, blur {blur}: off by at most {worst}");
            assert!(worst < most, "{w} x {h}, blur {blur}: off by {worst}");
        }
    }

    #[test]
    fn sharp_shadow_is_the_moved_and_grown_box() {
        let d = darkness(60, 60, |c| {
            c.draw_shadow(at(10.0, 10.0, 20.0, 20.0), 0.0, Shadow::new(0.0, 0.0, BLACK).offset(10.0, 5.0).spread(2.0));
        });
        // Its box is 18..42 x 13..37, less the box above it.
        for (x, y, dark) in [(41, 20, 255), (42, 20, 0), (35, 36, 255), (35, 37, 0), (20, 20, 0), (20, 34, 255)] {
            assert_eq!(d[y * 60 + x], dark, "at {x}, {y}");
        }
    }

    #[test]
    fn new_shapes_are_recorded_where_they_draw_and_redrawn_alike() {
        // Each shape in turn: every pixel it changes lies in a tile that
        // recording it marked, and drawing tile by tile gives the same.
        let zigzag =
            [Point::new(40.0, 40.0), Point::new(120.0, 45.0), Point::new(45.0, 60.0), Point::new(100.0, 130.0)];
        let r = at(40.3, 40.6, 90.0, 50.0);
        type Draw<'a> = &'a dyn Fn(&mut Canvas);
        let shapes: [Draw; 7] = [
            &|c| c.draw_shadow(r, 9.0, Shadow::new(5.0, 30.0, BLACK).spread(4.0)),
            &|c| c.draw_shadow(r, 0.0, Shadow::new(0.0, 0.0, BLACK).offset(-9.0, 20.0)),
            &|c| c.stroke_rounded_rect_sides(r, 12.0, [9.0, 0.0, 2.0, 1.0], BLACK),
            &|c| c.stroke_polyline(&zigzag, false, Stroke::new(10.0), BLACK),
            &|c| c.stroke_polyline(&zigzag, true, Stroke::new(7.0).dashed(9.0, 5.0), Color::rgba(0x000000, 100)),
            &|c| c.stroke_polyline(&zigzag[..2], false, Stroke::new(12.0).cap(LineCap::Square), BLACK),
            &|c| c.stroke_dashed_rounded_rect(r, 12.0, 3.0, Dash::new(7.0, 5.0), BLACK),
        ];
        let text = font();
        const N: usize = 256;
        for (i, draw) in shapes.iter().enumerate() {
            for scale in [1.0, 1.5] {
                let mut frame = crate::render::frame::Frame::new();
                let white = |c: &mut Canvas| c.clear(Color::rgb(0xFFFFFF));
                frame.render(N, N, scale, &text, white);
                let dirty = frame.render(N, N, scale, &text, |c| {
                    white(c);
                    draw(c);
                });
                let mut full = vec![0xFF_FFFF; N * N];
                draw(&mut Canvas::new(&mut full, N, N, scale, &text));
                assert!(full.iter().any(|&p| p != 0xFF_FFFF), "shape {i} draws something");
                assert!(frame.pixels() == full, "shape {i} at {scale}, dirty {dirty:?}");
            }
        }
    }

    #[test]
    fn sides_have_their_own_widths() {
        let d = darkness(60, 60, |c| {
            c.stroke_rounded_rect_sides(at(10.0, 10.0, 40.0, 40.0), 0.0, [4.0, 0.0, 1.0, 2.0], BLACK);
        });
        let dark = |x: usize, y: usize| d[y * 60 + x];
        assert_eq!([dark(9, 30), dark(10, 30), dark(13, 30), dark(14, 30)], [0, 255, 255, 0], "left");
        assert_eq!([dark(48, 30), dark(49, 30), dark(50, 30)], [0, 255, 0], "right");
        assert_eq!([dark(30, 10), dark(30, 11)], [0, 0], "top");
        assert_eq!([dark(30, 47), dark(30, 48), dark(30, 49)], [0, 255, 255], "bottom");
        // At a fraction of a pixel, a side without a line still has none.
        // Where two sides meet, the corner is filled.
        assert_eq!([dark(10, 49), dark(13, 48), dark(49, 49)], [255; 3], "corners");
        let d = darkness(60, 60, |c| {
            c.stroke_rounded_rect_sides(at(10.3, 10.4, 40.0, 40.0), 8.0, [0.0, 0.0, 0.0, 2.0], BLACK);
        });
        assert!(d[..60 * 38].iter().all(|&v| v == 0));
        // All alike is the plain outline.
        let (r, line) = (at(10.0, 10.0, 40.0, 40.0), Color::rgba(0x000000, 200));
        let plain = darkness(60, 60, |c| c.stroke_rounded_rect(r, 9.0, 3.0, line));
        let sides = darkness(60, 60, |c| c.stroke_rounded_rect_sides(r, 9.0, [3.0; 4], line));
        assert!(plain.iter().zip(&sides).all(|(a, b)| a.abs_diff(*b) <= 2));
    }

    #[test]
    fn corners_and_ends_of_a_polyline() {
        let line = [Point::new(20.0, 40.0), Point::new(40.0, 40.0), Point::new(40.0, 20.0)];
        let draw = |stroke: Stroke| darkness(60, 60, |c| c.stroke_polyline(&line, false, stroke, BLACK));
        let dark = |d: &[u32], x: usize, y: usize| d[y * 60 + x];
        let sharp = draw(Stroke::new(10.0));
        let round = draw(Stroke::new(10.0).join(LineJoin::Round).cap(LineCap::Round));
        let bevel = draw(Stroke::new(10.0).join(LineJoin::Bevel).cap(LineCap::Square));
        // The outer tip of the corner is at 45, 45.
        assert_eq!([dark(&sharp, 44, 44), dark(&sharp, 45, 44), dark(&sharp, 44, 45)], [255, 0, 0]);
        assert_eq!([dark(&round, 44, 44), dark(&bevel, 44, 44)], [0, 0]);
        assert!(dark(&round, 42, 42) > 200 && dark(&bevel, 43, 43) == 0, "cut deeper than rounded");
        // Butt ends stop at the point; the others go on for half the width.
        assert_eq!([dark(&sharp, 20, 40), dark(&sharp, 19, 40)], [255, 0]);
        assert_eq!([dark(&round, 15, 40), dark(&round, 15, 36)], [dark(&round, 15, 39), 0]);
        assert_eq!([dark(&bevel, 15, 40), dark(&bevel, 15, 36), dark(&bevel, 14, 40)], [255, 255, 0]);
    }

    #[test]
    fn translucent_polylines_do_not_overlap_themselves() {
        let cross = [Point::new(5.0, 30.0), Point::new(55.0, 30.0), Point::new(30.0, 5.0), Point::new(30.0, 55.0)];
        for join in [LineJoin::Miter, LineJoin::Round, LineJoin::Bevel] {
            let stroke = Stroke::new(8.0).join(join);
            let d = darkness(60, 60, |c| c.stroke_polyline(&cross, false, stroke, Color::rgba(0x000000, 128)));
            assert_eq!(d.iter().max(), Some(&128), "{join:?}");
            assert_eq!(d[30 * 60 + 30], 128, "{join:?}: the crossing");
        }
    }

    #[test]
    fn dashes_and_gaps() {
        let line = [Point::new(5.0, 10.5), Point::new(55.0, 10.5)];
        let dashed = |dash: Dash| {
            let d = darkness(60, 20, |c| c.stroke_polyline(&line, false, Stroke::new(1.0).dash(dash), BLACK));
            (0..60).map(|x| if d[10 * 60 + x] > 127 { '#' } else { '.' }).collect::<String>()
        };
        assert_eq!(dashed(Dash::new(4.0, 6.0)), format!("{}{}", ".....", "####......".repeat(5)) + ".....");
        assert_eq!(
            dashed(Dash::new(4.0, 6.0).offset(3.0)),
            "........####......####......####......####......####........"
        );
        assert_eq!(dashed(Dash::new(4.0, 6.0).offset(-2.0)), dashed(Dash::new(4.0, 6.0).offset(8.0)));
        // Nothing to see but a line: drawn as one.
        assert_eq!(dashed(Dash::new(3.0, 0.0)), format!(".....{}.....", "#".repeat(50)));
        // Around a box, every corner looks the same.
        let d = darkness(60, 60, |c| {
            c.stroke_dashed_rounded_rect(at(5.0, 5.0, 50.0, 50.0), 0.0, 2.0, Dash::new(6.0, 4.0), BLACK)
        });
        for i in 0..60 {
            for j in 0..60 {
                let v = d[i * 60 + j];
                assert!(v.abs_diff(d[(59 - i) * 60 + j]) <= 2 && v.abs_diff(d[j * 60 + i]) <= 2, "at {j}, {i}");
            }
        }
        assert_eq!([d[5 * 60 + 5], d[5 * 60 + 7]], [255, 255]);
        assert!((5..55).any(|x| d[5 * 60 + x] == 0), "has gaps");
    }

    #[test]
    fn gradient_ends() {
        let text = font();
        let mut buf = vec![0u32; 100];
        let mut c = Canvas::new(&mut buf, 100, 1, 1.0, &text);
        let p = Paint::linear(Point::new(0.0, 0.0), Point::new(100.0, 0.0), Color::rgb(0x000000), Color::rgb(0xFFFFFF));
        c.fill_rounded_rect(Rect { x: 0.0, y: 0.0, w: 100.0, h: 1.0 }, 0.0, p);
        assert!(buf[0] & 0xFF < 4);
        assert!(buf[99] & 0xFF > 250);
    }
}
