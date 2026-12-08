use std::sync::atomic::{AtomicU32, Ordering};

use limitless_ui::prelude::*;

use crate::empty_window::empty_window;
use crate::panel_window::panel_window;
use crate::second_window::second_window;
use crate::third_window::third_window;

pub fn main_window() -> Window {
    let window = Window::new("limitless-ui").size(400.0, 300.0);
    let buttons = Stack::vertical().spacing(8.0).padding(24.0);

    let open_empty = Button::new("Open empty window");
    open_empty.on_click(open_empty_clicked);

    let open_second = Button::new("Open second window");
    open_second.on_click(open_second_clicked);

    let open_third = Button::new("Open third window");
    open_third.on_click(open_third_clicked);

    let open_panel = Button::new("Open panel window");
    open_panel.on_click(open_panel_clicked);

    buttons.add(&open_empty);
    buttons.add(&open_second);
    buttons.add(&open_third);
    buttons.add(&open_panel);
    window.add(&buttons);
    window
}

fn open_empty_clicked(_button: &Button) {
    show(empty_window());
}

/// How many second windows have been opened, for numbering them.
static SECOND_WINDOWS_OPENED: AtomicU32 = AtomicU32::new(0);

fn open_second_clicked(_button: &Button) {
    let number = SECOND_WINDOWS_OPENED.fetch_add(1, Ordering::Relaxed) + 1;
    show(second_window(number));
}

fn open_third_clicked(_button: &Button) {
    show(third_window());
}

fn open_panel_clicked(_button: &Button) {
    show(panel_window());
}
