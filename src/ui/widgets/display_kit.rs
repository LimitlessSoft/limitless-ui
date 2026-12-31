//! Helpers shared by the display widgets: wrapping that remembers where
//! each line came from, cutting text short with "…", faux bold, rings.

use std::borrow::Cow;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect};
use crate::render::canvas::Canvas;
use crate::render::clusters;
use crate::render::text::{is_rtl, Text};

/// Added after text cut short.
pub(crate) const ELLIPSIS: &str = "…";

/// How far bold text is drawn a second time to the right, as a share of
/// the font size (the toolkit has a single font, so bold is faked).
const BOLD_SHIFT: f32 = 0.05;

/// Extra width bold text takes at font size `size`.
pub(crate) fn bold_extra(size: f32) -> f32 {
    (size * BOLD_SHIFT).max(0.6)
}

/// Draw `s`, twice and slightly apart when `bold`.
pub(crate) fn draw_text(canvas: &mut Canvas, s: &str, pos: Point, size: f32, color: Color, bold: bool) {
    draw_line(canvas, s, None, pos, size, color, bold);
}

/// The same, reading from right to left if `rtl` (`None`: as its first letter
/// does).
pub(crate) fn draw_line(
    canvas: &mut Canvas,
    s: &str,
    rtl: Option<bool>,
    pos: Point,
    size: f32,
    color: Color,
    bold: bool,
) {
    canvas.draw_line(s, rtl, pos, size, color, &[]);
    if bold {
        canvas.draw_line(s, rtl, Point::new(pos.x + bold_extra(size), pos.y), size, color, &[]);
    }
}

/// Black or white, whichever reads better on `bg`.
pub(crate) fn contrast(bg: Color) -> Color {
    let luma = 0.299 * bg.r as f32 + 0.587 * bg.g as f32 + 0.114 * bg.b as f32;
    if luma > 160.0 {
        Color::rgb(0x111111)
    } else {
        Color::rgb(0xFFFFFF)
    }
}

/// A rounded-rectangle outline `width` thick, inside the edge of `r`.
/// Unlike filling twice, it leaves the middle untouched.
pub(crate) fn ring(canvas: &mut Canvas, r: Rect, radius: f32, width: f32, color: Color) {
    canvas.stroke_rounded_rect(r, radius, width, color);
}

/// `line`, which is part of text that reads from right to left if `rtl`, so
/// that it is drawn that way: if its own first letter says otherwise, with an
/// invisible mark before it.
pub(crate) fn directed(line: &str, rtl: bool) -> Cow<'_, str> {
    match (rtl, is_rtl(line)) {
        (true, false) if !line.is_empty() => Cow::Owned(format!("\u{200f}{line}")),
        (false, true) => Cow::Owned(format!("\u{200e}{line}")),
        _ => Cow::Borrowed(line),
    }
}

/// The line `wrap_ranges` found in `s`, reading as its paragraph does.
pub(crate) fn wrapped_line(s: &str, (start, end): (usize, usize)) -> Cow<'_, str> {
    let paragraph = s[..start].rfind('\n').map_or(0, |i| i + 1);
    directed(&s[start..end], is_rtl(&s[paragraph..end]))
}

/// Rounding, in widths added up in another order.
const SLACK: f32 = 0.01;

/// Byte length of the longest start of `s` no wider than `max`; at least
/// one character when `s` is not empty, so wrapping always moves on.
pub(crate) fn fit_chars(text: &Text, s: &str, font: f32, max: f32) -> usize {
    match fit(text, s, font, max) {
        0 => clusters::first(s).len(),
        end => end,
    }
}

/// Byte length of the longest start of `s` no wider than `max`.
fn fit(text: &Text, s: &str, font: f32, max: f32) -> usize {
    let flow = text.stops(s, None, font).flow();
    let fits = flow.partition_point(|(_, x)| *x <= max);
    flow[fits.max(1) - 1].0
}

/// `s` as is if it fits in `max`, else as much as fits followed by "…".
pub(crate) fn ellipsize(text: &Text, s: &str, font: f32, max: f32) -> String {
    if text.measure(s, font).w <= max {
        return s.to_string();
    }
    let room = (max - text.measure(ELLIPSIS, font).w).max(0.0);
    let mut cut = fit(text, s, font, room);
    loop {
        let short = format!("{}{ELLIPSIS}", s[..cut].trim_end());
        // Where joined letters are cut apart they can get wider.
        if cut == 0 || clusters::is_plain(s) || text.measure(&short, font).w <= max + SLACK {
            return short;
        }
        cut -= clusters::last(&s[..cut]).len();
    }
}

/// Break `s` into lines no wider than `max`, as byte ranges of `s`. Lines
/// break at spaces (the space itself is left out) and at `\n`; a word
/// wider than `max` is split between characters.
pub(crate) fn wrap_ranges(text: &Text, s: &str, font: f32, max: f32) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut offset = 0;
    for para in s.split('\n') {
        // Text that needs shaping is laid out once, not again for each word.
        let flow = (!clusters::is_plain(para)).then(|| text.stops(para, None, font).flow());
        let fits = |from: usize, to: usize| match &flow {
            Some(flow) => {
                let x = |at| flow[flow.partition_point(|s: &(usize, f32)| s.0 < at).min(flow.len() - 1)].1;
                x(to) - x(from) <= max + SLACK
            }
            None => text.measure_plain(&para[from..to], font) <= max,
        };
        let mut line_start = 0;
        let mut line_end = 0;
        let mut pos = 0;
        for word in para.split(' ') {
            let (ws, we) = (pos, pos + word.len());
            pos = we + 1;
            if !fits(line_start, we) && line_end > line_start {
                out.push((offset + line_start, offset + line_end));
                line_start = ws;
            }
            // A word too long for a line of its own: split it.
            while !fits(line_start, we) {
                let cut = fit_chars(text, &para[line_start..we], font, max);
                if line_start + cut >= we {
                    break;
                }
                out.push((offset + line_start, offset + line_start + cut));
                line_start += cut;
            }
            line_end = we;
        }
        out.push((offset + line_start, offset + line_end.max(line_start)));
        offset += para.len() + 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_at_spaces_and_keeps_positions() {
        let Ok(text) = Text::load_default() else { return };
        let s = "alpha beta gamma\ndelta";
        let one = text.measure("alpha beta", 16.0).w + 1.0;
        let lines = wrap_ranges(&text, s, 16.0, one);
        let parts: Vec<&str> = lines.iter().map(|&(a, b)| &s[a..b]).collect();
        assert_eq!(parts, ["alpha beta", "gamma", "delta"]);
        // Everything fits: one range per paragraph.
        assert_eq!(wrap_ranges(&text, "a b", 16.0, 1000.0), [(0, 3)]);
        assert_eq!(wrap_ranges(&text, "", 16.0, 1000.0), [(0, 0)]);
    }

    #[test]
    fn long_words_split_and_ellipsis() {
        let Ok(text) = Text::load_default() else { return };
        let s = "abcdefghijklmnopqrstuvwxyz";
        let max = text.measure("abcdefgh", 16.0).w;
        let lines = wrap_ranges(&text, s, 16.0, max);
        assert!(lines.len() > 2);
        assert_eq!(lines.first().unwrap().0, 0);
        assert_eq!(lines.last().unwrap().1, s.len());
        let cut = ellipsize(&text, s, 16.0, max);
        assert!(cut.ends_with(ELLIPSIS) && text.measure(&cut, 16.0).w <= max);
        assert_eq!(ellipsize(&text, "ab", 16.0, 1000.0), "ab");
    }

    #[test]
    fn emoji_are_not_cut_apart() {
        let text = Text::for_tests();
        let flag = "🇷🇸";
        let s = flag.repeat(4);
        let max = text.measure(flag, 16.0).w * 2.5;
        assert_eq!(fit_chars(&text, &s, 16.0, max), 2 * flag.len());
        assert_eq!(fit_chars(&text, &s, 16.0, 1.0), flag.len(), "at least one");
        assert_eq!(ellipsize(&text, &s, 16.0, max), format!("{flag}{ELLIPSIS}"));
    }

    #[cfg(feature = "shaping")]
    #[test]
    fn marks_and_conjuncts_are_not_cut_apart() {
        let text = Text::for_tests();
        for (s, part) in [("क्षिक्षिक्षिक्षि", "क्षि"), ("ที่ที่ที่ที่", "ที่"), ("e\u{301}e\u{301}e\u{301}e\u{301}", "e\u{301}")]
        {
            let max = text.measure(part, 16.0).w * 2.5;
            let lines = wrap_ranges(&text, s, 16.0, max);
            assert_eq!(lines, [(0, 2 * part.len()), (2 * part.len(), 4 * part.len())], "{s}");
            let cut = ellipsize(&text, s, 16.0, 2.0 * max);
            let whole = cut.trim_end_matches(ELLIPSIS);
            assert!(!whole.is_empty() && whole.replace(part, "").is_empty(), "{cut}");
        }
        // Arabic letters change width where a word is cut.
        let s = "ببببببببببببب";
        for max in [20.0, 35.0, 50.0] {
            let cut = ellipsize(&text, s, 16.0, max);
            assert!(cut.ends_with(ELLIPSIS) && text.measure(&cut, 16.0).w <= max + SLACK);
        }
        let s = "سلام abc سلام عليكم";
        let lines = wrap_ranges(&text, s, 16.0, text.measure("سلام abc", 16.0).w + 1.0);
        assert_eq!(lines.first().map(|l| &s[l.0..l.1]), Some("سلام abc"));
        // The second line starts with Latin, but is still part of an Arabic
        // sentence: "abc" goes on its right.
        let s = "سلام سلام abc سلام";
        let lines = wrap_ranges(&text, s, 16.0, text.measure("سلام سلام", 16.0).w + 1.0);
        let second = wrapped_line(s, lines[1]);
        assert_eq!(second.trim_start_matches('\u{200f}'), "abc سلام");
        assert!(is_rtl(&second) && !is_rtl("abc سلام"));
        assert_eq!(text.measure(&second, 16.0).w, text.measure("abc سلام", 16.0).w, "the mark has no width");
        assert_eq!(wrapped_line("abc", (0, 3)), "abc");
        let s = "سلام abc سلام عليكم";
        assert_eq!(wrap_ranges(&text, s, 16.0, text.measure(s, 16.0).w), [(0, s.len())], "as wide as it is, it fits");
    }
}
