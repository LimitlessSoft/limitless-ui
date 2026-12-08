use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::animation::{ease_out, request_frame};
use crate::ui::theme;
use crate::ui::widget::{Constraints, Input, Widget, WidgetBase};

const WIDTH: f32 = 200.0;
const HEIGHT: f32 = 6.0;
/// How long the bar takes to glide to a new value.
const ANIMATION: Duration = Duration::from_millis(250);
/// One sweep of the indeterminate bar across the track.
const SWEEP: Duration = Duration::from_millis(1400);
/// Length of the indeterminate bar, as a share of the track.
const SWEEP_LEN: f32 = 0.35;

/// Shows how far along something is.
///
/// ```ignore
/// let progress = ProgressBar::new();
/// progress.set_value(0.4); // glides from 0 to 40%
/// ```
///
/// When there is no telling how long it will take, make it indeterminate:
/// a bar then sweeps across the track until `set_indeterminate(false)`.
///
/// ```ignore
/// let busy = ProgressBar::new().indeterminate(true);
/// ```
///
/// Cloning gives another handle to the same bar, not a copy.
#[derive(Clone)]
pub struct ProgressBar(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    /// Target value, 0..=1.
    value: Cell<f32>,
    /// Animation toward `value` in progress: when it started and where the
    /// bar was then.
    animation: Cell<Option<(Instant, f32)>>,
    /// `Some(start)` while indeterminate.
    indeterminate: Cell<Option<Instant>>,
    width: Cell<f32>,
    height: Cell<f32>,
}

impl Default for ProgressBar {
    fn default() -> Self {
        Self::new()
    }
}

impl ProgressBar {
    /// An empty, determinate bar.
    pub fn new() -> Self {
        ProgressBar(Rc::new(Inner {
            base: WidgetBase::default(),
            value: Cell::new(0.0),
            animation: Cell::new(None),
            indeterminate: Cell::new(None),
            width: Cell::new(WIDTH),
            height: Cell::new(HEIGHT),
        }))
    }

    /// Start at `value` (0..=1) without animating.
    pub fn value(self, value: f32) -> Self {
        self.0.value.set(clamp01(value));
        self.0.animation.set(None);
        self
    }

    /// Start indeterminate (or not).
    pub fn indeterminate(self, on: bool) -> Self {
        self.set_indeterminate(on);
        self
    }

    /// Width in logical pixels (default 200). Stretches further if the
    /// parent asks for more.
    pub fn width(self, width: f32) -> Self {
        self.0.width.set(width.max(0.0));
        self
    }

    /// Thickness in logical pixels (default 6).
    pub fn height(self, height: f32) -> Self {
        self.0.height.set(height.max(1.0));
        self
    }

    /// The value the bar is at or heading to, 0..=1.
    pub fn get(&self) -> f32 {
        self.0.value.get()
    }

    /// Move to `value` (clamped to 0..=1), gliding there smoothly.
    pub fn set_value(&self, value: f32) {
        let value = clamp01(value);
        if value == self.get() {
            return;
        }
        let from = self.shown();
        self.0.value.set(value);
        self.0.animation.set(Some((Instant::now(), from)));
    }

    /// Sweep a bar back and forth instead of showing the value.
    pub fn set_indeterminate(&self, on: bool) {
        if on != self.is_indeterminate() {
            self.0.indeterminate.set(on.then(Instant::now));
        }
    }

    pub fn is_indeterminate(&self) -> bool {
        self.0.indeterminate.get().is_some()
    }

    /// Where the bar is drawn to right now, 0..=1 (between values while
    /// gliding).
    fn shown(&self) -> f32 {
        let target = self.get();
        let Some((start, from)) = self.0.animation.get() else {
            return target;
        };
        let t = start.elapsed().as_secs_f32() / ANIMATION.as_secs_f32();
        if t >= 1.0 {
            self.0.animation.set(None);
            return target;
        }
        request_frame();
        from + (target - from) * ease_out(t)
    }
}

fn clamp01(v: f32) -> f32 {
    if v.is_nan() {
        0.0
    } else {
        v.clamp(0.0, 1.0)
    }
}

/// The indeterminate bar's span (start, end) along the track, 0..=1 and
/// clipped to it, `elapsed` into the animation.
fn sweep(elapsed: Duration) -> (f32, f32) {
    let t = (elapsed.as_secs_f32() / SWEEP.as_secs_f32()).fract();
    // Enters from the left, leaves at the right.
    let start = -SWEEP_LEN + (1.0 + SWEEP_LEN) * t;
    (start.max(0.0), (start + SWEEP_LEN).min(1.0))
}

impl Widget for ProgressBar {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let size = constraints.constrain(Size::new(self.0.width.get(), self.0.height.get()));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, _input: &Input) {
        let theme = theme::current();
        let r = self.rect();
        let radius = r.h / 2.0;
        canvas.fill_rounded_rect(r, radius, theme.border);

        let (from, to) = match self.0.indeterminate.get() {
            Some(start) => {
                request_frame();
                sweep(start.elapsed())
            }
            None => (0.0, self.shown()),
        };
        if to <= from {
            return;
        }
        let bar = Rect::new(
            Point::new(r.x + r.w * from, r.y),
            Size::new(r.w * (to - from), r.h),
        );
        // Keep the round ends even for a sliver.
        let radius = radius.min(bar.w / 2.0);
        canvas.with_clip(r, |canvas| canvas.fill_rounded_rect(bar, radius, theme.accent));
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{sweep, ProgressBar, ANIMATION};

    #[test]
    fn values_are_clamped() {
        let p = ProgressBar::new().value(2.0);
        assert_eq!(p.get(), 1.0);
        p.set_value(-1.0);
        assert_eq!(p.get(), 0.0);
        p.set_value(f32::NAN);
        assert_eq!(p.get(), 0.0);
    }

    #[test]
    fn glides_to_new_values() {
        let p = ProgressBar::new();
        p.set_value(1.0);
        let early = p.shown();
        assert!(early < 0.5, "starts near the old value, got {early}");
        std::thread::sleep(ANIMATION + Duration::from_millis(20));
        assert_eq!(p.shown(), 1.0);
        // The builder jumps straight there.
        assert_eq!(ProgressBar::new().value(0.5).shown(), 0.5);
    }

    #[test]
    fn indeterminate_sweeps_across() {
        let p = ProgressBar::new().indeterminate(true);
        assert!(p.is_indeterminate());
        p.set_indeterminate(false);
        assert!(!p.is_indeterminate());

        assert_eq!(sweep(Duration::ZERO), (0.0, 0.0));
        let (a, b) = sweep(super::SWEEP / 2);
        assert!(a > 0.0 && b < 1.0 && b > a);
    }
}
