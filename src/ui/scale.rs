//! UI scale: one factor that makes everything bigger or smaller.
//!
//! Widgets lay out and draw in logical pixels. The runtime multiplies the
//! OS scale factor (HiDPI) by this one, so at 1.5 every size, font, radius,
//! gap and icon is drawn 1.5x larger, and the window holds less logical space.
//!
//! Users can change it with Ctrl+Plus / Ctrl+Minus / Ctrl+0 (on macOS with
//! Command) or Ctrl+wheel,
//! and by pinching with two fingers.

use std::cell::Cell;

/// Smallest and largest allowed scale.
pub const MIN: f32 = 0.25;
pub const MAX: f32 = 5.0;

/// The steps `zoom_in` / `zoom_out` move between.
const STEPS: &[f32] = &[0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0, 5.0];

thread_local! {
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
}

/// The UI scale in use (1.0 = normal size).
pub fn scale() -> f32 {
    SCALE.with(Cell::get)
}

/// Scale everything by `factor` (clamped to `MIN..=MAX`). Windows repaint
/// after the current event; call it before `run` to start with it (windows
/// then also open `factor` times larger).
pub fn set_scale(factor: f32) {
    let factor = if factor.is_finite() { factor.clamp(MIN, MAX) } else { 1.0 };
    SCALE.with(|s| s.set(factor));
}

/// Go to the next larger step.
pub fn zoom_in() {
    let s = scale();
    set_scale(STEPS.iter().copied().find(|&x| x > s + 0.001).unwrap_or(MAX));
}

/// Go to the next smaller step.
pub fn zoom_out() {
    let s = scale();
    set_scale(STEPS.iter().rev().copied().find(|&x| x < s - 0.001).unwrap_or(MIN));
}

/// Back to 1.0.
pub fn reset_zoom() {
    set_scale(1.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_and_clamping() {
        reset_zoom();
        zoom_in();
        assert_eq!(scale(), 1.1);
        zoom_out();
        zoom_out();
        assert_eq!(scale(), 0.9);
        set_scale(1.05);
        zoom_in();
        assert_eq!(scale(), 1.1);
        set_scale(100.0);
        assert_eq!(scale(), MAX);
        zoom_in();
        assert_eq!(scale(), MAX);
        set_scale(f32::NAN);
        assert_eq!(scale(), 1.0);
    }
}
