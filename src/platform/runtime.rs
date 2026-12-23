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
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key as OsKey, ModifiersState, NamedKey};
use winit::window::{CursorIcon, ResizeDirection, Window as OsWindow, WindowId};

use crate::base::geometry::{Point, Rect, Size};
#[cfg(target_os = "android")]
use crate::platform::android::keyboard::Keyboard;
use crate::platform::backend::{self, Backend};
use crate::platform::touch::{Fling, Lift, Mode, Move, Touch};
use crate::render::frame::{Frame, PxRect};
use crate::render::text::Text;
use crate::ui::chrome::{ChromeButton, Edge, Hit};
use crate::ui::{finger, scale, theme};
use crate::ui::widgets::Axis;
use crate::ui::widget::{self, Action, Constraints, Cursor, DragFn, Input, Key, Widget, WidgetClone};
use crate::ui::window::{take_queued, Layer, PressTarget, Window, WindowIcon};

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
        suspended: false,
        #[cfg(target_os = "android")]
        keyboard: Keyboard::default(),
    };
    event_loop.run_app(&mut rt)?;
    // The process outlives the app's window, but winit allows one event
    // loop per process: end it, so opening the app again starts afresh.
    #[cfg(target_os = "android")]
    std::process::exit(0);
    #[cfg(not(target_os = "android"))]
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
    /// The finger on the screen.
    touch: Option<Touch>,
    /// Scrolling that goes on after the finger let go.
    fling: Option<Fling>,
    /// Pages below `window`, the main one first. Only where an app has a
    /// single OS window (`ONE_WINDOW`).
    under: Vec<Window>,
    /// The covered edges the last frame was drawn for.
    insets: Insets,
    /// Where the last frame's contents went.
    place: Place,
    /// Bring what is typed into back into view with the next frame.
    show_field: bool,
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

/// Phones give an app one window, filling the screen: windows passed to
/// `show()` open as pages in it, one over the other.
const ONE_WINDOW: bool = cfg!(any(target_os = "android", target_os = "ios"));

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

    /// The pointer moved to `x`, `y` (physical pixels).
    fn pointer_moved(&mut self, (x, y): (f32, f32)) {
        self.cursor_px = Some((x, y));
        let s = self.scale();
        let at = Point::new(x / s, y / s);
        self.input.mouse = Some(at);
        if let Some(drag) = self.drag.as_mut() {
            drag(at);
            self.window.pointer_moved(None);
        } else if self.chrome_pressed.is_none() {
            let hit = self.hit(at);
            let cursor = match hit {
                Hit::Resize(edge) => resize_icon(edge),
                Hit::Content => icon(self.window.cursor_at(at).unwrap_or_default()),
                Hit::Caption | Hit::Button(_) => CursorIcon::Default,
            };
            self.set_cursor(cursor);
            self.window
                .pointer_moved((hit == Hit::Content).then_some(at));
        }
        self.os.request_redraw();
    }

    fn pointer_left(&mut self) {
        self.cursor_px = None;
        self.input.mouse = None;
        self.window.pointer_moved(None);
        self.os.request_redraw();
    }

    /// The left button went down (or a finger did what counts as that).
    fn press(&mut self) {
        // Presses on our own title bar, buttons and edges.
        let hit = self.input.mouse.map_or(Hit::Content, |at| self.hit(at));
        self.window.hide_tooltip();
        self.press_layer = None;
        if hit != Hit::Content {
            // Outside the content: just close open popups and menus.
            if self.window.close_transient_layers() {
                self.os.request_redraw();
                return;
            }
        } else if let Some(at) = self.input.mouse {
            // A toast takes the press (and goes away); an open
            // popup takes presses inside it, a press anywhere else
            // just closes it; a dialog takes them all.
            if self.window.toasts().press(at) {
                self.os.request_redraw();
                return;
            }
            match self.window.press_target(at) {
                PressTarget::Content => {}
                PressTarget::Blocked => {
                    self.os.request_redraw();
                    return;
                }
                PressTarget::Layer(layer, kind) => {
                    if kind == Layer::Modal {
                        self.window.drop_focus_for_press();
                    }
                    self.input.pressed_at = Some(at);
                    self.drag = layer.drag_start(at);
                    self.press_layer = Some(layer);
                    self.os.request_redraw();
                    return;
                }
            }
        }
        match hit {
            Hit::Resize(edge) => {
                let _ = self.os.drag_resize_window(resize_direction(edge));
                return;
            }
            Hit::Caption => {
                let now = Instant::now();
                let double = self
                    .last_caption_click
                    .is_some_and(|t| now.duration_since(t) < DOUBLE_CLICK);
                if double && self.window.is_resizable() {
                    self.last_caption_click = None;
                    self.toggle_maximized();
                } else {
                    self.last_caption_click = Some(now);
                    let _ = self.os.drag_window();
                }
                return;
            }
            Hit::Button(button) => {
                self.chrome_pressed = Some(button);
                self.os.request_redraw();
                return;
            }
            Hit::Content => {}
        }
        self.input.pressed_at = self.input.mouse;
        // Clicking anywhere drops focus; a text box under the
        // pointer takes it back when the click completes.
        self.window.drop_focus_for_press();
        let _ = widget::take_drag_release(); // a leftover from an odd release
        if let Some(at) = self.input.mouse {
            self.drag = self.window.content().drag_start(at);
        }
        self.os.request_redraw();
    }

    /// `press` for a finger at `at`.
    fn press_at(&mut self, at: Point) {
        let s = self.scale();
        self.cursor_px = Some((at.x * s, at.y * s));
        self.input.mouse = Some(at);
        self.input.pressed_at = None; // only shown so far
        self.press();
    }

    /// The finger just turned out to be swiping, `by` so far, and is now at
    /// `px`. Up and down scrolls what is under it if that can scroll, else
    /// drags it; sideways it is the other way around, so sliders and the
    /// like work inside something that scrolls.
    fn swipe(&mut self, axis: Axis, by: f32, px: (f32, f32)) {
        let Some(start) = self.touch.as_ref().map(|t| t.start) else {
            return;
        };
        self.input.pressed_at = None;
        let mut mode = Mode::Done;
        if axis == Axis::Vertical && self.starts_scrolling(start, axis, by) {
            mode = Mode::Scroll(axis);
        } else {
            finger::along(axis, || self.press_at(start));
            if self.drag.is_some() {
                mode = Mode::Drag;
                self.pointer_moved(px);
            } else {
                // Nothing to drag: take the press back.
                self.input.pressed_at = None;
                self.press_layer = None;
                self.chrome_pressed = None;
                self.window.settle_focus();
                if axis == Axis::Horizontal && self.starts_scrolling(start, axis, by) {
                    mode = Mode::Scroll(axis);
                }
            }
        }
        if mode != Mode::Drag {
            self.pointer_left();
        }
        if let Some(touch) = &mut self.touch {
            touch.set_mode(mode);
        }
        self.os.request_redraw();
    }

    /// Scroll what is at `at`, if it can scroll along `axis` at all: at its
    /// end it doesn't move, but the finger may still turn around.
    fn starts_scrolling(&self, at: Point, axis: Axis, by: f32) -> bool {
        finger::along(axis, || {
            if self.window.scroll(at, by) {
                return true;
            }
            let back = -0.5 * by.signum();
            let turns = self.window.scroll(at, back);
            if turns {
                self.window.scroll(at, -back);
            }
            turns
        })
    }

    /// Show `window` over the current page (where apps have one window).
    fn push_page(&mut self, window: Window) {
        self.under.push(std::mem::replace(&mut self.window, window));
        self.forget_pointer();
    }

    /// Another page is showing: what the pointer was doing is over.
    fn forget_pointer(&mut self) {
        self.drag = None;
        let _ = widget::take_drag_release();
        self.press_layer = None;
        self.chrome_pressed = None;
        self.touch = None;
        self.fling = None;
        self.cursor_px = None;
        self.input = Input::default();
        self.os.request_redraw();
    }
}

/// Drop the pages that asked to close; the one below the top one shows
/// next. Returns true if the main (first) one did: then everything closes.
fn close_pages(window: &mut Window, under: &mut Vec<Window>) -> bool {
    if under.first().unwrap_or(window).close_requested() {
        return true;
    }
    under.retain(|w| !w.close_requested());
    if window.close_requested() {
        if let Some(below) = under.pop() {
            *window = below;
        }
    }
    false
}

/// Space kept between what is typed into and the keyboard.
const FIELD_MARGIN: f32 = 8.0;

/// Where a window's contents go.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Place {
    /// For the page, or the dialog open over it.
    page: Rect,
    /// How far the page (or dialog) is moved up from there.
    pan: f32,
    /// What the on-screen keyboard leaves free, for everything else.
    free: Rect,
    /// The page ignores the keyboard, instead of being fitted into `free`.
    ignores_keyboard: bool,
}

/// Lay out everything in `window`.
fn lay_out(text: &Text, window: &Window, place: Place) {
    window.begin_layout();
    let page_at = Point::new(place.page.x, place.page.y - place.pan);
    let page_size = Size::new(place.page.w, place.page.h);
    let free = Constraints::loose(Size::new(place.free.w, place.free.h));
    let layers = window.layers();
    let dialog = layers.iter().rposition(|(_, kind)| *kind == Layer::Modal);
    let origin = if dialog.is_none() { page_at } else { place.page.origin() };
    window.content().layout(text, origin, Constraints::tight(page_size));
    // Popups, menus and dialogs, bottom to top, then toasts and the
    // tooltip. They get all the room there is and place themselves.
    for (i, (layer, _)) in layers.iter().enumerate() {
        if dialog == Some(i) {
            layer.layout(text, page_at, Constraints::loose(page_size));
        } else {
            layer.layout(text, place.free.origin(), free);
        }
    }
    window.toasts().layout(text, place.free.origin(), free);
    window.tooltip().layout(text, place.free.origin(), free);
}

/// Lay out `window` so that what is typed into shows. `area` is all the
/// room, `free` what the keyboard leaves of it. The page is fitted into
/// `free`; where that squeezes the field out, it keeps its size and moves up
/// instead. Returns what it settled on.
fn lay_out_showing_field(text: &Text, window: &Window, area: Rect, free: Rect) -> Place {
    let fitted = Place { page: free, free, ..Place::default() };
    let whole = Place { page: area, free, ignores_keyboard: true, ..Place::default() };
    // Lay out as `place` says, scroll to the field, and see where it is.
    let field_in = |place: Place| {
        lay_out(text, window, place);
        let widget = window.typing_in()?;
        window.scroll_to_show(widget.base(), widget.text_input()?.area);
        lay_out(text, window, place);
        let field = widget.text_input()?.area;
        Some((field, window.shows_area(widget.base(), field, place.page)))
    };
    let height = if area == free { None } else { field_in(whole).map(|(field, _)| field.h) };
    match (field_in(fitted), height) {
        (Some((field, shows)), Some(height)) if !shows || field.h < height - 0.5 => {}
        _ => return fitted,
    }
    let Some((field, _)) = field_in(whole) else {
        return whole;
    };
    let below = field.y + field.h + FIELD_MARGIN - (free.y + free.h);
    // Rather show its top than its bottom.
    let place = Place { pan: below.min(field.y - area.y).max(0.0), ..whole };
    lay_out(text, window, place);
    place
}

/// How much of each edge of the window the system covers (status bar,
/// camera cutout), in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Insets {
    pub(crate) left: f32,
    pub(crate) top: f32,
    pub(crate) right: f32,
    pub(crate) bottom: f32,
    /// How much the on-screen keyboard covers, from the bottom edge up.
    pub(crate) keyboard: f32,
}

impl Insets {
    fn now() -> Insets {
        #[cfg(target_os = "android")]
        return crate::platform::android::insets();
        #[cfg(not(target_os = "android"))]
        Insets::default()
    }

    /// `area` (logical pixels, `scale` physical ones each) without the
    /// covered edges.
    fn inside(&self, area: Rect, scale: f32) -> Rect {
        let (l, t) = (self.left / scale, self.top / scale);
        let (r, b) = (self.right / scale, self.bottom / scale);
        Rect::new(
            Point::new(area.x + l, area.y + t),
            Size::new((area.w - l - r).max(0.0), (area.h - t - b).max(0.0)),
        )
    }

    /// These, with the keyboard covering the bottom edge too.
    fn with_keyboard(&self) -> Insets {
        Insets { bottom: self.bottom.max(self.keyboard), ..*self }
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
    /// In the background, with no surfaces to draw into (Android).
    suspended: bool,
    #[cfg(target_os = "android")]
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
                touch: None,
                fling: None,
                under: Vec::new(),
                insets: Insets::default(),
                place: Place::default(),
                show_field: false,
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
        for w in take_queued() {
            match self.main_id.and_then(|id| self.windows.get_mut(&id)) {
                Some(main) if ONE_WINDOW => main.push_page(w),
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
                let shown = w.window.clone();
                let close = close_pages(&mut w.window, &mut w.under);
                if !w.window.same(&shown) {
                    w.forget_pointer();
                }
                close.then_some(*id)
            })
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

        // A let-go swipe scrolls on, a bit further every frame.
        if let Some(fling) = &mut win.fling {
            let by = fling.step(Instant::now());
            let moved = finger::along(fling.axis, || win.window.scroll(fling.at, by));
            if moved && !fling.done() {
                crate::ui::animation::request_frame();
            } else {
                win.fling = None;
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
        let insets = Insets::now();
        if insets != win.insets {
            win.insets = insets;
            win.show_field = true;
        }
        let content = decorations.content_rect(logical, maximized);
        let area = win.insets.inside(content, scale);
        let free = win.insets.with_keyboard().inside(content, scale);

        // Once in place, the field may be scrolled away from.
        if std::mem::take(&mut win.show_field) {
            win.place = lay_out_showing_field(&self.text, &win.window, area, free);
        } else {
            let page = if win.place.ignores_keyboard { area } else { free };
            win.place = Place { page, free, ..win.place };
            lay_out(&self.text, &win.window, win.place);
        }
        let root = win.window.content();
        let layers = win.window.layers();
        let overlays: [Box<dyn Widget>; 2] = [
            win.window.toasts().clone_box(),
            win.window.tooltip().clone_box(),
        ];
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
            Output::None => {}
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

impl Runtime {
    /// The left button was let go: finish a drag, or click.
    fn release(&mut self, el: &ActiveEventLoop, id: WindowId) {
        let Some(win) = self.windows.get_mut(&id) else {
            return;
        };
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

    /// Open the context menu of the widget under the pointer, if it has one.
    /// Returns whether it did.
    fn context_menu(&mut self, el: &ActiveEventLoop, id: WindowId) -> bool {
        let Some(win) = self.windows.get_mut(&id) else {
            return false;
        };
        // Right-click: open the context menu of the widget under
        // the pointer, if it has one.
        let Some(at) = win.input.mouse else {
            return false;
        };
        if win.drag.is_some() || win.chrome_pressed.is_some() || win.hit(at) != Hit::Content {
            return false;
        }
        win.window.hide_tooltip();
        match win.window.context_at(at) {
            Some(open) => {
                let window = win.window.clone();
                open(&window, at);
                self.after_handlers(el);
                true
            }
            None => {
                win.os.request_redraw();
                false
            }
        }
    }

    /// A finger touched the screen, moved or was lifted. Only the first
    /// finger counts.
    fn touch(&mut self, el: &ActiveEventLoop, id: WindowId, event: winit::event::Touch) {
        let Some(win) = self.windows.get_mut(&id) else {
            return;
        };
        let now = Instant::now();
        let px = (event.location.x as f32, event.location.y as f32);
        let s = win.scale();
        let at = Point::new(px.0 / s, px.1 / s);
        if event.phase == TouchPhase::Started {
            if win.touch.is_none() {
                // A finger that stops the scrolling does nothing else.
                let stopped = win.fling.take().is_some();
                win.touch = Some(Touch::new(event.id, at, now, !stopped));
                if !stopped {
                    // Show what is under it as pressed. The press itself
                    // waits until it turns out not to be a swipe.
                    win.cursor_px = Some(px);
                    win.input.mouse = Some(at);
                    win.input.pressed_at = Some(at);
                }
                win.os.request_redraw();
            }
            return;
        }
        let Some(touch) = win.touch.as_mut().filter(|t| t.id == event.id) else {
            return;
        };
        match event.phase {
            TouchPhase::Started => {}
            TouchPhase::Moved => {
                let start = touch.start;
                match touch.moved(at, now) {
                    Move::Nothing => {}
                    Move::Swipe(axis, by) => win.swipe(axis, by, px),
                    Move::Scroll(axis, by) => {
                        if finger::along(axis, || win.window.scroll(start, by)) {
                            win.os.request_redraw();
                        }
                    }
                    Move::Drag => win.pointer_moved(px),
                }
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                let (start, lift) = (touch.start, touch.lifted(now));
                win.touch = None;
                let cancelled = event.phase == TouchPhase::Cancelled;
                match lift {
                    Lift::Tap if !cancelled => {
                        win.press_at(start);
                        self.release(el, id);
                        #[cfg(target_os = "android")]
                        self.sync_keyboard(true);
                    }
                    Lift::Drop => self.release(el, id),
                    Lift::Fling(axis, speed) if !cancelled => {
                        win.fling = Some(Fling::new(start, axis, speed, now));
                    }
                    _ => {}
                }
                // No finger, no pointer: nothing stays hovered.
                if let Some(win) = self.windows.get_mut(&id) {
                    win.input.pressed_at = None;
                    win.pointer_left();
                }
            }
        }
    }

    /// Fingers held still long enough open the context menu of what is
    /// under them, or else act as the mouse with its button held.
    fn held_fingers(&mut self, el: &ActiveEventLoop) {
        let now = Instant::now();
        let held: Vec<(WindowId, Point)> = self
            .windows
            .iter()
            .filter_map(|(id, w)| {
                let touch = w.touch.as_ref()?;
                (touch.hold_due()? <= now).then_some((*id, touch.start))
            })
            .collect();
        for (id, at) in held {
            let Some(win) = self.windows.get_mut(&id) else { continue };
            if let Some(touch) = &mut win.touch {
                touch.set_mode(Mode::Drag);
            }
            win.input.mouse = Some(at);
            // Outside an open popup, holding just closes it, as a tap does.
            let outside = win.window.top_layer().is_some_and(|(layer, _)| !layer.rect().contains(at));
            let menu = !outside && self.context_menu(el, id);
            let Some(win) = self.windows.get_mut(&id) else { continue };
            if menu {
                if let Some(touch) = &mut win.touch {
                    touch.set_mode(Mode::Done);
                }
                win.input.pressed_at = None;
                win.pointer_left();
            } else {
                win.press_at(at);
            }
        }
    }

    /// Keep the on-screen keyboard in step with the focused widget. `tapped`:
    /// a tap just ended.
    #[cfg(target_os = "android")]
    fn sync_keyboard(&mut self, tapped: bool) {
        let Some(win) = self.main_id.and_then(|id| self.windows.get_mut(&id)) else {
            return;
        };
        if self.keyboard.sync(&win.window, tapped) {
            win.show_field = true;
            win.os.request_redraw();
        }
    }

    /// The Back button: close what is on top, then this page; on the first
    /// page, leave the app.
    #[cfg(target_os = "android")]
    fn back(&mut self, el: &ActiveEventLoop, id: WindowId) {
        let Some(win) = self.windows.get_mut(&id) else {
            return;
        };
        if win.window.top_layer().is_some() {
            win.window.dispatch_key(&Key::Escape);
        } else if !win.under.is_empty() {
            win.window.close();
        } else {
            crate::platform::android::move_to_back();
            return;
        }
        self.after_handlers(el);
    }
}

impl ApplicationHandler for Runtime {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if let Some(main) = self.main.take() {
            let id = self.create_window(el, main);
            self.main_id = Some(id);
            self.open_queued(el);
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
            win.touch = None;
            win.fling = None;
        }
    }

    /// The on-screen keyboard did something.
    #[cfg(target_os = "android")]
    fn user_event(&mut self, el: &ActiveEventLoop, _: ()) {
        while let Some(key) = self.keyboard.next_key() {
            let Some(win) = self.main_id.and_then(|id| self.windows.get_mut(&id)) else {
                return;
            };
            win.window.hide_tooltip();
            win.window.dispatch_key(&key);
            win.show_field = true; // the caret moved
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
            self.held_fingers(el);
            #[cfg(target_os = "android")]
            self.sync_keyboard(false);
            // The system bars or the keyboard came, went or moved.
            #[cfg(target_os = "android")]
            for w in self.windows.values() {
                if w.insets != Insets::now() {
                    w.os.request_redraw();
                }
            }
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
        let held = self.windows.values().filter_map(|w| w.touch.as_ref()?.hold_due());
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
        match event {
            WindowEvent::CloseRequested => self.close(el, id),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                win.os.request_redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                win.pointer_moved((position.x as f32, position.y as f32));
            }
            WindowEvent::CursorLeft { .. } => win.pointer_left(),
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => win.press(),
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => self.release(el, id),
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
                #[cfg(target_os = "android")]
                if event.logical_key == OsKey::Named(NamedKey::BrowserBack) {
                    self.back(el, id);
                    return;
                }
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
                self.context_menu(el, id);
            }
            WindowEvent::Touch(touch) => self.touch(el, id, touch),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::container::Container;
    use crate::ui::widget::Sizing;
    use crate::ui::widgets::{ScrollView, Stack, TextBox};

    #[test]
    fn closing_a_page_shows_the_one_below() {
        let (main, second, third) = (Window::new("main"), Window::new("2"), Window::new("3"));
        let mut under = vec![main.clone(), second.clone()];
        let mut top = third.clone();
        assert!(!close_pages(&mut top, &mut under));
        assert!(top.same(&third), "nothing asked to close");

        // One in the middle and the top one at once.
        second.close();
        third.close();
        assert!(!close_pages(&mut top, &mut under));
        assert!(top.same(&main) && under.is_empty());

        main.close();
        assert!(close_pages(&mut top, &mut under), "the main one quits");
    }

    #[test]
    fn closing_the_main_page_quits_from_under_others() {
        let main = Window::new("main");
        let mut under = vec![main.clone()];
        main.close();
        assert!(close_pages(&mut Window::new("2"), &mut under));
    }

    /// A page 400 x 800 of which a keyboard leaves the upper half, with
    /// `field` focused.
    fn with_keyboard(content: &dyn Widget, field: &dyn Widget) -> (Window, Place) {
        let text = Text::from_bytes(include_bytes!("../../tests/fonts/DejaVuSans.ttf").to_vec()).unwrap();
        let window = Window::new("test");
        window.add(content);
        let area = Rect::new(Point::ZERO, Size::new(400.0, 800.0));
        let free = Rect::new(Point::ZERO, Size::new(400.0, 400.0));
        lay_out(&text, &window, Place { page: area, free: area, ..Place::default() });
        field.focus();
        let place = lay_out_showing_field(&text, &window, area, free);
        (window, place)
    }

    #[test]
    fn a_page_that_fits_shrinks_for_the_keyboard() {
        let (page, field) = (Stack::vertical(), TextBox::new());
        let rest = ScrollView::new(&Stack::vertical());
        page.add(&field);
        page.add(&rest);
        let (_, place) = with_keyboard(&page, &field);
        assert!(!place.ignores_keyboard);
        assert!(rest.rect().y + rest.rect().h <= 400.0, "{:?}", rest.rect());
    }

    #[test]
    fn a_page_that_does_not_fit_moves_up() {
        let page = Stack::vertical().spacing(0.0);
        let (above, field) = (Stack::vertical().height(Sizing::Fixed(600.0)), TextBox::new());
        page.add(&above);
        page.add(&field);
        let (_, place) = with_keyboard(&page, &field);
        assert!(place.ignores_keyboard && place.pan > 0.0);
        let r = field.rect();
        assert!(r.y >= 0.0 && r.y + r.h + FIELD_MARGIN <= 400.5, "{r:?}");
        // Already above the keyboard: stays where it is.
        let page = Stack::vertical().spacing(0.0);
        let (field, below) = (TextBox::new(), Stack::vertical().height(Sizing::Fixed(600.0)));
        page.add(&field);
        page.add(&below);
        let (_, place) = with_keyboard(&page, &field);
        assert_eq!(place.pan, 0.0);
    }

    #[test]
    fn a_scrolled_page_scrolls_to_the_field() {
        let list = Stack::vertical();
        let fields: Vec<TextBox> = (0..30).map(|_| TextBox::new()).collect();
        fields.iter().for_each(|f| list.add(f));
        let view = ScrollView::new(&list);
        let (_, place) = with_keyboard(&view, &fields[15]);
        assert!(!place.ignores_keyboard, "scrolling was enough");
        let r = fields[15].rect();
        assert!(r.y >= 0.0 && r.y + r.h <= 400.5, "{r:?}");
        assert!(view.offset().y > 0.0);
    }

    #[test]
    fn insets_shrink_the_content() {
        let insets = Insets { left: 0.0, top: 100.0, right: 20.0, bottom: 50.0, keyboard: 0.0 };
        let area = insets.inside(Rect::new(Point::ZERO, Size::new(400.0, 800.0)), 2.0);
        assert_eq!((area.x, area.y, area.w, area.h), (0.0, 50.0, 390.0, 725.0));
        // More covered than there is: empty, not negative.
        let area = insets.inside(Rect::new(Point::ZERO, Size::new(5.0, 5.0)), 1.0);
        assert_eq!((area.w, area.h), (0.0, 0.0));
    }
}
