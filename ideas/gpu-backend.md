# GPU rendering backend

How the whole app picks, at startup, between the CPU rasterizer and a GPU renderer.

**Status: built** (branch `gpu-backend`). What differs from the design below:
- The switch is in `run(window, &[Backend::Vulkan, .., Backend::Cpu])`: an ordered list, first that works wins,
  not a `Window::backend(..)` option. `LIMITLESS_UI_BACKEND=gl,cpu` overrides it; `set_backends(..)` switches
  every window while running.
- Backends are named one by one (`Vulkan`, `Metal`, `Dx12`, `Gl`, `Cpu`) instead of `Gpu`/`Auto`.
- `Canvas` has a display-list mode (`render/list.rs`) next to its pixel and record modes, instead of a separate CPU
  executor; widgets did not change.
- Gradients, checker/stripes, polygons, chart areas and closure drawing (icons via `keyed`) are rasterized once on the
  CPU into small textures, cached by the same key the partial redraws use. Everything else is drawn by `gpu/shader.wgsl`
  with the CPU's coverage math, so both match within 1-2 color levels (test in `gpu/mod.rs`).
- Images are sampled in the shader like the CPU does (bilinear plus averaging when shrinking); no mipmaps.
- Not done yet: switching a window to the CPU when the GPU device is lost at runtime; a GPU job in CI.
- OpenGL on NVIDIA's driver (Wayland or X11): wgpu can't present to a window with it (it wants an EGL config that is
  `EGL_NATIVE_RENDERABLE`, which that driver doesn't offer), so the next backend is used. Offscreen it works and
  matches the CPU, after two workarounds in `gpu/mod.rs` for its GL 3.3 context: indirect-draw checks are off, and the
  shader uses one texture per draw (wgpu binds every texture, and every uniform buffer, to slot 0 there).
- `cargo run --release --example general -- --gpu-audit` draws every demo page (both themes, scales 1 and 1.5, some
  open overlays) with the CPU and each GPU backend offscreen and reports the pixels that differ; see
  `demos/general/gpu_audit.rs`.

## 1. Library: wgpu

| | wgpu | raw Vulkan (ash) |
|---|---|---|
| Platforms | Vulkan (Linux, Windows), Metal (macOS), DX12 (Windows), GL/GLES as a fallback | Vulkan only; macOS needs MoltenVK shipped with the app |
| Wayland / X11 | both, through winit's window handle | both, but we write the surface/swapchain code |
| Code we write | pipelines, buffers, one WGSL shader | also swapchain recreation, memory allocation, sync, validation |
| Maturity | widely used, releases every few months, breaking changes each release | thin and stable, but all the hard parts are ours |
| Cost | roughly 80-120 extra crates, +20-40 s clean build, +2-5 MB binary | small, plus a shader compile step (SPIR-V) |

**Pick wgpu.** One code path covers all three desktop OSes, and the GL backend gives a second chance on old
drivers. ash only makes sense if we ever need a Vulkan feature wgpu hides; a 2D UI does not.
Trim it with `default-features = false` and only the backends we need (`vulkan`, `metal`, `dx12`, `gles`, `wgsl`;
check the feature names at the version we pin).

**No GPU or broken driver:** `request_adapter` returns nothing, or returns a software adapter
(`DeviceType::Cpu`: llvmpipe, WARP). Our own rasterizer beats those, so `auto` treats both as "use CPU".

## 2. Abstraction: a display list

Options:
- **`Canvas` as a trait.** Breaks on `Widget::paint(&self, canvas: &mut Canvas, ...)` being called through
  `dyn Widget`: generic methods like `fill_shape(.., impl Fn(Point) -> bool)` are not object-safe, so we would need
  `&dyn Fn` everywhere and still could not run those closures on the GPU.
- **An enum over backends.** A `match` in every call, and the GPU arm still has nothing to do with a closure.
- **A display list (chosen).** `Canvas` keeps its method names but records commands into a `Vec<Cmd>`.
  After painting, the list goes to one of two executors: the CPU rasterizer (today's code, moved out of `canvas.rs`)
  or the GPU renderer. Widgets do not know which.

Why the list wins:
- Widgets do not change, except at the closure call sites below.
- Screenshot tests feed the same list to both executors and compare.
- Dirty-region redraw (in progress separately) can compare two lists: an unchanged list skips the frame on both backends.

Recording rules:
- Coordinates are multiplied by `scale` at record time, so executors only see physical pixels.
- `with_clip` intersects and records a pixel-snapped scissor rect, exactly as the CPU code rounds it today.
- `with_opacity` is folded into each command's color alpha at record time. That is today's meaning
  (per draw, not a group layer), so the GPU needs no offscreen layers.
- `Canvas::text()` stays: widgets still measure text while painting.

How each `Canvas` method maps (call counts are in `src/ui`):

| Method | Calls | GPU |
|---|---|---|
| `fill_rect` | 122 | instanced quad (rounded-rect SDF with radius 0) |
| `fill_rounded_rect` | 230 | instanced quad, rounded-box SDF in the fragment shader, 1 px antialiasing |
| `stroke_line` | 29 | quad with a capsule SDF (round ends) |
| `fill_triangle` | 16 | quad with a triangle SDF, or 3 vertices with edge AA |
| `draw_text` | 157 | one quad per glyph from an R8 glyph atlas, filled from the same `Text::glyph` coverage bitmaps, so glyphs match the CPU pixel for pixel |
| `draw_image` | 8 | texture per `Bitmap`; `smooth` picks a linear or nearest sampler (mipmaps when shrinking); `clip` + `radius` as an SDF mask |
| `with_clip` | 108 | scissor rect |
| `with_opacity` | 24 | folded into vertex color |
| `clear` | runtime only | render pass clear color |
| `fill_shape(area, color, impl Fn(Point) -> bool)` | **63** in 13 files (42 in `icons.rs`) | **cannot run** |
| `fill_rounded_rect_with(.., impl Fn(Point) -> Color)` | **4**, all in `colorpicker.rs` | **cannot run** |
| `fill_spans(.., impl Fn(f32) -> (f32, f32), impl Fn(f32) -> Color)` | **2**, both in `chart_kit.rs` | **cannot run** |

The 69 closure calls need declarative replacements (the same work that is going on now for dirty regions):
- **`fill_shape` → a `Shape` enum:** `Circle`, `Ring`, `Arc { start, sweep, width }`, `Sector` (pie slices) and
  `Polygon(Vec<Point>)` (icons, `chart_kit`). Ring, arc and sector are SDFs in the same shader.
  Polygons go through an even-odd coverage pass, or are rasterized on the CPU into the mask atlas.
- **Icons:** the drawing never changes for a given (icon, size, scale), so `icons.rs` can keep its closures.
  A `Cmd::Mask` with a cache key rasterizes the shape once on the CPU into the same atlas as the glyphs, then
  draws it like a glyph. This only works for static shapes: animated ones (`loader`, `progress_ring`, `gauge`)
  must use `Shape`.
- **`fill_rounded_rect_with` → a `Paint` enum:** `Solid`, `Linear { from, to, stops }`, `Checker { cell, a, b }`.
  - Hue bar: 7 RGB stops, exact.
  - Alpha bar: a linear gradient.
  - Saturation/value square: white → hue left to right, then transparent → black top to bottom. Exact after blending.
  - `paint_checker`: `Checker`.
- **`fill_spans` → a strip:** sample the two edges at each physical column (as now), emit a triangle strip, and use a
  vertical `Linear` paint for the gradient fill.

GPU renderer shape:
- One "ubershader" pipeline. Each instance carries a kind, rect, radius/params, paint and atlas UVs.
- The whole list is a few draw calls, split only at scissor changes and image-texture changes, in list order.
- Blending must match the CPU: use a non-sRGB surface format (`Bgra8Unorm`, not `*Srgb`) so blending happens in the
  same gamma space as `Canvas::blend`. With an sRGB format, every antialiased edge differs from the reference.
- `Bitmap` has no identity today. Add a stable id plus a version (bumped on mutation) to key the texture cache.

## 3. Choosing the backend

- `pub enum Backend { Cpu, Gpu, Auto }`, set on the main window: `Window::new("App").backend(Backend::Auto)`.
  It applies to the whole app, because all windows share one GPU device.
- `LIMITLESS_UI_BACKEND=cpu|gpu|auto` overrides the builder, like `LIMITLESS_UI_FONT` does for the font.
- Default: `Auto` when built with the `gpu` feature, `Cpu` otherwise. Asking for `Gpu` without the feature prints a warning and uses CPU.
- `Auto`: use the GPU only if a hardware adapter is found and the first surface configures. Otherwise use CPU.
- `Gpu`: fail loudly instead of falling back (for debugging).
- Fallback at runtime: device lost or `SurfaceError::OutOfMemory` switches that window to CPU (a new softbuffer
  surface) and redraws. `Lost` / `Outdated` reconfigure and redraw; `Timeout` skips the frame.
- Print the chosen backend and adapter name once on stderr.

**CPU stays the reference.**
- Screenshot tests render offscreen with the CPU executor: no window, no GPU, deterministic. This is the agreed design in `tooling.md`.
- A separate GPU job on a self-hosted runner with a GPU renders the same lists into an offscreen texture.
  It compares against the CPU images with a small per-channel tolerance (antialiasing differs slightly), not exactly.
- `Canvas::new(buf, w, h, scale, text)` keeps working: it records, then rasterizes into `buf` on drop.
  The table tests and benches that build a `Canvas` over a buffer stay unchanged.

## 4. winit 0.30 and `runtime.rs`

- `OsWindow` goes from `Rc` to `Arc`, so `wgpu::Surface<'static>` can own it.
- A per-window `enum Surface { Cpu { context, surface, surface_peak }, Gpu { surface, config } }` replaces the
  softbuffer fields. The `surface_peak` shrink workaround is CPU-only.
- A shared `GpuContext { instance, adapter, device, queue, pipeline, atlas, textures }` lives on the app.
  It is created lazily in `create_window` for the first window, because winit 0.30 only creates windows in
  `resumed` and the adapter must be compatible with a real surface. Block on adapter/device with a tiny
  `block_on` (no async runtime).
- **Resize / DPI:** `redraw` already reads `inner_size()` and `win.scale()` every frame. The GPU arm calls
  `surface.configure` only when the size differs from `config`. `Resized` and `ScaleFactorChanged` keep just
  requesting a redraw. Scale is applied when recording, so the renderer only gets a viewport size.
- **Present:** `get_current_texture()` → encode → `queue.submit` → `frame.present()`, with `PresentMode::AutoVsync`.
  Call `os.pre_present_notify()` before presenting, which winit wants on Wayland.
  The animation `request_redraw` loop is unchanged.
- `redraw` splits into layout, paint into a `DisplayList`, then `match surface { Cpu => rasterize + present, Gpu => render }`.
  Layout and painting code stays shared.
- **Cargo:** `gpu = ["dep:wgpu", "dep:bytemuck"]`, off by default. All GPU code lives in `src/render/gpu/`
  (`mod.rs`, `atlas.rs`, `shader.wgsl`) behind `#[cfg(feature = "gpu")]`, so default builds and their compile
  times do not change.

New files: `src/render/list.rs` (commands), `src/render/cpu.rs` (rasterizer, moved from `canvas.rs`),
`src/render/gpu/`, `src/platform/surface.rs`.

## 5. Migration plan

Sizes are rough line counts.

1. **Declarative primitives.** *Done.*
2. **Display list + CPU executor.** `Canvas` records; the old drawing code becomes `cpu.rs`. Run `cargo bench`
   (`rendering`, `text`, `widgets`) to make sure recording costs little. *M: ~300 new, ~400 moved.*
3. **Closure replacements.** *Done* (`Arc`, `Paint`, `fill_area`; icons go through `keyed`, whose key
   becomes the mask-atlas key on the GPU).
4. **Bitmap identity.** *Done* (`content_hash`; bitmaps never change after creation).
5. **`Backend` option, env var, `Surface` enum** in `runtime.rs`, CPU arm only. *S: ~150.*
6. **wgpu renderer** behind `gpu`: instances, ubershader, glyph/mask atlas, image textures, scissor batching. *L: ~1200 Rust + ~300 WGSL.*
7. **Auto-fallback and surface error handling.** *S: ~100.*
8. **GPU vs CPU screenshot comparison** and a CI job on a self-hosted runner with a GPU. *S–M: ~200.*
9. **Skip unchanged frames.** *Done for CPU* (tile hashes in `render/frame.rs`); the GPU can skip a frame
   whose tile hashes all match, the same way.

Steps 2–5 are worth doing even if the GPU never ships: they make the screenshot tests and dirty regions simpler.
