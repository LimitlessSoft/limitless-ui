//! The text input examples: text boxes, text areas, number boxes, combo
//! boxes, autocomplete and code colors. One menu entry each, with a few
//! variants.

use limitless_ui::prelude::*;

use super::Variant;

/// `widget` with a label after it (the widgets line up on the left).
fn row(label: &str, widget: &dyn Widget) -> Stack {
    let row = Stack::horizontal().content_align(Align::Center);
    row.add(widget);
    row.add(&Label::new(label));
    row
}

// ---------------------------------------------------------------- Text boxes

pub const TEXT_BOXES: &[Variant] = &[
    ("Basics", text_box_basics),
    ("Password & filters", text_box_filters),
    ("Icons & affixes", text_box_affixes),
    ("Validation", text_box_validation),
];

fn text_box_basics(panel: &Panel) -> &'static str {
    let name = TextBox::new().placeholder("Your name");
    let hello = Label::new("Type your name above");
    let h = hello.clone();
    name.on_change(move |n| h.set_text(format!("Hello, {}!", n.text())));
    let centered = TextBox::new().align(Align::Center);
    centered.set_text("Centered");
    let right = TextBox::new().align(Align::End);
    right.set_text("Right-aligned");
    let read_only = TextBox::new().read_only(true);
    read_only.set_text("Read-only: select and copy me");
    let disabled = TextBox::new().enabled(false).placeholder("Disabled");
    let list = Stack::vertical();
    for w in [&name as &dyn Widget, &hello, &centered, &right, &read_only, &disabled] {
        list.add(w);
    }
    panel.add_at(&list, 16.0, 16.0);

    r#"let name = TextBox::new().placeholder("Your name");
name.on_change(move |n| hello.set_text(format!("Hello, {}!", n.text())));

// Where a short text sits in the box.
let centered = TextBox::new().align(Align::Center);
let right = TextBox::new().align(Align::End);

// Selectable and copyable, but not editable.
let read_only = TextBox::new().read_only(true);

// Faded, can't be focused or clicked.
let disabled = TextBox::new().enabled(false).placeholder("Disabled");"#
}

fn text_box_filters(panel: &Panel) -> &'static str {
    let password = TextBox::new().password(true).placeholder("Password");
    let strength = Label::new("Strength: -");
    let s = strength.clone();
    password.on_change(move |p| {
        let word = match p.text().chars().count() {
            0 => "-",
            1..=5 => "weak",
            6..=9 => "okay",
            _ => "strong",
        };
        s.set_text(format!("Strength: {word}"));
    });
    let pin = TextBox::new().digits_only().max_length(6).show_count(true).placeholder("6-digit PIN");
    let hex = TextBox::new().filter(|c| c.is_ascii_hexdigit()).max_length(6).prefix("#").placeholder("Hex color");
    let list = Stack::vertical();
    list.add(&row("Password", &password));
    list.add(&strength);
    list.add(&row("PIN", &pin));
    list.add(&row("Color", &hex));
    list.add(&Label::new("The eye button shows the password; copy and cut are off while hidden."));
    panel.add_at(&list, 16.0, 16.0);

    r##"// Dots instead of the text, and an eye button to show it.
let password = TextBox::new().password(true).placeholder("Password");

// Only digits can be typed or pasted; "3 / 6" shows under the box.
let pin = TextBox::new()
    .digits_only()
    .max_length(6)
    .show_count(true)
    .placeholder("6-digit PIN");

// Any rule for which characters are allowed.
let hex = TextBox::new()
    .filter(|c| c.is_ascii_hexdigit())
    .max_length(6)
    .prefix("#")
    .placeholder("Hex color");"##
}

fn text_box_affixes(panel: &Panel) -> &'static str {
    let search = TextBox::new().icon(Icon::Search).clearable(true).placeholder("Search, then press Enter").width(300.0);
    let status = Label::new("Nothing searched yet");
    let s = status.clone();
    search.on_submit(move |box_| s.set_text(format!("Searching for \"{}\"", box_.text())));
    let site = TextBox::new().prefix("https://").suffix(".com").width(300.0);
    site.set_text("example");
    let price = TextBox::new()
        .prefix("$")
        .suffix("USD")
        .align(Align::End)
        .filter(|c| c.is_ascii_digit() || c == '.')
        .width(300.0);
    price.set_text("19.99");
    let list = Stack::vertical();
    for w in [&search as &dyn Widget, &status, &site, &price] {
        list.add(w);
    }
    panel.add_at(&list, 16.0, 16.0);

    r#"// An icon on the left, a × that clears the text, Enter to submit.
let search = TextBox::new()
    .icon(Icon::Search)
    .clearable(true)
    .placeholder("Search, then press Enter")
    .width(300.0);
search.on_submit(move |b| status.set_text(format!("Searching for \"{}\"", b.text())));

// Fixed grey text before and after what is typed.
let site = TextBox::new().prefix("https://").suffix(".com").width(300.0);
let price = TextBox::new()
    .prefix("$")
    .suffix("USD")
    .align(Align::End)
    .filter(|c| c.is_ascii_digit() || c == '.')
    .width(300.0);"#
}

fn text_box_validation(panel: &Panel) -> &'static str {
    let email =
        TextBox::new()
            .placeholder("Email")
            .helper("We'll never share it.")
            .validator(|s| {
                if s.contains('@') && s.contains('.') {
                    Ok(())
                } else {
                    Err("Enter a valid email address".into())
                }
            })
            .width(300.0);
    let user = TextBox::new()
        .placeholder("Username")
        .max_length(16)
        .show_count(true)
        .validator(|s| match s {
            s if s.chars().count() < 3 => Err("At least 3 characters".into()),
            s if s.contains(' ') => Err("No spaces, please".into()),
            _ => Ok(()),
        })
        .width(300.0);
    let sign_up = Button::new("Sign up");
    let result = Label::new("");
    let (e, u, r) = (email.clone(), user.clone(), result.clone());
    let submit = move || {
        // `&` (not `&&`) so both boxes show their errors.
        if !(e.check() & u.check()) {
            r.set_text("Fix the errors above");
        } else if u.text() == "admin" {
            u.set_error(Some("That name is taken".into()));
            r.set_text("Pick another name");
        } else {
            r.set_text(format!("Welcome, {}!", u.text()));
        }
    };
    let go = submit.clone();
    sign_up.on_click(move |_| go());
    let go = submit.clone();
    user.on_submit(move |_| go());
    let list = Stack::vertical();
    for w in [&email as &dyn Widget, &user, &sign_up, &result] {
        list.add(w);
    }
    panel.add_at(&list, 16.0, 16.0);

    r#"// Checked after every edit and on losing focus; an error turns the
// frame red and replaces the helper text under the box.
let email = TextBox::new()
    .placeholder("Email")
    .helper("We'll never share it.")
    .validator(|s| {
        if s.contains('@') && s.contains('.') { Ok(()) } else { Err("Enter a valid email address".into()) }
    });
let user = TextBox::new()
    .placeholder("Username")
    .max_length(16)
    .show_count(true)
    .validator(|s| if s.chars().count() < 3 { Err("At least 3 characters".into()) } else { Ok(()) });

sign_up.on_click(move |_| {
    // check() runs the validator now and shows the result.
    if email.check() & user.check() {
        if user.text() == "admin" {
            // An error from elsewhere (say, the server).
            user.set_error(Some("That name is taken".into()));
        }
    }
});
// Enter in the box: on_submit runs only while the text is valid.
user.on_submit(move |_| sign_up_now());"#
}

// ---------------------------------------------------------------- Text areas

pub const TEXT_AREAS: &[Variant] = &[
    ("Code editor", text_area_editor),
    ("Notes", text_area_notes),
    ("Read-only log", text_area_log),
    ("Word wrap", text_area_wrap),
    ("Tabs & whitespace", text_area_tabs),
];

fn text_area_editor(panel: &Panel) -> &'static str {
    let editor = TextArea::new()
        .syntax(Syntax::rust())
        .line_numbers(true)
        .highlight_current_line(true)
        .auto_close(true)
        .width(560.0)
        .rows(14);
    editor.set_text(
        "fn main() {\n    let names = [\"Ada\", \"Grace\", \"Linus\"];\n    for name in names {\n        greet(name);\n    }\n}\n\nfn greet(name: &str) {\n    println!(\"Hello, {name}!\");\n}\n",
    );
    let status = Label::new("Ln 1, Col 1");
    let s = status.clone();
    editor.on_select(move |e| {
        let (line, col) = e.caret_position();
        let selected = e.selected_text().chars().count();
        let extra = if selected > 0 { format!(" ({selected} selected)") } else { String::new() };
        s.set_text(format!("Ln {line}, Col {col}{extra}"));
    });

    // Toolbar: undo/redo and find.
    let bar = Stack::horizontal().content_align(Align::Center);
    let undo = Button::new("").with_icon(Icon::ChevronLeft);
    let redo = Button::new("").with_icon(Icon::ChevronRight);
    Tooltip::attach(&undo, "Undo (Ctrl+Z)");
    Tooltip::attach(&redo, "Redo (Ctrl+Y)");
    let e = editor.clone();
    undo.on_click(move |_| {
        e.undo();
    });
    let e = editor.clone();
    redo.on_click(move |_| {
        e.redo();
    });
    let find = TextBox::new().placeholder("Find").width(160.0);
    let next = Button::new("Next");
    let (e, f) = (editor.clone(), find.clone());
    next.on_click(move |_| {
        if !e.find_next(&f.text(), false) {
            Toast::new(format!("No \"{}\" found", f.text())).kind(ToastKind::Warning).show(&e.window());
        }
    });
    for w in [&undo as &dyn Widget, &redo, &find, &next, &status] {
        bar.add(w);
    }
    let list = Stack::vertical();
    list.add(&bar);
    list.add(&editor);
    list.add(&Label::new("Try: Ctrl+arrows, Shift+select, Alt+Up/Down, Tab on lines, double/triple click."));
    panel.add_at(&list, 16.0, 16.0);

    r#"let editor = TextArea::new()
    .syntax(Syntax::rust())
    .line_numbers(true)
    .highlight_current_line(true)
    .auto_close(true) // (), [], {}, "" close themselves
    .width(560.0)
    .rows(14);
editor.set_text("fn main() {\n    ...\n}\n");

// Caret position for a status bar.
let status = Label::new("Ln 1, Col 1");
editor.on_select(move |e| {
    let (line, col) = e.caret_position();
    status.set_text(format!("Ln {line}, Col {col}"));
});

// Undo/redo and find from buttons (also Ctrl+Z / Ctrl+Y).
undo.on_click(move |_| { editor.undo(); });
next.on_click(move |_| { editor.find_next(&find.text(), false); });"#
}

fn text_area_notes(panel: &Panel) -> &'static str {
    const MAX: usize = 200;
    let notes = TextArea::new().placeholder("Write a note...").max_length(MAX).width(360.0).rows(6);
    let count = Label::new(format!("0 / {MAX}"));
    let c = count.clone();
    notes.on_change(move |n| c.set_text(format!("{} / {MAX}", n.text().chars().count())));
    let clear = Button::new("Clear");
    let n = notes.clone();
    clear.on_click(move |_| n.clear()); // undoable with Ctrl+Z
    let row = Stack::horizontal().content_align(Align::Center);
    row.add(&count);
    row.add(&clear);
    let list = Stack::vertical();
    list.add(&notes);
    list.add(&row);
    panel.add_at(&list, 16.0, 16.0);

    r#"const MAX: usize = 200;
let notes = TextArea::new()
    .placeholder("Write a note...")
    .max_length(MAX) // typing and pasting stop here
    .width(360.0)
    .rows(6);
let count = Label::new(format!("0 / {MAX}"));
notes.on_change(move |n| count.set_text(format!("{} / {MAX}", n.text().chars().count())));
let clear = Button::new("Clear");
clear.on_click(move |_| notes.clear()); // undoable with Ctrl+Z"#
}

fn text_area_log(panel: &Panel) -> &'static str {
    let log = TextArea::new().read_only(true).line_numbers(true).width(520.0).rows(8);
    log.set_text("[09:00:01] server started on :8080\n[09:00:02] connected to database\n[09:00:05] GET /health 200");
    log.scroll_to_end(); // then `append` keeps the newest line in view
    let add = Button::new("Add line");
    let l = log.clone();
    let n = std::cell::Cell::new(0);
    add.on_click(move |_| {
        n.set(n.get() + 1);
        l.append(&format!("\n[09:01:{:02}] GET /api/items?page={} 200", n.get(), n.get()));
    });
    let list = Stack::vertical();
    list.add(&log);
    list.add(&add);
    list.add(&Label::new("Select and Ctrl+C to copy; it can't be edited."));
    panel.add_at(&list, 16.0, 16.0);

    r#"// Selectable and copyable, but not editable by the user.
let log = TextArea::new().read_only(true).line_numbers(true).width(520.0).rows(8);
log.set_text("[09:00:01] server started on :8080\n...");
add.on_click(move |_| {
    // Keeps the newest line in view while the caret is at the end.
    log.append("\n[09:01:01] GET /api/items 200");
});"#
}

fn text_area_wrap(panel: &Panel) -> &'static str {
    let article = TextArea::new().word_wrap(true).width(420.0).rows(6);
    article.set_text(
        "Word wrap breaks long lines at the right edge of the area, between words where it can. \
         Up and Down move by rows on screen, Home and End still go to the ends of the whole line.\n\n\
         Turn wrapping off with the button below to scroll sideways instead.",
    );
    let wrap = Button::new("Word wrap").toggle(true);
    wrap.set_on(true);
    let a = article.clone();
    wrap.on_click(move |b| a.set_word_wrap(b.is_on()));

    let chat_log = TextArea::new().word_wrap(true).read_only(true).width(420.0).rows(4);
    chat_log.set_text("Ada: Ctrl+Enter sends; the box grows as you type.");
    let message =
        TextArea::new().word_wrap(true).auto_grow(1, 4).placeholder("Message (Ctrl+Enter to send)").width(420.0);
    let log = chat_log.clone();
    message.on_submit(move |m| {
        if !m.text().trim().is_empty() {
            log.append(&format!("\nYou: {}", m.text()));
            m.set_text("");
        }
    });
    let disabled = TextArea::new().enabled(false).rows(2).width(420.0);
    disabled.set_text("A disabled area: faded and out of reach.");
    let list = Stack::vertical();
    for w in [&article as &dyn Widget, &wrap, &chat_log, &message, &disabled] {
        list.add(w);
    }
    panel.add_at(&list, 16.0, 16.0);

    r#"// Long lines break at the edge instead of scrolling sideways.
let article = TextArea::new().word_wrap(true).width(420.0).rows(6);
wrap.on_click(move |b| article.set_word_wrap(b.is_on()));

// A chat input: one row, growing to four, Ctrl+Enter sends.
let message = TextArea::new()
    .word_wrap(true)
    .auto_grow(1, 4)
    .placeholder("Message (Ctrl+Enter to send)")
    .width(420.0);
message.on_submit(move |m| {
    chat_log.append(&format!("\nYou: {}", m.text()));
    m.set_text("");
});

let disabled = TextArea::new().enabled(false).rows(2);"#
}

fn text_area_tabs(panel: &Panel) -> &'static str {
    let editor = TextArea::new()
        .syntax(Syntax::go())
        .use_tabs(true)
        .tab_size(4)
        .show_whitespace(true)
        .line_numbers(true)
        .width(520.0)
        .rows(10);
    editor.set_text(
        "package main\n\nfunc main() {\n\tfor i := 0; i < 3; i++ {\n\t\tprintln(i)  // two spaces before this\n\t}\n}\n",
    );
    let list = Stack::vertical();
    list.add(&editor);
    list.add(&Label::new("Tab inserts a tab character; tabs line up every 4 spaces."));
    panel.add_at(&list, 16.0, 16.0);

    r#"// Indent with real tabs (Go style), and show spaces and tabs.
let editor = TextArea::new()
    .syntax(Syntax::go())
    .use_tabs(true)
    .tab_size(4) // a tab lines up at the next multiple of 4 spaces
    .show_whitespace(true)
    .line_numbers(true)
    .width(520.0)
    .rows(10);"#
}

// ---------------------------------------------------------------- Numbers

pub const NUMBERS: &[Variant] = &[("Basics", numbers), ("Formats", number_formats), ("Behavior", number_behavior)];

fn numbers(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    let slider = Slider::new(0.0, 100.0).step(5.0).value(40.0);
    let number = NumberBox::new().range(0.0, 100.0).step(5.0).value(40.0);
    let progress = ProgressBar::new().value(0.4);
    let (n, p) = (number.clone(), progress.clone());
    slider.on_change(move |_, v| {
        n.set_value(v);
        p.set_value(v as f32 / 100.0);
    });
    let s = slider.clone();
    number.on_change(move |_, v| s.set_value(v));
    for w in [&slider as &dyn Widget, &number, &progress, &ProgressBar::new().indeterminate(true)] {
        list.add(w);
    }
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
let slider = Slider::new(0.0, 100.0).step(5.0).value(40.0);
let number = NumberBox::new().range(0.0, 100.0).step(5.0).value(40.0);
let progress = ProgressBar::new().value(0.4);
let (n, p) = (number.clone(), progress.clone());
slider.on_change(move |_, v| {
    n.set_value(v);
    p.set_value(v as f32 / 100.0);
});
let s = slider.clone();
number.on_change(move |_, v| s.set_value(v));
for w in [&slider as &dyn Widget, &number, &progress, &ProgressBar::new().indeterminate(true)] {
    list.add(w);
}
panel.add_at(&list, 16.0, 16.0);"#
}

fn number_formats(panel: &Panel) -> &'static str {
    let price = NumberBox::new().prefix("$").decimals(2).step(0.25).thousands(true).value(1234.5).width(200.0);
    let weight = NumberBox::new()
        .suffix("kg")
        .decimals(1)
        .step(0.1)
        .range(0.0, 500.0)
        .value(72.5)
        .align(Align::End)
        .width(200.0);
    let percent = NumberBox::new().suffix("%").range(0.0, 100.0).value(50.0).width(200.0);
    let byte = NumberBox::new().hex(true).prefix("0x").range(0.0, 255.0).value(200.0).width(200.0);
    let decimal = Label::new("= 200");
    let d = decimal.clone();
    byte.on_change(move |_, v| d.set_text(format!("= {v}")));
    let list = Stack::vertical();
    list.add(&row("Price", &price));
    list.add(&row("Weight", &weight));
    list.add(&row("Percent", &percent));
    let hex_row = row("Byte (hex)", &byte);
    hex_row.add(&decimal);
    list.add(&hex_row);
    panel.add_at(&list, 16.0, 16.0);

    r#"// A currency sign before, commas between thousands: $1,234.50
let price = NumberBox::new().prefix("$").decimals(2).step(0.25).thousands(true).value(1234.5);

// A unit after, the number on the right.
let weight = NumberBox::new()
    .suffix("kg")
    .decimals(1)
    .step(0.1)
    .range(0.0, 500.0)
    .value(72.5)
    .align(Align::End);
let percent = NumberBox::new().suffix("%").range(0.0, 100.0).value(50.0);

// Shown and typed in hexadecimal: C8.
let byte = NumberBox::new().hex(true).prefix("0x").range(0.0, 255.0).value(200.0);
byte.on_change(move |_, v| decimal.set_text(format!("= {v}")));"#
}

fn number_behavior(panel: &Panel) -> &'static str {
    let hour = NumberBox::new().range(0.0, 23.0).wrap(true).value(23.0).width(160.0);
    let volume = NumberBox::new().range(0.0, 100.0).page_step(10.0).value(30.0).width(160.0);
    let snapped = NumberBox::new().range(0.0, 100.0).step(5.0).snap_to_step(true).value(25.0).width(160.0);
    let plain = NumberBox::new().show_buttons(false).value(7.0).width(160.0);
    let disabled = NumberBox::new().value(3.0).enabled(false).width(160.0);
    let list = Stack::vertical();
    list.add(&row("Hour (wraps)", &hour));
    list.add(&row("Volume", &volume));
    list.add(&row("Step 5 (snaps)", &snapped));
    list.add(&row("No buttons", &plain));
    list.add(&row("Disabled", &disabled));
    list.add(&Label::new("PageUp/PageDown or Shift+arrows move 10 steps; Ctrl+Home/End go to the ends."));
    panel.add_at(&list, 16.0, 16.0);

    r#"// Up from 23 goes to 0, down from 0 to 23.
let hour = NumberBox::new().range(0.0, 23.0).wrap(true).value(23.0);

// PageUp/PageDown and Shift+Up/Down/wheel move 10 steps.
let volume = NumberBox::new().range(0.0, 100.0).page_step(10.0).value(30.0);

// Typed 42 becomes 40.
let snapped = NumberBox::new().range(0.0, 100.0).step(5.0).snap_to_step(true);

// Keys and the wheel only.
let plain = NumberBox::new().show_buttons(false).value(7.0);

let disabled = NumberBox::new().value(3.0).enabled(false);"#
}

// ---------------------------------------------------------------- Combo boxes

pub const COMBO_BOXES: &[Variant] =
    &[("Basics", combo_basics), ("Search & groups", combo_search), ("Multi-select", combo_multi)];

fn combo_basics(panel: &Panel) -> &'static str {
    let size = ComboBox::new(["Small", "Medium", "Large", "Extra large (sold out)"])
        .placeholder("Pick a size")
        .clearable(true)
        .disabled_items([3])
        .width(240.0);
    let picked = Label::new("Nothing picked");
    let p = picked.clone();
    size.on_change(move |c| p.set_text(format!("Picked: {}", c.selected_text().unwrap_or("nothing".into()))));
    let mode = ComboBox::new(["Light", "Dark", "System"])
        .icons([Icon::Sun, Icon::Moon, Icon::Window])
        .selected(2)
        .width(240.0);
    let disabled = ComboBox::new(["Can't change me"]).selected(0).enabled(false).width(240.0);
    let list = Stack::vertical();
    for w in [&size as &dyn Widget, &picked, &mode, &disabled] {
        list.add(w);
    }
    list.add(&Label::new("Focus a box and type a letter to jump to an item."));
    panel.add_at(&list, 16.0, 16.0);

    r#"// A × to clear the choice; a greyed-out item that can't be picked.
let size = ComboBox::new(["Small", "Medium", "Large", "Extra large (sold out)"])
    .placeholder("Pick a size")
    .clearable(true)
    .disabled_items([3])
    .width(240.0);
size.on_change(move |c| picked.set_text(format!("Picked: {:?}", c.selected_text())));

let mode = ComboBox::new(["Light", "Dark", "System"])
    .icons([Icon::Sun, Icon::Moon, Icon::Window])
    .selected(2);

let disabled = ComboBox::new(["Can't change me"]).selected(0).enabled(false);"#
}

fn combo_search(panel: &Panel) -> &'static str {
    let food = ComboBox::new([
        "Apple", "Banana", "Cherry", "Mango", "Carrot", "Leek", "Potato", "Spinach", "Basil", "Mint", "Thyme",
    ])
    .group(0, "Fruit")
    .group(4, "Vegetables")
    .group(8, "Herbs")
    .searchable(true)
    .max_visible(8)
    .placeholder("Pick something to eat")
    .width(260.0);
    let list = Stack::vertical();
    list.add(&food);
    list.add(&Label::new("Open it and type: the list filters as you go (try \"an\")."));
    panel.add_at(&list, 16.0, 16.0);

    r#"let food = ComboBox::new([
    "Apple", "Banana", "Cherry", "Mango", "Carrot", "Leek", "Potato", "Spinach", "Basil", "Mint", "Thyme",
])
// Headers above items 0, 4 and 8.
.group(0, "Fruit")
.group(4, "Vegetables")
.group(8, "Herbs")
// Typing filters the open list; Backspace edits the search.
.searchable(true)
.max_visible(8)
.placeholder("Pick something to eat");"#
}

fn combo_multi(panel: &Panel) -> &'static str {
    let labels = ComboBox::new(["Bug", "Feature", "Docs", "Design", "Testing", "Performance", "Security"])
        .multi(true)
        .clearable(true)
        .placeholder("Add labels")
        .width(340.0);
    labels.set_selected_indices([0, 2]);
    let picked = Label::new("Labels: Bug, Docs");
    let p = picked.clone();
    labels.on_change(move |c| p.set_text(format!("Labels: {}", c.selected_texts().join(", "))));
    let countries = ComboBox::new([
        "Argentina",
        "Australia",
        "Brazil",
        "Canada",
        "Denmark",
        "France",
        "Germany",
        "India",
        "Japan",
        "Kenya",
        "Mexico",
        "Norway",
        "Serbia",
        "Spain",
        "Sweden",
    ])
    .multi(true)
    .searchable(true)
    .placeholder("Countries you visited")
    .width(340.0);
    let list = Stack::vertical();
    for w in [&labels as &dyn Widget, &picked, &countries] {
        list.add(w);
    }
    list.add(&Label::new("Click a chip's × to remove it, or Backspace for the last one."));
    panel.add_at(&list, 16.0, 16.0);

    r#"// Picking checks or unchecks an item and keeps the list open; the box
// shows the checked items as chips.
let labels = ComboBox::new(["Bug", "Feature", "Docs", "Design", "Testing", "Performance", "Security"])
    .multi(true)
    .clearable(true)
    .placeholder("Add labels")
    .width(340.0);
labels.set_selected_indices([0, 2]);
labels.on_change(move |c| picked.set_text(format!("Labels: {}", c.selected_texts().join(", "))));

// Multi-select with search.
let countries = ComboBox::new(["Argentina", "Australia", /* ... */ "Sweden"])
    .multi(true)
    .searchable(true)
    .placeholder("Countries you visited");"#
}

// ---------------------------------------------------------------- Autocomplete

pub const AUTOCOMPLETES: &[Variant] = &[
    ("Basic", autocomplete),
    ("Fuzzy", autocomplete_fuzzy),
    ("Custom source", autocomplete_source),
    ("Options", autocomplete_options),
];

fn autocomplete(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    let fruit = AutoComplete::new([
        "Apple",
        "Apricot",
        "Avocado",
        "Banana",
        "Blackberry",
        "Blueberry",
        "Cherry",
        "Coconut",
        "Grape",
        "Grapefruit",
        "Kiwi",
        "Lemon",
        "Lime",
        "Mango",
        "Orange",
        "Papaya",
        "Peach",
        "Pear",
        "Pineapple",
        "Plum",
        "Raspberry",
        "Strawberry",
        "Watermelon",
    ])
    .placeholder("Type a fruit");
    let status = Label::new("Nothing picked yet");
    let s = status.clone();
    fruit.on_pick(move |_, picked| s.set_text(format!("Picked {picked}")));
    list.add(&fruit);
    list.add(&status);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
let fruit = AutoComplete::new([
    "Apple", "Apricot", "Avocado", "Banana", "Blackberry", "Blueberry", "Cherry", "Coconut",
    "Grape", "Grapefruit", "Kiwi", "Lemon", "Lime", "Mango", "Orange", "Papaya", "Peach",
    "Pear", "Pineapple", "Plum", "Raspberry", "Strawberry", "Watermelon",
])
.placeholder("Type a fruit");
let status = Label::new("Nothing picked yet");
let s = status.clone();
fruit.on_pick(move |_, picked| s.set_text(format!("Picked {picked}")));
list.add(&fruit);
list.add(&status);
panel.add_at(&list, 16.0, 16.0);"#
}

fn autocomplete_fuzzy(panel: &Panel) -> &'static str {
    let commands = AutoComplete::new([
        "Open File",
        "Open Folder",
        "Open Recent",
        "Save",
        "Save As",
        "Save All",
        "Close Editor",
        "Close All",
        "Toggle Word Wrap",
        "Format Document",
        "Go to Line",
        "Find and Replace",
        "Select All",
    ])
    .match_mode(MatchMode::Fuzzy)
    .max_results(6)
    .inline_completion(true)
    .icon(Icon::Search)
    .placeholder("Command (try \"tww\" or \"sa\")")
    .width(320.0);
    let ran = Label::new("");
    let r = ran.clone();
    commands.on_pick(move |_, c| r.set_text(format!("Ran: {c}")));
    let list = Stack::vertical();
    list.add(&commands);
    list.add(&ran);
    list.add(&Label::new("The rest of the best match shows in grey; Right arrow or Tab takes it."));
    panel.add_at(&list, 16.0, 16.0);

    r#"// The typed letters in order, not necessarily together: "tww" finds
// "Toggle Word Wrap". Runs and word starts rank higher.
let commands = AutoComplete::new(["Open File", "Open Folder", /* ... */ "Select All"])
    .match_mode(MatchMode::Fuzzy)
    .max_results(6)
    .inline_completion(true) // the rest of the match in grey; Right takes it
    .icon(Icon::Search)
    .placeholder("Command");
commands.on_pick(move |_, c| ran.set_text(format!("Ran: {c}")));"#
}

fn autocomplete_source(panel: &Panel) -> &'static str {
    let email = AutoComplete::default()
        .source(|text| {
            let (name, domain) = text.split_once('@').unwrap_or((text, ""));
            if name.is_empty() {
                return Vec::new();
            }
            ["gmail.com", "outlook.com", "proton.me", "yahoo.com"]
                .iter()
                .filter(|d| d.starts_with(domain))
                .map(|d| format!("{name}@{d}"))
                .collect()
        })
        .match_mode(MatchMode::Prefix)
        .placeholder("Email address")
        .width(300.0);
    let search = AutoComplete::new(["Apple", "Apricot", "Banana", "Blueberry", "Cherry", "Grape", "Lemon"])
        .empty_text("No results")
        .icon(Icon::Search)
        .placeholder("Fruit, then Enter")
        .width(300.0);
    let status = Label::new("");
    let s = status.clone();
    search.on_submit(move |a| s.set_text(format!("Searched for \"{}\"", a.text())));
    let list = Stack::vertical();
    for w in [&email as &dyn Widget, &search, &status] {
        list.add(w);
    }
    panel.add_at(&list, 16.0, 16.0);

    r#"// Suggestions computed from the text (a database, a web API...).
let email = AutoComplete::default()
    .source(|text| {
        let (name, domain) = text.split_once('@').unwrap_or((text, ""));
        if name.is_empty() {
            return Vec::new();
        }
        ["gmail.com", "outlook.com", "proton.me", "yahoo.com"]
            .iter()
            .filter(|d| d.starts_with(domain))
            .map(|d| format!("{name}@{d}"))
            .collect()
    })
    .match_mode(MatchMode::Prefix) // colors the typed part
    .placeholder("Email address");

// Says so when nothing matches; Enter with the list closed submits.
let search = AutoComplete::new(["Apple", "Apricot", /* ... */ "Lemon"])
    .empty_text("No results")
    .icon(Icon::Search);
search.on_submit(move |a| status.set_text(format!("Searched for \"{}\"", a.text())));"#
}

fn autocomplete_options(panel: &Panel) -> &'static str {
    const LANGUAGES: [&str; 10] =
        ["C", "C#", "C++", "Go", "Java", "JavaScript", "Kotlin", "Python", "Rust", "TypeScript"];
    let prefix = AutoComplete::new(LANGUAGES)
        .match_mode(MatchMode::Prefix)
        .highlight_matches(false)
        .placeholder("Starts with...")
        .width(260.0);
    let case = AutoComplete::new(["README", "Readme.md", "readme.txt", "ReadMe"])
        .case_sensitive(true)
        .placeholder("Case matters (try \"Read\")")
        .width(260.0);
    let all = AutoComplete::new(LANGUAGES).min_chars(0).max_visible(5).placeholder("Click to see all").width(260.0);
    let list = Stack::vertical();
    list.add(&row("Prefix", &prefix));
    list.add(&row("Case-sensitive", &case));
    list.add(&row("Show all", &all));
    panel.add_at(&list, 16.0, 16.0);

    r#"// Only suggestions starting with the text, without colored matches.
let prefix = AutoComplete::new(LANGUAGES)
    .match_mode(MatchMode::Prefix)
    .highlight_matches(false);

// "Read" finds README? No: only Readme.md and ReadMe.
let case = AutoComplete::new(["README", "Readme.md", "readme.txt", "ReadMe"]).case_sensitive(true);

// min_chars(0): clicking the empty box lists everything, 5 rows at a time.
let all = AutoComplete::new(LANGUAGES).min_chars(0).max_visible(5);"#
}

// ---------------------------------------------------------------- Code colors

pub const CODE_COLORS: &[Variant] = &[
    ("Rust", colors_rust),
    ("C#", colors_csharp),
    ("JavaScript", colors_javascript),
    ("Python", colors_python),
    ("Go", colors_go),
    ("SQL", colors_sql),
    ("JSON", colors_json),
    ("TOML", colors_toml),
    ("Shell", colors_shell),
    ("Custom", colors_custom),
    ("By extension", colors_by_extension),
];

/// Adds a code editor showing `sample` in `syntax`'s colors.
fn show_code(panel: &Panel, syntax: Syntax, sample: &str) {
    let editor = TextArea::new().width(420.0).rows(7).syntax(syntax);
    editor.set_text(sample);
    panel.add_at(&editor, 16.0, 16.0);
}

fn colors_rust(panel: &Panel) -> &'static str {
    show_code(panel, Syntax::rust(), "// Rust\nfn main() {\n    let n: i32 = 42;\n    println!(\"{n}\");\n}");

    r##"let editor = TextArea::new().width(420.0).rows(7).syntax(Syntax::rust());
editor.set_text("// Rust\nfn main() {\n    let n: i32 = 42;\n    println!(\"{n}\");\n}");
panel.add_at(&editor, 16.0, 16.0);"##
}

fn colors_csharp(panel: &Panel) -> &'static str {
    show_code(
        panel,
        Syntax::csharp(),
        "// C#\npublic class Hello {\n    static void Main() {\n        Console.WriteLine(\"Hi\");\n    }\n}",
    );

    r##"let editor = TextArea::new().width(420.0).rows(7).syntax(Syntax::csharp());
editor.set_text("// C#\npublic class Hello {\n    static void Main() {\n        Console.WriteLine(\"Hi\");\n    }\n}");
panel.add_at(&editor, 16.0, 16.0);"##
}

fn colors_javascript(panel: &Panel) -> &'static str {
    show_code(
        panel,
        Syntax::javascript(),
        "/* JS */\nconst greet = (name) => {\n    return `Hello, ${name}`;\n};\nconsole.log(greet('world'), 3.14);",
    );

    r##"let editor = TextArea::new().width(420.0).rows(7).syntax(Syntax::javascript());
editor.set_text("/* JS */\nconst greet = (name) => {\n    return `Hello, ${name}`;\n};\nconsole.log(greet('world'), 3.14);");
panel.add_at(&editor, 16.0, 16.0);"##
}

fn colors_python(panel: &Panel) -> &'static str {
    show_code(
        panel,
        Syntax::python(),
        "# Python\ndef greet(name: str) -> None:\n    print(f\"Hello, {name}\")\n\ngreet('world')",
    );

    r##"let editor = TextArea::new().width(420.0).rows(7).syntax(Syntax::python());
editor.set_text("# Python\ndef greet(name: str) -> None:\n    print(f\"Hello, {name}\")\n\ngreet('world')");
panel.add_at(&editor, 16.0, 16.0);"##
}

fn colors_custom(panel: &Panel) -> &'static str {
    let lua = Syntax::new("Lua").keywords(&["local", "function", "end", "return"]).line_comment("--").string('"');
    show_code(panel, lua, "-- Lua\nlocal function greet(name)\n    return \"Hello, \" .. name\nend");

    r##"// Describe any other language:
let lua = Syntax::new("Lua")
    .keywords(&["local", "function", "end", "return"])
    .line_comment("--")
    .string('"');
let editor = TextArea::new().width(420.0).rows(7).syntax(lua);
editor.set_text("-- Lua\nlocal function greet(name)\n    return \"Hello, \" .. name\nend");
panel.add_at(&editor, 16.0, 16.0);

// Switch language at any time:
editor.set_syntax(Some(Syntax::rust()));"##
}

fn colors_go(panel: &Panel) -> &'static str {
    show_code(panel, Syntax::go(), "// Go\npackage main\n\nfunc main() {\n\tfmt.Println(\"hi\", 42)\n}");

    r##"let editor = TextArea::new().width(420.0).rows(7).syntax(Syntax::go());"##
}

fn colors_sql(panel: &Panel) -> &'static str {
    show_code(
        panel,
        Syntax::sql(),
        "-- SQL: keywords in any case\nSELECT name, count(*) AS n\nfrom users\nWHERE age > 30 and city = 'Oslo'\nGROUP BY name;",
    );

    r##"// Keywords match in any case (Syntax::ignore_case).
let editor = TextArea::new().width(420.0).rows(7).syntax(Syntax::sql());"##
}

fn colors_json(panel: &Panel) -> &'static str {
    show_code(
        panel,
        Syntax::json(),
        "{\n    \"name\": \"limitless\",\n    \"stars\": 1200,\n    \"public\": true,\n    \"license\": null\n}",
    );

    r##"let editor = TextArea::new().width(420.0).rows(7).syntax(Syntax::json());"##
}

fn colors_toml(panel: &Panel) -> &'static str {
    show_code(panel, Syntax::toml(), "# Cargo.toml\n[package]\nname = \"demo\"\nversion = \"0.1.0\"\npublish = false");

    r##"let editor = TextArea::new().width(420.0).rows(7).syntax(Syntax::toml());"##
}

fn colors_shell(panel: &Panel) -> &'static str {
    show_code(panel, Syntax::shell(), "#!/bin/sh\nfor f in *.txt; do\n    echo \"found $f\"\ndone\nexit 0");

    r##"let editor = TextArea::new().width(420.0).rows(7).syntax(Syntax::shell());"##
}

fn colors_by_extension(panel: &Panel) -> &'static str {
    const FILES: [(&str, &str); 4] = [
        ("main.rs", "fn main() {\n    println!(\"hi\");\n}"),
        ("app.py", "def main():\n    print('hi')"),
        ("query.sql", "select * from users;"),
        ("data.json", "{ \"ok\": true }"),
    ];
    let file = ComboBox::new(FILES.map(|(name, _)| name)).selected(0).width(200.0);
    let editor = TextArea::new().width(420.0).rows(7);
    let show = {
        let editor = editor.clone();
        move |i: usize| {
            let (name, text) = FILES[i];
            let ext = name.rsplit('.').next().unwrap_or("");
            editor.set_syntax(Syntax::for_extension(ext));
            editor.set_text(text);
        }
    };
    show(0);
    file.on_change(move |c| show(c.selected_index().unwrap_or(0)));
    let names = Syntax::presets().iter().map(|s| s.name().to_string()).collect::<Vec<_>>().join(", ");
    let list = Stack::vertical();
    list.add(&file);
    list.add(&editor);
    list.add(&Label::new(format!("Presets: {names}")));
    panel.add_at(&list, 16.0, 16.0);

    r##"// Pick the colors from a file name.
let ext = name.rsplit('.').next().unwrap_or("");
editor.set_syntax(Syntax::for_extension(ext)); // None: plain text
editor.set_text(text);

// Or by name: Syntax::by_name("python"); all of them: Syntax::presets()."##
}
