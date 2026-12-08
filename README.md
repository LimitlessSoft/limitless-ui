# limitless-ui

A GUI toolkit that draws every pixel itself. No GTK, Qt or native widgets.

## What comes from outside vs. what is ours

| Layer | Source |
|---|---|
| Window, input events | `winit` (Wayland/X11, Win32, Cocoa) |
| Raw pixel buffer | `softbuffer` (`&mut [u32]`, never draws) |
| Glyph bitmaps | `ab_glyph` |
| Shapes, antialiasing, text placement | **ours**: `src/render/canvas.rs` |
| Widgets, layout, hit-testing | **ours**: `src/ui/` |
| Window model (WinForms-style: add widgets, `on_click`) | **ours**: `src/ui/window.rs` |
| Event loop, window glue | **ours**: `src/platform/runtime.rs` |

## Run

```sh
cargo run --example general
```

If no font is found, point it at one:

```sh
LIMITLESS_UI_FONT=/path/to/font.ttf cargo run --example general
```

## Model

Like WinForms: create a window, create widgets, add them.

- Containers implement the `Container` trait: `add`, `count`, `clear`.
  - `Stack`: one after another, vertical or horizontal
  - `Panel`: at an x/y (`add_at`, `move_to`)
  - `Grid`: fixed number of columns, filled row by row
  - `DockPanel`: stuck to an edge (`add_docked(&w, Dock::Top)`), plain `add` fills the rest
  - `Flow`: left to right, wrapping to a new line
- A window holds a `Panel` that puts widgets at 0,0. Add a `Stack` to lay them out.
- Every widget has `parent()` (the container it is in) and `window()`.
- `TextBox` (one line) and `TextArea` (many lines) take keyboard input once clicked; `on_change` runs after each edit.
- Editing in both: selection (Shift+keys, drag, double/triple click), clipboard (`Ctrl+C/X/V`, via `clipboard`, in-app unless you `clipboard::set_provider` a system one), undo/redo, word moves. `TextArea` adds line numbers, current-line highlight, auto-indent, bracket closing, block indent, moving/duplicating lines (`Alt+Up/Down`), read-only, `max_length`, find/replace and `go_to_line`.
- `TextArea::syntax(Syntax::rust())` colors code. Presets: Rust, C, C#, JavaScript, Python; `Syntax::new("Lua").keywords(..).line_comment("--")` for any other language. Colors come from `Theme::syntax`.
- `CodeBlock::new(code).syntax(Syntax::rust()).title("main.rs").highlight_lines(&[3]).max_rows(12)`: read-only code with line numbers; scrolls with the wheel (Shift for sideways). `on_copy` adds a copy button that hands you the code.
- `set_theme(theme)` swaps the whole look. `override_theme(|t| t.radius = 0.0)` changes part of it
  while running and stays in place across `set_theme`; undo with `remove_override(id)` or `clear_overrides()`.
- `Badge::new("Beta")`, `Badge::count(n)` ("99+" past `max`, hidden at 0) and `Badge::dot()`, solid or `subtle`.
- `Alert::new("msg").title("..").kind(AlertKind::Warning).closable(true)`: an inline banner with an icon; `on_close` runs when dismissed.
- `ScrollView` scrolls one child; `Separator` draws a thin line between items.
- Inputs: `Button`, `Switch`, `CheckBox`, `RadioGroup`, `Slider`, `Rating`, `NumberBox`, `ComboBox`, `AutoComplete`, `ProgressBar`,
  `Loader` (spinner, dots, bars or pulse; `start`/`stop`, optional label),
  `Calendar` (one day or a from–to range with `pick_range`, optional `bounds`, `Date` math),
  `DatePicker` (a field that opens a `Calendar`, shows the date or range in any `format`),
  `ColorPicker` (a field that opens a saturation/brightness square, hue and opacity bars and preset swatches; type a hex to pick it).
- Data: `ListView`, `Table` (sortable, resizable columns) and `TreeView`, which only draw the visible rows.
- `Table` also has: hiding, moving, freezing, stretching and auto-fitting columns, grouped headers, multi-column and typed sorting, saved layouts; striped rows, grid lines, row numbers, pinned rows, a totals footer, empty/loading text, dragging rows; cell selection, editing, copy (TSV) and CSV export, checkbox/progress/icon cells and cell styles; filtering and search, grouping, tree rows, detail rows, paging, and `TableSource` for millions of rows fetched on demand.
- `Image` shows RGBA pixels, BMP, PPM/PGM/PAM files, and PNG with the `png` feature.
- Overlays: `Tooltip::attach(&w, "text")` (or `attach_widget` for any widget), `Menu` (`open_below`, or `attach` for right-click),
  `Dialog` (modal, `on_result`), and `Toast` notifications (six positions, per-toast scale).

The `general` demo has a sample of every widget, with its code beside it.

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
Each window goes in its own file as a function returning `Window`.

To make your own container: embed a `Children`, implement `Container::children()`,
and return `Some(self)` from `Widget::as_container()`.

## Roadmap

- [x] Keyboard input, focus, `TextBox` / `TextArea`
- [x] Text selection, clipboard (in-app, pluggable), undo/redo
- [ ] Word wrap, blinking caret, system clipboard built in
- [ ] Alignment, expand/fill, fixed sizes in `Stack`
- [x] Images
- [ ] Borders/strokes, shadows
- [ ] Dirty-region redraw
- [ ] GPU renderer (wgpu/Vulkan) behind the same `Canvas` API
- [ ] Shaping (HarfBuzz/rustybuzz) for complex scripts
- [ ] Accessibility tree (AccessKit)
- [ ] The DSL
