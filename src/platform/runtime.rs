//! Platform glue: winit gives us windows and input, softbuffer gives us
//! raw pixel buffers. Nothing here draws; that is `Canvas`'s job.

use std::collections::HashMap;
use std::error::Error;
use std::num::NonZeroU32;
use std::rc::Rc;

use softbuffer::{Context, Surface};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window as OsWindow, WindowId};

use crate::base::geometry::{Point, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::theme;
use crate::ui::widget::{Action, Input, Widget};
use crate::ui::window::{take_queued, Window};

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
    surface: Surface<Rc<OsWindow>, Rc<OsWindow>>,
    input: Input,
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
        let attrs = OsWindow::default_attributes()
            .with_title(window.title())
            .with_inner_size(LogicalSize::new(size.w as f64, size.h as f64));
        let os = Rc::new(el.create_window(attrs).expect("failed to create window"));
        let context = Context::new(os.clone()).expect("failed to create softbuffer context");
        let surface = Surface::new(&context, os.clone()).expect("failed to create surface");
        let id = os.id();
        self.windows.insert(
            id,
            WinState {
                window,
                os,
                surface,
                input: Input::default(),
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
        win.surface.resize(w, h).expect("failed to resize surface");

        let scale = win.os.scale_factor() as f32;
        let logical = Size::new(size.width as f32 / scale, size.height as f32 / scale);

        let root = win.window.content();
        root.layout(&self.text, Point::ZERO, logical);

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
            canvas.clear(theme::BACKGROUND);
            root.paint(&mut canvas, &win.input);
        }
        buffer.present().expect("failed to present");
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
                let s = win.os.scale_factor() as f32;
                win.input.mouse = Some(Point::new(position.x as f32 / s, position.y as f32 / s));
                win.os.request_redraw();
            }
            WindowEvent::CursorLeft { .. } => {
                win.input.mouse = None;
                win.os.request_redraw();
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                win.input.pressed_at = win.input.mouse;
                win.os.request_redraw();
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                let mut actions: Vec<Action> = Vec::new();
                if let (Some(press), Some(release)) = (win.input.pressed_at.take(), win.input.mouse) {
                    win.window.content().click(press, release, &mut actions);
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
            WindowEvent::RedrawRequested => self.redraw(id),
            _ => {}
        }
    }
}
