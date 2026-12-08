//! Animation support. The runtime only redraws when something happens, so an
//! animating widget calls `request_frame()` from `layout` or `paint`; the
//! runtime then draws another frame right after the current one.

use std::cell::Cell;

thread_local! {
    static FRAME_REQUESTED: Cell<bool> = const { Cell::new(false) };
}

/// Ask for another frame after this one (call every frame while animating).
pub fn request_frame() {
    FRAME_REQUESTED.with(|f| f.set(true));
}

/// Whether a frame was requested since the last call; clears the request.
pub(crate) fn take_frame_request() -> bool {
    FRAME_REQUESTED.with(|f| f.replace(false))
}

/// Ease-out cubic: fast start, gentle stop. `t` and the result are 0..=1.
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}
