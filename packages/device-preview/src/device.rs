//! The devices to choose from. Sizes are logical pixels with the device
//! upright, from the makers' specifications; what the system covers is
//! approximate, as it differs between system versions.

/// What a device is, which decides what is drawn around the app and how the
/// pointer acts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Android,
    Ios,
    /// A computer screen: used with a mouse, and nothing covers the app.
    Desktop,
}

/// What is in the middle of a screen's top edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Camera {
    None,
    Hole,
    Island,
}

/// A device an app can be shown on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Device {
    pub name: &'static str,
    pub kind: Kind,
    /// Logical pixels, upright.
    pub width: f32,
    pub height: f32,
    /// How much the status bar covers of the top edge.
    pub top: f32,
    /// How much the navigation bar covers of the bottom edge.
    pub bottom: f32,
    pub camera: Camera,
    /// The radius of the screen's corners.
    pub corners: f32,
}

const fn device(
    name: &'static str,
    kind: Kind,
    size: (f32, f32),
    bars: (f32, f32),
    camera: Camera,
    corners: f32,
) -> Device {
    Device { name, kind, width: size.0, height: size.1, top: bars.0, bottom: bars.1, camera, corners }
}

/// Every device, with the title of the group it starts.
const LIST: &[(Option<&str>, Device)] = &[
    (Some("Phones"), device("Pixel 9", Kind::Android, (411.0, 923.0), (48.0, 24.0), Camera::Hole, 30.0)),
    (None, device("Pixel 9 Pro XL", Kind::Android, (448.0, 997.0), (48.0, 24.0), Camera::Hole, 30.0)),
    (None, device("Galaxy S24", Kind::Android, (360.0, 780.0), (32.0, 24.0), Camera::Hole, 28.0)),
    (None, device("Galaxy S24 Ultra", Kind::Android, (384.0, 832.0), (32.0, 24.0), Camera::Hole, 6.0)),
    (None, device("Small Android phone", Kind::Android, (360.0, 640.0), (24.0, 48.0), Camera::None, 0.0)),
    (None, device("iPhone 16", Kind::Ios, (393.0, 852.0), (59.0, 34.0), Camera::Island, 33.0)),
    (None, device("iPhone 16 Pro Max", Kind::Ios, (440.0, 956.0), (62.0, 34.0), Camera::Island, 33.0)),
    (None, device("iPhone SE", Kind::Ios, (375.0, 667.0), (20.0, 0.0), Camera::None, 0.0)),
    (
        Some("Foldables"),
        device("Pixel 9 Pro Fold, open", Kind::Android, (852.0, 883.0), (36.0, 24.0), Camera::None, 24.0),
    ),
    (None, device("Galaxy Z Fold6, closed", Kind::Android, (369.0, 905.0), (32.0, 24.0), Camera::Hole, 14.0)),
    (Some("Tablets"), device("Android tablet", Kind::Android, (800.0, 1280.0), (24.0, 24.0), Camera::None, 14.0)),
    (None, device("iPad mini", Kind::Ios, (744.0, 1133.0), (24.0, 20.0), Camera::None, 14.0)),
    (None, device("iPad Pro 13", Kind::Ios, (1032.0, 1376.0), (24.0, 20.0), Camera::None, 14.0)),
    (Some("Computers"), device("Laptop", Kind::Desktop, (1366.0, 768.0), (0.0, 0.0), Camera::None, 0.0)),
    (None, device("Full HD screen", Kind::Desktop, (1920.0, 1080.0), (0.0, 0.0), Camera::None, 0.0)),
];

/// The smallest and largest side of a device.
pub const SIDES: (f32, f32) = (200.0, 4000.0);

impl Device {
    pub fn all() -> impl Iterator<Item = Device> {
        LIST.iter().map(|(_, device)| *device)
    }

    /// The groups `all` is in: the index of each one's first device, and
    /// its title.
    pub(crate) fn groups() -> impl Iterator<Item = (usize, &'static str)> {
        LIST.iter().enumerate().filter_map(|(i, (group, _))| group.map(|g| (i, g)))
    }

    /// A phone or tablet of any size, upright or not.
    pub fn custom(width: f32, height: f32) -> Device {
        let side = |v: f32| v.clamp(SIDES.0, SIDES.1);
        device("Custom", Kind::Android, (side(width), side(height)), (24.0, 24.0), Camera::None, 14.0)
    }

    /// The device called `name`, or a custom one from a size such as
    /// `600x900`. Case, spaces and dashes don't matter, and the start of a
    /// name is enough: `pixel-9`.
    pub fn find(name: &str) -> Result<Device, String> {
        let plain = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
        let wanted = plain(name);
        let size =
            name.split_once(['x', 'X']).and_then(|(w, h)| Some((w.trim().parse().ok()?, h.trim().parse().ok()?)));
        if let Some((w, h)) = size.filter(|(w, h): &(f32, f32)| w.is_finite() && h.is_finite()) {
            return Ok(Device::custom(w, h));
        }
        let exact = Device::all().find(|d| plain(d.name) == wanted);
        let starts = || Device::all().find(|d| !wanted.is_empty() && plain(d.name).starts_with(&wanted));
        exact.or_else(starts).ok_or_else(|| {
            let names: Vec<&str> = Device::all().map(|d| d.name).collect();
            format!("no device called \"{name}\". Give a size such as 600x900, or one of: {}", names.join("; "))
        })
    }

    /// The devices called `names`, as for `find`, with commas between them;
    /// or `all` of them.
    pub fn find_all(names: &str) -> Result<Vec<Device>, String> {
        if names.trim().eq_ignore_ascii_case("all") {
            return Ok(Device::all().collect());
        }
        // Some names have a comma themselves.
        if let Ok(device) = Device::find(names) {
            return Ok(vec![device]);
        }
        names.split(',').filter(|name| !name.trim().is_empty()).map(Device::find).collect()
    }

    /// The index of the first device of the group it is in, unless custom.
    pub(crate) fn group(&self) -> Option<usize> {
        let index = Device::all().position(|d| d == *self)?;
        Device::groups().map(|(first, _)| first).filter(|first| *first <= index).last()
    }

    pub(crate) fn is_touch(&self) -> bool {
        self.kind != Kind::Desktop
    }

    /// The frame around the screen.
    pub(crate) fn bezel(&self) -> f32 {
        if self.is_touch() {
            14.0
        } else {
            2.0
        }
    }

    /// The screen's size, turned on its side or not.
    pub(crate) fn size(&self, turned: bool) -> (f32, f32) {
        if turned {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        }
    }

    /// What the system covers: left, top, right and bottom.
    pub(crate) fn bars(&self, turned: bool) -> (f32, f32, f32, f32) {
        if !turned || self.camera == Camera::None {
            return (0.0, self.top, 0.0, self.bottom);
        }
        match self.kind {
            // Keeps both sides clear of the island, and has no status bar.
            Kind::Ios => (self.top, 0.0, self.top, 21.0),
            _ => (self.top, 24.0, 0.0, self.bottom),
        }
    }

    /// The height of the on-screen keyboard, with the navigation bar.
    pub(crate) fn keyboard(&self, turned: bool) -> f32 {
        (self.size(turned).1 * 0.37).clamp(200.0, 340.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_devices_by_name_and_size() {
        let name = |s| Device::find(s).unwrap().name;
        assert_eq!(name("Pixel 9"), "Pixel 9");
        assert_eq!(name("pixel-9"), "Pixel 9", "the exact one, not the first that starts so");
        assert_eq!(name("pixel-9-pro"), "Pixel 9 Pro XL");
        assert_eq!(name("IPHONE16"), "iPhone 16");
        let custom = Device::find("600x900").unwrap();
        assert_eq!((custom.name, custom.width, custom.height), ("Custom", 600.0, 900.0));
        assert_eq!(Device::find("1x99999").unwrap().size(false), SIDES);
        for bad in ["", "nokia", "x", "NaNx5"] {
            assert!(Device::find(bad).unwrap_err().contains("iPhone SE"), "{bad}");
        }
    }

    #[test]
    fn finds_several() {
        let names = |s| Device::find_all(s).map(|all| all.iter().map(|d| d.name).collect::<Vec<_>>());
        assert_eq!(names("pixel-9, ipad-mini,600x900").unwrap(), ["Pixel 9", "iPad mini", "Custom"]);
        assert_eq!(names("Galaxy Z Fold6, closed").unwrap(), ["Galaxy Z Fold6, closed"]);
        assert_eq!(names("all").unwrap().len(), Device::all().count());
        assert!(names("pixel-9,nokia").unwrap_err().contains("\"nokia\""));
    }

    #[test]
    fn turning_swaps_the_sides_and_moves_the_cutout() {
        let phone = Device::find("iphone 16").unwrap();
        assert_eq!(phone.size(true), (852.0, 393.0));
        assert_eq!(phone.bars(true), (59.0, 0.0, 59.0, 21.0));
        assert!(Device::all().all(|d| d.keyboard(true) < d.size(true).1));
    }
}
