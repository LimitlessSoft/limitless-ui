//! Pictures of an app on every device, without opening a window.

use std::error::Error;
use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use limitless_ui::prelude::*;
use limitless_ui::Offscreen;

use crate::board::Board;
use crate::device::Device;
use crate::stage::Stage;

/// Pixels per logical pixel, about what phones and tablets have.
const DENSITY: f32 = 2.0;
/// The size of the picture of all devices, in logical pixels.
const OVERVIEW: (f32, f32) = (1600.0, 1000.0);

/// Draws one window after another, on a clock of its own.
struct Studio {
    screen: Offscreen,
    now: Instant,
}

impl Studio {
    /// What `window` shows once it had time for its first timers and
    /// animations. Drawn by the CPU, so with the same font
    /// it is the same on every machine.
    fn shoot(&mut self, window: &Window, (w, h): (f32, f32)) -> Result<Picture, String> {
        let (w, h) = ((w * DENSITY).round() as u32, (h * DENSITY).round() as u32);
        let mut pixels = Vec::new();
        for _ in 0..3 {
            self.screen.advance(self.now);
            pixels = self.screen.render(Backend::Cpu, window, w, h, DENSITY, self.now)?;
            self.now += Duration::from_millis(500);
        }
        Ok(Picture { w, h, pixels })
    }
}

struct Picture {
    w: u32,
    h: u32,
    /// 0RGB, row by row.
    pixels: Vec<u32>,
}

impl Picture {
    fn save(&self, path: &Path) -> Result<(), Box<dyn Error>> {
        let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), self.w, self.h);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let rgb: Vec<u8> = self.pixels.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&rgb)?;
        writer.finish()?;
        Ok(())
    }
}

/// See `Preview::screenshots`.
pub fn save(
    text: Text,
    build: Box<dyn Fn() -> Window>,
    devices: &[Device],
    folder: &Path,
) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let mut studio = Studio { screen: Offscreen::new(text), now: Instant::now() };
    let mut saved = Vec::new();
    let mut keep = |picture: Picture, name: String| -> Result<(), Box<dyn Error>> {
        let path = folder.join(name + ".png");
        picture.save(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        saved.push(path);
        Ok(())
    };
    for (i, device) in devices.iter().enumerate() {
        if devices[..i].contains(device) {
            continue;
        }
        studio.now = Instant::now();
        let stage = Stage::new(&*build, *device);
        stage.set_bare(true);
        let window = Window::new("Screenshot").decorations(Decorations::System);
        window.add(&stage);
        keep(studio.shoot(&window, device.size(false))?, file_name(device, false))?;
        if device.is_touch() {
            stage.turn();
            keep(studio.shoot(&window, device.size(true))?, file_name(device, true))?;
        }
    }
    if devices.len() > 1 {
        studio.now = Instant::now();
        let board = Board::new(build, devices);
        board.stages().iter().for_each(|stage| stage.set_named(Some(false)));
        let window = Window::new("Screenshots").decorations(Decorations::System);
        window.add(&board);
        keep(studio.shoot(&window, OVERVIEW)?, "overview".into())?;
    }
    Ok(saved)
}

/// Such as `pixel-9`, `pixel-9-landscape` or `custom-600x900`.
fn file_name(device: &Device, turned: bool) -> String {
    let words = device.name.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty());
    let mut name = words.collect::<Vec<_>>().join("-").to_lowercase();
    if !Device::all().any(|d| d == *device) {
        name += &format!("-{:.0}x{:.0}", device.width, device.height);
    }
    match (turned, device.width > device.height) {
        (false, _) => name,
        (true, false) => name + "-landscape",
        (true, true) => name + "-portrait",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder that is gone when the test ends.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            Folder(std::env::temp_dir().join(format!("limitless-{name}-{}", std::process::id())))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn text() -> Text {
        Text::from_bytes(include_bytes!("../../../tests/fonts/DejaVuSans.ttf").to_vec()).unwrap()
    }

    /// Width, height and RGB of a PNG file.
    fn load(path: &Path) -> (u32, u32, Vec<u8>) {
        let mut reader = png::Decoder::new(std::io::BufReader::new(File::open(path).unwrap())).read_info().unwrap();
        let mut rgb = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut rgb).unwrap();
        (info.width, info.height, rgb)
    }

    #[test]
    fn saves_every_device_upright_and_turned() {
        let folder = Folder::new("screenshots");
        // Red, once a timer ran: what an app loads as it starts is there.
        let app = || {
            let window = Window::new("app");
            let panel = Panel::new();
            window.add(&panel);
            after(Duration::from_millis(100), move || {
                panel.add(&Panel::new().background(Color::rgb(0xFF0000)));
            });
            window
        };
        let devices = Device::find_all("iphone-se,laptop,900x600,iphone-se").unwrap();
        let saved = save(text(), Box::new(app), &devices, &folder.0).unwrap();
        let names: Vec<&str> = saved.iter().map(|p| p.file_name().unwrap().to_str().unwrap()).collect();
        assert_eq!(
            names,
            [
                "iphone-se.png",
                "iphone-se-landscape.png",
                "laptop.png",
                "custom-900x600.png",
                "custom-900x600-portrait.png",
                "overview.png"
            ]
        );
        let sizes: Vec<(u32, u32)> = saved.iter().map(|p| load(p)).map(|(w, h, _)| (w, h)).collect();
        assert_eq!(sizes, [(750, 1334), (1334, 750), (2732, 1536), (1800, 1200), (1200, 1800), (3200, 2000)]);
        // The app reaches every edge of a screen without bars: no frame.
        let (w, h, laptop) = load(&saved[2]);
        for (x, y) in [(w / 2, 0), (w / 2, h - 1), (0, h / 2), (w - 1, h / 2)] {
            let i = (y * w + x) as usize * 3;
            assert_eq!(laptop[i..i + 3], [0xFF, 0, 0], "at {x}, {y}");
        }
        let (_, _, overview) = load(&saved[5]);
        assert!(overview.chunks(3).any(|p| p == [0xFF, 0, 0]));
    }

    #[test]
    fn says_which_folder_it_cannot_write() {
        let folder = Folder::new("not-a-folder");
        std::fs::write(&folder.0, "a file").unwrap();
        let error = save(text(), Box::new(|| Window::new("app")), &[], &folder.0).unwrap_err().to_string();
        let _ = std::fs::remove_file(&folder.0);
        assert!(error.contains("not-a-folder"), "{error}");
    }

    #[test]
    fn every_device_has_its_own_file() {
        let mut names: Vec<String> = Device::all().map(|d| file_name(&d, false)).collect();
        assert_eq!(names[8], "pixel-9-pro-fold-open");
        names.sort();
        names.dedup();
        assert_eq!(names.len(), Device::all().count());
    }
}
