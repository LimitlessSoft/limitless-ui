# limitless-dsl

Interfaces for [limitless-ui](https://github.com/LimitlessSoft/limitless-ui) in a small text format
instead of Rust: loaded while the app runs, and again whenever the file changes.

```text
// ui/login.lui
Stack vertical spacing=8 padding=24 {
    Label "Sign in" heading=2
    TextBox #name placeholder="Your name"
    CheckBox "Remember me" checked=true
    Button "Sign in" variant=Primary on_click=sign_in
}
```

```rust,no_run
use limitless_dsl::Ui;
use limitless_ui::prelude::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let ui = Ui::load("ui/login.lui")?;     // or Ui::parse(include_str!("../ui/login.lui"))
    ui.on("sign_in", |ui| {
        println!("Hello {}", ui.get::<TextBox>("name")?.text());
        Ok(())
    });
    ui.watch();                             // hot reload, for development

    let window = Window::new("Sign in");
    window.add(&ui.root());                 // a widget like any other
    run(window, &[])
}
```

```sh
cargo run -p limitless-dsl --example login              # change examples/login.lui while it runs
cargo run -p limitless-dsl --example schema             # every widget
cargo run -p limitless-dsl --example schema -- Button   # everything about one; `json` for all as JSON
```

## The format

Widgets, properties and values are called what they are in Rust: `Button::new("Save").min_width(80.0)
.variant(ButtonVariant::Primary)` is `Button "Save" min_width=80 variant=Primary`. The file only says
what there is. It has no expressions, conditions or loops; those are in Rust.

```text
file       = { component | widget }
component  = "component" Name { name [ "=" value ] } "{" widget "}"
widget     = Name { kind | "#" id | value } { name "=" value | name | "#" id } [ "{" { widget | "$children" } "}" ]
value      = text | number | "true" | "false" | color | name | Name | list | call | "$" name
list       = "[" { value [ "," ] } "]"
call       = name "(" { value [ "," ] } ")"
```

- **Space** and line breaks mean nothing but "the next thing". `// comments` go to the end of the line.
- **Names** starting with a capital are widgets and components, others properties.
- **The kind** says how a widget is made, where Rust has several functions for it: `Stack horizontal`,
  `Label link "Help"`, `Badge count 3`, `Dialog confirm "Sure?" "This can't be undone."`.
- **Values without a name** are what Rust's function takes: `Slider 0 100`, `ComboBox ["One", "Two"]`.
  They come before the properties.
- **`#id`** names a widget for `ui.get`. Each id is there once.
- **Properties** are the builder methods, in any order. One that takes `true` or `false` can go without
  its value: `muted` is `muted=true`. One that takes several values gets a list: `min_sizes=[100, 200]`.
  Those that add something can be repeated: `slice=["Rent", 900] slice=["Food", 400]`.

### Values

| Type | Written |
|---|---|
| text | `"Hello"`, with `\n`, `\t`, `\"`, `\\`, `\u{2713}`; a `\` at the end of a line joins it with the next |
| number | `8`, `-0.5`, `1_000_000`; without a unit |
| `true`, `false` | |
| color | `#FF8800`, or with opacity `#FF880080` |
| enum | the name alone: `variant=Primary`, `dock=Left`, `with_icon=Search` |
| enum with values | `Fixed(240)`, `currency("$", 2)`, `last_days(7)`, `Between(1, 5)` |
| border | `true`, a width, `Solid(2)`, `Dashed(2)` or `Sides(left, top, right, bottom)`; a color can follow the numbers: `Dashed(2, #FF8800)` |
| shadow | `true` or `Raised`, `Floating`, or `Custom(right, down, blur, color)` |
| size (`Sizing`) | `Fit`, `Fill`, or a number |
| list | `[1, 2, 3]`; the commas can be left out |
| nothing | `None`, where Rust takes an `Option` |
| date, time | `"2026-12-31"`, `"14:30"` |
| duration | seconds: `delay=0.5` |
| file | `"logo.png"`, from the folder of the `.lui` file (of the app, for `Ui::parse`) |
| handler | the name given to `ui.on`: `on_click=save` |
| menu | the id of a `Menu`: `context_menu=more` |

### What goes in the braces

- Containers take any widgets. What Rust sets on the container for one child is a property of the child:

  | In | Properties |
  |---|---|
  | `Stack` | `grow` |
  | `Panel` | `at` |
  | `Grid` | `span`, `cell` |
  | `DockPanel` | `dock`, `dock_size`, `dock_min_size`, `dock_max_size`, `dock_fraction`, `dock_collapsed` |
  | `TabPanel` | `tab`, `tab_icon`, `tab_badge`, `tab_enabled`, `tab_closable` |
  | `Accordion` | `section`, `section_icon`, `section_subtitle`, `section_badge`, `section_open`, `section_enabled` |
  | `Card` | `card_footer`, `card_action` |

- `Center`, `ScrollView`, `GroupBox`, `Expander`, `AspectRatio` take one widget, `Splitter` two.
- Some take parts: `Menu { MenuItem "Copy" Separator MenuItem "More" { Menu { .. } } }`,
  `ListView { ListItem "One" }`, `TreeView { TreeItem "a" { TreeItem "b" } }`,
  `Chart { Series line "Sales" [1, 3, None, 4] }`, `ScatterChart { ScatterSeries "a" [[1, 2]] }`,
  `AvatarGroup { Avatar "Ada" }`, `MenuBar { Menu menu="File" { .. } }`, `SplitButton "Save" { Menu { .. } }`.

Every widget also takes `visible`, `tooltip="Text"`, `badge=3` (or a text), `context_menu`, and for screen readers `accessible_name` and
`accessible_description`. For more
than a text, put a `Tooltip` in it: `Button "Go" { Tooltip "Now" placement=Bottom }`.

### The top of the file

One widget: the root. Beside it, what shows over the window: `Menu`, `Dialog`, `Drawer`, `Popover` and
`Toast`. Rust shows those, by their id: `ui.get::<Dialog>("sure")?.show(&window)`.

### Components

A widget with parameters, to use again:

```text
component Field label hint="" {
    Stack vertical spacing=4 {
        Label $label muted
        TextBox #box placeholder=$hint
        $children
    }
}

Stack vertical {
    Field "Name" #name
    Field "Email" #mail hint="you@example.com" grow=1 {
        Label "We never share it."
    }
}
```

- Parameters are given in order without their names, or by name. One without a default is needed.
- `$children` is where the widgets in the braces of a use go.
- Ids in a component start with the id of its use: `ui.get::<TextBox>("mail.box")`. The id of the use
  (`mail`) is the component's outer widget.
- Other properties of a use (`grow` above) go to that outer widget and win over what it has.

## In Rust

| | |
|---|---|
| `Ui::load(path)`, `Ui::parse(source)` | Read a file or a text. |
| `Ui::load_with(registry, path)`, `Ui::parse_with(registry, source)` | The same with your own widgets. |
| `ui.root()` | The widget to put in a window or container. |
| `ui.get::<TextBox>("name")?` | The real widget with this id; everything its type can do works. |
| `ui.on("save", \|ui\| ..)` | What `on_click=save` does. Returns nothing or a `Result`, so `?` works; errors are printed. |
| `ui.on_event("pick", \|ui, event\| ..)` | The same with what happened: `event.widget::<ListView>()`, `event.id()`, `event.index(0)`, `.text(0)`, `.number(0)`, `.bool(0)`, `.get::<TreeId>(0)`. |
| `ui.on_load(\|ui\| ..)` | Runs now and after each reload: for table rows from a database, formats and the like. |
| `ui.watch()`, `ui.reload()?` | Load the file again when it changes, or now. |
| `ui.missing_handlers()` | Handlers in the file that the app has not given; also printed when it first shows. |
| `render_png(source, 800, 600, theme)`, `ui.render_png(..)` | A picture, without a window. |
| `schema()`, `.to_json()` | Every widget and property with type, default and documentation. |

**Hot reload** looks at the file about three times a second. If something is wrong with it, the
old widgets stay, and the problem is printed and shown over them. Handlers stay. Widgets that keep
their id and type keep what the user did: text, checks, selections, scrolling, focus; not passwords. If
the file changed that very property, the file wins. The widgets themselves are new ones, so `get` them
when you need them instead of keeping them.

**Errors** name every mistake with its place, and what may have been meant:

```text
Button has no property `varient`
 --> ui/login.lui:5:22
  |
5 |     Button "Sign in" varient=Primary
  |                      ^^^^^^^
  = did you mean `variant`?
```

**Your own widgets**, or more properties for existing ones, go into a `Registry`:

```rust
use limitless_dsl::{lui_enum, Registry, Ui};
use limitless_ui::prelude::*;

#[derive(Clone, Copy)]
enum Mood { Good, Bad }
lui_enum!(Mood { Good, Bad });

let mut registry = Registry::new();
registry
    .widget::<Label>("Greeting", "Says hello.")
    .new("name", |(name,): (String,)| Label::new(format!("Hello {name}")))
    .prop("mood", "Good", "How the day is.", |label, mood: Mood| match mood {
        Mood::Good => label,
        Mood::Bad => label.muted(true),
    });
registry.extend::<TextBox>("TextBox").flag("email", "Only an address.", |text_box| {
    text_box.validator(|text| if text.contains('@') { Ok(()) } else { Err("Not an address".into()) })
});
let ui = Ui::parse_with(registry, r#"Stack vertical { Greeting "Ada" mood=Bad TextBox email }"#)?;
# Ok::<(), limitless_dsl::Error>(())
```

`Def` has the rest: `named`, `wrap`, `children`, `one_child`, `parts`, `child`, `on`, `keep`. Implement
`FromValue` for types that are no enums.

## What is left to Rust

Give the widget an id and call these from `on_load`:

- **What takes a function:** `format` (sliders, progress, charts), `x_format`, `y_format`, `y2_format`,
  `TextBox` `filter` and `validator`, `AutoComplete` `source`, `Calendar` and `DatePicker` `disabled`,
  `Table` `cell_style`, `column_sort_fn` and `footer`, and the methods that start with `set_` for more
  of them, such as a table's `TableSource`.
- **Handlers that answer:** `on_rename` (`ListView`, `TreeView`), `on_edit` (`Table`), `on_close`
  (`TabPanel`), `can_drop` (`TreeView`).
- **What takes a widget or data made in Rust:** `initial_focus` (`Dialog`), `bitmap` (`Avatar`; `image`
  takes a file), `FormatRule::When` (`Table`), pictures from memory.
- **`Drawing`**, which is a function that draws. Register your own drawings with a `Registry`.
- **`Window` and `PowerWindow`:** put `ui.root()` in one. Themes are set in Rust too.

A test compares this package with the library: a new widget, builder method, event or icon must be
added here, or named with the reason why not.
