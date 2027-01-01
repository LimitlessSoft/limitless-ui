//! Animation support. The runtime only redraws when something happens, so an
//! animating widget calls `request_frame()` from `layout` or `paint`; the
//! runtime then draws another frame right after the current one.

use std::cell::Cell;
use std::time::{Duration, Instant};

thread_local! {
    static FRAME_REQUESTED: Cell<bool> = const { Cell::new(false) };
    /// The soonest frame wanted later.
    static FRAME_AT: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Ask for another frame after this one (call every frame while animating).
pub fn request_frame() {
    FRAME_REQUESTED.with(|f| f.set(true));
}

/// Whether a frame was requested since the last call; clears the request.
pub(crate) fn take_frame_request() -> bool {
    FRAME_REQUESTED.with(|f| f.replace(false))
}

/// Ask for another frame at `at`, for what changes once in a while. Call it
/// every frame, as `request_frame`.
pub(crate) fn request_frame_at(at: Instant) {
    FRAME_AT.with(|f| f.set(Some(f.get().map_or(at, |old| old.min(at)))));
}

/// The soonest frame asked for with `request_frame_at` since the last call.
pub(crate) fn take_frame_at() -> Option<Instant> {
    FRAME_AT.with(Cell::take)
}

/// Ease-out cubic: fast start, gentle stop. `t` and the result are 0..=1.
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

thread_local! {
    /// The time the frame being drawn is drawn at; `None` between frames.
    static FRAME_TIME: Cell<Option<Instant>> = const { Cell::new(None) };
    static FRAMES: Cell<u64> = const { Cell::new(0) };
}

/// How many frames have been drawn so far, all windows together. Sample it
/// twice to get frames per second.
pub fn frames_drawn() -> u64 {
    FRAMES.with(|f| f.get())
}

/// The current time for animations. While a frame is drawn it stays fixed
/// at the frame's start, so painting twice (as partial redraws do) draws
/// the same picture; between frames it is the real time.
pub fn now() -> Instant {
    FRAME_TIME.with(|t| t.get()).unwrap_or_else(Instant::now)
}

/// Fix `now()` at `at` until `end_frame`.
pub(crate) fn begin_frame(at: Instant) {
    FRAME_TIME.with(|t| t.set(Some(at)));
    FRAMES.with(|f| f.set(f.get() + 1));
}

pub(crate) fn end_frame() {
    FRAME_TIME.with(|t| t.set(None));
}

/// `Instant::elapsed`, measured to `now()`.
pub trait FrameClock {
    fn frame_elapsed(&self) -> Duration;
}

impl FrameClock for Instant {
    fn frame_elapsed(&self) -> Duration {
        now().saturating_duration_since(*self)
    }
}
