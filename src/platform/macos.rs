//! What macOS has that winit doesn't give us.

use objc2::rc::Retained;
use objc2_app_kit::{
    NSPasteboard, NSPasteboardTypeString, NSView, NSWindow, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{ns_string, NSDictionary, NSNumber, NSString, NSUserDefaults};

use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

fn ns_window(os: &winit::window::Window) -> Option<Retained<NSWindow>> {
    let handle = os.window_handle().ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return None };
    // SAFETY: winit's view, which lives as long as `os`. winit only hands it
    // out on the main thread.
    unsafe { handle.ns_view.cast::<NSView>().as_ref() }.window()
}

/// Whether `os` fills the screen. Don't ask winit: for a window without the
/// system's title bar it adds one for a moment, which moves the window, takes
/// the focus from its contents and loses mouse clicks.
pub(crate) fn is_maximized(os: &winit::window::Window) -> bool {
    // One that can't be resized may say it is zoomed whatever its size.
    is_full_screen(os)
        || ns_window(os).is_some_and(|w| w.styleMask().contains(NSWindowStyleMask::Resizable) && w.isZoomed())
}

/// Fill the screen, or go back to the size before. As above, not with winit.
pub(crate) fn toggle_maximized(os: &winit::window::Window) {
    // One in full screen has no other size.
    if let Some(window) = ns_window(os).filter(|_| !is_full_screen(os)) {
        window.zoom(None);
    }
}

/// Whether `os` has a space of its own, without the menu bar and the Dock.
pub(crate) fn is_full_screen(os: &winit::window::Window) -> bool {
    ns_window(os).is_some_and(|w| w.styleMask().contains(NSWindowStyleMask::FullScreen))
}

/// Enter or leave full screen. Not with winit: for a window without the
/// system's title bar it adds one meanwhile, which shows over ours, and the
/// window comes back with another size. winit does notice that it happened.
pub(crate) fn toggle_full_screen(os: &winit::window::Window) {
    let Some(window) = ns_window(os) else { return };
    if !window.styleMask().contains(NSWindowStyleMask::Resizable) {
        return;
    }
    // macOS only allows it by itself with the system's title bar.
    // SAFETY: plain calls with valid objects.
    unsafe {
        window.setCollectionBehavior(window.collectionBehavior() | NSWindowCollectionBehavior::FullScreenPrimary);
    }
    window.toggleFullScreen(None);
    keep_keyboard(&window);
}

/// Give the keyboard back to the contents of `window`: changing its style
/// takes it from them, until the next click.
fn keep_keyboard(window: &NSWindow) {
    window.makeFirstResponder(window.contentView().as_deref().map(|v| &**v));
}

/// Minimize `os`. winit forgets to allow that when the system's title bar is
/// turned off.
pub(crate) fn minimize(os: &winit::window::Window) {
    // macOS doesn't minimize from full screen.
    let Some(window) = ns_window(os).filter(|_| !is_full_screen(os)) else { return };
    let mask = window.styleMask();
    if !mask.contains(NSWindowStyleMask::Miniaturizable) {
        window.setStyleMask(mask | NSWindowStyleMask::Miniaturizable);
        keep_keyboard(&window);
    }
    window.miniaturize(None);
}

/// The system clipboard, for text.
pub(crate) mod clipboard {
    use super::*;

    // Not in tests: they would overwrite what the user copied.
    #[cfg(not(test))]
    pub(crate) fn get() -> Option<String> {
        let board = unsafe { NSPasteboard::generalPasteboard() };
        read(&board)
    }

    #[cfg(not(test))]
    pub(crate) fn set(text: &str) {
        let board = unsafe { NSPasteboard::generalPasteboard() };
        write(&board, text);
    }

    pub(super) fn read(board: &NSPasteboard) -> Option<String> {
        // SAFETY: plain calls with valid objects.
        unsafe { board.stringForType(NSPasteboardTypeString) }.map(|s| s.to_string())
    }

    pub(super) fn write(board: &NSPasteboard, text: &str) {
        // SAFETY: as above.
        let done = unsafe {
            board.clearContents();
            board.setString_forType(&NSString::from_str(text), NSPasteboardTypeString)
        };
        if !done {
            eprintln!("limitless-ui: can't copy {} bytes to the clipboard", text.len());
        }
    }
}

/// Let a held key repeat. By default macOS offers accents for it instead, in
/// a popup whose choice winit doesn't pass on. This is only the app's
/// default: what the user set themselves wins.
pub(crate) fn repeat_held_keys() {
    let key = ns_string!("ApplePressAndHoldEnabled");
    // As a value, an object, and then any object.
    let off = Retained::into_super(Retained::into_super(NSNumber::new_bool(false)));
    let defaults = NSDictionary::from_vec(&[key], vec![Retained::into_super(off)]);
    // SAFETY: the value is of a type user defaults can hold.
    unsafe { NSUserDefaults::standardUserDefaults().registerDefaults(&defaults) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clipboard_keeps_text() {
        // One of our own, not the user's.
        let board = unsafe { NSPasteboard::pasteboardWithUniqueName() };
        assert_eq!(clipboard::read(&board), None);
        for text in ["one", "žluťoučký 👍🏽\nline two", ""] {
            clipboard::write(&board, text);
            assert_eq!(clipboard::read(&board).as_deref(), Some(text));
        }
    }
}
