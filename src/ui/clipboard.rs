//! Copy and paste text.
//!
//! On macOS, iOS and Android this is the system clipboard. Elsewhere the toolkit
//! has none of its own (winit offers none), so by default text is copied and pasted
//! within the app. Hook up the system's (e.g. with the `arboard` crate) with
//! `set_provider`:
//!
//! ```ignore
//! let board = std::rc::Rc::new(std::cell::RefCell::new(arboard::Clipboard::new()?));
//! let b = board.clone();
//! clipboard::set_provider(
//!     move || b.borrow_mut().get_text().ok(),
//!     move |text| { let _ = board.borrow_mut().set_text(text); },
//! );
//! ```

use std::cell::RefCell;
use std::rc::Rc;

type GetFn = Rc<dyn Fn() -> Option<String>>;
type SetFn = Rc<dyn Fn(&str)>;

thread_local! {
    /// What was copied last, when no provider is set.
    #[cfg(not(any(target_os = "android", target_os = "ios", all(target_os = "macos", not(test)))))]
    static TEXT: RefCell<Option<String>> = const { RefCell::new(None) };
    static PROVIDER: RefCell<Option<(GetFn, SetFn)>> = const { RefCell::new(None) };
}

/// Put `text` on the clipboard.
pub fn set(text: impl Into<String>) {
    let text = text.into();
    match provider() {
        Some((_, set)) => set(&text),
        None => built_in::set(text),
    }
}

/// The text on the clipboard, if there is any.
pub fn get() -> Option<String> {
    match provider() {
        Some((get, _)) => get(),
        None => built_in::get(),
    }
}

#[cfg(target_os = "android")]
mod built_in {
    pub(super) use crate::platform::android::clipboard::get;

    pub(super) fn set(text: String) {
        crate::platform::android::clipboard::set(&text);
    }
}

#[cfg(target_os = "ios")]
mod built_in {
    pub(super) use crate::platform::ios::clipboard::get;

    pub(super) fn set(text: String) {
        crate::platform::ios::clipboard::set(&text);
    }
}

// Tests leave the user's clipboard alone.
#[cfg(all(target_os = "macos", not(test)))]
mod built_in {
    pub(super) use crate::platform::macos::clipboard::get;

    pub(super) fn set(text: String) {
        crate::platform::macos::clipboard::set(&text);
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios", all(target_os = "macos", not(test)))))]
mod built_in {
    use super::TEXT;

    pub(super) fn get() -> Option<String> {
        TEXT.with(|t| t.borrow().clone())
    }

    pub(super) fn set(text: String) {
        TEXT.with(|t| *t.borrow_mut() = Some(text));
    }
}

/// Use another clipboard (e.g. the system's) instead of the built-in one.
pub fn set_provider(get: impl Fn() -> Option<String> + 'static, set: impl Fn(&str) + 'static) {
    PROVIDER.with(|p| *p.borrow_mut() = Some((Rc::new(get), Rc::new(set))));
}

/// Go back to the built-in clipboard.
pub fn clear_provider() {
    PROVIDER.with(|p| *p.borrow_mut() = None);
}

// Cloned out, so a provider may itself use the clipboard functions.
fn provider() -> Option<(GetFn, SetFn)> {
    PROVIDER.with(|p| p.borrow().clone())
}
