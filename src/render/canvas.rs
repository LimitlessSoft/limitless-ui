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
    /// Physical pixels outside this box are not touched: (x0, y0, x1, y1), end exclusive.
    clip: (usize, usize, usize, usize),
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
            clip: (0, 0, width, height),
        }
    }

    /// The font, for measuring text before drawing it.
    pub fn text(&self) -> &'a Text {
        self.text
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

    pub fn clear(&mut self, c: Color) {
        self.buf.fill(c.pack());
    }

    /// Alpha-blend `c` into one physical pixel with extra `coverage` (0..=1).
    fn blend(&mut self, x: usize, y: usize, c: Color, coverage: f32) {
        let (x0, y0, x1, y1) = self.clip;
        if x < x0 || x >= x1 || y < y0 || y >= y1 {
            return;
        }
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

    /// Fill whatever part of `area` the `inside` test accepts (logical
    /// coordinates), antialiased. Good for icons: circles, rings, crescents.
    pub fn fill_shape(&mut self, area: Rect, color: Color, inside: impl Fn(Point) -> bool) {
        let s = self.scale;
        let x0 = (area.x * s).floor().max(0.0) as usize;
        let y0 = (area.y * s).floor().max(0.0) as usize;
        let x1 = (((area.x + area.w) * s).ceil().max(0.0) as usize).min(self.width);
        let y1 = (((area.y + area.h) * s).ceil().max(0.0) as usize).min(self.height);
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
                    self.blend(px, py, color, hits as f32 / (N * N) as f32);
                }
            }
        }
    }

    /// Antialiased straight line from `a` to `b`, `width` thick, with round
    /// ends (logical coordinates).
    pub fn stroke_line(&mut self, a: Point, b: Point, width: f32, color: Color) {
        let r = width / 2.0;
        let area = Rect::new(
            Point::new(a.x.min(b.x) - r, a.y.min(b.y) - r),
            crate::base::geometry::Size::new((a.x - b.x).abs() + width, (a.y - b.y).abs() + width),
        );
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let len2 = dx * dx + dy * dy;
        self.fill_shape(area, color, |p| {
            // Distance from p to the nearest point of the segment.
            let t = if len2 > 0.0 {
                (((p.x - a.x) * dx + (p.y - a.y) * dy) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let (qx, qy) = (a.x + t * dx - p.x, a.y + t * dy - p.y);
            qx * qx + qy * qy <= r * r
        });
    }

    /// Antialiased filled triangle (corners in logical coordinates, any order).
    pub fn fill_triangle(&mut self, a: Point, b: Point, c: Point, color: Color) {
        let s = self.scale;
        let [a, b, c] = [a, b, c].map(|p| (p.x * s, p.y * s));
        // Positive on one side of edge p->q, negative on the other.
        let edge = |p: (f32, f32), q: (f32, f32), x: f32, y: f32| {
            (q.0 - p.0) * (y - p.1) - (q.1 - p.1) * (x - p.0)
        };
        let inside = |x: f32, y: f32| {
            let (e0, e1, e2) = (edge(a, b, x, y), edge(b, c, x, y), edge(c, a, x, y));
            (e0 >= 0.0 && e1 >= 0.0 && e2 >= 0.0) || (e0 <= 0.0 && e1 <= 0.0 && e2 <= 0.0)
        };

        let x0 = a.0.min(b.0).min(c.0).floor().max(0.0) as usize;
        let y0 = a.1.min(b.1).min(c.1).floor().max(0.0) as usize;
        let x1 = (a.0.max(b.0).max(c.0).ceil() as usize).min(self.width);
        let y1 = (a.1.max(b.1).max(c.1).ceil() as usize).min(self.height);

        // 4x4 samples per pixel for smooth edges.
        const N: usize = 4;
        for py in y0..y1 {
            for px in x0..x1 {
                let mut hits = 0;
                for sy in 0..N {
                    for sx in 0..N {
                        let x = px as f32 + (sx as f32 + 0.5) / N as f32;
                        let y = py as f32 + (sy as f32 + 0.5) / N as f32;
                        if inside(x, y) {
                            hits += 1;
                        }
                    }
                }
                if hits > 0 {
                    self.blend(px, py, color, hits as f32 / (N * N) as f32);
                }
            }
        }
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
