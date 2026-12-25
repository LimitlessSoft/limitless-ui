//! What a finger on the screen is doing: a tap, a swipe that scrolls (and
//! keeps going when let go), a drag, or being held still. Only the finger's
//! path is judged here; the runtime decides what is under it.

use std::time::{Duration, Instant};

use crate::base::geometry::Point;
use crate::ui::widgets::Axis;

/// How far (logical pixels) a finger may wander and still be a tap.
const SLOP: f32 = 8.0;
/// A finger held still this long acts like a right-click, or picks up what
/// is under it.
const HOLD: Duration = Duration::from_millis(500);
/// The last stretch of a swipe that sets its speed when let go.
const RECENT: Duration = Duration::from_millis(100);
/// Slower than this (logical pixels a second), scrolling stops.
const SLOWEST: f32 = 30.0;
/// How quickly let-go scrolling slows down: by e every 1/`FRICTION` seconds.
const FRICTION: f32 = 2.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Mode {
    /// Not moved far yet: may still become anything.
    Waiting,
    Scroll(Axis),
    /// Acts as the mouse with its button held.
    Drag,
    /// Nothing more to do until it is lifted.
    Done,
}

/// What a move of the finger means.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Move {
    Nothing,
    /// It just moved too far for a tap: this way, by this much since it
    /// came down. Answer with `set_mode`.
    Swipe(Axis, f32),
    /// Scroll by this much more.
    Scroll(Axis, f32),
    Drag,
}

/// What lifting the finger means.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Lift {
    Nothing,
    Tap,
    /// Let go while scrolling at this speed (logical pixels a second).
    Fling(Axis, f32),
    /// The end of a drag.
    Drop,
}

/// One finger, from touching the screen until it is lifted.
pub(crate) struct Touch {
    pub(crate) id: u64,
    pub(crate) start: Point,
    last: Point,
    began: Instant,
    mode: Mode,
    /// False if the finger came down to stop scrolling: then it doesn't tap.
    taps: bool,
    /// Where it was lately, oldest first.
    trail: Vec<(Instant, Point)>,
}

impl Touch {
    pub(crate) fn new(id: u64, at: Point, now: Instant, taps: bool) -> Self {
        Touch { id, start: at, last: at, began: now, mode: Mode::Waiting, taps, trail: vec![(now, at)] }
    }

    pub(crate) fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
    }

    pub(crate) fn moved(&mut self, at: Point, now: Instant) -> Move {
        let from = std::mem::replace(&mut self.last, at);
        self.trail.retain(|(t, _)| now.duration_since(*t) <= RECENT);
        self.trail.push((now, at));
        match self.mode {
            Mode::Waiting => {
                let (dx, dy) = (at.x - self.start.x, at.y - self.start.y);
                if dx.hypot(dy) <= SLOP {
                    Move::Nothing
                } else if dx.abs() > dy.abs() {
                    Move::Swipe(Axis::Horizontal, dx)
                } else {
                    Move::Swipe(Axis::Vertical, dy)
                }
            }
            Mode::Scroll(axis) => Move::Scroll(axis, along(axis, at) - along(axis, from)),
            Mode::Drag => Move::Drag,
            Mode::Done => Move::Nothing,
        }
    }

    pub(crate) fn lifted(&self, now: Instant) -> Lift {
        match self.mode {
            Mode::Waiting if self.taps => Lift::Tap,
            Mode::Waiting | Mode::Done => Lift::Nothing,
            Mode::Drag => Lift::Drop,
            Mode::Scroll(axis) => {
                let mut recent = self.trail.iter().filter(|(t, _)| now.duration_since(*t) <= RECENT);
                let Some((since, from)) = recent.next() else { return Lift::Nothing };
                let seconds = now.duration_since(*since).as_secs_f32();
                let speed = (along(axis, self.last) - along(axis, *from)) / seconds.max(0.001);
                if speed.abs() < SLOWEST {
                    Lift::Nothing
                } else {
                    Lift::Fling(axis, speed)
                }
            }
        }
    }

    /// When the finger will have been still long enough to count as held,
    /// if it can.
    pub(crate) fn hold_due(&self) -> Option<Instant> {
        (self.mode == Mode::Waiting && self.taps).then(|| self.began + HOLD)
    }
}

fn along(axis: Axis, p: Point) -> f32 {
    match axis {
        Axis::Horizontal => p.x,
        Axis::Vertical => p.y,
    }
}

/// Scrolling that goes on, slowing down, after the finger let go.
pub(crate) struct Fling {
    /// Where the finger came down: what is there scrolls.
    pub(crate) at: Point,
    pub(crate) axis: Axis,
    speed: f32,
    last: Instant,
}

impl Fling {
    pub(crate) fn new(at: Point, axis: Axis, speed: f32, now: Instant) -> Self {
        Fling { at, axis, speed, last: now }
    }

    /// How far to scroll since the last step.
    pub(crate) fn step(&mut self, now: Instant) -> f32 {
        // After a long pause (a slow frame), don't leap.
        let dt = now.duration_since(self.last).as_secs_f32().clamp(0.001, 0.05);
        self.last = now;
        let by = self.speed * dt;
        self.speed *= (-FRICTION * dt).exp();
        by
    }

    pub(crate) fn done(&self) -> bool {
        self.speed.abs() < SLOWEST
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn a_wobbly_finger_still_taps() {
        let t0 = Instant::now();
        let mut touch = Touch::new(1, Point::new(10.0, 10.0), t0, true);
        assert_eq!(touch.moved(Point::new(14.0, 13.0), t0 + ms(20)), Move::Nothing);
        assert_eq!(touch.lifted(t0 + ms(80)), Lift::Tap);
    }

    #[test]
    fn stopping_a_fling_does_not_tap() {
        let t0 = Instant::now();
        let touch = Touch::new(1, Point::ZERO, t0, false);
        assert_eq!(touch.hold_due(), None);
        assert_eq!(touch.lifted(t0 + ms(50)), Lift::Nothing);
    }

    #[test]
    fn a_swipe_scrolls_by_exactly_what_the_finger_moved() {
        let t0 = Instant::now();
        let mut touch = Touch::new(1, Point::new(50.0, 200.0), t0, true);
        assert_eq!(touch.moved(Point::new(52.0, 180.0), t0 + ms(10)), Move::Swipe(Axis::Vertical, -20.0));
        touch.set_mode(Mode::Scroll(Axis::Vertical));
        assert_eq!(touch.hold_due(), None);
        assert_eq!(touch.moved(Point::new(90.0, 150.0), t0 + ms(20)), Move::Scroll(Axis::Vertical, -30.0));
        // 50 pixels in 25 ms.
        let Lift::Fling(Axis::Vertical, speed) = touch.lifted(t0 + ms(25)) else { panic!("keeps going") };
        assert!((speed + 2000.0).abs() < 1.0, "{speed}");
    }

    #[test]
    fn a_swipe_that_stops_before_lifting_stays_put() {
        let t0 = Instant::now();
        let mut touch = Touch::new(1, Point::ZERO, t0, true);
        touch.moved(Point::new(0.0, 50.0), t0 + ms(10));
        touch.set_mode(Mode::Scroll(Axis::Vertical));
        assert_eq!(touch.lifted(t0 + ms(400)), Lift::Nothing);
    }

    #[test]
    fn a_fling_slows_down_and_ends() {
        let t0 = Instant::now();
        let mut fling = Fling::new(Point::ZERO, Axis::Vertical, 1000.0, t0);
        let (mut now, mut total, mut last) = (t0, 0.0, f32::INFINITY);
        while !fling.done() {
            now += ms(16);
            let by = fling.step(now);
            assert!(by > 0.0 && by < last);
            last = by;
            total += by;
            assert!(now < t0 + ms(10_000), "never ends");
        }
        assert!((350.0..450.0).contains(&total), "{total}");
    }
}
