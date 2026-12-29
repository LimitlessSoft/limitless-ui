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

    /// Move and delete by whole words: Ctrl, or Option on macOS.
    pub(crate) fn word(self) -> bool {
        self.ctrl || if mac_keys() { self.alt } else { self.logo }
    }

    /// Move and delete up to the end of the line (or, up and down, of the
    /// text): Command on macOS, whose keyboards have no Home and End.
    pub(crate) fn line(self) -> bool {
        mac_keys() && self.logo
    }
}

/// Whether keys do what they do on a Mac.
pub(crate) fn mac_keys() -> bool {
    #[cfg(test)]
    if let Some(mac) = MAC_KEYS.with(Cell::get) {
        return mac;
    }
    cfg!(target_os = "macos")
}

#[cfg(test)]
thread_local! {
    static MAC_KEYS: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Run `f` with the keys of a Mac (or not), wherever the test runs.
#[cfg(test)]
pub(crate) fn with_mac_keys(mac: bool, f: impl FnOnce()) {
    let before = MAC_KEYS.with(|m| m.replace(Some(mac)));
    f();
    MAC_KEYS.with(|m| m.set(before));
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
