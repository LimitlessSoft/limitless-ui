use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};

use crate::base::geometry::Size;

/// Where a rasterized glyph sits relative to the pen position on the baseline.
pub struct Metrics {
    /// Left edge of the bitmap, from the pen position.
    pub xmin: i32,
    /// Bottom edge of the bitmap, up from the baseline.
    pub ymin: i32,
    pub width: usize,
    pub height: usize,
    pub advance_width: f32,
}

pub struct Glyph {
    pub metrics: Metrics,
    /// One byte of coverage (0..=255) per pixel, row-major, `metrics.width` wide.
    pub coverage: Vec<u8>,
}

/// Glyphs kept in the cache before it is emptied and refilled on demand.
const CACHE_LIMIT: usize = 2048;

/// A loaded font plus a cache of rasterized glyphs.
///
/// Outlines are read from the font file on demand rather than parsed up
/// front, so a font costs little more than its file size in memory.
pub struct Text {
    font: FontVec,
    cache: RefCell<HashMap<(char, u32), Rc<Glyph>>>,
}

/// Tried in order when `LIMITLESS_UI_FONT` is not set.
const FONT_CANDIDATES: &[&str] = &[
    // Linux
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    // Linux (Fedora)
    "/usr/share/fonts/google-noto-vf/NotoSans[wght].ttf",
    "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
    "/usr/share/fonts/liberation-sans-fonts/LiberationSans-Regular.ttf",
    // Windows
    "C:\\Windows\\Fonts\\segoeui.ttf",
    "C:\\Windows\\Fonts\\arial.ttf",
    // macOS
    "/System/Library/Fonts/Supplemental/Arial.ttf",
    "/Library/Fonts/Arial.ttf",
    // Android
    "/system/fonts/Roboto-Regular.ttf",
    "/system/fonts/NotoSans-Regular.ttf",
    "/system/fonts/DroidSans.ttf",
];

impl Text {
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, String> {
        let font = FontVec::try_from_vec(bytes).map_err(|e| e.to_string())?;
        Ok(Self {
            font,
            cache: RefCell::new(HashMap::new()),
        })
    }

    /// Load `$LIMITLESS_UI_FONT`, or the first system font found.
    pub fn load_default() -> Result<Self, String> {
        let env = std::env::var("LIMITLESS_UI_FONT").ok();
        let paths = env
            .iter()
            .map(String::as_str)
            .chain(FONT_CANDIDATES.iter().copied());
        for path in paths {
            if let Ok(bytes) = std::fs::read(path) {
                return Self::from_bytes(bytes);
            }
        }
        Err("no usable font found; set LIMITLESS_UI_FONT=/path/to/font.ttf".into())
    }

    /// The font scaled so that one em is `px` pixels.
    fn scaled(&self, px: f32) -> ab_glyph::PxScaleFont<&FontVec> {
        let em = self.font.units_per_em().unwrap_or(1000.0);
        let scale = PxScale::from(px * self.font.height_unscaled() / em);
        self.font.as_scaled(scale)
    }

    pub fn ascent(&self, px: f32) -> f32 {
        self.scaled(px).ascent()
    }

    pub fn line_height(&self, px: f32) -> f32 {
        let f = self.scaled(px);
        f.ascent() - f.descent()
    }

    /// Size of a single line of text at `px`.
    pub fn measure(&self, s: &str, px: f32) -> Size {
        let f = self.scaled(px);
        let w = s.chars().map(|c| f.h_advance(f.glyph_id(c))).sum();
        Size::new(w, self.line_height(px))
    }

    pub fn glyph(&self, ch: char, px: f32) -> Rc<Glyph> {
        let key = (ch, px.to_bits());
        if let Some(g) = self.cache.borrow().get(&key) {
            return g.clone();
        }
        let g = Rc::new(self.rasterize(ch, px));
        let mut cache = self.cache.borrow_mut();
        if cache.len() >= CACHE_LIMIT {
            cache.clear();
        }
        cache.insert(key, g.clone());
        g
    }

    fn rasterize(&self, ch: char, px: f32) -> Glyph {
        let f = self.scaled(px);
        let id = f.glyph_id(ch);
        let advance_width = f.h_advance(id);
        let Some(outline) = f.outline_glyph(id.with_scale(f.scale())) else {
            // Whitespace and the like: nothing to draw, just advance.
            let metrics = Metrics { xmin: 0, ymin: 0, width: 0, height: 0, advance_width };
            return Glyph { metrics, coverage: Vec::new() };
        };
        let bounds = outline.px_bounds();
        let width = bounds.width() as usize;
        let height = bounds.height() as usize;
        let mut coverage = vec![0u8; width * height];
        outline.draw(|x, y, c| {
            if let Some(p) = coverage.get_mut(y as usize * width + x as usize) {
                *p = (c.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        });
        let metrics = Metrics {
            xmin: bounds.min.x as i32,
            ymin: -(bounds.max.y as i32),
            width,
            height,
            advance_width,
        };
        Glyph { metrics, coverage }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CI sets the variable. A wrong path there would go unnoticed: many
    /// tests skip themselves when there is no font.
    #[test]
    fn the_font_asked_for_loads() {
        if let Some(path) = std::env::var_os("LIMITLESS_UI_FONT") {
            let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("LIMITLESS_UI_FONT={path:?}: {e}"));
            assert!(Text::from_bytes(bytes).is_ok(), "LIMITLESS_UI_FONT={path:?} is not a font");
        }
    }
}
