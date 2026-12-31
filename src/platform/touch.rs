//! What a finger on the screen is doing: a tap, a swipe that scrolls (and
//! keeps going when let go), a drag, or being held still; and two fingers
//! pinching. Only the fingers' paths are judged here; the runtime decides
//! what is under them.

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
/// How far in (logical pixels) a swipe that goes back starts at most, and how
/// far it must go.
pub(crate) const BACK_EDGE: f32 = 24.0;
const BACK_DISTANCE: f32 = 60.0;

/// How much two fingers must move apart or together, relative to where they
/// came down, to be pinching rather than resting.
const PINCH_SLOP: f32 = 0.05;
/// The UI scales a pinch can reach: smaller and larger ones are hard to get
/// back from with fingers.
const PINCH_MIN: f32 = 0.5;
const PINCH_MAX: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Mode {
    /// Not moved far yet: may still become anything.
    Waiting,
    Scroll(Axis),
    /// Acts as the mouse with its button held.
    Drag,
    /// Swiping in from the left edge, to go back.
    Back,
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
    /// Go back a page.
    Back,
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
            Mode::Back | Mode::Done => Move::Nothing,
        }
    }

    pub(crate) fn lifted(&self, now: Instant) -> Lift {
        match self.mode {
            Mode::Waiting if self.taps => Lift::Tap,
            Mode::Waiting | Mode::Done => Lift::Nothing,
            Mode::Drag => Lift::Drop,
            Mode::Back if self.last.x - self.start.x >= BACK_DISTANCE => Lift::Back,
            Mode::Back => Lift::Nothing,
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

/// All fingers on the screen, to spot two of them pinching. In physical
/// pixels: the logical ones change with the UI scale a pinch sets.
#[derive(Default)]
pub(crate) struct Fingers {
    down: Vec<(u64, (f32, f32))>,
    pinch: Option<Pinch>,
}

struct Pinch {
    fingers: (u64, u64),
    /// How far apart they were when they started to pinch, and the UI scale
    /// then.
    apart: f32,
    scale: f32,
    /// They moved enough to count.
    zooming: bool,
}

impl Fingers {
    /// A finger came down. Returns whether that starts a pinch, which it
    /// does as the second one if they `may_pinch`. `scale`: the UI scale now.
    pub(crate) fn pressed(&mut self, id: u64, at: (f32, f32), scale: f32, may_pinch: bool) -> bool {
        self.lifted(id); // in case its end was never reported
        self.down.push((id, at));
        let [(a, _), (b, _)] = self.down[..] else { return false };
        if may_pinch {
            self.pinch = Some(Pinch { fingers: (a, b), apart: self.apart(a, b), scale, zooming: false });
        }
        may_pinch
    }

    /// A finger moved. Returns the UI scale the pinch it is part of asks for.
    pub(crate) fn moved(&mut self, id: u64, at: (f32, f32)) -> Option<f32> {
        self.down.iter_mut().find(|(i, _)| *i == id)?.1 = at;
        let (a, b) = self.pinch.as_ref().map(|p| p.fingers).filter(|(a, b)| id == *a || id == *b)?;
        let apart = self.apart(a, b);
        let pinch = self.pinch.as_mut()?;
        if !pinch.zooming {
            if (apart / pinch.apart - 1.0).abs() < PINCH_SLOP {
                return None;
            }
            // Go on from here, so it doesn't jump.
            pinch.zooming = true;
            pinch.apart = apart;
        }
        Some(pinched(pinch.scale, apart / pinch.apart))
    }

    pub(crate) fn lifted(&mut self, id: u64) {
        self.down.retain(|(i, _)| *i != id);
        self.pinch.take_if(|p| p.fingers.0 == id || p.fingers.1 == id);
    }

    pub(crate) fn pinching(&self) -> bool {
        self.pinch.is_some()
    }

    fn apart(&self, a: u64, b: u64) -> f32 {
        let at = |id| self.down.iter().find(|(i, _)| *i == id).map_or((0.0, 0.0), |f| f.1);
        let (a, b) = (at(a), at(b));
        (a.0 - b.0).hypot(a.1 - b.1).max(1.0)
    }
}

/// The UI scale a pinch asks for that started at `scale` and moved the
/// fingers `factor` times as far apart.
fn pinched(scale: f32, factor: f32) -> f32 {
    // It may have been set out of these bounds: then leave it there.
    let wanted = (scale * factor).clamp(scale.min(PINCH_MIN), scale.max(PINCH_MAX));
    // Whole percents, and 100% is easy to hit.
    let wanted = (wanted * 100.0).round() / 100.0;
    if (wanted - 1.0).abs() < 0.035 {
        1.0
    } else {
        wanted
    }
}

/// A pinch on a trackpad, which only tells how much each move adds.
pub(crate) struct TrackpadPinch {
    /// The UI scale when it started.
    scale: f32,
    factor: f32,
}

impl TrackpadPinch {
    pub(crate) fn new(scale: f32) -> Self {
        TrackpadPinch { scale, factor: 1.0 }
    }

    /// The fingers moved apart by `delta` of how far they were (negative:
    /// together). Returns the UI scale that asks for.
    pub(crate) fn moved(&mut self, delta: f32) -> f32 {
        if delta.is_finite() {
            // Within what makes a difference, so turning around works at once.
            let reach = (PINCH_MIN.min(self.scale) / self.scale, PINCH_MAX.max(self.scale) / self.scale);
            self.factor = (self.factor * (1.0 + delta)).clamp(reach.0, reach.1);
        }
        pinched(self.scale, self.factor)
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

    #[test]
    fn two_fingers_pinch() {
        let mut f = Fingers::default();
        assert!(!f.pressed(1, (100.0, 100.0), 1.0, true));
        assert_eq!(f.moved(1, (100.0, 110.0)), None);
        assert!(f.pressed(2, (100.0, 310.0), 1.0, true));
        // Resting fingers wobble.
        assert_eq!(f.moved(2, (100.0, 315.0)), None);
        // From 220 apart, where it starts to count, to twice that.
        assert_eq!(f.moved(2, (100.0, 330.0)), Some(1.0));
        assert_eq!(f.moved(2, (100.0, 550.0)), Some(2.0));
        assert_eq!(f.moved(2, (100.0, 5000.0)), Some(PINCH_MAX));
        assert_eq!(f.moved(1, (100.0, 4990.0)), Some(PINCH_MIN));
        // Close to 100% is 100%.
        f.moved(1, (100.0, 100.0));
        assert_eq!(f.moved(2, (100.0, 324.0)), Some(1.0));

        // One is lifted and comes back: on from the scale there is now.
        f.lifted(2);
        assert!(!f.pinching());
        assert_eq!(f.moved(1, (100.0, 200.0)), None);
        assert!(f.pressed(3, (100.0, 300.0), 1.5, true));
        f.moved(3, (100.0, 400.0));
        assert_eq!(f.moved(3, (100.0, 300.0)), Some(0.75));
    }

    #[test]
    fn a_trackpad_pinch_adds_up() {
        let mut p = TrackpadPinch::new(1.0);
        // Too little on its own to leave 100%.
        assert_eq!(p.moved(0.02), 1.0);
        assert_eq!(p.moved(0.02), 1.04);
        assert_eq!(p.moved(f32::NAN), 1.04);
        for _ in 0..100 {
            p.moved(0.1);
        }
        assert_eq!(p.moved(0.0), PINCH_MAX);
        assert_eq!(p.moved(-0.5), 1.5, "turns around at once");
        assert_eq!(p.moved(-0.9), PINCH_MIN);
        assert_eq!(TrackpadPinch::new(5.0).moved(0.1), 5.0, "no jump to the largest");
    }

    #[test]
    fn a_pinch_leaves_an_extreme_scale_reachable() {
        let mut f = Fingers::default();
        f.pressed(1, (0.0, 0.0), 5.0, true);
        f.pressed(2, (100.0, 0.0), 5.0, true);
        assert_eq!(f.moved(2, (110.0, 0.0)), Some(5.0), "no jump to the largest");
        assert_eq!(f.moved(2, (66.0, 0.0)), Some(3.0));
    }

    #[test]
    fn a_finger_beside_a_drag_does_not_pinch() {
        let mut f = Fingers::default();
        f.pressed(1, (0.0, 0.0), 1.0, true);
        assert!(!f.pressed(2, (100.0, 0.0), 1.0, false));
        assert_eq!(f.moved(2, (300.0, 0.0)), None);
    }
}
