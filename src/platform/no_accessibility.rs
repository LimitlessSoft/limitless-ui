//! Stands in for `accessibility.rs` without the `accessibility` feature,
//! and on Android, whose adapter needs an activity we don't use. Nothing
//! here does anything.

use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::window::Window as OsWindow;

use crate::base::geometry::Rect;
use crate::ui::access::TitleButton;
use crate::ui::window::Window;

pub(crate) struct Access;

pub(crate) const HIDDEN_FIRST: bool = false;

#[allow(dead_code)] // never made here
pub(crate) enum Request {
    TitleButton(usize),
    Do,
}

impl Request {
    pub(crate) fn perform(self) {}
}

impl Access {
    pub(crate) fn new(_: &ActiveEventLoop, _: &OsWindow, _: &EventLoopProxy<()>) -> Self {
        Access
    }

    pub(crate) fn process_event(&mut self, _: &OsWindow, _: &WindowEvent) {}

    pub(crate) fn mark_stale(&mut self) {}

    pub(crate) fn wants_frame(&mut self) -> bool {
        false
    }

    pub(crate) fn update(&mut self, _: &Window, _: Rect, _: f32, _: bool, _: impl FnOnce() -> Vec<TitleButton>) {}

    pub(crate) fn take_requests(&mut self) -> Vec<Request> {
        Vec::new()
    }
}
