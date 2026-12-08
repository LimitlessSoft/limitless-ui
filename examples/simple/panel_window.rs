use limitless_ui::prelude::*;

/// Buttons placed straight in the window at fixed x/y, no `Stack`.
pub fn panel_window() -> Window {
    let window = Window::new("Panel window").size(300.0, 200.0);

    window.add_at(&Button::new("Top left"), 10.0, 10.0);
    window.add_at(&Button::new("Middle"), 100.0, 80.0);

    let jumper = Button::new("Click to move me");
    jumper.on_click(|button| {
        let window = button.window();
        window.move_to(button, 20.0, 140.0);
    });
    window.add_at(&jumper, 120.0, 20.0);

    window
}
