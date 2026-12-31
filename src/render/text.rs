use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::rc::Rc;

use ab_glyph::{Font, FontVec, GlyphId, PxScale, ScaleFont};

use crate::base::geometry::Size;
use crate::render::clusters::{self, clusters};
#[cfg(feature = "emoji")]
use crate::render::emoji::{Emoji, EmojiFonts, Picture};
#[cfg(feature = "shaping")]
use crate::render::fallback::{self, Fallback};
use crate::render::line::{Line, Spot, Stops};
#[cfg(feature = "shaping")]
use crate::render::shape;
#[cfg(feature = "shaping")]
use unicode_script::Script;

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

/// A glyph of one of the fonts in use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct GlyphRef {
    /// 0 is the main one, the others are those of `fallback` from 1 on.
    pub(crate) font: u8,
    pub(crate) id: u16,
}

/// One thing to draw in a line of text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Piece {
    Glyph(GlyphRef),
    #[cfg(feature = "emoji")]
    Emoji(Emoji),
}

/// Pieces side by side, and how far each moves the next one on.
type Pieces = Rc<[(Piece, f32)]>;

/// Glyphs kept in the cache before it is emptied and refilled on demand.
const CACHE_LIMIT: usize = 2048;
/// Laid out lines kept, in bytes, before they are dropped and made again.
const LINES_LIMIT: usize = 16 << 20;
/// The characters below this one (Latin, Greek, Cyrillic) are looked up in a
/// table.
const COMMON: usize = 0x540;

/// The script Chinese characters are written for, if known; without
/// `shaping` there are no fonts to choose from.
#[cfg(feature = "shaping")]
pub(crate) type Han = Option<Script>;
#[cfg(not(feature = "shaping"))]
pub(crate) type Han = Option<()>;

/// A character's glyph and how far it moves the pen, in font sizes.
type Look = (GlyphRef, f32);

/// Whether `s` reads from right to left, going by its first letter.
pub(crate) fn is_rtl(s: &str) -> bool {
    #[cfg(feature = "shaping")]
    return shape::is_rtl(s);
    #[cfg(not(feature = "shaping"))]
    {
        let _ = s;
        false
    }
}

/// The loaded font, those for emoji and other scripts, and a cache of
/// rasterized glyphs.
///
/// Outlines are read from the font file on demand rather than parsed up
/// front, so a font costs little more than its file size in memory.
pub struct Text {
    pub(super) font: FontVec,
    /// By font, glyph and size, in one number: quicker to look up.
    cache: RefCell<HashMap<u64, Rc<Glyph>>>,
    #[cfg(feature = "emoji")]
    emoji: EmojiFonts,
    #[cfg(feature = "shaping")]
    pub(super) fallback: Fallback,
    /// The looks of the characters below `COMMON`, once they are used.
    common: Box<[Cell<Option<Look>>]>,
    /// And of others.
    looks: RefCell<HashMap<(char, Han), Look>>,
    /// What symbols and emoji are drawn as; see `pieces_of`.
    pieces: RefCell<HashMap<Box<str>, Pieces>>,
    /// Lines that aren't plain, by a hash: the text itself may be a password
    /// that must not stay in memory.
    lines: RefCell<HashMap<u64, Rc<Line>>>,
    /// How many bytes `lines` takes.
    lines_held: Cell<usize>,
    hasher: RandomState,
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
    /// Only this font: no emoji and no scripts but those in it.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, String> {
        let font = FontVec::try_from_vec(bytes).map_err(|e| e.to_string())?;
        Ok(Self {
            font,
            cache: RefCell::default(),
            #[cfg(feature = "emoji")]
            emoji: EmojiFonts::default(),
            #[cfg(feature = "shaping")]
            fallback: Fallback::default(),
            common: vec![Cell::new(None); COMMON].into(),
            looks: RefCell::default(),
            pieces: RefCell::default(),
            lines: RefCell::default(),
            lines_held: Cell::new(0),
            hasher: RandomState::new(),
        })
    }

    /// The test font, with a few emoji, Devanagari and Thai where there is
    /// support for them.
    #[cfg(test)]
    pub(crate) fn for_tests() -> Self {
        let text = Self::from_bytes(include_bytes!("../../tests/fonts/DejaVuSans.ttf").to_vec()).unwrap();
        #[cfg(feature = "emoji")]
        let text = text.with_emoji(EmojiFonts::from_bytes(vec![
            include_bytes!("../../tests/fonts/NotoColorEmoji-shapes.ttf").to_vec(),
            include_bytes!("../../tests/fonts/NotoColorEmoji-pictures.ttf").to_vec(),
        ]));
        #[cfg(feature = "shaping")]
        let text = Self {
            fallback: Fallback::from_bytes(vec![
                include_bytes!("../../tests/fonts/NotoSansDevanagari-subset.ttf").to_vec(),
                include_bytes!("../../tests/fonts/NotoSansThai-subset.ttf").to_vec(),
            ]),
            ..text
        };
        text
    }

    #[cfg(feature = "emoji")]
    pub(crate) fn with_emoji(self, emoji: EmojiFonts) -> Self {
        Self { emoji, ..self }
    }

    /// Load `$LIMITLESS_UI_FONT`, or the first system font found (on iOS,
    /// before that one, the app's own `limitless-ui-font.ttf`). Emoji come
    /// from `$LIMITLESS_UI_EMOJI_FONT` or the system's emoji fonts, and
    /// scripts the font lacks from the system's fonts for them (those
    /// `$LIMITLESS_UI_FALLBACK_FONTS` lists come first).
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
            #[cfg(feature = "shaping")]
            let text = Self { fallback: Fallback::system(), ..text };
            return Ok(text);
        }
        Err("no usable font found; set LIMITLESS_UI_FONT=/path/to/font.ttf".into())
    }

    /// The font scaled so that one em is `px` pixels.
    fn scaled(&self, px: f32) -> ab_glyph::PxScaleFont<&FontVec> {
        scaled(&self.font, px)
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
        let w = if clusters::is_plain(s) { self.measure_plain(s, px) } else { self.line(s, None).width * px };
        Size::new(w, self.line_height(px))
    }

    /// Width of text that `clusters::is_plain`, or of a single character.
    pub(crate) fn measure_plain(&self, s: &str, px: f32) -> f32 {
        s.chars().map(|c| self.look(c, None).1 * px).sum()
    }

    /// The character `c` as this font (or if it lacks it, another) has it.
    #[inline]
    pub(crate) fn look(&self, c: char, han: Han) -> Look {
        match self.common.get(c as usize).map(Cell::get) {
            Some(Some(look)) => look,
            _ => self.find_look(c, han),
        }
    }

    fn find_look(&self, c: char, han: Han) -> Look {
        if let Some(known) = self.looks.borrow().get(&(c, han)) {
            return *known;
        }
        let look = self.main_look(c);
        #[cfg(feature = "shaping")]
        let look = if look.0.id == 0 { self.other_look(c, han).unwrap_or(look) } else { look };
        if let Some(common) = self.common.get(c as usize) {
            common.set(Some(look));
            return look;
        }
        let mut looks = self.looks.borrow_mut();
        if looks.len() >= CACHE_LIMIT {
            looks.clear();
        }
        looks.insert((c, han), look);
        look
    }

    fn main_look(&self, c: char) -> Look {
        let id = self.font.glyph_id(c);
        let em = self.font.units_per_em().unwrap_or(1000.0);
        (GlyphRef { font: 0, id: id.0 }, self.font.h_advance_unscaled(id) / em)
    }

    /// `c` in one of the other fonts.
    #[cfg(feature = "shaping")]
    fn other_look(&self, c: char, han: Han) -> Option<Look> {
        if c.is_control() {
            return None;
        }
        let script = fallback::script_of(c, han);
        let i = self.fallback.find(&[c], script).or_else(|| self.fallback.find(&[c], Script::Han))?;
        let font = self.fallback.font(i);
        let face = font.face()?;
        let id = face.glyph_index(c)?;
        let advance = f32::from(face.glyph_hor_advance(id)?) / f32::from(face.units_per_em());
        Some((GlyphRef { font: i as u8 + 1, id: id.0 }, advance))
    }

    /// `s` laid out, reading from right to left if `rtl`, or as its first
    /// letter does. Text that is plain (see `clusters`) and goes from left
    /// to right doesn't need this: it is its characters side by side.
    pub(crate) fn line(&self, s: &str, rtl: Option<bool>) -> Rc<Line> {
        let key = self.hasher.hash_one((s, rtl));
        if let Some(known) = self.lines.borrow().get(&key) {
            return known.clone();
        }
        let line = Rc::new(self.lay_out(s, rtl));
        let mut lines = self.lines.borrow_mut();
        if self.lines_held.get() + line.size() > LINES_LIMIT {
            lines.clear();
            self.lines_held.set(0);
        }
        self.lines_held.set(self.lines_held.get() + line.size());
        lines.insert(key, line.clone());
        line
    }

    fn lay_out(&self, s: &str, rtl: Option<bool>) -> Line {
        #[cfg(feature = "shaping")]
        let han = {
            let rtl = rtl.unwrap_or_else(|| is_rtl(s));
            if rtl || clusters::needs_shaping(s) {
                return shape::line(self, s, rtl);
            }
            shape::han_in(s)
        };
        #[cfg(not(feature = "shaping"))]
        let (_, han) = (rtl, None);
        let mut line = Line::default();
        for (at, cluster) in clusters(s) {
            self.push(&mut line, at, cluster, han, false);
        }
        line
    }

    /// Add `cluster`, a character or an emoji, at the right end of `line`.
    pub(super) fn push(&self, line: &mut Line, at: usize, cluster: &str, han: Han, rtl: bool) {
        let mut chars = cluster.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) if !clusters::is_emoji_like(c) && !clusters::is_invisible(c) => {
                let (glyph, w) = self.look(c, han);
                line.push(at, [(Piece::Glyph(glyph), w)], rtl);
            }
            _ => line.push(at, self.pieces_of(cluster).iter().copied(), rtl),
        }
    }

    /// Where the caret can be in `s`; see `line` for `rtl`.
    pub(crate) fn stops(&self, s: &str, rtl: Option<bool>, px: f32) -> Stops {
        if clusters::is_plain(s) && rtl != Some(true) {
            let mut x = 0.0;
            let mut list = Vec::with_capacity(s.len() + 1);
            for (i, c) in s.char_indices() {
                list.push((i, x));
                x += self.look(c, None).1 * px;
            }
            list.push((s.len(), x));
            return Stops::plain(list);
        }
        let line = self.line(s, rtl);
        let spots = line.spots.iter().map(|spot| Spot { x: spot.x * px, w: spot.w * px, ..*spot });
        Stops::new(spots.collect(), s.len(), line.width * px, rtl.unwrap_or_else(|| is_rtl(s)))
    }

    /// What to draw for `cluster`, which may be an emoji, with the widths.
    fn pieces_of(&self, cluster: &str) -> Pieces {
        if let Some(known) = self.pieces.borrow().get(cluster) {
            return known.clone();
        }
        let char = |c| {
            let (glyph, w) = self.look(c, None);
            (Piece::Glyph(glyph), w)
        };
        let pieces: Rc<[(Piece, f32)]> = match self.emoji_for(cluster) {
            Some(emoji) => [emoji].into(),
            // Not in the fonts as a whole: its parts, side by side.
            None => cluster
                .chars()
                .filter(|c| !clusters::is_invisible(*c))
                .map(|c| self.emoji_for(c.encode_utf8(&mut [0; 4])).unwrap_or_else(|| char(c)))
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
    fn emoji_for(&self, cluster: &str) -> Option<(Piece, f32)> {
        let first = cluster.chars().next()?;
        // Older symbols (like the arrows) are text unless asked otherwise.
        let symbol = first < '\u{1f000}' && cluster.len() == first.len_utf8();
        if (symbol || cluster.contains(clusters::PLAIN)) && self.has(first) {
            return None;
        }
        #[cfg(feature = "emoji")]
        return self.emoji.find(cluster).map(|emoji| (Piece::Emoji(emoji), emoji.advance));
        #[cfg(not(feature = "emoji"))]
        None
    }

    /// Whether the main font has `c`.
    pub(super) fn has(&self, c: char) -> bool {
        self.font.glyph_id(c).0 != 0
    }

    /// The picture of `emoji` where the font size is `px` pixels.
    #[cfg(feature = "emoji")]
    pub(crate) fn picture(&self, emoji: Emoji, px: f32) -> Option<Rc<Picture>> {
        self.emoji.picture(emoji, px)
    }

    pub fn glyph(&self, ch: char, px: f32) -> Rc<Glyph> {
        self.glyph_of(self.look(ch, None).0, px)
    }

    pub(crate) fn glyph_of(&self, glyph: GlyphRef, px: f32) -> Rc<Glyph> {
        let key = u64::from(px.to_bits()) << 32 | u64::from(glyph.font) << 16 | u64::from(glyph.id);
        if let Some(g) = self.cache.borrow().get(&key) {
            return g.clone();
        }
        let g = Rc::new(self.rasterize_from(glyph, px));
        let mut cache = self.cache.borrow_mut();
        if cache.len() >= CACHE_LIMIT {
            cache.clear();
        }
        cache.insert(key, g.clone());
        g
    }

    fn rasterize_from(&self, glyph: GlyphRef, px: f32) -> Glyph {
        #[cfg(feature = "shaping")]
        if let Some(i) = glyph.font.checked_sub(1) {
            let font = self.fallback.font(usize::from(i));
            if let Some(font) = font.outlines() {
                return rasterize(font, glyph.id, px);
            }
        }
        rasterize(&self.font, glyph.id, px)
    }
}

/// `font` scaled so that one em is `px` pixels.
fn scaled<F: Font>(font: F, px: f32) -> ab_glyph::PxScaleFont<F> {
    let em = font.units_per_em().unwrap_or(1000.0);
    let scale = PxScale::from(px * font.height_unscaled() / em);
    font.into_scaled(scale)
}

fn rasterize(font: impl Font, id: u16, px: f32) -> Glyph {
    let f = scaled(font, px);
    let id = GlyphId(id);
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
