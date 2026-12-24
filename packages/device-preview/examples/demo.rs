//! The general demo (demos/general) on simulated devices:
//!
//! ```sh
//! cargo run -p limitless-device-preview --example demo
//! cargo run -p limitless-device-preview --example demo -- "iPhone 16"
//! cargo run -p limitless-device-preview --example demo -- pixel-9,ipad-mini,laptop
//! cargo run -p limitless-device-preview --example demo -- all
//! ```
//!
//! Or save pictures of it on them (all, if none are named) in a folder:
//!
//! ```sh
//! cargo run -p limitless-device-preview --example demo -- --screenshots shots [devices]
//! ```

use limitless_device_preview::{Device, Preview};

// Its `main` and the offscreen GPU audit are not used here.
#[allow(dead_code)]
#[path = "../../../demos/general/main.rs"]
mod general;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut preview = Preview::new(|| general::main_window(None));
    let mut args = std::env::args().skip(1).peekable();
    let folder = match args.next_if(|arg| arg == "--screenshots") {
        Some(_) => Some(args.next().ok_or("--screenshots needs a folder")?),
        None => None,
    };
    if let Some(names) = args.next() {
        preview = preview.devices(Device::find_all(&names)?);
    }
    let Some(folder) = folder else { return preview.run(&[]) };
    for file in preview.screenshots(folder)? {
        println!("{}", file.display());
    }
    Ok(())
}
