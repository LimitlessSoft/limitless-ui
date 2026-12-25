//! Shows a limitless-ui app on simulated phones, tablets and other screens,
//! on your desktop. Nothing is emulated: it is the same app, told that it
//! has a phone's screen, system bars, on-screen keyboard and touch.
//!
//! Use `run` in place of `limitless_ui::run`, and pass a function that builds
//! the main window: every device runs its own copy of the app.
//!
//! ```no_run
//! use limitless_ui::prelude::{Backend, Window};
//!
//! fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     let build = || Window::new("Hello");
//!     limitless_device_preview::run(build, &[Backend::Vulkan, Backend::Gl, Backend::Cpu])
//! }
//! ```
//!
//! The app then starts as always, or on the devices `LIMITLESS_UI_DEVICE`
//! names (see `Device::find_all`):
//!
//! ```sh
//! LIMITLESS_UI_DEVICE=pixel-9 cargo run
//! LIMITLESS_UI_DEVICE=pixel-9,ipad-mini,laptop cargo run
//! LIMITLESS_UI_DEVICE=all cargo run
//! ```
//!
//! With `LIMITLESS_UI_SCREENSHOTS` it saves a picture of the app on every
//! device in that folder instead of opening (see `Preview::screenshots`):
//!
//! ```sh
//! LIMITLESS_UI_SCREENSHOTS=shots cargo run
//! ```
//!
//! `Preview` always shows devices. The copies share the theme, the UI scale
//! and whatever the app itself keeps in statics; the rest is their own.

mod board;
mod device;
mod keyboard;
mod screenshots;
mod stage;

use std::cell::Cell;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use limitless_ui::prelude::*;

use board::Board;
pub use device::{Camera, Device, Kind};
use stage::Event;

/// Names the devices `run` shows the app on.
pub const VARIABLE: &str = "LIMITLESS_UI_DEVICE";

/// Names the folder `run` saves screenshots in, instead of opening the app.
pub const SCREENSHOTS: &str = "LIMITLESS_UI_SCREENSHOTS";

/// `limitless_ui::run` with the window `app` builds, on simulated devices if
/// `LIMITLESS_UI_DEVICE` names any. An error if there is no such device.
///
/// If `LIMITLESS_UI_SCREENSHOTS` names a folder, saves screenshots there and
/// returns: of the devices named, or of all.
pub fn run(app: impl Fn() -> Window + 'static, backends: &[Backend]) -> Result<(), Box<dyn Error>> {
    let devices = match std::env::var(VARIABLE) {
        Ok(names) => Device::find_all(&names)?,
        Err(_) => Vec::new(),
    };
    if let Some(folder) = std::env::var_os(SCREENSHOTS).filter(|folder| !folder.is_empty()) {
        let saved = Preview::new(app).devices(devices).screenshots(&folder)?;
        println!("Saved {} screenshots in {}", saved.len(), Path::new(&folder).display());
        return Ok(());
    }
    if devices.is_empty() {
        return limitless_ui::run(app(), backends);
    }
    Preview::new(app).devices(devices).run(backends)
}

/// An app shown on one or more simulated devices, side by side, next to
/// controls to pick others, turn them, and so on.
///
/// The mouse acts as a finger: drag to swipe, hold for the context menu.
/// Escape is the Back button. Windows the app shows open as pages on the
/// device, as they do on a phone.
pub struct Preview {
    app: Box<dyn Fn() -> Window>,
    devices: Vec<Device>,
}

impl Preview {
    /// `app` builds the app's main window. It runs once for every device.
    pub fn new(app: impl Fn() -> Window + 'static) -> Self {
        Preview { app: Box::new(app), devices: Vec::new() }
    }

    /// The device to start with (default: the first of `Device::all`).
    pub fn device(self, device: Device) -> Self {
        self.devices([device])
    }

    /// Several devices to start with.
    pub fn devices(mut self, devices: impl IntoIterator<Item = Device>) -> Self {
        self.devices = devices.into_iter().collect();
        self
    }

    /// Show it, and block until it is closed. `backends` is how to draw, as
    /// for `limitless_ui::run`.
    pub fn run(self, backends: &[Backend]) -> Result<(), Box<dyn Error>> {
        let (window, _board) = self.window();
        limitless_ui::run(window, backends)
    }

    /// Save pictures of the app in `folder`, without opening a window, and
    /// return the files. Nothing has to be on screen, so it works on a
    /// server too.
    ///
    /// Each device gets a picture of its screen, `pixel-9.png`, and a phone
    /// or tablet another one turned, `pixel-9-landscape.png`. With several
    /// devices, `overview.png` has them all side by side. Files with these
    /// names are replaced. The devices are those given, or all of them.
    ///
    /// They show how the app starts, about a second after. For another page
    /// or theme, let the function that builds the window open or set it, and
    /// use another folder:
    ///
    /// ```no_run
    /// # use limitless_device_preview::Preview;
    /// # use limitless_ui::prelude::*;
    /// # fn main_window() -> Window { Window::new("App") }
    /// let dark = || {
    ///     set_theme(Theme::dark());
    ///     main_window()
    /// };
    /// Preview::new(dark).screenshots("shots/dark")?;
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn screenshots(self, folder: impl AsRef<Path>) -> Result<Vec<PathBuf>, Box<dyn Error>> {
        let devices = if self.devices.is_empty() { Device::all().collect() } else { self.devices };
        screenshots::save(Text::load_default()?, self.app, &devices, folder.as_ref())
    }

    fn window(self) -> (Window, Board) {
        let width = if self.devices.len() > 1 { 1400.0 } else { 760.0 };
        let window = Window::new("Device preview").size(width, 900.0);
        let board = Board::new(self.app, &self.devices);
        let layout = DockPanel::new().resizable(false).spacing(0.0).padding(0.0);
        layout.add_docked(&controls(&window, &board), Dock::Right);
        layout.add(&board);
        window.add(&layout);
        board.selected().focus();
        (window, board)
    }
}

const SCALES: [f32; 6] = [0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

/// The column of controls beside the devices. Those for one device are for
/// the selected one.
fn controls(window: &Window, board: &Board) -> Stack {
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
    let hint =
        Label::new("The mouse is your finger: drag to swipe, hold for a menu. Esc is Back.").muted(true).wrap(true);

    // A button half the column wide.
    let half = |text: &str| Button::new(text).min_width(96.0);
    let (add, remove) = (half("Add"), half("Remove"));
    let (all, only) = (half("Show all"), half("Only this"));

    // Show in the controls what the selected device has. Setting a control's value
    // from here must not count as the user changing it.
    let updating = Rc::new(Cell::new(false));
    let update: Rc<dyn Fn()> = {
        let (board, devices, width, height) = (board.clone(), devices.clone(), width.clone(), height.clone());
        let (back, keyboard, updating) = (back.clone(), keyboard.clone(), updating.clone());
        let (hint, remove, all, only) = (hint.clone(), remove.clone(), all.clone(), only.clone());
        Rc::new(move || {
            updating.set(true);
            let (stage, stages) = (board.selected(), board.stages());
            let device = stage.device();
            let (w, h) = device.size(stage.is_turned());
            let known = Device::all().position(|d| d == device);
            devices.set_selected(Some(known.unwrap_or(Device::all().count())));
            width.set_value(f64::from(w));
            height.set_value(f64::from(h));
            back.set_enabled(device.is_touch());
            let touch = stages.iter().any(|s| s.device().is_touch());
            keyboard.set_enabled(touch);
            hint.set_visible(touch);
            remove.set_enabled(stages.len() > 1);
            only.set_enabled(stages.len() > 1);
            all.set_enabled(Device::all().any(|d| !stages.iter().any(|s| s.device() == d)));
            updating.set(false);
            stage.focus();
        })
    };
    update();

    devices.on_change({
        let (board, update, updating) = (board.clone(), update.clone(), updating.clone());
        move |combo| {
            if updating.get() {
                return;
            }
            let device = combo.selected_index().and_then(|i| Device::all().nth(i));
            // "Custom" starts from the size showing.
            let stage = board.selected();
            let now = stage.device();
            stage.set_device(device.unwrap_or(Device::custom(now.width, now.height)));
            update();
        }
    });
    for side in [&width, &height] {
        let (board, update, updating) = (board.clone(), update.clone(), updating.clone());
        let (width, height) = (width.clone(), height.clone());
        side.on_change(move |_, _| {
            if updating.get() {
                return;
            }
            let stage = board.selected();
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
        let (board, update) = (board.clone(), update.clone());
        move |_| {
            board.selected().turn();
            update();
        }
    });
    back.on_click({
        let board = board.clone();
        move |_| {
            board.selected().back();
            board.selected().focus();
        }
    });
    let actions = Stack::horizontal().spacing(8.0).padding(0.0);
    actions.add(&turn);
    actions.add(&back);
    column.add(&actions);

    column.add(&heading("Side by side"));
    type Change = fn(&Board);
    let several: [(&Button, Change); 4] = [
        (&add, Board::add_another),
        (&remove, Board::remove_selected),
        (&all, Board::add_all),
        (&only, Board::keep_selected),
    ];
    for (button, change) in several {
        let (board, update) = (board.clone(), update.clone());
        button.on_click(move |_| {
            change(&board);
            update();
        });
    }
    for pair in [[&add, &remove], [&all, &only]] {
        let row = Stack::horizontal().spacing(8.0).padding(0.0);
        pair.iter().for_each(|button| row.add(*button));
        column.add(&row);
    }

    column.add(&heading("All devices"));
    keyboard.on_change({
        let board = board.clone();
        move |_, on| {
            board.set_keyboard(on);
            board.selected().focus();
        }
    });
    column.add(&keyboard);

    column.add(&heading("Theme"));
    let own = theme::base();
    let themes = ComboBox::new(["The app's own", "Dark", "Light"]).selected(0).width(200.0);
    themes.on_change({
        let board = board.clone();
        move |combo| {
            set_theme(match combo.selected_index() {
                Some(1) => Theme::dark(),
                Some(2) => limitless_theme_light::theme(),
                _ => (*own).clone(),
            });
            board.selected().focus();
        }
    });
    column.add(&themes);

    column.add(&heading("UI scale"));
    let names = SCALES.map(|s| format!("{:.0}%", s * 100.0));
    let scales = ComboBox::new(names).selected(1).placeholder("Other").width(200.0);
    scales.on_change({
        let board = board.clone();
        move |combo| {
            if let Some(i) = combo.selected_index() {
                set_scale(SCALES[i]);
            }
            board.selected().focus();
        }
    });
    column.add(&scales);

    column.add(&hint);

    board.listen({
        let window = window.clone();
        move |event| match event {
            Event::Pressed => update(),
            Event::BackOut => {
                Toast::new("Back leaves the app here").id("back").show(&window);
            }
            Event::Scale(now) => scales.set_selected(SCALES.iter().position(|s| (s - now).abs() < 0.001)),
        }
    });
    column
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::time::Instant;

    #[test]
    fn shows_the_app_on_every_device() {
        let text = Text::from_bytes(include_bytes!("../../../tests/fonts/DejaVuSans.ttf").to_vec()).unwrap();
        let mut screen = limitless_ui::Offscreen::new(text);
        // Fills the window, and is red.
        let app = Window::new("app");
        app.add(&Panel::new().background(Color::rgb(0xFF0000)));
        let (window, board) = Preview::new(move || app.clone()).window();
        let stage = board.selected();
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
        let (window, board) = Preview::new(move || app.clone()).window();
        let stage = board.selected();
        let left = Rc::new(Cell::new(0));
        let count = left.clone();
        board.listen(move |event| {
            if let Event::BackOut = event {
                count.set(count.get() + 1);
            }
        });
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

    #[test]
    fn side_by_side_each_has_its_own_app() {
        let text = Text::from_bytes(include_bytes!("../../../tests/fonts/DejaVuSans.ttf").to_vec()).unwrap();
        let mut screen = limitless_ui::Offscreen::new(text);
        // The text field of every copy, and something only copies hold.
        let (fields, token) = (Rc::new(RefCell::new(Vec::new())), Rc::new(()));
        let app = {
            let (fields, token) = (fields.clone(), token.clone());
            move || {
                let window = Window::new("app");
                let field = TextBox::new();
                window.add(&field);
                fields.borrow_mut().push(field);
                let token = token.clone();
                every(std::time::Duration::from_secs(1), move || drop(token.clone()));
                window
            }
        };
        let copies = Rc::strong_count(&token);
        let devices = Device::find_all("pixel-9,ipad-mini,laptop").unwrap();
        let (window, board) = Preview::new(app).devices(devices).window();
        let mut draw = || drop(screen.render(Backend::Cpu, &window, 1400, 900, 1.0, Instant::now()).unwrap());
        draw();
        assert_eq!(fields.borrow().len(), 3);
        assert_eq!(Rc::strong_count(&token), copies + 3);

        // Press the second one: it is selected, and typing goes there only.
        let r = board.stages()[1].rect();
        drop(board.drag_start(Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0)));
        assert!(board.selected().is(&board.stages()[1]));
        fields.borrow().iter().for_each(|field| field.focus());
        board.selected().key(&Key::Text("hi".into()));
        let typed: Vec<String> = fields.borrow().iter().map(|f| f.text()).collect();
        assert_eq!(typed, ["", "hi", ""]);
        // Each has its own keyboard, except the laptop.
        draw();
        let keyboards: Vec<bool> = board.stages().iter().map(|s| s.keyboard_shows()).collect();
        assert_eq!(keyboards, [true, true, false]);

        // Another one is of a kind that doesn't show yet, and is selected.
        board.add_another();
        assert_eq!(board.selected().device().name, "Pixel 9 Pro Fold, open");
        draw();
        let removed = board.selected().downgrade();
        board.remove_selected();
        assert!(removed.upgrade().is_none(), "its app has ended");
        assert_eq!(board.selected().device().name, "Laptop");
        // All of them, keeping the selection; then only that one.
        board.add_all();
        assert_eq!(board.stages().len(), Device::all().count());
        assert_eq!(board.selected().device().name, "Laptop");
        draw();
        board.keep_selected();
        board.remove_selected(); // the last one stays
        let names: Vec<&str> = board.stages().iter().map(|s| s.device().name).collect();
        assert_eq!(names, ["Laptop"]);
    }

    #[test]
    fn another_device_keeps_the_theme_and_scale() {
        let app = || {
            set_theme(Theme::dark());
            set_scale(1.0);
            Window::new("app")
        };
        let (_window, board) = Preview::new(app).window();
        let light = limitless_theme_light::theme();
        set_theme(light.clone());
        set_scale(1.5);
        board.add_another();
        assert_eq!(theme::base().background, light.background);
        assert_eq!(scale::scale(), 1.5);
        set_scale(1.0);
    }
}
