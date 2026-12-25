//! Drawing a window's content without showing it, with a chosen backend:
//! for screenshot tests and tools such as the demo's GPU audit
//! (`cargo run --release --example general -- --gpu-audit`). Not a stable
//! API.

use std::time::Instant;

use crate::base::geometry::Size;
use crate::platform::backend::Backend;
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::theme;
use crate::ui::widget::{Constraints, Input, Widget, WidgetClone};
use crate::ui::window::Window;

/// Draws windows offscreen with the CPU or a GPU backend; GPUs are set up
/// on first use and kept.
#[doc(hidden)]
pub struct Offscreen {
    text: Text,
    #[cfg(feature = "gpu")]
    gpus: Vec<(Backend, Result<crate::render::gpu::Gpu, String>)>,
}

impl Offscreen {
    pub fn new(text: Text) -> Self {
        Offscreen {
            text,
            #[cfg(feature = "gpu")]
            gpus: Vec::new(),
        }
    }

    /// What draws for `backend` (the GPU adapter's name), or why nothing
    /// can (no such GPU, a software driver only, built without `gpu`).
    pub fn device(&mut self, backend: Backend) -> Result<String, String> {
        match backend {
            Backend::Cpu => Ok("CPU".into()),
            #[cfg(feature = "gpu")]
            _ => self.gpu(backend).map(|g| g.name.clone()),
            #[cfg(not(feature = "gpu"))]
            _ => Err("built without the `gpu` feature".into()),
        }
    }

    #[cfg(feature = "gpu")]
    fn gpu(&mut self, backend: Backend) -> Result<&mut crate::render::gpu::Gpu, String> {
        let i = match self.gpus.iter().position(|(b, _)| *b == backend) {
            Some(i) => i,
            None => {
                self.gpus.push((backend, crate::render::gpu::Gpu::headless(backend)));
                self.gpus.len() - 1
            }
        };
        self.gpus[i].1.as_mut().map_err(|e| e.clone())
    }

    /// Let the time `at` come: run what a `Waker` woke, the timers due by
    /// then, and what `every_frame` was given, as the runtime does before a
    /// frame.
    pub fn advance(&mut self, at: Instant) {
        crate::ui::animation::begin_frame(at);
        crate::ui::wake::run_woken();
        crate::ui::timer::run_due(at);
        crate::ui::timer::run_frame_fns();
        crate::ui::animation::end_frame();
    }

    /// Lay `window` out and draw its content (title bar and border too,
    /// if it has its own), popups and toasts, as the runtime would, at
    /// `width` x `height` physical pixels and `scale`, with no pointer.
    /// Animations see `at` as the time. Returns 0RGB pixels, row by row.
    pub fn render(
        &mut self,
        backend: Backend,
        window: &Window,
        width: u32,
        height: u32,
        scale: f32,
        at: Instant,
    ) -> Result<Vec<u32>, String> {
        crate::ui::animation::begin_frame(at);
        let out = self.render_now(backend, window, width, height, scale);
        crate::ui::animation::end_frame();
        out
    }

    // Mirrors `Runtime::redraw` (platform/runtime.rs), minus the OS window.
    fn render_now(
        &mut self,
        backend: Backend,
        window: &Window,
        width: u32,
        height: u32,
        scale: f32,
    ) -> Result<Vec<u32>, String> {
        // Set the GPU up first: `paint` below borrows `self.text`.
        #[cfg(feature = "gpu")]
        if backend != Backend::Cpu {
            self.gpu(backend)?;
        }
        let text = &self.text;
        let logical = Size::new(width as f32 / scale, height as f32 / scale);
        let decorations = window.decorations_now();
        let area = decorations.content_rect(logical, false);
        window.begin_layout();
        let root = window.content();
        root.layout(text, area.origin(), Constraints::tight(Size::new(area.w, area.h)));
        let loose = Constraints::loose(Size::new(area.w, area.h));
        let layers = window.layers();
        for (layer, _) in &layers {
            layer.layout(text, area.origin(), loose);
        }
        let overlays: [Box<dyn Widget>; 2] = [window.toasts().clone_box(), window.tooltip().clone_box()];
        for overlay in &overlays {
            overlay.layout(text, area.origin(), loose);
        }
        let input = Input::default();
        let paint = |canvas: &mut Canvas| {
            canvas.clear(theme::current().background);
            canvas.with_clip(area, |c| {
                root.paint(c, &input);
                for (layer, _) in &layers {
                    layer.paint(c, &input);
                }
                for overlay in &overlays {
                    overlay.paint(c, &input);
                }
                crate::ui::widgets::paint_drag_ghost(window, c);
            });
            decorations.paint(canvas, window.title(), logical, false, window.is_resizable(), None, None);
        };
        match backend {
            Backend::Cpu => {
                let mut pixels = vec![0u32; width as usize * height as usize];
                paint(&mut Canvas::new(&mut pixels, width as usize, height as usize, scale, text));
                Ok(pixels)
            }
            #[cfg(feature = "gpu")]
            _ => {
                let gpu = self.gpus.iter_mut().find(|(b, _)| *b == backend).and_then(|(_, g)| g.as_mut().ok()).unwrap();
                let pixels = gpu.render_offscreen(width, height, scale, text, paint);
                match gpu.failure() {
                    Some(why) => Err(why),
                    None => Ok(pixels),
                }
            }
            #[cfg(not(feature = "gpu"))]
            _ => Err("built without the `gpu` feature".into()),
        }
    }
}
