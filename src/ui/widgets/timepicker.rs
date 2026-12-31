use std::cell::{Cell, RefCell};
use std::f32::consts::TAU;
use std::fmt;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use super::calendar::run_callback;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::{Arc, Canvas};
use crate::render::text::Text;
use crate::ui::access::{AccessAction, AccessNode, AccessRole};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Key, Widget, WidgetBase};

const PAD_X: f32 = 12.0;
const PAD_Y: f32 = 8.0;
/// Size of the clock icon at the right edge.
const ICON: f32 = 14.0;
/// Space inside a segment's highlight, on each side.
const SEG_PAD: f32 = 3.0;

/// A time of day, to the second: 00:00:00 up to 23:59:59.
///
/// Ordered by time, so `a < b` means `a` comes first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time {
    hour: u32,
    minute: u32,
    second: u32,
}

impl Time {
    /// `hour` 0–23, `minute` and `second` 0–59; `None` otherwise.
    pub fn new(hour: u32, minute: u32, second: u32) -> Option<Time> {
        (hour < 24 && minute < 60 && second < 60).then_some(Time { hour, minute, second })
    }

    /// Hours and minutes, no seconds.
    pub fn hm(hour: u32, minute: u32) -> Option<Time> {
        Time::new(hour, minute, 0)
    }

    /// The time now, in UTC (there is no time zone support yet).
    pub fn now() -> Time {
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        Time::from_seconds(secs)
    }

    /// 0–23.
    pub fn hour(self) -> u32 {
        self.hour
    }

    pub fn minute(self) -> u32 {
        self.minute
    }

    pub fn second(self) -> u32 {
        self.second
    }

    /// Seconds since midnight.
    pub fn seconds(self) -> u32 {
        self.hour * 3600 + self.minute * 60 + self.second
    }

    /// The time `secs` seconds after midnight, wrapping around the day.
    pub fn from_seconds(secs: i64) -> Time {
        let s = secs.rem_euclid(86_400) as u32;
        Time { hour: s / 3600, minute: s / 60 % 60, second: s % 60 }
    }

    /// The time `n` minutes later (earlier if negative), wrapping around
    /// midnight.
    pub fn add_minutes(self, n: i64) -> Time {
        Time::from_seconds(self.seconds() as i64 + n * 60)
    }

    /// Whether this is before noon.
    pub fn is_am(self) -> bool {
        self.hour < 12
    }

    /// This time as text, following `pattern`, where these are replaced:
    ///
    /// | | | |
    /// |-|-|-|
    /// | `%H` / `%-H` | hour, 0–23 | `09` / `9` |
    /// | `%I` / `%-I` | hour, 1–12 | `09` / `9` |
    /// | `%M` | minute | `05` |
    /// | `%S` | second | `30` |
    /// | `%p` / `%P` | `AM`/`PM`, `am`/`pm` | |
    /// | `%%` | a `%` | |
    pub fn format(self, pattern: &str) -> String {
        let mut out = String::with_capacity(pattern.len() + 4);
        let mut chars = pattern.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '%' {
                out.push(c);
                continue;
            }
            let pad = chars.next_if_eq(&'-').is_none();
            let num = |n: u32| if pad { format!("{n:02}") } else { n.to_string() };
            match chars.next() {
                Some('H') => out.push_str(&num(self.hour)),
                Some('I') => out.push_str(&num(self.hour12())),
                Some('M') => out.push_str(&num(self.minute)),
                Some('S') => out.push_str(&num(self.second)),
                Some('p') => out.push_str(if self.is_am() { "AM" } else { "PM" }),
                Some('P') => out.push_str(if self.is_am() { "am" } else { "pm" }),
                Some('%') => out.push('%'),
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

    /// Read a time, forgivingly: `14:30`, `14.30.15`, `2:30 pm`, `2pm`,
    /// `1430`, `9`. `None` if it is not one.
    pub fn parse(text: &str) -> Option<Time> {
        let mut s = text.trim().to_lowercase().replace('.', ":");
        let mut period = None;
        for (suffix, pm) in [("am", false), ("pm", true), ("a", false), ("p", true)] {
            if let Some(rest) = s.strip_suffix(suffix) {
                period = Some(pm);
                s = rest.trim_end_matches(':').trim().to_string();
                break;
            }
        }
        let parts: Vec<&str> = s.split(':').map(str::trim).collect();
        let num = |p: &str| {
            (!p.is_empty() && p.len() <= 2 && p.chars().all(|c| c.is_ascii_digit()))
                .then(|| p.parse::<u32>().ok())
                .flatten()
        };
        let (h, m, sec) = match parts.as_slice() {
            // "1430" or "930": hours and minutes run together.
            [p] if (3..=4).contains(&p.len()) && p.chars().all(|c| c.is_ascii_digit()) => {
                let n: u32 = p.parse().ok()?;
                (n / 100, n % 100, 0)
            }
            [h] => (num(h)?, 0, 0),
            [h, m] => (num(h)?, num(m)?, 0),
            [h, m, s] => (num(h)?, num(m)?, num(s)?),
            _ => return None,
        };
        let h = match period {
            Some(_) if !(1..=12).contains(&h) => return None,
            Some(pm) => h % 12 + if pm { 12 } else { 0 },
            None => h,
        };
        Time::new(h, m, sec)
    }

    /// The hour on a 12-hour clock: 1–12.
    fn hour12(self) -> u32 {
        match self.hour % 12 {
            0 => 12,
            h => h,
        }
    }
}

impl fmt::Display for Time {
    /// `14:05:00`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}:{:02}", self.hour, self.minute, self.second)
    }
}

/// One editable part of the field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Segment {
    Hour,
    Minute,
    Second,
    Period,
}

type ChangeFn = Box<dyn FnMut(&TimePicker, Time)>;

/// A field for a time of day, in parts: hours, minutes, optionally
/// seconds, and AM/PM on a 12-hour clock.
///
/// Click a part (or move with Left/Right) and change it with Up/Down or
/// the mouse wheel, or type its digits (the next part follows once it is
/// full). `a` and `p` set AM and PM; `:` jumps to the next part. Minutes
/// move in `minute_step`s.
///
/// ```ignore
/// let alarm = TimePicker::new().time(Time::hm(7, 30).unwrap()).twelve_hour(true).minute_step(5);
/// alarm.on_change(|_, time| println!("wake at {}", time.format("%-I:%M %p")));
/// ```
///
/// Cloning gives another handle to the same picker, not a copy.
#[derive(Clone)]
pub struct TimePicker(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    time: Cell<Option<Time>>,
    twelve_hour: Cell<bool>,
    seconds: Cell<bool>,
    minute_step: Cell<u32>,
    min: Cell<Option<Time>>,
    max: Cell<Option<Time>>,
    /// The part the keys change.
    active: Cell<usize>,
    /// Digits typed into the active part so far.
    typed: RefCell<String>,
    /// Where each part is, from the last layout.
    rects: RefCell<Vec<Rect>>,
    on_change: RefCell<Option<ChangeFn>>,
}

impl Default for TimePicker {
    fn default() -> Self {
        Self::new()
    }
}

impl TimePicker {
    /// Empty (`--:--`), on a 24-hour clock.
    pub fn new() -> Self {
        TimePicker(Rc::new(Inner {
            base: WidgetBase::default(),
            time: Cell::new(None),
            twelve_hour: Cell::new(false),
            seconds: Cell::new(false),
            minute_step: Cell::new(1),
            min: Cell::new(None),
            max: Cell::new(None),
            active: Cell::new(0),
            typed: RefCell::new(String::new()),
            rects: RefCell::new(Vec::new()),
            on_change: RefCell::new(None),
        }))
    }

    /// Start with `time`, without calling `on_change`.
    pub fn time(self, time: Time) -> Self {
        self.0.time.set(Some(self.clamp(time)));
        self
    }

    /// Show hours 1–12 and an AM/PM part.
    pub fn twelve_hour(self, on: bool) -> Self {
        self.0.twelve_hour.set(on);
        self
    }

    /// Show (and edit) seconds too.
    pub fn seconds(self, on: bool) -> Self {
        self.0.seconds.set(on);
        self
    }

    /// Minutes go up and down by this much (e.g. 5 or 15). Default 1.
    pub fn minute_step(self, step: u32) -> Self {
        self.0.minute_step.set(step.clamp(1, 30));
        self
    }

    /// The earliest and latest time that can be set; changes past them
    /// stop there.
    pub fn bounds(self, min: Time, max: Time) -> Self {
        self.0.min.set(Some(min.min(max)));
        self.0.max.set(Some(min.max(max)));
        if let Some(t) = self.0.time.get() {
            self.0.time.set(Some(self.clamp(t)));
        }
        self
    }

    /// The time set, if any.
    pub fn get_time(&self) -> Option<Time> {
        self.0.time.get()
    }

    /// Set the time (held within the `bounds`). Calls `on_change` if it
    /// changes.
    pub fn set_time(&self, time: Time) {
        let time = self.clamp(time);
        if self.0.time.replace(Some(time)) != Some(time) {
            run_callback(&self.0.on_change, |f| f(self, time));
        }
    }

    /// Back to empty. Does not call `on_change`.
    pub fn clear(&self) {
        self.0.time.set(None);
        self.0.typed.borrow_mut().clear();
    }

    /// What to do when the time changes. Gets this picker and the time.
    pub fn on_change(&self, f: impl FnMut(&TimePicker, Time) + 'static) {
        *self.0.on_change.borrow_mut() = Some(Box::new(f));
    }

    /// What the field shows, e.g. `"07:30"` or `"7:30 AM"`; `None` while
    /// empty.
    pub fn text(&self) -> Option<String> {
        let time = self.0.time.get()?;
        Some(self.segments().iter().fold(String::new(), |mut s, &seg| {
            s.push_str(self.separator_before(seg));
            s.push_str(&self.segment_text(seg, Some(time)));
            s
        }))
    }

    fn clamp(&self, time: Time) -> Time {
        match (self.0.min.get(), self.0.max.get()) {
            (Some(min), _) if time < min => min,
            (_, Some(max)) if time > max => max,
            _ => time,
        }
    }

    fn segments(&self) -> Vec<Segment> {
        let mut segs = vec![Segment::Hour, Segment::Minute];
        if self.0.seconds.get() {
            segs.push(Segment::Second);
        }
        if self.0.twelve_hour.get() {
            segs.push(Segment::Period);
        }
        segs
    }

    fn active(&self) -> Segment {
        let segs = self.segments();
        segs[self.0.active.get().min(segs.len() - 1)]
    }

    fn separator_before(&self, seg: Segment) -> &'static str {
        match seg {
            Segment::Hour => "",
            Segment::Minute | Segment::Second => ":",
            Segment::Period => " ",
        }
    }

    fn segment_text(&self, seg: Segment, time: Option<Time>) -> String {
        let Some(t) = time else {
            return "--".into();
        };
        match seg {
            Segment::Hour if self.0.twelve_hour.get() => t.format("%I"),
            Segment::Hour => t.format("%H"),
            Segment::Minute => t.format("%M"),
            Segment::Second => t.format("%S"),
            Segment::Period => t.format("%p"),
        }
    }

    /// Move to the part `n` to the right (left if negative), staying in
    /// the field.
    fn move_active(&self, n: i32) {
        let last = self.segments().len() as i32 - 1;
        self.0.active.set((self.0.active.get() as i32 + n).clamp(0, last) as usize);
        self.0.typed.borrow_mut().clear();
    }

    /// Up (`dir` 1) or down (-1) on `seg`: wraps within the part, without
    /// carrying into the next.
    fn step(&self, seg: Segment, dir: i32) {
        let Some(t) = self.0.time.get() else {
            // Empty: the first press fills in midnight (or the earliest).
            self.set_time(self.0.min.get().unwrap_or_default());
            return;
        };
        let wrap = |v: u32, n: i32, m: u32| (v as i32 + n).rem_euclid(m as i32) as u32;
        let next = match seg {
            Segment::Hour => Time { hour: wrap(t.hour, dir, 24), ..t },
            Segment::Minute => {
                let step = self.0.minute_step.get();
                // Snap to the step first, then move by it.
                let snapped = t.minute / step * step;
                let minute =
                    if dir < 0 && snapped != t.minute { snapped } else { wrap(snapped, dir * step as i32, 60) };
                Time { minute, ..t }
            }
            Segment::Second => Time { second: wrap(t.second, dir, 60), ..t },
            Segment::Period => Time { hour: (t.hour + 12) % 24, ..t },
        };
        self.set_time(next);
    }

    /// A digit typed into the active part.
    fn type_digit(&self, digit: u32) {
        let seg = self.active();
        if seg == Segment::Period {
            return;
        }
        let t = self.0.time.get().unwrap_or_default();
        let typed = {
            let mut typed = self.0.typed.borrow_mut();
            typed.push(char::from_digit(digit, 10).unwrap_or('0'));
            typed.clone()
        };
        let value: u32 = typed.parse().unwrap_or(0);
        let twelve = self.0.twelve_hour.get();
        let max = match seg {
            Segment::Hour if twelve => 12,
            Segment::Hour => 23,
            _ => 59,
        };
        let value = value.min(max);
        let next = match seg {
            Segment::Hour if twelve => {
                let h = if value == 0 { 12 } else { value };
                Time { hour: h % 12 + if t.is_am() { 0 } else { 12 }, ..t }
            }
            Segment::Hour => Time { hour: value, ..t },
            Segment::Minute => Time { minute: value, ..t },
            _ => Time { second: value, ..t },
        };
        self.set_time(next);
        // Full (two digits, or no second digit could follow): move on.
        if typed.len() >= 2 || value * 10 > max {
            self.move_active(1);
        }
    }

    fn set_period(&self, pm: bool) {
        let t = self.0.time.get().unwrap_or_default();
        if t.is_am() == pm {
            self.set_time(Time { hour: (t.hour + 12) % 24, ..t });
        }
    }

    /// The part at `p`, as its index.
    fn segment_at(&self, p: Point) -> Option<usize> {
        self.0.rects.borrow().iter().position(|r| r.contains(p))
    }
}

impl Widget for TimePicker {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let mut node = AccessNode::new(AccessRole::TimeField).value(self.text().unwrap_or_default()).editable();
        let time = self.0.time.get();
        let focused = self.has_focus();
        for (i, (seg, rect)) in self.segments().into_iter().zip(self.0.rects.borrow().iter()).enumerate() {
            let t = time.unwrap_or_default();
            let (name, now, min, max) = match seg {
                Segment::Hour if self.0.twelve_hour.get() => ("Hour", t.hour12(), 1, 12),
                Segment::Hour => ("Hour", t.hour, 0, 23),
                Segment::Minute => ("Minute", t.minute, 0, 59),
                Segment::Second => ("Second", t.second, 0, 59),
                Segment::Period => ("AM/PM", u32::from(!t.is_am()), 0, 1),
            };
            let part = AccessNode::new(AccessRole::SpinButton)
                .name(name)
                .value(if time.is_some() { self.segment_text(seg, time) } else { String::new() })
                .range(f64::from(now), f64::from(min), f64::from(max))
                .step(if seg == Segment::Minute { f64::from(self.0.minute_step.get()) } else { 1.0 })
                .rect(*rect)
                .active(focused && i == self.0.active.get())
                .adjustable()
                .clickable();
            node.push_part(i as u64, part);
        }
        Some(node)
    }

    fn access_action(&self, part: Option<u64>, action: &AccessAction) -> bool {
        let Some(i) = part.map(|p| p as usize) else {
            let AccessAction::SetText(text) = action else { return false };
            let Some(time) = Time::parse(text) else { return false };
            self.set_time(time);
            return true;
        };
        let Some(seg) = self.segments().get(i).copied() else { return false };
        match action {
            AccessAction::Increment => self.step(seg, 1),
            AccessAction::Decrement => self.step(seg, -1),
            AccessAction::SetNumber(to) => {
                let t = self.0.time.get().unwrap_or_default();
                let to = to.round().clamp(0.0, 59.0) as u32;
                self.set_time(match seg {
                    Segment::Hour if self.0.twelve_hour.get() => {
                        Time { hour: to.min(12) % 12 + if t.is_am() { 0 } else { 12 }, ..t }
                    }
                    Segment::Hour => Time { hour: to.min(23), ..t },
                    Segment::Minute => Time { minute: to, ..t },
                    Segment::Second => Time { second: to, ..t },
                    Segment::Period => return self.key(&Key::Text(if to == 0 { "a" } else { "p" }.into())),
                });
            }
            AccessAction::Focus => {
                self.0.active.set(i);
                self.0.typed.borrow_mut().clear();
                self.focus();
            }
            _ => return false,
        }
        true
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let t = theme::current();
        let line = text.line_height(t.font_size);
        let mut x = origin.x + PAD_X;
        let mut rects = Vec::new();
        for seg in self.segments() {
            x += text.measure(self.separator_before(seg), t.font_size).w;
            let w = text.measure(if seg == Segment::Period { "PM" } else { "88" }, t.font_size).w + 2.0 * SEG_PAD;
            rects.push(Rect::new(Point::new(x - SEG_PAD, origin.y + PAD_Y - 2.0), Size::new(w, line + 4.0)));
            x += w - 2.0 * SEG_PAD;
        }
        let width = x - origin.x + 2.0 * PAD_X + ICON;
        let size = constraints.constrain(Size::new(width, line + 2.0 * PAD_Y));
        // Center the parts vertically if the field is taller.
        let dy = (size.h - (line + 2.0 * PAD_Y)) / 2.0;
        *self.0.rects.borrow_mut() =
            rects.into_iter().map(|r| Rect::new(Point::new(r.x, r.y + dy), Size::new(r.w, r.h))).collect();
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let rect = self.rect();
        let hover = input.mouse.is_some_and(|p| rect.contains(p));
        let focused = self.has_focus();
        let (edge, width) = if focused {
            (t.accent, 1.5)
        } else if hover {
            (t.hover, 1.0)
        } else {
            (t.border, 1.0)
        };
        canvas.fill_rounded_rect(rect, t.radius, edge);
        canvas.fill_rounded_rect(rect.inset(width), t.radius - width, t.surface);

        let time = self.0.time.get();
        let text = canvas.text();
        let h = text.line_height(t.font_size);
        let rects = self.0.rects.borrow().clone();
        let active = self.0.active.get();
        let hovered = input.mouse.and_then(|p| self.segment_at(p));
        for (i, (seg, area)) in self.segments().into_iter().zip(rects).enumerate() {
            let sep = self.separator_before(seg);
            let y = area.y + (area.h - h) / 2.0;
            if !sep.trim().is_empty() {
                let w = text.measure(sep, t.font_size).w;
                canvas.draw_text(sep, Point::new(area.x + SEG_PAD - w, y), t.font_size, t.text_dim);
            }
            let is_active = focused && i == active;
            if is_active {
                canvas.fill_rounded_rect(area, t.radius.min(4.0), t.accent);
            } else if hovered == Some(i) {
                canvas.fill_rounded_rect(area, t.radius.min(4.0), t.button_hover);
            }
            let label = self.segment_text(seg, time);
            let w = text.measure(&label, t.font_size).w;
            let color = if is_active {
                t.on_accent
            } else if time.is_none() {
                t.text_dim
            } else {
                t.text
            };
            canvas.draw_text(&label, Point::new(area.x + (area.w - w) / 2.0, y), t.font_size, color);
        }

        // A clock: a ring with two hands.
        let icon = Rect::new(
            Point::new(rect.x + rect.w - PAD_X - ICON, rect.y + (rect.h - ICON) / 2.0),
            Size::new(ICON, ICON),
        );
        let c = Point::new(icon.x + ICON / 2.0, icon.y + ICON / 2.0);
        let (outer, inner) = (ICON / 2.0, ICON / 2.0 - 1.4);
        canvas.fill_arc(Arc { inner, ..Arc::ring(c, outer / 2.0, outer) }, t.text_dim);
        // The hands show the time set (or ten past ten).
        let (hours, minutes) =
            time.map_or((10.0, 10.0), |t| (t.hour as f32 % 12.0 + t.minute as f32 / 60.0, t.minute as f32));
        for (turns, len) in [(hours / 12.0, ICON * 0.24), (minutes / 60.0, ICON * 0.34)] {
            let a = turns * TAU;
            let end = Point::new(c.x + a.sin() * len, c.y - a.cos() * len);
            canvas.stroke_line(c, end, 1.3, t.text_dim);
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let rect = self.rect();
        if !(rect.contains(press) && rect.contains(release)) {
            return;
        }
        let this = self.clone();
        let seg = self.segment_at(press);
        out.push(Box::new(move || {
            this.focus();
            if let Some(i) = seg {
                this.0.active.set(i);
                this.0.typed.borrow_mut().clear();
            }
        }));
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        if !self.rect().contains(at) || delta == 0.0 {
            return false;
        }
        let segs = self.segments();
        let seg = self.segment_at(at).map_or_else(|| self.active(), |i| segs[i]);
        self.step(seg, if delta > 0.0 { 1 } else { -1 });
        true
    }

    fn focusable(&self) -> bool {
        true
    }

    fn key(&self, key: &Key) -> bool {
        match key {
            Key::Left => self.move_active(-1),
            Key::Right => self.move_active(1),
            Key::Home => self.move_active(-9),
            Key::End => self.move_active(9),
            Key::Up => self.step(self.active(), 1),
            Key::Down => self.step(self.active(), -1),
            Key::Backspace | Key::Delete => self.0.typed.borrow_mut().clear(),
            Key::Text(s) => {
                for c in s.chars() {
                    match c.to_ascii_lowercase() {
                        d if d.is_ascii_digit() => self.type_digit(d.to_digit(10).unwrap_or(0)),
                        'a' if self.0.twelve_hour.get() => self.set_period(false),
                        'p' if self.0.twelve_hour.get() => self.set_period(true),
                        ':' | '.' | ' ' => self.move_active(1),
                        _ => return false,
                    }
                }
            }
            _ => return false,
        }
        true
    }

    fn blur(&self) {
        self.0.typed.borrow_mut().clear();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    fn hm(h: u32, m: u32) -> Time {
        Time::hm(h, m).unwrap()
    }

    #[test]
    fn time_math_and_text() {
        assert_eq!(Time::new(24, 0, 0), None);
        assert_eq!(hm(23, 50).add_minutes(15), hm(0, 5));
        assert_eq!(hm(0, 5).add_minutes(-10), hm(23, 55));
        assert_eq!(Time::from_seconds(3_725), Time::new(1, 2, 5).unwrap());
        let t = Time::new(14, 5, 9).unwrap();
        assert_eq!(t.format("%H:%M:%S"), "14:05:09");
        assert_eq!(t.format("%-I:%M %p"), "2:05 PM");
        assert_eq!(hm(0, 30).format("%I:%M%P"), "12:30am");
        assert_eq!(t.to_string(), "14:05:09");
    }

    #[test]
    fn parses_times() {
        assert_eq!(Time::parse("14:30"), Some(hm(14, 30)));
        assert_eq!(Time::parse("14.30.15"), Time::new(14, 30, 15));
        assert_eq!(Time::parse("2:30 pm"), Some(hm(14, 30)));
        assert_eq!(Time::parse("12am"), Some(hm(0, 0)));
        assert_eq!(Time::parse("12 PM"), Some(hm(12, 0)));
        assert_eq!(Time::parse("2p"), Some(hm(14, 0)));
        assert_eq!(Time::parse("1430"), Some(hm(14, 30)));
        assert_eq!(Time::parse("930"), Some(hm(9, 30)));
        assert_eq!(Time::parse("9"), Some(hm(9, 0)));
        assert_eq!(Time::parse("13pm"), None);
        assert_eq!(Time::parse("25:00"), None);
        assert_eq!(Time::parse("ten"), None);
    }

    #[test]
    fn keys_change_the_active_part() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let picker = TimePicker::new().time(hm(23, 58)).minute_step(5);
        let s = seen.clone();
        picker.on_change(move |_, t| s.borrow_mut().push(t));
        picker.key(&Key::Up); // hour wraps, no carry
        assert_eq!(picker.get_time(), Some(hm(0, 58)));
        picker.key(&Key::Right);
        picker.key(&Key::Up); // snaps to 55, then +5 wraps to 00
        assert_eq!(picker.get_time(), Some(hm(0, 0)));
        picker.key(&Key::Down);
        assert_eq!(picker.get_time(), Some(hm(0, 55)));
        picker.key(&Key::Left);
        picker.key(&Key::Text("0".into()));
        picker.key(&Key::Text("7".into())); // "07", then on to minutes
        picker.key(&Key::Text("3".into()));
        picker.key(&Key::Text("0".into()));
        assert_eq!(picker.get_time(), Some(hm(7, 30)));
        assert_eq!(picker.text().as_deref(), Some("07:30"));
        assert_eq!(seen.borrow().len(), 6);
    }

    #[test]
    fn twelve_hour_clock() {
        let picker = TimePicker::new().twelve_hour(true).time(hm(9, 15));
        assert_eq!(picker.text().as_deref(), Some("09:15 AM"));
        picker.key(&Key::Text("p".into()));
        assert_eq!(picker.get_time(), Some(hm(21, 15)));
        picker.key(&Key::Text("3".into())); // 2 can't follow 3: straight on
        assert_eq!(picker.get_time(), Some(hm(15, 15)));
        assert_eq!(picker.active(), Segment::Minute);
        picker.key(&Key::End);
        picker.key(&Key::Up);
        assert_eq!(picker.get_time(), Some(hm(3, 15)));
        let bounded = TimePicker::new().bounds(hm(9, 0), hm(17, 0)).time(hm(8, 0));
        assert_eq!(bounded.get_time(), Some(hm(9, 0)));
        bounded.key(&Key::Down);
        assert_eq!(bounded.get_time(), Some(hm(9, 0)));
    }
}
