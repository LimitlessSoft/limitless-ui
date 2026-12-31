//! The general demo (demos/general) as an iOS app: same pages, same code.
//! On other systems it only says so, so the workspace still builds there.

// Its `main` and the offscreen GPU audit are only for the desktop.
#[cfg(target_os = "ios")]
#[allow(dead_code)]
#[path = "../../general/main.rs"]
mod general;

#[cfg(target_os = "ios")]
fn main() {
    if let Err(e) = general::start(None) {
        eprintln!("limitless-ui demo: {e}");
    }
}

#[cfg(not(target_os = "ios"))]
fn main() {
    eprintln!("This is the demo for iPhones and iPads: run it with tools/ios.sh, on a Mac.");
}
