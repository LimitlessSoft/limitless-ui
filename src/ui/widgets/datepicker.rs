use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Key, Widget, WidgetBase};
use super::calendar::{Calendar, Date, Weekday};

const PAD_X: f32 = 12.0;
const PAD_Y: f32 = 8.0;
/// Size of the calendar icon at the right edge.
const ICON: f32 = 14.0;
/// Space around the calendar inside the popup, and between it and the field.
const POPUP_PAD: f32 = 6.0;

type ChangeFn = Box<dyn FnMut(&DatePicker, Date)>;
type RangeFn = Box<dyn FnMut(&DatePicker, Date, Date)>;

/// A field showing a date (or a from–to range) that opens a `Calendar`
/// below it to pick one.
///
/// The date is shown in `format` (see `Date::format`; default
/// `%Y-%m-%d`); a range as its two dates joined by `separator`.
///
/// ```ignore
/// let due = DatePicker::new().format("%d.%m.%Y").placeholder("Due date");
/// due.on_change(|_, date| println!("due {date}"));
///
/// let stay = DatePicker::new().pick_range().format("%b %-d").separator(" to ");
/// stay.on_range_change(|_, from, to| println!("{from} to {to}"));
/// ```
///
/// Click it (or focus it and press Enter or Space) to open the calendar.
/// While open, the arrow keys, Home and End move the selection, Enter
/// closes it and Escape too. Picking a day (or a range's last day) closes
/// it.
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
    on_change: RefCell<Option<ChangeFn>>,
    on_range_change: RefCell<Option<RangeFn>>,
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
            on_change: RefCell::new(None),
            on_range_change: RefCell::new(None),
            popup: Popup(Rc::new(PopupInner {
                base: WidgetBase::default(),
                picker: me.clone(),
                calendar: calendar.clone(),
            })),
        });
        let me = Rc::downgrade(&inner);
        calendar.on_change(move |_, date| {
            if let Some(inner) = me.upgrade() {
                DatePicker(inner).fire(date);
            }
        });
        let me = Rc::downgrade(&inner);
        calendar.on_range_change(move |_, from, to| {
            if let Some(inner) = me.upgrade() {
                DatePicker(inner).fire_range(from, to);
            }
        });
        DatePicker(inner)
    }

    /// Pick a span of days (from–to) rather than one day.
    pub fn pick_range(self) -> Self {
        let _ = self.calendar().pick_range();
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
    /// "Pick dates" for a range).
    pub fn placeholder(self, text: impl Into<String>) -> Self {
        *self.0.placeholder.borrow_mut() = Some(text.into());
        self
    }

    /// A fixed width, instead of fitting the format.
    pub fn width(self, width: f32) -> Self {
        self.0.width.set(Some(width));
        self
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

    /// The day the calendar's weeks start on (default Monday).
    pub fn first_weekday(self, day: Weekday) -> Self {
        let _ = self.calendar().first_weekday(day);
        self
    }

    /// The calendar in the popup, for anything not covered here.
    pub fn calendar(&self) -> Calendar {
        self.0.popup.0.calendar.clone()
    }

    /// The picked day (for a range, the day it starts on).
    pub fn date(&self) -> Option<Date> {
        self.calendar().selected_date()
    }

    /// The picked range's first and last day, once both are picked.
    pub fn range(&self) -> Option<(Date, Date)> {
        self.calendar().range()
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

    /// Pick nothing. Calls neither `on_change` nor `on_range_change`.
    pub fn clear(&self) {
        self.calendar().clear_selection();
    }

    /// What to do when a day is picked. Gets this picker and the day.
    pub fn on_change(&self, f: impl FnMut(&DatePicker, Date) + 'static) {
        *self.0.on_change.borrow_mut() = Some(Box::new(f));
    }

    /// When picking a range: what to do once both ends are picked.
    pub fn on_range_change(&self, f: impl FnMut(&DatePicker, Date, Date) + 'static) {
        *self.0.on_range_change.borrow_mut() = Some(Box::new(f));
    }

    /// What the field shows: the picked date or range in `format`, or
    /// `None` while nothing (or only a range's start) is picked.
    pub fn text(&self) -> Option<String> {
        let format = self.0.format.borrow();
        let calendar = self.calendar();
        if calendar.picks_range() {
            let (from, to) = calendar.range()?;
            Some(format!("{}{}{}", from.format(&format), self.0.separator.borrow(), to.format(&format)))
        } else {
            calendar.selected_date().map(|d| d.format(&format))
        }
    }

    fn placeholder_text(&self) -> String {
        self.0.placeholder.borrow().clone().unwrap_or_else(|| {
            if self.calendar().picks_range() { "Pick dates" } else { "Pick a date" }.into()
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
        let month = calendar
            .range()
            .map(|(_, to)| to)
            .or(calendar.selected_date())
            .unwrap_or_else(Date::today);
        calendar.show_month(month.year(), month.month());
        window.open_popup(&self.0.popup);
    }

    pub fn close(&self) {
        if self.is_open() {
            self.window().close_popup();
        }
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

    /// A long example of the format, to size the field by.
    fn widest_text(&self) -> String {
        let format = self.0.format.borrow();
        // September and Wednesday have the longest names.
        let long = Date::new(2000, 9, 27).expect("a real day").format(&format);
        if self.calendar().picks_range() {
            format!("{long}{}{long}", self.0.separator.borrow())
        } else {
            long
        }
    }
}

impl Widget for DatePicker {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let t = theme::current();
        let line = text.line_height(t.font_size);
        let width = self.0.width.get().unwrap_or_else(|| {
            let content = text
                .measure(&self.widest_text(), t.font_size)
                .w
                .max(text.measure(&self.placeholder_text(), t.font_size).w);
            content + 3.0 * PAD_X + ICON
        });
        let size = constraints.constrain(Size::new(width, line + 2.0 * PAD_Y));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let rect = self.rect();
        let hover = input.mouse.is_some_and(|p| rect.contains(p));
        let (edge, width) = if self.has_focus() || self.is_open() {
            (t.accent, 1.5)
        } else if hover {
            (t.hover, 1.0)
        } else {
            (t.border, 1.0)
        };
        canvas.fill_rounded_rect(rect, t.radius, edge);
        canvas.fill_rounded_rect(rect.inset(width), t.radius - width, t.surface);

        let (label, color) = match self.text() {
            Some(s) => (s, t.text),
            None => (self.placeholder_text(), t.text_dim),
        };
        let text_area = Rect::new(
            Point::new(rect.x + PAD_X, rect.y),
            Size::new((rect.w - 3.0 * PAD_X - ICON).max(0.0), rect.h),
        );
        let h = canvas.text().line_height(t.font_size);
        let at = Point::new(text_area.x, rect.y + (rect.h - h) / 2.0);
        canvas.with_clip(text_area, |canvas| canvas.draw_text(&label, at, t.font_size, color));

        let icon = Rect::new(
            Point::new(rect.x + rect.w - PAD_X - ICON, rect.y + (rect.h - ICON) / 2.0),
            Size::new(ICON, ICON),
        );
        icons::draw(canvas, Icon::Calendar, icon, t.text_dim);
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let rect = self.rect();
        if rect.contains(press) && rect.contains(release) {
            let this = self.clone();
            out.push(Box::new(move || {
                this.focus();
                if this.is_open() {
                    this.close();
                } else {
                    this.open();
                }
            }));
        }
    }

    fn key(&self, key: &Key) -> bool {
        let open = self.is_open();
        match key {
            Key::Enter if open => self.close(),
            Key::Enter => self.open(),
            Key::Text(s) if s == " " && !open => self.open(),
            Key::Left | Key::Right | Key::Up | Key::Down | Key::Home | Key::End if open => {
                return self.calendar().key(key);
            }
            _ => return false,
        }
        true
    }

    fn blur(&self) {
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
}

impl Popup {
    fn picker(&self) -> Option<DatePicker> {
        self.0.picker.upgrade().map(DatePicker)
    }
}

impl Widget for Popup {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    /// `origin` and `constraints.max` are the window's content area; the
    /// popup places itself under (or over) its picker within it.
    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let Some(picker) = self.picker().filter(|p| p.is_visible()) else {
            self.0.base.set_rect(Rect::default());
            return Size::default();
        };
        let calendar = &self.0.calendar;
        let inner = calendar.layout(text, Point::ZERO, Constraints::loose(constraints.max));
        let (w, h) = (inner.w + 2.0 * POPUP_PAD, inner.h + 2.0 * POPUP_PAD);
        let area = Rect::new(origin, constraints.max);
        let anchor = picker.rect();

        let below = area.y + area.h - (anchor.y + anchor.h) - POPUP_PAD;
        let above = anchor.y - area.y - POPUP_PAD;
        let y = if h <= below || below >= above {
            anchor.y + anchor.h + POPUP_PAD
        } else {
            anchor.y - POPUP_PAD - h
        };
        let x = anchor.x.min(area.x + area.w - w).max(area.x);
        let rect = Rect::new(Point::new(x, y), Size::new(w, h));
        self.0.base.set_rect(rect);
        calendar.layout(
            text,
            Point::new(x + POPUP_PAD, y + POPUP_PAD),
            Constraints::tight(inner),
        );
        Size::new(w, h)
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let rect = self.rect();
        if rect.h <= 0.0 {
            return;
        }
        canvas.fill_rounded_rect(rect, t.radius, t.border);
        canvas.fill_rounded_rect(rect.inset(1.0), (t.radius - 1.0).max(0.0), t.surface);
        let focused = self.picker().is_some_and(|p| p.has_focus());
        self.0.calendar.set_show_focus(focused);
        self.0.calendar.paint(canvas, input);
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let mut inner = Vec::new();
        self.0.calendar.click(press, release, &mut inner);
        if inner.is_empty() {
            return;
        }
        let picked_day = self.0.calendar.day_at(release).is_some();
        let (calendar, picker) = (self.0.calendar.clone(), self.picker());
        out.push(Box::new(move || {
            inner.into_iter().for_each(|a| a());
            // The calendar's click tries to focus it, but it is in no
            // container; give focus back to the picker.
            let Some(picker) = picker else { return };
            picker.focus();
            // A day, or a range's last day, was picked: done.
            if picked_day && (!calendar.picks_range() || calendar.range().is_some()) {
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
