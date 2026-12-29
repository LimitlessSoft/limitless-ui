#!/usr/bin/env python3
"""Makes NotoColorEmoji-apple.ttf: the flag of NotoColorEmoji-pictures.ttf the way
Apple's emoji font has its emoji (pictures in `sbix`, joined by `morx`), since
Apple's own can't be in this repo. Needs fontTools.

The letters R and S become the Serbian flag in three steps, one for each kind of
subtable that font uses: S after R becomes HALF, R and HALF become JOINED, and
that becomes FLAG."""

import os
from struct import pack

from fontTools.ttLib import TTFont, newTable
from fontTools.ttLib.tables.DefaultTable import DefaultTable
from fontTools.ttLib.tables.sbixGlyph import Glyph
from fontTools.ttLib.tables.sbixStrike import Strike

here = os.path.dirname(os.path.abspath(__file__))
font = TTFont(os.path.join(here, "NotoColorEmoji-pictures.ttf"))
R, S = font.getGlyphID("u1F1F7"), font.getGlyphID("u1F1F8")
JOINED, FLAG, HALF = 3, 4, 5
NONE = 0xFFFF


def u16(*values):
    return pack(f">{len(values)}H", *values)


def u32(*values):
    return pack(f">{len(values)}I", *values)


def lookup(values):
    """A lookup table from glyphs to values (format 6)."""
    pairs = b"".join(u16(glyph, value) for glyph, value in sorted(values.items()))
    return u16(6, 4, len(values), 0, 0, 0) + pairs + u16(NONE, NONE)


def machine(second, entries, *more):
    """A state machine that uses entry 1 at an R, entry 2 at a `second` right
    after one, and entry 0 otherwise; followed by the tables `more`."""
    classes = lookup({R: 4, second: 5})
    states = u16(0, 0, 0, 0, 1, 0) * 2 + u16(0, 0, 0, 0, 1, 2)
    parts = [classes, states, b"".join(entries), *more]
    offsets, at = [], 4 + 4 * len(parts)
    for part in parts:
        assert len(part) % 4 == 0
        offsets.append(at)
        at += len(part)
    return u32(6, *offsets) + b"".join(parts)


contextual = machine(
    S,
    # Next state, flags, what happens to the marked glyph and to this one.
    [u16(0, 0, NONE, NONE), u16(2, 0, NONE, NONE), u16(0, 0, NONE, 0)],
    u32(4) + lookup({S: HALF}),
)
ligature = machine(
    HALF,
    # Next state, flags (0x8000: a component, 0x2000: join them), first action.
    [u16(0, 0, 0), u16(2, 0x8000, 0), u16(0, 0xA000, 0)] + [u16(0)],
    u32(0, 0x80000000),
    # By glyph: what it adds to the number of the ligature.
    u16(0, 0, 0, 0, 0, 1, 0, 0),
    u16(0, JOINED),
)
chain = b""
for kind, body in [(1, contextual), (2, ligature), (4, lookup({JOINED: FLAG}))]:
    chain += u32(12 + len(body), 0x20000000 | kind, 1) + body
morx = DefaultTable("morx")
morx.data = u16(2, 0) + u32(1) + u32(1, 16 + len(chain), 0, 3) + chain

strike = Strike(ppem=109, resolution=72)
for name, picture in font["CBDT"].strikeData[0].items():
    strike.glyphs[name] = Glyph(glyphName=name, graphicType="png ", imageData=picture.imageData)
sbix = newTable("sbix")
sbix.version, sbix.flags, sbix.strikes = 1, 1, {109: strike}

font["morx"], font["sbix"] = morx, sbix
for tag in ("CBDT", "CBLC", "GSUB"):
    del font[tag]
font["head"].modified = font["head"].created
font.recalcTimestamp = False
font.save(os.path.join(here, "NotoColorEmoji-apple.ttf"))
