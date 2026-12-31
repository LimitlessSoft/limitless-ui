//! What looks like one character but is several: emoji (with a skin tone,
//! joined into a family, flags, keycaps) and, with the feature `shaping`,
//! letters with marks and conjuncts of scripts like Devanagari. The caret
//! must not stop inside them and a line must not break there.
//!
//! Also which text is plain (each character by itself, left to right: most
//! of what is ever drawn) and which needs shaping.

#[cfg(feature = "shaping")]
use unicode_segmentation::UnicodeSegmentation;

/// Asks for the colorful form of the character before it.
const COLORFUL: char = '\u{fe0f}';
/// Asks for the plain form of it.
pub(crate) const PLAIN: char = '\u{fe0e}';
const JOINER: char = '\u{200d}';
const KEYCAP: char = '\u{20e3}';

/// Characters that only change their neighbours and have no look of their
/// own.
pub(crate) fn is_invisible(c: char) -> bool {
    matches!(c, COLORFUL | PLAIN | JOINER | '\u{e0020}'..='\u{e007f}')
}

/// Whether `c` may be an emoji (or start one). True for some symbols and
/// arrows that aren't.
pub(crate) fn is_emoji_like(c: char) -> bool {
    matches!(c,
        '\u{a9}' | '\u{ae}' | '\u{203c}' | '\u{2049}' | '\u{2122}' | '\u{2139}'
        | '\u{2190}'..='\u{21ff}'
        | '\u{2300}'..='\u{23ff}'
        | '\u{24c2}'
        | '\u{25a0}'..='\u{27bf}'
        | '\u{2934}' | '\u{2935}'
        | '\u{2b00}'..='\u{2bff}'
        | '\u{3030}' | '\u{303d}' | '\u{3297}' | '\u{3299}'
        | '\u{1f000}'..='\u{1faff}')
}

/// Two of these letters name a flag.
#[cfg(not(feature = "shaping"))]
fn is_flag_letter(c: char) -> bool {
    matches!(c, '\u{1f1e6}'..='\u{1f1ff}')
}

fn is_keycap_base(c: char) -> bool {
    matches!(c, '0'..='9' | '#' | '*')
}

/// Whether `s` is just characters side by side: no emoji, no marks, nothing
/// from right to left. Quick, for the texts that are plain.
#[cfg(feature = "shaping")]
pub(crate) fn is_plain(s: &str) -> bool {
    // By the first byte of each character: all below U+0540 except for the
    // marks of Latin (U+0300 to U+037F) and Cyrillic (U+0480 to U+04BF).
    // Every emoji has a character past U+2000.
    s.bytes().all(|b| b < 0xcc || matches!(b, 0xce..=0xd1 | 0xd3 | 0xd4))
}

/// Whether nothing in `s` can be part of an emoji. Quick, for the texts that
/// are plain.
#[cfg(not(feature = "shaping"))]
pub(crate) fn is_plain(s: &str) -> bool {
    // Every emoji has a character past U+2000 (© and ® have the one that
    // asks for the colorful form), whose first byte is 0xE2 or more.
    s.bytes().all(|b| b < 0xe2)
}

/// Whether `c` belongs to a script where characters join, combine, change
/// places or go from right to left, or is an invisible character that
/// matters to those.
#[cfg(feature = "shaping")]
pub(crate) fn is_complex(c: char) -> bool {
    matches!(c,
        '\u{300}'..='\u{36f}' | '\u{483}'..='\u{489}'
        // Hebrew and Arabic to Hangul letters, Khmer, Mongolian and marks.
        | '\u{591}'..='\u{1dff}'
        | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}'
        | '\u{20d0}'..='\u{20ff}'
        | '\u{2d30}'..='\u{2dff}'
        | '\u{302a}'..='\u{302f}' | '\u{3099}' | '\u{309a}'
        | '\u{a66f}'..='\u{a69f}' | '\u{a800}'..='\u{abff}'
        | '\u{d7b0}'..='\u{d7ff}'
        | '\u{fb1d}'..='\u{fdff}' | '\u{fe00}'..='\u{fe0f}' | '\u{fe20}'..='\u{fe2f}' | '\u{fe70}'..='\u{feff}'
        | '\u{10780}'..='\u{16fff}' | '\u{1bc00}'..='\u{1bcff}' | '\u{1e000}'..='\u{1efff}'
        | '\u{e0000}'..='\u{e01ef}')
}

/// Whether `s` is an emoji or a symbol (which may be drawn as one).
#[cfg(feature = "shaping")]
pub(crate) fn is_symbol(s: &str) -> bool {
    let part = |c| is_invisible(c) || is_emoji_like(c) || c == KEYCAP;
    let mut chars = s.chars();
    let Some(first) = chars.next() else { return false };
    (is_emoji_like(first) || is_keycap_base(first) && s.len() > 1) && chars.all(part)
}

/// Whether `s` has emoji of several characters, marks or another script
/// that needs shaping.
#[cfg(feature = "shaping")]
pub(crate) fn needs_shaping(s: &str) -> bool {
    !is_plain(s) && clusters(s).any(|(_, c)| c.chars().any(is_complex) && !is_symbol(c))
}

/// Whether `c` never belongs with the character before or after it.
#[cfg(feature = "shaping")]
fn is_alone(c: char) -> bool {
    !is_complex(c) && !matches!(c, '\u{1f1e6}'..='\u{1f1ff}' | '\u{1f3fb}'..='\u{1f3ff}')
}

/// Length in bytes of what `s` starts with.
#[cfg(feature = "shaping")]
fn first_len(s: &str) -> usize {
    let mut chars = s.chars();
    match (chars.next(), chars.next()) {
        (None, _) => 0,
        (Some(c), None) => c.len_utf8(),
        (Some(c), Some(next)) if is_alone(c) && is_alone(next) => c.len_utf8(),
        _ => s.graphemes(true).next().map_or(0, str::len),
    }
}

/// Length in bytes of what `s` starts with: an emoji, or else a character.
#[cfg(not(feature = "shaping"))]
fn first_len(s: &str) -> usize {
    let Some(first) = s.chars().next() else { return 0 };
    let rest = &s[first.len_utf8()..];
    let to = |rest: &str| s.len() - rest.len();
    if is_keycap_base(first) {
        let plain = rest.strip_prefix(COLORFUL).unwrap_or(rest);
        return to(plain.strip_prefix(KEYCAP).unwrap_or(rest));
    }
    if is_flag_letter(first) {
        return to(rest.strip_prefix(is_flag_letter).unwrap_or(rest));
    }
    if !is_emoji_like(first) {
        return to(rest);
    }
    let mut rest = rest;
    loop {
        // What changes the emoji before it: form, skin tone, region.
        let changes = |c| matches!(c, COLORFUL | PLAIN | '\u{1f3fb}'..='\u{1f3ff}' | '\u{e0020}'..='\u{e007f}');
        rest = rest.trim_start_matches(changes);
        let Some(joined) = rest.strip_prefix(JOINER) else { return to(rest) };
        rest = joined;
        match rest.strip_prefix(is_emoji_like) {
            Some(more) => rest = more,
            None => return to(rest),
        }
    }
}

/// What `s` is made of, each with where it starts: every emoji and (with
/// `shaping`) every letter with its marks whole, and everything else
/// character by character.
pub(crate) fn clusters(s: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let start = at;
        at += first_len(&s[at..]);
        (at > start).then(|| (start, &s[start..at]))
    })
}

/// The first of `clusters`; empty if `s` is.
pub(crate) fn first(s: &str) -> &str {
    &s[..first_len(s)]
}

/// The last of `clusters`; empty if `s` is.
#[cfg(feature = "shaping")]
pub(crate) fn last(s: &str) -> &str {
    let mut chars = s.chars();
    match (chars.next_back(), chars.next_back()) {
        (None, _) => "",
        (Some(c), None) => &s[s.len() - c.len_utf8()..],
        (Some(c), Some(before)) if is_alone(c) && is_alone(before) => &s[s.len() - c.len_utf8()..],
        _ => s.graphemes(true).next_back().unwrap_or(""),
    }
}

/// The last of `clusters`; empty if `s` is.
#[cfg(not(feature = "shaping"))]
pub(crate) fn last(s: &str) -> &str {
    // Whether two flag letters belong together depends on those before, so
    // start where the characters that can be part of an emoji do.
    let part = |c| is_emoji_like(c) || is_invisible(c) || is_keycap_base(c) || c == KEYCAP;
    let run = &s[s.trim_end_matches(part).len()..];
    match clusters(run).last() {
        Some((_, last)) => last,
        None => s.char_indices().next_back().map_or("", |(i, _)| &s[i..]),
    }
}

/// Take the last of `clusters` off `s`. False if `s` is empty.
pub(crate) fn pop(s: &mut String) -> bool {
    let end = s.len() - last(s).len();
    let some = end < s.len();
    s.truncate(end);
    some
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(s: &str) -> Vec<&str> {
        clusters(s).map(|(_, c)| c).collect()
    }

    #[test]
    fn emoji_stay_whole_and_text_does_not() {
        let whole = ["😀", "❤️", "👍🏽", "👨‍👩‍👧‍👦", "🏳️‍🌈", "🇷🇸", "1️⃣", "#⃣", "🏴󠁧󠁢󠁥󠁮󠁧󠁿", "🧑🏻‍🤝‍🧑🏿", "©️"];
        for emoji in whole {
            assert_eq!(split(emoji), [emoji]);
            assert!(!is_plain(emoji), "{emoji}");
        }
        let all = whole.concat();
        assert_eq!(split(&all), whole);
        assert_eq!(split("a1č…中"), ["a", "1", "č", "…", "中"]);
        assert_eq!(split("🇷🇸🇷🇸🇷"), ["🇷🇸", "🇷🇸", "🇷"]);
        assert_eq!(split(""), [""; 0]);
        assert!(is_plain("Ünïcödé, кирилица, 123") && is_plain("©"));
    }

    #[cfg(feature = "shaping")]
    #[test]
    fn marks_and_conjuncts_stay_with_their_letter() {
        // Combining accents, Hebrew and Arabic vowels, Thai, and Devanagari
        // vowels and conjuncts.
        let whole = ["e\u{301}", "и\u{306}", "שָׁ", "بِّ", "ที่", "น้ำ", "कि", "क्षि", "স্ত্রী", "\u{1112}\u{1161}\u{11ab}"];
        for s in whole {
            assert_eq!(split(s), [s]);
            assert!(!is_plain(s) && needs_shaping(s), "{s}");
        }
        assert_eq!(split(&whole.concat()), whole);
        assert_eq!(split("سلام"), ["س", "ل", "ا", "م"]);
        assert!(!needs_shaping("“plain” – 中文, かな, 한국어… ≤ 😀👍🏽🇷🇸1️⃣"));
        assert!(needs_shaping("😀 e\u{301}") && needs_shaping("a\u{200f}"));
    }

    #[test]
    fn the_first_and_last_are_the_ends_of_all() {
        for s in [
            "",
            "a",
            "a👍🏽",
            "12",
            "11️⃣",
            "🇷🇸🇷🇸🇷",
            "🇷🇸🇷🇸",
            "x👨‍👩‍👧",
            "👨‍👩‍👧 ",
            "👩\u{200d}",
            "é\u{fe0f}",
            "नमस्ते",
            "a\u{301}b",
            "ab\u{301}",
            "น้ำ1",
        ] {
            assert_eq!(first(s), split(s).first().copied().unwrap_or(""), "{s:?}");
            assert_eq!(last(s), split(s).last().copied().unwrap_or(""), "{s:?}");
        }
    }
}
