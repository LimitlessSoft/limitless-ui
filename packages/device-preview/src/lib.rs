//! Shows a limitless-ui app on simulated phones, tablets and other screens,
//! on your desktop. Nothing is emulated: it is the same app, told that it
//! has a phone's screen, system bars, on-screen keyboard and touch.
//!
//! Use `run` in place of `limitless_ui::run`:
//!
//! ```no_run
//! use limitless_ui::prelude::{Backend, Window};
//!
//! fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     let window = Window::new("Hello");
//!     limitless_device_preview::run(window, &[Backend::Vulkan, Backend::Gl, Backend::Cpu])
//! }
//! ```
//!
//! The app then starts as always, or on a device if `LIMITLESS_UI_DEVICE`
//! names one (see `Device::find`):
//!
//! ```sh
//! LIMITLESS_UI_DEVICE=pixel-9 cargo run
//! ```
//!
//! `Preview` always shows the device.

mod device;
mod keyboard;
mod stage;

use std::cell::Cell;
use std::error::Error;
use std::rc::Rc;

use limitless_ui::prelude::*;

pub use device::{Camera, Device, Kind};
use stage::Stage;

/// Names the device `run` shows the app on.
pub const VARIABLE: &str = "LIMITLESS_UI_DEVICE";

/// `limitless_ui::run`, on a simulated device if `LIMITLESS_UI_DEVICE` names
/// one. An error if there is no such device.
pub fn run(main: Window, backends: &[Backend]) -> Result<(), Box<dyn Error>> {
    match std::env::var(VARIABLE) {
        Ok(name) if !name.trim().is_empty() => Preview::new(main).device(Device::find(&name)?).run(backends),
        _ => limitless_ui::run(main, backends),
    }
}

/// An app shown on a simulated device, next to controls to pick another
/// one, turn it, and so on.
///
/// The mouse acts as a finger: drag to swipe, hold for the context menu.
/// Escape is the Back button. Windows the app shows open as pages on the
/// device, as they do on a phone.
pub struct Preview {
    app: Window,
    device: Device,
}

impl Preview {
    pub fn new(app: Window) -> Self {
        Preview { app, device: Device::all().next().expect("the list has devices") }
    }

    /// The device to start with (default: the first of `Device::all`).
    pub fn device(mut self, device: Device) -> Self {
        self.device = device;
        self
    }

    /// Show it, and block until it is closed. `backends` is how to draw, as
    /// for `limitless_ui::run`.
    pub fn run(self, backends: &[Backend]) -> Result<(), Box<dyn Error>> {
        let (window, _stage) = self.window();
        limitless_ui::run(window, backends)
    }

    fn window(self) -> (Window, Stage) {
        let window = Window::new("Device preview").size(760.0, 900.0);
        let stage = Stage::new(self.app, self.device);
        let layout = DockPanel::new().resizable(false).spacing(0.0).padding(0.0);
        layout.add_docked(&controls(&window, &stage), Dock::Right);
        layout.add(&stage);
        window.add(&layout);
        stage.focus();
        (window, stage)
    }
}

const SCALES: [f32; 6] = [0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

/// The column of controls beside the device.
fn controls(window: &Window, stage: &Stage) -> Stack {
    let column = Stack::vertical().spacing(8.0).padding(16.0).width(Sizing::Fixed(232.0));
    let heading = |text: &str| Label::new(text).muted(true);

    let mut devices = ComboBox::new(Device::all().map(|d| d.name).chain(["Custom"])).max_visible(18).width(200.0);
    for (first, title) in Device::groups() {
        devices = devices.group(first, title);
    }
    let devices = devices.group(Device::all().count(), "Any size");
    let side = || {
        let (min, max) = device::SIDES;
        NumberBox::new().range(f64::from(min), f64::from(max)).step(10.0).decimals(0).width(96.0)
    };
    let (width, height) = (side(), side());
    let back = Button::new("Back");
    let keyboard = Switch::new("On-screen keyboard").on(true);
    let hint = Label::new("The mouse is your finger: drag to swipe, hold for a menu. Esc is Back.").muted(true).wrap(true);

    // Show in the controls what the stage has. Setting a control's value
    // from here must not count as the user changing it.
    let updating = Rc::new(Cell::new(false));
    let update: Rc<dyn Fn()> = {
        let (stage, devices, width, height) = (stage.clone(), devices.clone(), width.clone(), height.clone());
        let (back, keyboard, updating) = (back.clone(), keyboard.clone(), updating.clone());
        let hint = hint.clone();
        Rc::new(move || {
            updating.set(true);
            let device = stage.device();
            let (w, h) = device.size(stage.is_turned());
            let known = Device::all().position(|d| d == device);
            devices.set_selected(Some(known.unwrap_or(Device::all().count())));
            width.set_value(f64::from(w));
            height.set_value(f64::from(h));
            back.set_enabled(device.is_touch());
            keyboard.set_enabled(device.is_touch());
            hint.set_visible(device.is_touch());
            updating.set(false);
            stage.focus();
        })
    };
    update();

    devices.on_change({
        let (stage, update, updating) = (stage.clone(), update.clone(), updating.clone());
        move |combo| {
            if updating.get() {
                return;
            }
            let device = combo.selected_index().and_then(|i| Device::all().nth(i));
            // "Custom" starts from the size showing.
            let now = stage.device();
            stage.set_device(device.unwrap_or(Device::custom(now.width, now.height)));
            update();
        }
    });
    for side in [&width, &height] {
        let (stage, update, updating) = (stage.clone(), update.clone(), updating.clone());
        let (width, height) = (width.clone(), height.clone());
        side.on_change(move |_, _| {
            if updating.get() {
                return;
            }
            let (w, h) = (width.get() as f32, height.get() as f32);
            let (w, h) = if stage.is_turned() { (h, w) } else { (w, h) };
            if (w, h) != stage.device().size(false) {
                stage.set_device(Device::custom(w, h));
                update();
            }
        });
    }
    column.add(&heading("Device"));
    column.add(&devices);
    let size = Stack::horizontal().spacing(8.0).padding(0.0);
    size.add(&width);
    size.add(&height);
    column.add(&size);

    let turn = Button::new("Rotate");
    turn.on_click({
        let (stage, update) = (stage.clone(), update.clone());
        move |_| {
            stage.turn();
            update();
        }
    });
    back.on_click({
        let stage = stage.clone();
        move |_| {
            stage.back();
            stage.focus();
        }
    });
    let actions = Stack::horizontal().spacing(8.0).padding(0.0);
    actions.add(&turn);
    actions.add(&back);
    column.add(&actions);
    keyboard.on_change({
        let stage = stage.clone();
        move |_, on| {
            stage.set_keyboard(on);
            stage.focus();
        }
    });
    column.add(&keyboard);

    column.add(&heading("Theme"));
    let own = theme::base();
    let themes = ComboBox::new(["The app's own", "Dark", "Light"]).selected(0).width(200.0);
    themes.on_change({
        let stage = stage.clone();
        move |combo| {
            set_theme(match combo.selected_index() {
                Some(1) => Theme::dark(),
                Some(2) => limitless_theme_light::theme(),
                _ => (*own).clone(),
            });
            stage.focus();
        }
    });
    column.add(&themes);

    column.add(&heading("UI scale"));
    let names = SCALES.map(|s| format!("{:.0}%", s * 100.0));
    let scales = ComboBox::new(names).selected(1).placeholder("Other").width(200.0);
    scales.on_change({
        let stage = stage.clone();
        move |combo| {
            if let Some(i) = combo.selected_index() {
                set_scale(SCALES[i]);
            }
            stage.focus();
        }
    });
    stage.on_scale({
        let scales = scales.clone();
        move |now| scales.set_selected(SCALES.iter().position(|s| (s - now).abs() < 0.001))
    });
    column.add(&scales);

    column.add(&hint);

    stage.on_back_out({
        let window = window.clone();
        move || {
            Toast::new("Back leaves the app here").id("back").show(&window);
        }
    });
    column
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn shows_the_app_on_every_device() {
        let text = Text::from_bytes(include_bytes!("../../../tests/fonts/DejaVuSans.ttf").to_vec()).unwrap();
        let mut screen = limitless_ui::Offscreen::new(text);
        // Fills the window, and is red.
        let app = Window::new("app");
        app.add(&Panel::new().background(Color::rgb(0xFF0000)));
        let (window, stage) = Preview::new(app).window();
        for device in Device::all().chain([Device::custom(300.0, 300.0)]) {
            for _ in 0..2 {
                stage.set_device(device);
                stage.turn();
                let (w, h) = (760, 900);
                let pixels = screen.render(Backend::Cpu, &window, w, h, 1.0, Instant::now()).unwrap();
                let red = pixels.iter().enumerate().filter(|(_, p)| **p == 0xFF0000).map(|(i, _)| i % w as usize);
                let (left, right) = red.fold((usize::MAX, 0), |(l, r), x| (l.min(x), r.max(x)));
                assert!(left < right, "{} shows nothing", device.name);
                // Beside the controls, not under them.
                assert!(left > 16 && right < 760 - 232 - 16, "{}: {left}..{right}", device.name);
            }
        }
    }

    #[test]
    fn keyboard_and_back() {
        let text = Text::from_bytes(include_bytes!("../../../tests/fonts/DejaVuSans.ttf").to_vec()).unwrap();
        let mut screen = limitless_ui::Offscreen::new(text);
        let app = Window::new("app");
        let field = TextBox::new();
        app.add(&field);
        let (window, stage) = Preview::new(app).window();
        let left = Rc::new(Cell::new(0));
        let count = left.clone();
        stage.on_back_out(move || count.set(count.get() + 1));
        let mut draw = || drop(screen.render(Backend::Cpu, &window, 760, 900, 1.0, Instant::now()).unwrap());
        draw();
        assert!(!stage.keyboard_shows());
        field.focus();
        draw();
        assert!(stage.keyboard_shows());
        // Typed on either keyboard.
        stage.press_key(keyboard::Cap::Shift);
        stage.press_key(keyboard::Cap::Char('H'));
        stage.key(&Key::Text("i".into()));
        assert_eq!(field.text(), "Hi");
        // Back closes the keyboard first, then leaves the app.
        stage.key(&Key::Escape);
        draw();
        assert!(!stage.keyboard_shows());
        assert_eq!(left.get(), 0);
        stage.key(&Key::Escape);
        assert_eq!(left.get(), 1);
        // A computer has neither.
        stage.set_device(Device::find("laptop").unwrap());
        stage.set_keyboard(true);
        draw();
        assert!(!stage.keyboard_shows());
    }
}
