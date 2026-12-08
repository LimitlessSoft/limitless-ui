//! Platform glue: winit gives us windows and input, softbuffer gives us
//! raw pixel buffers. Nothing here draws; that is `Canvas`'s job.

use std::collections::HashMap;
use std::error::Error;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::{Duration, Instant};

use softbuffer::{Context, Surface};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key as OsKey, ModifiersState, NamedKey};
use winit::window::{CursorIcon, ResizeDirection, Window as OsWindow, WindowId};

use crate::base::geometry::{Point, Size};
use crate::platform::backend::{self, Backend};
use crate::render::frame::{Frame, PxRect};
use crate::render::text::Text;
use crate::ui::chrome::{ChromeButton, Edge, Hit};
use crate::ui::{scale, theme};
use crate::ui::widget::{self, Action, Constraints, Cursor, DragFn, Input, Key, Widget, WidgetClone};
use crate::ui::window::{take_queued, Layer, PressTarget, Window, WindowIcon};

pub(crate) fn run(main: Window, backends: &[Backend]) -> Result<(), Box<dyn Error>> {
    let text = Text::load_default()?;
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut rt = Runtime {
        text,
        main: Some(main),
        main_id: None,
        windows: HashMap::new(),
        backends: backend::order(backends),
        chosen: None,
        #[cfg(feature = "gpu")]
        gpu: None,
        paced: HashMap::new(),
        #[cfg(feature = "gpu")]
        unpresented: HashMap::new(),
    };
    event_loop.run_app(&mut rt)?;
    Ok(())
}

/// Everything one OS window needs.
struct WinState {
    window: Window,
    /// Whether the OS window currently has OS decorations.
    os_decorations: bool,
    os: Arc<OsWindow>,
    /// Where the pictures go: the CPU path or the GPU.
    output: Output,
    input: Input,
    /// Shift/Ctrl/Alt/Super currently held.
    modifiers: ModifiersState,
    /// A drag in progress (from mouse down until release).
    drag: Option<DragFn>,
    /// The layer (popup, menu, dialog) the held mouse button went down
    /// in; `None` for the window's content.
    press_layer: Option<Box<dyn Widget>>,
    /// The pointer shape currently shown.
    cursor: CursorIcon,
    /// A custom title bar button held down (from press until release).
    chrome_pressed: Option<ChromeButton>,
    /// When the custom title bar was last clicked, to spot double-clicks.
    last_caption_click: Option<Instant>,
    /// Pointer position in physical pixels, to recompute `input.mouse`
    /// when the scale changes.
    cursor_px: Option<(f32, f32)>,
}

/// How a window is drawn.
enum Output {
    Cpu(CpuOutput),
    #[cfg(feature = "gpu")]
    Gpu(crate::render::gpu::WindowSurface),
}

/// A window drawn by our CPU rasterizer into softbuffer.
struct CpuOutput {
    context: Context<Arc<OsWindow>>,
    surface: Surface<Arc<OsWindow>, Arc<OsWindow>>,
    /// Largest pixel count `surface` has been sized for. Its buffers never
    /// shrink, so it is replaced when the window gets much smaller.
    surface_peak: u64,
    /// The window's picture, redrawn only where it changes.
    frame: Frame,
    /// What each of the last few frames redrew, newest first, to bring
    /// older softbuffer buffers up to date.
    damage: Vec<Vec<PxRect>>,
    /// The windowing system is X11, which may lose the window's contents
    /// (and then asks for a redraw) when no compositor keeps them.
    x11: bool,
    /// When the last frame was drawn, to pace frames with vsync on.
    last_frame: Option<Instant>,
}

impl CpuOutput {
    fn new(os: &Arc<OsWindow>) -> Self {
        let context = Context::new(os.clone()).expect("failed to create softbuffer context");
        let surface = Surface::new(&context, os.clone()).expect("failed to create surface");
        let x11 = is_x11(os);
        CpuOutput { context, surface, surface_peak: 0, frame: Frame::new(), damage: Vec::new(), x11, last_frame: None }
    }
}

/// Whether `os` is an X11 window, which may lose its contents (and then
/// asks for a redraw) when no compositor keeps them.
pub(crate) fn is_x11(os: &OsWindow) -> bool {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    os.window_handle()
        .is_ok_and(|h| matches!(h.as_raw(), RawWindowHandle::Xlib(_) | RawWindowHandle::Xcb(_)))
}

/// How long one refresh of the screen showing `os` takes.
fn refresh_interval(os: &OsWindow) -> Duration {
    let hz = os.current_monitor().and_then(|m| m.refresh_rate_millihertz()).unwrap_or(60_000);
    Duration::from_micros(1_000_000_000 / u64::from(hz.max(1_000)))
}

/// Logical pixels one wheel notch scrolls.
const WHEEL_STEP: f32 = 40.0;

/// Two title bar clicks closer together than this maximize the window.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

impl WinState {
    /// Physical pixels per logical pixel: the OS (HiDPI) factor times the UI scale.
    fn scale(&self) -> f32 {
        self.os.scale_factor() as f32 * scale::scale()
    }

    fn logical_size(&self) -> Size {
        let size = self.os.inner_size();
        let s = self.scale();
        Size::new(size.width as f32 / s, size.height as f32 / s)
    }

    /// What part of the window (title bar, edge, content) `at` is over.
    fn hit(&self, at: Point) -> Hit {
        self.window.decorations_now().hit(
            at,
            self.logical_size(),
            self.os.is_maximized(),
            self.window.is_resizable(),
        )
    }

    fn set_cursor(&mut self, cursor: CursorIcon) {
        if cursor != self.cursor {
            self.cursor = cursor;
            self.os.set_cursor(cursor);
        }
    }

    fn toggle_maximized(&self) {
        self.os.set_maximized(!self.os.is_maximized());
    }
}

struct Runtime {
    text: Text,
    /// Main window until the event loop starts and opens it.
    main: Option<Window>,
    main_id: Option<WindowId>,
    windows: HashMap<WindowId, WinState>,
    /// Backends to try, most wanted first.
    backends: Vec<Backend>,
    /// The backend picked when the first window opened.
    chosen: Option<Backend>,
    #[cfg(feature = "gpu")]
    gpu: Option<crate::render::gpu::Gpu>,
    /// Windows whose redraw waits for the next refresh (vsync), and when.
    paced: HashMap<WindowId, Instant>,
    /// GPU windows whose last frame changed nothing, so presented nothing
    /// (and didn't wait for the screen), and when. With vsync on, their
    /// next frame waits for a refresh, as CPU windows' frames do.
    #[cfg(feature = "gpu")]
    unpresented: HashMap<WindowId, Instant>,
}

impl Runtime {
    /// Apply a `set_vsync` call to every GPU window (CPU windows check it
    /// every frame).
    fn apply_vsync(&mut self) {
        if !backend::take_vsync_change() {
            return;
        }
        let on = backend::vsync();
        #[cfg(feature = "gpu")]
        if let Some(gpu) = &self.gpu {
            for win in self.windows.values_mut() {
                if let Output::Gpu(ws) = &mut win.output {
                    gpu.set_vsync(ws, on);
                }
            }
        }
        let _ = on;
        self.paced.clear();
        self.redraw_all();
    }

    /// How to draw `os`. The first window tries the backends in order and
    /// keeps the first that works; later windows use the same one (or the
    /// CPU if the GPU can't draw them).
    fn output_for(&mut self, el: &ActiveEventLoop, os: &Arc<OsWindow>) -> Output {
        #[cfg(feature = "gpu")]
        {
            if let Some(gpu) = &mut self.gpu {
                match gpu.surface(os.clone()) {
                    Ok(ws) => return Output::Gpu(ws),
                    Err(e) => {
                        eprintln!("limitless-ui: GPU can't draw this window ({e}); using the CPU for it");
                        return Output::Cpu(CpuOutput::new(os));
                    }
                }
            }
        }
        if self.chosen.is_none() {
            let mut failed = Vec::new();
            for &b in &self.backends.clone() {
                if b == Backend::Cpu {
                    self.chosen = Some(b);
                    break;
                }
                #[cfg(feature = "gpu")]
                match crate::render::gpu::Gpu::new(b, os.clone(), el.owned_display_handle()) {
                    Ok((gpu, ws)) => {
                        if !failed.is_empty() {
                            eprintln!("limitless-ui: drawing with {b} ({})", gpu.name);
                        }
                        self.gpu = Some(gpu);
                        self.chosen = Some(b);
                        backend::set_active(b);
                        return Output::Gpu(ws);
                    }
                    Err(e) => failed.push(format!("{b}: {e}")),
                }
                #[cfg(not(feature = "gpu"))]
                failed.push(format!("{b}: built without the `gpu` feature"));
            }
            let _ = el;
            if self.chosen.is_none() {
                failed.push("no backend left; falling back to the CPU".into());
                self.chosen = Some(Backend::Cpu);
            }
            for f in failed {
                eprintln!("limitless-ui: {f}");
            }
            backend::set_active(Backend::Cpu);
        }
        Output::Cpu(CpuOutput::new(os))
    }

    fn create_window(&mut self, el: &ActiveEventLoop, window: Window) -> WindowId {
        let size = window.initial_size();
        let ui_scale = scale::scale();
        let attrs = OsWindow::default_attributes()
            .with_title(window.title())
            .with_decorations(window.decorations_now().is_system())
            .with_resizable(window.is_resizable())
            .with_window_icon(window.icon_ref().as_ref().and_then(to_os_icon))
            .with_inner_size(LogicalSize::new(
                (size.w * ui_scale) as f64,
                (size.h * ui_scale) as f64,
            ));
        let os = Arc::new(el.create_window(attrs).expect("failed to create window"));
        let output = self.output_for(el, &os);
        let id = os.id();
        let os_decorations = window.decorations_now().is_system();
        self.windows.insert(
            id,
            WinState {
                window,
                os_decorations,
                os,
                output,
                input: Input::default(),
                modifiers: ModifiersState::empty(),
                drag: None,
                press_layer: None,
                cursor: CursorIcon::Default,
                chrome_pressed: None,
                last_caption_click: None,
                cursor_px: None,
            },
        );
        id
    }

    /// The GPU stopped working (device lost, driver error): move every
    /// window to the next backend in the list, or the CPU.
    fn check_gpu(&mut self) {
        #[cfg(feature = "gpu")]
        {
            let Some(gpu) = &self.gpu else { return };
            if backend::take_simulated_loss() {
                gpu.lose();
            }
            let Some(why) = gpu.failure() else { return };
            let lost = self.chosen.unwrap_or(Backend::Cpu);
            let next = backend::after(&self.backends, lost);
            eprintln!("limitless-ui: {lost} stopped working ({why}); switching to {}", next[0]);
            // Not this GPU again: stops a broken one from being picked.
            self.gpu = None;
            backend::set_backends(&next);
            self.redraw_all();
        }
        #[cfg(not(feature = "gpu"))]
        backend::take_simulated_loss();
    }

    /// Apply a `set_backends` call: pick again, for every window.
    fn switch_backend(&mut self, el: &ActiveEventLoop) {
        let Some(list) = backend::take_pending() else {
            return;
        };
        // Let go of every GPU surface before the GPU itself.
        for win in self.windows.values_mut() {
            win.output = Output::Cpu(CpuOutput::new(&win.os));
        }
        #[cfg(feature = "gpu")]
        {
            self.gpu = None;
        }
        self.backends = list;
        self.chosen = None;
        // The main window picks first; the others follow it.
        let mut order: Vec<(WindowId, Arc<OsWindow>)> =
            self.windows.iter().map(|(id, w)| (*id, w.os.clone())).collect();
        order.sort_by_key(|(id, _)| Some(*id) != self.main_id);
        for (id, os) in order {
            let output = self.output_for(el, &os);
            if let Some(win) = self.windows.get_mut(&id) {
                win.output = output;
            }
            os.request_redraw();
        }
    }

    fn open_queued(&mut self, el: &ActiveEventLoop) {
        for w in take_queued() {
            self.create_window(el, w);
        }
    }

    fn close(&mut self, el: &ActiveEventLoop, id: WindowId) {
        // Dropping the WinState drops the last Arc<OsWindow>, closing it.
        self.windows.remove(&id);
        #[cfg(feature = "gpu")]
        self.unpresented.remove(&id);
        if Some(id) == self.main_id || self.windows.is_empty() {
            el.exit();
        }
    }

    /// After click handlers ran: open windows they `show`ed, close windows
    /// they `close`d, and repaint everything (a handler may change any window).
    fn after_handlers(&mut self, el: &ActiveEventLoop) {
        self.check_gpu();
        self.switch_backend(el);
        self.apply_vsync();
        self.sync_scale();
        self.open_queued(el);
        let closing: Vec<WindowId> = self
            .windows
            .iter()
            .filter(|(_, w)| w.window.close_requested())
            .map(|(id, _)| *id)
            .collect();
        for id in closing {
            self.close(el, id);
        }
        self.redraw_all();
    }

    /// The UI scale may have changed: keep pointer positions in step with it.
    fn sync_scale(&mut self) {
        for w in self.windows.values_mut() {
            if let Some((x, y)) = w.cursor_px {
                let s = w.scale();
                w.input.mouse = Some(Point::new(x / s, y / s));
            }
        }
    }

    fn redraw_all(&self) {
        for w in self.windows.values() {
            w.os.request_redraw();
        }
    }

    fn redraw(&mut self, id: WindowId) {
        let Some(win) = self.windows.get_mut(&id) else {
            return;
        };
        let size = win.os.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return;
        };
        if let Output::Cpu(cpu) = &mut win.output {
            // Vsync: softbuffer doesn't wait for the screen, so wait here
            // until a refresh has passed since the last frame.
            if backend::vsync() {
                if let Some(last) = cpu.last_frame {
                    let due = last + refresh_interval(&win.os);
                    if Instant::now() < due {
                        self.paced.insert(id, due);
                        return;
                    }
                }
            }
            cpu.last_frame = Some(Instant::now());
            // softbuffer keeps its pixel buffers at the largest size ever
            // requested (two of them, ~8 MiB each at 1080p). Once the window
            // is under half that size, start over with buffers that fit.
            let pixels = u64::from(w.get()) * u64::from(h.get());
            if pixels * 2 < cpu.surface_peak {
                cpu.surface = Surface::new(&cpu.context, win.os.clone()).expect("failed to create surface");
                cpu.surface_peak = 0;
                cpu.damage.clear();
            }
            cpu.surface_peak = cpu.surface_peak.max(pixels);
            cpu.surface.resize(w, h).expect("failed to resize surface");
        }
        // A GPU frame that changes nothing presents nothing, so it doesn't
        // wait for the screen: with vsync, wait here instead, or something
        // asking for frames without changing anything would spin.
        #[cfg(feature = "gpu")]
        if let (Output::Gpu(_), Some(&last)) = (&win.output, self.unpresented.get(&id)) {
            let due = last + refresh_interval(&win.os);
            if backend::vsync() && Instant::now() < due {
                self.paced.insert(id, due);
                return;
            }
        }

        if win.window.take_icon_changed() {
            win.os
                .set_window_icon(win.window.icon_ref().as_ref().and_then(to_os_icon));
        }

        // Apply `set_decorations` / `set_resizable` calls to the OS window,
        // and theme changes to windows that follow the theme's decorations.
        let system = win.window.decorations_now().is_system();
        if win.window.take_chrome_changed() || system != win.os_decorations {
            win.os_decorations = system;
            win.os.set_decorations(system);
            let resizable = win.window.is_resizable();
            win.os.set_resizable(resizable);
            if resizable {
                // winit (Wayland) locks min = max = the current size when
                // resizing is turned off, and "restores" those same values
                // when it is turned back on. Clear them ourselves.
                win.os.set_min_inner_size(None::<LogicalSize<f64>>);
                win.os.set_max_inner_size(None::<LogicalSize<f64>>);
            }
            win.chrome_pressed = None;
        }

        // Animations read the clock once per frame, so the record and
        // redraw passes below draw the same picture.
        crate::ui::animation::begin_frame(Instant::now());
        crate::ui::timer::run_frame_fns();
        let scale = win.scale();
        let logical = win.logical_size();
        let maximized = win.os.is_maximized();
        let decorations = win.window.decorations_now();
        let area = decorations.content_rect(logical, maximized);

        win.window.begin_layout();
        let root = win.window.content();
        root.layout(
            &self.text,
            area.origin(),
            Constraints::tight(Size::new(area.w, area.h)),
        );
        // Popups, menus and dialogs, bottom to top, then toasts and the
        // tooltip. They get the whole content area and place themselves.
        let loose = Constraints::loose(Size::new(area.w, area.h));
        let layers = win.window.layers();
        for (layer, _) in &layers {
            layer.layout(&self.text, area.origin(), loose);
        }
        let overlays: [Box<dyn Widget>; 2] = [
            win.window.toasts().clone_box(),
            win.window.tooltip().clone_box(),
        ];
        for overlay in &overlays {
            overlay.layout(&self.text, area.origin(), loose);
        }
        // Only what gets the pointer should look hovered.
        let owner = win.window.pointer_owner(win.input.mouse);
        let input_for = |who: Option<usize>| {
            let mut input = win.input;
            if owner != who {
                input.mouse = None;
            }
            input
        };

        let (width, height) = (size.width as usize, size.height as usize);
        let window = &win.window;
        let (input, chrome_pressed) = (&win.input, win.chrome_pressed);
        let paint = |canvas: &mut crate::render::canvas::Canvas| {
            canvas.clear(theme::current().background);
            canvas.with_clip(area, |c| {
                root.paint(c, &input_for(None));
                for (i, (layer, _)) in layers.iter().enumerate() {
                    layer.paint(c, &input_for(Some(i)));
                }
                for overlay in &overlays {
                    overlay.paint(c, input);
                }
                // A dragged accordion item follows the pointer above all.
                crate::ui::widgets::paint_drag_ghost(window, c);
            });
            decorations.paint(
                canvas,
                window.title(),
                logical,
                maximized,
                window.is_resizable(),
                input.mouse,
                chrome_pressed,
            );
        };
        match &mut win.output {
            Output::Cpu(cpu) => {
                let damage = cpu.frame.render(width, height, scale, &self.text, paint);
                crate::ui::animation::end_frame();
                present(cpu, damage);
            }
            #[cfg(feature = "gpu")]
            Output::Gpu(ws) => {
                if let Some(gpu) = &mut self.gpu {
                    if gpu.render(ws, width as u32, height as u32, scale, &self.text, paint) {
                        self.unpresented.remove(&id);
                    } else {
                        self.unpresented.insert(id, Instant::now());
                    }
                }
                crate::ui::animation::end_frame();
            }
        }
        // Something is animating: draw again as soon as possible.
        if crate::ui::animation::take_frame_request() {
            win.os.request_redraw();
        }
    }
}

impl ApplicationHandler for Runtime {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if let Some(main) = self.main.take() {
            let id = self.create_window(el, main);
            self.main_id = Some(id);
            self.open_queued(el);
        }
    }

    /// Pick up windows passed to the free `show()` while running.
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.main_id.is_some() && !el.exiting() {
            self.check_gpu();
            self.switch_backend(el);
            self.apply_vsync();
            self.open_queued(el);
        }
        // Run due timers, repaint what they may have changed, and sleep
        // until the next one.
        let (ran, next) = crate::ui::timer::run_due(Instant::now());
        if ran {
            for w in self.windows.values() {
                w.os.request_redraw();
            }
        }
        // Redraws held back by vsync whose refresh has come.
        let now = Instant::now();
        self.paced.retain(|id, due| {
            if *due > now {
                return true;
            }
            if let Some(w) = self.windows.get(id) {
                w.os.request_redraw();
            }
            false
        });
        let next = next.into_iter().chain(self.paced.values().copied()).min();
        el.set_control_flow(match next {
            Some(at) => ControlFlow::WaitUntil(at),
            None => ControlFlow::Wait,
        });
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(win) = self.windows.get_mut(&id) else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => self.close(el, id),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                win.os.request_redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                win.cursor_px = Some((position.x as f32, position.y as f32));
                let s = win.scale();
                let at = Point::new(position.x as f32 / s, position.y as f32 / s);
                win.input.mouse = Some(at);
                if let Some(drag) = win.drag.as_mut() {
                    drag(at);
                    win.window.pointer_moved(None);
                } else if win.chrome_pressed.is_none() {
                    let hit = win.hit(at);
                    let cursor = match hit {
                        Hit::Resize(edge) => resize_icon(edge),
                        Hit::Content => icon(win.window.cursor_at(at).unwrap_or_default()),
                        Hit::Caption | Hit::Button(_) => CursorIcon::Default,
                    };
                    win.set_cursor(cursor);
                    win.window
                        .pointer_moved((hit == Hit::Content).then_some(at));
                }
                win.os.request_redraw();
            }
            WindowEvent::CursorLeft { .. } => {
                win.cursor_px = None;
                win.input.mouse = None;
                win.window.pointer_moved(None);
                win.os.request_redraw();
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                // Presses on our own title bar, buttons and edges.
                let hit = win.input.mouse.map_or(Hit::Content, |at| win.hit(at));
                win.window.hide_tooltip();
                win.press_layer = None;
                if hit != Hit::Content {
                    // Outside the content: just close open popups and menus.
                    if win.window.close_transient_layers() {
                        win.os.request_redraw();
                        return;
                    }
                } else if let Some(at) = win.input.mouse {
                    // A toast takes the press (and goes away); an open
                    // popup takes presses inside it, a press anywhere else
                    // just closes it; a dialog takes them all.
                    if win.window.toasts().press(at) {
                        win.os.request_redraw();
                        return;
                    }
                    match win.window.press_target(at) {
                        PressTarget::Content => {}
                        PressTarget::Blocked => {
                            win.os.request_redraw();
                            return;
                        }
                        PressTarget::Layer(layer, kind) => {
                            if kind == Layer::Modal {
                                win.window.drop_focus_for_press();
                            }
                            win.input.pressed_at = Some(at);
                            win.drag = layer.drag_start(at);
                            win.press_layer = Some(layer);
                            win.os.request_redraw();
                            return;
                        }
                    }
                }
                match hit {
                    Hit::Resize(edge) => {
                        let _ = win.os.drag_resize_window(resize_direction(edge));
                        return;
                    }
                    Hit::Caption => {
                        let now = Instant::now();
                        let double = win
                            .last_caption_click
                            .is_some_and(|t| now.duration_since(t) < DOUBLE_CLICK);
                        if double && win.window.is_resizable() {
                            win.last_caption_click = None;
                            win.toggle_maximized();
                        } else {
                            win.last_caption_click = Some(now);
                            let _ = win.os.drag_window();
                        }
                        return;
                    }
                    Hit::Button(button) => {
                        win.chrome_pressed = Some(button);
                        win.os.request_redraw();
                        return;
                    }
                    Hit::Content => {}
                }
                win.input.pressed_at = win.input.mouse;
                // Clicking anywhere drops focus; a text box under the
                // pointer takes it back when the click completes.
                win.window.drop_focus_for_press();
                let _ = widget::take_drag_release(); // a leftover from an odd release
                if let Some(at) = win.input.mouse {
                    win.drag = win.window.content().drag_start(at);
                }
                win.os.request_redraw();
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                // A title bar button acts if released over the same button.
                if let Some(button) = win.chrome_pressed.take() {
                    let over = win.input.mouse.map(|at| win.hit(at));
                    if over == Some(Hit::Button(button)) {
                        match button {
                            ChromeButton::Minimize => win.os.set_minimized(true),
                            ChromeButton::Maximize => win.toggle_maximized(),
                            ChromeButton::Close => {
                                self.close(el, id);
                                return;
                            }
                        }
                    }
                    win.os.request_redraw();
                    return;
                }
                // A finished drag is not also a click, unless the widget
                // that started it says it never really started.
                if let Some(drag) = win.drag.take() {
                    drop(drag);
                    let release = widget::take_drag_release();
                    let click = release.is_some_and(|f| f(win.input.mouse));
                    if !click {
                        win.input.pressed_at = None;
                        win.press_layer = None;
                        win.window.settle_focus();
                        win.os.request_redraw();
                        return;
                    }
                }
                let mut actions: Vec<Action> = Vec::new();
                if let (Some(press), Some(release)) = (win.input.pressed_at.take(), win.input.mouse)
                {
                    match win.press_layer.take() {
                        Some(layer) => layer.click(press, release, &mut actions),
                        None => win.window.content().click(press, release, &mut actions),
                    }
                }
                if actions.is_empty() {
                    win.window.settle_focus();
                    win.os.request_redraw();
                    return;
                }
                // The tree is no longer borrowed, so handlers may change it.
                let window = win.window.clone();
                for action in actions {
                    action();
                }
                window.settle_focus();
                self.after_handlers(el);
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                let m = modifiers.state();
                win.modifiers = m;
                crate::ui::modifiers::set(crate::ui::modifiers::Modifiers {
                    shift: m.shift_key(),
                    ctrl: m.control_key(),
                    alt: m.alt_key(),
                    logo: m.super_key(),
                });
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                if win.modifiers.control_key() {
                    if let OsKey::Character(c) = &event.logical_key {
                        let zoom: Option<fn()> = match c.as_str() {
                            "+" | "=" => Some(scale::zoom_in),
                            "-" | "_" => Some(scale::zoom_out),
                            "0" => Some(scale::reset_zoom),
                            _ => None,
                        };
                        if let Some(zoom) = zoom {
                            zoom();
                            self.after_handlers(el);
                            return;
                        }
                    }
                }
                let Some(key) = to_key(&event, win.modifiers) else {
                    return;
                };
                win.window.hide_tooltip();
                win.window.dispatch_key(&key);
                self.after_handlers(el);
            }
            WindowEvent::MouseWheel { delta, .. } if win.modifiers.control_key() => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                if dy > 0.0 {
                    scale::zoom_in();
                } else if dy < 0.0 {
                    scale::zoom_out();
                }
                self.after_handlers(el);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let Some(at) = win.input.mouse else {
                    return;
                };
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y * WHEEL_STEP,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / win.scale(),
                };
                win.window.hide_tooltip();
                if win.window.scroll(at, dy) {
                    win.os.request_redraw();
                }
            }
            WindowEvent::Focused(false) => {
                win.window.hide_tooltip();
                win.window.settle_focus();
                if win.window.close_transient_layers() {
                    win.os.request_redraw();
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            } => {
                // Right-click: open the context menu of the widget under
                // the pointer, if it has one.
                let Some(at) = win.input.mouse else {
                    return;
                };
                if win.drag.is_some() || win.chrome_pressed.is_some() || win.hit(at) != Hit::Content {
                    return;
                }
                win.window.hide_tooltip();
                match win.window.context_at(at) {
                    Some(open) => {
                        let window = win.window.clone();
                        open(&window, at);
                        self.after_handlers(el);
                    }
                    None => win.os.request_redraw(),
                }
            }
            WindowEvent::RedrawRequested => self.redraw(id),
            _ => {}
        }
    }
}

/// Copy what changed from the window's `Frame` into the next softbuffer
/// buffer and show it.
fn present(win: &mut CpuOutput, damage: Vec<PxRect>) {
    // Nothing changed. Other systems keep showing the last picture; X11
    // without a compositor may have lost it, so show it again there.
    if damage.is_empty() && !win.x11 && !win.damage.is_empty() {
        return;
    }
    let mut buffer = win.surface.buffer_mut().expect("failed to get pixel buffer");
    let width = win.frame.width();
    let pixels = win.frame.pixels();
    // The buffer holds the picture from `age` frames ago (0: unknown).
    let age = buffer.age() as usize;
    let full = age == 0 || age > win.damage.len() + 1 || buffer.len() != pixels.len();
    if full {
        buffer.copy_from_slice(pixels);
    } else {
        for r in damage.iter().chain(win.damage.iter().take(age - 1).flatten()) {
            for y in r.y..r.y + r.h {
                let row = y * width;
                buffer[row + r.x..row + r.x + r.w].copy_from_slice(&pixels[row + r.x..row + r.x + r.w]);
            }
        }
    }
    let result = if full || damage.is_empty() {
        buffer.present()
    } else {
        let rects: Vec<softbuffer::Rect> = damage
            .iter()
            .filter_map(|r| {
                Some(softbuffer::Rect {
                    x: r.x as u32,
                    y: r.y as u32,
                    width: NonZeroU32::new(r.w as u32)?,
                    height: NonZeroU32::new(r.h as u32)?,
                })
            })
            .collect();
        buffer.present_with_damage(&rects)
    };
    result.expect("failed to present");
    win.damage.insert(0, damage);
    win.damage.truncate(3);
}

fn to_os_icon(icon: &WindowIcon) -> Option<winit::window::Icon> {
    // `WindowIcon` already checked the size, so this should not fail.
    winit::window::Icon::from_rgba(icon.rgba().to_vec(), icon.width(), icon.height()).ok()
}

/// Turn a winit key press into our `Key`. `None` for keys we ignore,
/// including shortcuts (Ctrl/Alt/Super held) other than Ctrl+A/C/X/V/Z/Y.
fn to_key(event: &KeyEvent, modifiers: ModifiersState) -> Option<Key> {
    if let OsKey::Named(named) = &event.logical_key {
        let key = match named {
            NamedKey::Backspace => Some(Key::Backspace),
            NamedKey::Delete => Some(Key::Delete),
            NamedKey::Enter => Some(Key::Enter),
            NamedKey::Tab => Some(Key::Tab),
            NamedKey::Escape => Some(Key::Escape),
            NamedKey::ArrowLeft => Some(Key::Left),
            NamedKey::ArrowRight => Some(Key::Right),
            NamedKey::ArrowUp => Some(Key::Up),
            NamedKey::ArrowDown => Some(Key::Down),
            NamedKey::Home => Some(Key::Home),
            NamedKey::End => Some(Key::End),
            NamedKey::PageUp => Some(Key::PageUp),
            NamedKey::PageDown => Some(Key::PageDown),
            _ => None, // e.g. Space: falls through to `text` below
        };
        if key.is_some() {
            return key;
        }
    }
    let command = modifiers.control_key() || modifiers.super_key();
    if command && !modifiers.alt_key() {
        if let OsKey::Character(c) = &event.logical_key {
            let shortcut = match c.to_ascii_lowercase().as_str() {
                "a" => Some(Key::SelectAll),
                "c" => Some(Key::Copy),
                "x" => Some(Key::Cut),
                "v" => Some(Key::Paste),
                "z" if modifiers.shift_key() => Some(Key::Redo),
                "z" => Some(Key::Undo),
                "y" => Some(Key::Redo),
                _ => None,
            };
            if shortcut.is_some() {
                return shortcut;
            }
        }
    }
    if command || modifiers.alt_key() {
        return None;
    }
    let text: String = event
        .text
        .as_ref()?
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    (!text.is_empty()).then_some(Key::Text(text))
}

fn icon(cursor: Cursor) -> CursorIcon {
    match cursor {
        Cursor::Arrow => CursorIcon::Default,
        Cursor::Text => CursorIcon::Text,
        Cursor::ResizeColumn => CursorIcon::ColResize,
        Cursor::ResizeRow => CursorIcon::RowResize,
    }
}

fn resize_icon(edge: Edge) -> CursorIcon {
    match edge {
        Edge::N => CursorIcon::NResize,
        Edge::S => CursorIcon::SResize,
        Edge::E => CursorIcon::EResize,
        Edge::W => CursorIcon::WResize,
        Edge::NE => CursorIcon::NeResize,
        Edge::NW => CursorIcon::NwResize,
        Edge::SE => CursorIcon::SeResize,
        Edge::SW => CursorIcon::SwResize,
    }
}

fn resize_direction(edge: Edge) -> ResizeDirection {
    match edge {
        Edge::N => ResizeDirection::North,
        Edge::S => ResizeDirection::South,
        Edge::E => ResizeDirection::East,
        Edge::W => ResizeDirection::West,
        Edge::NE => ResizeDirection::NorthEast,
        Edge::NW => ResizeDirection::NorthWest,
        Edge::SE => ResizeDirection::SouthEast,
        Edge::SW => ResizeDirection::SouthWest,
    }
}
