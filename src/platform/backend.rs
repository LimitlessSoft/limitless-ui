//! Which renderer draws the windows.

use std::cell::{Cell, RefCell};
use std::fmt;

/// A way to draw windows. Pass one or more to `run`, most wanted first:
/// the first that works on this machine is used for every window.
///
/// ```ignore
/// run(window, &[Backend::Vulkan, Backend::Gl, Backend::Cpu])
/// ```
///
/// The GPU backends need the `gpu` cargo feature (on by default) and a
/// real GPU: software GPU drivers are skipped, since `Cpu` beats them.
/// `LIMITLESS_UI_BACKEND=gl,cpu` (comma separated) overrides the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Backend {
    /// Vulkan (Linux, Windows, Android).
    Vulkan,
    /// Metal (macOS, iOS).
    Metal,
    /// Direct3D 12 (Windows).
    Dx12,
    /// OpenGL / OpenGL ES: older GPUs and drivers.
    Gl,
    /// Our own CPU rasterizer. Works everywhere.
    Cpu,
}

impl Backend {
    /// Every backend, in the order used when `run` gets an empty list:
    /// the native GPU APIs first, then OpenGL, then the CPU.
    pub const ALL: [Backend; 5] = [Backend::Vulkan, Backend::Metal, Backend::Dx12, Backend::Gl, Backend::Cpu];

    pub fn is_gpu(self) -> bool {
        self != Backend::Cpu
    }

    /// Parse a name as in `LIMITLESS_UI_BACKEND` (any case): `vulkan`,
    /// `metal`, `dx12`, `gl`, `cpu`.
    pub fn from_name(name: &str) -> Option<Backend> {
        match name.trim().to_ascii_lowercase().as_str() {
            "vulkan" | "vk" => Some(Backend::Vulkan),
            "metal" => Some(Backend::Metal),
            "dx12" | "d3d12" => Some(Backend::Dx12),
            "gl" | "opengl" | "gles" => Some(Backend::Gl),
            "cpu" | "software" => Some(Backend::Cpu),
            _ => None,
        }
    }
}

impl fmt::Display for Backend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Backend::Vulkan => "Vulkan",
            Backend::Metal => "Metal",
            Backend::Dx12 => "DX12",
            Backend::Gl => "OpenGL",
            Backend::Cpu => "CPU",
        })
    }
}

/// The order to try: `LIMITLESS_UI_BACKEND` if set and valid, else
/// `wanted`, else `Backend::ALL`. Ends with `Cpu` only if listed.
pub(crate) fn order(wanted: &[Backend]) -> Vec<Backend> {
    if let Ok(env) = std::env::var("LIMITLESS_UI_BACKEND") {
        let parsed: Vec<Backend> = env.split(',').filter_map(Backend::from_name).collect();
        if !parsed.is_empty() {
            return parsed;
        }
        eprintln!("limitless-ui: ignoring LIMITLESS_UI_BACKEND={env:?} (use vulkan, metal, dx12, gl, cpu)");
    }
    if wanted.is_empty() {
        Backend::ALL.to_vec()
    } else {
        wanted.to_vec()
    }
}

thread_local! {
    static ACTIVE: Cell<Option<Backend>> = const { Cell::new(None) };
    static PENDING: RefCell<Option<Vec<Backend>>> = const { RefCell::new(None) };
    /// `None` until first asked: then read from `LIMITLESS_UI_VSYNC`.
    static VSYNC: Cell<Option<bool>> = const { Cell::new(None) };
    static VSYNC_CHANGED: Cell<bool> = const { Cell::new(false) };
}

/// Wait for the screen's refresh before showing each frame (on by default;
/// `LIMITLESS_UI_VSYNC=0` starts with it off). Off draws as fast as it can,
/// which may tear and uses more power; useful for measuring. On the CPU,
/// vsync caps redraws at the monitor's refresh rate.
pub fn set_vsync(on: bool) {
    if vsync() != on {
        VSYNC.with(|v| v.set(Some(on)));
        VSYNC_CHANGED.with(|c| c.set(true));
    }
}

/// Whether frames wait for the screen's refresh; see `set_vsync`.
pub fn vsync() -> bool {
    VSYNC.with(|v| {
        *v.get().get_or_insert_with(|| {
            let on = std::env::var("LIMITLESS_UI_VSYNC").map_or(true, |s| !matches!(s.trim(), "0" | "off" | "false" | "no"));
            v.set(Some(on));
            on
        })
    })
}

/// Whether `set_vsync` changed it since the last call.
pub(crate) fn take_vsync_change() -> bool {
    VSYNC_CHANGED.with(|c| c.replace(false))
}

/// Switch every open window to the first of `backends` that works, most
/// wanted first, as `run` does at startup (an empty list means
/// `Backend::ALL`). Takes effect right after the current event, e.g. a
/// click handler, returns; `active_backend()` then tells which one won.
pub fn set_backends(backends: &[Backend]) {
    let list = if backends.is_empty() { Backend::ALL.to_vec() } else { backends.to_vec() };
    PENDING.with(|p| *p.borrow_mut() = Some(list));
}

/// A switch asked for with `set_backends`, if any.
pub(crate) fn take_pending() -> Option<Vec<Backend>> {
    PENDING.with(|p| p.borrow_mut().take())
}

/// The backend drawing the windows, once the first window is open.
pub fn active_backend() -> Option<Backend> {
    ACTIVE.with(|a| a.get())
}

pub(crate) fn set_active(b: Backend) {
    ACTIVE.with(|a| a.set(Some(b)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_parse() {
        assert_eq!(Backend::from_name(" Vulkan "), Some(Backend::Vulkan));
        assert_eq!(Backend::from_name("opengl"), Some(Backend::Gl));
        assert_eq!(Backend::from_name("nope"), None);
    }

    #[test]
    fn empty_list_means_all() {
        if std::env::var_os("LIMITLESS_UI_BACKEND").is_none() {
            assert_eq!(order(&[]), Backend::ALL.to_vec());
            assert_eq!(order(&[Backend::Gl, Backend::Cpu]), vec![Backend::Gl, Backend::Cpu]);
        }
    }
}
