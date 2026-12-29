//! Joining the parts of an emoji the way Apple's fonts describe it: in a
//! `morx` table, where others have `GSUB`. Its subtables run one after the
//! other over the glyphs; most of them are state machines.
//!
//! <https://developer.apple.com/fonts/TrueType-Reference-Manual/RM06/Chap6morx.html>

use ttf_parser::morx::{ContextualSubtable, LigatureSubtable, SubtableKind, Table};
use ttf_parser::GlyphId;

/// Takes the place of a glyph that became part of the one before it, until
/// all subtables have run.
const DELETED: GlyphId = GlyphId(0xffff);

// The classes and entry flags every state machine has.
const END_OF_TEXT: u16 = 0;
const OUT_OF_BOUNDS: u16 = 1;
/// Stay at this glyph.
const DONT_ADVANCE: u16 = 0x4000;
/// Remember this glyph: as the marked one, or as part of a ligature.
const REMEMBER: u16 = 0x8000;
/// The remembered glyphs make a ligature.
const LIGATE: u16 = 0x2000;
/// "No substitution" in a contextual entry.
const NONE: u16 = 0xffff;

// What a ligature action holds besides the offset of its component.
const LAST: u32 = 0x8000_0000;
const STORE: u32 = 0x4000_0000;

/// Apply what `table` does by default to `glyphs`.
pub(super) fn apply(table: &Table, glyphs: &mut Vec<GlyphId>) {
    for chain in table.chains {
        for subtable in chain.subtables {
            let sideways = !subtable.coverage.is_vertical() || subtable.coverage.is_all_directions();
            if subtable.feature_flags & chain.default_flags == 0 || !sideways {
                continue;
            }
            let backwards = subtable.coverage.is_backwards();
            if backwards {
                glyphs.reverse();
            }
            match &subtable.kind {
                SubtableKind::NonContextual(lookup) => {
                    for glyph in glyphs.iter_mut() {
                        *glyph = lookup.value(*glyph).map_or(*glyph, GlyphId);
                    }
                }
                SubtableKind::Contextual(table) => substitute(table, glyphs),
                SubtableKind::Ligature(table) => ligate(table, glyphs),
                // Neither makes one glyph of several.
                SubtableKind::Rearrangement(_) | SubtableKind::Insertion(_) => {}
            }
            if backwards {
                glyphs.reverse();
            }
        }
    }
    glyphs.retain(|g| *g != DELETED);
}

/// Run a state machine over `count` glyphs. `step` is given the state and
/// where it is (`count` at the end of the text), does what the entry there
/// says, and returns the next state and the entry's flags.
fn run(count: usize, mut step: impl FnMut(u16, usize) -> Option<(u16, u16)>) {
    let (mut state, mut at) = (0, 0);
    // A broken font could stay at a glyph forever.
    for _ in 0..count * 8 + 8 {
        let Some((next, flags)) = step(state, at) else { return };
        state = next;
        if flags & DONT_ADVANCE == 0 {
            if at >= count {
                return;
            }
            at += 1;
        }
    }
}

/// Replace glyphs depending on those around them.
fn substitute(table: &ContextualSubtable, glyphs: &mut [GlyphId]) {
    let mut marked = None;
    run(glyphs.len(), |state, at| {
        let class = glyphs.get(at).map_or(END_OF_TEXT, |g| table.state.class(*g).unwrap_or(OUT_OF_BOUNDS));
        let entry = table.state.entry(state, class)?;
        let here = (at < glyphs.len()).then_some(at);
        for (index, place) in [(entry.extra.mark_index, marked), (entry.extra.current_index, here)] {
            let Some(place) = place.filter(|_| index != NONE) else { continue };
            let new = table.lookup(u32::from(index)).and_then(|lookup| lookup.value(glyphs[place]));
            glyphs[place] = new.map_or(glyphs[place], GlyphId);
        }
        if entry.flags & REMEMBER != 0 {
            marked = here;
        }
        Some((entry.new_state, entry.flags))
    });
}

/// Make one glyph of several.
fn ligate(table: &LigatureSubtable, glyphs: &mut [GlyphId]) {
    // Where the glyphs are that may become one.
    let mut parts: Vec<usize> = Vec::new();
    run(glyphs.len(), |state, at| {
        let class = glyphs.get(at).map_or(END_OF_TEXT, |g| table.state.class(*g).unwrap_or(OUT_OF_BOUNDS));
        let entry = table.state.entry(state, class)?;
        // Not twice, if it stayed here.
        if entry.flags & REMEMBER != 0 && at < glyphs.len() && parts.last() != Some(&at) {
            parts.push(at);
        }
        if entry.flags & LIGATE != 0 {
            join(table, u32::from(entry.extra), glyphs, &mut parts);
        }
        Some((entry.new_state, entry.flags))
    });
}

/// Do the ligature actions from number `action` on: each takes one of
/// `parts`, last one first, and adds to the number of the ligature.
fn join(table: &LigatureSubtable, mut action: u32, glyphs: &mut [GlyphId], parts: &mut Vec<usize>) {
    let mut ligature = 0;
    for i in (0..parts.len()).rev() {
        let Some(what) = table.ligature_actions.get(action) else { return };
        // The low 30 bits, signed.
        let offset = (what << 2) as i32 >> 2;
        let component = u32::try_from(i32::from(glyphs[parts[i]].0) + offset).ok();
        let Some(component) = component.and_then(|c| table.components.get(c)) else { return };
        ligature += u32::from(component);
        if what & (LAST | STORE) != 0 {
            let Some(glyph) = table.ligatures.get(ligature) else { return };
            glyphs[parts[i]] = glyph;
            for part in parts.drain(i + 1..) {
                glyphs[part] = DELETED;
            }
        }
        if what & LAST != 0 {
            // The ligature may be part of a longer one.
            parts.truncate(i + 1);
            return;
        }
        action += 1;
    }
    parts.clear();
}
