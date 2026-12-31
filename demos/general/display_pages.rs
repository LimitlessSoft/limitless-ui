//! The examples for display widgets: labels, images, avatars, badges,
//! alerts, separators, code blocks, keyboard keys, stats, empty states
//! and breadcrumbs.

use std::time::Duration;

use limitless_ui::prelude::*;

use super::Variant;

// ---------------------------------------------------------------- Labels

pub const LABELS: &[Variant] = &[
    ("Basic", simple_label),
    ("Styles", label_styles),
    ("Wrapping", label_wrapping),
    ("Links & selection", label_links),
    ("Emoji", label_emoji),
    ("Scripts", label_scripts),
];

fn label_styles(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(10.0);
    list.add(&Label::heading("Heading 1", 1));
    list.add(&Label::heading("Heading 2", 2));
    list.add(&Label::heading("Heading 3", 3));
    list.add(&Label::heading("Heading 4", 4));
    list.add(&Label::new("Bold text").bold(true));
    list.add(&Label::new("Muted helper text").muted(true));
    list.add(&Label::new("Underlined").underline(true));
    list.add(&Label::new("$49.00").strikethrough(true).muted(true));
    list.add(&Label::new("Custom color and size").color(Color::rgb(0xD29922)).size(20.0));
    list.add(&Label::new("Two lines:\nthe second one").line_spacing(1.4));
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(10.0);
list.add(&Label::heading("Heading 1", 1));
list.add(&Label::heading("Heading 2", 2));
list.add(&Label::heading("Heading 3", 3));
list.add(&Label::heading("Heading 4", 4));
list.add(&Label::new("Bold text").bold(true));
list.add(&Label::new("Muted helper text").muted(true));
list.add(&Label::new("Underlined").underline(true));
list.add(&Label::new("$49.00").strikethrough(true).muted(true));
list.add(&Label::new("Custom color and size").color(Color::rgb(0xD29922)).size(20.0));
list.add(&Label::new("Two lines:\nthe second one").line_spacing(1.4));
panel.add_at(&list, 16.0, 16.0);"#
}

fn label_emoji(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(12.0);
    // From the system's emoji font, in any text and at any size.
    list.add(&Label::new("Party 🎉 pizza 🍕 rocket 🚀"));
    list.add(&Label::new("🦄 🌈 🔥").size(40.0));
    // Skin tones, flags, keycaps and families count as one character.
    list.add(&Label::new("👍🏽 🇷🇸 1️⃣ 🏳️‍🌈 👨‍👩‍👧").size(24.0));
    let field = TextBox::new();
    field.set_text("Type some more 😀❤️");
    list.add(&field);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(12.0);
// From the system's emoji font, in any text and at any size.
list.add(&Label::new("Party 🎉 pizza 🍕 rocket 🚀"));
list.add(&Label::new("🦄 🌈 🔥").size(40.0));
// Skin tones, flags, keycaps and families count as one character.
list.add(&Label::new("👍🏽 🇷🇸 1️⃣ 🏳️‍🌈 👨‍👩‍👧").size(24.0));
let field = TextBox::new();
field.set_text("Type some more 😀❤️");
list.add(&field);
panel.add_at(&list, 16.0, 16.0);"#
}

fn label_scripts(panel: &Panel) -> &'static str {
    let column = Stack::vertical().spacing(12.0).width(Sizing::Fixed(340.0)).content_width(Sizing::Fill);
    // Letters join, stack and change places, in fonts found for each script.
    let hellos =
        ["Здраво свете", "नमस्ते दुनिया", "হ্যালো বিশ্ব", "வணக்கம் உலகம்", "สวัสดีชาวโลก", "你好，世界", "こんにちは世界"];
    for hello in hellos {
        column.add(&Label::new(hello));
    }
    // From right to left: starts on the right, numbers and Latin in it don't.
    column.add(&Label::new("مرحبا بالعالم (limitless-ui 2026)").selectable(true));
    column.add(&Label::new("שלום עולם").size(24.0));
    let field = TextArea::new().rows(3).width(340.0).word_wrap(true);
    field.set_text("Both ways: مرحبا بالعالم, use the arrows.\nשלום עולם 123");
    column.add(&field);
    panel.add_at(&column, 16.0, 16.0);

    r#"let column = Stack::vertical().spacing(12.0).width(Sizing::Fixed(340.0)).content_width(Sizing::Fill);
// Letters join, stack and change places, in fonts found for each script.
let hellos = ["Здраво свете", "नमस्ते दुनिया", "হ্যালো বিশ্ব", "வணக்கம் உலகம்", "สวัสดีชาวโลก", "你好，世界", "こんにちは世界"];
for hello in hellos {
    column.add(&Label::new(hello));
}
// From right to left: starts on the right, numbers and Latin in it don't.
column.add(&Label::new("مرحبا بالعالم (limitless-ui 2026)").selectable(true));
column.add(&Label::new("שלום עולם").size(24.0));
let field = TextArea::new().rows(3).width(340.0).word_wrap(true);
field.set_text("Both ways: مرحبا بالعالم, use the arrows.\nשלום עולם 123");
column.add(&field);
panel.add_at(&column, 16.0, 16.0);"#
}

const LOREM: &str = "Labels can wrap to the width they are given, breaking at spaces. \
Very long words like supercalifragilisticexpialidocious are split when they would not fit at all.";

fn label_wrapping(panel: &Panel) -> &'static str {
    // A fixed-width column; Fill hands every label the full width.
    let column = Stack::vertical().spacing(14.0).width(Sizing::Fixed(280.0)).content_width(Sizing::Fill);
    column.add(&Label::new(LOREM).wrap(true));
    column.add(&Label::new(LOREM).wrap(true).max_lines(2).muted(true));
    column.add(&Label::new("a-very-long-file-name-that-does-not-fit.tar.gz").ellipsis(true));
    column.add(&Label::new("Centered").align(Align::Center).bold(true));
    column.add(&Label::new("Right aligned").align(Align::End));
    column.add(&Label::new(LOREM).wrap(true).align(Align::Center).size(13.0));
    panel.add_at(&column, 16.0, 16.0);

    r#"const LOREM: &str = "Labels can wrap to the width they are given, ...";
let column = Stack::vertical()
    .spacing(14.0)
    .width(Sizing::Fixed(280.0))
    .content_width(Sizing::Fill);
column.add(&Label::new(LOREM).wrap(true));
column.add(&Label::new(LOREM).wrap(true).max_lines(2).muted(true)); // ends in "…"
column.add(&Label::new("a-very-long-file-name-that-does-not-fit.tar.gz").ellipsis(true));
column.add(&Label::new("Centered").align(Align::Center).bold(true));
column.add(&Label::new("Right aligned").align(Align::End));
column.add(&Label::new(LOREM).wrap(true).align(Align::Center).size(13.0));
panel.add_at(&column, 16.0, 16.0);"#
}

fn label_links(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(12.0);
    let status = Label::new("Click a link (or Tab to one and press Enter).").muted(true);
    let row = Stack::horizontal().spacing(16.0);
    for name in ["Documentation", "Changelog", "GitHub"] {
        let link = Label::link(name);
        let s = status.clone();
        link.on_click(move |l| s.set_text(format!("Opened {}", l.text())));
        row.add(&link);
    }
    list.add(&row);
    list.add(&status);

    // Drag over it to select, Ctrl+C to copy, Ctrl+A for all of it.
    list.add(&Label::new("API key (select and copy):").muted(true));
    list.add(&Label::new("sk-live-3f9a77c1-04be-4d2e-9a51").selectable(true).color(Color::rgb(0x6A92F6)));
    let paste = TextBox::new().placeholder("Paste here");
    list.add(&paste);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(12.0);
let status = Label::new("Click a link (or Tab to one and press Enter).").muted(true);
let row = Stack::horizontal().spacing(16.0);
for name in ["Documentation", "Changelog", "GitHub"] {
    let link = Label::link(name);
    let s = status.clone();
    link.on_click(move |l| s.set_text(format!("Opened {}", l.text())));
    row.add(&link);
}
list.add(&row);
list.add(&status);

// Drag over it to select, Ctrl+C to copy, Ctrl+A for all of it.
list.add(&Label::new("API key (select and copy):").muted(true));
list.add(&Label::new("sk-live-3f9a77c1-04be-4d2e-9a51").selectable(true).color(Color::rgb(0x6A92F6)));
let paste = TextBox::new().placeholder("Paste here");
list.add(&paste);
panel.add_at(&list, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Images

fn image_effects(panel: &Panel) -> &'static str {
    let row = Stack::horizontal().spacing(16.0);
    // No pixels yet (or a file that failed to load): a placeholder box.
    row.add(&Image::placeholder());
    row.add(
        &Image::load_or_placeholder("does-not-exist.png")
            .width(Sizing::Fixed(120.0))
            .height(Sizing::Fixed(80.0))
            .radius(8.0),
    );
    // Click the picture to toggle grayscale.
    let photo = portrait(0x2E6BD6, 0xA9C8FF).width(Sizing::Fixed(80.0)).radius(8.0);
    let gray = std::cell::Cell::new(false);
    photo.on_click(move |img| {
        gray.set(!gray.get());
        img.set_grayscale(gray.get());
    });
    row.add(&photo);
    row.add(&portrait(0xD1612B, 0xFFD2B8).width(Sizing::Fixed(80.0)).grayscale(true).circle());
    row.add(&portrait(0x2DA44E, 0xB4F0C2).width(Sizing::Fixed(80.0)).opacity(0.4).radius(8.0));
    panel.add_at(&row, 16.0, 16.0);

    r#"let row = Stack::horizontal().spacing(16.0);
// No pixels yet (or a file that failed to load): a placeholder box.
row.add(&Image::placeholder());
row.add(
    &Image::load_or_placeholder("does-not-exist.png")
        .width(Sizing::Fixed(120.0))
        .height(Sizing::Fixed(80.0))
        .radius(8.0),
);
// Click the picture to toggle grayscale.
let photo = portrait(0x2E6BD6, 0xA9C8FF).width(Sizing::Fixed(80.0)).radius(8.0);
let gray = std::cell::Cell::new(false);
photo.on_click(move |img| {
    gray.set(!gray.get());
    img.set_grayscale(gray.get());
});
row.add(&photo);
row.add(&portrait(0xD1612B, 0xFFD2B8).width(Sizing::Fixed(80.0)).grayscale(true).circle());
row.add(&portrait(0x2DA44E, 0xB4F0C2).width(Sizing::Fixed(80.0)).opacity(0.4).radius(8.0));
panel.add_at(&row, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Avatars

pub const AVATARS: &[Variant] =
    &[("Initials", avatar_initials), ("Status & shapes", avatar_status), ("Groups", avatar_groups)];

const PEOPLE: [&str; 6] =
    ["Ada Lovelace", "Alan Turing", "Grace Hopper", "Linus Torvalds", "Margaret Hamilton", "Ken Thompson"];

fn avatar_initials(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(14.0);
    // No picture: initials on a color picked from the name.
    let names = Stack::horizontal();
    for name in PEOPLE {
        names.add(&Avatar::new(name));
    }
    list.add(&names);
    let sizes = Stack::horizontal().content_align(Align::Center);
    for size in [24.0, 32.0, 48.0, 64.0, 80.0] {
        sizes.add(&Avatar::new("Grace Hopper").size(size));
    }
    list.add(&sizes);
    // With a picture, and with a color of your own.
    let more = Stack::horizontal().content_align(Align::Center);
    more.add(&Avatar::new("Ada Lovelace").image(&portrait(0x8957E5, 0xD9C6FF)).size(56.0));
    more.add(&Avatar::new("Support Team").color(Color::rgb(0x1B7C83)).size(56.0));
    let who = Label::new("Click an avatar").muted(true);
    for avatar in [Avatar::new("Alan Turing").size(56.0), Avatar::new("Ken Thompson").size(56.0)] {
        let w = who.clone();
        avatar.on_click(move |a| w.set_text(format!("{} ({})", a.name(), a.initials())));
        more.add(&avatar);
    }
    more.add(&who);
    list.add(&more);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(14.0);
// No picture: initials on a color picked from the name.
let names = Stack::horizontal();
for name in ["Ada Lovelace", "Alan Turing", "Grace Hopper", "Linus Torvalds", "Margaret Hamilton", "Ken Thompson"] {
    names.add(&Avatar::new(name));
}
list.add(&names);
let sizes = Stack::horizontal().content_align(Align::Center);
for size in [24.0, 32.0, 48.0, 64.0, 80.0] {
    sizes.add(&Avatar::new("Grace Hopper").size(size));
}
list.add(&sizes);
// With a picture, and with a color of your own.
let more = Stack::horizontal().content_align(Align::Center);
more.add(&Avatar::new("Ada Lovelace").image(&portrait(0x8957E5, 0xD9C6FF)).size(56.0));
more.add(&Avatar::new("Support Team").color(Color::rgb(0x1B7C83)).size(56.0));
let who = Label::new("Click an avatar").muted(true);
for avatar in [Avatar::new("Alan Turing").size(56.0), Avatar::new("Ken Thompson").size(56.0)] {
    let w = who.clone();
    avatar.on_click(move |a| w.set_text(format!("{} ({})", a.name(), a.initials())));
    more.add(&avatar);
}
more.add(&who);
list.add(&more);
panel.add_at(&list, 16.0, 16.0);"#
}

fn avatar_status(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(16.0);
    let statuses = Stack::horizontal().spacing(16.0);
    for (name, status) in [
        ("Ada Lovelace", AvatarStatus::Online),
        ("Alan Turing", AvatarStatus::Away),
        ("Grace Hopper", AvatarStatus::Busy),
        ("Ken Thompson", AvatarStatus::Offline),
    ] {
        statuses.add(&Avatar::new(name).size(48.0).status(status));
    }
    list.add(&statuses);
    let shapes = Stack::horizontal().spacing(16.0);
    shapes.add(&Avatar::new("Circle Shape").size(56.0));
    shapes.add(&Avatar::new("Rounded Shape").size(56.0).shape(AvatarShape::Rounded).status(AvatarStatus::Online));
    shapes.add(&Avatar::new("Square Shape").size(56.0).shape(AvatarShape::Square));
    shapes.add(&Avatar::new("Ring Avatar").size(56.0).ring(3.0, Some(Color::rgb(0x4F7DF3))));
    list.add(&shapes);

    // A user row: avatar, name and role.
    let user = Stack::horizontal().content_align(Align::Center).spacing(10.0);
    let toggle = Avatar::new("Margaret Hamilton").size(40.0).status(AvatarStatus::Online);
    toggle.on_click(|a| {
        let next = if a.get_status() == AvatarStatus::Online { AvatarStatus::Busy } else { AvatarStatus::Online };
        a.set_status(next);
    });
    let text = Stack::vertical().spacing(0.0);
    text.add(&Label::new("Margaret Hamilton").bold(true));
    text.add(&Label::new("Click the avatar to change status").muted(true).size(13.0));
    user.add(&toggle);
    user.add(&text);
    list.add(&user);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(16.0);
let statuses = Stack::horizontal().spacing(16.0);
for (name, status) in [
    ("Ada Lovelace", AvatarStatus::Online),
    ("Alan Turing", AvatarStatus::Away),
    ("Grace Hopper", AvatarStatus::Busy),
    ("Ken Thompson", AvatarStatus::Offline),
] {
    statuses.add(&Avatar::new(name).size(48.0).status(status));
}
list.add(&statuses);
let shapes = Stack::horizontal().spacing(16.0);
shapes.add(&Avatar::new("Circle Shape").size(56.0));
shapes.add(&Avatar::new("Rounded Shape").size(56.0).shape(AvatarShape::Rounded).status(AvatarStatus::Online));
shapes.add(&Avatar::new("Square Shape").size(56.0).shape(AvatarShape::Square));
shapes.add(&Avatar::new("Ring Avatar").size(56.0).ring(3.0, Some(Color::rgb(0x4F7DF3))));
list.add(&shapes);

// A user row: avatar, name and role.
let user = Stack::horizontal().content_align(Align::Center).spacing(10.0);
let toggle = Avatar::new("Margaret Hamilton").size(40.0).status(AvatarStatus::Online);
toggle.on_click(|a| {
    let next = if a.get_status() == AvatarStatus::Online { AvatarStatus::Busy } else { AvatarStatus::Online };
    a.set_status(next);
});
let text = Stack::vertical().spacing(0.0);
text.add(&Label::new("Margaret Hamilton").bold(true));
text.add(&Label::new("Click the avatar to change status").muted(true).size(13.0));
user.add(&toggle);
user.add(&text);
list.add(&user);
panel.add_at(&list, 16.0, 16.0);"#
}

fn avatar_groups(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(18.0);
    // All of them, overlapping.
    let all = AvatarGroup::new();
    for name in PEOPLE {
        all.add(&Avatar::new(name));
    }
    list.add(&all);
    // At most three, then "+3".
    let some = AvatarGroup::new().size(40.0).overlap(14.0).max(3);
    for name in PEOPLE {
        some.add(&Avatar::new(name));
    }
    list.add(&some);
    // Bigger, with pictures mixed in, less overlap.
    let big = AvatarGroup::new().size(56.0).overlap(8.0).max(4);
    big.add(&Avatar::new("Ada Lovelace").image(&portrait(0x8957E5, 0xD9C6FF)));
    big.add(&Avatar::new("Alan Turing"));
    big.add(&Avatar::new("Grace Hopper").image(&portrait(0x2DA44E, 0xB4F0C2)));
    big.add(&Avatar::new("Linus Torvalds"));
    big.add(&Avatar::new("Ken Thompson"));
    list.add(&big);
    panel.add_at(&list, 16.0, 16.0);

    r#"const PEOPLE: [&str; 6] = ["Ada Lovelace", "Alan Turing", "Grace Hopper", "Linus Torvalds", "Margaret Hamilton", "Ken Thompson"];
let list = Stack::vertical().spacing(18.0);
// All of them, overlapping.
let all = AvatarGroup::new();
for name in PEOPLE {
    all.add(&Avatar::new(name));
}
list.add(&all);
// At most three, then "+3".
let some = AvatarGroup::new().size(40.0).overlap(14.0).max(3);
for name in PEOPLE {
    some.add(&Avatar::new(name));
}
list.add(&some);
// Bigger, with pictures mixed in, less overlap.
let big = AvatarGroup::new().size(56.0).overlap(8.0).max(4);
big.add(&Avatar::new("Ada Lovelace").image(&portrait(0x8957E5, 0xD9C6FF)));
big.add(&Avatar::new("Alan Turing"));
big.add(&Avatar::new("Grace Hopper").image(&portrait(0x2DA44E, 0xB4F0C2)));
big.add(&Avatar::new("Linus Torvalds"));
big.add(&Avatar::new("Ken Thompson"));
list.add(&big);
panel.add_at(&list, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Badges

pub const BADGES: &[Variant] = &[("Basic", badges), ("Variants", badge_variants), ("Tags & chips", badge_chips)];

fn badge_variants(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(12.0);
    let outline = Stack::horizontal();
    for kind in [BadgeKind::Neutral, BadgeKind::Accent, BadgeKind::Success, BadgeKind::Warning, BadgeKind::Error] {
        outline.add(&Badge::new(format!("{kind:?}")).kind(kind).outline(true));
    }
    list.add(&outline);

    let sizes = Stack::horizontal().content_align(Align::Center);
    sizes.add(&Badge::new("Small").size(BadgeSize::Small));
    sizes.add(&Badge::new("Medium").size(BadgeSize::Medium));
    sizes.add(&Badge::new("Large").size(BadgeSize::Large));
    sizes.add(&Badge::count(5).size(BadgeSize::Large).kind(BadgeKind::Error));
    list.add(&sizes);

    let icons = Stack::horizontal().content_align(Align::Center);
    icons.add(&Badge::new("Featured").icon(Icon::Star).kind(BadgeKind::Warning));
    icons.add(&Badge::new("Verified").icon(Icon::Check).kind(BadgeKind::Success).subtle(true));
    icons.add(&Badge::new("v2.4.0").square(true).kind(BadgeKind::Neutral));
    icons.add(&Badge::new("Online").with_dot(true).kind(BadgeKind::Success).subtle(true));
    icons.add(&Badge::new("Degraded").with_dot(true).kind(BadgeKind::Warning).outline(true));
    list.add(&icons);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(12.0);
let outline = Stack::horizontal();
for kind in [BadgeKind::Neutral, BadgeKind::Accent, BadgeKind::Success, BadgeKind::Warning, BadgeKind::Error] {
    outline.add(&Badge::new(format!("{kind:?}")).kind(kind).outline(true));
}
list.add(&outline);

let sizes = Stack::horizontal().content_align(Align::Center);
sizes.add(&Badge::new("Small").size(BadgeSize::Small));
sizes.add(&Badge::new("Medium").size(BadgeSize::Medium));
sizes.add(&Badge::new("Large").size(BadgeSize::Large));
sizes.add(&Badge::count(5).size(BadgeSize::Large).kind(BadgeKind::Error));
list.add(&sizes);

let icons = Stack::horizontal().content_align(Align::Center);
icons.add(&Badge::new("Featured").icon(Icon::Star).kind(BadgeKind::Warning));
icons.add(&Badge::new("Verified").icon(Icon::Check).kind(BadgeKind::Success).subtle(true));
icons.add(&Badge::new("v2.4.0").square(true).kind(BadgeKind::Neutral));
icons.add(&Badge::new("Online").with_dot(true).kind(BadgeKind::Success).subtle(true));
icons.add(&Badge::new("Degraded").with_dot(true).kind(BadgeKind::Warning).outline(true));
list.add(&icons);
panel.add_at(&list, 16.0, 16.0);"#
}

fn badge_chips(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(14.0);

    // Removable tags: the × hides one (Delete does too when focused).
    list.add(&Label::new("Tags").muted(true));
    let tags = Stack::horizontal();
    let removed = Label::new("").muted(true);
    for name in ["rust", "gui", "software-rendering", "no-deps"] {
        let tag = Badge::new(name).kind(BadgeKind::Neutral).square(true).removable(true);
        let r = removed.clone();
        tag.on_remove(move |b| r.set_text(format!("Removed \"{}\"", b.text())));
        tags.add(&tag);
    }
    list.add(&tags);
    list.add(&removed);

    // Filter chips: click (or Tab + Space) to toggle.
    list.add(&Label::new("Filters").muted(true));
    let chips = Stack::horizontal();
    let picked = Label::new("Showing: Open").muted(true);
    let all: std::rc::Rc<std::cell::RefCell<Vec<Badge>>> = Default::default();
    for (name, on) in [("Open", true), ("In review", false), ("Merged", false), ("Closed", false)] {
        let chip = Badge::new(name).selectable(true).selected(on);
        let (p, all2) = (picked.clone(), all.clone());
        chip.on_change(move |_, _| {
            let names: Vec<String> = all2.borrow().iter().filter(|b| b.is_selected()).map(|b| b.text()).collect();
            p.set_text(format!("Showing: {}", if names.is_empty() { "nothing".into() } else { names.join(", ") }));
        });
        all.borrow_mut().push(chip.clone());
        chips.add(&chip);
    }
    list.add(&chips);
    list.add(&picked);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(14.0);

// Removable tags: the × hides one (Delete does too when focused).
list.add(&Label::new("Tags").muted(true));
let tags = Stack::horizontal();
let removed = Label::new("").muted(true);
for name in ["rust", "gui", "software-rendering", "no-deps"] {
    let tag = Badge::new(name).kind(BadgeKind::Neutral).square(true).removable(true);
    let r = removed.clone();
    tag.on_remove(move |b| r.set_text(format!("Removed \"{}\"", b.text())));
    tags.add(&tag);
}
list.add(&tags);
list.add(&removed);

// Filter chips: click (or Tab + Space) to toggle.
list.add(&Label::new("Filters").muted(true));
let chips = Stack::horizontal();
let picked = Label::new("Showing: Open").muted(true);
let all: std::rc::Rc<std::cell::RefCell<Vec<Badge>>> = Default::default();
for (name, on) in [("Open", true), ("In review", false), ("Merged", false), ("Closed", false)] {
    let chip = Badge::new(name).selectable(true).selected(on);
    let (p, all2) = (picked.clone(), all.clone());
    chip.on_change(move |_, _| {
        let names: Vec<String> = all2.borrow().iter().filter(|b| b.is_selected()).map(|b| b.text()).collect();
        p.set_text(format!("Showing: {}", if names.is_empty() { "nothing".into() } else { names.join(", ") }));
    });
    all.borrow_mut().push(chip.clone());
    chips.add(&chip);
}
list.add(&chips);
list.add(&picked);
panel.add_at(&list, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Alerts

pub const ALERTS: &[Variant] = &[
    ("Basic", alerts),
    ("Styles", alert_styles),
    ("Actions", alert_actions),
    ("Compact & auto-dismiss", alert_compact),
];

fn alert_styles(panel: &Panel) -> &'static str {
    let list = Stack::vertical().width(Sizing::Fixed(440.0)).content_width(Sizing::Fill);
    for (style, kind) in [
        (AlertStyle::Subtle, AlertKind::Info),
        (AlertStyle::Filled, AlertKind::Success),
        (AlertStyle::Outline, AlertKind::Warning),
        (AlertStyle::Accent, AlertKind::Error),
    ] {
        list.add(
            &Alert::new("The quick brown fox jumps over the lazy dog.")
                .title(format!("{style:?}"))
                .kind(kind)
                .style(style),
        );
    }
    list.add(&Alert::new("No icon, filled, closable.").style(AlertStyle::Filled).show_icon(false).closable(true));
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().width(Sizing::Fixed(440.0)).content_width(Sizing::Fill);
for (style, kind) in [
    (AlertStyle::Subtle, AlertKind::Info),
    (AlertStyle::Filled, AlertKind::Success),
    (AlertStyle::Outline, AlertKind::Warning),
    (AlertStyle::Accent, AlertKind::Error),
] {
    list.add(&Alert::new("The quick brown fox jumps over the lazy dog.").title(format!("{style:?}")).kind(kind).style(style));
}
list.add(&Alert::new("No icon, filled, closable.").style(AlertStyle::Filled).show_icon(false).closable(true));
panel.add_at(&list, 16.0, 16.0);"#
}

fn alert_actions(panel: &Panel) -> &'static str {
    let list = Stack::vertical().width(Sizing::Fixed(440.0)).content_width(Sizing::Fill);
    let status = Label::new("").muted(true);
    let s = status.clone();
    let s2 = status.clone();
    let update = Alert::new("Version 2.1 is ready to install. It fixes the crash on startup.")
        .title("Update available")
        .style(AlertStyle::Accent)
        .action("Restart now", move |a| {
            s.set_text("Restarting…");
            a.close();
        })
        .action("Later", move |a| {
            s2.set_text("Reminding you tomorrow.");
            a.close();
        });
    list.add(&update);

    let s = status.clone();
    let quota = Alert::new("You have used 95% of your storage.")
        .kind(AlertKind::Warning)
        .closable(true)
        .action("Upgrade", move |_| s.set_text("Opening plans…"));
    list.add(&quota);
    list.add(&status);
    let reset = Button::new("Show again");
    let (u, q) = (update.clone(), quota.clone());
    reset.on_click(move |_| {
        u.set_visible(true);
        q.set_visible(true);
    });
    list.add(&reset);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().width(Sizing::Fixed(440.0)).content_width(Sizing::Fill);
let status = Label::new("").muted(true);
let s = status.clone();
let s2 = status.clone();
let update = Alert::new("Version 2.1 is ready to install. It fixes the crash on startup.")
    .title("Update available")
    .style(AlertStyle::Accent)
    .action("Restart now", move |a| {   // the first action is filled
        s.set_text("Restarting…");
        a.close();
    })
    .action("Later", move |a| {
        s2.set_text("Reminding you tomorrow.");
        a.close();
    });
list.add(&update);

let s = status.clone();
let quota = Alert::new("You have used 95% of your storage.")
    .kind(AlertKind::Warning)
    .closable(true)
    .action("Upgrade", move |_| s.set_text("Opening plans…"));
list.add(&quota);
list.add(&status);
let reset = Button::new("Show again");
let (u, q) = (update.clone(), quota.clone());
reset.on_click(move |_| {
    u.set_visible(true);
    q.set_visible(true);
});
list.add(&reset);
panel.add_at(&list, 16.0, 16.0);"#
}

fn alert_compact(panel: &Panel) -> &'static str {
    let list = Stack::vertical().width(Sizing::Fixed(440.0)).content_width(Sizing::Fill);
    list.add(&Alert::new("Your changes were saved.").title("Saved.").kind(AlertKind::Success).compact(true));
    list.add(
        &Alert::new("Two files could not be synced.")
            .title("Warning:")
            .kind(AlertKind::Warning)
            .compact(true)
            .closable(true),
    );

    // Closes itself after 5 seconds; hover to pause the countdown.
    let toast = Alert::new("This alert closes itself in 5 seconds. Hover it to pause.")
        .kind(AlertKind::Info)
        .compact(true)
        .auto_dismiss(Duration::from_secs(5));
    list.add(&toast);
    let again = Button::new("Show again");
    let t = toast.clone();
    again.on_click(move |_| t.set_visible(true));
    list.add(&again);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().width(Sizing::Fixed(440.0)).content_width(Sizing::Fill);
list.add(&Alert::new("Your changes were saved.").title("Saved.").kind(AlertKind::Success).compact(true));
list.add(&Alert::new("Two files could not be synced.").title("Warning:").kind(AlertKind::Warning).compact(true).closable(true));

// Closes itself after 5 seconds; hover to pause the countdown.
let toast = Alert::new("This alert closes itself in 5 seconds. Hover it to pause.")
    .kind(AlertKind::Info)
    .compact(true)
    .auto_dismiss(Duration::from_secs(5));
list.add(&toast);
let again = Button::new("Show again");
let t = toast.clone();
again.on_click(move |_| t.set_visible(true));
list.add(&again);
panel.add_at(&list, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Separators

pub const SEPARATORS: &[Variant] = &[("Basic", separators), ("Labels", separator_labels), ("Styles", separator_styles)];

fn separator_labels(panel: &Panel) -> &'static str {
    let form = Stack::vertical().spacing(10.0).width(Sizing::Fixed(320.0)).content_width(Sizing::Fill);
    form.add(&Button::new("Continue with GitHub"));
    form.add(&Separator::horizontal().label("OR"));
    form.add(&TextBox::new().placeholder("Email"));
    form.add(&Separator::horizontal().label("Advanced").label_align(Align::Start));
    form.add(&Label::new("Proxy, timeouts and retries.").muted(true));
    form.add(&Separator::horizontal().label("End of list").label_align(Align::End));

    let row = Stack::horizontal().height(Sizing::Fixed(120.0));
    row.add(&Label::new("Sign in"));
    row.add(&Separator::vertical().label("OR"));
    row.add(&Label::new("Sign up"));
    form.add(&row);
    panel.add_at(&form, 16.0, 16.0);

    r#"let form = Stack::vertical()
    .spacing(10.0)
    .width(Sizing::Fixed(320.0))
    .content_width(Sizing::Fill);
form.add(&Button::new("Continue with GitHub"));
form.add(&Separator::horizontal().label("OR"));
form.add(&TextBox::new().placeholder("Email"));
form.add(&Separator::horizontal().label("Advanced").label_align(Align::Start));
form.add(&Label::new("Proxy, timeouts and retries.").muted(true));
form.add(&Separator::horizontal().label("End of list").label_align(Align::End));

let row = Stack::horizontal().height(Sizing::Fixed(120.0));
row.add(&Label::new("Sign in"));
row.add(&Separator::vertical().label("OR"));
row.add(&Label::new("Sign up"));
form.add(&row);
panel.add_at(&form, 16.0, 16.0);"#
}

fn separator_styles(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(6.0).width(Sizing::Fixed(320.0)).content_width(Sizing::Fill);
    list.add(&Label::new("Solid").muted(true));
    list.add(&Separator::horizontal());
    list.add(&Label::new("Dashed, 2px").muted(true));
    list.add(&Separator::horizontal().style(SeparatorStyle::Dashed).thickness(2.0));
    list.add(&Label::new("Dotted, 3px, accent").muted(true));
    list.add(&Separator::horizontal().style(SeparatorStyle::Dotted).thickness(3.0).color(Color::rgb(0x4F7DF3)));
    list.add(&Label::new("Inset by 24 at both ends").muted(true));
    list.add(&Separator::horizontal().inset(24.0));
    list.add(&Label::new("Dashed with a label").muted(true));
    list.add(&Separator::horizontal().style(SeparatorStyle::Dashed).label("Page 2"));

    let bar = Stack::horizontal().height(Sizing::Fixed(32.0)).content_align(Align::Center);
    bar.add(&Button::new("Cut"));
    bar.add(&Button::new("Copy"));
    bar.add(&Separator::vertical().style(SeparatorStyle::Dotted).thickness(2.0));
    bar.add(&Button::new("Paste"));
    list.add(&bar);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical()
    .spacing(6.0)
    .width(Sizing::Fixed(320.0))
    .content_width(Sizing::Fill);
list.add(&Label::new("Solid").muted(true));
list.add(&Separator::horizontal());
list.add(&Label::new("Dashed, 2px").muted(true));
list.add(&Separator::horizontal().style(SeparatorStyle::Dashed).thickness(2.0));
list.add(&Label::new("Dotted, 3px, accent").muted(true));
list.add(&Separator::horizontal().style(SeparatorStyle::Dotted).thickness(3.0).color(Color::rgb(0x4F7DF3)));
list.add(&Label::new("Inset by 24 at both ends").muted(true));
list.add(&Separator::horizontal().inset(24.0));
list.add(&Label::new("Dashed with a label").muted(true));
list.add(&Separator::horizontal().style(SeparatorStyle::Dashed).label("Page 2"));

let bar = Stack::horizontal().height(Sizing::Fixed(32.0)).content_align(Align::Center);
bar.add(&Button::new("Cut"));
bar.add(&Button::new("Copy"));
bar.add(&Separator::vertical().style(SeparatorStyle::Dotted).thickness(2.0));
bar.add(&Button::new("Paste"));
list.add(&bar);
panel.add_at(&list, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Code blocks

pub const CODE_BLOCKS: &[Variant] =
    &[("Basic", code_blocks), ("Wrapping", code_wrapping), ("Diff", code_diff), ("Excerpt", code_excerpt)];

fn code_wrapping(panel: &Panel) -> &'static str {
    let code = "// Long lines wrap instead of scrolling sideways; only the first piece gets a number.\nlet config = Config::builder().name(\"limitless\").threads(8).retries(3).timeout(Duration::from_secs(30)).build()?;\nprintln!(\"{config:?}\");";
    let wrapped =
        CodeBlock::new(code).syntax(Syntax::rust()).title("wrapped").wrap(true).copy_button(true).width(420.0);
    panel.add_at(&wrapped, 16.0, 16.0);
    let scrolled = CodeBlock::new(code).syntax(Syntax::rust()).title("scrolls sideways").width(420.0);
    panel.add_at(&scrolled, 16.0, 230.0);

    r#"let code = "// Long lines wrap instead of scrolling sideways; ...\nlet config = Config::builder()...build()?;\n...";
let wrapped = CodeBlock::new(code)
    .syntax(Syntax::rust())
    .title("wrapped")
    .wrap(true)
    .copy_button(true)   // copies to the clipboard
    .width(420.0);
panel.add_at(&wrapped, 16.0, 16.0);
let scrolled = CodeBlock::new(code).syntax(Syntax::rust()).title("scrolls sideways").width(420.0);
panel.add_at(&scrolled, 16.0, 230.0);"#
}

fn code_diff(panel: &Panel) -> &'static str {
    let patch = "--- a/src/main.rs\n+++ b/src/main.rs\n@@ -1,6 +1,7 @@\n fn main() {\n-    let name = \"world\";\n-    println!(\"Hello, {}!\", name);\n+    let name = std::env::args().nth(1).unwrap_or(\"world\".into());\n+    println!(\"Hello, {name}!\");\n+    std::process::exit(0);\n }";
    let diff = CodeBlock::new(patch)
        .syntax(Syntax::rust())
        .diff(true)
        .title("main.rs.patch")
        .line_numbers(false)
        .copy_button(true)
        .width(520.0);
    panel.add_at(&diff, 16.0, 16.0);

    r#"let patch = "--- a/src/main.rs\n+++ b/src/main.rs\n@@ -1,6 +1,7 @@\n fn main() {\n-    let name = \"world\";\n...";
let diff = CodeBlock::new(patch)
    .syntax(Syntax::rust())
    .diff(true)            // + lines green, - lines red, @@ headers dim
    .title("main.rs.patch")
    .line_numbers(false)
    .copy_button(true)
    .width(520.0);
panel.add_at(&diff, 16.0, 16.0);"#
}

fn code_excerpt(panel: &Panel) -> &'static str {
    let code: String = (0..40).map(|i| format!("    let value_{i} = compute({i});\n")).collect();
    let excerpt = CodeBlock::new(code)
        .syntax(Syntax::rust())
        .title("lib.rs, lines 120-159")
        .first_line(120)
        .highlight_lines(&[131, 132])
        .max_rows(8)
        .width(420.0);
    panel.add_at(&excerpt, 16.0, 16.0);
    let jump = Stack::horizontal();
    for line in [120, 131, 150] {
        let button = Button::new(format!("Line {line}"));
        let e = excerpt.clone();
        button.on_click(move |_| e.scroll_to_line(line));
        jump.add(&button);
    }
    panel.add_at(&jump, 16.0, 260.0);

    r#"let excerpt = CodeBlock::new(code)
    .syntax(Syntax::rust())
    .title("lib.rs, lines 120-159")
    .first_line(120)              // numbers start at 120
    .highlight_lines(&[131, 132]) // by shown number
    .max_rows(8)
    .width(420.0);
panel.add_at(&excerpt, 16.0, 16.0);
let jump = Stack::horizontal();
for line in [120, 131, 150] {
    let button = Button::new(format!("Line {line}"));
    let e = excerpt.clone();
    button.on_click(move |_| e.scroll_to_line(line));
    jump.add(&button);
}
panel.add_at(&jump, 16.0, 260.0);"#
}

// ---------------------------------------------------------------- Keyboard keys

pub const KBDS: &[Variant] = &[("Shortcuts", kbd_shortcuts)];

fn kbd_shortcuts(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(10.0);
    for (keys, what) in [
        ("Ctrl+K", "Open the command palette"),
        ("Ctrl+Shift+P", "Show all commands"),
        ("Alt+F4", "Close the window"),
        ("Ctrl++", "Zoom in"),
        ("Esc", "Close a dialog"),
    ] {
        let row = Stack::horizontal().content_align(Align::Center).spacing(12.0);
        row.add(&Kbd::new(keys));
        row.add(&Label::new(what).muted(true));
        list.add(&row);
    }
    let row = Stack::horizontal().content_align(Align::Center).spacing(12.0);
    row.add(&Kbd::keys(&["G", "I"]).joiner("then"));
    row.add(&Label::new("Go to the inbox (a sequence)").muted(true));
    list.add(&row);
    let row = Stack::horizontal().content_align(Align::Center).spacing(12.0);
    row.add(&Label::new("Press"));
    row.add(&Kbd::new("Enter").size(11.0));
    row.add(&Label::new("to send, or"));
    row.add(&Kbd::new("Shift+Enter").size(11.0));
    row.add(&Label::new("for a new line."));
    list.add(&row);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(10.0);
for (keys, what) in [
    ("Ctrl+K", "Open the command palette"),
    ("Ctrl+Shift+P", "Show all commands"),
    ("Alt+F4", "Close the window"),
    ("Ctrl++", "Zoom in"),
    ("Esc", "Close a dialog"),
] {
    let row = Stack::horizontal().content_align(Align::Center).spacing(12.0);
    row.add(&Kbd::new(keys));
    row.add(&Label::new(what).muted(true));
    list.add(&row);
}
let row = Stack::horizontal().content_align(Align::Center).spacing(12.0);
row.add(&Kbd::keys(&["G", "I"]).joiner("then"));
row.add(&Label::new("Go to the inbox (a sequence)").muted(true));
list.add(&row);
let row = Stack::horizontal().content_align(Align::Center).spacing(12.0);
row.add(&Label::new("Press"));
row.add(&Kbd::new("Enter").size(11.0));
row.add(&Label::new("to send, or"));
row.add(&Kbd::new("Shift+Enter").size(11.0));
row.add(&Label::new("for a new line."));
list.add(&row);
panel.add_at(&list, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Stats

pub const STATS: &[Variant] = &[("Cards", stat_cards), ("Live", stat_live)];

fn stat_cards(panel: &Panel) -> &'static str {
    let grid = Stack::vertical().spacing(12.0);
    let top = Stack::horizontal().spacing(12.0);
    top.add(
        &Stat::new("Revenue", "$45,231")
            .icon(Icon::Chart)
            .delta(12.5)
            .caption("vs last month")
            .trend(&[31.0, 33.0, 32.0, 36.0, 39.0, 38.0, 45.0])
            .width(260.0),
    );
    top.add(&Stat::new("Active users", "2,350").icon(Icon::Star).delta(-3.2).caption("vs last week").width(260.0));
    grid.add(&top);
    let bottom = Stack::horizontal().spacing(12.0);
    // Down is good for churn: the arrow points down, but in green.
    bottom
        .add(&Stat::new("Churn", "2.1%").delta(-0.4).invert(true).trend(&[3.1, 2.9, 2.8, 2.5, 2.4, 2.1]).width(260.0));
    bottom.add(&Stat::new("Orders", "1,204").delta(0.0).delta_text("no change").caption("today").width(260.0));
    grid.add(&bottom);
    panel.add_at(&grid, 16.0, 16.0);

    r#"let grid = Stack::vertical().spacing(12.0);
let top = Stack::horizontal().spacing(12.0);
top.add(
    &Stat::new("Revenue", "$45,231")
        .icon(Icon::Chart)
        .delta(12.5)                 // ▲ 12.5% in green
        .caption("vs last month")
        .trend(&[31.0, 33.0, 32.0, 36.0, 39.0, 38.0, 45.0])
        .width(260.0),
);
top.add(&Stat::new("Active users", "2,350").icon(Icon::Star).delta(-3.2).caption("vs last week").width(260.0));
grid.add(&top);
let bottom = Stack::horizontal().spacing(12.0);
// Down is good for churn: the arrow points down, but in green.
bottom.add(
    &Stat::new("Churn", "2.1%")
        .delta(-0.4)
        .invert(true)
        .trend(&[3.1, 2.9, 2.8, 2.5, 2.4, 2.1])
        .width(260.0),
);
bottom.add(&Stat::new("Orders", "1,204").delta(0.0).delta_text("no change").caption("today").width(260.0));
grid.add(&bottom);
panel.add_at(&grid, 16.0, 16.0);"#
}

fn stat_live(panel: &Panel) -> &'static str {
    let visitors = Stat::new("Visitors right now", "120").icon(Icon::Chart).caption("vs a minute ago").width(280.0);
    let history = std::rc::Rc::new(std::cell::RefCell::new(vec![120.0f32]));
    let (v, h) = (visitors.clone(), history.clone());
    let tick = every(Duration::from_millis(1500), move || {
        let mut h = h.borrow_mut();
        let last = *h.last().unwrap();
        // A cheap wobble instead of real data.
        let next = (last + ((h.len() * 37 % 23) as f32 - 10.0)).max(10.0);
        h.push(next);
        if h.len() > 20 {
            h.remove(0);
        }
        v.set_value(format!("{next:.0}"));
        v.set_delta(Some((next - last) / last * 100.0));
        v.set_trend(&h);
    });
    let stop = Button::new("Stop updates");
    stop.on_click(move |b| {
        tick.stop();
        b.set_visible(false);
    });
    panel.add_at(&visitors, 16.0, 16.0);
    panel.add_at(&stop, 16.0, 150.0);

    r#"let visitors = Stat::new("Visitors right now", "120").icon(Icon::Chart).caption("vs a minute ago").width(280.0);
let history = std::rc::Rc::new(std::cell::RefCell::new(vec![120.0f32]));
let (v, h) = (visitors.clone(), history.clone());
let tick = every(Duration::from_millis(1500), move || {
    let mut h = h.borrow_mut();
    let last = *h.last().unwrap();
    // A cheap wobble instead of real data.
    let next = (last + ((h.len() * 37 % 23) as f32 - 10.0)).max(10.0);
    h.push(next);
    if h.len() > 20 {
        h.remove(0);
    }
    v.set_value(format!("{next:.0}"));
    v.set_delta(Some((next - last) / last * 100.0));
    v.set_trend(&h);
});
let stop = Button::new("Stop updates");
stop.on_click(move |b| {
    tick.stop();
    b.set_visible(false);
});
panel.add_at(&visitors, 16.0, 16.0);
panel.add_at(&stop, 16.0, 150.0);"#
}

// ---------------------------------------------------------------- Empty states

pub const EMPTY_STATES: &[Variant] = &[("Basic", empty_basic), ("Drop zone", empty_drop_zone)];

fn empty_basic(panel: &Panel) -> &'static str {
    let status = Label::new("").muted(true);
    let (s1, s2) = (status.clone(), status.clone());
    let empty = EmptyState::new("No projects yet")
        .icon(Icon::Layers)
        .description("Projects you create or are invited to will show up here.")
        .action("New project", move |_| s1.set_text("Creating a project…"))
        .action("Import", move |_| s2.set_text("Choose a file to import…"));
    let column = Stack::vertical().width(Sizing::Fixed(460.0)).content_width(Sizing::Fill);
    column.add(&empty);
    column.add(&status);
    panel.add_at(&column, 16.0, 16.0);

    let search = EmptyState::new("No results for \"qwerty\"")
        .icon(Icon::List)
        .description("Check the spelling or try fewer words.");
    panel.add_at(&search, 16.0, 300.0);

    r#"let status = Label::new("").muted(true);
let (s1, s2) = (status.clone(), status.clone());
let empty = EmptyState::new("No projects yet")
    .icon(Icon::Layers)
    .description("Projects you create or are invited to will show up here.")
    .action("New project", move |_| s1.set_text("Creating a project…"))
    .action("Import", move |_| s2.set_text("Choose a file to import…"));
let column = Stack::vertical().width(Sizing::Fixed(460.0)).content_width(Sizing::Fill);
column.add(&empty);
column.add(&status);
panel.add_at(&column, 16.0, 16.0);

let search = EmptyState::new("No results for \"qwerty\"")
    .icon(Icon::List)
    .description("Check the spelling or try fewer words.");
panel.add_at(&search, 16.0, 300.0);"#
}

fn empty_drop_zone(panel: &Panel) -> &'static str {
    let zone = EmptyState::new("Drop files here")
        .icon(Icon::Image)
        .description("PNG, BMP or PPM, up to 10 MB each.")
        .bordered(true)
        .action("Browse files", |_| println!("open a file dialog"));
    let column = Stack::vertical()
        .width(Sizing::Fixed(420.0))
        .height(Sizing::Fixed(260.0))
        .content_width(Sizing::Fill)
        .content_height(Sizing::Fill);
    column.add(&zone);
    panel.add_at(&column, 16.0, 16.0);

    r#"let zone = EmptyState::new("Drop files here")
    .icon(Icon::Image)
    .description("PNG, BMP or PPM, up to 10 MB each.")
    .bordered(true)   // dashed outline
    .action("Browse files", |_| println!("open a file dialog"));
// Given more room than it needs, the content stays centered.
let column = Stack::vertical()
    .width(Sizing::Fixed(420.0))
    .height(Sizing::Fixed(260.0))
    .content_width(Sizing::Fill)
    .content_height(Sizing::Fill);
column.add(&zone);
panel.add_at(&column, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Breadcrumbs

pub const BREADCRUMBS: &[Variant] = &[("Path", breadcrumbs_path), ("Collapsed", breadcrumbs_collapsed)];

fn breadcrumbs_path(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(14.0);
    let path = Breadcrumbs::new(&["Home", "Projects", "limitless-ui", "src"]).home_icon(Icon::Layout);
    let status = Label::new("Click a parent to go back; open a folder to go deeper.").muted(true);
    let s = status.clone();
    path.on_navigate(move |b, i| s.set_text(format!("Went to level {i}: {}", b.items().join(" / "))));
    list.add(&path);
    let folders = Stack::horizontal();
    for name in ["ui", "widgets", "render"] {
        let open = Button::new(format!("Open {name}"));
        let p = path.clone();
        open.on_click(move |_| p.push(name));
        folders.add(&open);
    }
    list.add(&folders);
    list.add(&status);
    list.add(&Breadcrumbs::new(&["docs", "guide", "widgets.md"]).separator("/"));
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(14.0);
let path = Breadcrumbs::new(&["Home", "Projects", "limitless-ui", "src"]).home_icon(Icon::Layout);
let status = Label::new("Click a parent to go back; open a folder to go deeper.").muted(true);
let s = status.clone();
// Clicking an item drops the ones after it, then calls back.
path.on_navigate(move |b, i| s.set_text(format!("Went to level {i}: {}", b.items().join(" / "))));
list.add(&path);
let folders = Stack::horizontal();
for name in ["ui", "widgets", "render"] {
    let open = Button::new(format!("Open {name}"));
    let p = path.clone();
    open.on_click(move |_| p.push(name));
    folders.add(&open);
}
list.add(&folders);
list.add(&status);
list.add(&Breadcrumbs::new(&["docs", "guide", "widgets.md"]).separator("/"));
panel.add_at(&list, 16.0, 16.0);"#
}

fn breadcrumbs_collapsed(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(14.0);
    // Only the first and the last two show; click "…" for the rest.
    let deep = Breadcrumbs::new(&["Home", "Company", "Engineering", "Platform", "Rendering", "Text"])
        .max_items(3)
        .trim_on_click(false);
    list.add(&deep);
    let reset = Button::new("Collapse again");
    let d = deep.clone();
    reset.on_click(move |_| d.set_items(&["Home", "Company", "Engineering", "Platform", "Rendering", "Text"]));
    list.add(&reset);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(14.0);
// Only the first and the last two show; click "…" for the rest.
let deep = Breadcrumbs::new(&["Home", "Company", "Engineering", "Platform", "Rendering", "Text"])
    .max_items(3)
    .trim_on_click(false);   // keep the trail when an item is clicked
list.add(&deep);
let reset = Button::new("Collapse again");
let d = deep.clone();
reset.on_click(move |_| d.set_items(&["Home", "Company", "Engineering", "Platform", "Rendering", "Text"]));
list.add(&reset);
panel.add_at(&list, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Moved from main.rs

fn simple_label(panel: &Panel) -> &'static str {
    let label = Label::new("Hello, world!");
    panel.add(&label);

    r#"let label = Label::new("Hello, world!");
panel.add(&label);"#
}

pub const IMAGES: &[Variant] = &[
    ("Image", image),
    ("Avatars", avatars),
    ("Placeholder & effects", image_effects),
    ("Drawing", drawing),
    ("Lines & dashes", lines),
];

fn lines(panel: &Panel) -> &'static str {
    let lines = Drawing::new(360.0, 230.0, |canvas, area| {
        let (blue, gray) = (theme::current().accent, theme::current().text_dim);
        let at = |x: f32, y: f32| Point::new(area.x + x, area.y + y);
        // Dashes, dots, and dashes with round ends.
        for (i, stroke) in [
            Stroke::new(2.0).dashed(8.0, 5.0),
            Stroke::new(4.0).cap(LineCap::Round).dashed(0.0, 9.0),
            Stroke::new(4.0).cap(LineCap::Round).dashed(10.0, 9.0),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 10.0 + i as f32 * 16.0;
            canvas.stroke_polyline(&[at(10.0, y), at(350.0, y)], false, stroke, gray);
        }
        // Corners: sharp, round and cut off.
        for (i, join) in [LineJoin::Miter, LineJoin::Round, LineJoin::Bevel].into_iter().enumerate() {
            let x = 20.0 + i as f32 * 115.0;
            let zigzag = [at(x, 130.0), at(x + 30.0, 70.0), at(x + 60.0, 130.0), at(x + 90.0, 90.0)];
            canvas.stroke_polyline(&zigzag, false, Stroke::new(12.0).join(join), blue);
        }
        // A closed outline, a dashed box, and the shadow of a box.
        let star = [at(60.0, 150.0), at(90.0, 215.0), at(20.0, 175.0), at(100.0, 175.0), at(30.0, 215.0)];
        canvas.stroke_polyline(&star, true, Stroke::new(3.0), Color { a: 140, ..blue });
        let drop = Rect::new(at(135.0, 155.0), Size::new(90.0, 60.0));
        canvas.stroke_dashed_rounded_rect(drop, 10.0, 2.0, Dash::new(6.0, 4.0), gray);
        let raised = Rect::new(at(255.0, 155.0), Size::new(80.0, 50.0));
        canvas.draw_shadow(raised, 10.0, theme::current().popup_shadow);
        canvas.fill_rounded_rect(raised, 10.0, theme::current().surface);
    });
    panel.add_at(&lines, 16.0, 16.0);

    r#"let lines = Drawing::new(360.0, 230.0, |canvas, area| {
    let (blue, gray) = (theme::current().accent, theme::current().text_dim);
    let at = |x: f32, y: f32| Point::new(area.x + x, area.y + y);
    // Dashes, dots, and dashes with round ends.
    for (i, stroke) in [
        Stroke::new(2.0).dashed(8.0, 5.0),
        Stroke::new(4.0).cap(LineCap::Round).dashed(0.0, 9.0),
        Stroke::new(4.0).cap(LineCap::Round).dashed(10.0, 9.0),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 10.0 + i as f32 * 16.0;
        canvas.stroke_polyline(&[at(10.0, y), at(350.0, y)], false, stroke, gray);
    }
    // Corners: sharp, round and cut off.
    for (i, join) in [LineJoin::Miter, LineJoin::Round, LineJoin::Bevel].into_iter().enumerate() {
        let x = 20.0 + i as f32 * 115.0;
        let zigzag = [at(x, 130.0), at(x + 30.0, 70.0), at(x + 60.0, 130.0), at(x + 90.0, 90.0)];
        canvas.stroke_polyline(&zigzag, false, Stroke::new(12.0).join(join), blue);
    }
    // A closed outline, a dashed box, and the shadow of a box.
    let star = [at(60.0, 150.0), at(90.0, 215.0), at(20.0, 175.0), at(100.0, 175.0), at(30.0, 215.0)];
    canvas.stroke_polyline(&star, true, Stroke::new(3.0), Color { a: 140, ..blue });
    let drop = Rect::new(at(135.0, 155.0), Size::new(90.0, 60.0));
    canvas.stroke_dashed_rounded_rect(drop, 10.0, 2.0, Dash::new(6.0, 4.0), gray);
    let raised = Rect::new(at(255.0, 155.0), Size::new(80.0, 50.0));
    canvas.draw_shadow(raised, 10.0, theme::current().popup_shadow);
    canvas.fill_rounded_rect(raised, 10.0, theme::current().surface);
});"#
}

fn drawing(panel: &Panel) -> &'static str {
    let light = Drawing::new(48.0, 120.0, |canvas, area| {
        canvas.fill_rounded_rect(area, 12.0, Color::rgb(0x2A2C33));
        for (i, color) in [0xF85149, 0xD29922, 0x3FB950].into_iter().enumerate() {
            let middle = Point::new(area.x + area.w / 2.0, area.y + 24.0 + i as f32 * 36.0);
            canvas.fill_circle(middle, 13.0, Color::rgb(color));
        }
    });
    panel.add_at(&light, 16.0, 16.0);

    r#"let light = Drawing::new(48.0, 120.0, |canvas, area| {
    canvas.fill_rounded_rect(area, 12.0, Color::rgb(0x2A2C33));
    for (i, color) in [0xF85149, 0xD29922, 0x3FB950].into_iter().enumerate() {
        let middle = Point::new(area.x + area.w / 2.0, area.y + 24.0 + i as f32 * 36.0);
        canvas.fill_circle(middle, 13.0, Color::rgb(color));
    }
});"#
}

fn image(panel: &Panel) -> &'static str {
    let gradient = Image::from_fn(64, 64, |x, y| Color::rgb(((x * 4) << 16 | (y * 4) << 8 | 0xC0) as u32))
        .width(Sizing::Fixed(160.0))
        .radius(12.0);
    panel.add(&gradient);

    r#"let gradient = Image::from_fn(64, 64, |x, y| Color::rgb(((x * 4) << 16 | (y * 4) << 8 | 0xC0) as u32))
    .width(Sizing::Fixed(160.0))
    .radius(12.0);
panel.add(&gradient);"#
}

/// A 96x96 head-and-shoulders silhouette on `background` (stands in for a photo).
pub fn portrait(background: u32, figure: u32) -> Image {
    Image::from_fn(96, 96, move |x, y| {
        let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
        let head = (x - 48.0).powi(2) + (y - 38.0).powi(2) < 18.0f32.powi(2);
        let shoulders = (x - 48.0).powi(2) / 34.0f32.powi(2) + (y - 100.0).powi(2) / 38.0f32.powi(2) < 1.0;
        Color::rgb(if head || shoulders { figure } else { background })
    })
    .fit(ImageFit::Cover)
}

fn avatars(panel: &Panel) -> &'static str {
    let list = Stack::vertical();

    // Same picture, different sizes: Cover keeps it filling the circle.
    let sizes = Stack::horizontal();
    for size in [24.0, 32.0, 48.0, 64.0] {
        sizes.add(&portrait(0x2E6BD6, 0xA9C8FF).width(Sizing::Fixed(size)).circle());
    }
    list.add(&sizes);

    // A ring around each, e.g. the panel color to separate overlapping ones.
    let people = Stack::horizontal();
    for (bg, fg) in [(0x8957E5, 0xD9C6FF), (0x2DA44E, 0xB4F0C2), (0xD1612B, 0xFFD2B8)] {
        people.add(&portrait(bg, fg).width(Sizing::Fixed(48.0)).circle().border(3.0, Color::rgb(0xFFFFFF)));
    }
    list.add(&people);

    // Rounded squares, and a "status" badge next to a name.
    let user = Stack::horizontal();
    user.add(&portrait(0x3A3F4B, 0xC9CED8).width(Sizing::Fixed(40.0)).radius(8.0));
    user.add(&Label::new("Ada Lovelace"));
    user.add(&Badge::dot().kind(BadgeKind::Success));
    list.add(&user);
    panel.add_at(&list, 16.0, 16.0);

    r#"// Any picture works; Image::load("ada.png")? for a real one.
fn portrait(background: u32, figure: u32) -> Image {
    Image::from_fn(96, 96, move |x, y| {
        let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
        let head = (x - 48.0).powi(2) + (y - 38.0).powi(2) < 18.0f32.powi(2);
        let shoulders = (x - 48.0).powi(2) / 34.0f32.powi(2) + (y - 100.0).powi(2) / 38.0f32.powi(2) < 1.0;
        Color::rgb(if head || shoulders { figure } else { background })
    })
    .fit(ImageFit::Cover)
}

let list = Stack::vertical();
let sizes = Stack::horizontal();
for size in [24.0, 32.0, 48.0, 64.0] {
    sizes.add(&portrait(0x2E6BD6, 0xA9C8FF).width(Sizing::Fixed(size)).circle());
}
list.add(&sizes);

let people = Stack::horizontal();
for (bg, fg) in [(0x8957E5, 0xD9C6FF), (0x2DA44E, 0xB4F0C2), (0xD1612B, 0xFFD2B8)] {
    people.add(&portrait(bg, fg).width(Sizing::Fixed(48.0)).circle().border(3.0, Color::rgb(0xFFFFFF)));
}
list.add(&people);

let user = Stack::horizontal();
user.add(&portrait(0x3A3F4B, 0xC9CED8).width(Sizing::Fixed(40.0)).radius(8.0));
user.add(&Label::new("Ada Lovelace"));
user.add(&Badge::dot().kind(BadgeKind::Success));
list.add(&user);
panel.add_at(&list, 16.0, 16.0);"#
}

fn badges(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    let solid = Stack::horizontal();
    let subtle = Stack::horizontal();
    for kind in [BadgeKind::Neutral, BadgeKind::Accent, BadgeKind::Success, BadgeKind::Warning, BadgeKind::Error] {
        solid.add(&Badge::new(format!("{kind:?}")).kind(kind));
        subtle.add(&Badge::new(format!("{kind:?}")).kind(kind).subtle(true));
    }
    list.add(&solid);
    list.add(&subtle);

    let counts = Stack::horizontal().content_align(Align::Center);
    let unread = Badge::count(3).kind(BadgeKind::Error);
    let more = Button::new("Add 40");
    let other = unread.clone();
    more.on_click(move |_| other.set_count(other.get_count().unwrap_or(0) + 40));
    counts.add(&Label::new("Inbox"));
    counts.add(&unread);
    counts.add(&more);
    list.add(&counts);

    let status = Stack::horizontal().content_align(Align::Center);
    status.add(&Badge::dot().kind(BadgeKind::Success));
    status.add(&Label::new("Online"));
    status.add(&Badge::new("Custom").color(Color::rgb(0x8957E5)));
    list.add(&status);

    // Badges attached to other widgets sit on their top-right corner.
    let attached = Stack::horizontal().content_align(Align::Center);
    let bell = Button::new("").with_icon(Icon::Bell);
    let alerts = Badge::count(7).kind(BadgeKind::Error);
    alerts.attach(&bell);
    let clear = alerts.clone();
    bell.on_click(move |_| clear.set_count(0));
    let save = Button::new("Save");
    Badge::dot().kind(BadgeKind::Warning).attach(&save);
    let beta = Label::new("Reports");
    Badge::new("Beta").kind(BadgeKind::Accent).attach(&beta);
    attached.add(&bell);
    attached.add(&save);
    attached.add(&beta);
    list.add(&attached);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
let solid = Stack::horizontal();
let subtle = Stack::horizontal();
for kind in [BadgeKind::Neutral, BadgeKind::Accent, BadgeKind::Success, BadgeKind::Warning, BadgeKind::Error] {
    solid.add(&Badge::new(format!("{kind:?}")).kind(kind));
    subtle.add(&Badge::new(format!("{kind:?}")).kind(kind).subtle(true));
}
list.add(&solid);
list.add(&subtle);

let counts = Stack::horizontal();
let unread = Badge::count(3).kind(BadgeKind::Error);
let more = Button::new("Add 40");
let other = unread.clone();
more.on_click(move |_| other.set_count(other.get_count().unwrap_or(0) + 40));
counts.add(&Label::new("Inbox"));
counts.add(&unread);
counts.add(&more);
list.add(&counts);

let status = Stack::horizontal();
status.add(&Badge::dot().kind(BadgeKind::Success));
status.add(&Label::new("Online"));
status.add(&Badge::new("Custom").color(Color::rgb(0x8957E5)));
list.add(&status);

// Badges attached to other widgets sit on their top-right corner.
let attached = Stack::horizontal();
let bell = Button::new("").with_icon(Icon::Bell);
let alerts = Badge::count(7).kind(BadgeKind::Error);
alerts.attach(&bell);
let clear = alerts.clone();
bell.on_click(move |_| clear.set_count(0));
let save = Button::new("Save");
Badge::dot().kind(BadgeKind::Warning).attach(&save);
let beta = Label::new("Reports");
Badge::new("Beta").kind(BadgeKind::Accent).attach(&beta);
attached.add(&bell);
attached.add(&save);
attached.add(&beta);
list.add(&attached);
panel.add_at(&list, 16.0, 16.0);"#
}

fn alerts(panel: &Panel) -> &'static str {
    let list = Stack::vertical().width(Sizing::Fixed(420.0)).content_width(Sizing::Fill);
    list.add(&Alert::new("A new version is available."));
    list.add(&Alert::new("Your changes were saved.").kind(AlertKind::Success));
    list.add(
        &Alert::new("Your trial ends in 3 days. Upgrade to keep your projects and settings.")
            .title("Heads up")
            .kind(AlertKind::Warning),
    );
    let error = Alert::new("Could not reach the server. Check your connection and try again.")
        .title("Connection lost")
        .kind(AlertKind::Error)
        .closable(true);
    let again = Button::new("Show again");
    again.set_visible(false);
    let (a, e) = (again.clone(), error.clone());
    error.on_close(move |_| a.set_visible(true));
    again.on_click(move |b| {
        e.set_visible(true);
        b.set_visible(false);
    });
    list.add(&error);
    list.add(&again);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().width(Sizing::Fixed(420.0)).content_width(Sizing::Fill);
list.add(&Alert::new("A new version is available."));
list.add(&Alert::new("Your changes were saved.").kind(AlertKind::Success));
list.add(
    &Alert::new("Your trial ends in 3 days. Upgrade to keep your projects and settings.")
        .title("Heads up")
        .kind(AlertKind::Warning),
);
let error = Alert::new("Could not reach the server. Check your connection and try again.")
    .title("Connection lost")
    .kind(AlertKind::Error)
    .closable(true);
let again = Button::new("Show again");
again.set_visible(false);
let (a, e) = (again.clone(), error.clone());
error.on_close(move |_| a.set_visible(true));
again.on_click(move |b| {
    e.set_visible(true);
    b.set_visible(false);
});
list.add(&error);
list.add(&again);
panel.add_at(&list, 16.0, 16.0);"#
}

fn separators(panel: &Panel) -> &'static str {
    let row = Stack::horizontal();
    let list = Stack::vertical();
    list.add(&Label::new("Above"));
    list.add(&Separator::horizontal().length(200.0));
    list.add(&Label::new("Below"));
    row.add(&list);
    row.add(&Separator::vertical().length(80.0));
    row.add(&Label::new("Beside"));
    panel.add_at(&row, 16.0, 16.0);

    r#"let row = Stack::horizontal();
let list = Stack::vertical();
list.add(&Label::new("Above"));
list.add(&Separator::horizontal().length(200.0));
list.add(&Label::new("Below"));
row.add(&list);
row.add(&Separator::vertical().length(80.0));
row.add(&Label::new("Beside"));
panel.add_at(&row, 16.0, 16.0);"#
}

fn code_blocks(panel: &Panel) -> &'static str {
    let sample = "use std::collections::HashMap;\n\nfn count_words(text: &str) -> HashMap<&str, usize> {\n    let mut counts = HashMap::new();\n    for word in text.split_whitespace() {\n        *counts.entry(word).or_insert(0) += 1;\n    }\n    counts\n}\n\nfn main() {\n    let counts = count_words(\"the cat and the hat\");\n    println!(\"{counts:?}\");\n}";
    let block =
        CodeBlock::new(sample).syntax(Syntax::rust()).title("words.rs").highlight_lines(&[6]).max_rows(9).width(460.0);
    block.on_copy(|_, code| println!("copied {} bytes", code.len()));
    panel.add_at(&block, 16.0, 16.0);

    let plain = CodeBlock::new("$ cargo run --release\n   Compiling words v0.1.0\n    Finished release in 1.2s")
        .line_numbers(false);
    plain.on_copy(|_, code| println!("copied {} bytes", code.len()));
    panel.add_at(&plain, 16.0, 330.0);

    r##"let block = CodeBlock::new(sample)
    .syntax(Syntax::rust())
    .title("words.rs")
    .highlight_lines(&[6])
    .max_rows(9)          // scrolls past 9 lines
    .width(460.0);
block.on_copy(|_, code| println!("copied {} bytes", code.len()));
panel.add_at(&block, 16.0, 16.0);

// No title: the copy button shows over the code on hover.
let plain = CodeBlock::new("$ cargo run --release\n...").line_numbers(false);
plain.on_copy(|_, code| println!("copied {} bytes", code.len()));
panel.add_at(&plain, 16.0, 330.0);"##
}
