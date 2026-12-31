//! The system clipboard on Linux (Wayland and X11), the BSDs and Windows.
//! Connected while the event loop runs; `ui::clipboard` keeps what is copied
//! within the app otherwise.

use std::cell::RefCell;
#[cfg(unix)]
use std::time::{Duration, Instant};

use winit::event_loop::OwnedDisplayHandle;

/// How long until Wayland surely gives back what was just copied. Asking for it
/// sooner, as in the same handler, gets what was there before.
#[cfg(unix)]
const SETTLES: Duration = Duration::from_millis(100);

enum Board {
    /// Wayland gives the clipboard only to the program being used, which it
    /// knows by its connection. So this one is shared with winit, and has to
    /// outlive the clipboard: dropped after it, being the second field. Then
    /// what was copied last, and when.
    #[cfg(unix)]
    Wayland(smithay_clipboard::Clipboard, #[allow(dead_code)] OwnedDisplayHandle, Option<(Instant, String)>),
    Other(arboard::Clipboard),
}

thread_local! {
    static BOARD: RefCell<Option<Board>> = const { RefCell::new(None) };
}

fn open(display: OwnedDisplayHandle) -> Result<Board, arboard::Error> {
    #[cfg(unix)]
    {
        use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
        let raw = display.display_handle().map(|d| d.as_raw());
        if let Ok(RawDisplayHandle::Wayland(wayland)) = raw {
            // SAFETY: a live wl_display, kept so by `display` next to it.
            let board = unsafe { smithay_clipboard::Clipboard::new(wayland.display.as_ptr()) };
            return Ok(Board::Wayland(board, display, None));
        }
    }
    let _ = display;
    arboard::Clipboard::new().map(Board::Other)
}

/// Use the clipboard of the system `display` is of.
pub(crate) fn connect(display: OwnedDisplayHandle) {
    match open(display) {
        Ok(board) => BOARD.with(|b| *b.borrow_mut() = Some(board)),
        Err(e) => eprintln!("limitless-ui: no system clipboard ({e}); copying works within the app only"),
    }
}

/// Let go of it before the connection closes. On X11 this hands what was
/// copied to the clipboard manager, if there is one.
pub(crate) fn disconnect() {
    let board = BOARD.with(|b| b.borrow_mut().take());
    drop(board);
}

/// The text on the clipboard. `None` when not connected.
pub(crate) fn get() -> Option<Option<String>> {
    BOARD.with(|b| {
        let text = match b.borrow_mut().as_mut()? {
            #[cfg(unix)]
            Board::Wayland(_, _, Some((at, text))) if at.elapsed() < SETTLES => Some(text.clone()),
            #[cfg(unix)]
            Board::Wayland(board, _, copied) => {
                *copied = None;
                board.load().ok()
            }
            Board::Other(board) => board.get_text().ok(),
        };
        Some(text.filter(|s| !s.is_empty()))
    })
}

/// Put `text` on the clipboard; false when that isn't possible.
pub(crate) fn set(text: &str) -> bool {
    BOARD.with(|b| match b.borrow_mut().as_mut() {
        #[cfg(unix)]
        Some(Board::Wayland(board, _, copied)) => {
            board.store(text);
            *copied = Some((Instant::now(), text.to_string()));
            true
        }
        Some(Board::Other(board)) => board.set_text(text).is_ok(),
        None => false,
    })
}
