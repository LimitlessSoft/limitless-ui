//! What iOS needs beyond winit: a scene to show the window in, the parts of
//! the screen that are covered, the keyboard, the clipboard and the fonts.
//!
//! An iOS app is an ordinary program whose `main` calls `run`, in a bundle
//! with an `Info.plist`: `demos/ios` and `tools/ios.sh` show both.

use objc2::rc::Retained;
use objc2::runtime::NSObjectProtocol;
use objc2::{declare_class, mutability, ClassType, DeclaredClass};
use objc2_foundation::{CGRect, MainThreadMarker, NSObject};
use objc2_ui_kit::{
    UIApplication, UIApplicationState, UICoordinateSpace, UIResponder, UISceneDelegate, UIView, UIWindow,
    UIWindowScene, UIWindowSceneDelegate,
};
use winit::platform::ios::{StatusBarStyle, WindowExtIOS};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window as OsWindow;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::platform::view::Insets;

pub(crate) mod clipboard;
pub(crate) mod fonts;
pub(crate) mod keyboard;

declare_class!(
    /// Apps built with the SDK of iOS 27 or later must use scenes, or they
    /// don't start. winit doesn't, so the app's `Info.plist` names this class
    /// (`UISceneDelegateClassName`), and `show_in_scene` does the rest. There
    /// is nothing left to do here: winit gets the app's own notifications,
    /// which UIKit sends with scenes too.
    struct SceneDelegate;

    // SAFETY: UIResponder may be subclassed, and there is no `Drop`.
    unsafe impl ClassType for SceneDelegate {
        #[inherits(NSObject)]
        type Super = UIResponder;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "LimitlessUISceneDelegate";
    }

    impl DeclaredClass for SceneDelegate {}

    unsafe impl NSObjectProtocol for SceneDelegate {}
    unsafe impl UISceneDelegate for SceneDelegate {}
    unsafe impl UIWindowSceneDelegate for SceneDelegate {}
);

/// Before the event loop starts: UIKit looks the class up by its name.
pub(crate) fn init() {
    let _ = SceneDelegate::class();
}

/// winit's view, which fills the window.
fn view(os: &OsWindow) -> Option<Retained<UIView>> {
    let handle = os.window_handle().ok()?;
    let RawWindowHandle::UiKit(handle) = handle.as_raw() else { return None };
    // SAFETY: winit's view, which lives as long as `os`. winit only hands it
    // out on the main thread.
    Some(unsafe { handle.ui_view.cast::<UIView>().as_ref() }.retain())
}

fn ui_window(os: &OsWindow) -> Option<Retained<UIWindow>> {
    view(os)?.window()
}

/// Put `os` into the app's scene. Without one, it isn't shown. An app that
/// names no scenes in its `Info.plist` (older SDKs only) already has it there.
pub(crate) fn show_in_scene(os: &OsWindow) {
    let (Some(window), Some(mtm)) = (ui_window(os), MainThreadMarker::new()) else { return };
    // SAFETY: plain calls with valid objects, on the main thread.
    unsafe {
        if window.windowScene().is_some() {
            return;
        }
        let scenes = UIApplication::sharedApplication(mtm).connectedScenes();
        let Some(scene) = scenes.iter().find(|s| s.is_kind_of::<UIWindowScene>()) else {
            eprintln!("limitless-ui: iOS gave the app no scene to show its window in");
            return;
        };
        // Just checked what it is.
        let scene: Retained<UIWindowScene> = Retained::cast(scene.retain());
        window.setWindowScene(Some(&scene));
        window.setFrame(scene.coordinateSpace().bounds());
        window.makeKeyAndVisible();
    }
}

/// Whether the app is in the background, where iOS doesn't let it use the GPU.
pub(crate) fn in_background() -> bool {
    MainThreadMarker::new().is_some_and(|mtm| {
        // SAFETY: a plain call on the main thread.
        unsafe { UIApplication::sharedApplication(mtm).applicationState() == UIApplicationState::Background }
    })
}

/// How much of each edge of the screen the status bar, the camera, the home
/// indicator and the keyboard cover, in physical pixels.
pub(crate) fn insets(os: &OsWindow) -> Insets {
    let Some(window) = ui_window(os) else { return Insets::default() };
    let scale = os.scale_factor() as f32;
    let safe = window.safeAreaInsets();
    let keyboard = keyboard::frame().map_or(0.0, |on_screen| {
        let space = window.screen().coordinateSpace();
        let frame = rect(window.convertRect_fromCoordinateSpace(on_screen, &space));
        Insets::covered_by_keyboard(rect(window.bounds()), frame)
    });
    Insets {
        left: safe.left as f32 * scale,
        top: safe.top as f32 * scale,
        right: safe.right as f32 * scale,
        bottom: safe.bottom as f32 * scale,
        keyboard: keyboard * scale,
    }
}

fn rect(r: CGRect) -> Rect {
    Rect::new(Point::new(r.origin.x as f32, r.origin.y as f32), Size::new(r.size.width as f32, r.size.height as f32))
}

/// Keep the clock and the battery readable on `background`.
pub(crate) fn status_bar_on(os: &OsWindow, background: Color) {
    let light = u32::from(background.r) * 3 + u32::from(background.g) * 6 + u32::from(background.b) > 1280;
    os.set_preferred_status_bar_style(if light { StatusBarStyle::DarkContent } else { StatusBarStyle::LightContent });
}
