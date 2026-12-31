//! Emoji: finds them in the system's emoji fonts and turns them into
//! pictures at the size they are drawn at.
//!
//! These fonts hold either pictures (PNG, in a `CBDT` or `sbix` table) or
//! colored shapes (a `COLR` table, painted in `colr`). An emoji made of
//! several characters (a flag, a family) is one glyph that the font's
//! ligatures (in Apple's font, its `morx` table) lead to.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use ttf_parser::gsub::SubstitutionSubtable;
use ttf_parser::{Face, GlyphId, RasterGlyphImage, RasterImageFormat};

use crate::render::bitmap::Bitmap;
use crate::render::clusters::is_invisible;

mod colr;
mod morx;

/// Asked in this order; those that exist are read when the first emoji shows
/// up. `LIMITLESS_UI_EMOJI_FONT` replaces them.
const FONTS: &[&str] = &[
    // Linux
    "/usr/share/fonts/noto/NotoColorEmoji.ttf",
    "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
    "/usr/share/fonts/google-noto-color-emoji-fonts/NotoColorEmoji.ttf",
    "/usr/share/fonts/google-noto-emoji/NotoColorEmoji.ttf",
    // Windows
    "C:\\Windows\\Fonts\\seguiemj.ttf",
    // macOS
    "/System/Library/Fonts/Apple Color Emoji.ttc",
    // Android
    "/system/fonts/SamsungColorEmoji.ttf",
    "/system/fonts/NotoColorEmoji.ttf",
    "/system/fonts/NotoColorEmojiFlags.ttf",
];

/// Pictures kept, in bytes, before they are dropped and made again on demand.
const PICTURES_LIMIT: usize = 16 << 20;

/// The number of the font CoreText draws for us, in place of one in `fonts`.
#[cfg(target_os = "ios")]
const CORE_TEXT: usize = usize::MAX;

/// A glyph of one of the emoji fonts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Emoji {
    font: usize,
    glyph: GlyphId,
    /// How far it moves the pen, in font sizes.
    pub(crate) advance: f32,
}

/// An emoji at one size.
pub(crate) struct Picture {
    pub(crate) bitmap: Bitmap,
    /// Its top left corner, from the pen position on the baseline (down is
    /// positive).
    pub(crate) x: i32,
    pub(crate) y: i32,
}

struct Font {
    path: String,
    /// Read when needed; `None` if there is no such font.
    data: OnceCell<Option<Data>>,
}

type Data = Box<dyn AsRef<[u8]>>;

/// The contents of the font file at `path`.
fn read(path: &str) -> Option<Data> {
    // Apple's is almost 200 MB: only load what is used of it.
    #[cfg(target_os = "macos")]
    if path.starts_with("/System/") {
        let file = std::fs::File::open(path).ok()?;
        // SAFETY: nothing can change the file, macOS keeps /System read-only.
        return Some(Box::new(unsafe { memmap2::Mmap::map(&file) }.ok()?));
    }
    Some(Box::new(std::fs::read(path).ok()?))
}

impl Font {
    fn face(&self) -> Option<Face<'_>> {
        let data = self.data.get_or_init(|| {
            let data = read(&self.path)?;
            Face::parse((*data).as_ref(), 0).is_ok().then_some(data)
        });
        // Parsing only finds the tables, so there is no need to keep it.
        Face::parse((**data.as_ref()?).as_ref(), 0).ok()
    }
}

/// By font, glyph and size (its bits). `None`: it can't be drawn.
type Pictures = HashMap<(usize, u16, u32), Option<Rc<Picture>>>;

/// The emoji fonts, and the pictures made from them.
#[derive(Default)]
pub(crate) struct EmojiFonts {
    fonts: Vec<Font>,
    pictures: RefCell<Pictures>,
    /// How many bytes they take.
    held: Cell<usize>,
    /// Those `fonts` don't have come from CoreText.
    #[cfg(target_os = "ios")]
    core_text: bool,
}

impl EmojiFonts {
    /// `$LIMITLESS_UI_EMOJI_FONT`, or else the system's.
    pub(crate) fn system() -> Self {
        let paths = match std::env::var("LIMITLESS_UI_EMOJI_FONT") {
            Ok(path) => vec![path],
            Err(_) if cfg!(target_os = "ios") => Vec::new(),
            Err(_) => FONTS.iter().map(|p| p.to_string()).collect(),
        };
        let fonts = paths.into_iter().map(|path| Font { path, data: OnceCell::new() }).collect();
        EmojiFonts {
            fonts,
            #[cfg(target_os = "ios")]
            core_text: true,
            ..Self::default()
        }
    }

    #[cfg(test)]
    pub(crate) fn from_bytes(fonts: Vec<Vec<u8>>) -> Self {
        let font = |data| Font { path: String::new(), data: OnceCell::from(Some(Box::new(data) as Data)) };
        EmojiFonts { fonts: fonts.into_iter().map(font).collect(), ..Self::default() }
    }

    /// The glyph for `cluster` (see `clusters`), if a font has it.
    pub(crate) fn find(&self, cluster: &str) -> Option<Emoji> {
        let found = self.fonts.iter().enumerate().find_map(|(font, f)| {
            let face = f.face()?;
            let glyph = one_glyph(&face, cluster)?;
            let advance = f32::from(face.glyph_hor_advance(glyph)?) / f32::from(face.units_per_em());
            Some(Emoji { font, glyph, advance })
        });
        #[cfg(target_os = "ios")]
        if found.is_none() && self.core_text {
            let (glyph, advance) = crate::platform::ios::fonts::emoji::find(cluster)?;
            return Some(Emoji { font: CORE_TEXT, glyph: GlyphId(glyph), advance });
        }
        found
    }

    /// `emoji` where the font size is `px` pixels.
    pub(crate) fn picture(&self, emoji: Emoji, px: f32) -> Option<Rc<Picture>> {
        let key = (emoji.font, emoji.glyph.0, px.to_bits());
        if let Some(known) = self.pictures.borrow().get(&key) {
            return known.clone();
        }
        let picture = match self.fonts.get(emoji.font) {
            Some(font) => font.face().and_then(|face| draw(&face, emoji.glyph, px)),
            #[cfg(target_os = "ios")]
            None => crate::platform::ios::fonts::emoji::draw(emoji.glyph.0, px),
            #[cfg(not(target_os = "ios"))]
            None => None,
        };
        let picture = picture.map(Rc::new);
        let mut pictures = self.pictures.borrow_mut();
        let size = picture.as_ref().map_or(0, |p| p.bitmap.pixels().len());
        if self.held.get() + size > PICTURES_LIMIT {
            pictures.clear();
            self.held.set(0);
        }
        self.held.set(self.held.get() + size);
        pictures.insert(key, picture.clone());
        picture
    }
}

/// The glyph `face` has for `cluster` as a whole.
fn one_glyph(face: &Face, cluster: &str) -> Option<GlyphId> {
    // Ligatures are listed without the characters asking for one form or the
    // other.
    let form = |c: &char| !matches!(c, '\u{fe0e}' | '\u{fe0f}');
    let mut glyphs: Vec<GlyphId> = cluster.chars().filter(form).map(|c| face.glyph_index(c)).collect::<Option<_>>()?;
    if glyphs.len() > 1 {
        join(face, &mut glyphs);
    }
    match glyphs[..] {
        [glyph] if !cluster.chars().all(is_invisible) => Some(glyph),
        _ => None,
    }
}

/// Apply `face`'s ligatures to `glyphs`. Its other substitutions only matter
/// for emoji it has no glyph for.
fn join(face: &Face, glyphs: &mut Vec<GlyphId>) {
    if let Some(table) = &face.tables().morx {
        return morx::apply(table, glyphs);
    }
    let Some(table) = face.tables().gsub else { return };
    for lookup in table.lookups {
        let mut at = 0;
        while at < glyphs.len() {
            let ligature = lookup.subtables.into_iter::<SubstitutionSubtable>().find_map(|table| {
                let SubstitutionSubtable::Ligature(table) = table else { return None };
                let set = table.ligature_sets.get(table.coverage.get(glyphs[at])?)?;
                let rest = &glyphs[at + 1..];
                set.into_iter().find(|l| {
                    let n = usize::from(l.components.len());
                    n <= rest.len() && l.components.into_iter().eq(rest[..n].iter().copied())
                })
            });
            if let Some(l) = ligature {
                glyphs.splice(at..=at + usize::from(l.components.len()), [l.glyph]);
            }
            at += 1;
        }
    }
}

/// Turn RGBA colors multiplied by their opacity back into plain ones.
#[cfg(any(test, target_os = "ios"))]
pub(crate) fn unmultiply(pixels: &mut [u8]) {
    for p in pixels.as_chunks_mut::<4>().0 {
        let a = u32::from(p[3]).max(1);
        (0..3).for_each(|i| p[i] = ((u32::from(p[i]) * 255 + a / 2) / a).min(255) as u8);
    }
}

fn draw(face: &Face, glyph: GlyphId, px: f32) -> Option<Picture> {
    if face.is_color_glyph(glyph) {
        return colr::draw(face, glyph, px);
    }
    let mut image = face.glyph_raster_image(glyph, px.ceil() as u16)?;
    if face.tables().sbix.is_some() {
        // Apple's pictures say they stand on the baseline, but macOS draws
        // them this much lower, in line with the text.
        image.y -= image.pixels_per_em as i16 / 8;
    }
    if image.format != RasterImageFormat::PNG {
        return None;
    }
    let bitmap = Bitmap::decode(image.data).ok()?;
    Some(resize(&image, &bitmap, px))
}

/// `bitmap`, the picture `image` holds, where the font size is `px`.
fn resize(image: &RasterGlyphImage, bitmap: &Bitmap, px: f32) -> Picture {
    let scale = px / f32::from(image.pixels_per_em.max(1));
    let size = |n: usize| ((n as f32 * scale).round() as usize).max(1);
    let (w, h) = (size(bitmap.width()), size(bitmap.height()));
    let (across, down) = (weights(bitmap.width(), w), weights(bitmap.height(), h));

    // Sideways first, then down. Colors count as much as they are opaque.
    let source = bitmap.pixels().as_chunks::<4>().0;
    let mut rows = vec![[0f32; 4]; w * bitmap.height()];
    for (y, row) in source.chunks(bitmap.width()).enumerate() {
        for (x, (from, shares)) in across.iter().enumerate() {
            let sum = &mut rows[y * w + x];
            for (p, share) in row[*from..].iter().zip(shares) {
                let a = f32::from(p[3]) * share;
                sum[3] += a;
                (0..3).for_each(|i| sum[i] += f32::from(p[i]) * a);
            }
        }
    }
    let mut out = Vec::with_capacity(w * h * 4);
    for (from, shares) in &down {
        for x in 0..w {
            let mut sum = [0f32; 4];
            for (i, share) in shares.iter().enumerate() {
                let p = rows[(from + i) * w + x];
                (0..4).for_each(|i| sum[i] += p[i] * share);
            }
            let color = |i: usize| (sum[i] / sum[3].max(0.001)).round() as u8;
            out.extend_from_slice(&[color(0), color(1), color(2), sum[3].round() as u8]);
        }
    }
    let top = f32::from(image.y) + bitmap.height() as f32;
    Picture {
        bitmap: Bitmap::from_rgba(w, h, out),
        x: (f32::from(image.x) * scale).round() as i32,
        y: -(top * scale).round() as i32,
    }
}

/// For each of `to` pixels in place of `from`: the first old pixel it is made
/// of, and how much of it and those after it goes in.
fn weights(from: usize, to: usize) -> Vec<(usize, Vec<f32>)> {
    let step = from as f32 / to as f32;
    // A pixel reaches this far from its center: over what it covers, or when
    // enlarging, to the next old one.
    let reach = step.max(1.0);
    (0..to)
        .map(|i| {
            let center = (i as f32 + 0.5) * step - 0.5;
            let first = (center - reach).ceil().max(0.0) as usize;
            let last = ((center + reach).floor() as usize).min(from - 1);
            let mut shares: Vec<f32> =
                (first..=last).map(|j| (1.0 - (j as f32 - center).abs() / reach).max(0.0)).collect();
            let sum: f32 = shares.iter().sum();
            shares.iter_mut().for_each(|s| *s /= sum);
            (first, shares)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::text::{Piece, Text};

    fn pieces(text: &Text, s: &str) -> Vec<Piece> {
        let mut found = Vec::new();
        text.pieces(s, |p| {
            found.push(p);
            true
        });
        found
    }

    fn emoji(text: &Text, s: &str) -> Emoji {
        match pieces(text, s)[..] {
            [Piece::Emoji(e)] => e,
            ref found => panic!("{s} is {found:?}, not one emoji"),
        }
    }

    /// The color `x`, `y` font sizes right of and above the pen.
    fn color_at(text: &Text, s: &str, px: f32, (x, y): (f32, f32)) -> [u8; 4] {
        let p = text.picture(emoji(text, s), px).unwrap();
        let (x, y) = ((x * px) as i32 - p.x, (-y * px) as i32 - p.y);
        let c = p.bitmap.pixel(x as usize, y as usize);
        [c.r, c.g, c.b, c.a]
    }

    #[test]
    fn sequences_are_one_emoji() {
        let text = Text::for_tests();
        let one = emoji(&text, "😀").advance;
        assert!((1.0..1.5).contains(&one), "{one}");
        for s in ["❤️", "👍", "👍🏽", "🏳️‍🌈", "🇷🇸", "1️⃣"] {
            let e = emoji(&text, s);
            assert_eq!(text.measure(s, 20.0).w, e.advance * 20.0, "{s}");
        }
        assert_ne!(emoji(&text, "👍"), emoji(&text, "👍🏽"), "skin tones differ");
    }

    #[test]
    fn colors_come_back_from_being_multiplied() {
        let mut pixels = [100, 0, 255, 255, 50, 0, 128, 128, 0, 0, 0, 0];
        unmultiply(&mut pixels);
        assert_eq!(pixels, [100, 0, 255, 255, 100, 0, 255, 128, 0, 0, 0, 0]);
    }

    #[test]
    fn unknown_sequences_show_their_parts() {
        let text = Text::for_tests();
        let parts = [Piece::Emoji(emoji(&text, "👍")), Piece::Emoji(emoji(&text, "😀"))];
        assert_eq!(pieces(&text, "👍\u{200d}😀"), parts);
    }

    #[test]
    fn text_stays_text() {
        let text = Text::for_tests();
        for s in ["1", "a", "→", "❤", "©"] {
            assert_eq!(pieces(&text, s), [Piece::Char(s.chars().next().unwrap())]);
        }
        assert_eq!(pieces(&text, "❤\u{fe0e}")[0], Piece::Char('❤'), "asked for as text");
    }

    #[test]
    fn shapes_and_pictures_get_their_colors_at_any_size() {
        let text = Text::for_tests();
        for px in [16.0, 48.0, 109.0, 200.0] {
            let [r, g, b, a] = color_at(&text, "😀", px, (0.62, 0.75));
            assert!(r > 240 && g > 180 && b < 120 && a == 255, "yellow at {px}: {r} {g} {b} {a}");
            let [r, g, b, a] = color_at(&text, "❤️", px, (0.62, 0.3));
            assert!(r > 200 && g < 100 && b < 100 && a == 255, "red at {px}: {r} {g} {b} {a}");
            // The flag's blue stripe, right of its coat of arms.
            let [r, g, b, a] = color_at(&text, "🇷🇸", px, (0.95, 0.36));
            assert!(b > r + 40 && b > g && a == 255, "blue at {px}: {r} {g} {b} {a}");
            for s in ["😀", "🇷🇸"] {
                let p = text.picture(emoji(&text, s), px).unwrap();
                assert_eq!(p.bitmap.pixel(0, 0).a, 0, "{s} at {px}: the corner is empty");
            }
        }
    }

    /// The way Apple's emoji font is made; see tests/fonts/apple.py.
    #[test]
    fn fonts_like_apples_work() {
        let font = include_bytes!("../../tests/fonts/NotoColorEmoji-apple.ttf").to_vec();
        let text = Text::for_tests().with_emoji(EmojiFonts::from_bytes(vec![font]));
        let flag = emoji(&text, "🇷🇸");
        assert_eq!(flag.glyph, GlyphId(4));
        assert_eq!(pieces(&text, "🇷🇸🇷🇸"), [Piece::Emoji(flag); 2]);
        assert_eq!(pieces(&text, "🇸🇷").len(), 2, "not a flag in this font");
        for px in [16.0, 109.0, 200.0] {
            let p = text.picture(flag, px).unwrap();
            let bottom = (p.y + p.bitmap.height() as i32) as f32;
            assert!((bottom - px / 8.0).abs() <= 1.0, "below the baseline at {px}: {bottom}");
            let [r, g, b, a] = color_at(&text, "🇷🇸", px, (0.95, 0.42));
            assert!(b > r + 40 && b > g && a == 255, "blue at {px}: {r} {g} {b} {a}");
        }
    }

    /// The real one, whose glyphs change from version to version.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_emoji_of_macos_work() {
        let text = Text::for_tests().with_emoji(EmojiFonts {
            fonts: vec![Font { path: "/System/Library/Fonts/Apple Color Emoji.ttc".into(), data: OnceCell::new() }],
            ..Default::default()
        });
        let all = ["😀", "❤️", "👍", "👍🏽", "🏳️‍🌈", "🇷🇸", "1️⃣", "👨‍👩‍👧", "👩🏽‍💻", "🧑🏻‍🤝‍🧑🏿", "🏴󠁧󠁢󠁥󠁮󠁧󠁿"];
        let glyphs: Vec<GlyphId> = all.iter().map(|s| emoji(&text, s).glyph).collect();
        for (i, s) in all.iter().enumerate() {
            assert!(!glyphs[..i].contains(&glyphs[i]), "{s} looks like another one");
            for px in [16.0, 40.0, 200.0] {
                let p = text.picture(emoji(&text, s), px).unwrap_or_else(|| panic!("{s} at {px}"));
                assert!(p.bitmap.pixels().as_chunks::<4>().0.iter().any(|p| p[3] == 255), "{s} at {px} is empty");
            }
        }
        let [r, g, b, a] = color_at(&text, "😀", 160.0, (0.5, 0.7));
        assert!(r > 200 && g > 150 && b + 40 < r && a == 255, "yellow: {r} {g} {b} {a}");
    }

    #[test]
    fn pictures_are_kept_and_dropped() {
        let text = Text::for_tests();
        let e = emoji(&text, "😀");
        let first = text.picture(e, 20.0).unwrap();
        assert!(Rc::ptr_eq(&first, &text.picture(e, 20.0).unwrap()));
        // More than fit.
        for px in 500..515 {
            text.picture(e, px as f32).unwrap();
        }
        assert!(!Rc::ptr_eq(&first, &text.picture(e, 20.0).unwrap()));
    }

    #[test]
    fn resizing_keeps_the_brightness() {
        for (from, to) in [(136, 17), (136, 136), (10, 33), (1, 5), (7, 1)] {
            let all = weights(from, to);
            assert_eq!(all.len(), to);
            for (first, shares) in all {
                assert!(first + shares.len() <= from, "{from} to {to}");
                assert!((shares.iter().sum::<f32>() - 1.0).abs() < 0.001, "{from} to {to}");
            }
        }
    }
}
