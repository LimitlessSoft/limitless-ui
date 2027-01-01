# Building with limitless-ui

A Rust GUI toolkit that draws every pixel itself. An app creates a window, creates widgets, adds them and handles events with
closures. There is no markup to compile, no state framework and no message loop to write.

## Rules that prevent most mistakes

1. `use limitless_ui::prelude::*;` brings in everything.
2. **Widgets are handles.** `clone()` gives another handle to the same widget, not a copy. Clone one to use it in a closure.
3. **Builder methods take `self`** and are for creation: `Button::new("Save").variant(ButtonVariant::Primary)`. To change a widget later
   there is a `set_...` method taking `&self`: `label.set_text("Saved")`.
4. Containers take widgets by reference: `stack.add(&button)`.
5. A window puts what is added to it at the top left. Add **one container** to it and everything else to that container.
6. Event handlers are set with `on_...(&self, closure)`, after creating the widget and not in the builder chain. The closure gets the
   widget: `button.on_click(|b| b.window().close())`. Setting a handler again replaces it.
7. Widgets live on the UI thread; they are not `Send`. Work on other threads reports back through `on_wake`.
8. There is nothing to call after a change: what handlers and timers change is drawn by itself.
9. Sizes are logical pixels as `f32`: `.spacing(8.0)`, not `.spacing(8)`.
10. Give what has only an icon a name, and fields too: `Button::from_icon(Icon::Close).accessible_name("Close")`. Screen readers say it.
11. Leave spacing, colors and fonts to the theme unless the design asks for something else.

## An app

```toml
[dependencies]
limitless-ui = "0.7"

# Without this, debug builds draw slowly.
[profile.dev]
opt-level = 1

[profile.dev.package."*"]
opt-level = 3
```

```rust,no_run
use limitless_ui::prelude::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    run(main_window(), &[]) // the GPU if there is one, else the CPU
}

fn main_window() -> Window {
    let window = Window::new("Tasks").size(420.0, 520.0);

    let page = Stack::vertical().padding(24.0).content_width(Sizing::Fill);
    page.add(&Label::heading("Tasks", 1));

    let input = TextBox::new().placeholder("What needs doing?");
    let tasks = Stack::vertical();
    let empty = Label::new("Nothing to do.").muted(true);

    // Handles into the closure.
    let (list, hint) = (tasks.clone(), empty.clone());
    input.on_submit(move |input| {
        let text = input.text();
        if text.trim().is_empty() {
            return;
        }
        list.add(&CheckBox::new(text.trim()));
        hint.set_visible(false);
        input.clear();
    });

    page.add(&input);
    page.add(&empty);
    page.add(&tasks);
    window.add(&page);
    window
}
```

## Layout

| Container | Places its children |
|---|---|
| `Stack::vertical()`, `Stack::horizontal()` | one after another |
| `Grid::new(columns)` | row by row; `add_span`, `column(i, GridTrack::..)` |
| `DockPanel` | `add_docked(&w, Dock::Top)` against an edge; plain `add` fills the rest |
| `Flow` | left to right, wrapping to the next line |
| `Panel` | at an x and y, with `add_at(&w, x, y)` |
| `ScrollView` | scrolls one child |
| `Card`, `GroupBox`, `Center`, `SplitPane`, `TabPanel`, `Accordion`, `Expander` | what their names say |

`width` and `height` take a `Sizing`: `Fit` (natural size), `Fill` (all the room) or `Fixed(px)`. On a `Stack`, `width` is its own size
and `content_width` that of its children, so a form whose fields fill it is `Stack::vertical().content_width(Sizing::Fill)`. To push things
apart in a toolbar, use `Stack::horizontal().justify(Justify::SpaceBetween)`; to give one child what is left, `stack.set_grow(&child, 1.0)`.

```rust
use limitless_ui::prelude::*;

fn editor_layout() -> DockPanel {
    let toolbar = Stack::horizontal().content_align(Align::Center);
    toolbar.add(&Button::new("Open"));
    toolbar.add(&Button::new("Save").variant(ButtonVariant::Primary));

    let files = ListView::new(["main.rs", "lib.rs"]).width(Sizing::Fixed(180.0));
    let text = TextArea::new().syntax(Syntax::rust()).line_numbers(true);

    let layout = DockPanel::new().resizable(true);
    layout.add_docked(&toolbar, Dock::Top);
    layout.add_docked(&files, Dock::Left);
    layout.add(&text);
    layout
}
```

## State

Keep the app's own data in `Rc<Cell<..>>` or `Rc<RefCell<..>>`, and write one function that puts it on screen. Don't hold a `borrow_mut()`
while calling into a widget: that may run one of your handlers, which would borrow it again.

```rust
use limitless_ui::prelude::*;
use std::{cell::Cell, rc::Rc};

fn counter() -> Stack {
    let count = Rc::new(Cell::new(0));
    let label = Label::new("0");

    let row = Stack::horizontal().content_align(Align::Center);
    for (name, step) in [("-", -1), ("+", 1)] {
        let button = Button::new(name);
        let (count, label) = (count.clone(), label.clone());
        button.on_click(move |_| {
            count.set(count.get() + step);
            label.set_text(count.get().to_string());
        });
        row.add(&button);
    }
    row.add(&label);
    row
}
```

## Dialogs, menus and messages

They need no place in a container: show them on a window.

```rust
use limitless_ui::prelude::*;

fn delete_button(name: &'static str) -> Button {
    let button = Button::new("Delete").variant(ButtonVariant::Danger);
    button.on_click(move |b| {
        let window = b.window();
        let dialog = Dialog::new("Delete file?").text("This can't be undone.").buttons(["Cancel", "Delete"]);
        dialog.on_result(move |_, clicked| {
            if clicked == Some(1) {
                Toast::new(format!("{name} is gone")).kind(ToastKind::Success).show(&window);
            }
        });
        dialog.show(&b.window());
    });
    Tooltip::attach(&button, "Delete this file");
    button
}
```

`show(window)` opens another window, `window.close()` closes one, and closing the main one ends the app.

## Time and threads

```rust
use limitless_ui::prelude::*;
use std::{sync::mpsc, thread, time::Duration};

fn download_button(status: &Label) -> Button {
    let button = Button::new("Download");
    let (send, receive) = mpsc::channel::<String>();

    // Runs on the UI thread whenever another one calls `wake`.
    let label = status.clone();
    let waker = on_wake(move || {
        while let Ok(text) = receive.try_recv() {
            label.set_text(text);
        }
    });

    button.on_click(move |_| {
        let (send, waker) = (send.clone(), waker.clone());
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(1)); // never on the UI thread
            let _ = send.send("Done".into());
            waker.wake();
        });
    });
    button
}
```

`every(period, f)` and `after(delay, f)` run on the UI thread and return a `Timer` to `stop()`.

## Looks

`set_theme(theme)` before or while running; `limitless-theme-light` and `limitless-themes` have more besides the built-in
`Theme::dark()`. `override_theme(|t| t.radius = 0.0)` changes part of whichever theme is set. In your own drawing take the colors from
`theme::current()`.

## A widget of your own

First see whether `Drawing::new(w, h, |canvas, area| ..)` or existing widgets in a function are enough. Otherwise: a handle around an
`Rc`, whose `layout` picks a size and remembers its place, and whose `paint` draws there.

```rust
use limitless_ui::prelude::*;
use std::{cell::Cell, rc::Rc};

#[derive(Clone)]
struct Dot(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    on: Cell<bool>,
}

impl Dot {
    fn new() -> Self {
        Dot(Rc::new(Inner { base: WidgetBase::default(), on: Cell::new(false) }))
    }
}

impl Widget for Dot {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let size = constraints.constrain(Size::new(24.0, 24.0));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let (rect, theme) = (self.rect(), theme::current());
        let hover = input.mouse.is_some_and(|p| rect.contains(p));
        let color = if self.0.on.get() || hover { theme.accent } else { theme.border };
        let center = Point::new(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        canvas.fill_circle(center, rect.w / 2.0, color);
    }

    fn click(&self, press: Point, release: Point, _out: &mut Vec<Action>) {
        if self.rect().contains(press) && self.rect().contains(release) {
            self.0.on.set(!self.0.on.get());
        }
    }
}
```

## Interfaces in a file

`limitless-dsl` reads interfaces from `.lui` files, in a small format with the same names as the Rust API, and loads them again while the
app runs. Use it when the interface should change without compiling, or to try out a design quickly; use Rust for everything else.
