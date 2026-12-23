//! The general demo (demos/general) as an Android app: same pages, same
//! code, started by Android instead of `main`. Empty on other systems, so
//! the workspace still builds there.
#![cfg(target_os = "android")]

// Its `main` and the offscreen GPU audit are only for the desktop.
#[allow(dead_code)]
#[path = "../../general/main.rs"]
mod general;

#[no_mangle]
fn android_main(app: limitless_ui::android::AndroidApp) {
    limitless_ui::android::init(app);
    if let Err(e) = general::start(None) {
        eprintln!("limitless-ui demo: {e}");
    }
}
