//! A sign-in form whose looks are in `login.lui`. Change that file while this
//! runs: `cargo run -p limitless-dsl --example login`.

use limitless_dsl::Ui;
use limitless_ui::prelude::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let ui = Ui::load(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/login.lui"))?;

    ui.on("sign_in", |ui| {
        let mail = ui.get::<TextBox>("mail.box")?;
        let password = ui.get::<TextBox>("password.box")?;
        let complete = !mail.text().is_empty() && !password.text().is_empty();
        ui.get::<Alert>("problem")?.set_visible(!complete);
        if complete {
            ui.get::<Toast>("welcome")?.show(&mail.window());
        }
        Ok(())
    });
    ui.on_event("forgot", |ui, event| {
        if let Some(link) = event.widget::<Label>() {
            ui.get::<Dialog>("reset")?.show(&link.window());
        }
        Ok(())
    });
    ui.on_event("reset", |ui, event| {
        // The buttons are "Cancel" and "OK".
        if event.index(0) == Some(1) {
            println!("a link goes to {}", ui.get::<TextBox>("mail.box")?.text());
        }
        Ok(())
    });
    ui.watch();

    let window = Window::new("Sign in").size(520.0, 520.0);
    window.add(&ui.root());
    run(window, &[])
}
