//! Our own rasterizer. Takes logical coordinates, writes physical pixels.

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect};
use crate::render::text::Text;

pub struct Canvas<'a> {
    buf: &'a mut [u32],
    width: usize,
    height: usize,
    scale: f32,
    text: &'a Text,
}

impl<'a> Canvas<'a> {
    pub fn new(
        buf: &'a mut [u32],
        width: usize,
        height: usize,
        scale: f32,
        text: &'a Text,
    ) -> Self {
        assert_eq!(buf.len(), width * height);
        Self {
            buf,
            width,
            height,
            scale,
            text,
        }
    }

    pub fn clear(&mut self, c: Color) {
        self.buf.fill(c.pack());
    }

    /// Alpha-blend `c` into one physical pixel with extra `coverage` (0..=1).
    fn blend(&mut self, x: usize, y: usize, c: Color, coverage: f32) {
        let a = (c.a as f32 / 255.0) * coverage;
        if a <= 0.0 {
            return;
        }
        let i = y * self.width + x;
        if a >= 1.0 {
            self.buf[i] = c.pack();
            return;
        }
        let dst = self.buf[i];
        let mix = |s: u8, d: u32| (s as f32 * a + d as f32 * (1.0 - a) + 0.5) as u32;
        self.buf[i] = (mix(c.r, (dst >> 16) & 0xFF) << 16)
            | (mix(c.g, (dst >> 8) & 0xFF) << 8)
            | mix(c.b, dst & 0xFF);
    }

    pub fn fill_rect(&mut self, r: Rect, c: Color) {
        self.fill_rounded_rect(r, 0.0, c);
    }

    /// Antialiased rounded rectangle.
    pub fn fill_rounded_rect(&mut self, r: Rect, radius: f32, c: Color) {
        let s = self.scale;
        let (x0, y0, x1, y1) = (r.x * s, r.y * s, (r.x + r.w) * s, (r.y + r.h) * s);
        let rad = (radius * s)
            .min((x1 - x0) / 2.0)
            .min((y1 - y0) / 2.0)
            .max(0.0);

        let px0 = x0.floor().max(0.0) as usize;
        let py0 = y0.floor().max(0.0) as usize;
        let px1 = x1.ceil().clamp(0.0, self.width as f32) as usize;
        let py1 = y1.ceil().clamp(0.0, self.height as f32) as usize;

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
            for px in px0..px1 {
                let cx = px as f32 + 0.5;
                let mut cov = (cx - x0 + 0.5)
                    .min(x1 - cx + 0.5)
                    .clamp(0.0, 1.0)
                    .min(cov_y);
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
                self.blend(px, py, c, cov);
            }
        }
    }

    /// Draw one line of text; `pos` is the top-left corner of the line box.
    pub fn draw_text(&mut self, s: &str, pos: Point, size: f32, c: Color) {
        let text = self.text;
        let px = size * self.scale;
        let baseline = (pos.y * self.scale + text.ascent(px)).round() as i32;
        let mut pen = pos.x * self.scale;

        for ch in s.chars() {
            let g = text.glyph(ch, px);
            let m = &g.metrics;
            let gx = pen.round() as i32 + m.xmin;
            let gy = baseline - m.height as i32 - m.ymin;
            for row in 0..m.height {
                let y = gy + row as i32;
                if y < 0 || y >= self.height as i32 {
                    continue;
                }
                for col in 0..m.width {
                    let x = gx + col as i32;
                    if x < 0 || x >= self.width as i32 {
                        continue;
                    }
                    let cov = g.coverage[row * m.width + col];
                    if cov > 0 {
                        self.blend(x as usize, y as usize, c, cov as f32 / 255.0);
                    }
                }
            }
            pen += m.advance_width;
        }
    }
}
