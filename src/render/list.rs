//! A frame as a list of GPU-ready draw commands, recorded by a `Canvas`
//! instead of rasterizing. The GPU renderer (`render::gpu`, feature `gpu`)
//! draws it; nothing here depends on the GPU library.
//!
//! Shapes the GPU draws itself (rectangles, rounded rectangles and their
//! outlines and shadows, arcs, lines, polylines and dashes, triangles,
//! polygons, chart areas, glyphs and images) become one or a few `Inst`s each, in physical pixels. Paints
//! other than a solid color (gradients, checkers, stripes), polygon
//! corners and the pieces of polylines don't fit an instance: they go into `data`, a per-frame table
//! of four-float rows the shader reads as a texture (`DATA_TEX`), and the
//! instance holds where. What
//! the shader can't draw (closure-drawn icons) is rasterized once on the
//! CPU into a small premultiplied RGBA texture, cached by a key that
//! changes whenever the drawing would.

use std::collections::HashMap;

use crate::render::text::GlyphRef;

/// Size of the glyph atlas texture (square, one byte per pixel).
pub(crate) const ATLAS: u32 = 2048;

/// What an instance draws. Matches `kind` in `gpu/shader.wgsl`.
pub(crate) mod kind {
    pub const RECT: u32 = 0;
    pub const STROKE: u32 = 1;
    pub const ARC: u32 = 2;
    pub const LINE: u32 = 3;
    pub const TRIANGLE: u32 = 4;
    pub const IMAGE: u32 = 5;
    pub const MASK: u32 = 6;
    pub const GLYPH: u32 = 7;
    pub const AREA: u32 = 8;
    pub const POLYGON: u32 = 9;
    pub const SHADOW: u32 = 10;
    pub const SIDES: u32 = 11;
    pub const PIECES: u32 = 12;
}

/// The texture key of the data table. Masks and images have odd keys,
/// so this even one never collides.
pub(crate) const DATA_TEX: TexKey = 2;

/// Width of the data texture, in rows of `data` (16 bytes each).
pub(crate) const DATA_WIDTH: u32 = 1024;
/// Most rows of `data` one frame can hold (a 1024 x 2048 texture, which
/// every GPU supports); past that, shapes fall back to masks.
pub(crate) const DATA_MAX: usize = DATA_WIDTH as usize * 2048;

/// One shape for the GPU: a quad over `rect` whose fragments compute
/// coverage the same way the CPU rasterizer does. Physical pixels.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Inst {
    /// The quad to cover: x0, y0, x1, y1.
    pub rect: [f32; 4],
    /// Straight (not premultiplied) RGBA, 0..=1, opacity already applied.
    pub color: [f32; 4],
    /// Shape parameters; see the shader for each kind.
    pub p: [f32; 4],
    pub q: [f32; 4],
    pub r: [f32; 4],
    /// kind, then per-kind integers.
    pub k: [u32; 4],
}

/// Which texture a command samples, besides the glyph atlas.
pub(crate) type TexKey = u64;

pub(crate) struct Cmd {
    pub inst: Inst,
    /// 0: none (or only the atlas).
    pub tex: TexKey,
    /// Scissor: x0, y0, x1, y1 in physical pixels, not empty.
    pub clip: (u32, u32, u32, u32),
}

/// A glyph's place in the atlas: x, y, width, height.
pub(crate) type Slot = (u32, u32, u32, u32);

/// RGBA8 premultiplied pixels for a new texture.
pub(crate) struct Upload {
    pub key: TexKey,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Default)]
pub struct DisplayList {
    pub(crate) cmds: Vec<Cmd>,
    /// Glyphs in the atlas, by pixel size (`None`: empty glyph).
    pub(crate) glyphs: HashMap<(GlyphRef, u32), Option<Slot>>,
    /// Atlas shelf packing: where the current shelf is and how tall.
    shelf: (u32, u32, u32),
    /// Glyph coverage to copy into the atlas before drawing: slot, bytes.
    pub(crate) glyph_uploads: Vec<(Slot, Vec<u8>)>,
    /// The atlas ran out of room this frame; the renderer clears it and
    /// records the frame again.
    pub(crate) atlas_full: bool,
    /// Textures the renderer has (or will have after `uploads`), with the
    /// frame they were last used in.
    /// Texture key -> (last frame used, bytes).
    pub(crate) textures: HashMap<TexKey, (u64, u64)>,
    pub(crate) uploads: Vec<Upload>,
    /// Frame counter, for evicting unused textures and closure masks.
    pub(crate) frame: u64,
    /// Paints and polygon corners for this frame's instances, which refer
    /// to them by index; see `Canvas::gpu_paint` and the shader.
    pub(crate) data: Vec<[f32; 4]>,
}

impl DisplayList {
    pub(crate) fn begin(&mut self) {
        self.cmds.clear();
        self.data.clear();
        self.frame += 1;
    }

    /// Append `rows` to `data` and return the index of the first, or
    /// `None` when the frame's table is full.
    pub(crate) fn push_data(&mut self, rows: impl ExactSizeIterator<Item = [f32; 4]>) -> Option<u32> {
        let at = self.data.len();
        if at + rows.len() > DATA_MAX {
            return None;
        }
        self.data.extend(rows);
        Some(at as u32)
    }

    /// Forget every glyph (the atlas is cleared).
    pub(crate) fn reset_atlas(&mut self) {
        self.glyphs.clear();
        self.shelf = (0, 0, 0);
        self.glyph_uploads.clear();
        self.atlas_full = false;
    }

    /// Room for a `w` x `h` glyph, with a pixel of padding.
    pub(crate) fn alloc_glyph(&mut self, w: u32, h: u32) -> Option<Slot> {
        let (mut x, mut y, mut sh) = self.shelf;
        if x + w + 1 > ATLAS {
            x = 0;
            y += sh + 1;
            sh = 0;
        }
        if y + h + 1 > ATLAS || w + 1 > ATLAS {
            self.atlas_full = true;
            return None;
        }
        self.shelf = (x + w + 1, y, sh.max(h));
        Some((x, y, w, h))
    }

    /// Whether texture `key` exists; marks it used this frame.
    pub(crate) fn has_texture(&mut self, key: TexKey) -> bool {
        match self.textures.get_mut(&key) {
            Some((used, _)) => {
                *used = self.frame;
                true
            }
            None => false,
        }
    }

    pub(crate) fn add_texture(&mut self, upload: Upload) {
        let bytes = upload.width as u64 * upload.height as u64 * 4;
        self.textures.insert(upload.key, (self.frame, bytes));
        self.uploads.push(upload);
    }

    /// Textures to free, removed from the list: those not used for
    /// `frames` frames, then the least recently used (but not used this
    /// frame) until the rest fit in `budget` bytes. Content that changes
    /// every frame thus can't pile up textures.
    pub(crate) fn evict(&mut self, frames: u64, budget: u64) -> Vec<TexKey> {
        let now = self.frame;
        let mut old: Vec<TexKey> =
            self.textures.iter().filter(|(_, &(u, _))| now - u > frames).map(|(&k, _)| k).collect();
        for k in &old {
            self.textures.remove(k);
        }
        let mut total: u64 = self.textures.values().map(|&(_, b)| b).sum();
        if total > budget {
            let mut by_age: Vec<(u64, u64, TexKey)> =
                self.textures.iter().filter(|(_, &(u, _))| u < now).map(|(&k, &(u, b))| (u, b, k)).collect();
            by_age.sort_unstable();
            for (_, bytes, k) in by_age {
                if total <= budget {
                    break;
                }
                self.textures.remove(&k);
                total -= bytes;
                old.push(k);
            }
        }
        old
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atlas_packs_shelves_and_reports_full() {
        let mut l = DisplayList::default();
        assert_eq!(l.alloc_glyph(10, 20), Some((0, 0, 10, 20)));
        assert_eq!(l.alloc_glyph(5, 8), Some((11, 0, 5, 8)));
        assert_eq!(l.alloc_glyph(ATLAS - 1, 4), Some((0, 21, ATLAS - 1, 4)));
        assert_eq!(l.alloc_glyph(10, ATLAS), None);
        assert!(l.atlas_full);
    }

    #[test]
    fn eviction_keeps_textures_within_budget() {
        let mut l = DisplayList::default();
        let up = |key| Upload { key, width: 10, height: 10, rgba: vec![0; 400] };
        for key in 1..=5 {
            l.begin();
            l.add_texture(up(key));
        }
        // 5 x 400 bytes; a 1000 byte budget keeps the newest two, and
        // never the one used this frame.
        let mut gone = l.evict(600, 1000);
        gone.sort();
        assert_eq!(gone, vec![1, 2, 3]);
        assert!(l.has_texture(5) && l.has_texture(4));
        // Unused for too long: freed whatever the budget.
        for _ in 0..3 {
            l.begin();
        }
        assert_eq!(l.evict(2, u64::MAX).len(), 2);
    }
}
