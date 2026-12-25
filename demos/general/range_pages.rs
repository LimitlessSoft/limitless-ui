//! The examples for sliders, progress bars, ratings and loaders: one menu
//! entry each, with a few variants.

use std::time::Duration;

use limitless_ui::prelude::*;

use super::Variant;

// ---------------------------------------------------------------- Sliders

pub const SLIDERS: &[Variant] = &[
    ("Basic", slider_basic),
    ("Range", slider_range),
    ("Marks", slider_marks),
    ("Vertical", slider_vertical),
    ("States", slider_states),
];

fn slider_basic(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(16.0);
    let volume = Slider::new(0.0, 100.0)
        .step(5.0)
        .value(40.0)
        .length(280.0)
        .thumb_label(ThumbLabel::Active)
        .format(|v| format!("{v:.0}%"));
    let label = Label::new("Volume: 40%");
    let l = label.clone();
    volume.on_change(move |s, v| l.set_text(format!("Volume: {}", s.format_value(v))));
    list.add(&label);
    list.add(&volume);
    list.add(
        &Label::new("Arrows: one step, PageUp/PageDown or Shift+arrow: a page, Home/End: the ends")
            .color(theme::current().text_dim),
    );
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(16.0);
let volume = Slider::new(0.0, 100.0)
    .step(5.0)
    .value(40.0)
    .length(280.0)
    .thumb_label(ThumbLabel::Active) // bubble while dragging or focused
    .format(|v| format!("{v:.0}%"));
let label = Label::new("Volume: 40%");
let l = label.clone();
volume.on_change(move |s, v| l.set_text(format!("Volume: {}", s.format_value(v))));
list.add(&label);
list.add(&volume);
panel.add_at(&list, 16.0, 16.0);"#
}

fn slider_range(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(16.0);
    let price = RangeSlider::new(0.0, 1000.0)
        .step(10.0)
        .min_gap(50.0)
        .values(200.0, 650.0)
        .length(320.0)
        .thumb_label(ThumbLabel::Always)
        .format(|v| format!("${v:.0}"));
    let label = Label::new("$200 to $650");
    let l = label.clone();
    price.on_change(move |_, low, high| l.set_text(format!("${low:.0} to ${high:.0}")));
    let done = Label::new("Released at: -").color(theme::current().text_dim);
    let d = done.clone();
    price.on_change_end(move |_, low, high| d.set_text(format!("Released at: ${low:.0} to ${high:.0}")));
    list.add(&price);
    list.add(&label);
    list.add(&done);
    list.add(&Label::new("Tab moves from the low thumb to the high one").color(theme::current().text_dim));
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(16.0);
let price = RangeSlider::new(0.0, 1000.0)
    .step(10.0)
    .min_gap(50.0) // the ends stay at least $50 apart
    .values(200.0, 650.0)
    .length(320.0)
    .thumb_label(ThumbLabel::Always)
    .format(|v| format!("${v:.0}"));
let label = Label::new("$200 to $650");
let l = label.clone();
price.on_change(move |_, low, high| l.set_text(format!("${low:.0} to ${high:.0}")));
let done = Label::new("Released at: -");
let d = done.clone();
// Only once the user lets go, e.g. to run a search.
price.on_change_end(move |_, low, high| d.set_text(format!("Released at: ${low:.0} to ${high:.0}")));
list.add(&price);
list.add(&label);
list.add(&done);
panel.add_at(&list, 16.0, 16.0);"#
}

fn slider_marks(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(24.0);
    list.add(&Label::new("Ticks at every step"));
    list.add(&Slider::new(0.0, 10.0).step(1.0).value(3.0).ticks(true).length(300.0));
    list.add(&Label::new("Labelled marks"));
    list.add(
        &Slider::new(0.0, 100.0)
            .value(37.0)
            .marks([(0.0, "0°C"), (20.0, "20°C"), (37.0, "37°C"), (100.0, "100°C")])
            .length(300.0),
    );
    list.add(&Label::new("Only the marks can be picked"));
    let quality = Slider::new(0.0, 4.0)
        .marks([(0.0, "Low"), (1.0, "Medium"), (2.0, "High"), (4.0, "Ultra")])
        .snap_to_marks(true)
        .value(2.0)
        .length(300.0);
    list.add(&quality);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(24.0);
list.add(&Slider::new(0.0, 10.0).step(1.0).value(3.0).ticks(true).length(300.0));
list.add(
    &Slider::new(0.0, 100.0)
        .value(37.0)
        .marks([(0.0, "0°C"), (20.0, "20°C"), (37.0, "37°C"), (100.0, "100°C")])
        .length(300.0),
);
// Dragging jumps between marks; arrow keys go to the next one.
let quality = Slider::new(0.0, 4.0)
    .marks([(0.0, "Low"), (1.0, "Medium"), (2.0, "High"), (4.0, "Ultra")])
    .snap_to_marks(true)
    .value(2.0)
    .length(300.0);
list.add(&quality);
panel.add_at(&list, 16.0, 16.0);"#
}

fn slider_vertical(panel: &Panel) -> &'static str {
    let mixer = Stack::horizontal().spacing(24.0);
    for (i, level) in [70.0, 45.0, 85.0, 30.0].into_iter().enumerate() {
        let channel = Slider::new(-60.0, 6.0)
            .vertical()
            .length(180.0)
            .step(1.0)
            .value(level - 60.0)
            .thumb_label(ThumbLabel::Active)
            .format(|v| format!("{v:+.0} dB"));
        let column = Stack::vertical().spacing(8.0);
        column.add(&channel);
        column.add(&Label::new(format!("Ch {}", i + 1)));
        mixer.add(&column);
    }
    let band = RangeSlider::new(20.0, 20000.0).vertical().length(180.0).values(200.0, 8000.0).marks([
        (20.0, "20 Hz"),
        (10000.0, "10 kHz"),
        (20000.0, "20 kHz"),
    ]);
    mixer.add(&band);
    panel.add_at(&mixer, 16.0, 16.0);

    r#"let mixer = Stack::horizontal().spacing(24.0);
for (i, level) in [70.0, 45.0, 85.0, 30.0].into_iter().enumerate() {
    let channel = Slider::new(-60.0, 6.0)
        .vertical() // max at the top
        .length(180.0)
        .step(1.0)
        .value(level - 60.0)
        .thumb_label(ThumbLabel::Active) // the bubble sits left of the thumb
        .format(|v| format!("{v:+.0} dB"));
    let column = Stack::vertical().spacing(8.0);
    column.add(&channel);
    column.add(&Label::new(format!("Ch {}", i + 1)));
    mixer.add(&column);
}
let band = RangeSlider::new(20.0, 20000.0)
    .vertical()
    .length(180.0)
    .values(200.0, 8000.0)
    .marks([(20.0, "20 Hz"), (10000.0, "10 kHz"), (20000.0, "20 kHz")]);
mixer.add(&band);
panel.add_at(&mixer, 16.0, 16.0);"#
}

fn slider_states(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(16.0);
    let slider = Slider::new(0.0, 100.0).value(60.0).length(260.0);
    let toggle = Switch::new("Enabled").on(true);
    let s = slider.clone();
    toggle.on_change(move |_, on| s.set_enabled(on));
    list.add(&toggle);
    list.add(&slider);
    list.add(&Slider::new(0.0, 100.0).value(30.0).length(260.0).enabled(false));
    list.add(&Slider::new(0.0, 100.0).value(80.0).length(260.0).color(Color::rgb(0x3FB950)));
    list.add(&RangeSlider::new(0.0, 100.0).values(20.0, 70.0).length(260.0).color(Color::rgb(0xE0457B)));
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(16.0);
let slider = Slider::new(0.0, 100.0).value(60.0).length(260.0);
let toggle = Switch::new("Enabled").on(true);
let s = slider.clone();
toggle.on_change(move |_, on| s.set_enabled(on));
list.add(&toggle);
list.add(&slider);
// Disabled: faded, no pointer or keys, skipped by Tab.
list.add(&Slider::new(0.0, 100.0).value(30.0).length(260.0).enabled(false));
list.add(&Slider::new(0.0, 100.0).value(80.0).length(260.0).color(Color::rgb(0x3FB950)));
list.add(&RangeSlider::new(0.0, 100.0).values(20.0, 70.0).length(260.0).color(Color::rgb(0xE0457B)));
panel.add_at(&list, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Progress

pub const PROGRESS: &[Variant] = &[
    ("Kinds", progress_kinds),
    ("Striped", progress_striped),
    ("Steps", progress_steps),
    ("Rings", progress_rings),
    ("Vertical", progress_vertical),
];

fn progress_kinds(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(14.0);
    let kinds = [
        (ProgressKind::Accent, 0.45),
        (ProgressKind::Success, 1.0),
        (ProgressKind::Warning, 0.82),
        (ProgressKind::Error, 0.97),
        (ProgressKind::Neutral, 0.3),
    ];
    for (kind, value) in kinds {
        list.add(&ProgressBar::new().kind(kind).value(value).width(260.0).label(ProgressLabel::Outside));
    }
    // Small, medium and large, by thickness.
    for height in [4.0, 8.0, 12.0] {
        list.add(&ProgressBar::new().value(0.6).width(260.0).height(height));
    }
    list.add(&ProgressBar::new().indeterminate(true).width(260.0));
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(14.0);
let kinds = [
    (ProgressKind::Accent, 0.45),
    (ProgressKind::Success, 1.0),
    (ProgressKind::Warning, 0.82),
    (ProgressKind::Error, 0.97),
    (ProgressKind::Neutral, 0.3),
];
for (kind, value) in kinds {
    list.add(&ProgressBar::new().kind(kind).value(value).width(260.0).label(ProgressLabel::Outside));
}
// Small, medium and large, by thickness.
for height in [4.0, 8.0, 12.0] {
    list.add(&ProgressBar::new().value(0.6).width(260.0).height(height));
}
list.add(&ProgressBar::new().indeterminate(true).width(260.0));
panel.add_at(&list, 16.0, 16.0);"#
}

fn progress_striped(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(16.0);
    list.add(&ProgressBar::new().value(0.6).width(300.0).height(12.0).striped(true));
    list.add(&ProgressBar::new().value(0.4).width(300.0).height(12.0).animated(true).kind(ProgressKind::Success));
    let upload = ProgressBar::new()
        .value(0.35)
        .width(300.0)
        .label(ProgressLabel::Inside)
        .animated(true)
        .format(|v| format!("Uploading {:.0}%", v * 100.0));
    list.add(&upload);
    // A video player: watched, and loaded ahead of it.
    list.add(&ProgressBar::new().value(0.3).buffer(0.65).width(300.0).height(6.0));
    let row = Stack::horizontal();
    for (text, step) in [("-10%", -0.1), ("+10%", 0.1)] {
        let button = Button::new(text);
        let u = upload.clone();
        button.on_click(move |_| u.set_value(u.get() + step));
        row.add(&button);
    }
    list.add(&row);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(16.0);
list.add(&ProgressBar::new().value(0.6).width(300.0).height(12.0).striped(true));
list.add(&ProgressBar::new().value(0.4).width(300.0).height(12.0).animated(true).kind(ProgressKind::Success));
let upload = ProgressBar::new()
    .value(0.35)
    .width(300.0)
    .label(ProgressLabel::Inside) // grows tall enough for the text
    .animated(true)
    .format(|v| format!("Uploading {:.0}%", v * 100.0));
list.add(&upload);
// A video player: watched, and loaded ahead of it.
list.add(&ProgressBar::new().value(0.3).buffer(0.65).width(300.0).height(6.0));
let row = Stack::horizontal();
for (text, step) in [("-10%", -0.1), ("+10%", 0.1)] {
    let button = Button::new(text);
    let u = upload.clone();
    button.on_click(move |_| u.set_value(u.get() + step));
    row.add(&button);
}
list.add(&row);
panel.add_at(&list, 16.0, 16.0);"#
}

fn progress_steps(panel: &Panel) -> &'static str {
    const STEPS: u64 = 5;
    let list = Stack::vertical().spacing(16.0);
    let steps = ProgressBar::new()
        .segments(STEPS as u32)
        .width(320.0)
        .height(8.0)
        .label(ProgressLabel::Outside)
        .format(|v| format!("Step {:.0} of 5", v * 5.0));
    steps.set_progress(2, STEPS);
    let status = Label::new("");
    let s = status.clone();
    steps.on_complete(move |_| s.set_text("All done!"));
    let done = std::rc::Rc::new(std::cell::Cell::new(2));
    let row = Stack::horizontal();
    for (text, delta) in [("Back", -1i64), ("Next", 1)] {
        let button = Button::new(text);
        let (p, d, s) = (steps.clone(), done.clone(), status.clone());
        button.on_click(move |_| {
            d.set((d.get() as i64 + delta).clamp(0, STEPS as i64) as u64);
            p.set_progress(d.get(), STEPS);
            if d.get() < STEPS {
                s.set_text("");
            }
        });
        row.add(&button);
    }
    list.add(&steps);
    list.add(&row);
    list.add(&status);
    list.add(&ProgressBar::new().segments(10).value(0.73).width(320.0).height(14.0).kind(ProgressKind::Warning));
    panel.add_at(&list, 16.0, 16.0);

    r#"const STEPS: u64 = 5;
let list = Stack::vertical().spacing(16.0);
let steps = ProgressBar::new()
    .segments(STEPS as u32) // one block per step
    .width(320.0)
    .height(8.0)
    .label(ProgressLabel::Outside)
    .format(|v| format!("Step {:.0} of 5", v * 5.0));
steps.set_progress(2, STEPS);
let status = Label::new("");
let s = status.clone();
steps.on_complete(move |_| s.set_text("All done!"));
let done = Rc::new(Cell::new(2));
let row = Stack::horizontal();
for (text, delta) in [("Back", -1i64), ("Next", 1)] {
    let button = Button::new(text);
    let (p, d, s) = (steps.clone(), done.clone(), status.clone());
    button.on_click(move |_| {
        d.set((d.get() as i64 + delta).clamp(0, STEPS as i64) as u64);
        p.set_progress(d.get(), STEPS);
        if d.get() < STEPS {
            s.set_text("");
        }
    });
    row.add(&button);
}
list.add(&steps);
list.add(&row);
list.add(&status);
// Partly filled blocks show the fraction too.
list.add(&ProgressBar::new().segments(10).value(0.73).width(320.0).height(14.0).kind(ProgressKind::Warning));
panel.add_at(&list, 16.0, 16.0);"#
}

fn progress_rings(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(20.0);
    let row = Stack::horizontal().spacing(20.0);
    row.add(&ProgressRing::new().value(0.25));
    row.add(&ProgressRing::new().value(0.6).size(64.0).show_label(true));
    row.add(&ProgressRing::new().value(1.0).size(64.0).kind(ProgressKind::Success).show_label(true));
    row.add(&ProgressRing::new().value(0.9).size(64.0).thickness(10.0).kind(ProgressKind::Error).show_label(true));
    row.add(&ProgressRing::new().indeterminate(true).size(40.0).thickness(4.0));
    list.add(&row);
    let storage = ProgressRing::new()
        .size(96.0)
        .thickness(12.0)
        .value(0.42)
        .show_label(true)
        .format(|v| format!("{:.0} GB", v * 256.0));
    let slider = Slider::new(0.0, 1.0).value(0.42).length(220.0);
    let r = storage.clone();
    slider.on_change(move |_, v| {
        r.set_value(v as f32);
        r.set_kind(if v > 0.9 {
            ProgressKind::Error
        } else if v > 0.75 {
            ProgressKind::Warning
        } else {
            ProgressKind::Accent
        });
    });
    list.add(&storage);
    list.add(&slider);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(20.0);
let row = Stack::horizontal().spacing(20.0);
row.add(&ProgressRing::new().value(0.25));
row.add(&ProgressRing::new().value(0.6).size(64.0).show_label(true));
row.add(&ProgressRing::new().value(1.0).size(64.0).kind(ProgressKind::Success).show_label(true));
row.add(&ProgressRing::new().value(0.9).size(64.0).thickness(10.0).kind(ProgressKind::Error).show_label(true));
row.add(&ProgressRing::new().indeterminate(true).size(40.0).thickness(4.0));
list.add(&row);
let storage = ProgressRing::new()
    .size(96.0)
    .thickness(12.0)
    .value(0.42)
    .show_label(true)
    .format(|v| format!("{:.0} GB", v * 256.0));
let slider = Slider::new(0.0, 1.0).value(0.42).length(220.0);
let r = storage.clone();
slider.on_change(move |_, v| {
    r.set_value(v as f32);
    r.set_kind(if v > 0.9 { ProgressKind::Error } else if v > 0.75 { ProgressKind::Warning } else { ProgressKind::Accent });
});
list.add(&storage);
list.add(&slider);
panel.add_at(&list, 16.0, 16.0);"#
}

fn progress_vertical(panel: &Panel) -> &'static str {
    let row = Stack::horizontal().spacing(24.0);
    let levels = [
        (0.3, ProgressKind::Accent),
        (0.55, ProgressKind::Success),
        (0.8, ProgressKind::Warning),
        (0.95, ProgressKind::Error),
    ];
    for (value, kind) in levels {
        row.add(
            &ProgressBar::new()
                .vertical()
                .width(160.0)
                .height(10.0)
                .value(value)
                .kind(kind)
                .label(ProgressLabel::Outside),
        );
    }
    row.add(
        &ProgressBar::new().vertical().width(160.0).height(14.0).segments(8).value(0.6).color(Color::rgb(0x8B5CF6)),
    );
    row.add(&ProgressBar::new().vertical().width(160.0).height(8.0).indeterminate(true));
    panel.add_at(&row, 16.0, 16.0);

    r#"let row = Stack::horizontal().spacing(24.0);
let levels = [(0.3, ProgressKind::Accent), (0.55, ProgressKind::Success), (0.8, ProgressKind::Warning), (0.95, ProgressKind::Error)];
for (value, kind) in levels {
    // Fills from the bottom; the label goes underneath.
    row.add(&ProgressBar::new().vertical().width(160.0).height(10.0).value(value).kind(kind).label(ProgressLabel::Outside));
}
row.add(&ProgressBar::new().vertical().width(160.0).height(14.0).segments(8).value(0.6).color(Color::rgb(0x8B5CF6)));
row.add(&ProgressBar::new().vertical().width(160.0).height(8.0).indeterminate(true));
panel.add_at(&row, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Ratings

pub const RATINGS: &[Variant] =
    &[("Basic", ratings_basic), ("Icons & Colors", ratings_look), ("Labels", ratings_labels)];

fn ratings_basic(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    let rating = Rating::new().half(true).value(3.5);
    let label = Label::new("3.5 of 5");
    let l = label.clone();
    rating.on_change(move |r, v| l.set_text(format!("{v} of {}", r.star_count())));
    list.add(&rating);
    list.add(&label);
    list.add(&Rating::new().count(10).star_size(16.0).value(7.0));
    list.add(&Rating::new().read_only(true).value(3.7).color(Color::rgb(0xF5B428)));
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
let rating = Rating::new().half(true).value(3.5);
let label = Label::new("3.5 of 5");
let l = label.clone();
rating.on_change(move |r, v| l.set_text(format!("{v} of {}", r.star_count())));
list.add(&rating);
list.add(&label);
list.add(&Rating::new().count(10).star_size(16.0).value(7.0));
list.add(&Rating::new().read_only(true).value(3.7).color(Color::rgb(0xF5B428)));
panel.add_at(&list, 16.0, 16.0);"#
}

fn ratings_look(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(14.0);
    list.add(&Rating::new().icon(Icon::Heart).value(4.0).color(Color::rgb(0xE0457B)));
    list.add(&Rating::new().icon(Icon::Sun).count(3).value(2.0).color(Color::rgb(0xF5B428)).gap(10.0));
    let (red, amber, green) = (Color::rgb(0xF85149), Color::rgb(0xD29922), Color::rgb(0x3FB950));
    list.add(&Rating::new().value(2.0).scale_colors([red, amber, green]).show_value(true));
    list.add(&Rating::new().value(4.5).half(true).empty_color(Color::rgb(0x2A2C33)).color(Color::rgb(0xF5B428)));
    for size in [ControlSize::Small, ControlSize::Medium, ControlSize::Large] {
        list.add(&Rating::new().control_size(size).value(3.0));
    }
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(14.0);
list.add(&Rating::new().icon(Icon::Heart).value(4.0).color(Color::rgb(0xE0457B)));
list.add(&Rating::new().icon(Icon::Sun).count(3).value(2.0).color(Color::rgb(0xF5B428)).gap(10.0));
// Low scores red, middling amber, high green (try hovering).
let (red, amber, green) = (Color::rgb(0xF85149), Color::rgb(0xD29922), Color::rgb(0x3FB950));
list.add(&Rating::new().value(2.0).scale_colors([red, amber, green]).show_value(true));
list.add(&Rating::new().value(4.5).half(true).empty_color(Color::rgb(0x2A2C33)).color(Color::rgb(0xF5B428)));
for size in [ControlSize::Small, ControlSize::Medium, ControlSize::Large] {
    list.add(&Rating::new().control_size(size).value(3.0));
}
panel.add_at(&list, 16.0, 16.0);"#
}

fn ratings_labels(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(14.0);
    // Hovering shows the word for the star under the pointer.
    list.add(&Rating::new().labels(["Terrible", "Bad", "Okay", "Good", "Excellent"]).value(4.0));
    list.add(&Rating::new().half(true).show_value(true).value(2.5));
    list.add(&Label::new("Clicking the same star again keeps it:").color(theme::current().text_dim));
    list.add(&Rating::new().clearable(false).value(3.0));
    list.add(&Label::new("Disabled and read-only:").color(theme::current().text_dim));
    list.add(&Rating::new().enabled(false).value(2.0));
    list.add(&Rating::new().read_only(true).value(4.3).show_value(true).star_size(16.0));
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(14.0);
// Hovering shows the word for the star under the pointer.
list.add(&Rating::new().labels(["Terrible", "Bad", "Okay", "Good", "Excellent"]).value(4.0));
list.add(&Rating::new().half(true).show_value(true).value(2.5));
// Clicking the same star again keeps it.
list.add(&Rating::new().clearable(false).value(3.0));
list.add(&Rating::new().enabled(false).value(2.0));
list.add(&Rating::new().read_only(true).value(4.3).show_value(true).star_size(16.0));
panel.add_at(&list, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Loaders

pub const LOADERS: &[Variant] = &[("Kinds", loader_kinds), ("Options", loader_options), ("Skeleton", loader_skeleton)];

fn loader_kinds(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(16.0);
    let row = Stack::horizontal().spacing(24.0);
    let kinds = [
        LoaderKind::Spinner,
        LoaderKind::Dots,
        LoaderKind::Bars,
        LoaderKind::Pulse,
        LoaderKind::Spokes,
        LoaderKind::Bounce,
        LoaderKind::Orbit,
    ];
    for kind in kinds {
        row.add(&Loader::new().kind(kind));
    }
    list.add(&row);
    list.add(&Loader::new().size(16.0).label("Loading..."));
    list.add(&Loader::new().kind(LoaderKind::Dots).size(12.0).speed(1.5).color(Color::rgb(0x3FB950)));
    let busy = Loader::new().kind(LoaderKind::Bars).label("Syncing");
    let toggle = Button::new("Stop");
    let b = busy.clone();
    toggle.on_click(move |this| {
        if b.is_running() {
            b.stop();
            this.set_text("Start");
        } else {
            b.start();
            this.set_text("Stop");
        }
    });
    list.add(&busy);
    list.add(&toggle);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(16.0);
let row = Stack::horizontal().spacing(24.0);
let kinds = [
    LoaderKind::Spinner,
    LoaderKind::Dots,
    LoaderKind::Bars,
    LoaderKind::Pulse,
    LoaderKind::Spokes,
    LoaderKind::Bounce,
    LoaderKind::Orbit,
];
for kind in kinds {
    row.add(&Loader::new().kind(kind));
}
list.add(&row);
list.add(&Loader::new().size(16.0).label("Loading..."));
list.add(&Loader::new().kind(LoaderKind::Dots).size(12.0).speed(1.5).color(Color::rgb(0x3FB950)));
let busy = Loader::new().kind(LoaderKind::Bars).label("Syncing");
let toggle = Button::new("Stop");
let b = busy.clone();
toggle.on_click(move |this| {
    if b.is_running() {
        b.stop();
        this.set_text("Start");
    } else {
        b.start();
        this.set_text("Stop");
    }
});
list.add(&busy);
list.add(&toggle);
panel.add_at(&list, 16.0, 16.0);"#
}

fn loader_options(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(20.0);
    let sizes = Stack::horizontal().spacing(24.0);
    for size in [ControlSize::Small, ControlSize::Medium, ControlSize::Large] {
        sizes.add(&Loader::new().control_size(size));
        sizes.add(&Loader::new().kind(LoaderKind::Spokes).control_size(size));
    }
    list.add(&sizes);
    let styles = Stack::horizontal().spacing(24.0);
    styles.add(&Loader::new().size(36.0).thickness(2.0));
    styles.add(&Loader::new().size(36.0).thickness(8.0).track(false).color(Color::rgb(0xE0457B)));
    styles.add(&Loader::new().kind(LoaderKind::Orbit).size(36.0).speed(0.5));
    styles.add(&Loader::new().kind(LoaderKind::Bounce).size(28.0).label("Fetching").label_below(true));
    list.add(&styles);
    // Waits 600 ms before showing, so quick work never flashes a spinner.
    let delayed = Loader::new().delay(Duration::from_millis(600)).label("Saving").running(false);
    let save = Button::new("Save (quick)");
    let d = delayed.clone();
    save.on_click(move |_| {
        d.start();
        let d = d.clone();
        after(Duration::from_millis(300), move || d.stop());
    });
    let slow = Button::new("Save (slow)");
    let d = delayed.clone();
    slow.on_click(move |_| {
        d.start();
        let d = d.clone();
        after(Duration::from_millis(2500), move || d.stop());
    });
    let row = Stack::horizontal();
    row.add(&save);
    row.add(&slow);
    list.add(&row);
    list.add(&delayed);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(20.0);
let sizes = Stack::horizontal().spacing(24.0);
for size in [ControlSize::Small, ControlSize::Medium, ControlSize::Large] {
    sizes.add(&Loader::new().control_size(size));
    sizes.add(&Loader::new().kind(LoaderKind::Spokes).control_size(size));
}
list.add(&sizes);
let styles = Stack::horizontal().spacing(24.0);
styles.add(&Loader::new().size(36.0).thickness(2.0));
styles.add(&Loader::new().size(36.0).thickness(8.0).track(false).color(Color::rgb(0xE0457B)));
styles.add(&Loader::new().kind(LoaderKind::Orbit).size(36.0).speed(0.5));
styles.add(&Loader::new().kind(LoaderKind::Bounce).size(28.0).label("Fetching").label_below(true));
list.add(&styles);
// Waits 600 ms before showing, so quick work never flashes a spinner.
let delayed = Loader::new().delay(Duration::from_millis(600)).label("Saving").running(false);
let save = Button::new("Save (quick)");
let d = delayed.clone();
save.on_click(move |_| {
    d.start();
    let d = d.clone();
    after(Duration::from_millis(300), move || d.stop());
});
// "Save (slow)" does the same with 2500 ms: the loader shows after 600.
list.add(&save);
list.add(&delayed);
panel.add_at(&list, 16.0, 16.0);"#
}

fn loader_skeleton(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(20.0);
    for _ in 0..2 {
        let card = Stack::horizontal().spacing(12.0);
        card.add(&Skeleton::circle(44.0));
        card.add(&Skeleton::text(3).width(260.0));
        list.add(&card);
    }
    list.add(&Skeleton::rect(320.0, 120.0));
    let buttons = Stack::horizontal().spacing(12.0);
    buttons.add(&Skeleton::rect(90.0, 32.0).radius(8.0));
    buttons.add(&Skeleton::rect(90.0, 32.0).radius(8.0).animated(false));
    list.add(&buttons);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(20.0);
for _ in 0..2 {
    let card = Stack::horizontal().spacing(12.0);
    card.add(&Skeleton::circle(44.0)); // an avatar
    card.add(&Skeleton::text(3).width(260.0)); // the last line is shorter
    list.add(&card);
}
list.add(&Skeleton::rect(320.0, 120.0));
let buttons = Stack::horizontal().spacing(12.0);
buttons.add(&Skeleton::rect(90.0, 32.0).radius(8.0));
buttons.add(&Skeleton::rect(90.0, 32.0).radius(8.0).animated(false)); // no shimmer
list.add(&buttons);
panel.add_at(&list, 16.0, 16.0);"#
}
