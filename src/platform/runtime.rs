//! Platform glue: winit gives us windows and input, softbuffer gives us
//! raw pixel buffers. Nothing here draws; that is `Canvas`'s job.

use std::collections::HashMap;
use std::error::Error;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::{Duration, Instant};

use softbuffer::{Context, Surface};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key as OsKey, ModifiersState, NamedKey};
use winit::window::{CursorIcon, ResizeDirection, Window as OsWindow, WindowId};

use crate::base::geometry::{Point, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::chrome::{ChromeButton, Edge, Hit};
use crate::ui::{scale, theme};
use crate::ui::widget::{Action, Constraints, Cursor, DragFn, Input, Key, Widget};
use crate::ui::window::{take_queued, Window, WindowIcon};

pub(crate) fn run(main: Window) -> Result<(), Box<dyn Error>> {
    let text = Text::load_default()?;
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut rt = Runtime {
        text,
        main: Some(main),
        main_id: None,
        windows: HashMap::new(),
    };
    event_loop.run_app(&mut rt)?;
    Ok(())
}

/// Everything one OS window needs.
struct WinState {
    window: Window,
    os: Rc<OsWindow>,
    context: Context<Rc<OsWindow>>,
    surface: Surface<Rc<OsWindow>, Rc<OsWindow>>,
    /// Largest pixel count `surface` has been sized for. Its buffers never
    /// shrink, so it is replaced when the window gets much smaller.
    surface_peak: u64,
    input: Input,
    /// Shift/Ctrl/Alt/Super currently held.
    modifiers: ModifiersState,
    /// A drag in progress (from mouse down until release).
    drag: Option<DragFn>,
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
        self.window.decorations_ref().hit(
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
}

impl Runtime {
    fn create_window(&mut self, el: &ActiveEventLoop, window: Window) -> WindowId {
        let size = window.initial_size();
        let ui_scale = scale::scale();
        let attrs = OsWindow::default_attributes()
            .with_title(window.title())
            .with_decorations(window.decorations_ref().is_system())
            .with_resizable(window.is_resizable())
            .with_window_icon(window.icon_ref().as_ref().and_then(to_os_icon))
            .with_inner_size(LogicalSize::new(
                (size.w * ui_scale) as f64,
                (size.h * ui_scale) as f64,
            ));
        let os = Rc::new(el.create_window(attrs).expect("failed to create window"));
        let context = Context::new(os.clone()).expect("failed to create softbuffer context");
        let surface = Surface::new(&context, os.clone()).expect("failed to create surface");
        let id = os.id();
        self.windows.insert(
            id,
            WinState {
                window,
                os,
                context,
                surface,
                surface_peak: 0,
                input: Input::default(),
                modifiers: ModifiersState::empty(),
                drag: None,
                cursor: CursorIcon::Default,
                chrome_pressed: None,
                last_caption_click: None,
                cursor_px: None,
            },
        );
        id
    }

    fn open_queued(&mut self, el: &ActiveEventLoop) {
        for w in take_queued() {
            self.create_window(el, w);
        }
    }

    fn close(&mut self, el: &ActiveEventLoop, id: WindowId) {
        // Dropping the WinState drops the last Rc<OsWindow>, closing it.
        self.windows.remove(&id);
        if Some(id) == self.main_id || self.windows.is_empty() {
            el.exit();
        }
    }

    /// After click handlers ran: open windows they `show`ed, close windows
    /// they `close`d, and repaint everything (a handler may change any window).
    fn after_handlers(&mut self, el: &ActiveEventLoop) {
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
        // softbuffer keeps its pixel buffers at the largest size ever
        // requested (two of them, ~8 MiB each at 1080p). Once the window is
        // under half that size, start over with buffers that fit.
        let pixels = u64::from(w.get()) * u64::from(h.get());
        if pixels * 2 < win.surface_peak {
            win.surface = Surface::new(&win.context, win.os.clone()).expect("failed to create surface");
            win.surface_peak = 0;
        }
        win.surface_peak = win.surface_peak.max(pixels);
        win.surface.resize(w, h).expect("failed to resize surface");

        if win.window.take_icon_changed() {
            win.os
                .set_window_icon(win.window.icon_ref().as_ref().and_then(to_os_icon));
        }

        // Apply `set_decorations` / `set_resizable` calls to the OS window.
        if win.window.take_chrome_changed() {
            win.os
                .set_decorations(win.window.decorations_ref().is_system());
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

        let scale = win.scale();
        let logical = win.logical_size();
        let maximized = win.os.is_maximized();
        let decorations = win.window.decorations_ref();
        let area = decorations.content_rect(logical, maximized);

        let root = win.window.content();
        root.layout(
            &self.text,
            area.origin(),
            Constraints::tight(Size::new(area.w, area.h)),
        );
        let popup = win.window.popup();
        if let Some(popup) = &popup {
            popup.layout(&self.text, area.origin(), Constraints::loose(Size::new(area.w, area.h)));
        }
        // Widgets under the popup should not look hovered.
        let mut below = win.input;
        if popup.as_ref().is_some_and(|p| below.mouse.is_some_and(|m| p.rect().contains(m))) {
            below.mouse = None;
        }

        let mut buffer = win
            .surface
            .buffer_mut()
            .expect("failed to get pixel buffer");
        {
            let mut canvas = Canvas::new(
                &mut buffer,
                size.width as usize,
                size.height as usize,
                scale,
                &self.text,
            );
            canvas.clear(theme::current().background);
            canvas.with_clip(area, |c| {
                root.paint(c, &below);
                if let Some(popup) = &popup {
                    popup.paint(c, &win.input);
                }
            });
            decorations.paint(
                &mut canvas,
                win.window.title(),
                logical,
                maximized,
                win.window.is_resizable(),
                win.input.mouse,
                win.chrome_pressed,
            );
        }
        drop(decorations);
        buffer.present().expect("failed to present");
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
                } else if win.chrome_pressed.is_none() {
                    let cursor = match win.hit(at) {
                        Hit::Resize(edge) => resize_icon(edge),
                        Hit::Content => match win.window.popup() {
                            Some(p) if p.rect().contains(at) => {
                                icon(p.cursor_at(at).unwrap_or_default())
                            }
                            _ => icon(win.window.content().cursor_at(at).unwrap_or_default()),
                        },
                        Hit::Caption | Hit::Button(_) => CursorIcon::Default,
                    };
                    win.set_cursor(cursor);
                }
                win.os.request_redraw();
            }
            WindowEvent::CursorLeft { .. } => {
                win.cursor_px = None;
                win.input.mouse = None;
                win.os.request_redraw();
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                // Presses on our own title bar, buttons and edges.
                let hit = win.input.mouse.map_or(Hit::Content, |at| win.hit(at));
                // An open popup takes presses inside it; a press anywhere
                // else just closes it.
                if let Some(popup) = win.window.popup() {
                    let inside = hit == Hit::Content
                        && win.input.mouse.is_some_and(|at| popup.rect().contains(at));
                    if inside {
                        win.input.pressed_at = win.input.mouse;
                        win.drag = win.input.mouse.and_then(|at| popup.drag_start(at));
                    } else {
                        win.window.close_popup();
                    }
                    win.os.request_redraw();
                    return;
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
                win.window.clear_focus();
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
                // A finished drag is not also a click.
                if win.drag.take().is_some() {
                    win.input.pressed_at = None;
                    win.os.request_redraw();
                    return;
                }
                let mut actions: Vec<Action> = Vec::new();
                if let (Some(press), Some(release)) = (win.input.pressed_at.take(), win.input.mouse)
                {
                    match win.window.popup() {
                        Some(popup) => popup.click(press, release, &mut actions),
                        None => win.window.content().click(press, release, &mut actions),
                    }
                }
                if actions.is_empty() {
                    win.os.request_redraw();
                    return;
                }
                // The tree is no longer borrowed, so handlers may change it.
                for action in actions {
                    action();
                }
                self.after_handlers(el);
            }
            WindowEvent::ModifiersChanged(modifiers) => win.modifiers = modifiers.state(),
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
                if key == Key::Escape && win.window.popup().is_some() {
                    win.window.close_popup();
                } else if key == Key::Escape {
                    win.window.clear_focus();
                } else if let Some(focused) = win.window.focused() {
                    focused.key(&key);
                }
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
                let scrolled = match win.window.popup() {
                    Some(popup) if popup.rect().contains(at) => popup.scroll(at, dy),
                    _ => win.window.content().scroll(at, dy),
                };
                if scrolled {
                    win.os.request_redraw();
                }
            }
            WindowEvent::Focused(false) => {
                if win.window.popup().is_some() {
                    win.window.close_popup();
                    win.os.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => self.redraw(id),
            _ => {}
        }
    }
}

/// Turn a winit key press into our `Key`. `None` for keys we ignore,
/// including shortcuts (Ctrl/Alt/Super held).
fn to_os_icon(icon: &WindowIcon) -> Option<winit::window::Icon> {
    // `WindowIcon` already checked the size, so this should not fail.
    winit::window::Icon::from_rgba(icon.rgba().to_vec(), icon.width(), icon.height()).ok()
}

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
            _ => None, // e.g. Space: falls through to `text` below
        };
        if key.is_some() {
            return key;
        }
    }
    if modifiers.control_key() || modifiers.alt_key() || modifiers.super_key() {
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
