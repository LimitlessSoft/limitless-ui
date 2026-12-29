//! Emoji made of several characters: with a skin tone, joined into a family,
//! flags, keycaps. They look like one character, so the caret must not stop
//! inside them and a line must not break there.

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
fn is_flag_letter(c: char) -> bool {
    matches!(c, '\u{1f1e6}'..='\u{1f1ff}')
}

fn is_keycap_base(c: char) -> bool {
    matches!(c, '0'..='9' | '#' | '*')
}

/// Whether nothing in `s` can be part of an emoji. Quick, for the texts that
/// are plain.
pub(crate) fn is_plain(s: &str) -> bool {
    // Every emoji has a character past U+2000 (© and ® have the one that
    // asks for the colorful form), whose first byte is 0xE2 or more.
    s.bytes().all(|b| b < 0xe2)
}

/// Length in bytes of what `s` starts with: an emoji, or else a character.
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

/// What `s` is made of, each with where it starts: every emoji whole, and
/// everything else character by character.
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
        assert_eq!(split("a1č…中\u{301}"), ["a", "1", "č", "…", "中", "\u{301}"]);
        assert_eq!(split("🇷🇸🇷🇸🇷"), ["🇷🇸", "🇷🇸", "🇷"]);
        assert_eq!(split(""), [""; 0]);
        assert!(is_plain("Ünïcödé, кирилица, 123") && is_plain("©"));
    }

    #[test]
    fn the_first_and_last_are_the_ends_of_all() {
        for s in ["", "a", "a👍🏽", "12", "11️⃣", "🇷🇸🇷🇸🇷", "🇷🇸🇷🇸", "x👨‍👩‍👧", "👨‍👩‍👧 ", "👩\u{200d}", "é\u{fe0f}"]
        {
            assert_eq!(first(s), split(s).first().copied().unwrap_or(""), "{s:?}");
            assert_eq!(last(s), split(s).last().copied().unwrap_or(""), "{s:?}");
        }
    }
}
