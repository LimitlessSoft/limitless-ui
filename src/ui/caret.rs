//! The blinking of the caret in whatever is being typed into.

use std::cell::Cell;
use std::time::{Duration, Instant};

use crate::ui::animation;

/// How long the caret shows, and then hides.
const PHASE: Duration = Duration::from_millis(530);
/// Phases until it stays on, so an app nobody types in can sleep. Even, so
/// that it was hidden last.
const PHASES: u32 = 20;

thread_local! {
    static BLINKS: Cell<bool> = const { Cell::new(true) };
}

/// Whether carets blink (the default) or always show. They stop blinking by
/// themselves some seconds after the last change.
pub fn set_caret_blink(on: bool) {
    BLINKS.with(|b| b.set(on));
}

/// One field's caret. It shows for a full phase whenever it moved or the
/// text changed.
#[derive(Default)]
pub(crate) struct Blink {
    /// Where the caret was, and how long the text.
    last: Cell<(usize, usize)>,
    /// Since when it blinks; `None` while there is no caret.
    since: Cell<Option<Instant>>,
}

impl Blink {
    /// Whether to draw the caret in this frame. Call while painting a field
    /// that has one, with its place in the text and the text's length.
    pub(crate) fn shows(&self, caret: usize, len: usize) -> bool {
        let now = animation::now();
        let moved = self.last.replace((caret, len)) != (caret, len);
        let since = match self.since.get() {
            Some(since) if !moved => since,
            _ => now,
        };
        self.since.set(Some(since));
        let passed = now.saturating_duration_since(since);
        if !BLINKS.with(Cell::get) || passed >= PHASE * PHASES {
            return true;
        }
        let phase = (passed.as_millis() / PHASE.as_millis()) as u32;
        animation::request_frame_at(since + PHASE * (phase + 1));
        phase.is_multiple_of(2)
    }

    /// The field has no caret now; it starts out showing the next time.
    pub(crate) fn stop(&self) {
        self.since.set(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a frame `ms` after `start` shows, and in how many ms it wants
    /// the next one.
    fn frame(blink: &Blink, start: Instant, ms: u64, caret: usize) -> (bool, Option<u128>) {
        let at = start + Duration::from_millis(ms);
        animation::begin_frame(at);
        let shows = blink.shows(caret, 9);
        // Painting twice, as partial redraws do, changes nothing.
        assert_eq!(blink.shows(caret, 9), shows);
        animation::end_frame();
        (shows, animation::take_frame_at().map(|next| (next - at).as_millis()))
    }

    #[test]
    fn blinks_restarts_when_it_moves_and_settles() {
        let (blink, start) = (Blink::default(), Instant::now());
        assert_eq!(frame(&blink, start, 0, 3), (true, Some(530)));
        assert_eq!(frame(&blink, start, 500, 3), (true, Some(30)));
        assert_eq!(frame(&blink, start, 530, 3), (false, Some(530)));
        // Typing brings it back at once.
        assert_eq!(frame(&blink, start, 600, 4), (true, Some(530)));
        assert_eq!(frame(&blink, start, 1130, 4), (false, Some(530)));
        // Left alone, it stays on and asks for no more frames.
        assert_eq!(frame(&blink, start, 600 + 530 * 20, 4), (true, None));
        // Focus went away and came back.
        blink.stop();
        assert_eq!(frame(&blink, start, 20_000, 4), (true, Some(530)));
    }

    #[test]
    fn can_be_turned_off() {
        let (blink, start) = (Blink::default(), Instant::now());
        frame(&blink, start, 0, 0);
        set_caret_blink(false);
        assert_eq!(frame(&blink, start, 700, 0), (true, None));
        set_caret_blink(true);
        assert_eq!(frame(&blink, start, 700, 0), (false, Some(360)));
    }
}
