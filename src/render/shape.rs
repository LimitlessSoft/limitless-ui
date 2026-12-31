//! Lines in scripts that need more than characters side by side (feature
//! `shaping`): puts text of both directions in the order it is seen
//! (`unicode-bidi`), picks a font for each part and has `rustybuzz` join and
//! place its letters.

use std::ops::Range;
use std::rc::Rc;

use ab_glyph::Font;
use rustybuzz::ttf_parser::Tag;
use rustybuzz::{Direction, UnicodeBuffer};
use unicode_bidi::{BidiInfo, Level};
use unicode_script::{Script, UnicodeScript};

use crate::render::clusters::{self, clusters};
use crate::render::fallback::Found;
use crate::render::line::{Line, Placed, Spot};
use crate::render::text::{GlyphRef, Piece, Text};

/// Whether `s` reads from right to left: its first letter does.
pub(super) fn is_rtl(s: &str) -> bool {
    !clusters::is_plain(s) && unicode_bidi::get_base_direction(s) == unicode_bidi::Direction::Rtl
}

/// Whether anything in `s` may go from right to left.
fn has_rtl(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(c,
            '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}'
            | '\u{200f}' | '\u{202b}' | '\u{202e}' | '\u{2067}'
            | '\u{10800}'..='\u{10fff}' | '\u{1e800}'..='\u{1efff}')
    })
}

/// The script whose fonts have the Chinese characters in `s` as its language
/// writes them. `None`: nothing there tells.
pub(super) fn han_in(s: &str) -> Option<Script> {
    s.chars().find_map(|c| match c {
        '\u{3041}'..='\u{30ff}' => Some(Script::Hiragana),
        '\u{ac00}'..='\u{d7a3}' => Some(Script::Hangul),
        _ => None,
    })
}

/// Invisible characters no font needs to have.
fn is_ignorable(c: char) -> bool {
    clusters::is_invisible(c)
        || matches!(c, '\u{34f}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}')
}

/// Text to draw in one go.
#[derive(Debug)]
enum Run {
    /// One character or symbol, drawn as it is.
    Single(Range<usize>),
    /// Text for `rustybuzz`, in one font and script (`None`: just
    /// punctuation and the like).
    Shaped { range: Range<usize>, font: u8, script: Option<Script> },
}

/// Lay `s` out, as a line that reads from right to left if `rtl`.
pub(super) fn line(text: &Text, s: &str, rtl: bool) -> Line {
    let mut stretches = Vec::new();
    if rtl || has_rtl(s) {
        let level = if rtl { Level::rtl() } else { Level::ltr() };
        let bidi = BidiInfo::new(s, Some(level));
        for paragraph in &bidi.paragraphs {
            let (levels, runs) = bidi.visual_runs(paragraph, paragraph.range.clone());
            stretches.extend(runs.into_iter().map(|run| (levels[run.start].is_rtl(), run)));
        }
    } else {
        stretches.push((false, 0..s.len()));
    }
    // Each from left to right on screen, in it the runs in text order.
    let stretches: Vec<(bool, Vec<Run>)> =
        stretches.into_iter().map(|(rtl, range)| (rtl, runs(text, s, range, rtl))).collect();

    let mut shaper = Shaper::default();
    for run in stretches.iter().flat_map(|(_, runs)| runs) {
        if let Run::Shaped { font: 1.., .. } = run {
            shaper.open(text, run);
        }
    }
    let faces = shaper.faces(text);
    let han = han_in(s);
    let mut line = Line::default();
    for (rtl, runs) in &stretches {
        let mut draw = |run: &Run| match run {
            Run::Single(range) => text.push(&mut line, range.start, &s[range.clone()], han, *rtl),
            Run::Shaped { range, font, script } => {
                let face = faces.iter().find(|f| f.0 == *font).and_then(|f| f.1.as_ref());
                if let Some(face) = face {
                    shape(&mut line, face, *font, s, range.clone(), *script, *rtl);
                }
            }
        };
        if *rtl {
            runs.iter().rev().for_each(&mut draw);
        } else {
            runs.iter().for_each(&mut draw);
        }
    }
    line.spots.sort_by_key(|spot| spot.at);
    line
}

/// The fonts a line uses. Reading a font's shaping tables takes longer than
/// shaping a word with them, so that is done once per line.
#[derive(Default)]
struct Shaper {
    others: Vec<(u8, Rc<Found>)>,
}

impl Shaper {
    fn open(&mut self, text: &Text, run: &Run) {
        let Run::Shaped { font, .. } = run else { return };
        if !self.others.iter().any(|o| o.0 == *font) {
            self.others.push((*font, text.fallback.font(usize::from(*font) - 1)));
        }
    }

    fn faces<'a>(&'a self, text: &'a Text) -> Vec<(u8, Option<rustybuzz::Face<'a>>)> {
        let main = (0, rustybuzz::Face::from_slice(text.font.font_data(), 0));
        let others = self.others.iter().map(|(i, found)| (*i, found.face().map(rustybuzz::Face::from_face)));
        std::iter::once(main).chain(others).collect()
    }
}

/// What `range` of `s`, all of one direction, is drawn in.
fn runs(text: &Text, s: &str, range: Range<usize>, rtl: bool) -> Vec<Run> {
    // Each cluster that needs shaping with its script, a word at a time:
    // letters of a word join only if they come from the same font.
    let mut runs: Vec<Run> = Vec::new();
    let mut word: Option<(Range<usize>, Script)> = None;
    let end_word = |runs: &mut Vec<Run>, word: &mut Option<(Range<usize>, Script)>| {
        if let Some((range, script)) = word.take() {
            add_word(text, s, range, script, runs);
        }
    };
    for (i, cluster) in clusters(&s[range.clone()]) {
        let at = range.start + i;
        let here = at..at + cluster.len();
        let mut chars = cluster.chars();
        let single = matches!((chars.next(), chars.next()), (Some(c), None) if !clusters::is_complex(c));
        if clusters::is_symbol(cluster) || (single && !rtl) {
            end_word(&mut runs, &mut word);
            runs.push(Run::Single(here));
            continue;
        }
        let script = cluster.chars().map(|c| c.script()).find(|s| !matches!(s, Script::Common | Script::Inherited));
        match (&mut word, script) {
            (Some((range, known)), Some(script)) if *known == script => range.end = here.end,
            (_, Some(script)) => {
                end_word(&mut runs, &mut word);
                word = Some((here, script));
            }
            (_, None) => {
                end_word(&mut runs, &mut word);
                let near = match runs.last() {
                    Some(Run::Shaped { font, .. }) => *font,
                    _ => 0,
                };
                let font = font_for_common(text, cluster, near);
                add(&mut runs, Run::Shaped { range: here, font, script: None });
            }
        }
    }
    end_word(&mut runs, &mut word);
    runs
}

fn needed(s: &str) -> Vec<char> {
    s.chars().filter(|c| !is_ignorable(*c)).collect()
}

/// Add a word: in one font if any has all of it, else each cluster in the
/// best there is.
fn add_word(text: &Text, s: &str, range: Range<usize>, script: Script, runs: &mut Vec<Run>) {
    let find = |part: &str| {
        let chars = needed(part);
        if chars.iter().all(|&c| text.has(c)) {
            return Some(0);
        }
        text.fallback.find(&chars, script).map(|i| i as u8 + 1)
    };
    if let Some(font) = find(&s[range.clone()]) {
        return add(runs, Run::Shaped { range, font, script: Some(script) });
    }
    for (i, cluster) in clusters(&s[range.clone()]) {
        let at = range.start + i;
        let font = find(cluster).unwrap_or(0);
        add(runs, Run::Shaped { range: at..at + cluster.len(), font, script: Some(script) });
    }
}

/// The font for a cluster used by many scripts (punctuation, spaces): the
/// main one, else the one of the text before it (`near`), else any.
fn font_for_common(text: &Text, cluster: &str, near: u8) -> u8 {
    let chars = needed(cluster);
    if chars.iter().all(|&c| text.has(c)) {
        return 0;
    }
    if near > 0 {
        let font = text.fallback.font(usize::from(near) - 1);
        if font.face().is_some_and(|f| chars.iter().all(|&c| f.glyph_index(c).is_some())) {
            return near;
        }
    }
    // Some belong to a few scripts, like the Arabic comma.
    let script = chars[0].script_extension().iter().next().unwrap_or(Script::Common);
    text.fallback.find(&chars, script).map_or(0, |i| i as u8 + 1)
}

/// Add `run`, to the one before if they can be shaped together.
fn add(runs: &mut Vec<Run>, run: Run) {
    if let (Some(Run::Shaped { range: before, font: old, script: known }), Run::Shaped { range, font, script }) =
        (runs.last_mut(), &run)
    {
        let same_script = known.is_none() || script.is_none() || known == script;
        if *old == *font && before.end == range.start && same_script {
            before.end = range.end;
            *known = known.or(*script);
            return;
        }
    }
    runs.push(run);
}

/// Shape `range` of `s` with `face` (which is font number `font`) and add it
/// at the right end of `line`.
fn shape(
    line: &mut Line,
    face: &rustybuzz::Face,
    font: u8,
    s: &str,
    range: Range<usize>,
    script: Option<Script>,
    rtl: bool,
) {
    let part = &s[range.clone()];
    let mut buffer = UnicodeBuffer::new();
    buffer.push_str(part);
    buffer.set_direction(if rtl { Direction::RightToLeft } else { Direction::LeftToRight });
    let tag = script.map(|s| Tag(s.as_iso15924_tag()));
    if let Some(script) = tag.and_then(rustybuzz::Script::from_iso15924_tag) {
        buffer.set_script(script);
    }
    let shaped = rustybuzz::shape(face, &[], buffer);

    let em = face.units_per_em() as f32;
    let left = line.width;
    // Where each of the shaper's clusters starts in `part`, and its width.
    let mut widths: Vec<(usize, f32)> = Vec::new();
    for (info, position) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
        let at = info.cluster as usize;
        let advance = position.x_advance as f32 / em;
        line.glyphs.push(Placed {
            piece: Piece::Glyph(GlyphRef { font, id: info.glyph_id as u16 }),
            at: range.start + at,
            x: line.width + position.x_offset as f32 / em,
            y: position.y_offset as f32 / em,
        });
        line.width += advance;
        match widths.last_mut() {
            Some((last, w)) if *last == at => *w += advance,
            _ => widths.push((at, advance)),
        }
    }
    if rtl {
        widths.reverse();
    }

    let starts: Vec<usize> = clusters(part).map(|(i, _)| i).collect();
    let edges = edges(&starts, &widths, part.len());
    let width = line.width - left;
    line.spots.extend(starts.iter().zip(edges.windows(2)).map(|(&i, edge)| {
        let x = left + if rtl { width - edge[1] } else { edge[0] };
        Spot { at: range.start + i, x, w: edge[1] - edge[0], rtl }
    }));
}

/// How far into the text each of our clusters (at `starts`) begins, from the
/// widths of the shaper's; then the whole width. They mostly match. Several
/// of ours in one of the shaper's (letters that became one glyph) share its
/// width; several of the shaper's in one of ours (a conjunct drawn in parts)
/// add up.
fn edges(starts: &[usize], widths: &[(usize, f32)], end: usize) -> Vec<f32> {
    let mut edges = Vec::with_capacity(starts.len() + 1);
    let mut x = 0.0;
    let mut next = starts.iter().copied().peekable();
    for (k, &(at, w)) in widths.iter().enumerate() {
        let to = widths.get(k + 1).map_or(end, |n| n.0);
        let inside: usize = starts.partition_point(|s| *s < to) - starts.partition_point(|s| *s < at);
        // What comes before the first one belongs to a cluster of ours that
        // started earlier.
        let first = usize::from(next.peek() != Some(&at));
        for i in 0..inside {
            edges.push(x + w * (i + first) as f32 / (inside + first) as f32);
            next.next();
        }
        x += w;
    }
    // Only if the shaper dropped text at the end.
    edges.resize(starts.len(), x);
    edges.push(x);
    edges
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::line::Beside;

    /// The glyphs of `s`, from left to right.
    fn glyphs(text: &Text, s: &str) -> Vec<GlyphRef> {
        let line = text.line(s, None);
        let glyph = |p: &Placed| match p.piece {
            Piece::Glyph(g) => Some(g),
            #[cfg(feature = "emoji")]
            _ => None,
        };
        line.glyphs.iter().filter_map(glyph).collect()
    }

    /// The bytes of `s` its clusters start at, from left to right on screen.
    fn seen(text: &Text, s: &str, rtl: Option<bool>) -> Vec<usize> {
        let mut spots = text.line(s, rtl).spots.clone();
        spots.sort_by(|a, b| a.x.total_cmp(&b.x));
        spots.iter().map(|s| s.at).collect()
    }

    #[test]
    fn right_to_left_text_is_in_visual_order() {
        let text = Text::for_tests();
        // "abc", three Hebrew letters, "de": each Hebrew letter is 2 bytes.
        assert_eq!(seen(&text, "abc אבג de", None), [0, 1, 2, 3, 8, 6, 4, 10, 11, 12]);
        // The first letter decides: here the line goes from right to left,
        // with the numbers and Latin in it from left to right.
        assert_eq!(seen(&text, "אב 12 cd", None), [8, 9, 7, 5, 6, 4, 2, 0]);
        assert!(is_rtl("אב 12 cd") && is_rtl("123 אב") && !is_rtl("a אב") && !is_rtl("123"));
        // Or whoever asks: the full stop goes to the line's end, on the left.
        assert_eq!(seen(&text, "ab.", Some(true)), [2, 0, 1]);
        assert_eq!(seen(&text, "ab.", None), [0, 1, 2]);
    }

    #[test]
    fn brackets_face_the_other_way() {
        let text = Text::for_tests();
        let (open, close) = (glyphs(&text, "(")[0], glyphs(&text, ")")[0]);
        let shown = glyphs(&text, "(א)");
        assert_eq!((shown[0], shown[2]), (open, close));
        assert_eq!(seen(&text, "(א)", None), [3, 1, 0]);
    }

    #[test]
    fn arabic_letters_join() {
        let text = Text::for_tests();
        let alone = glyphs(&text, "ب")[0];
        let joined = glyphs(&text, "ببب");
        assert_eq!(joined.len(), 3);
        // Its last, middle and first form.
        for (i, form) in joined.iter().enumerate() {
            assert_ne!(*form, alone);
            assert!(!joined[..i].contains(form));
        }
        // Not across a space, nor where a non-joiner is.
        assert_eq!(glyphs(&text, "ب ب")[2], alone);
        assert_eq!(glyphs(&text, "ب\u{200c}ب").last(), Some(&alone));
    }

    #[test]
    fn letters_that_become_one_glyph_share_it() {
        let text = Text::for_tests();
        let line = text.line("لا", None);
        assert_eq!(line.glyphs.len(), 1, "lam and alef have a glyph together");
        let [lam, alef] = line.spots[..] else { panic!("{:?}", line.spots) };
        assert!((lam.w - alef.w).abs() < 1e-5 && lam.w > 0.1);
        assert!(lam.x > alef.x && lam.rtl);
        assert!((lam.w + alef.w - line.width).abs() < 1e-5);
    }

    #[test]
    fn marks_and_conjuncts_are_one_place() {
        let text = Text::for_tests();
        for (s, ends) in [
            ("e\u{301}a", vec![0, 3, 4]),
            ("שָׁב", vec![0, 6, 8]),
            ("क्षि\u{200b}", vec![0, 12, 15]),
            ("नमस्ते", vec![0, 3, 6, 18]),
            ("ที่นี้", vec![0, 9, 18]),
        ] {
            let stops = text.stops(s, None, 20.0);
            assert_eq!(stops.list.iter().map(|s| s.0).collect::<Vec<_>>(), ends, "{s:?}");
            assert_eq!(text.line(s, None).glyphs.iter().filter(|g| missing(g)).count(), 0, "{s:?}");
        }
    }

    fn missing(g: &Placed) -> bool {
        matches!(g.piece, Piece::Glyph(GlyphRef { id: 0, .. }))
    }

    #[test]
    fn devanagari_changes_order_and_form() {
        let text = Text::for_tests();
        // The vowel sign i is written before its consonant.
        let line = text.line("कि", None);
        let ka = glyphs(&text, "क")[0];
        assert_eq!(line.glyphs.len(), 2);
        assert_eq!(line.glyphs[1].piece, Piece::Glyph(ka));
        assert_ne!(glyphs(&text, "क्ष"), [glyphs(&text, "क"), glyphs(&text, "ष")].concat(), "a conjunct");
    }

    #[test]
    fn other_fonts_are_used_only_for_what_the_main_one_lacks() {
        let text = Text::for_tests();
        let fonts = |s| glyphs(&text, s).iter().map(|g| g.font).collect::<Vec<_>>();
        assert_eq!(fonts("aя…שب"), [0; 5]);
        assert_eq!(fonts("क"), [1]);
        assert_eq!(fonts("a ก"), [0, 0, 2]);
        // In none of them: the box for what is missing.
        assert_eq!(glyphs(&text, "ሀ"), [GlyphRef { font: 0, id: 0 }]);
    }

    #[test]
    fn clicks_and_the_caret_agree() {
        let text = Text::for_tests();
        for s in ["abc", "سلام", "abc سلام 123 def", "שלום, world (אב) 5", "नमस्ते ที่", "a👍🏽ب"]
        {
            let stops = text.stops(s, None, 16.0);
            for (at, _) in stops.list.iter().copied() {
                for side in [Beside::Previous, Beside::Next] {
                    let x = stops.x_of(at, side);
                    let (back, side) = stops.at(x, true).unwrap();
                    assert!((stops.x_of(back, side) - x).abs() < 0.01, "{s:?} at {at}");
                }
            }
            let total: f32 = stops.bands(0..s.len()).iter().map(|b| b.1 - b.0).sum();
            assert!((total - stops.width).abs() < 0.1, "{s:?}: all of it is selected in one piece");
            assert_eq!(stops.bands(0..s.len()).len(), 1);
            assert!((text.measure(s, 16.0).w - stops.width).abs() < 0.01);
        }
    }

    #[test]
    fn edges_split_and_join() {
        // One each; two in the first; the second made of two.
        assert_eq!(edges(&[0, 2], &[(0, 1.0), (2, 3.0)], 4), [0.0, 1.0, 4.0]);
        assert_eq!(edges(&[0, 2, 4], &[(0, 2.0), (4, 1.0)], 6), [0.0, 1.0, 2.0, 3.0]);
        assert_eq!(edges(&[0, 2], &[(0, 1.0), (2, 1.0), (4, 1.0)], 6), [0.0, 1.0, 3.0]);
        assert_eq!(edges(&[0, 4], &[(0, 1.0), (2, 2.0)], 6), [0.0, 2.0, 3.0]);
    }
}
