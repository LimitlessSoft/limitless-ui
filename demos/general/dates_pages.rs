//! The examples for Calendar, Date Picker and Time Picker in the menu.

use limitless_ui::prelude::*;

use super::Variant;

pub const CALENDARS: &[Variant] = &[
    ("Basic", super::calendar_basic),
    ("Range", super::calendar_range),
    ("Limits", super::calendar_bounds),
    ("Two months", calendar_two_months),
    ("Disabled days", calendar_disabled),
    ("Events", calendar_events),
    ("Multiple", calendar_multiple),
    ("Buttons & locale", calendar_locale),
    ("Zoom & keys", calendar_zoom),
];

pub const DATE_PICKERS: &[Variant] = &[
    ("Date", super::date_picker),
    ("Range", super::date_range_picker),
    ("Presets", date_presets),
    ("Typing", date_typing),
    ("Multiple", date_multiple),
    ("Locale", date_locale),
];

pub const TIME_PICKERS: &[Variant] = &[
    ("24-hour", time_24),
    ("12-hour", time_12),
    ("Steps & limits", time_steps),
    ("Date & time", date_and_time),
];

// ---------------------------------------------------------------- Calendar

fn calendar_two_months(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    let picked = Label::new("Click a week number to pick the whole week");
    let calendar = Calendar::new().pick_range().months(2).week_numbers(true);
    let p = picked.clone();
    calendar.on_range_change(move |_, from, to| {
        p.set_text(format!("{} to {} (week {})", from.format("%b %-d"), to.format("%b %-d"), from.iso_week().1));
    });
    list.add(&calendar);
    list.add(&picked);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
let picked = Label::new("Click a week number to pick the whole week");
// Two months side by side, with ISO week numbers.
let calendar = Calendar::new().pick_range().months(2).week_numbers(true);
let p = picked.clone();
calendar.on_range_change(move |_, from, to| {
    p.set_text(format!("{} to {} (week {})", from.format("%b %-d"), to.format("%b %-d"), from.iso_week().1));
});
list.add(&calendar);
list.add(&picked);
panel.add_at(&list, 16.0, 16.0);"#
}

fn calendar_disabled(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    let year = Date::today().year();
    let holidays = [Date::new(year, 12, 25), Date::new(year, 12, 26), Date::new(year + 1, 1, 1)];
    // Weekends and holidays can't be picked; the arrow keys skip them.
    let calendar = Calendar::new()
        .disabled(move |d| d.weekday().is_weekend() || holidays.contains(&Some(d)))
        .bounds(Date::today(), Date::today().add_days(120));
    let picked = Label::new("Pick a working day");
    let p = picked.clone();
    calendar.on_change(move |_, date| p.set_text(format!("Booked {}", date.format("%A, %B %-d"))));
    list.add(&calendar);
    list.add(&picked);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
let year = Date::today().year();
let holidays = [Date::new(year, 12, 25), Date::new(year, 12, 26), Date::new(year + 1, 1, 1)];
// Weekends and holidays can't be picked; the arrow keys skip them.
let calendar = Calendar::new()
    .disabled(move |d| d.weekday().is_weekend() || holidays.contains(&Some(d)))
    .bounds(Date::today(), Date::today().add_days(120));
let picked = Label::new("Pick a working day");
let p = picked.clone();
calendar.on_change(move |_, date| p.set_text(format!("Booked {}", date.format("%A, %B %-d"))));
list.add(&calendar);
list.add(&picked);
panel.add_at(&list, 16.0, 16.0);"#
}

/// Made-up events for a month: (day, color).
fn events_for(year: i32, month: u32) -> Vec<(Date, Color)> {
    let colors = [Color::rgb(0x3B82F6), Color::rgb(0x22C55E), Color::rgb(0xF59E0B)];
    let seed = (year as u32 * 12 + month) * 7;
    (0..9)
        .filter_map(|i| {
            let day = (seed + i * 11) % Date::new(year, month, 1).map_or(28, |d| d.last_of_month().day()) + 1;
            Some((Date::new(year, month, day)?, colors[(i % 3) as usize]))
        })
        .collect()
}

fn calendar_events(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    let calendar = Calendar::new().selected(Date::today());
    let show = |cal: &Calendar, year: i32, month: u32| {
        cal.clear_marks();
        for (date, color) in events_for(year, month) {
            cal.mark(date, color);
        }
    };
    let today = Date::today();
    show(&calendar, today.year(), today.month());
    // Load the events of each month as it comes into view.
    calendar.on_month_change(move |cal, year, month| show(cal, year, month));
    let info = Label::new("Dots mark events");
    let i = info.clone();
    calendar.on_change(move |cal, date| i.set_text(format!("{date}: {} events", cal.marks(date).len())));
    list.add(&calendar);
    list.add(&info);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
let calendar = Calendar::new().selected(Date::today());
let show = |cal: &Calendar, year: i32, month: u32| {
    cal.clear_marks();
    for (date, color) in events_for(year, month) {
        cal.mark(date, color); // up to three dots per day
    }
};
let today = Date::today();
show(&calendar, today.year(), today.month());
// Load the events of each month as it comes into view.
calendar.on_month_change(move |cal, year, month| show(cal, year, month));
let info = Label::new("Dots mark events");
let i = info.clone();
calendar.on_change(move |cal, date| i.set_text(format!("{date}: {} events", cal.marks(date).len())));
list.add(&calendar);
list.add(&info);
panel.add_at(&list, 16.0, 16.0);"#
}

fn calendar_multiple(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    let today = Date::today();
    // Click days (or move with the arrows and press Space) to add or
    // take them out.
    let calendar = Calendar::new()
        .selected_dates([today, today.add_days(2), today.add_days(9)])
        .week_numbers(true)
        .clear_button(true);
    let picked = Label::new("3 days picked");
    let p = picked.clone();
    calendar.on_dates_change(move |_, dates| p.set_text(format!("{} days picked", dates.len())));
    let p = picked.clone();
    calendar.on_clear(move |_| p.set_text("Nothing picked"));
    list.add(&calendar);
    list.add(&picked);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
let today = Date::today();
// Click days (or move with the arrows and press Space) to add or
// take them out. A week number adds the whole week.
let calendar = Calendar::new()
    .selected_dates([today, today.add_days(2), today.add_days(9)])
    .week_numbers(true)
    .clear_button(true);
let picked = Label::new("3 days picked");
let p = picked.clone();
calendar.on_dates_change(move |_, dates| p.set_text(format!("{} days picked", dates.len())));
let p = picked.clone();
calendar.on_clear(move |_| p.set_text("Nothing picked"));
list.add(&calendar);
list.add(&picked);
panel.add_at(&list, 16.0, 16.0);"#
}

fn calendar_locale(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    let locales = [("English", Locale::english()), ("Deutsch", Locale::german()), ("Français", Locale::french()), ("Español", Locale::spanish())];
    let calendar = Calendar::new()
        .locale(Locale::german())
        .first_weekday(Weekday::Monday)
        .today_button(true)
        .clear_button(true)
        .selected(Date::today().add_days(-40));
    let language = ComboBox::new(locales.iter().map(|(name, _)| *name)).selected(1).width(224.0);
    let picked = Label::new("");
    let (c, p) = (calendar.clone(), picked.clone());
    language.on_change(move |combo| {
        if let Some(i) = combo.selected_index() {
            c.set_locale(locales[i].1.clone());
            if let Some(date) = c.selected_date() {
                p.set_text(date.format_in("%A, %-d %B %Y", &locales[i].1));
            }
        }
    });
    let p = picked.clone();
    calendar.on_change(move |cal, date| p.set_text(date.format_in("%A, %-d %B %Y", &cal.get_locale())));
    list.add(&language);
    list.add(&calendar);
    list.add(&picked);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
let locales = [("English", Locale::english()), ("Deutsch", Locale::german()), ("Français", Locale::french()), ("Español", Locale::spanish())];
// Today and Clear buttons under the days; names in German.
let calendar = Calendar::new()
    .locale(Locale::german())
    .first_weekday(Weekday::Monday)
    .today_button(true)
    .clear_button(true)
    .selected(Date::today().add_days(-40));
let language = ComboBox::new(locales.iter().map(|(name, _)| *name)).selected(1).width(224.0);
let picked = Label::new("");
let (c, p) = (calendar.clone(), picked.clone());
language.on_change(move |combo| {
    if let Some(i) = combo.selected_index() {
        c.set_locale(locales[i].1.clone());
        if let Some(date) = c.selected_date() {
            p.set_text(date.format_in("%A, %-d %B %Y", &locales[i].1));
        }
    }
});
let p = picked.clone();
calendar.on_change(move |cal, date| p.set_text(date.format_in("%A, %-d %B %Y", &cal.get_locale())));
list.add(&language);
list.add(&calendar);
list.add(&picked);
panel.add_at(&list, 16.0, 16.0);"#
}

fn calendar_zoom(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    let hint = Label::new(
        "Click the title to zoom out to months, again for years.\n\
         Keys: arrows, Home/End, PageUp/PageDown (Shift: a year), Enter, Escape.",
    );
    // Starts zoomed out, on the months of the year.
    let calendar = Calendar::new().selected(Date::today());
    calendar.set_view(CalendarView::Months);
    let shown = Label::new("");
    let s = shown.clone();
    calendar.on_month_change(move |cal, year, month| {
        s.set_text(format!("Showing {} ({:?} view)", Date::new(year, month, 1).unwrap().format("%B %Y"), cal.view()));
    });
    list.add(&hint);
    list.add(&calendar);
    list.add(&shown);
    panel.add_at(&list, 16.0, 16.0);
    calendar.focus();

    r#"let list = Stack::vertical();
let hint = Label::new(
    "Click the title to zoom out to months, again for years.\n\
     Keys: arrows, Home/End, PageUp/PageDown (Shift: a year), Enter, Escape.",
);
// Starts zoomed out, on the months of the year.
let calendar = Calendar::new().selected(Date::today());
calendar.set_view(CalendarView::Months);
let shown = Label::new("");
let s = shown.clone();
calendar.on_month_change(move |cal, year, month| {
    s.set_text(format!("Showing {} ({:?} view)", Date::new(year, month, 1).unwrap().format("%B %Y"), cal.view()));
});
list.add(&hint);
list.add(&calendar);
list.add(&shown);
panel.add_at(&list, 16.0, 16.0);
calendar.focus();"#
}

// ---------------------------------------------------------------- Date picker

fn date_presets(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    let report = DatePicker::new()
        .pick_range()
        .format("%b %-d, %Y")
        .months(2)
        .placeholder("Report period")
        .presets([
            DatePreset::today(),
            DatePreset::yesterday(),
            DatePreset::last_days(7),
            DatePreset::last_days(30),
            DatePreset::this_week(Weekday::Monday),
            DatePreset::this_month(),
            DatePreset::last_month(),
            DatePreset::year_to_date(),
        ]);
    let days = Label::new("");
    let d = days.clone();
    report.on_range_change(move |_, from, to| d.set_text(format!("{} days", from.days_until(to) + 1)));
    let due = DatePicker::new()
        .format("%a, %b %-d")
        .placeholder("Due")
        .presets([DatePreset::today(), DatePreset::tomorrow(), DatePreset::day("In a week", || Date::today().add_days(7))]);
    list.add(&report);
    list.add(&days);
    list.add(&due);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
// Shortcuts beside the calendar; their days are worked out when clicked.
let report = DatePicker::new()
    .pick_range()
    .format("%b %-d, %Y")
    .months(2)
    .placeholder("Report period")
    .presets([
        DatePreset::today(),
        DatePreset::yesterday(),
        DatePreset::last_days(7),
        DatePreset::last_days(30),
        DatePreset::this_week(Weekday::Monday),
        DatePreset::this_month(),
        DatePreset::last_month(),
        DatePreset::year_to_date(),
    ]);
let days = Label::new("");
let d = days.clone();
report.on_range_change(move |_, from, to| d.set_text(format!("{} days", from.days_until(to) + 1)));
// One day: presets pick a single day.
let due = DatePicker::new()
    .format("%a, %b %-d")
    .placeholder("Due")
    .presets([DatePreset::today(), DatePreset::tomorrow(), DatePreset::day("In a week", || Date::today().add_days(7))]);
list.add(&report);
list.add(&days);
list.add(&due);
panel.add_at(&list, 16.0, 16.0);"#
}

fn date_typing(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    let hint = Label::new("Type a date and press Enter: 8.3.2026, 2026-03-08, March 8 2026, today, +7 ...");
    let picker = DatePicker::new()
        .format("%d.%m.%Y")
        .placeholder("dd.mm.yyyy")
        .editable(true)
        .clearable(true)
        .today_button(true)
        .width(240.0);
    let result = Label::new("");
    let r = result.clone();
    picker.on_change(move |_, date| r.set_text(format!("Picked {} (week {})", date.format("%A, %B %-d %Y"), date.iso_week().1)));
    let r = result.clone();
    picker.on_clear(move |_| r.set_text("Cleared"));
    let stay = DatePicker::new().pick_range().format("%d.%m.%Y").editable(true).clearable(true).placeholder("from - to");
    list.add(&hint);
    list.add(&picker);
    list.add(&result);
    list.add(&stay);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
let hint = Label::new("Type a date and press Enter: 8.3.2026, 2026-03-08, March 8 2026, today, +7 ...");
// Typed or picked; the × (or Delete) empties it.
let picker = DatePicker::new()
    .format("%d.%m.%Y")
    .placeholder("dd.mm.yyyy")
    .editable(true)
    .clearable(true)
    .today_button(true)
    .width(240.0);
let result = Label::new("");
let r = result.clone();
picker.on_change(move |_, date| r.set_text(format!("Picked {} (week {})", date.format("%A, %B %-d %Y"), date.iso_week().1)));
let r = result.clone();
picker.on_clear(move |_| r.set_text("Cleared"));
// A range is typed as two dates: "1.12.2026 - 5.12.2026".
let stay = DatePicker::new().pick_range().format("%d.%m.%Y").editable(true).clearable(true).placeholder("from - to");
list.add(&hint);
list.add(&picker);
list.add(&result);
list.add(&stay);
panel.add_at(&list, 16.0, 16.0);"#
}

fn date_multiple(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    // The popup stays open while days are added; Space toggles too.
    let shifts = DatePicker::new()
        .pick_multiple()
        .format("%b %-d")
        .placeholder("Pick shifts")
        .clearable(true)
        .disabled(|d| d.weekday() == Weekday::Sunday);
    let count = Label::new("");
    let c = count.clone();
    shifts.on_dates_change(move |_, dates| c.set_text(format!("{} shifts", dates.len())));
    list.add(&shifts);
    list.add(&count);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
// The popup stays open while days are added; Space toggles too.
let shifts = DatePicker::new()
    .pick_multiple()
    .format("%b %-d")
    .placeholder("Pick shifts")
    .clearable(true)
    .disabled(|d| d.weekday() == Weekday::Sunday);
let count = Label::new("");
let c = count.clone();
shifts.on_dates_change(move |_, dates| c.set_text(format!("{} shifts", dates.len())));
list.add(&shifts);
list.add(&count);
panel.add_at(&list, 16.0, 16.0);"#
}

fn date_locale(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    let french = DatePicker::new()
        .locale(Locale::french())
        .format("%A %-d %B %Y")
        .selected(Date::today())
        .week_numbers(true)
        .today_button(true)
        .editable(true);
    let german = DatePicker::new()
        .locale(Locale::german())
        .format("%a, %-d. %b %Y")
        .selected(Date::today())
        .editable(true);
    list.add(&Label::new("Names in the field, the calendar and typed text follow the locale"));
    list.add(&french);
    list.add(&german);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
let french = DatePicker::new()
    .locale(Locale::french())
    .format("%A %-d %B %Y")
    .selected(Date::today())
    .week_numbers(true)
    .today_button(true)
    .editable(true); // "8 mars 2026" can be typed too
let german = DatePicker::new()
    .locale(Locale::german())
    .format("%a, %-d. %b %Y")
    .selected(Date::today())
    .editable(true);
list.add(&Label::new("Names in the field, the calendar and typed text follow the locale"));
list.add(&french);
list.add(&german);
panel.add_at(&list, 16.0, 16.0);"#
}

// ---------------------------------------------------------------- Time picker

fn time_24(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    let hint = Label::new("Click a part, then Up/Down, the wheel or digits; Left/Right move between parts");
    let picker = TimePicker::new().time(Time::hm(14, 30).unwrap());
    let with_seconds = TimePicker::new().seconds(true).time(Time::now());
    let shown = Label::new("");
    let s = shown.clone();
    picker.on_change(move |_, time| s.set_text(format!("Set {}", time.format("%H:%M"))));
    list.add(&hint);
    list.add(&picker);
    list.add(&with_seconds);
    list.add(&shown);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
let hint = Label::new("Click a part, then Up/Down, the wheel or digits; Left/Right move between parts");
let picker = TimePicker::new().time(Time::hm(14, 30).unwrap());
let with_seconds = TimePicker::new().seconds(true).time(Time::now());
let shown = Label::new("");
let s = shown.clone();
picker.on_change(move |_, time| s.set_text(format!("Set {}", time.format("%H:%M"))));
list.add(&hint);
list.add(&picker);
list.add(&with_seconds);
list.add(&shown);
panel.add_at(&list, 16.0, 16.0);"#
}

fn time_12(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    // Type "a" or "p" for AM/PM.
    let alarm = TimePicker::new().twelve_hour(true).time(Time::hm(7, 0).unwrap());
    let empty = TimePicker::new().twelve_hour(true);
    let shown = Label::new("");
    let s = shown.clone();
    alarm.on_change(move |_, time| s.set_text(format!("Alarm at {} ({time})", time.format("%-I:%M %p"))));
    list.add(&alarm);
    list.add(&empty);
    list.add(&shown);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
// Type "a" or "p" for AM/PM.
let alarm = TimePicker::new().twelve_hour(true).time(Time::hm(7, 0).unwrap());
// Empty until a part is changed.
let empty = TimePicker::new().twelve_hour(true);
let shown = Label::new("");
let s = shown.clone();
alarm.on_change(move |_, time| s.set_text(format!("Alarm at {} ({time})", time.format("%-I:%M %p"))));
list.add(&alarm);
list.add(&empty);
list.add(&shown);
panel.add_at(&list, 16.0, 16.0);"#
}

fn time_steps(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    let open = Time::hm(9, 0).unwrap();
    let close = Time::hm(17, 30).unwrap();
    // Quarter hours, office hours only.
    let meeting = TimePicker::new().minute_step(15).bounds(open, close).time(Time::hm(10, 0).unwrap());
    let parsed = Label::new(format!("Time::parse(\"2:45 pm\") = {:?}", Time::parse("2:45 pm").map(|t| t.to_string())));
    list.add(&Label::new("Meetings: 09:00 to 17:30, every 15 minutes"));
    list.add(&meeting);
    list.add(&parsed);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
let open = Time::hm(9, 0).unwrap();
let close = Time::hm(17, 30).unwrap();
// Quarter hours, office hours only.
let meeting = TimePicker::new().minute_step(15).bounds(open, close).time(Time::hm(10, 0).unwrap());
let parsed = Label::new(format!("Time::parse(\"2:45 pm\") = {:?}", Time::parse("2:45 pm").map(|t| t.to_string())));
list.add(&Label::new("Meetings: 09:00 to 17:30, every 15 minutes"));
list.add(&meeting);
list.add(&parsed);
panel.add_at(&list, 16.0, 16.0);"#
}

fn date_and_time(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    let row = Stack::horizontal();
    let day = DatePicker::new().format("%a, %b %-d %Y").selected(Date::today()).presets([
        DatePreset::today(),
        DatePreset::tomorrow(),
    ]);
    let time = TimePicker::new().minute_step(5).time(Time::hm(9, 30).unwrap());
    row.add(&day);
    row.add(&time);
    let when = Label::new("");
    let update = {
        let (day, time, when) = (day.clone(), time.clone(), when.clone());
        move || {
            if let (Some(d), Some(t)) = (day.date(), time.get_time()) {
                when.set_text(format!("Starts {} at {}", d.format("%A, %B %-d"), t.format("%H:%M")));
            }
        }
    };
    update();
    let u = update.clone();
    day.on_change(move |_, _| u());
    time.on_change(move |_, _| update());
    list.add(&row);
    list.add(&when);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
let row = Stack::horizontal();
let day = DatePicker::new().format("%a, %b %-d %Y").selected(Date::today()).presets([
    DatePreset::today(),
    DatePreset::tomorrow(),
]);
let time = TimePicker::new().minute_step(5).time(Time::hm(9, 30).unwrap());
row.add(&day);
row.add(&time);
let when = Label::new("");
let update = {
    let (day, time, when) = (day.clone(), time.clone(), when.clone());
    move || {
        if let (Some(d), Some(t)) = (day.date(), time.get_time()) {
            when.set_text(format!("Starts {} at {}", d.format("%A, %B %-d"), t.format("%H:%M")));
        }
    }
};
update();
let u = update.clone();
day.on_change(move |_, _| u());
time.on_change(move |_, _| update());
list.add(&row);
list.add(&when);
panel.add_at(&list, 16.0, 16.0);"#
}
