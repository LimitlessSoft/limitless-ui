mod empty_window;
mod main_window;
mod panel_window;
mod second_window;
mod third_window;

use limitless_ui::prelude::*;

use main_window::main_window;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    run(main_window())
}
