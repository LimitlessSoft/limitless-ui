//! A picture of an interface, without a window.

use std::time::{Duration, Instant};

use limitless_ui::prelude::*;
use limitless_ui::Offscreen;

use crate::error::Error;
use crate::ui::Ui;

/// The largest width and height of a picture.
const MOST: u32 = 8192;

/// What `source` looks like in a window of this size, as a PNG file: for
/// tests, documentation and AI tools. Uses the system's font, and the current
/// theme if `theme` is `None`.
///
/// Nothing is opened, so it also works on a server. Drawn by the CPU, so with
/// the same font the picture is the same on every machine (but for a moving
/// `Loader`). If the file has no
/// widget at the top but a `Dialog`, `Drawer`, `Menu`, `Popover` or `Toast`, it shows the
/// first of those.
pub fn render_png(source: &str, width: u32, height: u32, theme: Option<Theme>) -> Result<Vec<u8>, Error> {
    let ui = Ui::parse(source)?;
    ui.without_app();
    ui.render_png(width, height, theme)
}

impl Ui {
    /// What this looks like in a window of this size, as a PNG file (see the
    /// function `render_png`).
    ///
    /// An error if its `root` is in a window already.
    pub fn render_png(&self, width: u32, height: u32, theme: Option<Theme>) -> Result<Vec<u8>, Error> {
        if !(1..=MOST).contains(&width) || !(1..=MOST).contains(&height) {
            return Err(Error::placeless(format!("a picture is 1 to {MOST} pixels wide and high"), None));
        }
        if self.root().find_window().is_some() {
            return Err(Error::placeless("this interface is in a window already", None));
        }
        let text = Text::load_default().map_err(|e| Error::placeless(e, None))?;
        let before = theme.map(|theme| {
            let before = theme::base();
            set_theme(theme);
            before
        });
        let pixels = self.pixels(text, width, height);
        if let Some(before) = before {
            set_theme((*before).clone());
        }
        let png = pixels.and_then(|pixels| encode(&pixels, width, height).map_err(|e| e.to_string()));
        png.map_err(|e| Error::placeless(e, None))
    }

    /// 0RGB, row by row.
    fn pixels(&self, text: Text, width: u32, height: u32) -> Result<Vec<u32>, String> {
        let window = Window::new("Picture").decorations(Decorations::System);
        let root = self.root();
        window.add(&root);
        let mut screen = Offscreen::new(text);
        let mut now = Instant::now();
        let mut pixels = Vec::new();
        // Time for what comes up slowly, such as dialogs and charts.
        for i in 0..4 {
            // Over a window that has its place, for what opens beside a widget.
            if i == 1 && !self.has_root() {
                self.show_overlay(&window);
            }
            screen.advance(now);
            pixels = screen.render(Backend::Cpu, &window, width, height, 1.0, now)?;
            now += Duration::from_millis(500);
        }
        window.remove(&root);
        Ok(pixels)
    }

    fn show_overlay(&self, window: &Window) {
        let Some(overlay) = self.overlay() else { return };
        if let Some(dialog) = overlay.get::<Dialog>() {
            dialog.show(window);
        } else if let Some(drawer) = overlay.get::<Drawer>() {
            drawer.show(window);
        } else if let Some(menu) = overlay.get::<Menu>() {
            menu.open_at(window, Point::new(16.0, 16.0));
        } else if let Some(popover) = overlay.get::<Popover>() {
            popover.open(&self.root());
        } else if let Some(toast) = overlay.get::<Toast>() {
            toast.show(window);
        }
    }
}

fn encode(pixels: &[u32], width: u32, height: u32) -> Result<Vec<u8>, png::EncodingError> {
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let rgb: Vec<u8> = pixels.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&rgb)?;
    writer.finish()?;
    Ok(file)
}
