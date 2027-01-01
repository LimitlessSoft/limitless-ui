//! Putting a font file together from its tables, where the system hands out
//! those and not the file.

/// The TrueType or OpenType file with these tables, each with its tag.
/// Without checksums, which nobody here checks.
pub(crate) fn file(mut tables: Vec<(u32, Vec<u8>)>) -> Vec<u8> {
    const CFF: [u32; 2] = [u32::from_be_bytes(*b"CFF "), u32::from_be_bytes(*b"CFF2")];
    tables.sort_by_key(|(tag, _)| *tag);
    let postscript = tables.iter().any(|(tag, _)| CFF.contains(tag));
    let version = if postscript { *b"OTTO" } else { [0, 1, 0, 0] };
    let count = tables.len() as u16;
    let power = count.checked_ilog2().unwrap_or(0) as u16;
    let range = 16u16 << power;

    let head = 12 + 16 * tables.len();
    let size = tables.iter().map(|(_, data)| data.len().next_multiple_of(4)).sum::<usize>();
    let mut out = Vec::with_capacity(head + size);
    out.extend(version);
    for n in [count, range, power, (16 * count).wrapping_sub(range)] {
        out.extend(n.to_be_bytes());
    }
    let mut at = head;
    for (tag, data) in &tables {
        for n in [*tag, 0, at as u32, data.len() as u32] {
            out.extend(n.to_be_bytes());
        }
        at += data.len().next_multiple_of(4);
    }
    for (_, data) in &tables {
        out.extend(data);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::text::Text;

    #[test]
    fn a_font_survives_being_taken_apart() {
        let original = include_bytes!("../../tests/fonts/DejaVuSans.ttf");
        let u32_at = |at: usize| u32::from_be_bytes(original[at..at + 4].try_into().unwrap());
        let count = usize::from(u16::from_be_bytes([original[4], original[5]]));
        let mut tables: Vec<(u32, Vec<u8>)> = (0..count)
            .map(|i| 12 + 16 * i)
            .map(|at| {
                let (from, len) = (u32_at(at + 8) as usize, u32_at(at + 12) as usize);
                (u32_at(at), original[from..from + len].to_vec())
            })
            .collect();
        tables.reverse(); // in no particular order

        let rebuilt = file(tables);
        assert_eq!(rebuilt[..12], original[..12], "the same header");
        let (a, b) = (Text::from_bytes(original.to_vec()).unwrap(), Text::from_bytes(rebuilt).unwrap());
        for c in "Ag€č".chars() {
            assert!(!a.glyph(c, 30.0).coverage.is_empty());
            assert_eq!(a.glyph(c, 30.0).coverage, b.glyph(c, 30.0).coverage, "{c}");
        }
        assert_eq!(a.measure("Hello", 20.0).w, b.measure("Hello", 20.0).w);
    }
}
