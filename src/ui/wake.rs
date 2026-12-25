//! Waking the UI thread from other threads.
//!
//! Widgets live on the UI thread and can't be sent to another. So a thread
//! that has news leaves it somewhere shared (a `Mutex`, a channel) and wakes
//! the UI, which fetches it and updates the widgets.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::platform::simulator::{self, Owner};

struct Handler {
    woken: Arc<AtomicBool>,
    f: Box<dyn FnMut()>,
    /// The app it is for, when several run (in the device preview).
    owner: Owner,
}

thread_local! {
    static HANDLERS: RefCell<Vec<Handler>> = const { RefCell::new(Vec::new()) };
}

type Nudge = Box<dyn Fn() + Send>;

/// Ends the event loop's sleep; `None` while none is running.
static NUDGE: Mutex<Option<Nudge>> = Mutex::new(None);

/// Runs a function on the UI thread, from any thread. Made by `on_wake`.
///
/// Cloning gives another handle to the same function. It is dropped with
/// the last handle.
#[derive(Clone, Debug)]
pub struct Waker(Arc<AtomicBool>);

impl Waker {
    /// Have the function run soon, then repaint every window. Returns at
    /// once. Calls made before it got to run count as one, so it should
    /// handle all the news there is. Before `run`, it waits for `run`.
    pub fn wake(&self) {
        // Marked first: a loop that starts right now looks at the marks.
        if self.0.swap(true, Ordering::AcqRel) {
            return; // on its way already
        }
        if let Some(nudge) = &*NUDGE.lock().unwrap_or_else(|e| e.into_inner()) {
            nudge();
        }
    }
}

/// Call `f` on the UI thread whenever the returned `Waker` is used, which
/// may be from any thread. Call this on the UI thread, before or after `run`.
///
/// ```ignore
/// let (send, news) = std::sync::mpsc::channel::<String>();
/// let l = label.clone();
/// let waker = on_wake(move || for text in news.try_iter() { l.set_text(text) });
/// std::thread::spawn(move || {
///     let _ = send.send(slow_work());
///     waker.wake();
/// });
/// ```
pub fn on_wake(f: impl FnMut() + 'static) -> Waker {
    let woken = Arc::new(AtomicBool::new(false));
    HANDLERS.with(|h| {
        h.borrow_mut().push(Handler { woken: woken.clone(), f: Box::new(f), owner: simulator::owner() })
    });
    Waker(woken)
}

/// How to end the event loop's sleep, while there is one.
pub(crate) fn connect(nudge: Option<Nudge>) {
    *NUDGE.lock().unwrap_or_else(|e| e.into_inner()) = nudge;
}

/// Run the functions whose `Waker` was used. Returns whether any ran.
pub(crate) fn run_woken() -> bool {
    // Take the list out while they run, so they may call `on_wake`.
    let mut handlers = HANDLERS.with(|h| std::mem::take(&mut *h.borrow_mut()));
    let mut ran = false;
    handlers.retain_mut(|h| {
        // Looked at first: with no `Waker` left, nobody can wake it later.
        let last = Arc::strong_count(&h.woken) == 1;
        if h.owner.is_gone() {
            return false;
        }
        // Unmarked before it runs: news from now on wakes it again.
        if h.woken.swap(false, Ordering::AcqRel) {
            let _running = h.owner.enter();
            (h.f)();
            ran = true;
        }
        !last
    });
    HANDLERS.with(|h| {
        let mut h = h.borrow_mut();
        handlers.append(&mut h);
        *h = handlers;
    });
    ran
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    #[test]
    fn wakes_from_another_thread_run_once() {
        let count = Rc::new(Cell::new(0));
        let c = count.clone();
        let waker = on_wake(move || c.set(c.get() + 1));
        assert!(!run_woken());

        let w = waker.clone();
        std::thread::spawn(move || (0..3).for_each(|_| w.wake())).join().unwrap();
        assert_eq!(count.get(), 0, "only on the UI thread");
        assert!(run_woken());
        assert!(!run_woken());
        assert_eq!(count.get(), 1);

        waker.wake();
        assert!(run_woken());
        assert_eq!(count.get(), 2);
    }

    #[test]
    fn the_last_wake_counts_and_then_the_function_goes() {
        let alive = Rc::new(Cell::new(0));
        let a = alive.clone();
        let waker = on_wake(move || a.set(a.get() + 1));
        waker.wake();
        drop(waker);
        assert!(run_woken());
        assert_eq!(alive.get(), 1);
        assert_eq!(Rc::strong_count(&alive), 1, "the function was dropped");
    }

    #[test]
    fn a_function_may_wake_itself_and_add_others() {
        let made = Rc::new(RefCell::new(None::<Waker>));
        let me = Rc::new(RefCell::new(None::<Waker>));
        let (m, own) = (made.clone(), me.clone());
        let waker = on_wake(move || {
            if m.borrow().is_none() {
                *m.borrow_mut() = Some(on_wake(|| {}));
                own.borrow().as_ref().unwrap().wake();
            }
        });
        *me.borrow_mut() = Some(waker.clone());
        waker.wake();
        assert!(run_woken());
        assert!(run_woken(), "woken by itself");
        assert!(!run_woken());
        made.borrow().as_ref().unwrap().wake();
        assert!(run_woken());
    }
}
