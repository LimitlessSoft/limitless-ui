use limitless_ui::prelude::*;

/// A button that adds more buttons.
pub fn third_window() -> Window {
    let window = Window::new("Third window").size(300.0, 400.0);
    let list = Stack::vertical().spacing(8.0).padding(24.0);

    let add = Button::new("Add button");
    add.on_click(|button| {
        let list = button.parent();
        let n = list.count();
        list.add(&Button::new(format!("Button {n}")));
    });

    list.add(&add);
    window.add(&list);
    window
}
