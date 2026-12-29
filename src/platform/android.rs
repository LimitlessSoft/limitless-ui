//! What Android needs beyond winit: the app handle it starts us with, the
//! parts of the screen it covers, the clipboard, and going to the background.
//!
//! An Android app is a `cdylib` with an `android_main`, which hands over the
//! app and then does what `main` does elsewhere:
//!
//! ```ignore
//! #[no_mangle]
//! fn android_main(app: limitless_ui::android::AndroidApp) {
//!     limitless_ui::android::init(app);
//!     run(window, &[Backend::Vulkan, Backend::Gl, Backend::Cpu]).unwrap();
//! }
//! ```

use std::cell::RefCell;

use jni::objects::{JObject, JValue};
use jni::{jni_sig, jni_str, Env, JavaVM};

pub use winit::platform::android::activity::AndroidApp;

use crate::platform::view::Insets;

pub(crate) mod clipboard;
pub(crate) mod keyboard;

thread_local! {
    static APP: RefCell<Option<AndroidApp>> = const { RefCell::new(None) };
}

/// Hand over the app Android started. Call it first in `android_main`.
pub fn init(app: AndroidApp) {
    APP.with(|a| *a.borrow_mut() = Some(app));
}

pub(crate) fn app() -> Option<AndroidApp> {
    APP.with(|a| a.borrow().clone())
}

/// Call `f` with the activity. `None` if Java threw (or there is no app).
fn with_activity<T>(f: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<T>) -> Option<T> {
    let app = app()?;
    // Safety: both pointers come from the running app and stay valid while
    // `app` does; the activity is a global reference we only borrow.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    vm.attach_current_thread(|env| -> jni::errors::Result<T> {
        let activity = unsafe { JObject::from_raw(env, app.activity_as_ptr().cast()) };
        f(env, &activity)
    })
    .ok()
}

/// How much of each edge of the screen the status bar, the navigation bar,
/// camera cutouts and the keyboard cover, in physical pixels.
pub(crate) fn insets() -> Insets {
    /// `WindowInsets.Type`: systemBars() | displayCutout().
    const BARS: i32 = 0b1000_0111;
    /// `WindowInsets.Type`: ime().
    const KEYBOARD: i32 = 0b1000;
    let sdk = AndroidApp::sdk_version();
    with_activity(|env, activity| {
        let window = env.call_method(activity, jni_str!("getWindow"), jni_sig!("()Landroid/view/Window;"), &[])?.l()?;
        let view = env.call_method(&window, jni_str!("getDecorView"), jni_sig!("()Landroid/view/View;"), &[])?.l()?;
        let all = env
            .call_method(&view, jni_str!("getRootWindowInsets"), jni_sig!("()Landroid/view/WindowInsets;"), &[])?
            .l()?;
        if all.is_null() {
            return Ok(Insets::default()); // not on screen yet
        }
        // Android 11 added `getInsets`; before that there is one getter an edge.
        if sdk >= 30 {
            let mut covered = |what: i32| {
                env.call_method(
                    &all,
                    jni_str!("getInsets"),
                    jni_sig!("(I)Landroid/graphics/Insets;"),
                    &[JValue::Int(what)],
                )?
                .l()
            };
            let (bars, keyboard) = (covered(BARS)?, covered(KEYBOARD)?);
            Ok(Insets {
                left: env.get_field(&bars, jni_str!("left"), jni_sig!("I"))?.i()? as f32,
                top: env.get_field(&bars, jni_str!("top"), jni_sig!("I"))?.i()? as f32,
                right: env.get_field(&bars, jni_str!("right"), jni_sig!("I"))?.i()? as f32,
                bottom: env.get_field(&bars, jni_str!("bottom"), jni_sig!("I"))?.i()? as f32,
                keyboard: env.get_field(&keyboard, jni_str!("bottom"), jni_sig!("I"))?.i()? as f32,
            })
        } else {
            // The bottom one includes the keyboard; the "stable" one doesn't.
            let bottom = env.call_method(&all, jni_str!("getSystemWindowInsetBottom"), jni_sig!("()I"), &[])?.i()?;
            let bars = env.call_method(&all, jni_str!("getStableInsetBottom"), jni_sig!("()I"), &[])?.i()?;
            Ok(Insets {
                left: env.call_method(&all, jni_str!("getSystemWindowInsetLeft"), jni_sig!("()I"), &[])?.i()? as f32,
                top: env.call_method(&all, jni_str!("getSystemWindowInsetTop"), jni_sig!("()I"), &[])?.i()? as f32,
                right: env.call_method(&all, jni_str!("getSystemWindowInsetRight"), jni_sig!("()I"), &[])?.i()? as f32,
                bottom: bottom.min(bars) as f32,
                keyboard: bottom as f32,
            })
        }
    })
    .unwrap_or_default()
}

/// Leave the app running in the background, as Back does on an app's first
/// screen.
pub(crate) fn move_to_back() {
    with_activity(|env, activity| {
        env.call_method(activity, jni_str!("moveTaskToBack"), jni_sig!("(Z)Z"), &[JValue::Bool(true)])?;
        Ok(())
    });
}
