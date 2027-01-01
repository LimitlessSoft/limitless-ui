//! Platform glue: winit gives us windows and input, softbuffer gives us
//! raw pixel buffers. Nothing here draws; that is `Canvas`'s job.

use std::collections::HashMap;
use std::error::Error;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::{Duration, Instant};

use softbuffer::{Context, Surface};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalSize};
#[cfg(target_os = "android")]
use winit::event::KeyEvent;
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key as OsKey, ModifiersState, NamedKey};
use winit::monitor::MonitorHandle;
use winit::window::{CursorIcon, ResizeDirection, UserAttentionType, Window as OsWindow, WindowId};
use zeroize::Zeroize;

use crate::base::geometry::{Point, Rect, Size};
use crate::platform::accessibility::{self, Access};
#[cfg(target_os = "android")]
use crate::platform::android::keyboard::Keyboard;
use crate::platform::backend::{self, Backend};
#[cfg(target_os = "ios")]
use crate::platform::ios::{self, keyboard::Keyboard};
use crate::platform::simulator;
use crate::platform::touch::TrackpadPinch;
use crate::platform::view::{After, Host, Insets, View};
use crate::render::frame::{Frame, PxRect};
use crate::render::text::Text;
use crate::ui::chrome::{ChromeButton, Decorations, Edge};
use crate::ui::finger;
use crate::ui::modifiers::mac_keys;
use crate::ui::widget::Key;
use crate::ui::widgets::Axis;
use crate::ui::window::{take_queued, Window, WindowIcon};
use crate::ui::{scale, theme, wake};

pub(crate) fn run(main: Window, backends: &[Backend]) -> Result<(), Box<dyn Error>> {
    let text = Text::load_default()?;
    #[cfg(not(target_os = "android"))]
    let event_loop = EventLoop::new()?;
    #[cfg(target_os = "android")]
    let event_loop = {
        use winit::platform::android::EventLoopBuilderExtAndroid;
        let app = crate::platform::android::app().ok_or("call limitless_ui::android::init(app) before run")?;
        let event_loop = EventLoop::builder().with_android_app(app).build()?;
        Keyboard::wake_with(event_loop.create_proxy());
        event_loop
    };
    #[cfg(target_os = "macos")]
    crate::platform::macos::repeat_held_keys();
    #[cfg(any(windows, all(unix, not(any(target_os = "android", target_os = "macos", target_os = "ios")))))]
    crate::platform::clipboard::connect(event_loop.owned_display_handle());
    #[cfg(target_os = "ios")]
    {
        ios::init();
        Keyboard::wake_with(event_loop.create_proxy());
    }
    event_loop.set_control_flow(ControlFlow::Wait);
    let proxy = event_loop.create_proxy();
    // Fails only once the loop has ended, when there is nothing to wake.
    wake::connect(Some(Box::new(move || {
        let _ = proxy.send_event(());
    })));
    let mut rt = Runtime {
        text,
        proxy: event_loop.create_proxy(),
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
        suspended: false,
        #[cfg(any(target_os = "android", target_os = "ios"))]
        keyboard: Keyboard::default(),
    };
    let result = event_loop.run_app(&mut rt);
    #[cfg(any(windows, all(unix, not(any(target_os = "android", target_os = "macos", target_os = "ios")))))]
    crate::platform::clipboard::disconnect();
    wake::connect(None);
    result?;
    // The process outlives the app's window, but winit allows one event
    // loop per process: end it, so opening the app again starts afresh.
    #[cfg(target_os = "android")]
    std::process::exit(0);
    #[cfg(not(target_os = "android"))]
    Ok(())
}

/// Everything one OS window needs.
struct WinState {
    /// The window, the pages below it (only where `ONE_WINDOW`), and what
    /// the pointer does in them.
    view: View,
    /// Whether the OS window currently has OS decorations.
    os_decorations: bool,
    /// The smallest size the OS window was last given.
    os_min_size: Option<LogicalSize<f64>>,
    /// The OS window is marked as asking for attention.
    asks_attention: bool,
    os: Arc<OsWindow>,
    /// What screen readers and the like get.
    access: Access,
    /// Where the pictures go: the CPU path or the GPU.
    output: Output,
    /// Shift/Ctrl/Alt/Super currently held.
    modifiers: ModifiersState,
    /// Two fingers pinching on a trackpad.
    pinch: Option<TrackpadPinch>,
    /// How far a trackpad has scrolled with Ctrl held since the last zoom
    /// step, in logical pixels.
    zoom_scroll: f32,
    /// The left button went down with Ctrl held on a Mac: a right-click, so
    /// letting go of it does nothing.
    ctrl_click: bool,
    /// Where the text field being typed into is, for the system's input
    /// methods.
    #[cfg(target_os = "macos")]
    typing_at: Option<crate::base::geometry::Rect>,
    /// What the status bar was last made readable on.
    #[cfg(target_os = "ios")]
    status_bar_on: Option<crate::base::color::Color>,
}

impl WinState {
    fn set_modifiers(&mut self, held: ModifiersState) {
        self.modifiers = held;
        crate::ui::modifiers::set(crate::ui::modifiers::Modifiers {
            shift: held.shift_key(),
            ctrl: held.control_key(),
            alt: held.alt_key(),
            logo: held.super_key(),
        });
    }

    /// Let macOS put characters together from several keys (Option+E, E for
    /// é; other scripts) while a text field has the focus. Not for
    /// passwords: other programs may see what is typed that way.
    #[cfg(target_os = "macos")]
    fn sync_input_method(&mut self) {
        use crate::ui::widget::TextKind;
        use winit::dpi::PhysicalPosition;

        let area = self.view.window.typing_in().and_then(|w| w.text_input()).and_then(|mut input| {
            input.text.zeroize(); // may be a password
            (input.kind != TextKind::Password).then_some(input.area)
        });
        if area == self.typing_at {
            return;
        }
        if area.is_some() != self.typing_at.is_some() {
            self.os.set_ime_allowed(area.is_some());
        }
        self.typing_at = area;
        if let Some(r) = area {
            let s = Host::scale(&*self.os);
            let at = PhysicalPosition::new(r.x * s, r.y * s);
            self.os.set_ime_cursor_area(at, PhysicalSize::new(r.w * s, r.h * s));
        }
    }
}

/// Which modifier `event`'s key is, if it is one.
#[cfg(target_os = "android")]
fn modifier(event: &KeyEvent) -> Option<ModifiersState> {
    match event.logical_key {
        OsKey::Named(NamedKey::Shift) => Some(ModifiersState::SHIFT),
        OsKey::Named(NamedKey::Control) => Some(ModifiersState::CONTROL),
        OsKey::Named(NamedKey::Alt) => Some(ModifiersState::ALT),
        OsKey::Named(NamedKey::Super) => Some(ModifiersState::SUPER),
        _ => None,
    }
}

/// How a window is drawn.
enum Output {
    /// Not at all: Android took the window's surface away while the app is
    /// in the background, or another way to draw is being picked.
    None,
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
    os.window_handle().is_ok_and(|h| matches!(h.as_raw(), RawWindowHandle::Xlib(_) | RawWindowHandle::Xcb(_)))
}

/// How long one refresh of the screen showing `os` takes.
fn refresh_interval(os: &OsWindow) -> Duration {
    let hz = os.current_monitor().and_then(|m| m.refresh_rate_millihertz()).unwrap_or(60_000);
    Duration::from_micros(1_000_000_000 / u64::from(hz.max(1_000)))
}

/// Logical pixels one wheel notch scrolls.
const WHEEL_STEP: f32 = 40.0;

/// Logical pixels a trackpad scrolls with Ctrl held for one zoom step.
const ZOOM_STEP: f32 = 30.0;

/// Phones give an app one window, filling the screen: windows passed to
/// `show()` open as pages in it, one over the other.
const ONE_WINDOW: bool = cfg!(any(target_os = "android", target_os = "ios"));

/// The size of the picture `os` shows, in physical pixels. Not `inner_size`:
/// on iOS that leaves out the edges the system covers.
pub(crate) fn window_size(os: &OsWindow) -> PhysicalSize<u32> {
    if cfg!(target_os = "ios") {
        os.outer_size()
    } else {
        os.inner_size()
    }
}

impl Host for OsWindow {
    /// The OS (HiDPI) factor times the UI scale.
    fn scale(&self) -> f32 {
        // In the device preview, the UI scale is the previewed app's.
        let ui = if simulator::active() { 1.0 } else { scale::scale() };
        self.scale_factor() as f32 * ui
    }

    fn logical_size(&self) -> Size {
        let size = window_size(self);
        let s = Host::scale(self);
        Size::new(size.width as f32 / s, size.height as f32 / s)
    }

    fn request_redraw(&self) {
        OsWindow::request_redraw(self);
    }

    fn set_cursor(&self, cursor: CursorIcon) {
        OsWindow::set_cursor(self, cursor);
    }

    fn decorations(&self, window: &Window) -> Decorations {
        let decorations = window.decorations_now();
        // Minimizing doesn't work there.
        #[cfg(target_os = "macos")]
        if crate::platform::macos::is_full_screen(self) {
            return decorations.without_minimize();
        }
        decorations
    }

    fn is_maximized(&self) -> bool {
        #[cfg(target_os = "macos")]
        return crate::platform::macos::is_maximized(self);
        #[cfg(not(target_os = "macos"))]
        OsWindow::is_maximized(self)
    }

    fn toggle_maximized(&self) {
        #[cfg(target_os = "macos")]
        crate::platform::macos::toggle_maximized(self);
        #[cfg(not(target_os = "macos"))]
        self.set_maximized(!OsWindow::is_maximized(self));
    }

    /// Full screen, as in other Mac apps, or with Option held just as large
    /// as fits. A window that is that large goes back to its size.
    #[cfg(target_os = "macos")]
    fn maximize_clicked(&self) {
        use crate::platform::macos;
        let fills = macos::is_maximized(self) && !macos::is_full_screen(self);
        if fills || crate::ui::modifiers::current().alt {
            macos::toggle_maximized(self);
        } else {
            macos::toggle_full_screen(self);
        }
    }

    fn minimize(&self) {
        #[cfg(target_os = "macos")]
        crate::platform::macos::minimize(self);
        #[cfg(not(target_os = "macos"))]
        self.set_minimized(true);
    }

    fn drag_window(&self) {
        let _ = OsWindow::drag_window(self);
    }

    fn drag_edge(&self, edge: Edge) {
        let _ = self.drag_resize_window(resize_direction(edge));
    }
}

/// The smallest size `window` may have on `monitor`, for the OS.
fn os_min_size(window: &Window, monitor: impl FnOnce() -> Option<MonitorHandle>) -> Option<LogicalSize<f64>> {
    let min = window.min_size_now()?;
    // In the device preview, the UI scale is the previewed app's.
    let scale = if simulator::active() { 1.0 } else { f64::from(scale::scale()) };
    let mut size = LogicalSize::new(f64::from(min.w) * scale, f64::from(min.h) * scale);
    // Zoomed in far, it could outgrow the screen.
    if let Some(m) = monitor() {
        let screen: LogicalSize<f64> = m.size().to_logical(m.scale_factor());
        size = LogicalSize::new(size.width.min(screen.width), size.height.min(screen.height));
    }
    Some(size)
}

/// How much of `os` the system covers now.
fn insets_now(os: &OsWindow) -> Insets {
    let _ = os;
    #[cfg(target_os = "android")]
    return crate::platform::android::insets();
    #[cfg(target_os = "ios")]
    return ios::insets(os);
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    Insets::default()
}

struct Runtime {
    text: Text,
    proxy: EventLoopProxy<()>,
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
    /// Windows whose redraw waits for the next refresh (vsync) or for what
    /// changes next in them (a caret blinks), and when.
    paced: HashMap<WindowId, Instant>,
    /// GPU windows whose last frame changed nothing, so presented nothing
    /// (and didn't wait for the screen), and when. With vsync on, their
    /// next frame waits for a refresh, as CPU windows' frames do.
    #[cfg(feature = "gpu")]
    unpresented: HashMap<WindowId, Instant>,
    /// In the background, with no surfaces to draw into (Android).
    suspended: bool,
    #[cfg(any(target_os = "android", target_os = "ios"))]
    keyboard: Keyboard,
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
        let min_size = os_min_size(&window, || el.primary_monitor());
        #[allow(unused_mut)]
        let mut attrs = OsWindow::default_attributes()
            .with_title(window.title())
            .with_decorations(window.decorations_now().is_system())
            .with_resizable(window.is_resizable())
            .with_window_icon(window.icon_ref().as_ref().and_then(to_os_icon))
            .with_visible(!accessibility::HIDDEN_FIRST);
        // On iOS it would get that size in a corner of the screen.
        if !cfg!(target_os = "ios") {
            attrs = attrs.with_inner_size(LogicalSize::new((size.w * ui_scale) as f64, (size.h * ui_scale) as f64));
        }
        attrs.min_inner_size = min_size.map(Into::into);
        #[cfg(target_os = "linux")]
        if let Some(id) = crate::ui::window::app_id() {
            // Sets it for X11 too.
            use winit::platform::wayland::WindowAttributesExtWayland;
            attrs = attrs.with_name(id.clone(), id);
        }
        #[cfg(target_os = "ios")]
        if let Some(screen) = el.primary_monitor() {
            use winit::platform::ios::WindowAttributesExtIOS;
            attrs = attrs.with_scale_factor(screen.scale_factor());
        }
        let os = Arc::new(el.create_window(attrs).expect("failed to create window"));
        // Before it shows, or a screen reader would find an empty window.
        let access = Access::new(el, &os, &self.proxy);
        os.set_visible(true);
        let output = self.output_for(el, &os);
        let id = os.id();
        let os_decorations = window.decorations_now().is_system();
        self.windows.insert(
            id,
            WinState {
                view: View::new(window),
                os_decorations,
                os_min_size: min_size,
                asks_attention: false,
                os,
                access,
                output,
                modifiers: ModifiersState::empty(),
                pinch: None,
                zoom_scroll: 0.0,
                ctrl_click: false,
                #[cfg(target_os = "macos")]
                typing_at: None,
                #[cfg(target_os = "ios")]
                status_bar_on: None,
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
        if self.suspended {
            return; // nothing to draw into; `resumed` brings us back here
        }
        let Some(list) = backend::take_pending() else {
            return;
        };
        // Let go of every GPU surface before the GPU itself.
        for win in self.windows.values_mut() {
            win.output = Output::None;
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
        if simulator::active() {
            return; // they open in the simulated device
        }
        for w in take_queued() {
            match self.main_id.and_then(|id| self.windows.get_mut(&id)) {
                Some(main) if ONE_WINDOW => main.view.push_page(&*main.os, w),
                _ => {
                    self.create_window(el, w);
                }
            }
        }
    }

    fn close(&mut self, el: &ActiveEventLoop, id: WindowId) {
        // Dropping the WinState drops the last Arc<OsWindow>, closing it.
        self.windows.remove(&id);
        #[cfg(feature = "gpu")]
        self.unpresented.remove(&id);
        if Some(id) == self.main_id || self.windows.is_empty() {
            // iOS knows no other way for an app to end.
            if cfg!(target_os = "ios") {
                std::process::exit(0);
            }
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
            .iter_mut()
            .filter_map(|(id, w)| {
                let close = w.view.close_pages(&*w.os);
                close.then_some(*id)
            })
            .collect();
        for id in closing {
            self.close(el, id);
        }
        self.windows.values_mut().for_each(|w| w.access.mark_stale());
        self.redraw_all();
    }

    /// The UI scale may have changed: keep pointer positions in step with it.
    fn sync_scale(&mut self) {
        for w in self.windows.values_mut() {
            w.view.sync_scale(&*w.os);
        }
    }

    fn redraw_all(&self) {
        for w in self.windows.values() {
            w.os.request_redraw();
        }
    }

    /// Do what `bring_to_front` calls asked for.
    fn bring_to_front(&mut self) {
        for win in self.windows.values_mut() {
            if win.view.window.take_front_requested() && !win.os.has_focus() {
                win.os.set_minimized(false);
                win.os.focus_window();
                // Where the desktop doesn't let us have the focus. If it
                // does, `Focused` takes this back.
                win.os.request_user_attention(Some(UserAttentionType::Critical));
                win.asks_attention = true;
            }
        }
    }

    fn redraw(&mut self, id: WindowId) {
        // iOS ends apps that use the GPU there. `resumed` draws again.
        #[cfg(target_os = "ios")]
        if ios::in_background() {
            return;
        }
        let Some(win) = self.windows.get_mut(&id) else {
            return;
        };
        let size = window_size(&win.os);
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return;
        };
        if matches!(win.output, Output::None) {
            return;
        }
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

        win.view.step_fling();

        if win.view.window.take_icon_changed() {
            win.os.set_window_icon(win.view.window.icon_ref().as_ref().and_then(to_os_icon));
        }

        // Apply `set_decorations` / `set_resizable` calls to the OS window,
        // and theme changes to windows that follow the theme's decorations.
        let system = win.view.window.decorations_now().is_system();
        let resizable = win.view.window.is_resizable();
        let min_size = os_min_size(&win.view.window, || win.os.current_monitor());
        let mut set_min_size = min_size != win.os_min_size;
        // winit ignores them in full screen: wait until it is left.
        let wait = cfg!(target_os = "macos") && win.os.fullscreen().is_some();
        #[cfg(target_os = "macos")]
        if wait && !crate::platform::macos::is_full_screen(&win.os) {
            win.os.request_redraw(); // about to be, or just entering it
        }
        if !wait && (win.view.window.take_chrome_changed() || system != win.os_decorations) {
            win.os_decorations = system;
            win.os.set_decorations(system);
            win.os.set_resizable(resizable);
            if resizable {
                // winit (Wayland) locks min = max = the current size when
                // resizing is turned off, and "restores" those same values
                // when it is turned back on. Set the right ones ourselves.
                set_min_size = true;
                win.os.set_max_inner_size(None::<LogicalSize<f64>>);
            }
            win.view.chrome_pressed = None;
        }
        // Not while resizing is off: that is a smallest size of its own.
        if set_min_size && resizable {
            win.os.set_min_inner_size(min_size);
            win.os_min_size = min_size;
        }

        // Animations read the clock once per frame, so the record and
        // redraw passes below draw the same picture.
        crate::ui::animation::begin_frame(Instant::now());
        crate::ui::timer::run_frame_fns();
        let scale = Host::scale(&*win.os);
        let logical = win.os.logical_size();
        let maximized = Host::is_maximized(&*win.os);
        let decorations = Host::decorations(&*win.os, &win.view.window);
        win.view.lay_out(&self.text, decorations.content_rect(logical, maximized), insets_now(&win.os), scale);

        let (width, height) = (size.width as usize, size.height as usize);
        let view = &win.view;
        let paint = |canvas: &mut crate::render::canvas::Canvas| {
            canvas.clear(theme::current().background);
            view.paint(canvas);
            decorations.paint(
                canvas,
                view.window.title(),
                logical,
                maximized,
                view.window.is_resizable(),
                view.input.mouse,
                view.chrome_pressed,
            );
        };
        // Whether this frame differs from the last one.
        let mut changed = false;
        match &mut win.output {
            Output::None => {}
            Output::Cpu(cpu) => {
                let damage = cpu.frame.render(width, height, scale, &self.text, paint);
                changed = !damage.is_empty();
                crate::ui::animation::end_frame();
                present(cpu, damage);
            }
            #[cfg(feature = "gpu")]
            Output::Gpu(ws) => {
                if let Some(gpu) = &mut self.gpu {
                    changed = gpu.render(ws, width as u32, height as u32, scale, &self.text, paint);
                    if changed {
                        self.unpresented.remove(&id);
                    } else {
                        self.unpresented.insert(id, Instant::now());
                    }
                }
                crate::ui::animation::end_frame();
            }
        }
        let bar = || {
            let buttons = decorations.access_buttons(logical, maximized, win.view.window.is_resizable());
            buttons.into_iter().map(|(_, button)| button).collect()
        };
        win.access.update(&win.view.window, Rect::new(Point::ZERO, logical), scale, changed, bar);
        #[cfg(target_os = "macos")]
        win.sync_input_method();
        // Something is animating: draw again as soon as possible.
        let mut later = crate::ui::animation::take_frame_at();
        if crate::ui::animation::take_frame_request() {
            // iOS ignores requests made while it is drawing.
            if cfg!(target_os = "ios") {
                later = Some(Instant::now());
            } else {
                win.os.request_redraw();
            }
        }
        match later {
            Some(at) => self.paced.insert(id, at),
            None => self.paced.remove(&id),
        };
    }
}

impl Runtime {
    /// Do what is left to do after window `id` handled input.
    fn after(&mut self, el: &ActiveEventLoop, id: WindowId, after: After) {
        match after {
            After::Nothing => {}
            After::Handlers => self.after_handlers(el),
            After::Close => self.close(el, id),
        }
    }

    /// Do what screen readers and the like ask for.
    fn assist(&mut self, el: &ActiveEventLoop) {
        let mut requests = Vec::new();
        for (id, win) in &mut self.windows {
            if win.access.wants_frame() {
                win.os.request_redraw();
            }
            requests.extend(win.access.take_requests().into_iter().map(|request| (*id, request)));
        }
        for (id, request) in requests {
            // An earlier one may have closed it.
            let Some(win) = self.windows.get_mut(&id) else { continue };
            if let accessibility::Request::TitleButton(i) = request {
                let decorations = Host::decorations(&*win.os, &win.view.window);
                let maximized = Host::is_maximized(&*win.os);
                let buttons =
                    decorations.access_buttons(win.os.logical_size(), maximized, win.view.window.is_resizable());
                match buttons.get(i) {
                    Some((ChromeButton::Minimize, _)) => win.os.minimize(),
                    Some((ChromeButton::Maximize, _)) => win.os.maximize_clicked(),
                    Some((ChromeButton::Close, _)) => self.close(el, id),
                    None => {}
                }
                continue;
            }
            request.perform();
            self.after_handlers(el);
        }
    }

    /// Fingers held still long enough do something (see `View::hold`).
    fn hold(&mut self, el: &ActiveEventLoop) {
        let now = Instant::now();
        let mut ran = false;
        for w in self.windows.values_mut() {
            ran |= w.view.hold(&*w.os, now) == After::Handlers;
        }
        if ran {
            self.after_handlers(el);
        }
    }

    /// The Back button: close what is on top, then this page; on the first
    /// page, leave the app.
    #[cfg(target_os = "android")]
    fn back(&mut self, el: &ActiveEventLoop, id: WindowId) {
        let Some(win) = self.windows.get_mut(&id) else {
            return;
        };
        if win.view.back() {
            self.after_handlers(el);
        } else {
            crate::platform::android::move_to_back();
        }
    }

    /// Keep the on-screen keyboard in step with the focused widget. `tapped`:
    /// a tap just ended.
    #[cfg(any(target_os = "android", target_os = "ios"))]
    fn sync_keyboard(&mut self, tapped: bool) {
        let Some(win) = self.main_id.and_then(|id| self.windows.get_mut(&id)) else {
            return;
        };
        #[cfg(target_os = "android")]
        let changed = self.keyboard.sync(&win.view.window, tapped);
        #[cfg(target_os = "ios")]
        let changed = self.keyboard.sync(&win.os, &win.view.window, tapped);
        if changed {
            win.view.show_field = true;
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
        #[cfg(target_os = "ios")]
        {
            for w in self.windows.values() {
                ios::show_in_scene(&w.os);
            }
            self.redraw_all();
        }
        // Back from the background: the windows need new surfaces.
        self.suspended = false;
        let bare: Vec<(WindowId, Arc<OsWindow>)> = self
            .windows
            .iter()
            .filter(|(_, w)| matches!(w.output, Output::None))
            .map(|(id, w)| (*id, w.os.clone()))
            .collect();
        for (id, os) in bare {
            let output = self.output_for(el, &os);
            if let Some(win) = self.windows.get_mut(&id) {
                win.output = output;
            }
            os.request_redraw();
        }
    }

    /// In the background. Android destroys the window's surface as soon as
    /// this returns, so let go of it; elsewhere it stays.
    fn suspended(&mut self, _el: &ActiveEventLoop) {
        if !cfg!(target_os = "android") {
            return;
        }
        self.suspended = true;
        self.paced.clear();
        #[cfg(feature = "gpu")]
        self.unpresented.clear();
        for win in self.windows.values_mut() {
            win.output = Output::None;
            win.view.touch = None;
            win.view.fingers = Default::default();
            win.view.fling = None;
        }
    }

    /// The on-screen keyboard did something.
    #[cfg(any(target_os = "android", target_os = "ios"))]
    fn user_event(&mut self, el: &ActiveEventLoop, _: ()) {
        while let Some(key) = self.keyboard.next_key() {
            let Some(win) = self.main_id.and_then(|id| self.windows.get_mut(&id)) else {
                return;
            };
            win.view.window.hide_tooltip();
            win.view.window.dispatch_key(&key);
            win.view.show_field = true; // the caret moved
            self.after_handlers(el);
            self.sync_keyboard(false);
        }
    }

    /// Pick up windows passed to the free `show()` while running.
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.main_id.is_some() && !el.exiting() {
            self.check_gpu();
            self.switch_backend(el);
            self.apply_vsync();
            self.open_queued(el);
            self.hold(el);
            self.assist(el);
            if wake::run_woken() {
                self.after_handlers(el);
            }
            #[cfg(any(target_os = "android", target_os = "ios"))]
            self.sync_keyboard(false);
            // The system bars or the keyboard came, went or moved.
            #[cfg(any(target_os = "android", target_os = "ios"))]
            for w in self.windows.values() {
                if w.view.insets != insets_now(&w.os) {
                    w.os.request_redraw();
                }
            }
            #[cfg(target_os = "ios")]
            for w in self.windows.values_mut() {
                let background = theme::current().background;
                if w.status_bar_on.replace(background) != Some(background) {
                    ios::status_bar_on(&w.os, background);
                }
            }
        }
        // Run due timers, deal with what they did, and sleep until the next
        // one.
        let (ran, next) = crate::ui::timer::run_due(Instant::now());
        if ran && !el.exiting() {
            self.after_handlers(el);
        }
        self.bring_to_front();
        // Redraws held back until now.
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
        let held = self.windows.values().filter_map(|w| w.view.hold_due());
        let next = next.into_iter().chain(self.paced.values().copied()).chain(held).min();
        el.set_control_flow(match next {
            Some(at) => ControlFlow::WaitUntil(at),
            None => ControlFlow::Wait,
        });
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(win) = self.windows.get_mut(&id) else {
            return;
        };
        win.access.process_event(&win.os, &event);
        match event {
            WindowEvent::CloseRequested => self.close(el, id),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                win.os.request_redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                win.view.pointer_moved(&*win.os, (position.x as f32, position.y as f32));
            }
            WindowEvent::CursorLeft { .. } => win.view.pointer_left(&*win.os),
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. }
                if mac_keys() && win.modifiers == ModifiersState::CONTROL =>
            {
                win.ctrl_click = true;
                if win.view.context_menu(&*win.os) {
                    self.after_handlers(el);
                }
            }
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. }
                if win.ctrl_click =>
            {
                win.ctrl_click = false;
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                win.view.press(&*win.os)
            }
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } => {
                let after = win.view.release(&*win.os);
                self.after(el, id, after);
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                win.set_modifiers(modifiers.state());
            }
            // winit doesn't say which of these are held there.
            #[cfg(target_os = "android")]
            WindowEvent::KeyboardInput { event, .. } if modifier(&event).is_some() => {
                let mut held = win.modifiers;
                held.set(modifier(&event).unwrap_or_default(), event.state == ElementState::Pressed);
                win.set_modifiers(held);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                #[cfg(target_os = "android")]
                if event.logical_key == OsKey::Named(NamedKey::BrowserBack) {
                    self.back(el, id);
                    return;
                }
                // What every Mac app does with these.
                if mac_keys() && win.modifiers == ModifiersState::SUPER && !event.repeat {
                    match &event.logical_key {
                        OsKey::Character(c) if c.eq_ignore_ascii_case("w") => return self.close(el, id),
                        OsKey::Character(c) if c.eq_ignore_ascii_case("m") => return Host::minimize(&*win.os),
                        _ => {}
                    }
                }
                #[cfg(target_os = "macos")]
                if win.modifiers == ModifiersState::SUPER | ModifiersState::CONTROL
                    && matches!(&event.logical_key, OsKey::Character(c) if c.eq_ignore_ascii_case("f"))
                {
                    if !event.repeat {
                        crate::platform::macos::toggle_full_screen(&win.os);
                    }
                    return;
                }
                if win.modifiers.control_key() || (mac_keys() && win.modifiers.super_key()) {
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
                let Some(mut key) = to_key(&event.logical_key, event.text.as_deref(), win.modifiers) else {
                    return;
                };
                win.view.window.hide_tooltip();
                win.view.window.dispatch_key(&key);
                // It may have been typed into a password box.
                if let Key::Text(s) = &mut key {
                    s.zeroize();
                }
                self.after_handlers(el);
            }
            WindowEvent::MouseWheel { delta, .. } if win.modifiers.control_key() => {
                let steps = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    // A trackpad sends many small ones.
                    MouseScrollDelta::PixelDelta(p) => {
                        win.zoom_scroll += p.y as f32 / win.os.scale_factor() as f32;
                        let steps = (win.zoom_scroll / ZOOM_STEP).trunc();
                        win.zoom_scroll -= steps * ZOOM_STEP;
                        steps
                    }
                };
                if steps > 0.0 {
                    scale::zoom_in();
                } else if steps < 0.0 {
                    scale::zoom_out();
                } else {
                    return;
                }
                self.after_handlers(el);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let Some(at) = win.view.input.mouse else {
                    return;
                };
                let (dx, dy) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (x * WHEEL_STEP, y * WHEEL_STEP),
                    MouseScrollDelta::PixelDelta(p) => {
                        let s = Host::scale(&*win.os);
                        (p.x as f32 / s, p.y as f32 / s)
                    }
                };
                win.view.window.hide_tooltip();
                // Sideways on a trackpad, a wheel that tilts, or Shift on a
                // Mac: like a finger, that must not scroll up or down.
                let scrolled = if dx.abs() > dy.abs() {
                    finger::along(Axis::Horizontal, || win.view.window.scroll(at, dx))
                } else {
                    win.view.window.scroll(at, dy)
                };
                if scrolled {
                    win.os.request_redraw();
                }
            }
            WindowEvent::PinchGesture { delta, phase, .. } => {
                if phase == TouchPhase::Started {
                    win.pinch = Some(TrackpadPinch::new(scale::scale()));
                }
                let Some(pinch) = &mut win.pinch else { return };
                let wanted = pinch.moved(delta as f32);
                if matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled) {
                    win.pinch = None;
                }
                if wanted != scale::scale() {
                    scale::set_scale(wanted);
                    self.after_handlers(el);
                }
            }
            // Put together by the system from several keys.
            WindowEvent::Ime(Ime::Commit(text)) => {
                let text: String = text.chars().filter(|c| !c.is_control()).collect();
                if !text.is_empty() {
                    win.view.window.hide_tooltip();
                    win.view.window.dispatch_key(&Key::Text(text));
                    self.after_handlers(el);
                }
            }
            WindowEvent::Focused(true) => {
                if std::mem::take(&mut win.asks_attention) {
                    win.os.request_user_attention(None);
                }
            }
            WindowEvent::Focused(false) => {
                // Letting go of them elsewhere goes unnoticed.
                #[cfg(target_os = "android")]
                win.set_modifiers(ModifiersState::empty());
                win.view.window.hide_tooltip();
                win.view.window.settle_focus();
                if win.view.window.close_transient_layers() {
                    win.os.request_redraw();
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Right, .. } => {
                if win.view.context_menu(&*win.os) {
                    self.after_handlers(el);
                }
            }
            WindowEvent::Touch(touch) => {
                let px = (touch.location.x as f32, touch.location.y as f32);
                let after = win.view.touch(&*win.os, touch.id, touch.phase, px);
                let tapped = win.view.take_tapped();
                self.after(el, id, after);
                #[cfg(any(target_os = "android", target_os = "ios"))]
                if tapped {
                    self.sync_keyboard(true);
                }
                let _ = tapped;
            }
            WindowEvent::RedrawRequested => {
                self.redraw(id);
                // iOS draws after `about_to_wait`, which has to see to the
                // next frame and timers started since: go around once more.
                // Not in the background, where that would never end.
                #[cfg(target_os = "ios")]
                if !ios::in_background() {
                    el.set_control_flow(ControlFlow::WaitUntil(Instant::now()));
                }
            }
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

/// Turn a winit key press (the key, and the text it types) into our `Key`.
/// `None` for keys we ignore, including shortcuts (Ctrl/Alt/Super held) other
/// than Ctrl+A/C/X/V/Z/Y. On a Mac these are with Command, and Option types
/// characters: on many keyboards @, [ and the like.
fn to_key(logical: &OsKey, text: Option<&str>, modifiers: ModifiersState) -> Option<Key> {
    if let OsKey::Named(named) = logical {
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
    let mac = mac_keys();
    let command = modifiers.super_key() || (modifiers.control_key() && !mac);
    if command && !modifiers.alt_key() {
        if let OsKey::Character(c) = logical {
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
    if command || modifiers.control_key() || (modifiers.alt_key() && !mac) {
        return None;
    }
    let text: String = text?.chars().filter(|c| !c.is_control()).collect();
    (!text.is_empty()).then_some(Key::Text(text))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::modifiers::with_mac_keys;

    const CTRL: ModifiersState = ModifiersState::CONTROL;
    const ALT: ModifiersState = ModifiersState::ALT;
    const LOGO: ModifiersState = ModifiersState::SUPER;

    /// What pressing the key that types `s` with `held` does.
    fn typed(s: &str, held: ModifiersState) -> Option<Key> {
        to_key(&OsKey::Character(s.into()), Some(s), held)
    }

    #[test]
    fn shortcuts_and_option_on_a_mac() {
        with_mac_keys(true, || {
            assert_eq!(typed("c", LOGO), Some(Key::Copy));
            assert_eq!(typed("Z", LOGO | ModifiersState::SHIFT), Some(Key::Redo));
            assert_eq!(typed("c", CTRL), None);
            assert_eq!(typed("s", LOGO), None);
            assert_eq!(typed("@", ALT), Some(Key::Text("@".into())));
            assert_eq!(typed("@", ALT | LOGO), None);
        });
    }

    #[test]
    fn shortcuts_elsewhere() {
        with_mac_keys(false, || {
            assert_eq!(typed("c", CTRL), Some(Key::Copy));
            assert_eq!(typed("a", ModifiersState::empty()), Some(Key::Text("a".into())));
            assert_eq!(typed("a", ALT), None);
            assert_eq!(typed("s", CTRL), None);
        });
    }
}
