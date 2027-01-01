use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use super::checkbox::faded;
use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessChild, AccessNode, AccessRole};
use crate::ui::finger;
use crate::ui::icons::{self, Icon};
use crate::ui::modifiers;
use crate::ui::theme::{self, Theme};
use crate::ui::widget::{Action, Constraints, Input, Key, Widget, WidgetBase};

/// Side of a day's square cell.
const CELL: f32 = 32.0;
/// Height of the header with the month name and the arrows.
const HEADER: f32 = 36.0;
/// Height of the row of weekday names.
const WEEKDAYS: f32 = 24.0;
/// Width of the week number column.
const WEEK_COL: f32 = 28.0;
/// Space between months shown side by side.
const MONTH_GAP: f32 = 16.0;
/// Height of the row with the Today and Clear buttons.
const FOOTER: f32 = 36.0;
/// Width of a footer button.
const FOOTER_BUTTON: f32 = 84.0;
/// Size of the arrows' icons.
const ARROW_ICON: f32 = 10.0;
/// Width of the focus ring.
const RING: f32 = 1.5;
/// Diameter of a day's marker dots, and how many are drawn at most.
const DOT: f32 = 4.0;
const MAX_DOTS: usize = 3;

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
    pub const ALL: [Weekday; 7] = [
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

    /// Saturday or Sunday.
    pub fn is_weekend(self) -> bool {
        matches!(self, Weekday::Saturday | Weekday::Sunday)
    }
}

/// Month and weekday names, and the calendar's button labels, in some
/// language. Short names are the first letters of the full ones (three
/// for `%b` / `%a`, two for a calendar's weekday heading).
///
/// ```ignore
/// let calendar = Calendar::new().locale(Locale::german()).first_weekday(Weekday::Monday);
/// let croatian = Locale::new(
///     ["siječanj", "veljača", /* ... */ "prosinac"],
///     ["ponedjeljak", "utorak", /* ... */ "nedjelja"],
/// ).buttons("Danas", "Obriši");
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Locale {
    months: [String; 12],
    weekdays: [String; 7],
    today: String,
    clear: String,
}

impl Default for Locale {
    fn default() -> Self {
        Self::english()
    }
}

impl Locale {
    /// Month names from January, weekday names from Monday. The buttons
    /// say "Today" and "Clear" (see `buttons`).
    pub fn new(months: [&str; 12], weekdays: [&str; 7]) -> Self {
        Locale {
            months: months.map(String::from),
            weekdays: weekdays.map(String::from),
            today: "Today".into(),
            clear: "Clear".into(),
        }
    }

    /// The labels of the calendar's Today and Clear buttons.
    pub fn buttons(mut self, today: impl Into<String>, clear: impl Into<String>) -> Self {
        self.today = today.into();
        self.clear = clear.into();
        self
    }

    pub fn english() -> Self {
        Locale::new(
            [
                "January",
                "February",
                "March",
                "April",
                "May",
                "June",
                "July",
                "August",
                "September",
                "October",
                "November",
                "December",
            ],
            ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"],
        )
    }

    pub fn german() -> Self {
        Locale::new(
            [
                "Januar",
                "Februar",
                "März",
                "April",
                "Mai",
                "Juni",
                "Juli",
                "August",
                "September",
                "Oktober",
                "November",
                "Dezember",
            ],
            ["Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag", "Sonntag"],
        )
        .buttons("Heute", "Löschen")
    }

    pub fn french() -> Self {
        Locale::new(
            [
                "janvier",
                "février",
                "mars",
                "avril",
                "mai",
                "juin",
                "juillet",
                "août",
                "septembre",
                "octobre",
                "novembre",
                "décembre",
            ],
            ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"],
        )
        .buttons("Aujourd'hui", "Effacer")
    }

    pub fn spanish() -> Self {
        Locale::new(
            [
                "enero",
                "febrero",
                "marzo",
                "abril",
                "mayo",
                "junio",
                "julio",
                "agosto",
                "septiembre",
                "octubre",
                "noviembre",
                "diciembre",
            ],
            ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"],
        )
        .buttons("Hoy", "Borrar")
    }

    /// The name of `month` (1–12).
    pub fn month_name(&self, month: u32) -> &str {
        &self.months[(month.clamp(1, 12) - 1) as usize]
    }

    /// The first three letters of `month`'s (1–12) name.
    pub fn short_month_name(&self, month: u32) -> String {
        self.month_name(month).chars().take(3).collect()
    }

    pub fn weekday_name(&self, day: Weekday) -> &str {
        &self.weekdays[day.index()]
    }

    /// The first three letters of `day`'s name.
    pub fn short_weekday_name(&self, day: Weekday) -> String {
        self.weekday_name(day).chars().take(3).collect()
    }

    /// The Today button's label.
    pub fn today_label(&self) -> &str {
        &self.today
    }

    /// The Clear button's label.
    pub fn clear_label(&self) -> &str {
        &self.clear
    }

    /// Two letters of `day`'s name, capitalized, for a weekday heading.
    fn heading(&self, day: Weekday) -> String {
        capitalized(&self.weekday_name(day).chars().take(2).collect::<String>())
    }

    /// The month whose name starts with `word` (at least three letters,
    /// or the whole name), ignoring case.
    fn find_month(&self, word: &str) -> Option<u32> {
        find_name(&self.months, word).map(|i| i as u32 + 1)
    }
}

/// Index of the name in `names` that `word` starts (or is), ignoring case.
fn find_name(names: &[String], word: &str) -> Option<usize> {
    let word = word.to_lowercase();
    names.iter().position(|name| {
        let name = name.to_lowercase();
        name == word || (word.chars().count() >= 3 && name.starts_with(&word))
    })
}

fn capitalized(s: &str) -> String {
    let mut chars = s.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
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
        ((1..=12).contains(&month) && (1..=days_in_month(year, month)).contains(&day)).then_some(Date {
            year,
            month,
            day,
        })
    }

    /// Today, in UTC (there is no time zone support yet).
    pub fn today() -> Date {
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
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

    /// The same day `n` years later (earlier if negative); Feb 29 becomes
    /// Feb 28 in a year that has none.
    pub fn add_years(self, n: i32) -> Date {
        self.add_months(n * 12)
    }

    /// Days from this date to `other` (negative if `other` comes first).
    pub fn days_until(self, other: Date) -> i64 {
        other.days() - self.days()
    }

    /// The ISO 8601 week this day is in, as (year, week 1–53). Weeks start
    /// on Monday, and week 1 is the one with the year's first Thursday, so
    /// early January can belong to the year before.
    pub fn iso_week(self) -> (i32, u32) {
        let thursday = self.add_days(3 - self.weekday().index() as i64);
        let first = Date { year: thursday.year, month: 1, day: 1 };
        (thursday.year, ((thursday.days() - first.days()) / 7 + 1) as u32)
    }

    /// The day the week this date is in starts on, if weeks start on `first`.
    pub fn start_of_week(self, first: Weekday) -> Date {
        let back = (self.weekday().index() + 7 - first.index()) % 7;
        self.add_days(-(back as i64))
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
    /// | `%V` | ISO week number | `10` |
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
        self.format_in(pattern, &Locale::english())
    }

    /// Like `format`, with month and weekday names from `locale`.
    pub fn format_in(self, pattern: &str, locale: &Locale) -> String {
        let mut out = String::with_capacity(pattern.len() + 8);
        let mut chars = pattern.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '%' {
                out.push(c);
                continue;
            }
            let pad = chars.next_if_eq(&'-').is_none();
            let num = |n: u32| if pad { format!("{n:02}") } else { n.to_string() };
            match chars.next() {
                Some('Y') => out.push_str(&self.year.to_string()),
                Some('y') => out.push_str(&format!("{:02}", self.year.rem_euclid(100))),
                Some('m') => out.push_str(&num(self.month)),
                Some('d') => out.push_str(&num(self.day)),
                Some('B') => out.push_str(locale.month_name(self.month)),
                Some('b') => out.push_str(&locale.short_month_name(self.month)),
                Some('A') => out.push_str(locale.weekday_name(self.weekday())),
                Some('a') => out.push_str(&locale.short_weekday_name(self.weekday())),
                Some('V') => out.push_str(&num(self.iso_week().1)),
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

    /// Read a date written in `pattern` (the codes of `format`; `%-d` and
    /// `%d` both take one or two digits). Forgiving: case is ignored, month
    /// and weekday names may be cut short (at least three letters), any of
    /// `. - /` matches any other, a `,` may be left out, and spaces are
    /// optional. `%y` means 1970–2069. A weekday name is read but not
    /// checked. `None` if the text does not fit or there is no such day.
    ///
    /// ```ignore
    /// assert_eq!(Date::parse("8.3.2026", "%d.%m.%Y"), Date::new(2026, 3, 8));
    /// assert_eq!(Date::parse("mar 8 2026", "%B %-d, %Y"), Date::new(2026, 3, 8));
    /// ```
    pub fn parse(text: &str, pattern: &str) -> Option<Date> {
        Date::parse_in(text, pattern, &Locale::english())
    }

    /// Like `parse`, with month and weekday names from `locale`.
    pub fn parse_in(text: &str, pattern: &str, locale: &Locale) -> Option<Date> {
        let text: Vec<char> = text.trim().chars().collect();
        let mut at = 0;
        let skip_spaces = |at: &mut usize| {
            while text.get(*at).is_some_and(|c| c.is_whitespace()) {
                *at += 1;
            }
        };
        let (mut year, mut month, mut day) = (None, None, None);
        let mut chars = pattern.trim().chars().peekable();
        while let Some(c) = chars.next() {
            if c == '%' {
                chars.next_if_eq(&'-');
                skip_spaces(&mut at);
                match chars.next()? {
                    'Y' => year = Some(read_number(&text, &mut at, 1, 6)? as i32),
                    'y' => {
                        let n = read_number(&text, &mut at, 2, 2)? as i32;
                        year = Some(if n < 70 { 2000 + n } else { 1900 + n });
                    }
                    'm' => month = Some(read_number(&text, &mut at, 1, 2)?),
                    'd' => day = Some(read_number(&text, &mut at, 1, 2)?),
                    'V' => {
                        read_number(&text, &mut at, 1, 2)?;
                    }
                    'B' | 'b' => month = Some(locale.find_month(&read_word(&text, &mut at))?),
                    'A' | 'a' => {
                        find_name(&locale.weekdays, &read_word(&text, &mut at))?;
                    }
                    '%' if text.get(at) == Some(&'%') => at += 1,
                    _ => return None,
                }
            } else if c.is_whitespace() {
                skip_spaces(&mut at);
            } else {
                skip_spaces(&mut at);
                let seps = ['.', '-', '/'];
                match text.get(at) {
                    Some(&t) if t.to_lowercase().eq(c.to_lowercase()) => at += 1,
                    Some(t) if seps.contains(&c) && seps.contains(t) => at += 1,
                    // An optional comma, or a separator replaced by a space.
                    _ if c == ',' || (seps.contains(&c) && at > 0 && text[at - 1].is_whitespace()) => {}
                    _ => return None,
                }
            }
        }
        skip_spaces(&mut at);
        if at != text.len() {
            return None;
        }
        Date::new(year?, month?, day?)
    }

    /// The first day of this date's month.
    pub fn first_of_month(self) -> Date {
        Date { day: 1, ..self }
    }

    /// The last day of this date's month.
    pub fn last_of_month(self) -> Date {
        Date { day: days_in_month(self.year, self.month), ..self }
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

/// At least `min` and at most `max` digits from `text` at `at`.
fn read_number(text: &[char], at: &mut usize, min: usize, max: usize) -> Option<u32> {
    let start = *at;
    while *at - start < max && text.get(*at).is_some_and(|c| c.is_ascii_digit()) {
        *at += 1;
    }
    if *at - start < min {
        return None;
    }
    text[start..*at].iter().collect::<String>().parse().ok()
}

/// The letters from `text` at `at`.
fn read_word(text: &[char], at: &mut usize) -> String {
    let start = *at;
    while text.get(*at).is_some_and(|c| c.is_alphabetic()) {
        *at += 1;
    }
    text[start..*at].iter().collect()
}

impl fmt::Display for Date {
    /// ISO 8601: `2026-12-08`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// Not an ISO 8601 date (`YYYY-MM-DD`), or no such day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseDateError;

impl fmt::Display for ParseDateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not a date in the form YYYY-MM-DD")
    }
}

impl std::error::Error for ParseDateError {}

impl FromStr for Date {
    type Err = ParseDateError;

    /// ISO 8601, as `Display` writes it: `"2026-12-08".parse::<Date>()`.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Date::parse(s, "%Y-%m-%d").ok_or(ParseDateError)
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

/// Run the callback in `slot`, taken out while it runs so it may replace
/// itself; put back unless it did.
pub(super) fn run_callback<F: ?Sized>(slot: &RefCell<Option<Box<F>>>, run: impl FnOnce(&mut F)) {
    let Some(mut f) = slot.borrow_mut().take() else {
        return;
    };
    run(&mut *f);
    let mut slot = slot.borrow_mut();
    if slot.is_none() {
        *slot = Some(f);
    }
}

type ChangeFn = Box<dyn FnMut(&Calendar, Date)>;
type RangeFn = Box<dyn FnMut(&Calendar, Date, Date)>;
type DatesFn = Box<dyn FnMut(&Calendar, &[Date])>;
type MonthFn = Box<dyn FnMut(&Calendar, i32, u32)>;
type ClearFn = Box<dyn FnMut(&Calendar)>;
type DisabledFn = Box<dyn Fn(Date) -> bool>;

/// What a calendar shows: days of a month, months of a year, or years.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CalendarView {
    #[default]
    Days,
    /// The twelve months of a year, to jump to one.
    Months,
    /// Twelve years around a decade, to jump to one.
    Years,
}

/// How many days a calendar picks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Single,
    Range,
    Multiple,
}

/// A month view for picking a day: a header with the month's name and
/// arrows to the previous and next month, then six weeks of days.
///
/// Clicking a day selects it; days of the neighboring months are shown
/// dimmed and selecting one turns to its month. While the calendar has
/// focus, Left/Right move the selection by a day, Up/Down by a week,
/// Home/End to the month's first/last day, PageUp/PageDown by a month
/// (with Shift, a year). The mouse wheel turns months.
///
/// Clicking the month's name zooms out to the months of its year, and
/// clicking the year there to a dozen years; picking one zooms back in
/// (keys: arrows move, Enter picks, Escape goes back).
///
/// With `pick_range`, it picks a span of days instead: the first click sets
/// where it starts, the second where it ends (the days between are shaded,
/// and follow the pointer in between clicks). The keys then move its end.
/// With `pick_multiple`, clicks (or Space) toggle any number of days.
///
/// Also: several months side by side (`months`), ISO week numbers
/// (`week_numbers`; clicking one picks the week when picking a range),
/// days that can't be picked (`bounds`, `disabled`), colored dots under
/// days (`mark`), Today and Clear buttons, and other languages (`locale`).
///
/// ```ignore
/// let calendar = Calendar::new().selected(Date::today()).first_weekday(Weekday::Sunday);
/// calendar.on_change(|_, date| println!("picked {date}"));
/// let trip = Calendar::new().pick_range().months(2).bounds(Date::today(), Date::today().add_days(90));
/// trip.on_range_change(|_, from, to| println!("{from} to {to}"));
/// let work = Calendar::new().disabled(|d| d.weekday().is_weekend()).today_button(true);
/// ```
///
/// Cloning gives another handle to the same calendar, not a copy.
#[derive(Clone)]
pub struct Calendar(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    /// The first day of the (first) month on show. In the months view, its
    /// month is the one the keys are on; in the years view, its year.
    month: Cell<Date>,
    /// The selected day; when picking a range, where it starts.
    selected: Cell<Option<Date>>,
    /// When picking a range: where it ends, `None` until the second click.
    range_end: Cell<Option<Date>>,
    /// When picking several days: all of them, in order.
    dates: RefCell<Vec<Date>>,
    /// When picking several days: the day the keys are on.
    cursor: Cell<Option<Date>>,
    mode: Cell<Mode>,
    view: Cell<CalendarView>,
    first_weekday: Cell<Weekday>,
    min: Cell<Option<Date>>,
    max: Cell<Option<Date>>,
    disabled: RefCell<Option<DisabledFn>>,
    marks: RefCell<HashMap<Date, Vec<Color>>>,
    /// How many months are shown side by side.
    months: Cell<usize>,
    week_numbers: Cell<bool>,
    /// Whether days of the neighboring months fill the grid; `None`: only
    /// when one month is shown.
    outside_days: Cell<Option<bool>>,
    today_button: Cell<bool>,
    clear_button: Cell<bool>,
    locale: RefCell<Locale>,
    on_change: RefCell<Option<ChangeFn>>,
    on_range_change: RefCell<Option<RangeFn>>,
    on_dates_change: RefCell<Option<DatesFn>>,
    on_month_change: RefCell<Option<MonthFn>>,
    on_clear: RefCell<Option<ClearFn>>,
    /// Draw the focus ring even without focus (inside a `DatePicker`'s
    /// popup, which the picker keeps focus for).
    show_focus: Cell<bool>,
}

/// What is under a point of the calendar.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Previous,
    Next,
    /// The month name (or year) in the header: zooms out.
    Title,
    Day(Date),
    /// A week number; the date is the first day of its row.
    Week(Date),
    /// In the months view: the first day of a month.
    Month(Date),
    /// In the years view.
    Year(i32),
    Today,
    Clear,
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
            dates: RefCell::new(Vec::new()),
            cursor: Cell::new(None),
            mode: Cell::new(Mode::Single),
            view: Cell::new(CalendarView::Days),
            first_weekday: Cell::new(Weekday::Monday),
            min: Cell::new(None),
            max: Cell::new(None),
            disabled: RefCell::new(None),
            marks: RefCell::new(HashMap::new()),
            months: Cell::new(1),
            week_numbers: Cell::new(false),
            outside_days: Cell::new(None),
            today_button: Cell::new(false),
            clear_button: Cell::new(false),
            locale: RefCell::new(Locale::english()),
            on_change: RefCell::new(None),
            on_range_change: RefCell::new(None),
            on_dates_change: RefCell::new(None),
            on_month_change: RefCell::new(None),
            on_clear: RefCell::new(None),
            show_focus: Cell::new(false),
        }))
    }

    /// Start with `date` selected and its month shown, without calling
    /// `on_change`. Ignored if it can't be picked.
    pub fn selected(self, date: Date) -> Self {
        if self.allowed(date) {
            match self.mode() {
                Mode::Multiple => *self.0.dates.borrow_mut() = vec![date],
                Mode::Range => {
                    self.0.selected.set(Some(date));
                    self.0.range_end.set(Some(date));
                }
                Mode::Single => self.0.selected.set(Some(date)),
            }
            self.0.month.set(date.first_of_month());
        }
        self
    }

    /// Pick a span of days (from–to) rather than one day.
    pub fn pick_range(self) -> Self {
        self.0.mode.set(Mode::Range);
        self.0.range_end.set(self.0.selected.get());
        self
    }

    /// Whether this calendar picks a span of days (see `pick_range`).
    pub fn picks_range(&self) -> bool {
        self.mode() == Mode::Range
    }

    /// Pick any number of days: a click (or Space) adds a day, or takes it
    /// out again. See `selected_dates` and `on_dates_change`.
    pub fn pick_multiple(self) -> Self {
        self.0.mode.set(Mode::Multiple);
        let date = self.0.selected.take();
        self.0.range_end.set(None);
        *self.0.dates.borrow_mut() = date.into_iter().collect();
        self
    }

    /// Whether this calendar picks several days (see `pick_multiple`).
    pub fn picks_multiple(&self) -> bool {
        self.mode() == Mode::Multiple
    }

    /// Start with the days from `from` to `to` selected (in either order),
    /// without calling `on_range_change`. Turns on `pick_range`.
    pub fn selected_range(self, from: Date, to: Date) -> Self {
        let (from, to) = (from.min(to), from.max(to));
        if self.allowed(from) && self.allowed(to) {
            self.0.mode.set(Mode::Range);
            self.0.selected.set(Some(from));
            self.0.range_end.set(Some(to));
            self.0.month.set(from.first_of_month());
        }
        self
    }

    /// Start with these days selected, without calling `on_dates_change`.
    /// Turns on `pick_multiple`.
    pub fn selected_dates(self, dates: impl IntoIterator<Item = Date>) -> Self {
        let this = self.pick_multiple();
        let mut picked: Vec<Date> = dates.into_iter().filter(|&d| this.allowed(d)).collect();
        picked.sort();
        picked.dedup();
        if let Some(&first) = picked.first() {
            this.0.month.set(first.first_of_month());
        }
        *this.0.dates.borrow_mut() = picked;
        this
    }

    /// The day weeks start on (default Monday).
    pub fn first_weekday(self, day: Weekday) -> Self {
        self.set_first_weekday(day);
        self
    }

    pub fn set_first_weekday(&self, day: Weekday) {
        self.0.first_weekday.set(day);
    }

    pub fn get_first_weekday(&self) -> Weekday {
        self.0.first_weekday.get()
    }

    /// Show `n` months side by side (at least one), e.g. two for picking
    /// a trip. Days of neighboring months are then left out of each grid.
    pub fn months(self, n: usize) -> Self {
        self.set_months(n);
        self
    }

    pub fn set_months(&self, n: usize) {
        self.0.months.set(n.max(1));
    }

    /// How many months are shown side by side.
    pub fn month_count(&self) -> usize {
        self.0.months.get()
    }

    /// Show ISO week numbers to the left of each week. While picking a
    /// range, clicking one picks that week; while picking several days,
    /// it adds (or takes out) the whole week.
    pub fn week_numbers(self, show: bool) -> Self {
        self.0.week_numbers.set(show);
        self
    }

    pub fn set_week_numbers(&self, show: bool) {
        self.0.week_numbers.set(show);
    }

    /// Whether days of the previous and next month fill the grid's gaps
    /// (default: yes with one month on show, no with several).
    pub fn show_outside_days(self, show: bool) -> Self {
        self.0.outside_days.set(Some(show));
        self
    }

    /// A Today button below the days: shows this month and picks today.
    pub fn today_button(self, show: bool) -> Self {
        self.0.today_button.set(show);
        self
    }

    /// A Clear button below the days: picks nothing and calls `on_clear`.
    pub fn clear_button(self, show: bool) -> Self {
        self.0.clear_button.set(show);
        self
    }

    /// Month and weekday names and button labels (default English).
    pub fn locale(self, locale: Locale) -> Self {
        self.set_locale(locale);
        self
    }

    pub fn set_locale(&self, locale: Locale) {
        *self.0.locale.borrow_mut() = locale;
    }

    pub fn get_locale(&self) -> Locale {
        self.0.locale.borrow().clone()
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
        self.drop_disallowed();
    }

    /// Days for which `f` returns true can't be picked (they are dimmed and
    /// struck through), e.g. weekends or booked days. Drops them from the
    /// selection. A range may still span them.
    pub fn disabled(self, f: impl Fn(Date) -> bool + 'static) -> Self {
        self.set_disabled(Some(Box::new(f)));
        self
    }

    /// Change which days can't be picked (`None`: all can).
    pub fn set_disabled(&self, f: Option<Box<dyn Fn(Date) -> bool>>) {
        *self.0.disabled.borrow_mut() = f;
        self.drop_disallowed();
    }

    /// Whether `date` can be picked: within the `bounds` and not `disabled`.
    pub fn is_allowed(&self, date: Date) -> bool {
        self.allowed(date)
    }

    /// Put a dot of `color` under `date` (up to three show), e.g. for
    /// events on that day.
    pub fn mark(&self, date: Date, color: Color) {
        self.0.marks.borrow_mut().entry(date).or_default().push(color);
    }

    /// Take the dots off `date`.
    pub fn unmark(&self, date: Date) {
        self.0.marks.borrow_mut().remove(&date);
    }

    /// Take all the dots off.
    pub fn clear_marks(&self) {
        self.0.marks.borrow_mut().clear();
    }

    /// The colors of `date`'s dots.
    pub fn marks(&self, date: Date) -> Vec<Color> {
        self.0.marks.borrow().get(&date).cloned().unwrap_or_default()
    }

    /// The selected day; when picking a range, the day it starts on; when
    /// picking several, the earliest.
    pub fn selected_date(&self) -> Option<Date> {
        match self.mode() {
            Mode::Multiple => self.0.dates.borrow().first().copied(),
            _ => self.0.selected.get(),
        }
    }

    /// When picking several days: all of them, earliest first.
    pub fn dates(&self) -> Vec<Date> {
        self.0.dates.borrow().clone()
    }

    /// When picking several days: select exactly these (those that can be
    /// picked). Calls `on_dates_change` if that changes anything.
    pub fn set_dates(&self, dates: impl IntoIterator<Item = Date>) {
        let mut picked: Vec<Date> = dates.into_iter().filter(|&d| self.allowed(d)).collect();
        picked.sort();
        picked.dedup();
        if self.picks_multiple() && *self.0.dates.borrow() != picked {
            *self.0.dates.borrow_mut() = picked;
            self.fire_dates();
        }
    }

    /// When picking several days: add `date`, or take it out if it is in.
    /// Calls `on_dates_change`. Does nothing for a day that can't be picked.
    pub fn toggle(&self, date: Date) {
        if !self.picks_multiple() || !self.allowed(date) {
            return;
        }
        {
            let mut dates = self.0.dates.borrow_mut();
            match dates.binary_search(&date) {
                Ok(i) => {
                    dates.remove(i);
                }
                Err(i) => dates.insert(i, date),
            }
        }
        self.0.cursor.set(Some(date));
        self.reveal(date);
        self.fire_dates();
    }

    /// When picking a range: its first and last day, once both are picked.
    pub fn range(&self) -> Option<(Date, Date)> {
        Some((self.0.selected.get()?, self.0.range_end.get()?))
    }

    /// Select the days from `from` to `to` (in either order) and show the
    /// month `to` is in. Calls `on_range_change` if the range changes; does
    /// nothing if either end can't be picked or not picking a range.
    pub fn set_range(&self, from: Date, to: Date) {
        if !self.picks_range() || !self.allowed(from) || !self.allowed(to) {
            return;
        }
        self.reveal(to);
        let (from, to) = (from.min(to), from.max(to));
        if self.range() != Some((from, to)) {
            self.0.selected.set(Some(from));
            self.0.range_end.set(Some(to));
            run_callback(&self.0.on_range_change, |f| f(self, from, to));
        }
    }

    /// Select `date` and show its month. Calls `on_change` if the selection
    /// actually changes; a day that can't be picked does nothing. When
    /// picking a range, selects just that day (a range of one); when
    /// picking several, adds it.
    pub fn set_selected(&self, date: Date) {
        match self.mode() {
            Mode::Range => return self.set_range(date, date),
            Mode::Multiple => {
                if !self.0.dates.borrow().contains(&date) {
                    self.toggle(date);
                }
                return;
            }
            Mode::Single => {}
        }
        if !self.allowed(date) {
            return;
        }
        self.reveal(date);
        if self.0.selected.replace(Some(date)) != Some(date) {
            run_callback(&self.0.on_change, |f| f(self, date));
        }
    }

    /// Select nothing. Calls neither `on_change` nor `on_range_change`.
    pub fn clear_selection(&self) {
        self.0.selected.set(None);
        self.0.range_end.set(None);
        self.0.dates.borrow_mut().clear();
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

    /// When picking several days: what to do when one is added or taken
    /// out. Gets this calendar and all the picked days, earliest first.
    pub fn on_dates_change(&self, f: impl FnMut(&Calendar, &[Date]) + 'static) {
        *self.0.on_dates_change.borrow_mut() = Some(Box::new(f));
    }

    /// What to do when another month is shown (by the arrows, the wheel,
    /// the keys or a pick). Gets this calendar, the year and the month
    /// (1–12) of the first month on show, e.g. to `mark` its events.
    pub fn on_month_change(&self, f: impl FnMut(&Calendar, i32, u32) + 'static) {
        *self.0.on_month_change.borrow_mut() = Some(Box::new(f));
    }

    /// What to do when the Clear button is clicked (after it clears).
    pub fn on_clear(&self, f: impl FnMut(&Calendar) + 'static) {
        *self.0.on_clear.borrow_mut() = Some(Box::new(f));
    }

    /// The year and month (1–12) on show (the first, if several).
    pub fn shown_month(&self) -> (i32, u32) {
        let m = self.0.month.get();
        (m.year(), m.month())
    }

    /// Show `month` (1–12, clamped) of `year`. Keeps the selection.
    pub fn show_month(&self, year: i32, month: u32) {
        self.set_month(Date { year, month: month.clamp(1, 12), day: 1 });
    }

    /// Show the month `n` months after the one on show (before if negative).
    pub fn turn_months(&self, n: i32) {
        self.set_month(self.0.month.get().add_months(n));
    }

    /// What the calendar shows: days, months or years.
    pub fn view(&self) -> CalendarView {
        self.0.view.get()
    }

    /// Show days, or zoom out to the months of the year on show, or to
    /// the years around it.
    pub fn set_view(&self, view: CalendarView) {
        self.0.view.set(view);
    }

    /// Show today's month and pick today, if it can be picked; like the
    /// Today button.
    pub fn go_to_today(&self) {
        let today = Date::today();
        self.0.view.set(CalendarView::Days);
        if self.allowed(today) {
            self.pick(today);
        } else {
            self.reveal(today);
        }
    }

    fn mode(&self) -> Mode {
        self.0.mode.get()
    }

    fn set_month(&self, first: Date) {
        let first = first.first_of_month();
        if self.0.month.replace(first) != first {
            run_callback(&self.0.on_month_change, |f| f(self, first.year, first.month));
        }
    }

    /// Turn the months, if needed, so `date` is on show.
    fn reveal(&self, date: Date) {
        let first = self.0.month.get();
        let shown = self.month_count() as i32;
        let target = date.first_of_month();
        if target < first {
            self.set_month(target);
        } else if target > first.add_months(shown - 1) {
            self.set_month(target.add_months(1 - shown));
        }
    }

    fn fire_dates(&self) {
        let dates = self.dates();
        run_callback(&self.0.on_dates_change, |f| f(self, &dates));
    }

    /// Take out of the selection whatever can no longer be picked.
    fn drop_disallowed(&self) {
        let outside = |d: Option<Date>| d.is_some_and(|d| !self.allowed(d));
        if outside(self.0.selected.get()) || outside(self.0.range_end.get()) {
            self.0.selected.set(None);
            self.0.range_end.set(None);
        }
        let dates: Vec<Date> = self.0.dates.borrow().iter().copied().filter(|&d| self.allowed(d)).collect();
        *self.0.dates.borrow_mut() = dates;
    }

    /// A click on `date` (or the Today button): select it, toggle it, or
    /// start or end a range.
    fn pick(&self, date: Date) {
        match self.mode() {
            Mode::Single => self.set_selected(date),
            Mode::Multiple => self.toggle(date),
            Mode::Range => match (self.0.selected.get(), self.0.range_end.get()) {
                (Some(start), None) => self.set_range(start, date),
                _ => {
                    self.0.selected.set(Some(date));
                    self.0.range_end.set(None);
                    self.reveal(date);
                }
            },
        }
    }

    /// A click on a week number: pick (or toggle) the days of the week
    /// starting at `start` that can be picked.
    fn pick_week(&self, start: Date) {
        let days: Vec<Date> = (0..7).map(|i| start.add_days(i)).filter(|&d| self.allowed(d)).collect();
        let (Some(&first), Some(&last)) = (days.first(), days.last()) else {
            return;
        };
        match self.mode() {
            Mode::Range => self.set_range(first, last),
            Mode::Multiple => {
                let mut dates = self.dates();
                if days.iter().all(|d| dates.contains(d)) {
                    dates.retain(|d| !days.contains(d));
                } else {
                    dates.extend(days);
                }
                self.set_dates(dates);
            }
            Mode::Single => {}
        }
    }

    /// The Clear button.
    fn clear_clicked(&self) {
        self.clear_selection();
        self.0.cursor.set(None);
        run_callback(&self.0.on_clear, |f| f(self));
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
    fn in_bounds(&self, date: Date) -> bool {
        self.0.min.get().is_none_or(|min| date >= min) && self.0.max.get().is_none_or(|max| date <= max)
    }

    /// Whether `date` is within the bounds and not disabled.
    fn allowed(&self, date: Date) -> bool {
        self.in_bounds(date) && !self.0.disabled.borrow().as_ref().is_some_and(|f| f(date))
    }

    /// Whether some day from `first` to `last` is within the bounds.
    fn span_in_bounds(&self, first: Date, last: Date) -> bool {
        self.0.min.get().is_none_or(|min| last >= min) && self.0.max.get().is_none_or(|max| first <= max)
    }

    fn clamp(&self, date: Date) -> Date {
        match (self.0.min.get(), self.0.max.get()) {
            (Some(min), _) if date < min => min,
            (_, Some(max)) if date > max => max,
            _ => date,
        }
    }

    /// Whether some day of the month `n` months away is within the bounds:
    /// back from the first month on show, or on from the last.
    fn can_turn(&self, n: i32) -> bool {
        let offset = if n > 0 { n + self.month_count() as i32 - 1 } else { n };
        let first = self.0.month.get().add_months(offset);
        self.span_in_bounds(first, first.last_of_month())
    }

    /// The first year in the years view.
    fn decade_start(&self) -> i32 {
        let year = self.0.month.get().year;
        year - year.rem_euclid(10) - 1
    }

    /// Whether the header's arrow toward `dir` (-1 or 1) can be used.
    fn can_go(&self, dir: i32) -> bool {
        match self.view() {
            CalendarView::Days => self.can_turn(dir),
            CalendarView::Months => self.year_in_bounds(self.0.month.get().year + dir),
            CalendarView::Years => {
                let start = self.decade_start() + 1 + 10 * dir;
                self.span_in_bounds(
                    Date { year: start, month: 1, day: 1 },
                    Date { year: start + 9, month: 12, day: 31 },
                )
            }
        }
    }

    /// Move as the header's arrow toward `dir` (-1 or 1) does.
    fn go(&self, dir: i32) {
        let step = match self.view() {
            CalendarView::Days => 1,
            CalendarView::Months => 12,
            CalendarView::Years => 120,
        };
        self.turn_months(step * dir);
    }

    fn year_in_bounds(&self, year: i32) -> bool {
        self.span_in_bounds(Date { year, month: 1, day: 1 }, Date { year, month: 12, day: 31 })
    }

    fn month_in_bounds(&self, first: Date) -> bool {
        self.span_in_bounds(first, first.last_of_month())
    }

    /// The day in the top-left cell of the `m`th month's grid.
    fn grid_start(&self, m: usize) -> Date {
        self.0.month.get().add_months(m as i32).start_of_week(self.0.first_weekday.get())
    }

    fn shows_outside_days(&self) -> bool {
        self.0.outside_days.get().unwrap_or(self.month_count() == 1)
    }

    fn has_footer(&self) -> bool {
        self.0.today_button.get() || self.0.clear_button.get()
    }

    /// Width of one month's grid, with its week numbers.
    fn block_width(&self) -> f32 {
        7.0 * CELL + if self.0.week_numbers.get() { WEEK_COL } else { 0.0 }
    }

    /// The size the calendar wants.
    fn natural_size(&self) -> Size {
        let n = self.month_count() as f32;
        Size::new(
            n * self.block_width() + (n - 1.0) * MONTH_GAP,
            HEADER + WEEKDAYS + 6.0 * CELL + if self.has_footer() { FOOTER } else { 0.0 },
        )
    }

    /// Where the content starts: centered if there is more room.
    fn content(&self) -> Rect {
        let r = self.rect();
        let size = self.natural_size();
        Rect::new(Point::new(r.x + (r.w - size.w).max(0.0) / 2.0, r.y), size)
    }

    /// The left edge of the `m`th month.
    fn block_x(&self, m: usize) -> f32 {
        self.content().x + m as f32 * (self.block_width() + MONTH_GAP)
    }

    /// Where the header's arrows go.
    fn arrows(&self) -> (Rect, Rect) {
        let c = self.content();
        let size = Size::new(CELL, CELL);
        let y = c.y + (HEADER - CELL) / 2.0;
        (Rect::new(Point::new(c.x, y), size), Rect::new(Point::new(c.x + c.w - CELL, y), size))
    }

    /// The header between the arrows over month `m` (in the days view), or
    /// over everything (zoomed out).
    fn title_area(&self, m: usize) -> Rect {
        let c = self.content();
        let (x, w) = match self.view() {
            CalendarView::Days => (self.block_x(m), self.block_width()),
            _ => (c.x, c.w),
        };
        let left = if m == 0 || self.view() != CalendarView::Days { CELL } else { 0.0 };
        let right = if m + 1 == self.month_count() || self.view() != CalendarView::Days { CELL } else { 0.0 };
        Rect::new(Point::new(x + left, c.y), Size::new((w - left - right).max(0.0), HEADER))
    }

    /// The cell of the day in `row` (0–5) and `column` (0–6) of month `m`.
    fn cell(&self, m: usize, row: usize, column: usize) -> Rect {
        let week = if self.0.week_numbers.get() { WEEK_COL } else { 0.0 };
        Rect::new(
            Point::new(
                self.block_x(m) + week + column as f32 * CELL,
                self.content().y + HEADER + WEEKDAYS + row as f32 * CELL,
            ),
            Size::new(CELL, CELL),
        )
    }

    /// The week number of `row` in month `m`.
    fn week_cell(&self, m: usize, row: usize) -> Rect {
        let c = self.cell(m, row, 0);
        Rect::new(Point::new(c.x - WEEK_COL, c.y), Size::new(WEEK_COL, CELL))
    }

    /// Cell `i` (0–11) of the months or years view: four across, three down.
    fn zoom_cell(&self, i: usize) -> Rect {
        let c = self.content();
        let (w, h) = (c.w / 4.0, (WEEKDAYS + 6.0 * CELL) / 3.0);
        Rect::new(Point::new(c.x + (i % 4) as f32 * w, c.y + HEADER + (i / 4) as f32 * h), Size::new(w, h))
    }

    /// Where the Today and Clear buttons go.
    fn footer_buttons(&self) -> (Option<Rect>, Option<Rect>) {
        if !self.has_footer() {
            return (None, None);
        }
        let c = self.content();
        let y = c.y + c.h - FOOTER + 4.0;
        let size = Size::new(FOOTER_BUTTON, FOOTER - 8.0);
        (
            self.0.today_button.get().then(|| Rect::new(Point::new(c.x + 2.0, y), size)),
            self.0.clear_button.get().then(|| Rect::new(Point::new(c.x + c.w - FOOTER_BUTTON - 2.0, y), size)),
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

    /// Whether `p` is on the Today button (which picks a day).
    pub(super) fn today_at(&self, p: Point) -> bool {
        self.part_at(p) == Some(Part::Today)
    }

    /// The days the `m`th month's grid shows: each with its row and column,
    /// leaving out the neighboring months' days if those are hidden.
    fn grid_days(&self, m: usize) -> impl Iterator<Item = (usize, usize, Date)> + '_ {
        let start = self.grid_start(m);
        let month = self.0.month.get().add_months(m as i32).month;
        let outside = self.shows_outside_days();
        (0..42).filter_map(move |i| {
            let date = start.add_days(i as i64);
            (outside || date.month == month).then_some((i / 7, i % 7, date))
        })
    }

    fn part_at(&self, p: Point) -> Option<Part> {
        if !self.rect().contains(p) {
            return None;
        }
        let (prev, next) = self.arrows();
        if prev.contains(p) {
            return self.can_go(-1).then_some(Part::Previous);
        }
        if next.contains(p) {
            return self.can_go(1).then_some(Part::Next);
        }
        let (today, clear) = self.footer_buttons();
        if today.is_some_and(|r| r.contains(p)) {
            return Some(Part::Today);
        }
        if clear.is_some_and(|r| r.contains(p)) {
            return Some(Part::Clear);
        }
        match self.view() {
            CalendarView::Days => {
                for m in 0..self.month_count() {
                    if self.title_area(m).contains(p) {
                        return Some(Part::Title);
                    }
                    for (row, column, date) in self.grid_days(m) {
                        if self.cell(m, row, column).contains(p) {
                            return self.allowed(date).then_some(Part::Day(date));
                        }
                    }
                    if self.0.week_numbers.get() && self.mode() != Mode::Single {
                        for row in 0..6 {
                            if self.week_cell(m, row).contains(p) {
                                let start = self.grid_start(m).add_days(row as i64 * 7);
                                let month = self.0.month.get().add_months(m as i32).month;
                                let shown = (0..7).any(|i| start.add_days(i).month == month);
                                let any = (0..7).any(|i| self.allowed(start.add_days(i)));
                                if !shown && !self.shows_outside_days() {
                                    return None;
                                }
                                return any.then_some(Part::Week(start));
                            }
                        }
                    }
                }
                None
            }
            CalendarView::Months => {
                if self.title_area(0).contains(p) {
                    return Some(Part::Title);
                }
                let year = self.0.month.get().year;
                (0..12).find(|&i| self.zoom_cell(i).contains(p)).and_then(|i| {
                    let first = Date { year, month: i as u32 + 1, day: 1 };
                    self.month_in_bounds(first).then_some(Part::Month(first))
                })
            }
            CalendarView::Years => {
                let start = self.decade_start();
                (0..12).find(|&i| self.zoom_cell(i).contains(p)).and_then(|i| {
                    let year = start + i as i32;
                    self.year_in_bounds(year).then_some(Part::Year(year))
                })
            }
        }
    }

    /// The nearest day toward `target` (from `from`) that can be picked:
    /// `target` held within the bounds, then the days past it, then back
    /// toward `from`. `None` if none.
    fn nearest_allowed(&self, target: Date, from: Date) -> Option<Date> {
        let target = self.clamp(target);
        let dir = if target < from { -1 } else { 1 };
        let ahead = (0..=366).map(|i| target.add_days(i * dir)).take_while(|&d| self.in_bounds(d));
        let back = (1..=366).map(|i| target.add_days(-i * dir)).take_while(|&d| d != from && self.in_bounds(d));
        ahead.chain(back).find(|&d| self.allowed(d))
    }

    /// Keys in the months and years views.
    fn zoom_key(&self, key: &Key) -> bool {
        let months = self.view() == CalendarView::Months;
        // One step: a month, or a year.
        let unit = if months { 1 } else { 12 };
        let n = match key {
            Key::Left => -unit,
            Key::Right => unit,
            Key::Up => -4 * unit,
            Key::Down => 4 * unit,
            Key::PageUp => -12 * unit,
            Key::PageDown => 12 * unit,
            Key::Enter => {
                self.0.view.set(if months { CalendarView::Days } else { CalendarView::Months });
                return true;
            }
            Key::Text(s) if s == " " => return self.zoom_key(&Key::Enter),
            Key::Escape => {
                self.0.view.set(if months { CalendarView::Days } else { CalendarView::Months });
                return true;
            }
            _ => return false,
        };
        let next = self.0.month.get().add_months(n);
        let ok = if months { self.month_in_bounds(next) } else { self.year_in_bounds(next.year) };
        if ok {
            self.set_month(next);
        }
        true
    }

    fn paint_header(&self, canvas: &mut Canvas, t: &Theme, hovered: Option<Part>) {
        let (prev, next) = self.arrows();
        for (area, icon, dir, part) in
            [(prev, Icon::ChevronLeft, -1, Part::Previous), (next, Icon::ChevronRight, 1, Part::Next)]
        {
            if hovered == Some(part) {
                canvas.fill_rounded_rect(area.inset(2.0), t.radius, t.button_hover);
            }
            let icon_area = Rect::new(
                Point::new(area.x + (area.w - ARROW_ICON) / 2.0, area.y + (area.h - ARROW_ICON) / 2.0),
                Size::new(ARROW_ICON, ARROW_ICON),
            );
            let color = if self.can_go(dir) { t.text } else { faded(t.text_dim, 0.5) };
            icons::draw(canvas, icon, icon_area, color);
        }
        let locale = self.0.locale.borrow();
        let titles: Vec<String> = match self.view() {
            CalendarView::Days => (0..self.month_count())
                .map(|m| {
                    let month = self.0.month.get().add_months(m as i32);
                    format!("{} {}", capitalized(locale.month_name(month.month)), month.year)
                })
                .collect(),
            CalendarView::Months => vec![self.0.month.get().year.to_string()],
            CalendarView::Years => {
                let start = self.decade_start() + 1;
                vec![format!("{start} – {}", start + 9)]
            }
        };
        let text = canvas.text();
        for (m, title) in titles.iter().enumerate() {
            let area = self.title_area(m);
            let size = text.measure(title, t.font_size);
            let at = Point::new(area.x + (area.w - size.w) / 2.0, area.y + (area.h - size.h) / 2.0);
            // The title zooms out: show it can be clicked.
            if hovered == Some(Part::Title) && self.view() != CalendarView::Years {
                let pill = Rect::new(Point::new(at.x - 8.0, area.y + 4.0), Size::new(size.w + 16.0, HEADER - 8.0));
                canvas.fill_rounded_rect(pill, t.radius, t.button_hover);
            }
            canvas.draw_text(title, at, t.font_size, t.text);
        }
    }

    fn paint_days(&self, canvas: &mut Canvas, t: &Theme, hovered: Option<Part>, focused: bool) {
        let text = canvas.text();
        let small = t.font_size * 0.85;
        let centered = |s: &str, area: Rect, size: f32| {
            let m = text.measure(s, size);
            Point::new(area.x + (area.w - m.w) / 2.0, area.y + (area.h - m.h) / 2.0)
        };
        let locale = self.0.locale.borrow();
        let first = self.0.first_weekday.get().index();
        let today = Date::today();
        let selected = self.selected_date();
        let shaded = self.shown_range(hovered);
        let dates = self.0.dates.borrow();
        let marks = self.0.marks.borrow();
        // The day the keys move.
        let cursor = match self.mode() {
            Mode::Range => self.0.range_end.get().or(selected),
            Mode::Multiple => self.0.cursor.get().or(dates.last().copied()),
            Mode::Single => selected,
        };
        let focused = focused.then(|| cursor.unwrap_or(today));
        let hovered_week = match hovered {
            Some(Part::Week(start)) => Some(start),
            _ => None,
        };
        let band = faded(t.accent, 0.25);

        for m in 0..self.month_count() {
            let month = self.0.month.get().add_months(m as i32);
            // Weekday names.
            for column in 0..7 {
                let name = locale.heading(Weekday::ALL[(first + column) % 7]);
                let cell = self.cell(m, 0, column);
                let area = Rect::new(Point::new(cell.x, cell.y - WEEKDAYS), Size::new(CELL, WEEKDAYS));
                canvas.draw_text(&name, centered(&name, area, small), small, t.text_dim);
            }
            // Week numbers.
            if self.0.week_numbers.get() {
                let cell = self.week_cell(m, 0);
                let area = Rect::new(Point::new(cell.x, cell.y - WEEKDAYS), Size::new(WEEK_COL, WEEKDAYS));
                canvas.draw_text("#", centered("#", area, small), small, faded(t.text_dim, 0.6));
                for row in 0..6 {
                    let start = self.grid_start(m).add_days(row as i64 * 7);
                    // The row's Thursday decides its ISO week.
                    let thursday = start.add_days((10 - start.weekday().index() as i64) % 7);
                    let in_month = (0..7).any(|i| start.add_days(i).month == month.month);
                    if !in_month && !self.shows_outside_days() {
                        continue;
                    }
                    let cell = self.week_cell(m, row);
                    if hovered_week == Some(start) {
                        canvas.fill_rounded_rect(cell.inset(2.0), t.radius, t.button_hover);
                    }
                    let label = thursday.iso_week().1.to_string();
                    canvas.draw_text(&label, centered(&label, cell, small * 0.9), small * 0.9, faded(t.text_dim, 0.8));
                }
            }

            for (row, column, date) in self.grid_days(m) {
                let cell = self.cell(m, row, column);
                let spot = cell.inset(2.0);
                let radius = t.radius.min(spot.w / 2.0);
                let allowed = self.allowed(date);
                let in_range = shaded.is_some_and(|(a, b)| (a..=b).contains(&date));
                let is_end = shaded.is_some_and(|(a, b)| date == a || date == b);
                let is_selected = match self.mode() {
                    Mode::Range => is_end,
                    Mode::Multiple => dates.binary_search(&date).is_ok(),
                    Mode::Single => selected == Some(date),
                };
                let is_hovered = hovered == Some(Part::Day(date))
                    || hovered_week.is_some_and(|s| (s..=s.add_days(6)).contains(&date) && allowed);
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
                    let fill = if is_hovered { t.accent_hover } else { t.accent };
                    canvas.fill_rounded_rect(spot, radius, fill);
                } else if is_hovered {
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
                let dots = marks.get(&date).filter(|d| !d.is_empty());
                let mut at = centered(&label, cell, small);
                if dots.is_some() {
                    at.y -= 3.0;
                }
                canvas.draw_text(&label, at, small, color);
                // A disabled day (not just out of bounds) is struck through.
                if !allowed && self.in_bounds(date) {
                    let w = text.measure(&label, small).w;
                    let y = cell.y + cell.h / 2.0;
                    canvas.stroke_line(Point::new(at.x - 1.0, y), Point::new(at.x + w + 1.0, y), 1.0, color);
                }
                if let Some(dots) = dots {
                    let n = dots.len().min(MAX_DOTS);
                    let gap = 2.0;
                    let total = n as f32 * DOT + (n - 1) as f32 * gap;
                    let mut x = cell.x + (cell.w - total) / 2.0;
                    let y = cell.y + cell.h - DOT - 5.0;
                    for &dot in dots.iter().take(MAX_DOTS) {
                        let dot = if is_selected { t.on_accent } else { dot };
                        canvas.fill_rounded_rect(Rect::new(Point::new(x, y), Size::new(DOT, DOT)), DOT / 2.0, dot);
                        x += DOT + gap;
                    }
                }
            }
        }
    }

    /// The months or years view.
    fn paint_zoom(&self, canvas: &mut Canvas, t: &Theme, hovered: Option<Part>, focused: bool) {
        let text = canvas.text();
        let locale = self.0.locale.borrow();
        let today = Date::today();
        let shown = self.0.month.get();
        let selected = self.selected_date();
        let months = self.view() == CalendarView::Months;
        let start = self.decade_start();
        for i in 0..12 {
            let area = self.zoom_cell(i);
            let spot = area.inset(6.0);
            let (label, part, allowed, is_selected, is_today, is_cursor, dim) = if months {
                let first = Date { year: shown.year, month: i as u32 + 1, day: 1 };
                (
                    capitalized(&locale.short_month_name(first.month)),
                    Part::Month(first),
                    self.month_in_bounds(first),
                    selected.is_some_and(|d| d.first_of_month() == first),
                    today.first_of_month() == first,
                    shown == first,
                    false,
                )
            } else {
                let year = start + i as i32;
                (
                    year.to_string(),
                    Part::Year(year),
                    self.year_in_bounds(year),
                    selected.is_some_and(|d| d.year == year),
                    today.year == year,
                    shown.year == year,
                    i == 0 || i == 11,
                )
            };
            if focused && is_cursor {
                canvas.fill_rounded_rect(spot.inset(-2.0), t.radius + 2.0, t.accent);
                canvas.fill_rounded_rect(spot.inset(-2.0 + RING), t.radius, t.background);
            }
            let hover = hovered == Some(part);
            if is_selected {
                canvas.fill_rounded_rect(spot, t.radius, if hover { t.accent_hover } else { t.accent });
            } else if hover {
                canvas.fill_rounded_rect(spot, t.radius, t.button_hover);
            } else if is_today {
                canvas.fill_rounded_rect(spot, t.radius, t.border);
                canvas.fill_rounded_rect(spot.inset(1.0), (t.radius - 1.0).max(0.0), t.background);
            }
            let color = if is_selected {
                t.on_accent
            } else if !allowed {
                faded(t.text_dim, 0.45)
            } else if dim {
                t.text_dim
            } else {
                t.text
            };
            let size = text.measure(&label, t.font_size);
            let at = Point::new(spot.x + (spot.w - size.w) / 2.0, spot.y + (spot.h - size.h) / 2.0);
            canvas.draw_text(&label, at, t.font_size, color);
        }
    }

    fn paint_footer(&self, canvas: &mut Canvas, t: &Theme, hovered: Option<Part>) {
        let c = self.content();
        let line = Rect::new(Point::new(c.x, c.y + c.h - FOOTER), Size::new(c.w, 1.0));
        canvas.fill_rect(line, t.border);
        let text = canvas.text();
        let small = t.font_size * 0.9;
        let locale = self.0.locale.borrow();
        let (today, clear) = self.footer_buttons();
        let has_selection = self.selected_date().is_some();
        for (area, label, part, enabled) in [
            (today, locale.today_label(), Part::Today, true),
            (clear, locale.clear_label(), Part::Clear, has_selection),
        ] {
            let Some(area) = area else { continue };
            if hovered == Some(part) {
                canvas.fill_rounded_rect(area, t.radius, t.button_hover);
            }
            let size = text.measure(label, small);
            let at = Point::new(area.x + (area.w - size.w) / 2.0, area.y + (area.h - size.h) / 2.0);
            let color = if enabled { t.accent } else { faded(t.text_dim, 0.6) };
            canvas.with_clip(area, |canvas| canvas.draw_text(label, at, small, color));
        }
    }
}

/// For screen readers.
impl Calendar {
    /// Everything in the calendar; `focused`: it gets the keys.
    pub(super) fn access_parts(&self, focused: bool) -> Vec<AccessChild> {
        const DAY: u64 = 1 << 40;
        const MONTH: u64 = 2 << 40;
        const YEAR: u64 = 3 << 40;
        const GRID: u64 = 4 << 40;
        const ROW: u64 = 5 << 40;
        let locale = self.0.locale.borrow();
        let button = |name: &str, rect: Rect| AccessNode::new(AccessRole::Button).name(name).rect(rect).clickable();
        let mut all = AccessNode::default();
        let (prev, next) = self.arrows();
        let titles: Vec<String> = match self.view() {
            CalendarView::Days => (0..self.month_count())
                .map(|m| {
                    let month = self.0.month.get().add_months(m as i32);
                    format!("{} {}", capitalized(locale.month_name(month.month)), month.year)
                })
                .collect(),
            CalendarView::Months => vec![self.0.month.get().year.to_string()],
            CalendarView::Years => vec![format!("{} – {}", self.decade_start() + 1, self.decade_start() + 10)],
        };
        all.push_part(0, button("Previous", prev).disabled(!self.can_go(-1)));
        for (m, title) in titles.iter().enumerate() {
            all.push_part(4 + m as u64, button(title, self.title_area(m)));
        }
        all.push_part(1, button("Next", next).disabled(!self.can_go(1)));

        let now = self.0.month.get();
        match self.view() {
            CalendarView::Days => {
                let dates = self.0.dates.borrow();
                let range = self.shown_range(None);
                let on = match self.mode() {
                    Mode::Range => self.0.range_end.get().or(self.0.selected.get()),
                    Mode::Multiple => self.0.cursor.get(),
                    Mode::Single => self.0.selected.get(),
                };
                let today = Date::today();
                for (m, title) in titles.iter().enumerate() {
                    let mut rows: Vec<AccessNode> = Vec::new();
                    let first = self.cell(m, 0, 0);
                    let area = Rect::new(first.origin(), Size::new(7.0 * CELL, 6.0 * CELL));
                    for (row, column, date) in self.grid_days(m) {
                        if rows.len() <= row {
                            rows.resize_with(row + 1, || AccessNode::new(AccessRole::Row));
                            let at = Point::new(area.x, area.y + row as f32 * CELL);
                            rows[row].rect = Some(Rect::new(at, Size::new(area.w, CELL)));
                            rows[row].cell = Some((row, 0));
                        }
                        let picked = match self.mode() {
                            Mode::Single => self.0.selected.get() == Some(date),
                            Mode::Range => range.is_some_and(|(from, to)| from <= date && date <= to),
                            Mode::Multiple => dates.contains(&date),
                        };
                        let shown = date.month == now.add_months(m as i32).month;
                        let day = AccessNode::new(AccessRole::Cell)
                            .name(date.format_in("%A, %-d %B %Y", &locale))
                            .description(if date == today { &*locale.today } else { "" })
                            .rect(self.cell(m, row, column))
                            .cell(row, column)
                            .disabled(!self.allowed(date))
                            .selected(picked)
                            .active(focused && shown && on == Some(date))
                            .clickable();
                        // With several months, a day may show in two.
                        let key = (date.days() + (1 << 32)) as u64 | (m as u64) << 48;
                        rows[row].push_part(DAY + key, day);
                    }
                    let mut grid = AccessNode::new(AccessRole::Table)
                        .name(title)
                        .rect(area)
                        .table_size(rows.len(), 7)
                        .multiselect(self.mode() != Mode::Single);
                    for (r, row) in rows.into_iter().enumerate() {
                        grid.push_part(ROW + (m * 8 + r) as u64, row);
                    }
                    all.push_part(GRID + m as u64, grid);
                }
            }
            CalendarView::Months => {
                for i in 0..12 {
                    let first = Date { year: now.year, month: i as u32 + 1, day: 1 };
                    let part = button(&capitalized(locale.month_name(first.month)), self.zoom_cell(i))
                        .disabled(!self.month_in_bounds(first))
                        .active(focused && first.month == now.month);
                    all.push_part(MONTH + i as u64, part);
                }
            }
            CalendarView::Years => {
                for i in 0..12 {
                    let year = self.decade_start() + i as i32;
                    let part = button(&year.to_string(), self.zoom_cell(i))
                        .disabled(!self.year_in_bounds(year))
                        .active(focused && year == now.year);
                    all.push_part(YEAR + i as u64, part);
                }
            }
        }
        let (today, clear) = self.footer_buttons();
        if let Some(rect) = today {
            all.push_part(2, button(&locale.today, rect));
        }
        if let Some(rect) = clear {
            all.push_part(3, button(&locale.clear, rect));
        }
        all.children
    }
}

impl Widget for Calendar {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let mut node = AccessNode::new(AccessRole::Group).name("Calendar");
        node.children = self.access_parts(self.has_focus());
        Some(node)
    }

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let size = constraints.constrain(self.natural_size());
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let hovered = input.mouse.and_then(|p| self.part_at(p));
        let focused = self.has_focus() || self.0.show_focus.get();
        self.paint_header(canvas, &t, hovered);
        match self.view() {
            CalendarView::Days => self.paint_days(canvas, &t, hovered, focused),
            _ => self.paint_zoom(canvas, &t, hovered, focused),
        }
        if self.has_footer() {
            self.paint_footer(canvas, &t, hovered);
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let Some(part) = self.part_at(press) else { return };
        if self.part_at(release) != Some(part) {
            return;
        }
        let this = self.clone();
        out.push(Box::new(move || match part {
            Part::Previous => this.go(-1),
            Part::Next => this.go(1),
            Part::Title => this.set_view(match this.view() {
                CalendarView::Days => CalendarView::Months,
                _ => CalendarView::Years,
            }),
            Part::Month(first) => {
                this.set_month(first);
                this.set_view(CalendarView::Days);
            }
            Part::Year(year) => {
                let month = this.0.month.get().month;
                this.set_month(Date { year, month, day: 1 });
                this.set_view(CalendarView::Months);
            }
            Part::Day(date) => {
                this.focus();
                this.pick(date);
            }
            Part::Week(start) => {
                this.focus();
                this.pick_week(start);
            }
            Part::Today => this.go_to_today(),
            Part::Clear => this.clear_clicked(),
        }));
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        // Months are for the wheel; a finger is scrolling the page.
        if finger::swiping() || !self.rect().contains(at) || delta == 0.0 {
            return false;
        }
        // Wheel up: the month before, like scrolling back in time.
        let dir = if delta > 0.0 { -1 } else { 1 };
        if self.can_go(dir) {
            self.go(dir);
        }
        true
    }

    fn focusable(&self) -> bool {
        true
    }

    fn key(&self, key: &Key) -> bool {
        if self.view() != CalendarView::Days {
            return self.zoom_key(key);
        }
        let space = matches!(key, Key::Text(s) if s == " ");
        let mode = self.mode();
        // When picking a range, the keys move its end; the start stays.
        let anchor = if mode == Mode::Range { self.selected_date() } else { None };
        let current = match mode {
            Mode::Range => self.0.range_end.get().or(anchor),
            Mode::Multiple => self.0.cursor.get().or(self.0.dates.borrow().last().copied()),
            Mode::Single => self.selected_date(),
        };
        let moves = matches!(
            key,
            Key::Left | Key::Right | Key::Up | Key::Down | Key::Home | Key::End | Key::PageUp | Key::PageDown
        );
        let Some(current) = current else {
            // Nothing selected yet: start from today, or the nearest day
            // that can be picked.
            if moves || space || *key == Key::Enter {
                let today = Date::today();
                let Some(start) = self.nearest_allowed(today, today) else { return true };
                if mode == Mode::Multiple {
                    self.0.cursor.set(Some(start));
                    self.reveal(start);
                } else {
                    self.set_selected(start);
                }
                return true;
            }
            return false;
        };
        if mode == Mode::Multiple && (space || *key == Key::Enter) {
            self.toggle(current);
            return true;
        }
        let year = modifiers::current().shift;
        let target = match key {
            Key::Left => current.add_days(-1),
            Key::Right => current.add_days(1),
            Key::Up => current.add_days(-7),
            Key::Down => current.add_days(7),
            Key::Home => current.first_of_month(),
            Key::End => current.last_of_month(),
            Key::PageUp if year => current.add_years(-1),
            Key::PageDown if year => current.add_years(1),
            Key::PageUp => current.add_months(-1),
            Key::PageDown => current.add_months(1),
            _ => return false,
        };
        // Stop at the range's edge rather than skipping the move, and step
        // over days that can't be picked.
        let Some(next) = self.nearest_allowed(target, current) else { return true };
        match (mode, anchor) {
            (Mode::Range, Some(start)) => self.set_range(start, next),
            (Mode::Multiple, _) => {
                self.0.cursor.set(Some(next));
                self.reveal(next);
            }
            _ => self.set_selected(next),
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
        assert_eq!(d(2024, 2, 29).add_years(1), d(2025, 2, 28));
        assert_eq!(d(2026, 12, 31).add_days(1), d(2027, 1, 1));
        assert_eq!(d(2026, 2, 10).last_of_month(), d(2026, 2, 28));
        assert_eq!(d(2026, 12, 1).days_until(d(2026, 12, 25)), 24);
        assert_eq!(d(2026, 12, 8).start_of_week(Weekday::Sunday), d(2026, 12, 6));
        assert_eq!(Date::new(2023, 2, 29), None);
        assert_eq!(Date::new(2023, 13, 1), None);
        assert_eq!(d(2026, 1, 5).to_string(), "2026-01-05");
        assert!(d(2026, 1, 5) < d(2026, 2, 1));
        let d = d(2026, 3, 8);
        assert_eq!(d.format("%d.%m.%Y"), "08.03.2026");
        assert_eq!(d.format("%a, %b %-d %y"), "Sun, Mar 8 26");
        assert_eq!(d.format("%A %-m/%-d 100%% %q %"), "Sunday 3/8 100% %q %");
        assert_eq!(d.format_in("%A, %-d. %B", &Locale::german()), "Sonntag, 8. März");
    }

    #[test]
    fn iso_weeks() {
        assert_eq!(d(2026, 1, 1).iso_week(), (2026, 1)); // a Thursday
        assert_eq!(d(2027, 1, 1).iso_week(), (2026, 53)); // a Friday
        assert_eq!(d(2024, 12, 30).iso_week(), (2025, 1));
        assert_eq!(d(2026, 12, 8).iso_week(), (2026, 50));
        assert_eq!(d(2026, 12, 8).format("W%V"), "W50");
    }

    #[test]
    fn parses_dates() {
        let want = Date::new(2026, 3, 8);
        assert_eq!(Date::parse("08.03.2026", "%d.%m.%Y"), want);
        assert_eq!(Date::parse(" 8/3/2026 ", "%d.%m.%Y"), want);
        assert_eq!(Date::parse("8 3 2026", "%d.%m.%Y"), want);
        assert_eq!(Date::parse("03/08/26", "%m/%d/%y"), want);
        assert_eq!(Date::parse("March 8, 2026", "%B %-d, %Y"), want);
        assert_eq!(Date::parse("mar 8 2026", "%B %-d, %Y"), want);
        assert_eq!(Date::parse("Sun, Mar 8 2026", "%a, %b %-d %Y"), want);
        assert_eq!(Date::parse("8. März 2026", "%-d. %B %Y"), None);
        assert_eq!(Date::parse_in("8. März 2026", "%-d. %B %Y", &Locale::german()), want);
        assert_eq!("2026-03-08".parse::<Date>().ok(), want);
        assert_eq!("2026-02-30".parse::<Date>(), Err(ParseDateError));
        assert_eq!(Date::parse("08.03.2026x", "%d.%m.%Y"), None);
        assert_eq!(Date::parse("ma 8 2026", "%b %-d %Y"), None); // too short
        assert_eq!(Date::parse("31.4.2026", "%d.%m.%Y"), None);
    }

    #[test]
    fn grid_starts_on_the_first_weekday() {
        // December 2026 starts on a Tuesday.
        let cal = Calendar::new().selected(d(2026, 12, 8));
        assert_eq!(cal.grid_start(0), d(2026, 11, 30));
        let cal = cal.first_weekday(Weekday::Sunday);
        assert_eq!(cal.grid_start(0), d(2026, 11, 29));
        // A month starting on the first weekday starts the grid itself.
        cal.show_month(2026, 11);
        assert_eq!(cal.grid_start(0), d(2026, 11, 1));
        assert_eq!(cal.grid_start(1), d(2026, 11, 29));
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
        cal.key(&Key::PageDown);
        assert_eq!(cal.selected_date(), Some(d(2026, 2, 10))); // held at the end

        cal.set_selected(d(2025, 6, 1)); // outside the range
        assert_eq!(cal.selected_date(), Some(d(2026, 2, 10)));
        cal.set_bounds(Some(d(2026, 2, 11)), None); // drops the selection
        assert_eq!(cal.selected_date(), None);
    }

    #[test]
    fn keys_step_over_disabled_days() {
        let cal = Calendar::new().disabled(|d| d.weekday().is_weekend()).selected(d(2026, 12, 4));
        assert!(!cal.is_allowed(d(2026, 12, 5)));
        cal.key(&Key::Right); // Friday → Monday
        assert_eq!(cal.selected_date(), Some(d(2026, 12, 7)));
        cal.key(&Key::Left);
        assert_eq!(cal.selected_date(), Some(d(2026, 12, 4)));
        let cal = cal.selected(d(2026, 12, 6)); // a Sunday: ignored
        assert_eq!(cal.selected_date(), Some(d(2026, 12, 4)));
        cal.set_disabled(Some(Box::new(|d: Date| d.day() == 4))); // drops it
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
        let c = cal.cell(0, 0, 3);
        run(Point::new(c.x + 5.0, c.y + 5.0));
        assert_eq!(cal.selected_date(), Some(d(2026, 12, 3)));
        // Row 0, column 0 is November 30: selecting it turns the month.
        let c = cal.cell(0, 0, 0);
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
    fn zooms_out_to_months_and_years() {
        let months = Rc::new(RefCell::new(Vec::new()));
        let cal = Calendar::new().selected(d(2026, 12, 8));
        let m = months.clone();
        cal.on_month_change(move |_, y, mo| m.borrow_mut().push((y, mo)));
        cal.layout_for_test();
        let run = |p: Point| {
            let mut out = Vec::new();
            cal.click(p, p, &mut out);
            out.into_iter().for_each(|a| a());
        };
        let title = cal.title_area(0);
        let title = Point::new(title.x + title.w / 2.0, title.y + 10.0);
        run(title);
        assert_eq!(cal.view(), CalendarView::Months);
        run(title);
        assert_eq!(cal.view(), CalendarView::Years);
        // 2019 to 2030: 2022 is the fourth.
        let c = cal.zoom_cell(3);
        run(Point::new(c.x + 5.0, c.y + 5.0));
        assert_eq!(cal.view(), CalendarView::Months);
        assert_eq!(cal.shown_month(), (2022, 12));
        let c = cal.zoom_cell(2); // March
        run(Point::new(c.x + 5.0, c.y + 5.0));
        assert_eq!(cal.view(), CalendarView::Days);
        assert_eq!(cal.shown_month(), (2022, 3));
        assert_eq!(*months.borrow(), vec![(2022, 12), (2022, 3)]);

        // Keys in the months view: Right is a month on, Enter zooms in.
        cal.set_view(CalendarView::Months);
        cal.key(&Key::Right);
        cal.key(&Key::Down);
        cal.key(&Key::Enter);
        assert_eq!(cal.view(), CalendarView::Days);
        assert_eq!(cal.shown_month(), (2022, 8));
    }

    #[test]
    fn several_months_side_by_side() {
        let cal = Calendar::new().months(2).week_numbers(true).pick_range().selected(d(2026, 12, 8));
        cal.layout_for_test();
        assert_eq!(cal.natural_size().w, 2.0 * (7.0 * CELL + WEEK_COL) + MONTH_GAP);
        assert!(!cal.shows_outside_days());
        // Picking a day in the second month doesn't turn the months.
        let c = cal.cell(1, 2, 2); // January 2027, row 2, Wednesday: the 13th
        let p = Point::new(c.x + 5.0, c.y + 5.0);
        assert_eq!(cal.day_at(p), Some(d(2027, 1, 13)));
        let mut out = Vec::new();
        cal.click(p, p, &mut out);
        out.into_iter().for_each(|a| a());
        assert_eq!(cal.shown_month(), (2026, 12));
        // November 30 is not on show in December's grid.
        let c = cal.cell(0, 0, 0);
        assert_eq!(cal.day_at(Point::new(c.x + 5.0, c.y + 5.0)), None);
        // A week number picks its week.
        let w = cal.week_cell(0, 2);
        let p = Point::new(w.x + 5.0, w.y + 5.0);
        let mut out = Vec::new();
        cal.click(p, p, &mut out);
        out.into_iter().for_each(|a| a());
        assert_eq!(cal.range(), Some((d(2026, 12, 14), d(2026, 12, 20))));
        // Going past the second month turns by one.
        cal.set_range(d(2027, 2, 1), d(2027, 2, 2));
        assert_eq!(cal.shown_month(), (2027, 1));
    }

    #[test]
    fn picks_several_days() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let cal = Calendar::new().selected_dates([d(2026, 12, 8), d(2026, 12, 1)]);
        assert!(cal.picks_multiple());
        let s = seen.clone();
        cal.on_dates_change(move |_, dates| s.borrow_mut().push(dates.len()));
        assert_eq!(cal.dates(), vec![d(2026, 12, 1), d(2026, 12, 8)]);
        cal.toggle(d(2026, 12, 3));
        cal.toggle(d(2026, 12, 1));
        assert_eq!(cal.dates(), vec![d(2026, 12, 3), d(2026, 12, 8)]);
        // Keys move a cursor; Space toggles the day under it.
        cal.key(&Key::Right);
        cal.key(&Key::Text(" ".into()));
        assert_eq!(cal.dates(), vec![d(2026, 12, 2), d(2026, 12, 3), d(2026, 12, 8)]);
        assert_eq!(*seen.borrow(), vec![3, 2, 3]);
        cal.clear_selection();
        assert!(cal.dates().is_empty());
    }

    #[test]
    fn today_and_clear_buttons() {
        let cleared = Rc::new(Cell::new(false));
        let cal = Calendar::new().today_button(true).clear_button(true).selected(d(2020, 5, 5));
        let c = cleared.clone();
        cal.on_clear(move |_| c.set(true));
        cal.layout_for_test();
        let (today, clear) = cal.footer_buttons();
        let (today, clear) = (today.unwrap(), clear.unwrap());
        let run = |r: Rect| {
            let p = Point::new(r.x + 5.0, r.y + 5.0);
            let mut out = Vec::new();
            cal.click(p, p, &mut out);
            out.into_iter().for_each(|a| a());
        };
        run(today);
        assert_eq!(cal.selected_date(), Some(Date::today()));
        assert_eq!(cal.shown_month(), (Date::today().year(), Date::today().month()));
        run(clear);
        assert_eq!(cal.selected_date(), None);
        assert!(cleared.get());
    }

    #[test]
    fn marks_and_locales() {
        let cal = Calendar::new().locale(Locale::french());
        cal.mark(d(2026, 12, 8), Color::rgb(0xFF0000));
        cal.mark(d(2026, 12, 8), Color::rgb(0x00FF00));
        assert_eq!(cal.marks(d(2026, 12, 8)).len(), 2);
        cal.unmark(d(2026, 12, 8));
        assert!(cal.marks(d(2026, 12, 8)).is_empty());
        let fr = cal.get_locale();
        assert_eq!(fr.heading(Weekday::Monday), "Lu");
        assert_eq!(fr.short_month_name(2), "fév");
        assert_eq!(fr.today_label(), "Aujourd'hui");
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
            let c = cal.cell(0, row, column);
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
        assert_eq!(*seen.borrow(), vec![(d(2026, 12, 8), d(2026, 12, 17)), (d(2026, 12, 8), d(2026, 12, 18))]);
    }

    impl Calendar {
        /// Lay out at the origin without needing a font.
        fn layout_for_test(&self) {
            self.0.base.set_rect(Rect::new(Point::ZERO, self.natural_size()));
        }
    }
}
