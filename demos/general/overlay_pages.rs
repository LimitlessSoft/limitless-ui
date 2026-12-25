//! The examples under "Overlays" in the menu: tooltips, menus and menu
//! bars, dialogs, toasts, popovers and drawers.

use std::time::Duration;

use limitless_ui::prelude::*;

use super::Variant;

pub const TOOLTIPS: &[Variant] =
    &[("Basics", super::tooltips), ("Placement", tooltip_placement), ("Options", tooltip_options)];

pub const MENUS: &[Variant] =
    &[("Basics", super::menus), ("Check & Radio", menu_checks), ("Menu Bar", menu_bar), ("Long Menu", menu_long)];

pub const DIALOGS: &[Variant] =
    &[("Basics", super::dialogs), ("Kinds", dialog_kinds), ("Prompt", dialog_prompt), ("Options", dialog_options)];

pub const TOASTS: &[Variant] =
    &[("Basics", super::toasts), ("Actions", toast_actions), ("Progress", toast_progress), ("Stack", toast_stack)];

pub const POPOVERS: &[Variant] = &[("Placement", popover_placement), ("Form", popover_form)];

pub const DRAWERS: &[Variant] = &[("Sides", drawer_sides), ("Settings", drawer_settings)];

// ---------------------------------------------------------------- Tooltips

fn tooltip_placement(panel: &Panel) -> &'static str {
    let row = Stack::horizontal().spacing(12.0);
    for (name, placement) in [
        ("Top", Placement::Top),
        ("Bottom", Placement::Bottom),
        ("Left", Placement::Left),
        ("Right", Placement::Right),
        ("Auto", Placement::Auto),
        ("Pointer", Placement::Pointer),
    ] {
        let button = Button::new(name);
        Tooltip::new(format!("Placed: {name}"))
            .placement(placement)
            .delay(Duration::from_millis(200))
            .attach_to(&button);
        row.add(&button);
    }
    panel.add_at(&row, 120.0, 80.0);

    r#"// Beside the widget, with an arrow pointing at it. Where a side has
// no room the tooltip flips to the other one.
let row = Stack::horizontal().spacing(12.0);
for (name, placement) in [
    ("Top", Placement::Top),
    ("Bottom", Placement::Bottom),
    ("Left", Placement::Left),
    ("Right", Placement::Right),
    ("Auto", Placement::Auto),       // whichever side has room
    ("Pointer", Placement::Pointer), // near the pointer (the default)
] {
    let button = Button::new(name);
    Tooltip::new(format!("Placed: {name}"))
        .placement(placement)
        .delay(Duration::from_millis(200))
        .attach_to(&button);
    row.add(&button);
}
panel.add_at(&row, 120.0, 80.0);"#
}

fn tooltip_options(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(16.0);
    let row = Stack::horizontal().spacing(12.0);

    let titled = Button::new("Title");
    Tooltip::new("Saves every open file to disk.")
        .title("Save all (Ctrl+Shift+S)")
        .placement(Placement::Bottom)
        .attach_to(&titled);
    row.add(&titled);

    let instant = Button::new("No delay");
    Tooltip::new("Shows at once").delay(Duration::ZERO).placement(Placement::Top).attach_to(&instant);
    row.add(&instant);

    let plain = Button::new("No arrow");
    Tooltip::new("Beside it, without an arrow").placement(Placement::Right).arrow(false).attach_to(&plain);
    row.add(&plain);

    let accent = Button::new("Accent");
    Tooltip::new("New! Try the command palette.").accent(true).placement(Placement::Bottom).attach_to(&accent);
    row.add(&accent);
    list.add(&row);

    let row = Stack::horizontal().spacing(12.0);
    let long = Button::new("Long text");
    Tooltip::new(
        "Long tooltips wrap at their max width instead of running across the window. \
         This one wraps at 200 pixels.",
    )
    .max_width(200.0)
    .placement(Placement::Bottom)
    .attach_to(&long);
    row.add(&long);

    let card = Stack::vertical().spacing(6.0);
    card.add(&ProgressBar::new().value(0.4).width(180.0));
    card.add(&Label::new("2 of 5 steps done").size(12.0));
    let rich = Button::new("Widget + title");
    Tooltip::widget(&card).title("Setup").placement(Placement::Right).attach_to(&rich);
    row.add(&rich);
    list.add(&row);
    list.add(&Label::new("Move along the buttons: once one tooltip shows, the next shows at once."));
    panel.add_at(&list, 16.0, 40.0);

    r#"let list = Stack::vertical().spacing(16.0);
let row = Stack::horizontal().spacing(12.0);

// A title line above the text.
let titled = Button::new("Title");
Tooltip::new("Saves every open file to disk.")
    .title("Save all (Ctrl+Shift+S)")
    .placement(Placement::Bottom)
    .attach_to(&titled);
row.add(&titled);

// Its own delay (the default is 600 ms).
let instant = Button::new("No delay");
Tooltip::new("Shows at once").delay(Duration::ZERO).placement(Placement::Top).attach_to(&instant);
row.add(&instant);

let plain = Button::new("No arrow");
Tooltip::new("Beside it, without an arrow").placement(Placement::Right).arrow(false).attach_to(&plain);
row.add(&plain);

// Drawn in the accent color, to stand out.
let accent = Button::new("Accent");
Tooltip::new("New! Try the command palette.").accent(true).placement(Placement::Bottom).attach_to(&accent);
row.add(&accent);
list.add(&row);

let row = Stack::horizontal().spacing(12.0);
let long = Button::new("Long text");
Tooltip::new(
    "Long tooltips wrap at their max width instead of running across the window. \
     This one wraps at 200 pixels.",
)
.max_width(200.0)
.placement(Placement::Bottom)
.attach_to(&long);
row.add(&long);

// Any widget, with the same options.
let card = Stack::vertical().spacing(6.0);
card.add(&ProgressBar::new().value(0.4).width(180.0));
card.add(&Label::new("2 of 5 steps done").size(12.0));
let rich = Button::new("Widget + title");
Tooltip::widget(&card).title("Setup").placement(Placement::Right).attach_to(&rich);
row.add(&rich);
list.add(&row);
list.add(&Label::new("Move along the buttons: once one tooltip shows, the next shows at once."));
panel.add_at(&list, 16.0, 40.0);"#
}

// ---------------------------------------------------------------- Menus

fn menu_checks(panel: &Panel) -> &'static str {
    let row = Stack::horizontal().spacing(12.0);
    let status = Label::new("Word wrap on, zoom 100%");
    let view = Button::new("View").with_icon(Icon::ChevronDown).icon_position(IconPosition::Right);
    let menu = Menu::new()
        .header("Editor")
        .item(MenuItem::new("&Word wrap").checked(true))
        .item(MenuItem::new("&Line numbers").checked(false))
        .separator()
        .header("Zoom")
        .item(MenuItem::new("75%").radio("zoom", false))
        .item(MenuItem::new("100%").radio("zoom", true))
        .item(MenuItem::new("150%").radio("zoom", false));
    let (m, s) = (menu.clone(), status.clone());
    let report = move || {
        let wrap = if m.is_checked(1) { "on" } else { "off" };
        let zoom = m.radio_selected("zoom").unwrap_or_default();
        s.set_text(format!("Word wrap {wrap}, zoom {zoom}"));
    };
    for i in [1, 2, 5, 6, 7] {
        menu.set_on_click(i, report.clone());
    }
    view.on_click(move |b| menu.open_below(b));
    row.add(&view);
    row.add(&status);
    panel.add_at(&row, 16.0, 16.0);

    r#"// Check items flip when picked; radio items of one group turn each
// other off. Headers label groups of items.
let row = Stack::horizontal().spacing(12.0);
let status = Label::new("Word wrap on, zoom 100%");
let view = Button::new("View").with_icon(Icon::ChevronDown).icon_position(IconPosition::Right);
let menu = Menu::new()
    .header("Editor")
    .item(MenuItem::new("&Word wrap").checked(true))
    .item(MenuItem::new("&Line numbers").checked(false))
    .separator()
    .header("Zoom")
    .item(MenuItem::new("75%").radio("zoom", false))
    .item(MenuItem::new("100%").radio("zoom", true))
    .item(MenuItem::new("150%").radio("zoom", false));
let (m, s) = (menu.clone(), status.clone());
let report = move || {
    let wrap = if m.is_checked(1) { "on" } else { "off" };
    let zoom = m.radio_selected("zoom").unwrap_or_default();
    s.set_text(format!("Word wrap {wrap}, zoom {zoom}"));
};
for i in [1, 2, 5, 6, 7] {
    menu.set_on_click(i, report.clone());
}
view.on_click(move |b| menu.open_below(b));
row.add(&view);
row.add(&status);
panel.add_at(&row, 16.0, 16.0);"#
}

fn menu_bar(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(12.0);
    let status = Label::new("Pick something");
    let said = |text: &'static str| {
        let s = status.clone();
        move || s.set_text(format!("Picked: {text}"))
    };
    let recent = Menu::new()
        .item(MenuItem::new("main.rs").on_click(said("main.rs")))
        .item(MenuItem::new("lib.rs").on_click(said("lib.rs")));
    let bar = MenuBar::new()
        .menu(
            "&File",
            Menu::new()
                .item(MenuItem::new("&New").icon(Icon::Plus).shortcut("Ctrl+N").on_click(said("New")))
                .item(MenuItem::new("&Open...").shortcut("Ctrl+O").on_click(said("Open")))
                .item(MenuItem::new("Open &Recent").submenu(recent))
                .separator()
                .item(MenuItem::new("E&xit").on_click(said("Exit"))),
        )
        .menu(
            "&Edit",
            Menu::new()
                .item(MenuItem::new("&Undo").shortcut("Ctrl+Z").on_click(said("Undo")))
                .item(MenuItem::new("&Redo").shortcut("Ctrl+Y").enabled(false))
                .separator()
                .item(MenuItem::new("&Copy").icon(Icon::Copy).shortcut("Ctrl+C").on_click(said("Copy")))
                .item(MenuItem::new("&Delete").danger(true).on_click(said("Delete"))),
        )
        .menu(
            "&Help",
            Menu::new()
                .item(
                    MenuItem::new("&Documentation")
                        .description("Guides and the API reference")
                        .on_click(said("Documentation")),
                )
                .item(MenuItem::new("&About").description("Version 0.1").on_click(said("About"))),
        );
    list.add(&bar);
    list.add(&status);
    list.add(&Label::new(
        "Click a title, then move along the bar or use Left/Right. With the bar focused (Tab), \
         type a letter: F, E or H.",
    ));
    panel.add_at(&list, 16.0, 16.0);

    r#"// "&" marks a mnemonic: underlined, and typing it picks the item.
let list = Stack::vertical().spacing(12.0);
let status = Label::new("Pick something");
let said = |text: &'static str| {
    let s = status.clone();
    move || s.set_text(format!("Picked: {text}"))
};
let recent = Menu::new()
    .item(MenuItem::new("main.rs").on_click(said("main.rs")))
    .item(MenuItem::new("lib.rs").on_click(said("lib.rs")));
let bar = MenuBar::new()
    .menu(
        "&File",
        Menu::new()
            .item(MenuItem::new("&New").icon(Icon::Plus).shortcut("Ctrl+N").on_click(said("New")))
            .item(MenuItem::new("&Open...").shortcut("Ctrl+O").on_click(said("Open")))
            .item(MenuItem::new("Open &Recent").submenu(recent))
            .separator()
            .item(MenuItem::new("E&xit").on_click(said("Exit"))),
    )
    .menu(
        "&Edit",
        Menu::new()
            .item(MenuItem::new("&Undo").shortcut("Ctrl+Z").on_click(said("Undo")))
            .item(MenuItem::new("&Redo").shortcut("Ctrl+Y").enabled(false))
            .separator()
            .item(MenuItem::new("&Copy").icon(Icon::Copy).shortcut("Ctrl+C").on_click(said("Copy")))
            .item(MenuItem::new("&Delete").danger(true).on_click(said("Delete"))),
    )
    .menu(
        "&Help",
        Menu::new()
            .item(
                MenuItem::new("&Documentation")
                    .description("Guides and the API reference")
                    .on_click(said("Documentation")),
            )
            .item(MenuItem::new("&About").description("Version 0.1").on_click(said("About"))),
    );
list.add(&bar);
list.add(&status);
panel.add_at(&list, 16.0, 16.0);"#
}

fn menu_long(panel: &Panel) -> &'static str {
    let row = Stack::horizontal().spacing(12.0);
    let picked = Label::new("");
    let fonts = Menu::new().max_height(240.0).min_width(200.0);
    for name in [
        "Arial",
        "Baskerville",
        "Calibri",
        "Cambria",
        "Candara",
        "Consolas",
        "Courier",
        "DejaVu Sans",
        "Fira Code",
        "Futura",
        "Garamond",
        "Georgia",
        "Helvetica",
        "Inter",
        "JetBrains Mono",
        "Lato",
        "Menlo",
        "Merriweather",
        "Noto Sans",
        "Open Sans",
        "Palatino",
        "Roboto",
        "Segoe UI",
        "Tahoma",
        "Times",
        "Ubuntu",
        "Verdana",
    ] {
        let p = picked.clone();
        fonts.add_item(MenuItem::new(name).on_click(move || p.set_text(name)));
    }
    let open = Button::new("Font");
    open.on_click(move |b| fonts.open_below(b));
    row.add(&open);
    row.add(&picked);
    panel.add_at(&row, 16.0, 16.0);
    panel.add_at(&Label::new("Scroll with the wheel, or type a letter to jump (G, then G again)."), 16.0, 60.0);

    r#"// Taller than max_height: the items scroll (wheel or arrow keys).
// Typing a letter jumps to the next item starting with it.
let row = Stack::horizontal().spacing(12.0);
let picked = Label::new("");
let fonts = Menu::new().max_height(240.0).min_width(200.0);
for name in ["Arial", "Baskerville", "Calibri", /* ... */ "Verdana"] {
    let p = picked.clone();
    fonts.add_item(MenuItem::new(name).on_click(move || p.set_text(name)));
}
let open = Button::new("Font");
open.on_click(move |b| fonts.open_below(b));
row.add(&open);
row.add(&picked);
panel.add_at(&row, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Dialogs

fn dialog_kinds(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(12.0);
    let row = Stack::horizontal();
    let status = Label::new("");
    let info = Button::new("Info");
    info.on_click(|b| Dialog::info("Did you know?", "You can drag tabs between panels.").show(&b.window()));
    row.add(&info);
    let success = Button::new("Success");
    success.on_click(|b| Dialog::success("Exported", "Saved report.pdf to Documents.").show(&b.window()));
    row.add(&success);
    let warning = Button::new("Warning");
    warning.on_click(|b| Dialog::warning("Low disk space", "Only 2 GB left on the system drive.").show(&b.window()));
    row.add(&warning);
    let error = Button::new("Error");
    error.on_click(|b| {
        Dialog::error("Could not connect", "The server did not answer. Check your network and try again.")
            .show(&b.window())
    });
    row.add(&error);
    let confirm = Button::new("Confirm");
    let s = status.clone();
    confirm.on_click(move |b| {
        let dialog = Dialog::confirm("Discard changes?", "Your edits to notes.txt will be lost.")
            .buttons(["Keep editing", "Discard"])
            .danger_button(1);
        let s = s.clone();
        dialog.on_result(move |_, r| s.set_text(if r == Some(1) { "Discarded" } else { "Kept" }));
        dialog.show(&b.window());
    });
    row.add(&confirm);
    list.add(&row);
    list.add(&status);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(12.0);
let row = Stack::horizontal();
let status = Label::new("");
let info = Button::new("Info");
info.on_click(|b| Dialog::info("Did you know?", "You can drag tabs between panels.").show(&b.window()));
row.add(&info);
let success = Button::new("Success");
success.on_click(|b| Dialog::success("Exported", "Saved report.pdf to Documents.").show(&b.window()));
row.add(&success);
let warning = Button::new("Warning");
warning.on_click(|b| {
    Dialog::warning("Low disk space", "Only 2 GB left on the system drive.").show(&b.window())
});
row.add(&warning);
let error = Button::new("Error");
error.on_click(|b| {
    Dialog::error("Could not connect", "The server did not answer. Check your network and try again.")
        .show(&b.window())
});
row.add(&error);
// Cancel (also Escape) and OK; here with its own labels and a red button.
let confirm = Button::new("Confirm");
let s = status.clone();
confirm.on_click(move |b| {
    let dialog = Dialog::confirm("Discard changes?", "Your edits to notes.txt will be lost.")
        .buttons(["Keep editing", "Discard"])
        .danger_button(1);
    let s = s.clone();
    dialog.on_result(move |_, r| s.set_text(if r == Some(1) { "Discarded" } else { "Kept" }));
    dialog.show(&b.window());
});
row.add(&confirm);
list.add(&row);
list.add(&status);
panel.add_at(&list, 16.0, 16.0);"#
}

fn dialog_prompt(panel: &Panel) -> &'static str {
    let row = Stack::horizontal().spacing(12.0);
    let name = Label::new("notes.txt");
    let rename = Button::new("Rename...");
    let n = name.clone();
    rename.on_click(move |b| {
        let dialog = Dialog::prompt("Rename file", "New name:");
        if let Some(input) = dialog.input() {
            input.set_text(n.text());
            input.select_all();
        }
        let n = n.clone();
        dialog.on_input(move |text| {
            if let Some(text) = text.filter(|t| !t.trim().is_empty()) {
                n.set_text(text);
            }
        });
        dialog.show(&b.window());
    });
    row.add(&rename);
    row.add(&name);
    panel.add_at(&row, 16.0, 16.0);

    r#"// The text box has focus; Enter is OK, Escape cancels.
let row = Stack::horizontal().spacing(12.0);
let name = Label::new("notes.txt");
let rename = Button::new("Rename...");
let n = name.clone();
rename.on_click(move |b| {
    let dialog = Dialog::prompt("Rename file", "New name:");
    if let Some(input) = dialog.input() {
        input.set_text(n.text());
        input.select_all();
    }
    let n = n.clone();
    dialog.on_input(move |text| {
        // `None` when cancelled.
        if let Some(text) = text.filter(|t| !t.trim().is_empty()) {
            n.set_text(text);
        }
    });
    dialog.show(&b.window());
});
row.add(&rename);
row.add(&name);
panel.add_at(&row, 16.0, 16.0);"#
}

fn dialog_options(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(12.0);
    let row = Stack::horizontal();
    for (name, size) in [
        ("Small", DialogSize::Small),
        ("Medium", DialogSize::Medium),
        ("Large", DialogSize::Large),
        ("Full", DialogSize::Full),
    ] {
        let button = Button::new(name);
        button.on_click(move |b| {
            Dialog::new(format!("{name} dialog"))
                .text("Its width comes from its size; the text wraps to fit.")
                .size(size)
                .close_button(true)
                .close_on_backdrop(true)
                .show(&b.window())
        });
        row.add(&button);
    }
    list.add(&row);

    let row = Stack::horizontal();
    let locked = Button::new("Must choose");
    locked.on_click(|b| {
        Dialog::new("Accept the terms?")
            .text("Escape and the backdrop do nothing: pick a button.")
            .buttons(["Decline", "Accept"])
            .dismissable(false)
            .show(&b.window())
    });
    row.add(&locked);
    let form = Button::new("Custom content");
    form.on_click(|b| {
        let body = Stack::vertical().spacing(8.0);
        body.add(&Label::new("Name"));
        let name = TextBox::new().placeholder("Ada Lovelace");
        body.add(&name);
        body.add(&CheckBox::new("Subscribe to the newsletter"));
        Dialog::new("New contact")
            .kind(DialogKind::Plain)
            .content(&body)
            .buttons(["Cancel", "Save"])
            .cancel_button(0)
            .button_align(Align::Center)
            .initial_focus(&name)
            .close_button(true)
            .show(&b.window())
    });
    row.add(&form);
    let clear = Button::new("No backdrop");
    clear.on_click(|b| Dialog::info("Light", "The window stays bright behind it.").backdrop(false).show(&b.window()));
    row.add(&clear);
    list.add(&row);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(12.0);
let row = Stack::horizontal();
for (name, size) in [
    ("Small", DialogSize::Small),
    ("Medium", DialogSize::Medium),
    ("Large", DialogSize::Large),
    ("Full", DialogSize::Full),
] {
    let button = Button::new(name);
    button.on_click(move |b| {
        Dialog::new(format!("{name} dialog"))
            .text("Its width comes from its size; the text wraps to fit.")
            .size(size)
            .close_button(true)      // an X in the corner
            .close_on_backdrop(true) // a click outside closes it
            .show(&b.window())
    });
    row.add(&button);
}
list.add(&row);

let row = Stack::horizontal();
let locked = Button::new("Must choose");
locked.on_click(|b| {
    Dialog::new("Accept the terms?")
        .text("Escape and the backdrop do nothing: pick a button.")
        .buttons(["Decline", "Accept"])
        .dismissable(false)
        .show(&b.window())
});
row.add(&locked);
let form = Button::new("Custom content");
form.on_click(|b| {
    let body = Stack::vertical().spacing(8.0);
    body.add(&Label::new("Name"));
    let name = TextBox::new().placeholder("Ada Lovelace");
    body.add(&name);
    body.add(&CheckBox::new("Subscribe to the newsletter"));
    Dialog::new("New contact")
        .kind(DialogKind::Plain)
        .content(&body)
        .buttons(["Cancel", "Save"])
        .cancel_button(0)
        .button_align(Align::Center)
        .initial_focus(&name)
        .close_button(true)
        .show(&b.window())
});
row.add(&form);
let clear = Button::new("No backdrop");
clear.on_click(|b| Dialog::info("Light", "The window stays bright behind it.").backdrop(false).show(&b.window()));
row.add(&clear);
list.add(&row);
panel.add_at(&list, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Toasts

fn toast_actions(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(12.0);
    let row = Stack::horizontal();
    let items = Label::new("3 messages");
    let count = std::rc::Rc::new(std::cell::Cell::new(3));
    let delete = Button::new("Delete a message");
    let (c, l) = (count.clone(), items.clone());
    delete.on_click(move |b| {
        if c.get() == 0 {
            return;
        }
        c.set(c.get() - 1);
        l.set_text(format!("{} messages", c.get()));
        let (c, l) = (c.clone(), l.clone());
        Toast::new("Message deleted")
            .action("Undo", move || {
                c.set(c.get() + 1);
                l.set_text(format!("{} messages", c.get()));
            })
            .show(&b.window());
    });
    row.add(&delete);
    row.add(&items);
    list.add(&row);

    let row = Stack::horizontal();
    let titled = Button::new("Title + icon");
    titled.on_click(|b| {
        Toast::new("Your changes are live for everyone.")
            .title("Published")
            .kind(ToastKind::Success)
            .icon(true)
            .show(&b.window());
    });
    row.add(&titled);
    let sticky = Button::new("Persistent");
    sticky.on_click(|b| {
        Toast::new("Stays until you close it.")
            .kind(ToastKind::Warning)
            .icon(true)
            .persistent(true)
            .closable(true)
            .dismiss_on_click(false)
            .show(&b.window());
    });
    row.add(&sticky);
    list.add(&row);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(12.0);
let row = Stack::horizontal();
let items = Label::new("3 messages");
let count = Rc::new(Cell::new(3));
let delete = Button::new("Delete a message");
let (c, l) = (count.clone(), items.clone());
delete.on_click(move |b| {
    if c.get() == 0 {
        return;
    }
    c.set(c.get() - 1);
    l.set_text(format!("{} messages", c.get()));
    let (c, l) = (c.clone(), l.clone());
    // Clicking "Undo" runs this and dismisses the toast.
    Toast::new("Message deleted")
        .action("Undo", move || {
            c.set(c.get() + 1);
            l.set_text(format!("{} messages", c.get()));
        })
        .show(&b.window());
});
row.add(&delete);
row.add(&items);
list.add(&row);

let row = Stack::horizontal();
let titled = Button::new("Title + icon");
titled.on_click(|b| {
    Toast::new("Your changes are live for everyone.")
        .title("Published")
        .kind(ToastKind::Success)
        .icon(true)
        .show(&b.window());
});
row.add(&titled);
let sticky = Button::new("Persistent");
sticky.on_click(|b| {
    Toast::new("Stays until you close it.")
        .kind(ToastKind::Warning)
        .icon(true)
        .persistent(true)
        .closable(true)
        .dismiss_on_click(false)
        .show(&b.window());
});
row.add(&sticky);
list.add(&row);
panel.add_at(&list, 16.0, 16.0);"#
}

fn toast_progress(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(12.0);
    let row = Stack::horizontal();
    let countdown = Button::new("Countdown");
    countdown.on_click(|b| {
        Toast::new("Hover me to pause the countdown.")
            .duration(Duration::from_secs(6))
            .progress_bar(true)
            .closable(true)
            .show(&b.window());
    });
    row.add(&countdown);
    let upload = Button::new("Upload");
    upload.on_click(|b| {
        let toast = Toast::new("Uploading report.pdf...")
            .kind(ToastKind::Loading)
            .id("upload")
            .progress_bar(true)
            .show(&b.window());
        after(Duration::from_secs(3), move || {
            toast.set_text("Uploaded report.pdf");
            toast.set_kind(ToastKind::Success);
        });
    });
    row.add(&upload);
    list.add(&row);
    list.add(&Label::new("Upload shows a spinner, then turns into a success toast that counts down."));
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(12.0);
let row = Stack::horizontal();
// The bar shrinks as time runs out; the pointer over it pauses it.
let countdown = Button::new("Countdown");
countdown.on_click(|b| {
    Toast::new("Hover me to pause the countdown.")
        .duration(Duration::from_secs(6))
        .progress_bar(true)
        .closable(true)
        .show(&b.window());
});
row.add(&countdown);
// Loading toasts stay (with a spinner) until their kind changes.
let upload = Button::new("Upload");
upload.on_click(|b| {
    let toast = Toast::new("Uploading report.pdf...")
        .kind(ToastKind::Loading)
        .id("upload") // clicking again replaces it instead of adding one
        .progress_bar(true)
        .show(&b.window());
    after(Duration::from_secs(3), move || {
        toast.set_text("Uploaded report.pdf");
        toast.set_kind(ToastKind::Success); // now it counts down
    });
});
row.add(&upload);
list.add(&row);
panel.add_at(&list, 16.0, 16.0);"#
}

fn toast_stack(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(12.0);
    let row = Stack::horizontal();
    let limit = ComboBox::new(["No limit", "At most 3", "At most 1"]).selected(1);
    let n = std::rc::Rc::new(std::cell::Cell::new(0));
    let spam = Button::new("Add a toast");
    let (l, n2) = (limit.clone(), n.clone());
    spam.on_click(move |b| {
        let window = b.window();
        let max = match l.selected_index() {
            Some(1) => Some(3),
            Some(2) => Some(1),
            _ => None,
        };
        Toast::set_max_visible(&window, max);
        n2.set(n2.get() + 1);
        Toast::new(format!("Toast number {}", n2.get())).position(ToastPosition::TopRight).show(&window);
    });
    row.add(&spam);
    let counter = Button::new("Update by id");
    let clicks = std::rc::Rc::new(std::cell::Cell::new(0));
    counter.on_click(move |b| {
        clicks.set(clicks.get() + 1);
        Toast::new(format!("Clicked {} times", clicks.get()))
            .id("clicks")
            .position(ToastPosition::BottomCenter)
            .show(&b.window());
    });
    row.add(&counter);
    let clear = Button::new("Dismiss all");
    clear.on_click(|b| Toast::dismiss_all(&b.window()));
    row.add(&clear);
    list.add(&row);
    list.add(&limit);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(12.0);
let row = Stack::horizontal();
let limit = ComboBox::new(["No limit", "At most 3", "At most 1"]).selected(1);
let n = Rc::new(Cell::new(0));
let spam = Button::new("Add a toast");
let (l, n2) = (limit.clone(), n.clone());
spam.on_click(move |b| {
    let window = b.window();
    let max = match l.selected_index() {
        Some(1) => Some(3),
        Some(2) => Some(1),
        _ => None,
    };
    // Older toasts beyond the limit fade out.
    Toast::set_max_visible(&window, max);
    n2.set(n2.get() + 1);
    Toast::new(format!("Toast number {}", n2.get())).position(ToastPosition::TopRight).show(&window);
});
row.add(&spam);
// The same id replaces the toast in place instead of stacking a new one.
let counter = Button::new("Update by id");
let clicks = Rc::new(Cell::new(0));
counter.on_click(move |b| {
    clicks.set(clicks.get() + 1);
    Toast::new(format!("Clicked {} times", clicks.get()))
        .id("clicks")
        .position(ToastPosition::BottomCenter)
        .show(&b.window());
});
row.add(&counter);
let clear = Button::new("Dismiss all");
clear.on_click(|b| Toast::dismiss_all(&b.window()));
row.add(&clear);
list.add(&row);
list.add(&limit);
panel.add_at(&list, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Popovers

fn popover_placement(panel: &Panel) -> &'static str {
    let row = Stack::horizontal().spacing(12.0);
    for (name, placement) in
        [("Top", Placement::Top), ("Bottom", Placement::Bottom), ("Left", Placement::Left), ("Right", Placement::Right)]
    {
        let body = Stack::vertical().spacing(6.0);
        body.add(&Label::new(format!("Opened on the {}", name.to_lowercase())));
        body.add(&Badge::new("Popover").kind(BadgeKind::Accent));
        let pop = Popover::new(&body).placement(placement);
        let button = Button::new(name);
        button.on_click(move |b| pop.toggle(b));
        row.add(&button);
    }
    panel.add_at(&row, 140.0, 120.0);

    r#"// Like a tooltip, but it stays open until a click outside or Escape,
// and what is in it can be used.
let row = Stack::horizontal().spacing(12.0);
for (name, placement) in [
    ("Top", Placement::Top),
    ("Bottom", Placement::Bottom),
    ("Left", Placement::Left),
    ("Right", Placement::Right),
] {
    let body = Stack::vertical().spacing(6.0);
    body.add(&Label::new(format!("Opened on the {}", name.to_lowercase())));
    body.add(&Badge::new("Popover").kind(BadgeKind::Accent));
    let pop = Popover::new(&body).placement(placement);
    let button = Button::new(name);
    button.on_click(move |b| pop.toggle(b));
    row.add(&button);
}
panel.add_at(&row, 140.0, 120.0);"#
}

fn popover_form(panel: &Panel) -> &'static str {
    let row = Stack::horizontal().spacing(12.0);
    let size = Label::new("800 x 600");
    let form = Stack::vertical().spacing(8.0);
    let width = TextBox::new().width(160.0).placeholder("Width");
    let height = TextBox::new().width(160.0).placeholder("Height");
    let apply = Button::new("Apply").variant(ButtonVariant::Primary);
    form.add(&width);
    form.add(&height);
    form.add(&apply);
    let pop = Popover::new(&form).title("Dimensions").placement(Placement::Bottom);
    let (p, s, w, h) = (pop.clone(), size.clone(), width.clone(), height.clone());
    apply.on_click(move |_| {
        s.set_text(format!("{} x {}", w.text(), h.text()));
        p.close();
    });
    let open = Button::new("Resize...");
    open.on_click(move |b| {
        pop.toggle(b);
        if pop.is_open() {
            width.focus();
        }
    });
    row.add(&open);
    row.add(&size);
    panel.add_at(&row, 16.0, 16.0);

    r#"let row = Stack::horizontal().spacing(12.0);
let size = Label::new("800 x 600");
let form = Stack::vertical().spacing(8.0);
let width = TextBox::new().width(160.0).placeholder("Width");
let height = TextBox::new().width(160.0).placeholder("Height");
let apply = Button::new("Apply").variant(ButtonVariant::Primary);
form.add(&width);
form.add(&height);
form.add(&apply);
let pop = Popover::new(&form).title("Dimensions").placement(Placement::Bottom);
let (p, s, w, h) = (pop.clone(), size.clone(), width.clone(), height.clone());
apply.on_click(move |_| {
    s.set_text(format!("{} x {}", w.text(), h.text()));
    p.close();
});
let open = Button::new("Resize...");
open.on_click(move |b| {
    pop.toggle(b);
    if pop.is_open() {
        width.focus();
    }
});
row.add(&open);
row.add(&size);
panel.add_at(&row, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Drawers

fn drawer_sides(panel: &Panel) -> &'static str {
    let row = Stack::horizontal();
    for (name, side) in [
        ("Left", DrawerSide::Left),
        ("Right", DrawerSide::Right),
        ("Top", DrawerSide::Top),
        ("Bottom", DrawerSide::Bottom),
    ] {
        let button = Button::new(name);
        button.on_click(move |b| {
            Drawer::new(format!("From the {}", name.to_lowercase()))
                .side(side)
                .size(280.0)
                .text("Escape, the X or a click on the dimmed area closes it.")
                .show(&b.window())
        });
        row.add(&button);
    }
    panel.add_at(&row, 16.0, 16.0);

    r#"let row = Stack::horizontal();
for (name, side) in [
    ("Left", DrawerSide::Left),
    ("Right", DrawerSide::Right),
    ("Top", DrawerSide::Top),
    ("Bottom", DrawerSide::Bottom),
] {
    let button = Button::new(name);
    button.on_click(move |b| {
        Drawer::new(format!("From the {}", name.to_lowercase()))
            .side(side)
            .size(280.0) // width, or height from the top or bottom
            .text("Escape, the X or a click on the dimmed area closes it.")
            .show(&b.window())
    });
    row.add(&button);
}
panel.add_at(&row, 16.0, 16.0);"#
}

fn drawer_settings(panel: &Panel) -> &'static str {
    let row = Stack::horizontal().spacing(12.0);
    let status = Label::new("");
    let open = Button::new("Settings").with_icon(Icon::Menu);
    let s = status.clone();
    open.on_click(move |b| {
        let body = Stack::vertical().spacing(10.0);
        let sounds = Switch::new("Sounds");
        let updates = CheckBox::new("Check for updates").checked(true);
        let theme = ComboBox::new(["Light", "Dark", "System"]).selected(1);
        body.add(&sounds);
        body.add(&updates);
        body.add(&Label::new("Theme"));
        body.add(&theme);
        let drawer = Drawer::new("Settings").side(DrawerSide::Left).size(300.0).content(&body);
        let s = s.clone();
        drawer.on_close(move || {
            s.set_text(format!(
                "Saved: updates {}, theme {}",
                if updates.is_checked() { "on" } else { "off" },
                theme.selected_index().unwrap_or(0)
            ))
        });
        drawer.show(&b.window());
    });
    row.add(&open);
    row.add(&status);
    panel.add_at(&row, 16.0, 16.0);

    r#"let row = Stack::horizontal().spacing(12.0);
let status = Label::new("");
let open = Button::new("Settings").with_icon(Icon::Menu);
let s = status.clone();
open.on_click(move |b| {
    let body = Stack::vertical().spacing(10.0);
    let sounds = Switch::new("Sounds");
    let updates = CheckBox::new("Check for updates").checked(true);
    let theme = ComboBox::new(["Light", "Dark", "System"]).selected(1);
    body.add(&sounds);
    body.add(&updates);
    body.add(&Label::new("Theme"));
    body.add(&theme);
    let drawer = Drawer::new("Settings").side(DrawerSide::Left).size(300.0).content(&body);
    let s = s.clone();
    // Runs however it closes (Escape, X, backdrop).
    drawer.on_close(move || {
        s.set_text(format!(
            "Saved: updates {}, theme {}",
            if updates.is_checked() { "on" } else { "off" },
            theme.selected_index().unwrap_or(0)
        ))
    });
    drawer.show(&b.window());
});
row.add(&open);
row.add(&status);
panel.add_at(&row, 16.0, 16.0);"#
}
