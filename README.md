# limitless-ui

A GUI toolkit that draws every pixel itself. No GTK, Qt or native widgets.

## What comes from outside vs. what is ours

| Layer | Source |
|---|---|
| Window, input events | `winit` (Wayland/X11, Win32, Cocoa) |
| Raw pixel buffer | `softbuffer` (`&mut [u32]`, never draws) |
| Glyph bitmaps | `fontdue` |
| Shapes, antialiasing, text placement | **ours**: `src/render/canvas.rs` |
| Widgets, layout, hit-testing | **ours**: `src/ui/` |
| Window model (WinForms-style: add widgets, `on_click`) | **ours**: `src/ui/window.rs` |
| Event loop, window glue | **ours**: `src/platform/runtime.rs` |

## Run

```sh
cargo run --example simple
```

If no font is found, point it at one:

```sh
LIMITLESS_UI_FONT=/path/to/font.ttf cargo run --example simple
```

## Model

Like WinForms: create a window, create widgets, add them.

- Containers (`Stack`, `Panel`) implement the `Container` trait: `add`, `count`, `clear`.
- A window holds a `Panel` that puts widgets at 0,0. Add a `Stack` to lay them out.
- Every widget has `parent()` (the container it is in) and `window()`.

```rust
let window = Window::new("Hello").size(300.0, 400.0);
let list = Stack::vertical().spacing(8.0).padding(24.0);

let add = Button::new("Add button");
add.on_click(|button| button.parent().add(&Button::new("Another one")));

list.add(&add);
window.add(&list);
run(window) // main window; closing it quits
```

`show(window)` opens more windows, `window.close()` closes one.
Each window goes in its own file as a function returning `Window` (see `examples/simple/`).

To make your own container: embed a `Children`, implement `Container::children()`,
and return `Some(self)` from `Widget::as_container()`.

## Roadmap

- [ ] Keyboard input, focus, text field
- [ ] Alignment, expand/fill, fixed sizes in `Stack`
- [ ] Borders/strokes, shadows, images
- [ ] Dirty-region redraw
- [ ] GPU renderer (wgpu/Vulkan) behind the same `Canvas` API
- [ ] Shaping (HarfBuzz/rustybuzz) for complex scripts
- [ ] Accessibility tree (AccessKit)
- [ ] The DSL
