//! Shared helpers for the benchmarks.
#![allow(dead_code)]

use limitless_ui::prelude::*;

/// Full HD, the frame size most benchmarks draw into.
pub const W: usize = 1920;
pub const H: usize = 1080;

/// The font committed in tests/fonts/, so every machine measures the same glyphs.
const FONT: &[u8] = include_bytes!("../../tests/fonts/DejaVuSans.ttf");

pub fn font() -> Text {
    Text::from_bytes(font_bytes()).expect("tests/fonts/DejaVuSans.ttf is a valid font")
}

pub fn font_bytes() -> Vec<u8> {
    FONT.to_vec()
}

pub fn buffer(w: usize, h: usize) -> Vec<u32> {
    vec![0u32; w * h]
}

/// Lay `root` out in a `w` x `h` area at 0,0.
pub fn lay_out(root: &dyn Widget, text: &Text, w: usize, h: usize) -> Size {
    root.layout(
        text,
        Point::ZERO,
        Constraints::loose(Size::new(w as f32, h as f32)),
    )
}

/// Lay `root` out and paint it into `buf` (`w` x `h`, scale 1).
pub fn frame(root: &dyn Widget, text: &Text, buf: &mut [u32], w: usize, h: usize) {
    lay_out(root, text, w, h);
    let mut canvas = Canvas::new(buf, w, h, 1.0, text);
    canvas.clear(Color::rgb(0xffffff));
    root.paint(&mut canvas, &Input::default());
}

/// Deterministic pseudo-random numbers (no extra dependency, same on every run).
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }

    /// Next value in 0..1.
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next()
    }
}

pub const LOREM: &str = "The quick brown fox jumps over the lazy dog. \
Pack my box with five dozen liquor jugs. Sphinx of black quartz, judge my vow. \
How vexingly quick daft zebras jump! 0123456789 (){}[]<>+-*/=";
