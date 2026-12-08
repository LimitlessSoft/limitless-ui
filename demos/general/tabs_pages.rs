//! The examples under "Tabs" and "Accordions" in the menu.

use limitless_ui::prelude::*;

use super::Variant;
use super::{accordion_basic, accordion_collapsible, accordion_drag, accordion_nested, accordion_single, tab_panel};

pub const TABS: &[Variant] = &[
    ("Basic", tab_panel),
    ("Icons & badges", tabs_icons),
    ("Close & add", tabs_closable),
    ("Drag to reorder", tabs_reorder),
    ("Many tabs", tabs_overflow),
    ("Positions", tabs_positions),
    ("Styles", tabs_styles),
    ("Keyboard & events", tabs_keyboard),
];

pub const ACCORDIONS: &[Variant] = &[
    ("Basic", accordion_basic),
    ("One at a time", accordion_single),
    ("Collapsible", accordion_collapsible),
    ("Nested", accordion_nested),
    ("Drag & drop", accordion_drag),
    ("Badges & actions", accordion_extras),
    ("Expand all", accordion_expand_all),
    ("Animated", accordion_animated),
    ("Keyboard", accordion_keyboard),
];

// ---------------------------------------------------------------- Tabs

fn tabs_icons(panel: &Panel) -> &'static str {
    let tabs = TabPanel::new().width(Sizing::Fixed(420.0)).height(Sizing::Fixed(180.0));
    let inbox = Label::new("3 new messages.");
    let alerts = Label::new("Disk almost full.");
    let archive = Label::new("Old stuff.");
    tabs.add_tab("Inbox", &inbox);
    tabs.add_tab("Alerts", &alerts);
    tabs.add_tab("Archive", &archive);
    tabs.set_icon(&inbox, Some(Icon::Bell));
    tabs.set_icon(&alerts, Some(Icon::Warning));
    tabs.set_icon(&archive, Some(Icon::Layers));
    tabs.set_badge(&inbox, Some(Badge::count(3)));
    tabs.set_badge(&alerts, Some(Badge::new("!").kind(BadgeKind::Error)));
    // Greyed out: can't be clicked or reached with the arrow keys.
    tabs.set_enabled(&archive, false);
    panel.add_at(&tabs, 16.0, 16.0);

    r#"let tabs = TabPanel::new().width(Sizing::Fixed(420.0)).height(Sizing::Fixed(180.0));
let inbox = Label::new("3 new messages.");
let alerts = Label::new("Disk almost full.");
let archive = Label::new("Old stuff.");
tabs.add_tab("Inbox", &inbox);
tabs.add_tab("Alerts", &alerts);
tabs.add_tab("Archive", &archive);
tabs.set_icon(&inbox, Some(Icon::Bell));
tabs.set_icon(&alerts, Some(Icon::Warning));
tabs.set_icon(&archive, Some(Icon::Layers));
tabs.set_badge(&inbox, Some(Badge::count(3)));
tabs.set_badge(&alerts, Some(Badge::new("!").kind(BadgeKind::Error)));
// Greyed out: can't be clicked or reached with the arrow keys.
tabs.set_enabled(&archive, false);
panel.add_at(&tabs, 16.0, 16.0);"#
}

fn tabs_closable(panel: &Panel) -> &'static str {
    // Every tab gets a close button, and "+" adds one. "Pinned" can't be
    // closed; "Unsaved" asks first (here: refuses once).
    let tabs = TabPanel::new()
        .closable(true)
        .width(Sizing::Fixed(460.0))
        .height(Sizing::Fixed(180.0));
    let status = Label::new("Close tabs with x (or Delete), add with +.");
    let pinned = Label::new("Always here.");
    let unsaved = TextArea::new();
    unsaved.set_text("Close me twice.");
    tabs.add_tab("Pinned", &pinned);
    tabs.add_tab("Unsaved", &unsaved);
    tabs.add_tab("Notes", &Label::new("Close me."));
    tabs.set_closable(&pinned, false);

    let warned = std::cell::Cell::new(false);
    let (s, watched) = (status.clone(), unsaved.clone());
    tabs.on_close(move |tabs, content| {
        if std::ptr::eq(content.base(), watched.base()) && !warned.replace(true) {
            s.set_text("Unsaved changes! Click x again to close anyway.");
            return false;
        }
        s.set_text(format!("Closed \"{}\"", tabs.title(content)));
        true
    });
    let mut n = 0;
    tabs.on_add(move |tabs| {
        n += 1;
        tabs.add_tab(format!("Untitled {n}"), &Label::new("A new tab."));
    });

    let list = Stack::vertical().spacing(8.0);
    list.add(&status);
    list.add(&tabs);
    panel.add_at(&list, 16.0, 16.0);

    r#"// Every tab gets a close button, and "+" adds one. "Pinned" can't be
// closed; "Unsaved" asks first (here: refuses once).
let tabs = TabPanel::new()
    .closable(true)
    .width(Sizing::Fixed(460.0))
    .height(Sizing::Fixed(180.0));
let status = Label::new("Close tabs with x (or Delete), add with +.");
let pinned = Label::new("Always here.");
let unsaved = TextArea::new();
unsaved.set_text("Close me twice.");
tabs.add_tab("Pinned", &pinned);
tabs.add_tab("Unsaved", &unsaved);
tabs.add_tab("Notes", &Label::new("Close me."));
tabs.set_closable(&pinned, false);

let warned = std::cell::Cell::new(false);
let (s, watched) = (status.clone(), unsaved.clone());
tabs.on_close(move |tabs, content| {
    if std::ptr::eq(content.base(), watched.base()) && !warned.replace(true) {
        s.set_text("Unsaved changes! Click x again to close anyway.");
        return false;
    }
    s.set_text(format!("Closed \"{}\"", tabs.title(content)));
    true
});
let mut n = 0;
tabs.on_add(move |tabs| {
    n += 1;
    tabs.add_tab(format!("Untitled {n}"), &Label::new("A new tab."));
});

let list = Stack::vertical().spacing(8.0);
list.add(&status);
list.add(&tabs);
panel.add_at(&list, 16.0, 16.0);"#
}

fn tabs_reorder(panel: &Panel) -> &'static str {
    let tabs = TabPanel::new()
        .reorderable(true)
        .width(Sizing::Fixed(460.0))
        .height(Sizing::Fixed(160.0));
    for name in ["main.rs", "lib.rs", "canvas.rs", "tabs.rs"] {
        tabs.add_tab(name, &Label::new(format!("// {name}")));
    }
    let status = Label::new("Drag a tab sideways to move it.");
    let s = status.clone();
    tabs.on_reorder(move |tabs, from, to| {
        let title = tabs.content_at(to).map(|c| tabs.title(c.as_ref())).unwrap_or_default();
        s.set_text(format!("Moved {title} from {from} to {to}"));
    });
    let list = Stack::vertical().spacing(8.0);
    list.add(&status);
    list.add(&tabs);
    panel.add_at(&list, 16.0, 16.0);

    r#"let tabs = TabPanel::new()
    .reorderable(true)
    .width(Sizing::Fixed(460.0))
    .height(Sizing::Fixed(160.0));
for name in ["main.rs", "lib.rs", "canvas.rs", "tabs.rs"] {
    tabs.add_tab(name, &Label::new(format!("// {name}")));
}
let status = Label::new("Drag a tab sideways to move it.");
let s = status.clone();
tabs.on_reorder(move |tabs, from, to| {
    let title = tabs.content_at(to).map(|c| tabs.title(c.as_ref())).unwrap_or_default();
    s.set_text(format!("Moved {title} from {from} to {to}"));
});
let list = Stack::vertical().spacing(8.0);
list.add(&status);
list.add(&tabs);
panel.add_at(&list, 16.0, 16.0);"#
}

fn tabs_overflow(panel: &Panel) -> &'static str {
    // More tabs than fit: the row scrolls (wheel or arrows) and the menu
    // button lists them all. Selecting a tab scrolls it into view.
    let tabs = TabPanel::new()
        .closable(true)
        .width(Sizing::Fixed(420.0))
        .height(Sizing::Fixed(160.0));
    for i in 1..=15 {
        tabs.add_tab(format!("Document {i}"), &Label::new(format!("Page {i}")));
    }
    tabs.on_add(|tabs| tabs.add_tab("New", &Label::new("Fresh page")));
    tabs.select_index(9);
    panel.add_at(&tabs, 16.0, 16.0);

    r#"// More tabs than fit: the row scrolls (wheel or arrows) and the menu
// button lists them all. Selecting a tab scrolls it into view.
let tabs = TabPanel::new()
    .closable(true)
    .width(Sizing::Fixed(420.0))
    .height(Sizing::Fixed(160.0));
for i in 1..=15 {
    tabs.add_tab(format!("Document {i}"), &Label::new(format!("Page {i}")));
}
tabs.on_add(|tabs| tabs.add_tab("New", &Label::new("Fresh page")));
tabs.select_index(9);
panel.add_at(&tabs, 16.0, 16.0);"#
}

fn tabs_positions(panel: &Panel) -> &'static str {
    let grid = Grid::new(2).spacing(16.0);
    for (name, position) in [
        ("Top", TabPosition::Top),
        ("Bottom", TabPosition::Bottom),
        ("Left", TabPosition::Left),
        ("Right", TabPosition::Right),
    ] {
        let tabs = TabPanel::new()
            .position(position)
            .width(Sizing::Fixed(260.0))
            .height(Sizing::Fixed(140.0));
        let page = Label::new(format!("Tabs on the {}", name.to_lowercase()));
        tabs.add_tab("Profile", &page);
        tabs.add_tab("Security", &Label::new("Password, 2FA"));
        tabs.add_tab("Billing", &Label::new("Visa ..42"));
        tabs.set_icon(&page, Some(Icon::Info));
        grid.add(&tabs);
    }
    panel.add_at(&grid, 16.0, 16.0);

    r#"let grid = Grid::new(2).spacing(16.0);
for (name, position) in [
    ("Top", TabPosition::Top),
    ("Bottom", TabPosition::Bottom),
    ("Left", TabPosition::Left),
    ("Right", TabPosition::Right),
] {
    let tabs = TabPanel::new()
        .position(position)
        .width(Sizing::Fixed(260.0))
        .height(Sizing::Fixed(140.0));
    let page = Label::new(format!("Tabs on the {}", name.to_lowercase()));
    tabs.add_tab("Profile", &page);
    tabs.add_tab("Security", &Label::new("Password, 2FA"));
    tabs.add_tab("Billing", &Label::new("Visa ..42"));
    tabs.set_icon(&page, Some(Icon::Info));
    grid.add(&tabs);
}
panel.add_at(&grid, 16.0, 16.0);"#
}

fn tabs_styles(panel: &Panel) -> &'static str {
    // Boxed (default), Underline and Pill; the last one stretched so the
    // tabs share the row like a segmented control.
    let list = Stack::vertical().spacing(16.0);
    for (style, stretch) in [(TabStyle::Boxed, false), (TabStyle::Underline, false), (TabStyle::Pill, true)] {
        let tabs = TabPanel::new()
            .style(style)
            .stretch_tabs(stretch)
            .width(Sizing::Fixed(420.0))
            .height(Sizing::Fixed(110.0));
        tabs.add_tab("Day", &Label::new(format!("{style:?} tabs")));
        tabs.add_tab("Week", &Label::new("Mon - Sun"));
        tabs.add_tab("Month", &Label::new("December"));
        list.add(&tabs);
    }
    panel.add_at(&list, 16.0, 16.0);

    r#"// Boxed (default), Underline and Pill; the last one stretched so the
// tabs share the row like a segmented control.
let list = Stack::vertical().spacing(16.0);
for (style, stretch) in [(TabStyle::Boxed, false), (TabStyle::Underline, false), (TabStyle::Pill, true)] {
    let tabs = TabPanel::new()
        .style(style)
        .stretch_tabs(stretch)
        .width(Sizing::Fixed(420.0))
        .height(Sizing::Fixed(110.0));
    tabs.add_tab("Day", &Label::new(format!("{style:?} tabs")));
    tabs.add_tab("Week", &Label::new("Mon - Sun"));
    tabs.add_tab("Month", &Label::new("December"));
    list.add(&tabs);
}
panel.add_at(&list, 16.0, 16.0);"#
}

fn tabs_keyboard(panel: &Panel) -> &'static str {
    // Click a tab (or Tab to the panel), then use Left/Right, Ctrl+Tab,
    // Ctrl+Shift+Tab, Home and End. Clicking the open tab collapses it.
    let tabs = TabPanel::new()
        .collapsible(true)
        .width(Sizing::Fixed(420.0))
        .height(Sizing::Fixed(150.0));
    for name in ["One", "Two", "Three", "Four"] {
        tabs.add_tab(name, &Label::new(format!("Tab {name}")));
    }
    let status = Label::new("Selected: 0");
    let s = status.clone();
    tabs.on_change(move |tabs, index| {
        s.set_text(format!("Selected: {index} of {}", tabs.tab_count()));
    });
    let list = Stack::vertical().spacing(8.0);
    list.add(&status);
    list.add(&tabs);
    panel.add_at(&list, 16.0, 16.0);

    r#"// Click a tab (or Tab to the panel), then use Left/Right, Ctrl+Tab,
// Ctrl+Shift+Tab, Home and End. Clicking the open tab collapses it.
let tabs = TabPanel::new()
    .collapsible(true)
    .width(Sizing::Fixed(420.0))
    .height(Sizing::Fixed(150.0));
for name in ["One", "Two", "Three", "Four"] {
    tabs.add_tab(name, &Label::new(format!("Tab {name}")));
}
let status = Label::new("Selected: 0");
let s = status.clone();
tabs.on_change(move |tabs, index| {
    s.set_text(format!("Selected: {index} of {}", tabs.tab_count()));
});
let list = Stack::vertical().spacing(8.0);
list.add(&status);
list.add(&tabs);
panel.add_at(&list, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Accordions

fn accordion_extras(panel: &Panel) -> &'static str {
    // Subtitles, badges and header buttons. A header button runs its
    // action without opening or closing the section.
    let accordion = Accordion::new().width(Sizing::Fixed(320.0));
    let status = Label::new("Click + or the refresh button.");
    let inbox = Stack::vertical();
    inbox.add(&Label::new("Welcome!"));
    accordion.add_section("Inbox", &inbox);
    accordion.set_icon(&inbox, Some(Icon::Bell));
    let unread = Badge::count(1);
    accordion.set_badge(&inbox, Some(unread.clone()));
    let (list, count) = (inbox.clone(), unread.clone());
    accordion.add_action(&inbox, Icon::Plus, move |accordion, content| {
        list.add(&Label::new("Another message"));
        count.set_count(count.get_count().unwrap_or(0) + 1);
        accordion.set_open(content, true);
    });

    let builds = Label::new("All green.");
    accordion.add_section("Builds", &builds);
    accordion.set_subtitle(&builds, "main");
    accordion.set_badge(&builds, Some(Badge::new("OK").kind(BadgeKind::Success).subtle(true)));
    let s = status.clone();
    accordion.add_action(&builds, Icon::Loader, move |_, _| s.set_text("Refreshing builds..."));

    let outer = Stack::vertical().spacing(8.0);
    outer.add(&status);
    outer.add(&accordion);
    panel.add_at(&outer, 16.0, 16.0);

    r#"// Subtitles, badges and header buttons. A header button runs its
// action without opening or closing the section.
let accordion = Accordion::new().width(Sizing::Fixed(320.0));
let status = Label::new("Click + or the refresh button.");
let inbox = Stack::vertical();
inbox.add(&Label::new("Welcome!"));
accordion.add_section("Inbox", &inbox);
accordion.set_icon(&inbox, Some(Icon::Bell));
let unread = Badge::count(1);
accordion.set_badge(&inbox, Some(unread.clone()));
let (list, count) = (inbox.clone(), unread.clone());
accordion.add_action(&inbox, Icon::Plus, move |accordion, content| {
    list.add(&Label::new("Another message"));
    count.set_count(count.get_count().unwrap_or(0) + 1);
    accordion.set_open(content, true);
});

let builds = Label::new("All green.");
accordion.add_section("Builds", &builds);
accordion.set_subtitle(&builds, "main");
accordion.set_badge(&builds, Some(Badge::new("OK").kind(BadgeKind::Success).subtle(true)));
let s = status.clone();
accordion.add_action(&builds, Icon::Loader, move |_, _| s.set_text("Refreshing builds..."));

let outer = Stack::vertical().spacing(8.0);
outer.add(&status);
outer.add(&accordion);
panel.add_at(&outer, 16.0, 16.0);"#
}

fn accordion_expand_all(panel: &Panel) -> &'static str {
    // "Billing" is disabled: greyed out, and the buttons skip it.
    let accordion = Accordion::new().width(Sizing::Fixed(300.0));
    for name in ["Account", "Billing", "Privacy", "Notifications"] {
        let content = Label::new(format!("{name} settings"));
        accordion.add_section(name, &content);
        if name == "Billing" {
            accordion.set_enabled(&content, false);
        }
    }
    let status = Label::new("0 open");
    let s = status.clone();
    accordion.on_toggle(move |accordion, _, _| s.set_text(format!("{} open", accordion.open_count())));

    let buttons = Stack::horizontal().spacing(8.0);
    let expand = Button::new("Expand all");
    let a = accordion.clone();
    expand.on_click(move |_| a.expand_all());
    let collapse = Button::new("Collapse all");
    let a = accordion.clone();
    collapse.on_click(move |_| a.collapse_all());
    buttons.add(&expand);
    buttons.add(&collapse);
    buttons.add(&status);

    let list = Stack::vertical().spacing(8.0);
    list.add(&buttons);
    list.add(&accordion);
    panel.add_at(&list, 16.0, 16.0);

    r#"// "Billing" is disabled: greyed out, and the buttons skip it.
let accordion = Accordion::new().width(Sizing::Fixed(300.0));
for name in ["Account", "Billing", "Privacy", "Notifications"] {
    let content = Label::new(format!("{name} settings"));
    accordion.add_section(name, &content);
    if name == "Billing" {
        accordion.set_enabled(&content, false);
    }
}
let status = Label::new("0 open");
let s = status.clone();
accordion.on_toggle(move |accordion, _, _| s.set_text(format!("{} open", accordion.open_count())));

let buttons = Stack::horizontal().spacing(8.0);
let expand = Button::new("Expand all");
let a = accordion.clone();
expand.on_click(move |_| a.expand_all());
let collapse = Button::new("Collapse all");
let a = accordion.clone();
collapse.on_click(move |_| a.collapse_all());
buttons.add(&expand);
buttons.add(&collapse);
buttons.add(&status);

let list = Stack::vertical().spacing(8.0);
list.add(&buttons);
list.add(&accordion);
panel.add_at(&list, 16.0, 16.0);"#
}

fn accordion_animated(panel: &Panel) -> &'static str {
    // Sections slide open and shut.
    let accordion = Accordion::new().animated(true).allow_multiple(false).width(Sizing::Fixed(300.0));
    for (name, lines) in [("Short", 2), ("Medium", 4), ("Long", 7)] {
        let body = Stack::vertical();
        for i in 1..=lines {
            body.add(&Label::new(format!("{name} line {i}")));
        }
        accordion.add_section(name, &body);
    }
    panel.add_at(&accordion, 16.0, 16.0);

    r#"// Sections slide open and shut.
let accordion = Accordion::new().animated(true).allow_multiple(false).width(Sizing::Fixed(300.0));
for (name, lines) in [("Short", 2), ("Medium", 4), ("Long", 7)] {
    let body = Stack::vertical();
    for i in 1..=lines {
        body.add(&Label::new(format!("{name} line {i}")));
    }
    accordion.add_section(name, &body);
}
panel.add_at(&accordion, 16.0, 16.0);"#
}

fn accordion_keyboard(panel: &Panel) -> &'static str {
    // Click a header (or Tab to it), then Up/Down to move, Enter or Space
    // to toggle, Right to open, Left to close, Home/End to jump.
    let accordion = Accordion::new().keyboard(true).animated(true).width(Sizing::Fixed(300.0));
    accordion.add_section("Files", &Label::new("main.rs"));
    accordion.add_section("Search", &Label::new("Nothing found."));
    accordion.add_button(&Button::new("Settings").with_icon(Icon::Info));
    accordion.add_section("Outline", &Label::new("fn main()"));
    panel.add_at(&accordion, 16.0, 16.0);

    r#"// Click a header (or Tab to it), then Up/Down to move, Enter or Space
// to toggle, Right to open, Left to close, Home/End to jump.
let accordion = Accordion::new().keyboard(true).animated(true).width(Sizing::Fixed(300.0));
accordion.add_section("Files", &Label::new("main.rs"));
accordion.add_section("Search", &Label::new("Nothing found."));
accordion.add_button(&Button::new("Settings").with_icon(Icon::Info));
accordion.add_section("Outline", &Label::new("fn main()"));
panel.add_at(&accordion, 16.0, 16.0);"#
}
