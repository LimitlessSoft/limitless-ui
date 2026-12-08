use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use fontdue::{Font, FontSettings, Metrics};

use crate::base::geometry::Size;

pub struct Glyph {
    pub metrics: Metrics,
    /// One byte of coverage (0..=255) per pixel, row-major, `metrics.width` wide.
    pub coverage: Vec<u8>,
}

/// A loaded font plus a cache of rasterized glyphs.
pub struct Text {
    font: Font,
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
    // Windows
    "C:\\Windows\\Fonts\\segoeui.ttf",
    "C:\\Windows\\Fonts\\arial.ttf",
    // macOS
    "/System/Library/Fonts/Supplemental/Arial.ttf",
    "/Library/Fonts/Arial.ttf",
];

impl Text {
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, String> {
        let font = Font::from_bytes(bytes, FontSettings::default()).map_err(|e| e.to_string())?;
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

    pub fn ascent(&self, px: f32) -> f32 {
        self.font
            .horizontal_line_metrics(px)
            .map_or(px * 0.8, |m| m.ascent)
    }

    pub fn line_height(&self, px: f32) -> f32 {
        self.font
            .horizontal_line_metrics(px)
            .map_or(px * 1.2, |m| m.ascent - m.descent)
    }

    /// Size of a single line of text at `px`.
    pub fn measure(&self, s: &str, px: f32) -> Size {
        let w = s
            .chars()
            .map(|c| self.font.metrics(c, px).advance_width)
            .sum();
        Size::new(w, self.line_height(px))
    }

    pub fn glyph(&self, ch: char, px: f32) -> Rc<Glyph> {
        let key = (ch, px.to_bits());
        if let Some(g) = self.cache.borrow().get(&key) {
            return g.clone();
        }
        let (metrics, coverage) = self.font.rasterize(ch, px);
        let g = Rc::new(Glyph { metrics, coverage });
        self.cache.borrow_mut().insert(key, g.clone());
        g
    }
}
