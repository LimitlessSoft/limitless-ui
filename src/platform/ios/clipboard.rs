//! The system clipboard, for text. iOS asks the user before it hands over
//! what another app copied.

use objc2_foundation::NSString;
use objc2_ui_kit::UIPasteboard;

pub(crate) fn get() -> Option<String> {
    // SAFETY: plain calls with valid objects.
    unsafe { UIPasteboard::generalPasteboard().string() }.map(|s| s.to_string())
}

pub(crate) fn set(text: &str) {
    // SAFETY: as above.
    unsafe { UIPasteboard::generalPasteboard().setString(Some(&NSString::from_str(text))) };
}
