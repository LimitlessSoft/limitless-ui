//! GPU audit: draws every example variant with the CPU and with each GPU
//! backend, offscreen, and compares the pixels. No window opens.
//!
//! ```text
//! cargo run --release --example general -- --gpu-audit [options] [filter]
//!   --backend vulkan|gl|metal|dx12   only this GPU backend (default: all that work)
//!   --scale 1.5                      only this scale (default: 1 and 1.5)
//!   --theme dark|light               only this theme (default: both)
//!   --out DIR                        CPU, GPU and diff PNGs of pages over
//!                                    tolerance (default: target/gpu-audit)
//!   --save                           save PNGs of every page, not just those
//!   filter                           only examples whose "Page/Variant"
//!                                    contains this text (case ignored)
//! ```
//!
//! Besides the examples, it draws the whole demo window showing each page,
//! and a few open popups, menus, dialogs and toasts (`OVERLAYS`).
//!
//! Prints one line per page, variant, theme and scale: pixels differing by
//! more than 8 levels in a channel, and the largest difference. A page is
//! over tolerance with more than 4 such pixels (as in the GPU unit test
//! `gpu_matches_cpu`). Exits with 1 if any page is, 0 otherwise, also when
//! there is no GPU (it says so and skips).

use std::time::Instant;

use limitless_ui::prelude::*;
use limitless_ui::Offscreen;

/// Logical size of the window each page is drawn in.
const SIZE: (f32, f32) = (960.0, 720.0);
/// How long after the first frame pages are compared.
const ANIMATED: std::time::Duration = std::time::Duration::from_millis(100);
/// Pixels allowed to differ by more than `LEVELS`.
const TOLERANCE: usize = 4;
const LEVELS: u32 = 8;

pub fn run(args: &[String]) -> i32 {
    let mut backends = vec![Backend::Vulkan, Backend::Metal, Backend::Dx12, Backend::Gl];
    let mut scales = vec![1.0, 1.5];
    let mut themes: Vec<(&str, fn() -> Theme)> = vec![("dark", Theme::dark), ("light", limitless_theme_light::theme)];
    let mut out = std::path::PathBuf::from("target/gpu-audit");
    let mut filter = String::new();
    let mut save_all = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().cloned().unwrap_or_default();
        match a.as_str() {
            "--backend" => {
                let v = value().to_lowercase();
                backends.retain(|b| b.to_string().to_lowercase().contains(&v));
            }
            "--scale" => scales = vec![value().parse().expect("--scale takes a number")],
            "--theme" => {
                let v = value();
                themes.retain(|(name, _)| *name == v);
            }
            "--out" => out = value().into(),
            "--save" => save_all = true,
            _ => filter = a.to_lowercase(),
        }
    }

    let text = match Text::load_default() {
        Ok(t) => t,
        Err(e) => {
            eprintln!("gpu audit: no font: {e}");
            return 1;
        }
    };
    let mut screen = Offscreen::new(text);
    let gpus: Vec<Backend> = backends
        .into_iter()
        .filter(|&b| match screen.device(b) {
            Ok(name) => {
                println!("{b}: {name}");
                true
            }
            Err(e) => {
                println!("{b}: skipped: {e}");
                false
            }
        })
        .collect();
    if gpus.is_empty() {
        println!("no GPU: nothing to compare, skipping");
        return 0;
    }
    std::fs::create_dir_all(&out).expect("can't create the output directory");

    let mut failed = 0;
    let mut total = 0;
    println!(
        "{:<44} {:<6} {:<5} {:<7} {:>7} {:>5}",
        "page/variant", "theme", "scale", "backend", "pixels", "worst"
    );
    for (theme_name, theme) in &themes {
        set_theme(theme());
        let mut pages_shown: Vec<(String, Window, Option<Box<dyn Fn()>>)> = Vec::new();
        for (_, _, list) in crate::examples() {
            for (page, _, variants) in list {
                // Each variant on its own, then the whole demo window
                // showing the page (menu, tabs, code view).
                let pages = variants.iter().map(|&(variant, build)| {
                    let name = if variant.is_empty() {
                        page.to_string()
                    } else {
                        format!("{page}/{variant}")
                    };
                    (name, Some(build))
                });
                let demo = (format!("{page} (demo window)"), None);
                for (name, build) in pages.chain([demo]) {
                    if !name.to_lowercase().contains(&filter) {
                        continue;
                    }
                    let window = match build {
                        Some(build) => {
                            // The page as the demo shows it: scrolling, on a surface.
                            let window = Window::new("audit").decorations(Decorations::Custom(TitleBar::new()));
                            let (host, panel) = (Panel::new().surface(), Panel::new());
                            build(&panel);
                            host.add(&ScrollView::new(&panel));
                            window.add(&host);
                            window
                        }
                        None => crate::main_window(Some(page)),
                    };
                    pages_shown.push((name, window, None));
                }
            }
        }
        for &(name, scene) in OVERLAYS {
            if name.to_lowercase().contains(&filter) {
                let window = Window::new("audit").decorations(Decorations::Custom(TitleBar::new()));
                let open = scene(&window);
                pages_shown.push((name.to_string(), window, Some(open)));
            }
        }
        for (name, window, open) in pages_shown {
            for &scale in &scales {
                let (w, h) = ((SIZE.0 * scale).round() as u32, (SIZE.1 * scale).round() as u32);
                // A first frame lays out and starts what starts on
                // first paint; then both draw the same moment, a little
                // later, so fades and slides are caught halfway.
                let start = Instant::now();
                let _ = screen.render(Backend::Cpu, &window, w, h, scale, start);
                if let Some(open) = &open {
                    open();
                    let _ = screen.render(Backend::Cpu, &window, w, h, scale, start);
                }
                let at = start + ANIMATED;
                let cpu = screen.render(Backend::Cpu, &window, w, h, scale, at).unwrap();
                for &b in &gpus {
                    total += 1;
                    let gpu = match screen.render(b, &window, w, h, scale, at) {
                        Ok(p) => p,
                        Err(e) => {
                            println!("{name:<44} {theme_name:<6} {scale:<5} {:<7} failed: {e}", b.to_string());
                            failed += 1;
                            continue;
                        }
                    };
                    let (bad, worst) = compare(&cpu, &gpu);
                    let over = bad > TOLERANCE;
                    let place = match bounds(&cpu, &gpu, w) {
                        Some((x0, y0, x1, y1)) => format!("  in {x0},{y0}..{x1},{y1}"),
                        None => String::new(),
                    };
                    println!(
                        "{name:<44} {theme_name:<6} {scale:<5} {:<7} {bad:>7} {worst:>5}{}{place}",
                        b.to_string(),
                        if over { "  OVER" } else { "" }
                    );
                    failed += usize::from(over);
                    if over || save_all {
                        let stem = format!("{}-{theme_name}-{scale}-{b}", name.replace(['/', ' '], "_")).to_lowercase();
                        save_png(&out.join(format!("{stem}-cpu.png")), w, h, &cpu);
                        save_png(&out.join(format!("{stem}-gpu.png")), w, h, &gpu);
                        save_png(&out.join(format!("{stem}-diff.png")), w, h, &diff_image(&cpu, &gpu));
                    }
                }
            }
            crate::stop_page_timers();
        }
    }
    println!(
        "{failed} of {total} over tolerance (more than {TOLERANCE} pixels differ by more than {LEVELS}); images in {}",
        out.display()
    );
    i32::from(failed > 0)
}

/// Scenes with something open on top: each adds content to the window and
/// returns what opens the overlay (called once the window is laid out).
type Scene = fn(&Window) -> Box<dyn Fn()>;

const OVERLAYS: &[(&str, Scene)] = &[
    ("Open: combo box", |window| {
        let combo = ComboBox::new(["Apples", "Pears", "Plums", "Cherries"]).selected(1);
        window.add_at(&combo, 40.0, 40.0);
        Box::new(move || combo.open())
    }),
    ("Open: date picker", |window| {
        let picker = DatePicker::new();
        window.add_at(&picker, 40.0, 40.0);
        Box::new(move || picker.open())
    }),
    ("Open: menu", |window| {
        let menu = Menu::new()
            .item(MenuItem::new("Copy").shortcut("Ctrl+C"))
            .separator()
            .item(MenuItem::new("Disabled").enabled(false))
            .item(MenuItem::new("More").submenu(Menu::new().item(MenuItem::new("Deeper"))));
        let window = window.clone();
        Box::new(move || menu.open_at(&window, Point::new(60.0, 60.0)))
    }),
    ("Open: dialog and toasts", |window| {
        window.add_at(&Button::new("Behind the dialog"), 40.0, 40.0);
        let window = window.clone();
        Box::new(move || {
            Dialog::new("Delete file?")
                .text("This can't be undone.")
                .buttons(["Cancel", "Delete"])
                .show(&window);
            Toast::new("Saved").kind(ToastKind::Success).show(&window);
            Toast::new("Something failed").kind(ToastKind::Error).show(&window);
        })
    }),
    ("Open: drawer", |window| {
        let window = window.clone();
        Box::new(move || {
            Drawer::new("Settings")
                .side(DrawerSide::Right)
                .size(280.0)
                .text("Drawer text.")
                .show(&window)
        })
    }),
];

fn channel_diff(a: u32, b: u32) -> u32 {
    [16, 8, 0]
        .iter()
        .map(|s| ((a >> s) & 0xFF).abs_diff((b >> s) & 0xFF))
        .max()
        .unwrap()
}

/// Pixels differing by more than `LEVELS`, and the largest difference.
fn compare(a: &[u32], b: &[u32]) -> (usize, u32) {
    a.iter()
        .zip(b)
        .map(|(&a, &b)| channel_diff(a, b))
        .fold((0, 0), |(n, w), d| (n + usize::from(d > LEVELS), w.max(d)))
}

/// The box around the pixels differing by more than `LEVELS`, in
/// physical pixels: x0, y0, x1, y1 (inclusive).
fn bounds(a: &[u32], b: &[u32], width: u32) -> Option<(usize, usize, usize, usize)> {
    let w = width as usize;
    a.iter()
        .zip(b)
        .enumerate()
        .filter(|(_, (&a, &b))| channel_diff(a, b) > LEVELS)
        .map(|(i, _)| (i % w, i / w))
        .fold(None, |acc, (x, y)| match acc {
            None => Some((x, y, x, y)),
            Some((x0, y0, x1, y1)) => Some((x0.min(x), y0.min(y), x1.max(x), y1.max(y))),
        })
}

/// The CPU picture dimmed, with differences in red (brighter: larger).
fn diff_image(a: &[u32], b: &[u32]) -> Vec<u32> {
    a.iter()
        .zip(b)
        .map(|(&a, &b)| match channel_diff(a, b) {
            0..=LEVELS => {
                let g = (((a >> 16) & 0xFF) + ((a >> 8) & 0xFF) + (a & 0xFF)) / 12;
                g << 16 | g << 8 | g
            }
            d => (128 + d.min(127)) << 16,
        })
        .collect()
}

/// A PNG with stored (uncompressed) deflate blocks: no dependencies.
fn save_png(path: &std::path::Path, w: u32, h: u32, pixels: &[u32]) {
    let mut raw = Vec::with_capacity((w as usize * 3 + 1) * h as usize);
    for row in pixels.chunks(w as usize) {
        raw.push(0);
        for p in row {
            raw.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
        }
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (i, block) in blocks.iter().enumerate() {
        z.push(u8::from(i + 1 == blocks.len()));
        let len = block.len() as u16;
        z.extend_from_slice(&len.to_le_bytes());
        z.extend_from_slice(&(!len).to_le_bytes());
        z.extend_from_slice(block);
    }
    let (mut s1, mut s2) = (1u32, 0u32);
    for &b in &raw {
        s1 = (s1 + b as u32) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    z.extend_from_slice(&(s2 << 16 | s1).to_be_bytes());

    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8], data: &[u8]| {
        png.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let start = png.len();
        png.extend_from_slice(kind);
        png.extend_from_slice(data);
        let crc = crc32(&png[start..]);
        png.extend_from_slice(&crc.to_be_bytes());
    };
    let mut header = Vec::new();
    header.extend_from_slice(&w.to_be_bytes());
    header.extend_from_slice(&h.to_be_bytes());
    header.extend_from_slice(&[8, 2, 0, 0, 0]); // 8-bit RGB
    chunk(b"IHDR", &header);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    if let Err(e) = std::fs::write(path, png) {
        eprintln!("can't write {}: {e}", path.display());
    }
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                0xEDB8_8320 ^ (crc >> 1)
            } else {
                crc >> 1
            };
        }
    }
    !crc
}
