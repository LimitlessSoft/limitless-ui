# limitless-ui

A GUI toolkit that draws every pixel itself. No GTK, Qt or native widgets.

**License:** source-available, not open source itself. Free in open source projects, for anyone. In other
projects, a company may use it if it has fewer than 10 people and made less than 100,000 USD in the prior
tax year. [`LICENSE.md`](LICENSE.md) has the exact terms.

## Use it in your project

```sh
cargo add limitless-ui
cargo add limitless-theme-light   # optional; limitless-themes has more
```

```rust
use limitless_ui::prelude::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    set_theme(limitless_theme_light::theme()); // leave out for the built-in dark theme

    let window = Window::new("Hello").size(300.0, 400.0);
    let list = Stack::vertical().spacing(8.0).padding(24.0);

    let add = Button::new("Add button");
    add.on_click(|button| button.parent().add(&Button::new("Another one")));

    list.add(&add);
    window.add(&list);
    run(window, &[]) // draws with the GPU if it can, else the CPU
}
```

Drawing on the CPU is very slow without optimizations. For usable debug builds, add to your `Cargo.toml`:

```toml
[profile.dev]
opt-level = 1

[profile.dev.package."*"]
opt-level = 3
```

Cargo features: `gpu`, `emoji` (color emoji), `shaping` (Arabic, Hebrew, Hindi, Thai and other scripts; see Text) and `accessibility`
(screen readers), all on by default, and `png` (load PNG images; `emoji` includes it). `default-features = false` leaves only the CPU
renderer and text without color emoji, drawn character by character in the one font.

## What comes from outside vs. what is ours

| Layer | Source |
|---|---|
| Window, input events | `winit` (Wayland/X11, Win32, Cocoa, UIKit, Android) |
| Raw pixel buffer | `softbuffer` (`&mut [u32]`, never draws) |
| GPU access (optional) | `wgpu` (Vulkan, Metal, DX12, OpenGL; never draws on its own) |
| Glyph bitmaps | `ab_glyph` |
| Reading emoji fonts (optional) | `ttf-parser`, and `png` for those made of pictures |
| Joining and placing letters of complex scripts (optional) | `rustybuzz` (HarfBuzz in Rust) |
| Text direction, scripts, character boundaries (optional) | `unicode-bidi`, `unicode-script`, `unicode-segmentation` |
| Opening big system fonts without reading them whole (optional) | `memmap2` |
| Wiping passwords from memory | `zeroize` |
| System clipboard on Linux and Windows | `arboard`, and `smithay-clipboard` on Wayland |
| Talking to screen readers (optional) | `accesskit`, `accesskit_winit` (AT-SPI, UI Automation, NSAccessibility, UIKit) |
| Shapes, antialiasing, text placement | **ours**: `src/render/canvas.rs` |
| Lines in several scripts and directions, caret and selection in them, finding fonts | **ours**: `src/render/shape.rs`, `line.rs`, `fallback.rs` |
| Painting emoji | **ours**: `src/render/emoji.rs` |
| Widgets, layout, hit-testing | **ours**: `src/ui/` |
| What screen readers are told about each widget | **ours**: `src/ui/access.rs` |
| Window model (WinForms-style: add widgets, `on_click`) | **ours**: `src/ui/window.rs` |
| Event loop, window glue | **ours**: `src/platform/runtime.rs` |

## Run

```sh
cargo run --example general
```

This needs Rust 1.90 or newer (`rustup update`).

If no font is found, point it at one:

```sh
LIMITLESS_UI_FONT=/path/to/font.ttf cargo run --example general
```

Emoji come from the system's emoji font: Noto Color Emoji on Linux, Segoe UI Emoji on Windows, Apple Color Emoji on macOS, and what the
phone has on Android. `LIMITLESS_UI_EMOJI_FONT` names another one.

Scripts the font lacks come from the system's fonts for them, found when such text first shows up (Noto on Linux and Android, what comes with
Windows, macOS and iOS). On Linux the Noto fonts for the scripts you need must be installed. `LIMITLESS_UI_FALLBACK_FONTS` lists other font
files to try first, separated as in `PATH`.

## macOS

Apps run on Apple Silicon and Intel Macs, drawn with Metal or the CPU. What differs there:

- Keys do what they do in other Mac apps: Command for shortcuts (`Cmd+C/X/V/A/Z`, `Shift+Cmd+Z`) and zoom (`Cmd+Plus/Minus/0`); Option with the
  arrows, Backspace and Delete for words; Command with them for the line, or with up and down for the whole text. `Cmd+W` closes the window,
  `Cmd+M` minimizes it, `Cmd+Q` quits. `Modifiers::command()` is true for Command and for Ctrl.
- The maximize button of a custom title bar enters full screen, like the green button, and so does `Ctrl+Cmd+F`. With Option held, or with a
  double-click on the title bar, the window only grows to fill the screen. In full screen there is no minimize button.
- Option types characters (`Option+S` for ß), also in two steps (`Option+E`, `E` for é; not in passwords). Input methods for other scripts work,
  but what is being composed only shows once it is done. A held key repeats instead of offering accents.
- Ctrl+click is a right-click. On a trackpad, two fingers scroll both ways and pinching changes the UI scale.
- `Cmd+Q` ends the process at once: `run` doesn't return.

## Android

```sh
tools/android.sh          # build, install and open the demo on the connected phone or emulator
tools/android.sh --log    # the same, then print what the app prints
```

The demo app (`demos/android/`) is the general demo, page for page; the script lists what it needs at the top. An app of your own is a
`cdylib` whose `android_main` hands over the app Android started and then calls `run` as `main` would:

```rust
#[no_mangle]
fn android_main(app: limitless_ui::android::AndroidApp) {
    limitless_ui::android::init(app);
    run(window, &[Backend::Vulkan, Backend::Gl, Backend::Cpu]).unwrap();
}
```

What differs on a phone:

- The window fills the screen, minus the status bar, navigation bar and camera cutout. It has no title bar, whatever its `Decorations`.
- `show(window)` opens a page over the current one. Back closes an open menu, popup or dialog, then the page, then puts the app in the background.
- The on-screen keyboard opens while a text field has focus, with suggestions, correction and swipe typing, and shows the keys that fit: numbers
  for a `NumberBox`, nothing corrected in passwords and code. The page is fitted into what the keyboard leaves free; if the field doesn't fit,
  the page moves up instead. A widget of your own gets the keyboard by returning its text from `Widget::text_input` and handling
  `Key::Text`, `Key::Backspace` and `Key::Edit`.
- Copy and paste use the system clipboard: with the keyboard's own copy and paste buttons, or Ctrl+C/X/V on a physical keyboard.
- After the CPU has drawn into the window, Android keeps the GPU out of it until the app has been in the background once.
- On devices where wgpu's OpenGL can't do sRGB (the emulator), it draws in 16-bit color. Vulkan is not affected.

## iOS

**Not run yet**, neither on a device nor in the simulator: it was written on Linux, where the code can only be type-checked. Expect something
to be wrong the first time.

```sh
tools/ios.sh                              # on a Mac with Xcode: build, install and open the demo in the simulator
tools/ios.sh --log                        # the same, then print what the app prints
IOS_TEAM_ID=ABCDE12345 tools/ios.sh --device   # on the connected iPhone or iPad, signed by your team
```

The demo app (`demos/ios/`) is the general demo, page for page; the script lists what it needs at the top. An app of your own is an ordinary
program that calls `run` in `main`, with `&[Backend::Metal, Backend::Cpu]`, packed with an `Info.plist` like the demo's. Keep two things of that
one: `UILaunchScreen`, to get the whole screen, and `UIApplicationSceneManifest` with the class `LimitlessUISceneDelegate`, which the library
contains. Built with the SDK of iOS 27 or later, apps without the second don't start.

What differs from Android:

- There is no Back button: swiping in from the left edge closes an open menu, popup or dialog, then the page. Give pages a button that closes
  them too. Nothing happens on the first page; closing that one from code ends the app, as `run` never returns.
- The keyboard types into a hidden text view of iOS's own, so correction, suggestions, dictation and composing other scripts are iOS's. Above it
  are buttons for cut, copy, paste and hiding it. For a `NumberBox` it shows numbers and punctuation, as iOS's number pads have no minus.
- A physical keyboard only works in text fields: no shortcuts elsewhere, and up and down go by the hidden view's lines, not the field's.
- iOS asks the user before an app may paste what another app copied.
- Text is drawn with the system's font, or with `limitless-ui-font.ttf` if there is one next to the program in the app
  (`IOS_FONT=/path/to/font.ttf tools/ios.sh` puts it there). CoreText draws the emoji.
- Nothing is drawn while the app is in the background.

## Without a phone: the device preview

```sh
cargo run -p limitless-device-preview --example demo              # the demo on a phone, on your desktop
cargo run -p limitless-device-preview --example demo -- ipad-mini # on another device, or a size: 600x900
cargo run -p limitless-device-preview --example demo -- pixel-9,ipad-mini,laptop # side by side; `all` for every device
cargo run -p limitless-device-preview --example demo -- --screenshots shots      # pictures of it on every device, in shots/
```

`packages/device-preview` shows an app on simulated phones, foldables, tablets and computer screens: with their size, system bars and
camera cutout, an on-screen keyboard, Back, rotation, themes and UI scale. The mouse acts as a finger. It is the same app and the same
input code as on a device, not an emulator, so it needs no Android SDK and starts at once. In your own app, call its `run` in place of
`limitless_ui::run`, with a function that builds the main window. The app then opens on the devices `LIMITLESS_UI_DEVICE` names, and as
always otherwise:

```rust
limitless_device_preview::run(main_window, &[Backend::Vulkan, Backend::Gl, Backend::Cpu]) // LIMITLESS_UI_DEVICE=pixel-9,laptop cargo run
```

Side by side, all devices are drawn at the same scale. Each runs its own copy of the app, so you can be on a different page on each. The
controls and your keyboard are for the one you clicked last. The copies share the theme, the UI scale and whatever the app keeps in statics.

To save pictures instead, name a folder: `LIMITLESS_UI_SCREENSHOTS=shots cargo run`. No window opens, so it also works on a server. Each
device gets its screen as a PNG, phones and tablets also turned, and `overview.png` has them all side by side. `LIMITLESS_UI_DEVICE`
limits which devices. They show the app about a second after it starts; for other pages or themes call `Preview::screenshots` with a
function that opens them:

```rust
Preview::new(settings_page).screenshots("shots/settings")?;
```

It shows layout and touch. It can't show what only the real system has: its keyboard's suggestions, its fonts, graphics drivers, speed, or
going to the background. How much the system bars cover is approximate. Every window the app opens is a page on the device, also on the
computer screens.

Touch works on any touchscreen, not just on Android: tap to click, swipe to scroll (it keeps going when let go), swipe sideways to drag a
slider, hold for the context menu, or hold and then move to drag or select text. Pinch with two fingers to change the UI scale (50% to 300%),
as Ctrl+wheel does with a mouse.

## Rendering

`run` takes the ways to draw, most wanted first; the first one that works on the machine draws every window:

```rust
run(window, &[Backend::Vulkan, Backend::Metal, Backend::Dx12, Backend::Gl, Backend::Cpu])
```

- `Vulkan`, `Metal`, `Dx12`, `Gl`: the GPU, through wgpu (cargo feature `gpu`, on by default). Software GPU drivers are skipped.
- `Cpu`: our own rasterizer; works everywhere and only redraws what changed.
- An empty list (`&[]`) means all of them, in that order.
- `LIMITLESS_UI_BACKEND=gl,cpu` overrides the list without rebuilding; `active_backend()` tells which one is in use.
- `set_backends(&[Backend::Cpu])` switches every open window while the app runs (the demo has a picker in its Rendering tab).
- `set_vsync(false)` (or `LIMITLESS_UI_VSYNC=0`) stops waiting for the screen's refresh, to measure how fast it can draw; with vsync on, the CPU renderer is capped at the refresh rate too.
- `every_frame(f)` runs `f` right before each frame, for smooth animation; `frames_drawn()` counts frames, for an FPS readout (demo: Charts > Live Chart).
- Backends that fail are reported on stderr with the reason, then the next one is tried.

Both renderers draw the same picture: `src/render/gpu/` has a test comparing them pixel by pixel, and `cargo run --release --example general -- --gpu-audit` compares every demo page.

## Text

With the feature `shaping`, any text in any widget can be in scripts whose letters join, combine or change places, and in several at once:

- Text goes from left to right or from right to left as its first letter does, each paragraph for itself. Numbers and words of the other
  direction in it are put in their place. An invisible mark at the start (`\u{200f}`, `\u{200e}`) sets the direction.
- `Label`, `TextBox` and `TextArea` put right-to-left lines on the right. `Align::Start` means where reading starts; `Align::End` is always the
  right. Other widgets and the layout around are not mirrored.
- `CodeBlock`, and a `TextArea` with a `syntax`, always go from left to right.
- The caret, Backspace, selections and line breaks keep a letter together with its marks, and conjuncts whole. Left and Right move the caret
  as seen on screen; Home, End, and Shift to select, go by the order of the text, so a selection can show in several parts.
- Latin, Greek and Cyrillic text without combining marks is not shaped: it has no kerning or ligatures, and is as fast and as wide as without
  the feature.
- Lines break at spaces, or inside words that don't fit. There are no dictionaries, so Thai, Khmer and the like, and Chinese and Japanese,
  break only where a line is full.
- Which form Chinese characters take follows the kana or hangul around them, else the language in `LANG`, else simplified Chinese.

## Model

Like WinForms: create a window, create widgets, add them.

- Containers implement the `Container` trait: `add`, `count`, `clear`.
  - `Stack`: one after another, vertical or horizontal
  - `Panel`: at an x/y (`add_at`, `move_to`)
  - `Grid`: fixed number of columns, filled row by row
  - `DockPanel`: stuck to an edge (`add_docked(&w, Dock::Top)`), plain `add` fills the rest
  - `Flow`: left to right, wrapping to a new line
  - `TabPanel`: one page at a time behind tabs (`add_tab`, `on_change`), can collapse and animate
  - `Accordion`: sections that open and close (`add_section`), one or many at once; drag items between accordions in the same `drag_group`
- Sizes: `width`/`height` take `Sizing::Fit` (natural), `Fill` (stretch) or `Fixed(px)`. `Stack` also has
  `content_width`/`content_height` for its children, `content_align`/`main_align` for alignment and `max_width`.
- `Panel`, `Card` and `Stack` can have a border and a shadow. `border(true)` is a thin line; a `Border` has a width per side, a color and
  dashes: `border(Border::all(1.0).left(4.0).color(c))`, `border(Border::NONE.bottom(2.0))`, `border(Border::all(2.0).dashed())`. It is drawn
  inside the edge and takes no room, so add padding to a thick one.
- `shadow(true)` is the theme's shadow, `shadow(BoxShadow::Floating)` the one under menus and dialogs, and
  `shadow(Shadow::new(6.0, 20.0, color).spread(2.0))` your own (down, blur, color, as in CSS). Change them everywhere with
  `override_theme(|t| t.popup_shadow = Shadow::NONE)`; `Theme::shadow` is for cards and panels, `Theme::popup_shadow` for menus, drop-downs,
  tooltips, dialogs and toasts.
- A window holds a `Panel` that puts widgets at 0,0. Add a `Stack` to lay them out.
- `PowerWindow::new("App")`: a window built on a `DockPanel` with menus on the left, right and bottom
  (`add_left_button`, ...), shown as an accordion or an icon strip (`MenuKind`). Tool buttons (`add_left_tool`, ...)
  toggle resizable side panels; `dock()` gives the panel for toolbars and status bars.
- Every widget has `parent()` (the container it is in) and `window()`.
- `TextBox` (one line) and `TextArea` (many lines) take keyboard input once clicked; `on_change` runs after each edit.
- Editing in both: selection (Shift+keys, drag, double/triple click), clipboard (`Ctrl+C/X/V`, `Cmd` on macOS; via `clipboard`, the system's unless you `clipboard::set_provider` another), undo/redo, word moves. The caret blinks until some seconds after the last change; `set_caret_blink(false)` keeps it on. `TextArea` adds line numbers, current-line highlight, auto-indent, bracket closing, block indent, moving/duplicating lines (`Alt+Up/Down`), `word_wrap`, read-only, `max_length`, find/replace and `go_to_line`.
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
- Charts: `Chart` (line, area, bars, stacked bars/areas, candles; legend, curved lines), `PieChart` (and `PieChart::donut()`
  with a center label), `RadarChart`, `ScatterChart` (bubble sizes, axis titles), `Sparkline` (line, area or bars; `push`
  for live data), `BarList` (ranked horizontal bars) and `BarSegment` (one bar split into parts, optional marker).
- `Label::new("text")`: text that can wrap, cut itself short with "…" (`ellipsis`, `max_lines`), be bold, muted,
  underlined or struck through, and be selectable (drag, Ctrl+C). `Label::heading(text, 1..4)` and `Label::link(text)` (`on_click`).
- `Image` shows RGBA pixels, BMP, PPM/PGM/PAM files, and PNG with the `png` feature. `Drawing::new(w, h, |canvas, area| ..)` is a picture you draw in code, sharp at any scale.
- `Canvas` draws rectangles, arcs, polygons, areas, text and images, and also `stroke_polyline(&points, closed, Stroke::new(2.0).dashed(6.0, 4.0), color)`
  (`cap` and `join` pick how ends and corners look), `stroke_dashed_rounded_rect`, `stroke_rounded_rect_sides` and `draw_shadow`.
- `NavItem::new("Home").icon(..)`: an entry in a sidebar (`selected`, `on_click`, its own `colors`).
- Overlays: `Tooltip::attach(&w, "text")` (or `attach_widget` for any widget), `Menu` (`open_below`, or `attach` for right-click),
  `Dialog` (modal, `on_result`), and `Toast` notifications (six positions, per-toast scale).
- `TextBox::password(true)` shows dots, turns off copying and undo, and wipes the text from memory when it changes or the box goes.
- Timers: `every(period, f)` and `after(delay, f)` run on the UI thread; `stop()` the returned `Timer`.
- Other threads: `on_wake(f)` returns a `Waker` that can be sent to any thread; its `wake()` runs `f` on the UI thread.
- `Window::min_size(w, h)` limits how small the user can make a window. `window.bring_to_front()` gets the user to it when it needs an
  answer (on Wayland apps can only ask for attention, not raise themselves).
- `set_app_id("my-app")` before `run` ties the windows to `my-app.desktop` on Linux, for the right icon and name.
- `set_scale(1.5)` scales the whole UI; users can zoom with Ctrl+Plus/Minus/0 (Cmd on macOS) or Ctrl+wheel.
- `set_icons(..)` swaps the icon set. Themes ship as packages in `packages/` (`theme-light`, `themes`).

The `general` demo (`demos/general/`) has a sample of every widget, with its code beside it.

```rust
let window = Window::new("Hello").size(300.0, 400.0);
let list = Stack::vertical().spacing(8.0).padding(24.0);

let add = Button::new("Add button");
add.on_click(|button| button.parent().add(&Button::new("Another one")));

list.add(&add);
window.add(&list);
run(window, &[Backend::Vulkan, Backend::Gl, Backend::Cpu]) // main window; closing it quits
```

`show(window)` opens more windows, `window.close()` closes one.
Each window goes in its own file as a function returning `Window`.

### Interfaces in a file

`packages/dsl` (`limitless-dsl`) describes an interface in a text file that is loaded while the app runs, and again whenever it
changes. Same widgets, properties and names as in Rust:

```text
Stack vertical spacing=8 padding=24 {
    TextBox #name placeholder="Your name"
    Button "Sign in" variant=Primary on_click=sign_in
}
```

```rust
let ui = Ui::load("ui/login.lui")?;
ui.on("sign_in", |ui| {
    println!("Hello {}", ui.get::<TextBox>("name")?.text()); // the real widget
    Ok(())
});
ui.watch(); // hot reload, for development
window.add(&ui.root());
```

It also draws a file to a PNG without a window, and lists every widget and property as data (`schema()`), for tools. The format is in
[its README](packages/dsl/README.md); `cargo run -p limitless-dsl --example login` shows it.

### Your own containers

To make your own container: embed a `Children`, implement `Container::children()`,
and return `Some(self)` from `Widget::as_container()`.

### Accessibility

Screen readers and other assistive tools get every widget with its role, name, value and state, and can use it: click, type, change a value,
open, scroll. They hear about what is on screen; lists, tables and trees tell the rows in view and how many there are. Passwords are only
ever told as dots. Nothing is built until such a tool is running, and then only what changed is sent.

| System | Through |
|---|---|
| Linux, BSD | AT-SPI (Orca) |
| Windows | UI Automation (Narrator, NVDA) |
| macOS | NSAccessibility (VoiceOver) |
| iOS | UIKit (VoiceOver) |
| Android | not yet: AccessKit's adapter needs `GameActivity`, and we use `NativeActivity` |

Only Linux has been tried so far, by driving the demo over AT-SPI; no screen reader has been used on it yet.

- What has only an icon needs a name: `Button::from_icon(Icon::Close).accessible_name("Close")`. Every widget has `accessible_name` and
  `accessible_description`, and `set_accessible_name` / `set_accessible_description` for later. Without a name, the tooltip is used; with one,
  the tooltip becomes the description.
- A `Label` beside a field is not tied to it: name the field too (`Slider::new(0.0, 100.0).accessible_name("Volume")`).
- `Image` and `Drawing` are left out until they have a name. Charts describe their data; name them after what they show.
- `Stack`, `Grid` and other layout containers pass their children through; with a name they are told as a group.
- A widget of your own is not seen until it returns an `AccessNode` from `Widget::access_node`. `access_action` does what is asked of it;
  clicks and focus work without it:

```rust
impl Widget for Knob {
    fn access_node(&self) -> Option<AccessNode> {
        Some(AccessNode::new(AccessRole::Slider).range(self.value(), 0.0, 10.0).step(1.0).adjustable())
    }

    fn access_action(&self, _part: Option<u64>, action: &AccessAction) -> bool {
        match action {
            AccessAction::Increment => self.set(self.value() + 1.0),
            AccessAction::Decrement => self.set(self.value() - 1.0),
            AccessAction::SetNumber(to) => self.set(*to),
            _ => return false,
        }
        true
    }
    // base, layout, paint, ...
}
```

- Rows, tabs and the like that are drawn by one widget are parts of its node: `node.push_part(key, AccessNode::new(AccessRole::ListItem)..)`.
  The key comes back as `part` in `access_action`, and must stay with the row when others come and go.
- In tests, `AccessTree::of(&window, &text, size)` gives what would be told, without a screen: `find("Save")`, `all(AccessRole::Button)`,
  `perform(id, &AccessAction::Click)`. Print it for an outline.

## Building with AI tools

- **MCP server** (`packages/mcp`, `limitless-ui-mcp`): Claude Code, Cursor and others look up widgets, methods and examples in it, check
  `.lui` files and get a picture of them. See [its README](packages/mcp/README.md).

  ```sh
  cargo install limitless-ui-mcp
  claude mcp add limitless-ui -- limitless-ui-mcp
  ```

- **[llms.txt](llms.txt)**: where to find what, for tools that read files. **[llms-full.txt](llms-full.txt)** has it all: the
  [guide](packages/mcp/docs/guide.md), the `.lui` format and the public API.

The API reference and the examples are generated from the source. After a change to the public API, its documentation or a demo, write
them again, or a test fails:

```sh
UPDATE_AI_DOCS=1 cargo test -p limitless-ui-mcp --test generated
```

## CI

CI runs on our own **ci-runners** host machines (self-hosted runners), not GitHub-hosted runners.
The one exception is the Windows and macOS release builds, since our runners are Linux only.
Jobs use `runs-on: limitless-public`: the repo is public, and only the org's "Public" runner
group accepts public repos (the `limitless-runners` group does not), so it has one runner and
jobs run one at a time.

Builds are cached with `Swatinem/rust-cache`. A PR's cache is reused by later pushes to the
same PR, so its first run builds from scratch. Benchmarks share one cache
(`shared-key: bench`), filled by the nightly run on `master`, which every PR can read.

**Tests** (`.github/workflows/tests.yml`) run on every PR into `develop` or `master`:

- **Build tests**: compiles the tests once with `cargo nextest archive`.
- **Tests (shard 1–4)**: four runners each run a quarter of the prebuilt tests
  (`--partition count:N/4`). To change the count, edit `SHARDS` and the `shard` list.
- **Doc tests**, **Tests (feature png)**, **Build demos and benchmarks**: run in parallel.
- Tests draw text with the font in `tests/fonts/` (`LIMITLESS_UI_FONT` in the workflow), since the
  runners have none. Without any font, the tests that need one skip themselves.
- **Format** / **Clippy**: advisory only for now; they don't block the PR.
- **CI OK**: passes only if all required jobs pass. Make this the required check
  in branch protection.

**Benchmarks** are criterion benchmarks in `benches/`, one file per area: `rendering`,
`text`, `layout`, `widgets`. Run them locally with `cargo bench` (or `cargo bench --bench text`).
They use the font committed in `tests/fonts/`, so every machine measures the same glyphs.

- `.github/workflows/benchmarks.yml`: nightly on `master` (and on demand). Each benchmark
  file runs on its own runner; the results go to `dev/bench/` on the orphan branch
  **`bench-data`**, which has interactive charts (`dev/bench/index.html`) and a README with
  charts per area (`tools/bench/update_readme.py`). A run slower than 150% of the previous
  one posts an alert but doesn't fail.
- `.github/workflows/bench-pr.yml`: on every PR into `develop` or `master`, measures the base
  branch and the PR on the same runner and shows the difference in the job summary
  (`tools/bench/compare.py`). Advisory only; it never fails the PR.

To add a benchmark file: add `benches/<name>.rs` with a `[[bench]]` entry in `Cargo.toml`,
then add `<name>` to the `suite` list in both workflows.

## Releases

`.github/workflows/release.yml` builds the demo as ready-to-run binaries and publishes them as a
GitHub release, with a `SHA256SUMS` file, when a version tag is pushed. The tag must match
`version` in `Cargo.toml`:

```sh
git tag v0.1.0
git push origin v0.1.0
```

| File | Runs on |
|---|---|
| `limitless-ui-demo-<tag>-linux-x86_64.tar.gz` | glibc 2.28 or newer, Wayland or X11 |
| `limitless-ui-demo-<tag>-windows-x86_64.zip` | 64-bit Windows 10 and 11, nothing to install |
| `limitless-ui-demo-<tag>-macos-universal.zip` | macOS 11 or newer, Apple Silicon and Intel |
| `limitless-ui-demo-<tag>-android.apk` | Android 8 or newer, 64-bit ARM phones and x86_64 emulators |

- The release notes are `tools/release/notes.md` (how to run the demo) followed by GitHub's
  generated list of changes.
- A tag with a suffix (`v0.2.0-rc.1`) becomes a pre-release.
- Every desktop binary is started once on its platform before anything is published. The Android
  app is built and its signature checked, but not started: our runners have no emulator. Nothing
  is published unless all four pass.
- The Android app is signed with our own key, from the repository secrets
  `ANDROID_KEYSTORE_BASE64` (the keystore file, base64) and `ANDROID_KEYSTORE_PASSWORD`. Without
  them a tag fails. Keep a copy of the key: Android refuses an update signed with another one.
  Builds that aren't published use a debug key.
- A manual run (Actions tab), or a PR that changes the release setup, builds the same files as
  workflow artifacts without publishing.
- The binaries aren't signed with a paid certificate. Windows SmartScreen: **More info > Run
  anyway**. macOS: try to open it once, then **System Settings > Privacy & Security > Open Anyway**.

### crates.io

The library, the themes, the device preview, the DSL and the MCP server are published by hand, from the tagged commit:

```sh
cargo publish --workspace --dry-run   # packages and builds all of them, uploads nothing
cargo publish --workspace             # uploads them, dependencies first
```

- A published version is permanent: it can be yanked, but its number can't be used again.
- The packages in `packages/` name the `limitless-ui` version they need. When the version changes,
  change it in every `Cargo.toml` and in those dependency lines.

## Branches

- `develop` — day-to-day development. Work goes here.
- `master` — stable. Only merged into from `develop` when it's stable.
- `release/*` — releases (e.g. `release/0.1.0`), cut from `master`.

`develop` and `master` are protected: they change only through pull requests, and `CI OK` must
pass. `master` accepts PRs only from `develop` (the `from-develop` check,
`.github/workflows/pr-source.yml`). Start work with `tools/worktree.sh feature/<slug>`, which
makes a worktree off `origin/develop` next to this checkout.

## Roadmap

- [x] Keyboard input, focus, `TextBox` / `TextArea`
- [x] Text selection, clipboard (the system's), undo/redo
- [x] Word wrap, blinking caret, system clipboard built in on Linux and Windows
- [x] Alignment, expand/fill, fixed sizes in `Stack`
- [x] Images
- [x] Borders/strokes, shadows
- [x] Dirty-region redraw (only changed 32x32 tiles are repainted; `LIMITLESS_UI_FULL_REDRAW=1` turns it off)
- [x] GPU renderer (wgpu: Vulkan, Metal, DX12, OpenGL) behind the same `Canvas` API, picked in `run` (see Rendering)
- [x] Touch, and Android (see Android)
- [x] On-screen keyboard on Android
- [x] Pinch to zoom
- [x] Color emoji (Linux, macOS, Android; Windows is untested)
- [x] macOS: its keys, clipboard, emoji and trackpad gestures (see macOS)
- [ ] Input methods: show what is being composed (macOS), and support them on Linux and Windows
- [x] Device preview: the app on simulated phones and tablets, one or several side by side, and screenshots of all of them
- [ ] iOS: written, but never run (see iOS)
- [x] Shaping (rustybuzz) for complex scripts, right-to-left text and fonts for other scripts (see Text; only tried on Linux)
- [x] Accessibility tree (AccessKit): Linux, Windows, macOS, iOS (see Accessibility)
- [ ] Accessibility on Android; trying it with real screen readers
- [x] The DSL: interfaces in a text file, with hot reload (see Interfaces in a file)
- [x] An MCP server and AI-facing docs (`llms.txt`), so people can use AI tools to build with the library (see Building with AI tools)

## License

[LimitlessSoft Small Business License 1.1.0](LICENSE.md), based on PolyForm
Small Business 1.0.0. Free to use, modify and build products with (including
products you sell) in either case:

- **Open source projects:** the project's own source code is public, under a
  license approved by the Open Source Initiative. This holds for everyone who
  develops, uses or distributes the project, whatever the size of their company.
- **Small companies:** your company has **fewer than 10** people (employees +
  contractors) **and under USD 100,000** revenue in the prior tax year.
  Individuals and solo developers fall under this.

Anyone else needs a commercial license from
[LimitlessSoft](https://limitlesssoft.com).
