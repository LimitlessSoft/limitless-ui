//! The examples under "Buttons", "Switches" and "Choices" in the menu:
//! buttons and their variants, sizes and states, button groups, split
//! buttons, switches, check boxes, check groups and radio groups.

use limitless_ui::prelude::*;

use super::Variant;

pub const BUTTONS: &[Variant] = &[
    ("Click", button_click),
    ("Toggle", button_toggle),
    ("Icons", button_icons),
    ("Variants", button_variants),
    ("Sizes", button_sizes),
    ("States", button_states),
    ("Icon Only", button_icon_only),
];

pub const BUTTON_GROUPS: &[Variant] = &[("Groups", button_groups), ("Split Button", split_button)];

pub const SWITCHES: &[Variant] = &[
    ("Basic", switch_basic),
    ("Sizes", switch_sizes),
    ("Settings", switch_settings),
];

pub const CHOICES: &[Variant] = &[
    ("Basic", choices_basic),
    ("Check States", check_states),
    ("Check Group", check_group),
    ("Radio Options", radio_options),
    ("Radio Grid", radio_grid),
];

fn button_click(panel: &Panel) -> &'static str {
    let count = std::cell::Cell::new(0);
    let button = Button::new("Click me");
    button.on_click(move |b| {
        count.set(count.get() + 1);
        b.set_text(format!("Clicked {} times", count.get()));
    });
    panel.add_at(&button, 16.0, 16.0);

    r#"let count = std::cell::Cell::new(0);
let button = Button::new("Click me");
button.on_click(move |b| {
    count.set(count.get() + 1);
    b.set_text(format!("Clicked {} times", count.get()));
});
panel.add_at(&button, 16.0, 16.0);"#
}

fn button_toggle(panel: &Panel) -> &'static str {
    // Each click flips it on or off; it looks raised only while on.
    let row = Stack::horizontal();
    let status = Label::new("Bold: off");
    let bold = Button::new("Bold").toggle(true);
    let shown = status.clone();
    bold.on_click(move |b| {
        shown.set_text(if b.is_on() { "Bold: on" } else { "Bold: off" });
    });
    row.add(&bold);
    row.add(&Button::new("Italic").toggle(true));
    let underline = Button::new("Underline").toggle(true);
    underline.set_on(true);
    row.add(&underline);
    row.add(&status);
    panel.add_at(&row, 16.0, 16.0);

    r#"// Each click flips it on or off; it looks raised only while on.
let row = Stack::horizontal();
let status = Label::new("Bold: off");
let bold = Button::new("Bold").toggle(true);
let shown = status.clone();
bold.on_click(move |b| {
    shown.set_text(if b.is_on() { "Bold: on" } else { "Bold: off" });
});
row.add(&bold);
row.add(&Button::new("Italic").toggle(true));
let underline = Button::new("Underline").toggle(true);
underline.set_on(true);
row.add(&underline);
row.add(&status);
panel.add_at(&row, 16.0, 16.0);"#
}

fn button_icons(panel: &Panel) -> &'static str {
    let row = Stack::horizontal();
    row.add(&Button::new("Left").with_icon(Icon::Sun));
    row.add(&Button::new("Right").with_icon(Icon::Moon).icon_position(IconPosition::Right));
    row.add(&Button::new("Top").with_icon(Icon::Info).icon_position(IconPosition::Top));
    row.add(&Button::new("Bottom").with_icon(Icon::Info).icon_position(IconPosition::Bottom));
    row.add(&Button::new("").with_icon(Icon::Menu)); // icon only
    panel.add_at(&row, 16.0, 16.0);

    r#"let row = Stack::horizontal();
row.add(&Button::new("Left").with_icon(Icon::Sun));
row.add(&Button::new("Right").with_icon(Icon::Moon).icon_position(IconPosition::Right));
row.add(&Button::new("Top").with_icon(Icon::Info).icon_position(IconPosition::Top));
row.add(&Button::new("Bottom").with_icon(Icon::Info).icon_position(IconPosition::Bottom));
row.add(&Button::new("").with_icon(Icon::Menu)); // icon only
panel.add_at(&row, 16.0, 16.0);"#
}

fn button_variants(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(12.0);
    let variants = [
        ("Default", ButtonVariant::Default),
        ("Primary", ButtonVariant::Primary),
        ("Secondary", ButtonVariant::Secondary),
        ("Outline", ButtonVariant::Outline),
        ("Ghost", ButtonVariant::Ghost),
        ("Danger", ButtonVariant::Danger),
        ("Link", ButtonVariant::Link),
    ];
    let row = Stack::horizontal();
    for (name, variant) in variants {
        row.add(&Button::new(name).variant(variant));
    }
    list.add(&row);
    // With icons, and as toggles: "on" shows the pressed look.
    let row = Stack::horizontal();
    row.add(&Button::new("New").with_icon(Icon::Plus).variant(ButtonVariant::Primary));
    row.add(&Button::new("Delete").with_icon(Icon::Close).variant(ButtonVariant::Danger));
    row.add(&Button::new("Starred").with_icon(Icon::Star).variant(ButtonVariant::Outline).toggle(true));
    row.add(&Button::new("Pinned").variant(ButtonVariant::Ghost).toggle(true));
    list.add(&row);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(12.0);
let variants = [
    ("Default", ButtonVariant::Default),
    ("Primary", ButtonVariant::Primary),
    ("Secondary", ButtonVariant::Secondary),
    ("Outline", ButtonVariant::Outline),
    ("Ghost", ButtonVariant::Ghost),
    ("Danger", ButtonVariant::Danger),
    ("Link", ButtonVariant::Link),
];
let row = Stack::horizontal();
for (name, variant) in variants {
    row.add(&Button::new(name).variant(variant));
}
list.add(&row);
// With icons, and as toggles: "on" shows the pressed look.
let row = Stack::horizontal();
row.add(&Button::new("New").with_icon(Icon::Plus).variant(ButtonVariant::Primary));
row.add(&Button::new("Delete").with_icon(Icon::Close).variant(ButtonVariant::Danger));
row.add(&Button::new("Starred").with_icon(Icon::Star).variant(ButtonVariant::Outline).toggle(true));
row.add(&Button::new("Pinned").variant(ButtonVariant::Ghost).toggle(true));
list.add(&row);
panel.add_at(&list, 16.0, 16.0);"#
}

fn button_sizes(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(12.0);
    for size in [ControlSize::Small, ControlSize::Medium, ControlSize::Large] {
        let row = Stack::horizontal().content_align(Align::Center);
        row.add(&Button::new(format!("{size:?}")).size(size).variant(ButtonVariant::Primary));
        row.add(&Button::new("Outline").size(size).variant(ButtonVariant::Outline));
        row.add(&Button::new("Icon").with_icon(Icon::Star).size(size));
        row.add(&Button::from_icon(Icon::Menu).size(size));
        list.add(&row);
    }
    // The same minimum width keeps a row of actions even.
    let row = Stack::horizontal();
    row.add(&Button::new("OK").min_width(96.0).variant(ButtonVariant::Primary));
    row.add(&Button::new("Cancel").min_width(96.0));
    list.add(&row);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(12.0);
for size in [ControlSize::Small, ControlSize::Medium, ControlSize::Large] {
    let row = Stack::horizontal().content_align(Align::Center);
    row.add(&Button::new(format!("{size:?}")).size(size).variant(ButtonVariant::Primary));
    row.add(&Button::new("Outline").size(size).variant(ButtonVariant::Outline));
    row.add(&Button::new("Icon").with_icon(Icon::Star).size(size));
    row.add(&Button::from_icon(Icon::Menu).size(size));
    list.add(&row);
}
// The same minimum width keeps a row of actions even.
let row = Stack::horizontal();
row.add(&Button::new("OK").min_width(96.0).variant(ButtonVariant::Primary));
row.add(&Button::new("Cancel").min_width(96.0));
list.add(&row);
panel.add_at(&list, 16.0, 16.0);"#
}

fn button_states(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(12.0);

    // Disabled: faded, no clicks, Tab skips it.
    let row = Stack::horizontal();
    let target = Button::new("Disabled").variant(ButtonVariant::Primary).enabled(false);
    let flip = Button::new("Enable it");
    let t = target.clone();
    flip.on_click(move |b| {
        t.set_enabled(!t.is_enabled());
        t.set_text(if t.is_enabled() { "Enabled" } else { "Disabled" });
        b.set_text(if t.is_enabled() { "Disable it" } else { "Enable it" });
    });
    row.add(&target);
    row.add(&flip);
    list.add(&row);

    // Loading: a spinner, clicks ignored until it is done.
    let row = Stack::horizontal();
    let save = Button::new("Save").variant(ButtonVariant::Primary).loading_text("Saving…");
    save.on_click(|b| {
        b.set_loading(true);
        let done = b.clone();
        after(std::time::Duration::from_secs(2), move || done.set_loading(false));
    });
    row.add(&save);
    row.add(&Button::new("Busy").with_icon(Icon::Star).loading(true));
    row.add(&Button::from_icon(Icon::Bell).loading(true));
    list.add(&row);

    // Click from code, with the keyboard look: Tab to a button, press Space or Enter.
    let row = Stack::horizontal();
    let count = std::rc::Rc::new(std::cell::Cell::new(0));
    let counter = Button::new("Clicked 0 times");
    let c = count.clone();
    counter.on_click(move |b| {
        c.set(c.get() + 1);
        b.set_text(format!("Clicked {} times", c.get()));
    });
    let remote = Button::new("Click the other one").variant(ButtonVariant::Ghost);
    let other = counter.clone();
    remote.on_click(move |_| other.perform_click());
    row.add(&counter);
    row.add(&remote);
    list.add(&row);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(12.0);

// Disabled: faded, no clicks, Tab skips it.
let row = Stack::horizontal();
let target = Button::new("Disabled").variant(ButtonVariant::Primary).enabled(false);
let flip = Button::new("Enable it");
let t = target.clone();
flip.on_click(move |b| {
    t.set_enabled(!t.is_enabled());
    t.set_text(if t.is_enabled() { "Enabled" } else { "Disabled" });
    b.set_text(if t.is_enabled() { "Disable it" } else { "Enable it" });
});
row.add(&target);
row.add(&flip);
list.add(&row);

// Loading: a spinner, clicks ignored until it is done.
let row = Stack::horizontal();
let save = Button::new("Save").variant(ButtonVariant::Primary).loading_text("Saving…");
save.on_click(|b| {
    b.set_loading(true);
    let done = b.clone();
    after(std::time::Duration::from_secs(2), move || done.set_loading(false));
});
row.add(&save);
row.add(&Button::new("Busy").with_icon(Icon::Star).loading(true));
row.add(&Button::from_icon(Icon::Bell).loading(true));
list.add(&row);

// Click from code, with the keyboard look: Tab to a button, press Space or Enter.
let row = Stack::horizontal();
let count = std::rc::Rc::new(std::cell::Cell::new(0));
let counter = Button::new("Clicked 0 times");
let c = count.clone();
counter.on_click(move |b| {
    c.set(c.get() + 1);
    b.set_text(format!("Clicked {} times", c.get()));
});
let remote = Button::new("Click the other one").variant(ButtonVariant::Ghost);
let other = counter.clone();
remote.on_click(move |_| other.perform_click());
row.add(&counter);
row.add(&remote);
list.add(&row);
panel.add_at(&list, 16.0, 16.0);"#
}

fn button_icon_only(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(12.0);
    // Square icon buttons for a toolbar; tooltips say what they do.
    let row = Stack::horizontal().spacing(4.0);
    for (icon, tip) in [(Icon::Plus, "New"), (Icon::Code, "Source"), (Icon::Star, "Favorite"), (Icon::Close, "Close")] {
        let button = Button::from_icon(icon).variant(ButtonVariant::Ghost);
        Tooltip::attach(&button, tip);
        row.add(&button);
    }
    list.add(&row);
    // Round: circles when icon-only, pills with text.
    let row = Stack::horizontal().content_align(Align::Center);
    row.add(&Button::from_icon(Icon::Plus).round(true).variant(ButtonVariant::Primary).size(ControlSize::Large));
    row.add(&Button::from_icon(Icon::Bell).round(true).variant(ButtonVariant::Outline));
    row.add(&Button::from_icon(Icon::Close).round(true).size(ControlSize::Small));
    row.add(&Button::new("Follow").with_icon(Icon::Plus).round(true).variant(ButtonVariant::Primary));
    list.add(&row);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(12.0);
// Square icon buttons for a toolbar; tooltips say what they do.
let row = Stack::horizontal().spacing(4.0);
for (icon, tip) in [(Icon::Plus, "New"), (Icon::Code, "Source"), (Icon::Star, "Favorite"), (Icon::Close, "Close")] {
    let button = Button::from_icon(icon).variant(ButtonVariant::Ghost);
    Tooltip::attach(&button, tip);
    row.add(&button);
}
list.add(&row);
// Round: circles when icon-only, pills with text.
let row = Stack::horizontal().content_align(Align::Center);
row.add(&Button::from_icon(Icon::Plus).round(true).variant(ButtonVariant::Primary).size(ControlSize::Large));
row.add(&Button::from_icon(Icon::Bell).round(true).variant(ButtonVariant::Outline));
row.add(&Button::from_icon(Icon::Close).round(true).size(ControlSize::Small));
row.add(&Button::new("Follow").with_icon(Icon::Plus).round(true).variant(ButtonVariant::Primary));
list.add(&row);
panel.add_at(&list, 16.0, 16.0);"#
}

fn button_groups(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(16.0);
    let status = Label::new("View: Week");

    // Segmented control: one segment on at a time; arrows move it.
    let view = ButtonGroup::new(["Day", "Week", "Month", "Year"]).selected(1).equal_width(true);
    let shown = status.clone();
    view.on_change(move |g, i| shown.set_text(format!("View: {}", g.text(i))));
    list.add(&view);
    list.add(&status);

    // Several on at once, icon-only segments.
    let style = ButtonGroup::new(["", "", ""])
        .mode(GroupMode::Multiple)
        .icons([Icon::Check, Icon::Star, Icon::Code])
        .variant(ButtonVariant::Outline)
        .selected(0);
    list.add(&style);

    // Plain joined buttons, one disabled.
    let pager = ButtonGroup::new(["Prev", "1", "2", "3", "Next"])
        .mode(GroupMode::Actions)
        .variant(ButtonVariant::Secondary)
        .size(ControlSize::Small)
        .disabled([0]);
    pager.on_change(|g, i| println!("clicked {}", g.text(i)));
    list.add(&pager);

    // Icons with text, primary color for the selected segment.
    let align = ButtonGroup::new(["Light", "Dark"])
        .icons([Icon::Sun, Icon::Moon])
        .variant(ButtonVariant::Ghost)
        .selected(1);
    list.add(&align);
    list.add(&ButtonGroup::new(["Off", "On"]).selected(0).enabled(false));
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(16.0);
let status = Label::new("View: Week");

// Segmented control: one segment on at a time; arrows move it.
let view = ButtonGroup::new(["Day", "Week", "Month", "Year"]).selected(1).equal_width(true);
let shown = status.clone();
view.on_change(move |g, i| shown.set_text(format!("View: {}", g.text(i))));
list.add(&view);
list.add(&status);

// Several on at once, icon-only segments.
let style = ButtonGroup::new(["", "", ""])
    .mode(GroupMode::Multiple)
    .icons([Icon::Check, Icon::Star, Icon::Code])
    .variant(ButtonVariant::Outline)
    .selected(0);
list.add(&style);

// Plain joined buttons, one disabled.
let pager = ButtonGroup::new(["Prev", "1", "2", "3", "Next"])
    .mode(GroupMode::Actions)
    .variant(ButtonVariant::Secondary)
    .size(ControlSize::Small)
    .disabled([0]);
pager.on_change(|g, i| println!("clicked {}", g.text(i)));
list.add(&pager);

// Icons with text, primary color for the selected segment.
let align = ButtonGroup::new(["Light", "Dark"])
    .icons([Icon::Sun, Icon::Moon])
    .variant(ButtonVariant::Ghost)
    .selected(1);
list.add(&align);
list.add(&ButtonGroup::new(["Off", "On"]).selected(0).enabled(false));
panel.add_at(&list, 16.0, 16.0);"#
}

fn split_button(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(16.0);
    let status = Label::new("Nothing yet");

    let save = SplitButton::new("Save").variant(ButtonVariant::Primary);
    let s = status.clone();
    save.on_click(move |_| s.set_text("Saved"));
    let (a, b) = (status.clone(), status.clone());
    save.set_menu(Some(
        Menu::new()
            .item(MenuItem::new("Save as…").on_click(move || a.set_text("Save as…")))
            .item(MenuItem::new("Save all").on_click(move || b.set_text("Saved all"))),
    ));
    list.add(&save);
    list.add(&status);

    // Any variant, size or icon; Down opens the menu from the keyboard.
    let row = Stack::horizontal().content_align(Align::Center);
    let merge = Menu::new().item(MenuItem::new("Squash and merge")).item(MenuItem::new("Rebase and merge"));
    row.add(&SplitButton::new("Merge").with_icon(Icon::Check).variant(ButtonVariant::Outline).menu(merge));
    let export = Menu::new().item(MenuItem::new("PDF")).item(MenuItem::new("PNG"));
    row.add(&SplitButton::new("Export").size(ControlSize::Small).menu(export));
    row.add(&SplitButton::new("Disabled").enabled(false));
    list.add(&row);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(16.0);
let status = Label::new("Nothing yet");

let save = SplitButton::new("Save").variant(ButtonVariant::Primary);
let s = status.clone();
save.on_click(move |_| s.set_text("Saved"));
let (a, b) = (status.clone(), status.clone());
save.set_menu(Some(
    Menu::new()
        .item(MenuItem::new("Save as…").on_click(move || a.set_text("Save as…")))
        .item(MenuItem::new("Save all").on_click(move || b.set_text("Saved all"))),
));
list.add(&save);
list.add(&status);

// Any variant, size or icon; Down opens the menu from the keyboard.
let row = Stack::horizontal().content_align(Align::Center);
let merge = Menu::new().item(MenuItem::new("Squash and merge")).item(MenuItem::new("Rebase and merge"));
row.add(&SplitButton::new("Merge").with_icon(Icon::Check).variant(ButtonVariant::Outline).menu(merge));
let export = Menu::new().item(MenuItem::new("PDF")).item(MenuItem::new("PNG"));
row.add(&SplitButton::new("Export").size(ControlSize::Small).menu(export));
row.add(&SplitButton::new("Disabled").enabled(false));
list.add(&row);
panel.add_at(&list, 16.0, 16.0);"#
}

fn switch_basic(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    list.add(&Switch::new("Notifications"));
    list.add(&Switch::new("").sides(Icon::Sun, Icon::Moon));
    list.add(&Switch::new("").sides("Off", "On").on(true));
    list.add(&Switch::new("View").sides("List", "Grid"));
    list.add(&Switch::new("Night mode").knob_icons(Icon::Sun, Icon::Moon));
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
list.add(&Switch::new("Notifications"));
list.add(&Switch::new("").sides(Icon::Sun, Icon::Moon));
list.add(&Switch::new("").sides("Off", "On").on(true));
list.add(&Switch::new("View").sides("List", "Grid"));
list.add(&Switch::new("Night mode").knob_icons(Icon::Sun, Icon::Moon));
panel.add_at(&list, 16.0, 16.0);"#
}

fn switch_sizes(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(12.0);
    for size in [ControlSize::Small, ControlSize::Medium, ControlSize::Large] {
        let row = Stack::horizontal().spacing(24.0);
        row.add(&Switch::new(format!("{size:?}")).size(size).on(true));
        row.add(&Switch::new("").size(size).knob_icons(Icon::Sun, Icon::Moon));
        row.add(&Switch::new("").size(size).sides("Off", "On"));
        list.add(&row);
    }
    // Disabled: faded, ignores clicks, keeps its state.
    let row = Stack::horizontal().spacing(24.0);
    row.add(&Switch::new("Disabled off").enabled(false));
    row.add(&Switch::new("Disabled on").on(true).enabled(false));
    list.add(&row);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(12.0);
for size in [ControlSize::Small, ControlSize::Medium, ControlSize::Large] {
    let row = Stack::horizontal().spacing(24.0);
    row.add(&Switch::new(format!("{size:?}")).size(size).on(true));
    row.add(&Switch::new("").size(size).knob_icons(Icon::Sun, Icon::Moon));
    row.add(&Switch::new("").size(size).sides("Off", "On"));
    list.add(&row);
}
// Disabled: faded, ignores clicks, keeps its state.
let row = Stack::horizontal().spacing(24.0);
row.add(&Switch::new("Disabled off").enabled(false));
row.add(&Switch::new("Disabled on").on(true).enabled(false));
list.add(&row);
panel.add_at(&list, 16.0, 16.0);"#
}

fn switch_settings(panel: &Panel) -> &'static str {
    // Label first, a description under it, and the track at the right edge.
    let list = Stack::vertical()
        .spacing(14.0)
        .width(Sizing::Fixed(420.0))
        .content_width(Sizing::Fill)
        .dividers(true);
    let status = Label::new("Wi-Fi: on");
    let wifi = Switch::new("Wi-Fi")
        .label_first(true)
        .description("Join known networks automatically")
        .on(true);
    let shown = status.clone();
    wifi.on_change(move |_, on| shown.set_text(format!("Wi-Fi: {}", if on { "on" } else { "off" })));
    list.add(&wifi);
    list.add(&Switch::new("Bluetooth").label_first(true).description("Visible to nearby devices"));
    list.add(&Switch::new("Airplane mode").label_first(true).size(ControlSize::Small));
    list.add(
        &Switch::new("Location")
            .label_first(true)
            .description("Managed by your organization")
            .on(true)
            .enabled(false),
    );
    list.add(&status);
    panel.add_at(&list, 16.0, 16.0);

    r#"// Label first, a description under it, and the track at the right edge.
let list = Stack::vertical()
    .spacing(14.0)
    .width(Sizing::Fixed(420.0))
    .content_width(Sizing::Fill)
    .dividers(true);
let status = Label::new("Wi-Fi: on");
let wifi = Switch::new("Wi-Fi")
    .label_first(true)
    .description("Join known networks automatically")
    .on(true);
let shown = status.clone();
wifi.on_change(move |_, on| shown.set_text(format!("Wi-Fi: {}", if on { "on" } else { "off" })));
list.add(&wifi);
list.add(&Switch::new("Bluetooth").label_first(true).description("Visible to nearby devices"));
list.add(&Switch::new("Airplane mode").label_first(true).size(ControlSize::Small));
list.add(
    &Switch::new("Location")
        .label_first(true)
        .description("Managed by your organization")
        .on(true)
        .enabled(false),
);
list.add(&status);
panel.add_at(&list, 16.0, 16.0);"#
}

fn choices_basic(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    list.add(&CheckBox::new("Remember me").checked(true));
    list.add(&CheckBox::new("Send reports"));
    let partial = CheckBox::new("Some files");
    partial.set_indeterminate(true);
    list.add(&partial);
    list.add(&RadioGroup::horizontal(["Small", "Medium", "Large"]).selected(1));
    let size = RadioGroup::vertical(["Light", "Dark", "System"]).selected(2);
    size.on_change(|group, _| println!("theme: {:?}", group.selected_text()));
    list.add(&size);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
list.add(&CheckBox::new("Remember me").checked(true));
list.add(&CheckBox::new("Send reports"));
let partial = CheckBox::new("Some files");
partial.set_indeterminate(true);
list.add(&partial);
list.add(&RadioGroup::horizontal(["Small", "Medium", "Large"]).selected(1));
let size = RadioGroup::vertical(["Light", "Dark", "System"]).selected(2);
size.on_change(|group, _| println!("theme: {:?}", group.selected_text()));
list.add(&size);
panel.add_at(&list, 16.0, 16.0);"#
}

fn check_states(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(12.0);
    let status = Label::new("Sync: Unchecked");

    // Tri-state: clicks cycle unchecked, checked, indeterminate.
    let sync = CheckBox::new("Sync (click to cycle three states)").tri_state(true);
    let shown = status.clone();
    sync.on_state_change(move |_, state| shown.set_text(format!("Sync: {state:?}")));
    list.add(&sync);
    list.add(&status);
    list.add(&CheckBox::new("Starts indeterminate").with_state(CheckState::Indeterminate));

    // Descriptions under the label.
    list.add(
        &CheckBox::new("Marketing emails")
            .description("News about products and features"),
    );
    list.add(
        &CheckBox::new("Security alerts")
            .description("Always on for admins")
            .checked(true)
            .enabled(false),
    );
    list.add(&CheckBox::new("Disabled").enabled(false));
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(12.0);
let status = Label::new("Sync: Unchecked");

// Tri-state: clicks cycle unchecked, checked, indeterminate.
let sync = CheckBox::new("Sync (click to cycle three states)").tri_state(true);
let shown = status.clone();
sync.on_state_change(move |_, state| shown.set_text(format!("Sync: {state:?}")));
list.add(&sync);
list.add(&status);
list.add(&CheckBox::new("Starts indeterminate").with_state(CheckState::Indeterminate));

// Descriptions under the label.
list.add(
    &CheckBox::new("Marketing emails")
        .description("News about products and features"),
);
list.add(
    &CheckBox::new("Security alerts")
        .description("Always on for admins")
        .checked(true)
        .enabled(false),
);
list.add(&CheckBox::new("Disabled").enabled(false));
panel.add_at(&list, 16.0, 16.0);"#
}

fn check_group(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(16.0);
    let status = Label::new("Checked: Email, Push");

    // "Select all" shows a dash while only some are checked.
    let channels = CheckGroup::vertical(["Email", "SMS", "Push", "Fax (unavailable)"])
        .select_all("All channels")
        .checked([0, 2])
        .disabled_options([3]);
    let shown = status.clone();
    channels.on_change(move |g| shown.set_text(format!("Checked: {}", g.checked_texts().join(", "))));
    list.add(&channels);
    list.add(&status);

    // Side by side, without "select all".
    list.add(&CheckGroup::horizontal(["Mon", "Tue", "Wed", "Thu", "Fri"]).checked([0, 2, 4]));
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(16.0);
let status = Label::new("Checked: Email, Push");

// "Select all" shows a dash while only some are checked.
let channels = CheckGroup::vertical(["Email", "SMS", "Push", "Fax (unavailable)"])
    .select_all("All channels")
    .checked([0, 2])
    .disabled_options([3]);
let shown = status.clone();
channels.on_change(move |g| shown.set_text(format!("Checked: {}", g.checked_texts().join(", "))));
list.add(&channels);
list.add(&status);

// Side by side, without "select all".
list.add(&CheckGroup::horizontal(["Mon", "Tue", "Wed", "Thu", "Fri"]).checked([0, 2, 4]));
panel.add_at(&list, 16.0, 16.0);"#
}

fn radio_options(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(20.0);

    // Descriptions, and an option that can't be picked (arrows skip it).
    let plan = RadioGroup::vertical(["Free", "Pro", "Enterprise"])
        .descriptions(["One project, community support", "Unlimited projects", "Contact sales first"])
        .disabled_options([2])
        .selected(0);
    list.add(&plan);

    // Cards: each option in a box, the selected one outlined.
    let shipping = RadioGroup::horizontal(["Standard", "Express", "Overnight"])
        .descriptions(["4-6 days, free", "2 days, $9", "Tomorrow, $25"])
        .cards(true)
        .selected(1);
    list.add(&shipping);

    list.add(&RadioGroup::horizontal(["Disabled", "Group"]).selected(0).enabled(false));
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(20.0);

// Descriptions, and an option that can't be picked (arrows skip it).
let plan = RadioGroup::vertical(["Free", "Pro", "Enterprise"])
    .descriptions(["One project, community support", "Unlimited projects", "Contact sales first"])
    .disabled_options([2])
    .selected(0);
list.add(&plan);

// Cards: each option in a box, the selected one outlined.
let shipping = RadioGroup::horizontal(["Standard", "Express", "Overnight"])
    .descriptions(["4-6 days, free", "2 days, $9", "Tomorrow, $25"])
    .cards(true)
    .selected(1);
list.add(&shipping);

list.add(&RadioGroup::horizontal(["Disabled", "Group"]).selected(0).enabled(false));
panel.add_at(&list, 16.0, 16.0);"#
}

fn radio_grid(panel: &Panel) -> &'static str {
    // A grid of options, three per row; Up/Down move a row at a time.
    let list = Stack::vertical().spacing(20.0);
    let size = RadioGroup::vertical(["XS", "S", "M", "L", "XL", "XXL"]).columns(3).selected(2);
    list.add(&size);
    let color = RadioGroup::vertical(["Red", "Green", "Blue", "Black"])
        .columns(2)
        .cards(true)
        .selected(3);
    list.add(&color);
    panel.add_at(&list, 16.0, 16.0);

    r#"// A grid of options, three per row; Up/Down move a row at a time.
let list = Stack::vertical().spacing(20.0);
let size = RadioGroup::vertical(["XS", "S", "M", "L", "XL", "XXL"]).columns(3).selected(2);
list.add(&size);
let color = RadioGroup::vertical(["Red", "Green", "Blue", "Black"])
    .columns(2)
    .cards(true)
    .selected(3);
list.add(&color);
panel.add_at(&list, 16.0, 16.0);"#
}
