//! The general demo (demos/general) on a simulated device:
//!
//! ```sh
//! cargo run -p limitless-device-preview --example demo
//! cargo run -p limitless-device-preview --example demo -- "iPhone 16"
//! ```

use limitless_device_preview::{Device, Preview};

// Its `main` and the offscreen GPU audit are not used here.
#[allow(dead_code)]
#[path = "../../../demos/general/main.rs"]
mod general;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut preview = Preview::new(general::main_window(None));
    if let Some(name) = std::env::args().nth(1) {
        preview = preview.device(Device::find(&name)?);
    }
    preview.run(&[])
}
