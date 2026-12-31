use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};

use crate::base::geometry::Size;
use crate::render::clusters::{self, clusters};
#[cfg(feature = "emoji")]
use crate::render::emoji::{Emoji, EmojiFonts, Picture};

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

/// One thing to draw in a line of text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Piece {
    /// A character of the font.
    Char(char),
    #[cfg(feature = "emoji")]
    Emoji(Emoji),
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
    #[cfg(feature = "emoji")]
    emoji: EmojiFonts,
    /// What symbols and emoji are drawn as; see `pieces_of`.
    pieces: RefCell<HashMap<Box<str>, Rc<[Piece]>>>,
}

/// Tried in order when `LIMITLESS_UI_FONT` is not set.
#[cfg(not(target_os = "ios"))]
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
    /// Only this font: no emoji but those in it.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, String> {
        let font = FontVec::try_from_vec(bytes).map_err(|e| e.to_string())?;
        Ok(Self {
            font,
            cache: RefCell::default(),
            #[cfg(feature = "emoji")]
            emoji: EmojiFonts::default(),
            pieces: RefCell::default(),
        })
    }

    /// The test font, with a few emoji where there is support for them.
    #[cfg(test)]
    pub(crate) fn for_tests() -> Self {
        let text = Self::from_bytes(include_bytes!("../../tests/fonts/DejaVuSans.ttf").to_vec()).unwrap();
        #[cfg(feature = "emoji")]
        let text = text.with_emoji(EmojiFonts::from_bytes(vec![
            include_bytes!("../../tests/fonts/NotoColorEmoji-shapes.ttf").to_vec(),
            include_bytes!("../../tests/fonts/NotoColorEmoji-pictures.ttf").to_vec(),
        ]));
        text
    }

    #[cfg(feature = "emoji")]
    pub(crate) fn with_emoji(self, emoji: EmojiFonts) -> Self {
        Self { emoji, ..self }
    }

    /// Load `$LIMITLESS_UI_FONT`, or the first system font found (on iOS,
    /// before that one, the app's own `limitless-ui-font.ttf`). Emoji come
    /// from `$LIMITLESS_UI_EMOJI_FONT` or the system's emoji fonts.
    pub fn load_default() -> Result<Self, String> {
        let env = std::env::var("LIMITLESS_UI_FONT").ok();
        #[cfg(not(target_os = "ios"))]
        let candidates = env.iter().map(String::as_str).chain(FONT_CANDIDATES.iter().copied());
        #[cfg(not(target_os = "ios"))]
        let mut files = candidates.filter_map(|path| std::fs::read(path).ok());
        #[cfg(target_os = "ios")]
        let mut files = {
            let bundled = std::env::current_exe().ok().map(|exe| exe.with_file_name("limitless-ui-font.ttf"));
            let own = env.map(Into::into).into_iter().chain(bundled).filter_map(|path| std::fs::read(path).ok());
            // Some system fonts keep their outlines in a way only Apple knows.
            let usable = |font: &Vec<u8>| {
                Self::from_bytes(font.clone()).is_ok_and(|text| !text.glyph('A', 20.0).coverage.is_empty())
            };
            own.chain(crate::platform::ios::fonts::text_fonts().filter(usable))
        };
        if let Some(bytes) = files.next() {
            let text = Self::from_bytes(bytes)?;
            #[cfg(feature = "emoji")]
            let text = text.with_emoji(EmojiFonts::system());
            return Ok(text);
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
        let mut w = 0.0;
        self.pieces(s, |piece| {
            w += match piece {
                Piece::Char(c) => f.h_advance(f.glyph_id(c)),
                #[cfg(feature = "emoji")]
                Piece::Emoji(emoji) => emoji.advance * px,
            };
            true
        });
        Size::new(w, self.line_height(px))
    }

    /// Call `f` with what to draw for `s`, in order, until it returns false.
    pub(crate) fn pieces(&self, s: &str, mut f: impl FnMut(Piece) -> bool) {
        if clusters::is_plain(s) {
            s.chars().all(|c| f(Piece::Char(c)));
            return;
        }
        clusters(s).all(|(_, cluster)| {
            let mut chars = cluster.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) if !clusters::is_emoji_like(c) && !clusters::is_invisible(c) => f(Piece::Char(c)),
                _ => self.pieces_of(cluster).iter().all(|piece| f(*piece)),
            }
        });
    }

    /// What to draw for `cluster`, which may be an emoji.
    fn pieces_of(&self, cluster: &str) -> Rc<[Piece]> {
        if let Some(known) = self.pieces.borrow().get(cluster) {
            return known.clone();
        }
        let pieces: Rc<[Piece]> = match self.emoji_for(cluster) {
            Some(emoji) => [emoji].into(),
            // Not in the fonts as a whole: its parts, side by side.
            None => cluster
                .chars()
                .filter(|c| !clusters::is_invisible(*c))
                .map(|c| self.emoji_for(c.encode_utf8(&mut [0; 4])).unwrap_or(Piece::Char(c)))
                .collect(),
        };
        let mut known = self.pieces.borrow_mut();
        if known.len() >= CACHE_LIMIT {
            known.clear();
        }
        known.insert(cluster.into(), pieces.clone());
        pieces
    }

    /// The emoji to draw for `cluster` as a whole, rather than characters of
    /// the font.
    fn emoji_for(&self, cluster: &str) -> Option<Piece> {
        let first = cluster.chars().next()?;
        // Older symbols (like the arrows) are text unless asked otherwise.
        let symbol = first < '\u{1f000}' && cluster.len() == first.len_utf8();
        if (symbol || cluster.contains(clusters::PLAIN)) && self.has(first) {
            return None;
        }
        #[cfg(feature = "emoji")]
        return self.emoji.find(cluster).map(Piece::Emoji);
        #[cfg(not(feature = "emoji"))]
        None
    }

    fn has(&self, c: char) -> bool {
        self.font.glyph_id(c).0 != 0
    }

    /// The picture of `emoji` where the font size is `px` pixels.
    #[cfg(feature = "emoji")]
    pub(crate) fn picture(&self, emoji: Emoji, px: f32) -> Option<Rc<Picture>> {
        self.emoji.picture(emoji, px)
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
        let metrics = Metrics { xmin: bounds.min.x as i32, ymin: -(bounds.max.y as i32), width, height, advance_width };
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
