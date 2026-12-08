use limitless_ui::prelude::*;

pub fn second_window(number: u32) -> Window {
    let window = Window::new(format!("Second window #{number}")).size(300.0, 150.0);
    let content = Stack::vertical().spacing(8.0).padding(24.0);

    let close = Button::new("Close");
    close.on_click(|button| button.window().close());

    content.add(&Label::new(format!("I'm second window #{number}")));
    content.add(&close);
    window.add(&content);
    window
}
