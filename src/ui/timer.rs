//! Timers: run code every so often on the UI thread.
//!
//! The runtime sleeps until the next timer is due, runs it, and repaints
//! every window, so widgets changed by a timer show up right away.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::platform::simulator::{self, Owner};

struct Entry {
    next: Instant,
    period: Duration,
    f: Box<dyn FnMut()>,
    stopped: Rc<Cell<bool>>,
    /// The app that started it, when several run (in the device preview).
    owner: Owner,
}

/// A callback of `every_frame`.
struct FrameFn {
    f: Box<dyn FnMut()>,
    stopped: Rc<Cell<bool>>,
    owner: Owner,
}

thread_local! {
    static TIMERS: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
    static FRAME_FNS: RefCell<Vec<FrameFn>> = const { RefCell::new(Vec::new()) };
}

/// Call `f` right before every frame is drawn, and keep frames coming,
/// until stopped: for smooth animation, one update per frame shown (at the
/// screen's refresh rate with vsync, as fast as possible without). Move
/// things by the time passed, not per call, so speed doesn't depend on FPS.
///
/// ```ignore
/// let began = Instant::now();
/// every_frame(move || dot.set_x(began.elapsed().as_secs_f32() * 100.0));
/// ```
pub fn every_frame(f: impl FnMut() + 'static) -> Timer {
    let stopped = Rc::new(Cell::new(false));
    FRAME_FNS.with(|t| {
        t.borrow_mut().push(FrameFn { f: Box::new(f), stopped: stopped.clone(), owner: simulator::owner() })
    });
    Timer(stopped)
}

/// Run the `every_frame` callbacks for the frame about to be drawn, and ask
/// for another frame while any are left.
pub(crate) fn run_frame_fns() {
    let mut fns = FRAME_FNS.with(|t| std::mem::take(&mut *t.borrow_mut()));
    for entry in fns.iter_mut() {
        if !entry.stopped.get() && !entry.owner.is_gone() {
            let _running = entry.owner.enter();
            (entry.f)();
        }
    }
    fns.retain(|e| !e.stopped.get() && !e.owner.is_gone());
    let any = FRAME_FNS.with(|t| {
        let mut t = t.borrow_mut();
        fns.append(&mut t);
        *t = fns;
        !t.is_empty()
    });
    if any {
        crate::ui::animation::request_frame();
    }
}

/// A running timer; `stop` it to cancel. Dropping the handle does not
/// stop the timer.
#[derive(Clone)]
pub struct Timer(Rc<Cell<bool>>);

impl Timer {
    /// Stop the timer; `f` is not called again.
    pub fn stop(&self) {
        self.0.set(true);
    }

    pub fn is_stopped(&self) -> bool {
        self.0.get()
    }
}

/// Call `f` every `period`, first after one `period`, until stopped.
///
/// ```ignore
/// let clock = Label::new("");
/// let c = clock.clone();
/// every(Duration::from_secs(1), move || c.set_text(now()));
/// ```
pub fn every(period: Duration, f: impl FnMut() + 'static) -> Timer {
    let stopped = Rc::new(Cell::new(false));
    TIMERS.with(|t| {
        t.borrow_mut().push(Entry {
            next: Instant::now() + period,
            period,
            f: Box::new(f),
            stopped: stopped.clone(),
            owner: simulator::owner(),
        })
    });
    Timer(stopped)
}

/// Call `f` once, after `delay`, unless the returned timer is stopped first.
///
/// ```ignore
/// after(Duration::from_secs(2), move || status.set_text(""));
/// ```
pub fn after(delay: Duration, f: impl FnOnce() + 'static) -> Timer {
    let stopped = Rc::new(Cell::new(false));
    let mut f = Some(f);
    let done = stopped.clone();
    TIMERS.with(|t| {
        t.borrow_mut().push(Entry {
            next: Instant::now() + delay,
            period: delay,
            f: Box::new(move || {
                done.set(true);
                if let Some(f) = f.take() {
                    f();
                }
            }),
            stopped: stopped.clone(),
            owner: simulator::owner(),
        })
    });
    Timer(stopped)
}

/// Run the timers that are due. Returns whether any ran, and when the next
/// one is due.
pub(crate) fn run_due(now: Instant) -> (bool, Option<Instant>) {
    // Take the list out while callbacks run, so they may start timers.
    let mut timers = TIMERS.with(|t| std::mem::take(&mut *t.borrow_mut()));
    let mut ran = false;
    for entry in timers.iter_mut() {
        if entry.next <= now && !entry.stopped.get() && !entry.owner.is_gone() {
            let _running = entry.owner.enter();
            (entry.f)();
            ran = true;
            // Skip missed ticks instead of firing them all at once.
            while entry.next <= now {
                entry.next += entry.period.max(Duration::from_millis(1));
            }
        }
    }
    timers.retain(|e| !e.stopped.get() && !e.owner.is_gone());
    let next = TIMERS.with(|t| {
        let mut t = t.borrow_mut();
        // Keep timers started by the callbacks too.
        timers.append(&mut t);
        *t = timers;
        t.iter().map(|e| e.next).min()
    });
    (ran, next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_when_due_and_stops() {
        let count = Rc::new(Cell::new(0));
        let c = count.clone();
        let timer = every(Duration::from_millis(10), move || c.set(c.get() + 1));
        let start = Instant::now();

        let (ran, next) = run_due(start);
        assert!(!ran);
        assert!(next.is_some());
        let (ran, _) = run_due(start + Duration::from_millis(35));
        assert!(ran);
        assert_eq!(count.get(), 1); // missed ticks are skipped, not replayed

        timer.stop();
        run_due(start + Duration::from_secs(1));
        assert_eq!(count.get(), 1);
        assert_eq!(run_due(start + Duration::from_secs(2)).1, None);
    }

    #[test]
    fn after_runs_once() {
        let count = Rc::new(Cell::new(0));
        let c = count.clone();
        let timer = after(Duration::from_millis(10), move || c.set(c.get() + 1));
        let start = Instant::now();
        run_due(start + Duration::from_millis(20));
        run_due(start + Duration::from_millis(40));
        assert_eq!(count.get(), 1);
        assert!(timer.is_stopped());
    }
}
