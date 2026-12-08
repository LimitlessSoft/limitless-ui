//! Which renderer draws the windows.

use std::cell::Cell;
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
