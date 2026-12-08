//! Helpers shared by the display widgets: wrapping that remembers where
//! each line came from, cutting text short with "…", faux bold, rings.

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect};
use crate::render::canvas::Canvas;
use crate::render::text::Text;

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
    canvas.draw_text(s, pos, size, color);
    if bold {
        canvas.draw_text(s, Point::new(pos.x + bold_extra(size), pos.y), size, color);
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
    let radius = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    // Distance outside a rounded rect (negative inside).
    let sdf = |p: Point, r: Rect, rad: f32| {
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let qx = (p.x - cx).abs() - (r.w / 2.0 - rad);
        let qy = (p.y - cy).abs() - (r.h / 2.0 - rad);
        let out = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
        out + qx.max(qy).min(0.0) - rad
    };
    canvas.fill_shape(r, color, |p| {
        let d = sdf(p, r, radius);
        d <= 0.0 && d > -width
    });
}

/// Byte length of the longest start of `s` no wider than `max`; at least
/// one character when `s` is not empty, so wrapping always moves on.
pub(crate) fn fit_chars(text: &Text, s: &str, font: f32, max: f32) -> usize {
    let mut w = 0.0;
    let mut end = 0;
    for (i, ch) in s.char_indices() {
        let mut buf = [0u8; 4];
        w += text.measure(ch.encode_utf8(&mut buf), font).w;
        if w > max {
            return if end == 0 { i + ch.len_utf8() } else { end };
        }
        end = i + ch.len_utf8();
    }
    end
}

/// `s` as is if it fits in `max`, else as much as fits followed by "…".
pub(crate) fn ellipsize(text: &Text, s: &str, font: f32, max: f32) -> String {
    if text.measure(s, font).w <= max {
        return s.to_string();
    }
    let room = (max - text.measure(ELLIPSIS, font).w).max(0.0);
    let mut cut = 0;
    let mut w = 0.0;
    for (i, ch) in s.char_indices() {
        let mut buf = [0u8; 4];
        w += text.measure(ch.encode_utf8(&mut buf), font).w;
        if w > room {
            break;
        }
        cut = i + ch.len_utf8();
    }
    format!("{}{ELLIPSIS}", s[..cut].trim_end())
}

/// Break `s` into lines no wider than `max`, as byte ranges of `s`. Lines
/// break at spaces (the space itself is left out) and at `\n`; a word
/// wider than `max` is split between characters.
pub(crate) fn wrap_ranges(text: &Text, s: &str, font: f32, max: f32) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut offset = 0;
    for para in s.split('\n') {
        let mut line_start = 0;
        let mut line_end = 0;
        let mut pos = 0;
        for word in para.split(' ') {
            let (ws, we) = (pos, pos + word.len());
            pos = we + 1;
            let fits = text.measure(&para[line_start..we], font).w <= max;
            if !fits && line_end > line_start {
                out.push((offset + line_start, offset + line_end));
                line_start = ws;
            }
            // A word too long for a line of its own: split it.
            while text.measure(&para[line_start..we], font).w > max {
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
}
