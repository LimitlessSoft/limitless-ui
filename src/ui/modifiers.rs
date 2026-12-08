//! Which modifier keys (Shift, Ctrl, Alt, Super) are held right now.
//!
//! The runtime keeps this up to date, so widgets can read it while handling
//! a click or key press, e.g. for Ctrl+click or Shift+click selection.

use std::cell::Cell;

/// Modifier keys held down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    /// The Windows / Command / Super key.
    pub logo: bool,
}

impl Modifiers {
    /// Ctrl, or Command on macOS: "add to the selection".
    pub fn command(self) -> bool {
        self.ctrl || self.logo
    }
}

thread_local! {
    static CURRENT: Cell<Modifiers> = const {
        Cell::new(Modifiers { shift: false, ctrl: false, alt: false, logo: false })
    };
}

/// The modifier keys held right now.
pub fn current() -> Modifiers {
    CURRENT.with(Cell::get)
}

/// Record which modifiers are held. The runtime calls this; tests can too.
pub fn set(modifiers: Modifiers) {
    CURRENT.with(|c| c.set(modifiers));
}
