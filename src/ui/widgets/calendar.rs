use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Key, Widget, WidgetBase};
use super::checkbox::faded;

/// Side of a day's square cell.
const CELL: f32 = 32.0;
/// Height of the header with the month name and the arrows.
const HEADER: f32 = 36.0;
/// Height of the row of weekday names.
const WEEKDAYS: f32 = 24.0;
/// Size of the arrows' icons.
const ARROW_ICON: f32 = 10.0;
/// Width of the focus ring.
const RING: f32 = 1.5;

const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September",
    "October", "November", "December",
];

/// A day of the week.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Weekday {
    const ALL: [Weekday; 7] = [
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
        Weekday::Friday,
        Weekday::Saturday,
        Weekday::Sunday,
    ];

    /// 0 for Monday up to 6 for Sunday.
    pub fn index(self) -> usize {
        self as usize
    }

    /// Two letters, as in a calendar's heading: "Mo", "Tu", ...
    pub fn short_name(self) -> &'static str {
        ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"][self.index()]
    }

    /// The full name: "Monday", "Tuesday", ...
    pub fn name(self) -> &'static str {
        ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"][self.index()]
    }
}

/// A day in the (proleptic Gregorian) calendar.
///
/// Ordered by time, so `a < b` means `a` comes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    year: i32,
    month: u32,
    day: u32,
}

impl Date {
    /// `month` is 1–12. Returns `None` if there is no such day.
    pub fn new(year: i32, month: u32, day: u32) -> Option<Date> {
        ((1..=12).contains(&month) && (1..=days_in_month(year, month)).contains(&day))
            .then_some(Date { year, month, day })
    }

    /// Today, in UTC (there is no time zone support yet).
    pub fn today() -> Date {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        Date::from_days(secs.div_euclid(86_400))
    }

    pub fn year(self) -> i32 {
        self.year
    }

    /// 1 for January up to 12 for December.
    pub fn month(self) -> u32 {
        self.month
    }

    /// 1 up to 31.
    pub fn day(self) -> u32 {
        self.day
    }

    pub fn weekday(self) -> Weekday {
        // 1970-01-01 was a Thursday.
        Weekday::ALL[(self.days() + 3).rem_euclid(7) as usize]
    }

    /// The day `n` days later (earlier if negative).
    pub fn add_days(self, n: i64) -> Date {
        Date::from_days(self.days() + n)
    }

    /// The same day `n` months later (earlier if negative), moved back to
    /// the month's last day if it has fewer days (Jan 31 + 1 → Feb 28/29).
    pub fn add_months(self, n: i32) -> Date {
        let (year, month) = shift_month(self.year, self.month, n);
        Date { year, month, day: self.day.min(days_in_month(year, month)) }
    }

    /// This date as text, following `pattern`, where these are replaced:
    ///
    /// | | | |
    /// |-|-|-|
    /// | `%Y` | year | `2026` |
    /// | `%y` | year, last two digits | `26` |
    /// | `%m` / `%-m` | month | `03` / `3` |
    /// | `%d` / `%-d` | day | `08` / `8` |
    /// | `%B` / `%b` | month name | `March` / `Mar` |
    /// | `%A` / `%a` | weekday name | `Sunday` / `Sun` |
    /// | `%%` | a `%` | |
    ///
    /// Anything else is kept as it is.
    ///
    /// ```ignore
    /// let d = Date::new(2026, 3, 8).unwrap();
    /// assert_eq!(d.format("%d.%m.%Y"), "08.03.2026");
    /// assert_eq!(d.format("%a, %b %-d"), "Sun, Mar 8");
    /// ```
    pub fn format(self, pattern: &str) -> String {
        let mut out = String::with_capacity(pattern.len() + 8);
        let mut chars = pattern.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '%' {
                out.push(c);
                continue;
            }
            let pad = chars.next_if_eq(&'-').is_none();
            let num = |n: u32| if pad { format!("{n:02}") } else { n.to_string() };
            let month = MONTHS[self.month as usize - 1];
            let weekday = self.weekday().name();
            match chars.next() {
                Some('Y') => out.push_str(&self.year.to_string()),
                Some('y') => out.push_str(&format!("{:02}", self.year.rem_euclid(100))),
                Some('m') => out.push_str(&num(self.month)),
                Some('d') => out.push_str(&num(self.day)),
                Some('B') => out.push_str(month),
                Some('b') => out.push_str(&month[..3]),
                Some('A') => out.push_str(weekday),
                Some('a') => out.push_str(&weekday[..3]),
                Some('%') => out.push('%'),
                // Not a known code: keep it as written.
                Some(other) => {
                    out.push('%');
                    if !pad {
                        out.push('-');
                    }
                    out.push(other);
                }
                None => out.push('%'),
            }
        }
        out
    }

    /// The first day of this date's month.
    pub fn first_of_month(self) -> Date {
        Date { day: 1, ..self }
    }

    /// Days since 1970-01-01 (negative before).
    pub fn days(self) -> i64 {
        // Howard Hinnant's days_from_civil.
        let y = self.year as i64 - (self.month <= 2) as i64;
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let m = self.month as i64;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + self.day as i64 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    /// The date `days` days after 1970-01-01 (before if negative).
    pub fn from_days(days: i64) -> Date {
        // Howard Hinnant's civil_from_days.
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let year = (yoe + era * 400 + (month <= 2) as i64) as i32;
        Date { year, month, day }
    }
}

impl fmt::Display for Date {
    /// ISO 8601: `2026-12-08`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

fn is_leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// Days in `month` (1–12) of `year`.
pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The month `n` months after `month` of `year`.
fn shift_month(year: i32, month: u32, n: i32) -> (i32, u32) {
    let total = year as i64 * 12 + month as i64 - 1 + n as i64;
    (total.div_euclid(12) as i32, total.rem_euclid(12) as u32 + 1)
}

type ChangeFn = Box<dyn FnMut(&Calendar, Date)>;
type RangeFn = Box<dyn FnMut(&Calendar, Date, Date)>;

/// A month view for picking a day: a header with the month's name and
/// arrows to the previous and next month, then six weeks of days.
///
/// Clicking a day selects it; days of the neighboring months are shown
/// dimmed and selecting one turns to its month. While the calendar has
/// focus, Left/Right move the selection by a day, Up/Down by a week,
/// Home/End to the month's first/last day. The mouse wheel turns months.
///
/// With `pick_range`, it picks a span of days instead: the first click sets
/// where it starts, the second where it ends (the days between are shaded,
/// and follow the pointer in between clicks). The keys then move its end.
///
/// ```ignore
/// let calendar = Calendar::new().selected(Date::today()).first_weekday(Weekday::Sunday);
/// calendar.on_change(|_, date| println!("picked {date}"));
/// let trip = Calendar::new().pick_range().bounds(Date::today(), Date::today().add_days(90));
/// trip.on_range_change(|_, from, to| println!("{from} to {to}"));
/// ```
///
/// Cloning gives another handle to the same calendar, not a copy.
#[derive(Clone)]
pub struct Calendar(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    /// The first day of the month on show.
    month: Cell<Date>,
    /// The selected day; when picking a range, where it starts.
    selected: Cell<Option<Date>>,
    /// When picking a range: where it ends, `None` until the second click.
    range_end: Cell<Option<Date>>,
    picks_range: Cell<bool>,
    first_weekday: Cell<Weekday>,
    min: Cell<Option<Date>>,
    max: Cell<Option<Date>>,
    on_change: RefCell<Option<ChangeFn>>,
    on_range_change: RefCell<Option<RangeFn>>,
    /// Draw the focus ring even without focus (inside a `DatePicker`'s
    /// popup, which the picker keeps focus for).
    show_focus: Cell<bool>,
}

/// What is under a point of the calendar.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Previous,
    Next,
    Day(Date),
}

impl Default for Calendar {
    fn default() -> Self {
        Self::new()
    }
}

impl Calendar {
    /// Shows the current month, with nothing selected.
    pub fn new() -> Self {
        Calendar(Rc::new(Inner {
            base: WidgetBase::default(),
            month: Cell::new(Date::today().first_of_month()),
            selected: Cell::new(None),
            range_end: Cell::new(None),
            picks_range: Cell::new(false),
            first_weekday: Cell::new(Weekday::Monday),
            min: Cell::new(None),
            max: Cell::new(None),
            on_change: RefCell::new(None),
            on_range_change: RefCell::new(None),
            show_focus: Cell::new(false),
        }))
    }

    /// Start with `date` selected and its month shown, without calling
    /// `on_change`. Ignored if outside the `bounds`.
    pub fn selected(self, date: Date) -> Self {
        if self.allowed(date) {
            self.0.selected.set(Some(date));
            self.0.range_end.set(self.picks_range().then_some(date));
            self.0.month.set(date.first_of_month());
        }
        self
    }

    /// Pick a span of days (from–to) rather than one day.
    pub fn pick_range(self) -> Self {
        self.0.picks_range.set(true);
        self.0.range_end.set(self.selected_date());
        self
    }

    /// Whether this calendar picks a span of days (see `pick_range`).
    pub fn picks_range(&self) -> bool {
        self.0.picks_range.get()
    }

    /// Start with the days from `from` to `to` selected (in either order),
    /// without calling `on_range_change`. Turns on `pick_range`.
    pub fn selected_range(self, from: Date, to: Date) -> Self {
        let (from, to) = (from.min(to), from.max(to));
        if self.allowed(from) && self.allowed(to) {
            self.0.picks_range.set(true);
            self.0.selected.set(Some(from));
            self.0.range_end.set(Some(to));
            self.0.month.set(from.first_of_month());
        }
        self
    }

    /// The day weeks start on (default Monday).
    pub fn first_weekday(self, day: Weekday) -> Self {
        self.0.first_weekday.set(day);
        self
    }

    /// Only days from `min` to `max` (both included) can be picked; others
    /// are dimmed. Drops a selection outside them.
    pub fn bounds(self, min: Date, max: Date) -> Self {
        self.set_bounds(Some(min), Some(max));
        self
    }

    /// Change the earliest and latest days that can be picked (`None`: no
    /// limit). Drops a selection outside them, without calling `on_change`.
    pub fn set_bounds(&self, min: Option<Date>, max: Option<Date>) {
        let (min, max) = match (min, max) {
            (Some(a), Some(b)) if a > b => (Some(b), Some(a)),
            other => other,
        };
        self.0.min.set(min);
        self.0.max.set(max);
        let outside = |d: Option<Date>| d.is_some_and(|d| !self.allowed(d));
        if outside(self.0.selected.get()) || outside(self.0.range_end.get()) {
            self.clear_selection();
        }
    }

    /// The selected day; when picking a range, the day it starts on.
    pub fn selected_date(&self) -> Option<Date> {
        self.0.selected.get()
    }

    /// When picking a range: its first and last day, once both are picked.
    pub fn range(&self) -> Option<(Date, Date)> {
        Some((self.0.selected.get()?, self.0.range_end.get()?))
    }

    /// Select the days from `from` to `to` (in either order) and show the
    /// month `to` is in. Calls `on_range_change` if the range changes; does
    /// nothing if either end is outside the `bounds` or not picking a range.
    pub fn set_range(&self, from: Date, to: Date) {
        if !self.picks_range() || !self.allowed(from) || !self.allowed(to) {
            return;
        }
        self.0.month.set(to.first_of_month());
        let (from, to) = (from.min(to), from.max(to));
        if self.range() != Some((from, to)) {
            self.0.selected.set(Some(from));
            self.0.range_end.set(Some(to));
            self.fire_range(from, to);
        }
    }

    /// Select `date` and show its month. Calls `on_change` if the selection
    /// actually changes; a date outside the `bounds` does nothing. When
    /// picking a range, selects just that day (a range of one).
    pub fn set_selected(&self, date: Date) {
        if self.picks_range() {
            self.set_range(date, date);
            return;
        }
        if !self.allowed(date) {
            return;
        }
        self.0.month.set(date.first_of_month());
        if self.0.selected.replace(Some(date)) != Some(date) {
            self.fire(date);
        }
    }

    /// Select nothing. Calls neither `on_change` nor `on_range_change`.
    pub fn clear_selection(&self) {
        self.0.selected.set(None);
        self.0.range_end.set(None);
    }

    /// When picking a range: what to do once both ends are picked. Gets
    /// this calendar and the range's first and last day.
    pub fn on_range_change(&self, f: impl FnMut(&Calendar, Date, Date) + 'static) {
        *self.0.on_range_change.borrow_mut() = Some(Box::new(f));
    }

    /// What to do when a day is selected. Gets this calendar and the day.
    pub fn on_change(&self, f: impl FnMut(&Calendar, Date) + 'static) {
        *self.0.on_change.borrow_mut() = Some(Box::new(f));
    }

    /// The year and month (1–12) on show.
    pub fn shown_month(&self) -> (i32, u32) {
        let m = self.0.month.get();
        (m.year(), m.month())
    }

    /// Show `month` (1–12, clamped) of `year`. Keeps the selection.
    pub fn show_month(&self, year: i32, month: u32) {
        self.0.month.set(Date { year, month: month.clamp(1, 12), day: 1 });
    }

    /// Show the month `n` months after the one on show (before if negative).
    pub fn turn_months(&self, n: i32) {
        self.0.month.set(self.0.month.get().add_months(n));
    }

    fn fire(&self, date: Date) {
        // Take the handler out while it runs, so it may call `on_change` itself.
        let Some(mut f) = self.0.on_change.borrow_mut().take() else {
            return;
        };
        f(self, date);
        let mut slot = self.0.on_change.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }

    fn fire_range(&self, from: Date, to: Date) {
        let Some(mut f) = self.0.on_range_change.borrow_mut().take() else {
            return;
        };
        f(self, from, to);
        let mut slot = self.0.on_range_change.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }

    /// A click on `date` while picking a range: start a new range, or end
    /// the one started.
    fn click_range(&self, date: Date) {
        match (self.0.selected.get(), self.0.range_end.get()) {
            (Some(start), None) => self.set_range(start, date),
            _ => {
                self.0.selected.set(Some(date));
                self.0.range_end.set(None);
                self.0.month.set(date.first_of_month());
            }
        }
    }

    /// The days to shade as a range, if any: the picked range, or while
    /// only its start is picked, the span to `hovered`.
    fn shown_range(&self, hovered: Option<Part>) -> Option<(Date, Date)> {
        if !self.picks_range() {
            return None;
        }
        let start = self.0.selected.get()?;
        let end = match (self.0.range_end.get(), hovered) {
            (Some(end), _) => end,
            (None, Some(Part::Day(d))) => d,
            (None, _) => start,
        };
        Some((start.min(end), start.max(end)))
    }

    /// Whether `date` is within the bounds.
    fn allowed(&self, date: Date) -> bool {
        self.0.min.get().is_none_or(|min| date >= min) && self.0.max.get().is_none_or(|max| date <= max)
    }

    /// Whether some day of the month `n` months from the one on show is allowed.
    fn can_turn(&self, n: i32) -> bool {
        let first = self.0.month.get().add_months(n);
        let last = Date { day: days_in_month(first.year, first.month), ..first };
        self.0.min.get().is_none_or(|min| last >= min) && self.0.max.get().is_none_or(|max| first <= max)
    }

    /// The day in the grid's top-left cell.
    fn grid_start(&self) -> Date {
        let first = self.0.month.get();
        let back = (first.weekday().index() + 7 - self.0.first_weekday.get().index()) % 7;
        first.add_days(-(back as i64))
    }

    /// Where the header's arrows go.
    fn arrows(&self) -> (Rect, Rect) {
        let r = self.rect();
        let size = Size::new(CELL, CELL);
        let y = r.y + (HEADER - CELL) / 2.0;
        (
            Rect::new(Point::new(r.x, y), size),
            Rect::new(Point::new(r.x + r.w - CELL, y), size),
        )
    }

    /// The cell of the day in `row` (0–5) and `column` (0–6).
    fn cell(&self, row: usize, column: usize) -> Rect {
        let r = self.rect();
        let x0 = r.x + (r.w - 7.0 * CELL).max(0.0) / 2.0;
        Rect::new(
            Point::new(x0 + column as f32 * CELL, r.y + HEADER + WEEKDAYS + row as f32 * CELL),
            Size::new(CELL, CELL),
        )
    }

    pub(super) fn set_show_focus(&self, show: bool) {
        self.0.show_focus.set(show);
    }

    /// The day that can be picked at `p`, if any.
    pub(super) fn day_at(&self, p: Point) -> Option<Date> {
        match self.part_at(p)? {
            Part::Day(date) => Some(date),
            _ => None,
        }
    }

    fn part_at(&self, p: Point) -> Option<Part> {
        let (prev, next) = self.arrows();
        if prev.contains(p) {
            return self.can_turn(-1).then_some(Part::Previous);
        }
        if next.contains(p) {
            return self.can_turn(1).then_some(Part::Next);
        }
        let start = self.grid_start();
        for i in 0..42 {
            if self.cell(i / 7, i % 7).contains(p) {
                let date = start.add_days(i as i64);
                return self.allowed(date).then_some(Part::Day(date));
            }
        }
        None
    }
}

impl Widget for Calendar {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let size = constraints.constrain(Size::new(7.0 * CELL, HEADER + WEEKDAYS + 6.0 * CELL));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let r = self.rect();
        let hovered = input.mouse.and_then(|p| self.part_at(p));
        let text = canvas.text();
        let small = t.font_size * 0.85;
        let centered = |s: &str, area: Rect, size: f32| {
            let m = text.measure(s, size);
            Point::new(area.x + (area.w - m.w) / 2.0, area.y + (area.h - m.h) / 2.0)
        };

        // Header: ‹ Month Year ›
        let month = self.0.month.get();
        let title = format!("{} {}", MONTHS[month.month as usize - 1], month.year);
        let header = Rect::new(r.origin(), Size::new(r.w, HEADER));
        let title_at = centered(&title, header, t.font_size);
        let (prev, next) = self.arrows();
        for (area, icon, n, part) in [
            (prev, Icon::ChevronLeft, -1, Part::Previous),
            (next, Icon::ChevronRight, 1, Part::Next),
        ] {
            let enabled = self.can_turn(n);
            if hovered == Some(part) {
                canvas.fill_rounded_rect(area.inset(2.0), t.radius, t.button_hover);
            }
            let icon_area = Rect::new(
                Point::new(area.x + (area.w - ARROW_ICON) / 2.0, area.y + (area.h - ARROW_ICON) / 2.0),
                Size::new(ARROW_ICON, ARROW_ICON),
            );
            let color = if enabled { t.text } else { faded(t.text_dim, 0.5) };
            icons::draw(canvas, icon, icon_area, color);
        }
        canvas.draw_text(&title, title_at, t.font_size, t.text);

        // Weekday names.
        let first = self.0.first_weekday.get().index();
        for column in 0..7 {
            let name = Weekday::ALL[(first + column) % 7].short_name();
            let cell = self.cell(0, column);
            let area = Rect::new(Point::new(cell.x, r.y + HEADER), Size::new(CELL, WEEKDAYS));
            canvas.draw_text(name, centered(name, area, small), small, t.text_dim);
        }

        // Days.
        let today = Date::today();
        let selected = self.selected_date();
        let shaded = self.shown_range(hovered);
        // When picking a range, the end the keys move.
        let cursor = if self.picks_range() { self.0.range_end.get().or(selected) } else { selected };
        let focused = (self.has_focus() || self.0.show_focus.get()).then(|| cursor.unwrap_or(today));
        let start = self.grid_start();
        for i in 0..42 {
            let date = start.add_days(i as i64);
            let cell = self.cell(i / 7, i % 7);
            let spot = cell.inset(2.0);
            let radius = t.radius.min(spot.w / 2.0);
            let allowed = self.allowed(date);
            let in_range = shaded.is_some_and(|(a, b)| (a..=b).contains(&date));
            let is_end = shaded.is_some_and(|(a, b)| date == a || date == b);
            let is_selected = if self.picks_range() { is_end } else { selected == Some(date) };
            let band = faded(t.accent, 0.25);
            if in_range && !is_end {
                // A band joining the range's ends, square-edged so the days
                // run together.
                canvas.fill_rect(Rect::new(Point::new(cell.x, spot.y), Size::new(cell.w, spot.h)), band);
            } else if let Some((a, _)) = shaded.filter(|(a, b)| is_end && a != b) {
                // Half a band behind an end, toward the other end.
                let x = if date == a { cell.x + cell.w / 2.0 } else { cell.x };
                canvas.fill_rect(Rect::new(Point::new(x, spot.y), Size::new(cell.w / 2.0, spot.h)), band);
            }
            if focused == Some(date) {
                canvas.fill_rounded_rect(cell.inset(0.5), radius + 1.5, t.accent);
                canvas.fill_rounded_rect(cell.inset(0.5 + RING), radius, t.background);
            }
            if is_selected {
                let fill = if hovered == Some(Part::Day(date)) { t.accent_hover } else { t.accent };
                canvas.fill_rounded_rect(spot, radius, fill);
            } else if hovered == Some(Part::Day(date)) {
                canvas.fill_rounded_rect(spot, radius, t.button_hover);
            } else if date == today {
                // An outline: the edge color, with the inside cut back out.
                canvas.fill_rounded_rect(spot, radius, t.border);
                canvas.fill_rounded_rect(spot.inset(1.0), (radius - 1.0).max(0.0), t.background);
            }
            let color = if is_selected {
                t.on_accent
            } else if !allowed {
                faded(t.text_dim, 0.45)
            } else if date.month != month.month {
                t.text_dim
            } else {
                t.text
            };
            let label = date.day.to_string();
            canvas.draw_text(&label, centered(&label, cell, small), small, color);
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let Some(part) = self.part_at(press) else { return };
        if self.part_at(release) != Some(part) {
            return;
        }
        let this = self.clone();
        out.push(Box::new(move || match part {
            Part::Previous => this.turn_months(-1),
            Part::Next => this.turn_months(1),
            Part::Day(date) => {
                this.focus();
                if this.picks_range() {
                    this.click_range(date);
                } else {
                    this.set_selected(date);
                }
            }
        }));
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        if !self.rect().contains(at) || delta == 0.0 {
            return false;
        }
        // Wheel up: the month before, like scrolling back in time.
        let n = if delta > 0.0 { -1 } else { 1 };
        if self.can_turn(n) {
            self.turn_months(n);
        }
        true
    }

    fn focusable(&self) -> bool {
        true
    }

    fn key(&self, key: &Key) -> bool {
        // When picking a range, the keys move its end; the start stays.
        let anchor = self.picks_range().then(|| self.selected_date()).flatten();
        let current = if self.picks_range() { self.0.range_end.get().or(anchor) } else { self.selected_date() };
        let Some(current) = current else {
            // Nothing selected yet: start from today, or the range's edge.
            if matches!(key, Key::Left | Key::Right | Key::Up | Key::Down | Key::Home | Key::End | Key::Enter)
                || matches!(key, Key::Text(s) if s == " ")
            {
                let today = Date::today();
                let start = match (self.0.min.get(), self.0.max.get()) {
                    (Some(min), _) if today < min => min,
                    (_, Some(max)) if today > max => max,
                    _ => today,
                };
                self.set_selected(start);
                return true;
            }
            return false;
        };
        let next = match key {
            Key::Left => current.add_days(-1),
            Key::Right => current.add_days(1),
            Key::Up => current.add_days(-7),
            Key::Down => current.add_days(7),
            Key::Home => current.first_of_month(),
            Key::End => Date { day: days_in_month(current.year, current.month), ..current },
            _ => return false,
        };
        // Stop at the range's edge rather than skipping the move.
        let next = match (self.0.min.get(), self.0.max.get()) {
            (Some(min), _) if next < min => min,
            (_, Some(max)) if next > max => max,
            _ => next,
        };
        match anchor {
            Some(start) => self.set_range(start, next),
            None => self.set_selected(next),
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    fn d(y: i32, m: u32, day: u32) -> Date {
        Date::new(y, m, day).unwrap()
    }

    #[test]
    fn date_math() {
        assert_eq!(Date::from_days(0), d(1970, 1, 1));
        assert_eq!(d(2000, 3, 1).days() - d(2000, 2, 28).days(), 2); // leap year
        assert_eq!(d(1900, 3, 1).days() - d(1900, 2, 28).days(), 1); // not one
        for n in [-800_000, -1, 0, 59, 10_957, 20_795, 1_000_000] {
            assert_eq!(Date::from_days(n).days(), n);
        }
        assert_eq!(d(2026, 12, 8).weekday(), Weekday::Tuesday);
        assert_eq!(d(1970, 1, 1).weekday(), Weekday::Thursday);
        assert_eq!(d(2024, 1, 31).add_months(1), d(2024, 2, 29));
        assert_eq!(d(2024, 1, 15).add_months(-13), d(2022, 12, 15));
        assert_eq!(d(2026, 12, 31).add_days(1), d(2027, 1, 1));
        assert_eq!(Date::new(2023, 2, 29), None);
        assert_eq!(Date::new(2023, 13, 1), None);
        assert_eq!(d(2026, 1, 5).to_string(), "2026-01-05");
        assert!(d(2026, 1, 5) < d(2026, 2, 1));
        let d = d(2026, 3, 8);
        assert_eq!(d.format("%d.%m.%Y"), "08.03.2026");
        assert_eq!(d.format("%a, %b %-d %y"), "Sun, Mar 8 26");
        assert_eq!(d.format("%A %-m/%-d 100%% %q %"), "Sunday 3/8 100% %q %");
    }

    #[test]
    fn grid_starts_on_the_first_weekday() {
        // December 2026 starts on a Tuesday.
        let cal = Calendar::new().selected(d(2026, 12, 8));
        assert_eq!(cal.grid_start(), d(2026, 11, 30));
        let cal = cal.first_weekday(Weekday::Sunday);
        assert_eq!(cal.grid_start(), d(2026, 11, 29));
        // A month starting on the first weekday starts the grid itself.
        cal.show_month(2026, 11);
        assert_eq!(cal.grid_start(), d(2026, 11, 1));
    }

    #[test]
    fn keys_move_the_selection_within_the_range() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let cal = Calendar::new().bounds(d(2026, 1, 1), d(2026, 2, 10)).selected(d(2026, 1, 30));
        let s = seen.clone();
        cal.on_change(move |_, date| s.borrow_mut().push(date));

        cal.key(&Key::Right);
        cal.key(&Key::Right); // into February: the month turns
        assert_eq!(cal.shown_month(), (2026, 2));
        cal.key(&Key::Down);
        cal.key(&Key::Down); // past the range: stops at its end
        cal.key(&Key::Down); // already there: no change
        cal.key(&Key::Home);
        cal.key(&Key::Up); // back into January
        assert_eq!(
            *seen.borrow(),
            vec![d(2026, 1, 31), d(2026, 2, 1), d(2026, 2, 8), d(2026, 2, 10), d(2026, 2, 1), d(2026, 1, 25)]
        );
        assert_eq!(cal.shown_month(), (2026, 1));
        assert!(!cal.can_turn(-1));
        assert!(cal.can_turn(1));
        assert!(!cal.can_turn(2));

        cal.set_selected(d(2025, 6, 1)); // outside the range
        assert_eq!(cal.selected_date(), Some(d(2026, 1, 25)));
        cal.set_bounds(Some(d(2026, 2, 1)), None); // drops the selection
        assert_eq!(cal.selected_date(), None);
    }

    #[test]
    fn clicks_pick_days_and_turn_months() {
        let cal = Calendar::new().selected(d(2026, 12, 8));
        cal.layout_for_test();
        let run = |p: Point| {
            let mut out = Vec::new();
            cal.click(p, p, &mut out);
            out.into_iter().for_each(|a| a());
        };
        // Row 0, column 3 (Monday first): Thursday December 3.
        let c = cal.cell(0, 3);
        run(Point::new(c.x + 5.0, c.y + 5.0));
        assert_eq!(cal.selected_date(), Some(d(2026, 12, 3)));
        // Row 0, column 0 is November 30: selecting it turns the month.
        let c = cal.cell(0, 0);
        run(Point::new(c.x + 5.0, c.y + 5.0));
        assert_eq!(cal.selected_date(), Some(d(2026, 11, 30)));
        assert_eq!(cal.shown_month(), (2026, 11));

        let (prev, next) = cal.arrows();
        run(Point::new(next.x + 5.0, next.y + 5.0));
        run(Point::new(next.x + 5.0, next.y + 5.0));
        assert_eq!(cal.shown_month(), (2027, 1));
        run(Point::new(prev.x + 5.0, prev.y + 5.0));
        assert_eq!(cal.shown_month(), (2026, 12));
        assert!(cal.scroll(Point::new(prev.x + 5.0, prev.y + 5.0), 1.0));
        assert_eq!(cal.shown_month(), (2026, 11));
    }

    #[test]
    fn picks_a_range_in_two_clicks() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let cal = Calendar::new().pick_range().selected(d(2026, 12, 8));
        assert_eq!(cal.range(), Some((d(2026, 12, 8), d(2026, 12, 8))));
        let s = seen.clone();
        cal.on_range_change(move |_, a, b| s.borrow_mut().push((a, b)));
        cal.layout_for_test();
        let click = |row, column| {
            let c = cal.cell(row, column);
            let p = Point::new(c.x + 5.0, c.y + 5.0);
            let mut out = Vec::new();
            cal.click(p, p, &mut out);
            out.into_iter().for_each(|a| a());
        };
        click(2, 3); // Thursday December 17: starts a new range
        assert_eq!(cal.range(), None);
        let preview = cal.shown_range(Some(Part::Day(d(2026, 12, 10))));
        assert_eq!(preview, Some((d(2026, 12, 10), d(2026, 12, 17))));
        click(1, 1); // Tuesday December 8, before the start: the ends swap
        assert_eq!(cal.range(), Some((d(2026, 12, 8), d(2026, 12, 17))));
        cal.key(&Key::Right); // moves the last day, keeping the first
        assert_eq!(cal.range(), Some((d(2026, 12, 8), d(2026, 12, 18))));
        assert_eq!(
            *seen.borrow(),
            vec![(d(2026, 12, 8), d(2026, 12, 17)), (d(2026, 12, 8), d(2026, 12, 18))]
        );
    }

    impl Calendar {
        /// Lay out at the origin without needing a font.
        fn layout_for_test(&self) {
            self.0.base.set_rect(Rect::new(Point::ZERO, Size::new(7.0 * CELL, HEADER + WEEKDAYS + 6.0 * CELL)));
        }
    }
}
