//! The general demo (demos/general) on simulated devices:
//!
//! ```sh
//! cargo run -p limitless-device-preview --example demo
//! cargo run -p limitless-device-preview --example demo -- "iPhone 16"
//! cargo run -p limitless-device-preview --example demo -- pixel-9,ipad-mini,laptop
//! cargo run -p limitless-device-preview --example demo -- all
//! ```

use limitless_device_preview::{Device, Preview};

// Its `main` and the offscreen GPU audit are not used here.
#[allow(dead_code)]
#[path = "../../../demos/general/main.rs"]
mod general;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut preview = Preview::new(|| general::main_window(None));
    if let Some(names) = std::env::args().nth(1) {
        preview = preview.devices(Device::find_all(&names)?);
    }
    preview.run(&[])
}
