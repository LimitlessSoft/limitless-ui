//! Timers: run code every so often on the UI thread.
//!
//! The runtime sleeps until the next timer is due, runs it, and repaints
//! every window, so widgets changed by a timer show up right away.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

struct Entry {
    next: Instant,
    period: Duration,
    f: Box<dyn FnMut()>,
    stopped: Rc<Cell<bool>>,
}

thread_local! {
    static TIMERS: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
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
        if entry.next <= now && !entry.stopped.get() {
            (entry.f)();
            ran = true;
            // Skip missed ticks instead of firing them all at once.
            while entry.next <= now {
                entry.next += entry.period.max(Duration::from_millis(1));
            }
        }
    }
    timers.retain(|e| !e.stopped.get());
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
