//! Copy and paste text.
//!
//! This is the system clipboard while the app runs (`run`). Without a running
//! app, as in tests, text is copied and pasted within the process. Use
//! something else with `set_provider`:
//!
//! ```
//! use limitless_ui::prelude::*;
//! use std::{cell::RefCell, rc::Rc};
//!
//! let copied = Rc::new(RefCell::new(None));
//! let c = copied.clone();
//! clipboard::set_provider(
//!     move || c.borrow().clone(),
//!     move |text| *copied.borrow_mut() = Some(text.to_string()),
//! );
//! clipboard::set("hello");
//! assert_eq!(clipboard::get().as_deref(), Some("hello"));
//! ```

use std::cell::RefCell;
use std::rc::Rc;

type GetFn = Rc<dyn Fn() -> Option<String>>;
type SetFn = Rc<dyn Fn(&str)>;

thread_local! {
    /// What was copied last, when there is no provider or system clipboard.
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
        #[cfg(any(windows, all(unix, not(any(target_os = "android", target_os = "macos", target_os = "ios")))))]
        if let Some(text) = crate::platform::clipboard::get() {
            return text;
        }
        TEXT.with(|t| t.borrow().clone())
    }

    pub(super) fn set(text: String) {
        #[cfg(any(windows, all(unix, not(any(target_os = "android", target_os = "macos", target_os = "ios")))))]
        if crate::platform::clipboard::set(&text) {
            return;
        }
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
