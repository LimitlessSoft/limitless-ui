use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use super::calendar::{run_callback, Calendar, CalendarView, Date, Locale, Weekday};
use super::checkbox::faded;
use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessAction, AccessNode, AccessRole};
use crate::ui::caret::Blink;
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Key, Widget, WidgetBase};

const PAD_X: f32 = 12.0;
const PAD_Y: f32 = 8.0;
/// Size of the calendar icon at the right edge.
const ICON: f32 = 14.0;
/// Size of the clear (×) icon, and the space between it and the calendar icon.
const CLEAR_ICON: f32 = 10.0;
const CLEAR_GAP: f32 = 8.0;
/// Space around the calendar inside the popup, and between it and the field.
const POPUP_PAD: f32 = 6.0;
/// Height of a preset's row in the popup, and its narrowest width.
const PRESET_ROW: f32 = 30.0;
const PRESET_MIN_W: f32 = 110.0;
/// The edge of a field whose typed text is not a date.
const INVALID: Color = Color::rgb(0xF85149);

type ChangeFn = Box<dyn FnMut(&DatePicker, Date)>;
type RangeFn = Box<dyn FnMut(&DatePicker, Date, Date)>;
type DatesFn = Box<dyn FnMut(&DatePicker, &[Date])>;
type ClearFn = Box<dyn FnMut(&DatePicker)>;

/// A shortcut listed beside a `DatePicker`'s calendar: "Today", "Last 7
/// days", "This month"... Its days are worked out when it is clicked, so
/// "today" stays right in a long-running app.
///
/// A picker of one day takes the first day; one picking several, all of
/// them.
#[derive(Clone)]
pub struct DatePreset {
    label: String,
    range: Rc<dyn Fn() -> (Date, Date)>,
}

impl DatePreset {
    /// `range` gives the first and last day when the preset is clicked.
    pub fn new(label: impl Into<String>, range: impl Fn() -> (Date, Date) + 'static) -> Self {
        DatePreset { label: label.into(), range: Rc::new(range) }
    }

    /// One day, given by `day` when clicked.
    pub fn day(label: impl Into<String>, day: impl Fn() -> Date + 'static) -> Self {
        Self::new(label, move || {
            let d = day();
            (d, d)
        })
    }

    pub fn today() -> Self {
        Self::day("Today", Date::today)
    }

    pub fn yesterday() -> Self {
        Self::day("Yesterday", || Date::today().add_days(-1))
    }

    pub fn tomorrow() -> Self {
        Self::day("Tomorrow", || Date::today().add_days(1))
    }

    /// The `n` days up to and including today.
    pub fn last_days(n: u32) -> Self {
        Self::new(format!("Last {n} days"), move || {
            let today = Date::today();
            (today.add_days(1 - n.max(1) as i64), today)
        })
    }

    /// Today and the `n - 1` days after it.
    pub fn next_days(n: u32) -> Self {
        Self::new(format!("Next {n} days"), move || {
            let today = Date::today();
            (today, today.add_days(n.max(1) as i64 - 1))
        })
    }

    /// The week today is in, starting on `first`.
    pub fn this_week(first: Weekday) -> Self {
        Self::new("This week", move || {
            let start = Date::today().start_of_week(first);
            (start, start.add_days(6))
        })
    }

    pub fn this_month() -> Self {
        Self::new("This month", || {
            let today = Date::today();
            (today.first_of_month(), today.last_of_month())
        })
    }

    pub fn last_month() -> Self {
        Self::new("Last month", || {
            let month = Date::today().first_of_month().add_months(-1);
            (month, month.last_of_month())
        })
    }

    /// January 1 to December 31 of this year.
    pub fn this_year() -> Self {
        Self::new("This year", || {
            let year = Date::today().year();
            (Date::new(year, 1, 1).expect("a real day"), Date::new(year, 12, 31).expect("a real day"))
        })
    }

    /// January 1 up to today.
    pub fn year_to_date() -> Self {
        Self::new("Year to date", || {
            let today = Date::today();
            (Date::new(today.year(), 1, 1).expect("a real day"), today)
        })
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    /// The first and last day, worked out now.
    pub fn range(&self) -> (Date, Date) {
        let (a, b) = (self.range)();
        (a.min(b), a.max(b))
    }
}

/// A field showing a date (or a from–to range, or several dates) that
/// opens a `Calendar` below it to pick one.
///
/// The date is shown in `format` (see `Date::format`; default
/// `%Y-%m-%d`); a range as its two dates joined by `separator`.
///
/// ```ignore
/// let due = DatePicker::new().format("%d.%m.%Y").placeholder("Due date").editable(true).clearable(true);
/// due.on_change(|_, date| println!("due {date}"));
///
/// let stay = DatePicker::new().pick_range().format("%b %-d").separator(" to ").months(2)
///     .presets([DatePreset::last_days(7), DatePreset::this_month()]);
/// stay.on_range_change(|_, from, to| println!("{from} to {to}"));
/// ```
///
/// Click it (or focus it and press Enter or Space) to open the calendar.
/// While open, the arrow keys, Home, End, PageUp and PageDown move the
/// selection, Enter closes it and Escape too. Picking a day (or a range's
/// last day, or a preset) closes it.
///
/// With `editable`, typing replaces the text: Enter reads it (in `format`,
/// ISO, `d.m.y`, `m/d/y`, with month names, or "today", "tomorrow", "+3",
/// "-1"...), Escape gives up. With `clearable`, an × (or Delete) empties it.
///
/// Cloning gives another handle to the same picker, not a copy.
#[derive(Clone)]
pub struct DatePicker(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    format: RefCell<String>,
    separator: RefCell<String>,
    placeholder: RefCell<Option<String>>,
    width: Cell<Option<f32>>,
    clearable: Cell<bool>,
    editable: Cell<bool>,
    /// The text being typed, while editing.
    edit: RefCell<Option<String>>,
    blink: Blink,
    /// The typed text could not be read.
    invalid: Cell<bool>,
    on_change: RefCell<Option<ChangeFn>>,
    on_range_change: RefCell<Option<RangeFn>>,
    on_dates_change: RefCell<Option<DatesFn>>,
    on_clear: RefCell<Option<ClearFn>>,
    /// The open calendar, shown in the window's popup layer.
    popup: Popup,
}

impl Default for DatePicker {
    fn default() -> Self {
        Self::new()
    }
}

impl DatePicker {
    /// Picks one day; nothing picked yet.
    pub fn new() -> Self {
        let calendar = Calendar::new();
        let inner = Rc::new_cyclic(|me: &Weak<Inner>| Inner {
            base: WidgetBase::default(),
            format: RefCell::new("%Y-%m-%d".into()),
            separator: RefCell::new(" - ".into()),
            placeholder: RefCell::new(None),
            width: Cell::new(None),
            clearable: Cell::new(false),
            editable: Cell::new(false),
            edit: RefCell::new(None),
            blink: Blink::default(),
            invalid: Cell::new(false),
            on_change: RefCell::new(None),
            on_range_change: RefCell::new(None),
            on_dates_change: RefCell::new(None),
            on_clear: RefCell::new(None),
            popup: Popup(Rc::new(PopupInner {
                base: WidgetBase::default(),
                picker: me.clone(),
                calendar: calendar.clone(),
                presets: RefCell::new(Vec::new()),
                presets_width: Cell::new(0.0),
            })),
        });
        let me = Rc::downgrade(&inner);
        calendar.on_change(move |_, date| {
            if let Some(inner) = me.upgrade() {
                let this = DatePicker(inner);
                run_callback(&this.0.on_change, |f| f(&this, date));
            }
        });
        let me = Rc::downgrade(&inner);
        calendar.on_range_change(move |_, from, to| {
            if let Some(inner) = me.upgrade() {
                let this = DatePicker(inner);
                run_callback(&this.0.on_range_change, |f| f(&this, from, to));
            }
        });
        let me = Rc::downgrade(&inner);
        calendar.on_dates_change(move |_, dates| {
            if let Some(inner) = me.upgrade() {
                let this = DatePicker(inner);
                run_callback(&this.0.on_dates_change, |f| f(&this, dates));
            }
        });
        // The calendar's Clear button.
        let me = Rc::downgrade(&inner);
        calendar.on_clear(move |_| {
            if let Some(inner) = me.upgrade() {
                let this = DatePicker(inner);
                run_callback(&this.0.on_clear, |f| f(&this));
                this.close();
            }
        });
        DatePicker(inner)
    }

    /// Pick a span of days (from–to) rather than one day.
    pub fn pick_range(self) -> Self {
        let _ = self.calendar().pick_range();
        self
    }

    /// Pick any number of days; the popup stays open while picking. The
    /// field lists up to three, then says how many.
    pub fn pick_multiple(self) -> Self {
        let _ = self.calendar().pick_multiple();
        self
    }

    /// How dates are written in the field; see `Date::format` for the
    /// codes. Default `%Y-%m-%d`.
    pub fn format(self, pattern: impl Into<String>) -> Self {
        self.set_format(pattern);
        self
    }

    pub fn set_format(&self, pattern: impl Into<String>) {
        *self.0.format.borrow_mut() = pattern.into();
    }

    /// What goes between a range's two dates. Default `" - "`.
    pub fn separator(self, text: impl Into<String>) -> Self {
        *self.0.separator.borrow_mut() = text.into();
        self
    }

    /// Shown, dimmed, while nothing is picked. Default "Pick a date" (or
    /// "Pick dates" for a range or several).
    pub fn placeholder(self, text: impl Into<String>) -> Self {
        *self.0.placeholder.borrow_mut() = Some(text.into());
        self
    }

    /// A fixed width, instead of fitting the format.
    pub fn width(self, width: f32) -> Self {
        self.0.width.set(Some(width));
        self
    }

    /// Show an × in the field while something is picked; clicking it (or
    /// pressing Delete) picks nothing and calls `on_clear`.
    pub fn clearable(self, clearable: bool) -> Self {
        self.0.clearable.set(clearable);
        self
    }

    /// Let the date be typed as well as picked (see the type's docs for
    /// what is understood).
    pub fn editable(self, editable: bool) -> Self {
        self.0.editable.set(editable);
        self
    }

    /// Shortcuts listed beside the calendar, e.g.
    /// `[DatePreset::last_days(7), DatePreset::this_month()]`.
    pub fn presets(self, presets: impl IntoIterator<Item = DatePreset>) -> Self {
        self.set_presets(presets);
        self
    }

    pub fn set_presets(&self, presets: impl IntoIterator<Item = DatePreset>) {
        *self.0.popup.0.presets.borrow_mut() = presets.into_iter().collect();
    }

    /// Start with `date` picked, without calling `on_change`.
    pub fn selected(self, date: Date) -> Self {
        let _ = self.calendar().selected(date);
        self
    }

    /// Start with the days from `from` to `to` picked, without calling
    /// `on_range_change`. Turns on `pick_range`.
    pub fn selected_range(self, from: Date, to: Date) -> Self {
        let _ = self.calendar().selected_range(from, to);
        self
    }

    /// Only days from `min` to `max` (both included) can be picked.
    pub fn bounds(self, min: Date, max: Date) -> Self {
        self.calendar().set_bounds(Some(min), Some(max));
        self
    }

    /// Days for which `f` returns true can't be picked (or typed).
    pub fn disabled(self, f: impl Fn(Date) -> bool + 'static) -> Self {
        self.calendar().set_disabled(Some(Box::new(f)));
        self
    }

    /// The day the calendar's weeks start on (default Monday).
    pub fn first_weekday(self, day: Weekday) -> Self {
        self.calendar().set_first_weekday(day);
        self
    }

    /// Show `n` months side by side in the popup.
    pub fn months(self, n: usize) -> Self {
        self.calendar().set_months(n);
        self
    }

    /// Show ISO week numbers in the calendar.
    pub fn week_numbers(self, show: bool) -> Self {
        self.calendar().set_week_numbers(show);
        self
    }

    /// A Today button under the calendar.
    pub fn today_button(self, show: bool) -> Self {
        let _ = self.calendar().today_button(show);
        self
    }

    /// Month and weekday names, for the calendar and for `%B`, `%b`, `%A`
    /// and `%a` in the field (typed names too).
    pub fn locale(self, locale: Locale) -> Self {
        self.calendar().set_locale(locale);
        self
    }

    /// The calendar in the popup, for anything not covered here.
    pub fn calendar(&self) -> Calendar {
        self.0.popup.0.calendar.clone()
    }

    /// The picked day (for a range, the day it starts on; for several,
    /// the earliest).
    pub fn date(&self) -> Option<Date> {
        self.calendar().selected_date()
    }

    /// The picked range's first and last day, once both are picked.
    pub fn range(&self) -> Option<(Date, Date)> {
        self.calendar().range()
    }

    /// When picking several days: all of them, earliest first.
    pub fn dates(&self) -> Vec<Date> {
        self.calendar().dates()
    }

    /// Pick `date`. Calls `on_change` if it changes.
    pub fn set_date(&self, date: Date) {
        self.calendar().set_selected(date);
    }

    /// Pick the days from `from` to `to`. Calls `on_range_change` if it
    /// changes; does nothing unless picking a range.
    pub fn set_range(&self, from: Date, to: Date) {
        self.calendar().set_range(from, to);
    }

    /// When picking several days: pick exactly these.
    pub fn set_dates(&self, dates: impl IntoIterator<Item = Date>) {
        self.calendar().set_dates(dates);
    }

    /// Pick nothing. Calls neither `on_change` nor `on_range_change`.
    pub fn clear(&self) {
        self.calendar().clear_selection();
        self.0.edit.borrow_mut().take();
        self.0.invalid.set(false);
    }

    /// What to do when a day is picked. Gets this picker and the day.
    pub fn on_change(&self, f: impl FnMut(&DatePicker, Date) + 'static) {
        *self.0.on_change.borrow_mut() = Some(Box::new(f));
    }

    /// When picking a range: what to do once both ends are picked.
    pub fn on_range_change(&self, f: impl FnMut(&DatePicker, Date, Date) + 'static) {
        *self.0.on_range_change.borrow_mut() = Some(Box::new(f));
    }

    /// When picking several days: what to do when they change.
    pub fn on_dates_change(&self, f: impl FnMut(&DatePicker, &[Date]) + 'static) {
        *self.0.on_dates_change.borrow_mut() = Some(Box::new(f));
    }

    /// What to do when it is emptied by the ×, Delete, the calendar's
    /// Clear button, or typing nothing.
    pub fn on_clear(&self, f: impl FnMut(&DatePicker) + 'static) {
        *self.0.on_clear.borrow_mut() = Some(Box::new(f));
    }

    /// What the field shows: the picked date or range in `format`, or
    /// `None` while nothing (or only a range's start) is picked.
    pub fn text(&self) -> Option<String> {
        let format = self.0.format.borrow();
        let calendar = self.calendar();
        let locale = calendar.get_locale();
        if calendar.picks_range() {
            let (from, to) = calendar.range()?;
            Some(format!(
                "{}{}{}",
                from.format_in(&format, &locale),
                self.0.separator.borrow(),
                to.format_in(&format, &locale)
            ))
        } else if calendar.picks_multiple() {
            let dates = calendar.dates();
            match dates.len() {
                0 => None,
                1..=3 => Some(dates.iter().map(|d| d.format_in(&format, &locale)).collect::<Vec<_>>().join(", ")),
                n => Some(format!("{n} dates")),
            }
        } else {
            calendar.selected_date().map(|d| d.format_in(&format, &locale))
        }
    }

    /// Whether the text being typed is not a date (the field is outlined
    /// in red until it is fixed or given up).
    pub fn is_invalid(&self) -> bool {
        self.0.invalid.get()
    }

    /// Read typed text as a date: in `format`, then other common forms,
    /// or words like "today" and offsets like "+3" (days from today).
    pub fn parse(&self, text: &str) -> Option<Date> {
        let text = text.trim();
        let lower = text.to_lowercase();
        let today = Date::today();
        let locale = self.calendar().get_locale();
        if lower == "today" || lower == locale.today_label().to_lowercase() {
            return Some(today);
        }
        match lower.as_str() {
            "tomorrow" => return Some(today.add_days(1)),
            "yesterday" => return Some(today.add_days(-1)),
            _ => {}
        }
        if let Some(sign) = text.chars().next().filter(|c| *c == '+' || *c == '-') {
            if let Ok(n) = text[1..].trim().parse::<i64>() {
                return Some(today.add_days(if sign == '-' { -n } else { n }));
            }
        }
        let format = self.0.format.borrow().clone();
        let patterns = [format.as_str(), "%Y-%m-%d", "%d.%m.%Y", "%m/%d/%Y", "%d %B %Y", "%B %d %Y", "%d.%m.%y"];
        patterns.iter().find_map(|pattern| Date::parse_in(text, pattern, &locale))
    }

    /// Read typed text as a range: two dates joined by the `separator`,
    /// " - ", " to " or a dash.
    fn parse_range(&self, text: &str) -> Option<(Date, Date)> {
        let separator = self.0.separator.borrow().clone();
        let separators = [separator.as_str(), " - ", " to ", "–", "—", ".."];
        let range = separators.into_iter().filter(|s| !s.is_empty()).find_map(|s| {
            let (a, b) = text.split_once(s)?;
            Some((self.parse(a)?, self.parse(b)?))
        });
        range
    }

    /// Whether anything is picked.
    fn has_value(&self) -> bool {
        self.date().is_some()
    }

    fn editing(&self) -> bool {
        self.0.edit.borrow().is_some()
    }

    /// Empty the field and say so.
    fn clear_clicked(&self) {
        self.clear();
        run_callback(&self.0.on_clear, |f| f(self));
    }

    /// Use the typed text. Returns whether it could be read (an empty text
    /// clears the field).
    fn commit(&self) -> bool {
        let Some(text) = self.0.edit.borrow().clone() else {
            return true;
        };
        let text = text.trim();
        let calendar = self.calendar();
        let ok = if text.is_empty() {
            if self.has_value() {
                self.clear_clicked();
            }
            true
        } else if calendar.picks_range() {
            self.parse_range(text).is_some_and(|(a, b)| {
                let ok = calendar.is_allowed(a) && calendar.is_allowed(b);
                if ok {
                    self.set_range(a, b);
                }
                ok
            })
        } else if calendar.picks_multiple() {
            let dates: Option<Vec<Date>> = text.split([',', ';']).map(|s| self.parse(s)).collect();
            dates.is_some_and(|dates| {
                let ok = dates.iter().all(|&d| calendar.is_allowed(d));
                if ok {
                    self.set_dates(dates);
                }
                ok
            })
        } else {
            self.parse(text).is_some_and(|d| {
                let ok = calendar.is_allowed(d);
                if ok {
                    self.set_date(d);
                }
                ok
            })
        };
        self.0.invalid.set(!ok);
        if ok {
            self.0.edit.borrow_mut().take();
        }
        ok
    }

    /// Give up typing.
    fn cancel_edit(&self) {
        self.0.edit.borrow_mut().take();
        self.0.invalid.set(false);
    }

    /// The typed text changed: turn the calendar to the date, if it is one.
    fn typed(&self) {
        self.0.invalid.set(false);
        let text = self.0.edit.borrow().clone().unwrap_or_default();
        let calendar = self.calendar();
        let date = if calendar.picks_range() {
            self.parse_range(&text).map(|(_, b)| b).or_else(|| self.parse(&text))
        } else {
            text.split([',', ';']).next_back().and_then(|s| self.parse(s))
        };
        if let Some(date) = date {
            calendar.set_view(CalendarView::Days);
            calendar.show_month(date.year(), date.month());
        }
    }

    fn placeholder_text(&self) -> String {
        self.0.placeholder.borrow().clone().unwrap_or_else(|| {
            let calendar = self.calendar();
            if calendar.picks_range() || calendar.picks_multiple() { "Pick dates" } else { "Pick a date" }.into()
        })
    }

    /// Whether the calendar is showing.
    pub fn is_open(&self) -> bool {
        self.find_window().is_some_and(|w| w.is_popup(self.0.popup.base()))
    }

    /// Show the calendar, turned to the picked day's month (or this month).
    pub fn open(&self) {
        let Some(window) = self.find_window() else {
            return;
        };
        let calendar = self.calendar();
        let month = calendar.range().map(|(from, _)| from).or(calendar.selected_date()).unwrap_or_else(Date::today);
        calendar.set_view(CalendarView::Days);
        calendar.show_month(month.year(), month.month());
        window.open_popup(&self.0.popup);
    }

    pub fn close(&self) {
        if self.is_open() {
            self.window().close_popup();
        }
    }

    /// Use a preset's days, then close.
    fn apply(&self, preset: &DatePreset) {
        let (from, to) = preset.range();
        let calendar = self.calendar();
        if calendar.picks_range() {
            self.set_range(from, to);
        } else if calendar.picks_multiple() {
            self.set_dates((0..=from.days_until(to)).map(|i| from.add_days(i)));
        } else {
            self.set_date(from);
        }
        self.cancel_edit();
        self.close();
    }

    /// Whether `preset` gives what is picked now.
    fn is_active(&self, preset: &DatePreset) -> bool {
        let (from, to) = preset.range();
        let calendar = self.calendar();
        if calendar.picks_range() {
            calendar.range() == Some((from, to))
        } else if calendar.picks_multiple() {
            let dates = calendar.dates();
            dates.first() == Some(&from) && dates.last() == Some(&to) && dates.len() as i64 == from.days_until(to) + 1
        } else {
            from == to && calendar.selected_date() == Some(from)
        }
    }

    /// Where the × goes.
    fn clear_rect(&self) -> Rect {
        let rect = self.rect();
        Rect::new(
            Point::new(rect.x + rect.w - PAD_X - ICON - CLEAR_GAP - CLEAR_ICON, rect.y + (rect.h - CLEAR_ICON) / 2.0),
            Size::new(CLEAR_ICON, CLEAR_ICON),
        )
    }

    /// Whether the × is showing.
    fn shows_clear(&self) -> bool {
        self.0.clearable.get() && self.has_value() && !self.editing()
    }

    /// Room taken at the right by the icons.
    fn icons_width(&self) -> f32 {
        ICON + if self.0.clearable.get() { CLEAR_ICON + CLEAR_GAP } else { 0.0 }
    }

    /// A long example of the format, to size the field by.
    fn widest_text(&self) -> String {
        let format = self.0.format.borrow();
        let locale = self.calendar().get_locale();
        // September and Wednesday have the longest names in English.
        let long = Date::new(2000, 9, 27).expect("a real day").format_in(&format, &locale);
        let calendar = self.calendar();
        if calendar.picks_range() {
            format!("{long}{}{long}", self.0.separator.borrow())
        } else if calendar.picks_multiple() {
            format!("{long}, {long}, {long}")
        } else {
            long
        }
    }
}

impl Widget for DatePicker {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let typed = self.0.edit.borrow().clone();
        let mut node = AccessNode::new(AccessRole::DateField)
            .value(typed.or_else(|| self.text()).unwrap_or_default())
            .placeholder(self.placeholder_text())
            .invalid(self.is_invalid())
            .expanded(self.is_open())
            .read_only(!self.0.editable.get())
            .clickable()
            .editable();
        if self.shows_clear() {
            node.push_part(0, AccessNode::new(AccessRole::Button).name("Clear").rect(self.clear_rect()).clickable());
        }
        Some(node)
    }

    fn access_action(&self, part: Option<u64>, action: &AccessAction) -> bool {
        match (part, action) {
            // Typed and entered.
            (None, AccessAction::SetText(text)) => {
                *self.0.edit.borrow_mut() = Some(text.clone());
                self.typed();
                self.commit()
            }
            _ => false,
        }
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let t = theme::current();
        let line = text.line_height(t.font_size);
        let width = self.0.width.get().unwrap_or_else(|| {
            let content = text
                .measure(&self.widest_text(), t.font_size)
                .w
                .max(text.measure(&self.placeholder_text(), t.font_size).w);
            content + 3.0 * PAD_X + self.icons_width()
        });
        let size = constraints.constrain(Size::new(width, line + 2.0 * PAD_Y));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let rect = self.rect();
        let hover = input.mouse.is_some_and(|p| rect.contains(p));
        let (edge, width) = if self.0.invalid.get() {
            (INVALID, 1.5)
        } else if self.has_focus() || self.is_open() {
            (t.accent, 1.5)
        } else if hover {
            (t.hover, 1.0)
        } else {
            (t.border, 1.0)
        };
        canvas.fill_rounded_rect(rect, t.radius, edge);
        canvas.fill_rounded_rect(rect.inset(width), t.radius - width, t.surface);

        let edit = self.0.edit.borrow().clone();
        let (label, color) = match (&edit, self.text()) {
            (Some(typed), _) => (typed.clone(), t.text),
            (None, Some(s)) => (s, t.text),
            (None, None) => (self.placeholder_text(), t.text_dim),
        };
        let text_area = Rect::new(
            Point::new(rect.x + PAD_X, rect.y),
            Size::new((rect.w - 3.0 * PAD_X - self.icons_width()).max(0.0), rect.h),
        );
        let h = canvas.text().line_height(t.font_size);
        let w = canvas.text().measure(&label, t.font_size).w;
        // While typing, keep the end (where the caret is) in view.
        let x = if edit.is_some() { text_area.x.min(text_area.x + text_area.w - w - 2.0) } else { text_area.x };
        let at = Point::new(x, rect.y + (rect.h - h) / 2.0);
        canvas.with_clip(text_area, |canvas| {
            canvas.draw_text(&label, at, t.font_size, color);
            if edit.is_none() || !self.has_focus() {
                self.0.blink.stop();
            } else if self.0.blink.shows(label.len(), label.len()) {
                let caret = Rect::new(Point::new(at.x + w + 1.0, at.y), Size::new(1.5, h));
                canvas.fill_rect(caret, t.text);
            }
        });

        if self.shows_clear() {
            let area = self.clear_rect();
            let over = input.mouse.is_some_and(|p| area.inset(-4.0).contains(p));
            icons::draw(canvas, Icon::Close, area, if over { t.text } else { t.text_dim });
        }
        let icon = Rect::new(
            Point::new(rect.x + rect.w - PAD_X - ICON, rect.y + (rect.h - ICON) / 2.0),
            Size::new(ICON, ICON),
        );
        icons::draw(canvas, Icon::Calendar, icon, t.text_dim);
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let rect = self.rect();
        if !(rect.contains(press) && rect.contains(release)) {
            return;
        }
        let this = self.clone();
        let clear = self.clear_rect().inset(-4.0);
        if self.shows_clear() && clear.contains(press) && clear.contains(release) {
            out.push(Box::new(move || {
                this.focus();
                this.clear_clicked();
                this.close();
            }));
            return;
        }
        out.push(Box::new(move || {
            this.focus();
            if this.is_open() {
                this.close();
            } else {
                this.open();
            }
        }));
    }

    fn key(&self, key: &Key) -> bool {
        let open = self.is_open();
        let calendar = self.calendar();
        if self.0.editable.get() {
            let editing = self.editing();
            match key {
                Key::Text(s) if editing || s != " " => {
                    self.0.edit.borrow_mut().get_or_insert_with(String::new).push_str(s);
                    self.typed();
                    return true;
                }
                Key::Backspace => {
                    // Start from the text on show, one character shorter.
                    let mut edit = self.0.edit.borrow_mut();
                    let text = edit.get_or_insert_with(|| self.text().unwrap_or_default());
                    text.pop();
                    drop(edit);
                    self.typed();
                    return true;
                }
                Key::Enter if editing => {
                    if self.commit() {
                        self.close();
                    }
                    return true;
                }
                Key::Escape if editing => {
                    self.cancel_edit();
                    return true;
                }
                _ => {}
            }
        }
        // The months and years views take their own keys.
        if open && calendar.view() != CalendarView::Days && calendar.key(key) {
            return true;
        }
        match key {
            Key::Enter if open => self.close(),
            Key::Enter => self.open(),
            Key::Text(s) if s == " " && open && calendar.picks_multiple() => {
                return calendar.key(key);
            }
            Key::Text(s) if s == " " && !open => self.open(),
            Key::Delete | Key::Backspace if self.0.clearable.get() && self.has_value() => self.clear_clicked(),
            Key::Left | Key::Right | Key::Up | Key::Down | Key::Home | Key::End | Key::PageUp | Key::PageDown
                if open =>
            {
                return calendar.key(key);
            }
            _ => return false,
        }
        true
    }

    fn blur(&self) {
        if self.editing() && !self.commit() {
            self.cancel_edit();
        }
        self.close();
    }

    fn focusable(&self) -> bool {
        true
    }
}

/// The open calendar: lives in the window's popup layer, not in a container.
#[derive(Clone)]
struct Popup(Rc<PopupInner>);

struct PopupInner {
    base: WidgetBase,
    picker: Weak<Inner>,
    calendar: Calendar,
    presets: RefCell<Vec<DatePreset>>,
    /// Width of the presets' column (0 without presets).
    presets_width: Cell<f32>,
}

impl Popup {
    fn picker(&self) -> Option<DatePicker> {
        self.0.picker.upgrade().map(DatePicker)
    }

    /// The row of preset `i`.
    fn preset_rect(&self, i: usize) -> Rect {
        let r = self.rect();
        Rect::new(
            Point::new(r.x + POPUP_PAD, r.y + POPUP_PAD + i as f32 * PRESET_ROW),
            Size::new(self.0.presets_width.get(), PRESET_ROW),
        )
    }

    fn preset_at(&self, p: Point) -> Option<usize> {
        (0..self.0.presets.borrow().len()).find(|&i| self.preset_rect(i).contains(p))
    }
}

impl Widget for Popup {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    /// The calendar's node, with the presets in front. Clicks on days come
    /// through here, which closes the popup.
    fn access_node(&self) -> Option<AccessNode> {
        let mut node = AccessNode::new(AccessRole::Group).name("Calendar");
        let picker = self.picker()?;
        for (i, preset) in self.0.presets.borrow().iter().enumerate() {
            let part = AccessNode::new(AccessRole::Button)
                .name(preset.label())
                .rect(self.preset_rect(i))
                .checked(picker.is_active(preset))
                .clickable();
            node.push_part(1 << 60 | i as u64, part);
        }
        node.children.extend(self.0.calendar.access_parts(picker.has_focus()));
        Some(node)
    }

    /// `origin` and `constraints.max` are the window's content area; the
    /// popup places itself under (or over) its picker within it.
    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let Some(picker) = self.picker().filter(|p| p.is_visible()) else {
            self.0.base.set_rect(Rect::default());
            return Size::default();
        };
        let t = theme::current();
        let presets = self.0.presets.borrow();
        let presets_width = if presets.is_empty() {
            0.0
        } else {
            presets.iter().map(|p| text.measure(p.label(), t.font_size).w + 2.0 * PAD_X).fold(PRESET_MIN_W, f32::max)
        };
        self.0.presets_width.set(presets_width);
        let side = if presets.is_empty() { 0.0 } else { presets_width + POPUP_PAD };
        let calendar = &self.0.calendar;
        let inner = calendar.layout(text, Point::ZERO, Constraints::loose(constraints.max));
        let w = side + inner.w + 2.0 * POPUP_PAD;
        let h = inner.h.max(presets.len() as f32 * PRESET_ROW) + 2.0 * POPUP_PAD;
        let area = Rect::new(origin, constraints.max);
        let anchor = picker.rect();

        let below = area.y + area.h - (anchor.y + anchor.h) - POPUP_PAD;
        let above = anchor.y - area.y - POPUP_PAD;
        let y = if h <= below || below >= above { anchor.y + anchor.h + POPUP_PAD } else { anchor.y - POPUP_PAD - h };
        let x = anchor.x.min(area.x + area.w - w).max(area.x);
        let rect = Rect::new(Point::new(x, y), Size::new(w, h));
        self.0.base.set_rect(rect);
        calendar.layout(text, Point::new(x + POPUP_PAD + side, y + POPUP_PAD), Constraints::tight(inner));
        Size::new(w, h)
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let rect = self.rect();
        if rect.h <= 0.0 {
            return;
        }
        canvas.draw_shadow(rect, t.radius, t.popup_shadow);
        canvas.fill_rounded_rect(rect, t.radius, t.border);
        canvas.fill_rounded_rect(rect.inset(1.0), (t.radius - 1.0).max(0.0), t.surface);
        let picker = self.picker();

        // Presets down the left, split from the calendar by a line.
        let presets = self.0.presets.borrow();
        if !presets.is_empty() {
            let hovered = input.mouse.and_then(|p| self.preset_at(p));
            let h = canvas.text().line_height(t.font_size);
            for (i, preset) in presets.iter().enumerate() {
                let row = self.preset_rect(i);
                let active = picker.as_ref().is_some_and(|p| p.is_active(preset));
                if active {
                    canvas.fill_rounded_rect(row.inset(2.0), t.radius, faded(t.accent, 0.2));
                } else if hovered == Some(i) {
                    canvas.fill_rounded_rect(row.inset(2.0), t.radius, t.button_hover);
                }
                let at = Point::new(row.x + PAD_X, row.y + (row.h - h) / 2.0);
                canvas.draw_text(preset.label(), at, t.font_size, if active { t.accent } else { t.text });
            }
            let x = rect.x + POPUP_PAD + self.0.presets_width.get() + POPUP_PAD / 2.0;
            canvas.fill_rect(Rect::new(Point::new(x, rect.y + 1.0), Size::new(1.0, rect.h - 2.0)), t.border);
        }

        let focused = picker.is_some_and(|p| p.has_focus());
        self.0.calendar.set_show_focus(focused);
        self.0.calendar.paint(canvas, input);
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        if let Some(i) = self.preset_at(press).filter(|&i| self.preset_at(release) == Some(i)) {
            let (preset, picker) = (self.0.presets.borrow()[i].clone(), self.picker());
            out.push(Box::new(move || {
                if let Some(picker) = picker {
                    picker.focus();
                    picker.apply(&preset);
                }
            }));
            return;
        }
        let mut inner = Vec::new();
        self.0.calendar.click(press, release, &mut inner);
        if inner.is_empty() {
            return;
        }
        let picked_day = self.0.calendar.day_at(release).is_some() || self.0.calendar.today_at(release);
        let (calendar, picker) = (self.0.calendar.clone(), self.picker());
        out.push(Box::new(move || {
            inner.into_iter().for_each(|a| a());
            // The calendar's click tries to focus it, but it is in no
            // container; give focus back to the picker.
            let Some(picker) = picker else { return };
            picker.focus();
            picker.cancel_edit();
            // A day, or a range's last day, was picked: done. Several days
            // stay open for more.
            let done = if calendar.picks_range() {
                calendar.range().is_some()
            } else {
                !calendar.picks_multiple() && calendar.selected_date().is_some()
            };
            if picked_day && done {
                picker.close();
            }
        }));
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        self.rect().contains(at) && self.0.calendar.scroll(at, delta)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::DatePreset;
    use crate::prelude::*;

    fn d(y: i32, m: u32, day: u32) -> Date {
        Date::new(y, m, day).unwrap()
    }

    #[test]
    fn shows_the_date_in_its_format() {
        let picker = DatePicker::new().format("%d.%m.%Y");
        assert_eq!(picker.text(), None);
        assert_eq!(picker.placeholder_text(), "Pick a date");
        picker.set_date(d(2026, 3, 8));
        assert_eq!(picker.text().as_deref(), Some("08.03.2026"));
        picker.set_format("%a, %b %-d");
        assert_eq!(picker.text().as_deref(), Some("Sun, Mar 8"));
    }

    #[test]
    fn shows_a_range_once_both_ends_are_picked() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let picker = DatePicker::new().pick_range().format("%b %-d").separator(" → ");
        let s = seen.clone();
        picker.on_range_change(move |_, a, b| s.borrow_mut().push((a, b)));
        assert_eq!(picker.placeholder_text(), "Pick dates");
        picker.set_range(d(2026, 12, 24), d(2026, 12, 20));
        assert_eq!(picker.text().as_deref(), Some("Dec 20 → Dec 24"));
        assert_eq!(picker.range(), Some((d(2026, 12, 20), d(2026, 12, 24))));
        assert_eq!(*seen.borrow(), vec![(d(2026, 12, 20), d(2026, 12, 24))]);
        picker.clear();
        assert_eq!(picker.text(), None);
    }

    #[test]
    fn reads_typed_dates() {
        let picker = DatePicker::new().format("%d.%m.%Y").editable(true).clearable(true);
        let cleared = Rc::new(RefCell::new(0));
        let c = cleared.clone();
        picker.on_clear(move |_| *c.borrow_mut() += 1);
        assert_eq!(picker.parse("8.3.2026"), Some(d(2026, 3, 8)));
        assert_eq!(picker.parse("2026-03-08"), Some(d(2026, 3, 8)));
        assert_eq!(picker.parse("March 8 2026"), Some(d(2026, 3, 8)));
        assert_eq!(picker.parse("today"), Some(Date::today()));
        assert_eq!(picker.parse("+3"), Some(Date::today().add_days(3)));
        assert_eq!(picker.parse("-1"), Some(Date::today().add_days(-1)));
        assert_eq!(picker.parse("soon"), None);

        for c in "8.3.2026".chars() {
            picker.key(&Key::Text(c.to_string()));
        }
        picker.key(&Key::Enter);
        assert_eq!(picker.date(), Some(d(2026, 3, 8)));
        assert!(!picker.is_invalid());

        for c in "nope".chars() {
            picker.key(&Key::Text(c.to_string()));
        }
        picker.key(&Key::Enter);
        assert!(picker.is_invalid());
        assert_eq!(picker.date(), Some(d(2026, 3, 8)));
        picker.key(&Key::Escape);
        assert!(!picker.is_invalid());

        // Backspace edits the text on show.
        picker.key(&Key::Backspace);
        picker.key(&Key::Text("7".into()));
        picker.key(&Key::Enter);
        assert_eq!(picker.date(), Some(d(2027, 3, 8)));

        picker.key(&Key::Delete);
        assert_eq!(picker.date(), None);
        assert_eq!(*cleared.borrow(), 1);
    }

    #[test]
    fn reads_typed_ranges_and_lists() {
        let picker = DatePicker::new().pick_range().format("%d.%m.%Y").editable(true);
        for c in "1.12.2026 - 5.12.2026".chars() {
            picker.key(&Key::Text(c.to_string()));
        }
        picker.key(&Key::Enter);
        assert_eq!(picker.range(), Some((d(2026, 12, 1), d(2026, 12, 5))));

        let picker = DatePicker::new().pick_multiple().editable(true);
        for c in "2026-12-01, 2026-12-03".chars() {
            picker.key(&Key::Text(c.to_string()));
        }
        picker.key(&Key::Enter);
        assert_eq!(picker.dates(), vec![d(2026, 12, 1), d(2026, 12, 3)]);
        assert_eq!(picker.text().as_deref(), Some("2026-12-01, 2026-12-03"));
        picker.set_dates((1..=5).map(|i| d(2026, 12, i)));
        assert_eq!(picker.text().as_deref(), Some("5 dates"));
    }

    #[test]
    fn presets_pick_their_days() {
        let today = Date::today();
        let picker = DatePicker::new().pick_range();
        let week = DatePreset::last_days(7);
        assert_eq!(week.label(), "Last 7 days");
        assert_eq!(week.range(), (today.add_days(-6), today));
        picker.apply(&week);
        assert_eq!(picker.range(), Some((today.add_days(-6), today)));
        assert!(picker.is_active(&week));
        assert!(!picker.is_active(&DatePreset::this_year()));
        let (a, b) = DatePreset::this_month().range();
        assert_eq!((a.day(), b), (1, today.last_of_month()));
        let (a, b) = DatePreset::this_week(Weekday::Monday).range();
        assert_eq!((a.weekday(), a.days_until(b)), (Weekday::Monday, 6));

        let single = DatePicker::new();
        single.apply(&DatePreset::tomorrow());
        assert_eq!(single.date(), Some(today.add_days(1)));
    }

    #[test]
    fn opens_picks_and_closes_in_a_window() {
        let window = Window::new("test");
        let picker = DatePicker::new().selected(d(2026, 12, 8));
        let picked = Rc::new(RefCell::new(None));
        let p = picked.clone();
        picker.on_change(move |_, date| *p.borrow_mut() = Some(date));
        window.add(&picker);

        picker.focus();
        window.dispatch_key(&Key::Enter);
        assert!(picker.is_open());
        window.dispatch_key(&Key::Right); // moves the selection while open
        assert_eq!(*picked.borrow(), Some(d(2026, 12, 9)));
        assert!(picker.is_open());
        window.dispatch_key(&Key::Enter);
        assert!(!picker.is_open());

        // Clicking a day in the popup picks it and closes it.
        picker.open();
        let Ok(text) = Text::load_default() else { return };
        let popup = &picker.0.popup;
        popup.layout(&text, Point::ZERO, Constraints::loose(Size::new(800.0, 600.0)));
        let calendar = picker.calendar();
        let cell = (0..10_000)
            .map(|i| Point::new((i % 100) as f32 * 8.0, (i / 100) as f32 * 6.0))
            .find(|&p| calendar.day_at(p) == Some(d(2026, 12, 15)))
            .expect("December 15 is on show");
        let mut out = Vec::new();
        popup.click(cell, cell, &mut out);
        out.into_iter().for_each(|a| a());
        assert_eq!(picker.date(), Some(d(2026, 12, 15)));
        assert!(!picker.is_open());
        assert!(picker.has_focus());
    }
}
