use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::{Arc, Canvas};
use crate::render::text::Text;
use crate::ui::access::{AccessAction, AccessNode, AccessRole};
use crate::ui::modifiers;
use crate::ui::theme;
use crate::ui::widget::{on_drag_release, Constraints, DragFn, Input, Key, Widget, WidgetBase};
use crate::ui::widgets::Axis;

/// Default length along the slider's direction.
const LENGTH: f32 = 200.0;
/// Size across the slider's direction: room for the thumb.
const THICKNESS: f32 = 20.0;
const TRACK: f32 = 4.0;
const THUMB: f32 = 16.0;
/// Width of the focus ring around the thumb.
const RING: f32 = 2.0;
/// Space between the track and mark labels or the value bubble.
const PAD: f32 = 4.0;
/// Length of a tick mark, and its gap from the track.
const TICK: f32 = 4.0;
/// Most step ticks drawn; more than this would just blur together.
const MAX_TICKS: f64 = 100.0;
/// Room around the text inside the value bubble.
const BUBBLE_PAD: Size = Size { w: 6.0, h: 2.0 };
/// How faint a disabled slider is.
const DISABLED: f32 = 0.45;

type ChangeFn = Box<dyn FnMut(&Slider, f64)>;
type RangeChangeFn = Box<dyn FnMut(&RangeSlider, f64, f64)>;
type FormatFn = Box<dyn Fn(f64) -> String>;

/// When a slider shows its value in a bubble next to the thumb.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThumbLabel {
    /// No bubble (the default).
    #[default]
    Never,
    /// While the thumb is dragged or the slider has focus.
    Active,
    /// All the time.
    Always,
}

/// Picks a number between `min` and `max` by dragging a thumb along a track.
///
/// ```ignore
/// let volume = Slider::new(0.0, 100.0).step(5.0).value(50.0);
/// volume.on_change(|_, v| println!("volume: {v}"));
/// ```
///
/// Press anywhere on the track to jump there and keep dragging. While it
/// has focus (after a press), the arrow keys move it one step, PageUp and
/// PageDown (or Shift with an arrow) a page, Home and End to the ends.
/// `.vertical()` stands it up, with `max` at the top.
///
/// Marks label points on the track (`.marks(..)`), `.ticks(true)` shows
/// every step, and `.thumb_label(ThumbLabel::Active)` shows the value in a
/// bubble, formatted with `.format(..)`. For a low and a high end, see
/// `RangeSlider`.
///
/// Cloning gives another handle to the same slider, not a copy.
#[derive(Clone)]
pub struct Slider(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    min: Cell<f64>,
    max: Cell<f64>,
    /// 0 = continuous.
    step: Cell<f64>,
    /// 0 = a tenth of the range.
    page: Cell<f64>,
    /// The value, or the high end of a range.
    value: Cell<f64>,
    /// The low end, for a `RangeSlider`.
    low: Cell<Option<f64>>,
    /// Smallest distance a range's ends keep.
    min_gap: Cell<f64>,
    /// The thumb keys move: 0 = low end, 1 = the value or high end.
    active: Cell<usize>,
    vertical: Cell<bool>,
    length: Cell<f32>,
    dragging: Cell<bool>,
    enabled: Cell<bool>,
    marks: RefCell<Vec<(f64, String)>>,
    ticks: Cell<bool>,
    snap_to_marks: Cell<bool>,
    thumb_label: Cell<ThumbLabel>,
    format: RefCell<Option<FormatFn>>,
    color: Cell<Option<Color>>,
    /// Room before the track across its direction (for the value bubble),
    /// worked out in `layout`.
    before: Cell<f32>,
    on_change: RefCell<Option<ChangeFn>>,
    on_change_end: RefCell<Option<ChangeFn>>,
    on_range_change: RefCell<Option<RangeChangeFn>>,
    on_range_change_end: RefCell<Option<RangeChangeFn>>,
}

/// Run the handler in `slot`, taken out while it runs so it may replace
/// itself.
fn call<F: ?Sized>(slot: &RefCell<Option<Box<F>>>, run: impl FnOnce(&mut F)) {
    let Some(mut f) = slot.borrow_mut().take() else {
        return;
    };
    run(&mut f);
    let mut slot = slot.borrow_mut();
    if slot.is_none() {
        *slot = Some(f);
    }
}

/// `v` with at most two decimals and no trailing zeros: 5, 2.5, 0.33.
fn plain(v: f64) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}

fn mark_font() -> f32 {
    theme::current().font_size * 0.8
}

impl Slider {
    /// A slider from `min` to `max` (swapped if given the wrong way round),
    /// starting at `min`, with no step.
    pub fn new(min: f64, max: f64) -> Self {
        let (min, max) = if min <= max { (min, max) } else { (max, min) };
        Slider(Rc::new(Inner {
            base: WidgetBase::default(),
            min: Cell::new(min),
            max: Cell::new(max),
            step: Cell::new(0.0),
            page: Cell::new(0.0),
            value: Cell::new(min),
            low: Cell::new(None),
            min_gap: Cell::new(0.0),
            active: Cell::new(1),
            vertical: Cell::new(false),
            length: Cell::new(LENGTH),
            dragging: Cell::new(false),
            enabled: Cell::new(true),
            marks: RefCell::new(Vec::new()),
            ticks: Cell::new(false),
            snap_to_marks: Cell::new(false),
            thumb_label: Cell::new(ThumbLabel::Never),
            format: RefCell::new(None),
            color: Cell::new(None),
            before: Cell::new(0.0),
            on_change: RefCell::new(None),
            on_change_end: RefCell::new(None),
            on_range_change: RefCell::new(None),
            on_range_change_end: RefCell::new(None),
        }))
    }

    /// Only allow `min + n * step` (and `max`). 0 (the default) allows any
    /// value; arrow keys then move 1/100 of the range.
    pub fn step(self, step: f64) -> Self {
        self.0.step.set(if step.is_finite() { step.max(0.0) } else { 0.0 });
        self.resnap();
        self
    }

    /// How far PageUp and PageDown (or Shift with an arrow) move. Default:
    /// a tenth of the range.
    pub fn page_step(self, page: f64) -> Self {
        self.0.page.set(if page.is_finite() { page.max(0.0) } else { 0.0 });
        self
    }

    /// Start at `value`, without calling `on_change`.
    pub fn value(self, value: f64) -> Self {
        if value.is_finite() {
            self.0.value.set(self.snap(value));
        }
        self
    }

    /// Stand upright: `min` at the bottom, `max` at the top.
    pub fn vertical(self) -> Self {
        self.0.vertical.set(true);
        self
    }

    /// Length of the track in logical pixels (default 200): width, or
    /// height when vertical.
    pub fn length(self, length: f32) -> Self {
        self.0.length.set(length.max(THUMB));
        self
    }

    /// Labelled points along the track, e.g. `[(0.0, "Low"), (100.0, "High")]`.
    /// Each gets a tick; an empty label gives just the tick.
    pub fn marks<S: Into<String>>(self, marks: impl IntoIterator<Item = (f64, S)>) -> Self {
        self.set_marks(marks);
        self
    }

    /// Show a tick at every step (when there are at most 100 of them).
    pub fn ticks(self, on: bool) -> Self {
        self.0.ticks.set(on);
        self
    }

    /// Only allow the values of the marks: dragging jumps between them and
    /// the arrow keys go to the next one.
    pub fn snap_to_marks(self, on: bool) -> Self {
        self.0.snap_to_marks.set(on);
        self.resnap();
        self
    }

    /// When to show the value in a bubble over the thumb (left of it when
    /// vertical).
    pub fn thumb_label(self, when: ThumbLabel) -> Self {
        self.0.thumb_label.set(when);
        self
    }

    /// How values are written in the bubble, e.g. `|v| format!("{v:.0}%")`.
    /// Default: up to two decimals.
    pub fn format(self, f: impl Fn(f64) -> String + 'static) -> Self {
        *self.0.format.borrow_mut() = Some(Box::new(f));
        self
    }

    /// Fill and thumb color, instead of the theme's accent.
    pub fn color(self, color: Color) -> Self {
        self.0.color.set(Some(color));
        self
    }

    /// Start enabled (the default) or disabled: faded, ignoring the pointer
    /// and keys, and skipped by Tab.
    pub fn enabled(self, on: bool) -> Self {
        self.0.enabled.set(on);
        self
    }

    pub fn get(&self) -> f64 {
        self.0.value.get()
    }

    pub fn min(&self) -> f64 {
        self.0.min.get()
    }

    pub fn max(&self) -> f64 {
        self.0.max.get()
    }

    pub fn is_enabled(&self) -> bool {
        self.0.enabled.get()
    }

    pub fn set_enabled(&self, on: bool) {
        self.0.enabled.set(on);
        if !on {
            self.0.dragging.set(false);
        }
    }

    /// The value written the way the bubble shows it.
    pub fn format_value(&self, v: f64) -> String {
        match &*self.0.format.borrow() {
            Some(f) => f(v),
            None => plain(v),
        }
    }

    /// Replace the marks (see `.marks`).
    pub fn set_marks<S: Into<String>>(&self, marks: impl IntoIterator<Item = (f64, S)>) {
        let mut marks: Vec<(f64, String)> =
            marks.into_iter().filter(|(v, _)| v.is_finite()).map(|(v, s)| (v, s.into())).collect();
        marks.sort_by(|a, b| a.0.total_cmp(&b.0));
        *self.0.marks.borrow_mut() = marks;
        self.resnap();
    }

    /// Move to `value` (clamped and snapped to the step). Calls `on_change`
    /// if the value actually changes.
    pub fn set_value(&self, value: f64) {
        if self.set_thumb(1, value) {
            self.fire(false);
        }
    }

    /// Change the range; the value is clamped into it (without `on_change`).
    pub fn set_range(&self, min: f64, max: f64) {
        let (min, max) = if min <= max { (min, max) } else { (max, min) };
        self.0.min.set(min);
        self.0.max.set(max);
        self.resnap();
    }

    /// What to do when the user (or `set_value`) changes the value. Gets
    /// this slider and the new value. Called on every move of a drag.
    pub fn on_change(&self, f: impl FnMut(&Slider, f64) + 'static) {
        *self.0.on_change.borrow_mut() = Some(Box::new(f));
    }

    /// What to do once the user is done changing the value: on release
    /// after a drag, and after each key press. Good for expensive work
    /// that should not run on every move.
    pub fn on_change_end(&self, f: impl FnMut(&Slider, f64) + 'static) {
        *self.0.on_change_end.borrow_mut() = Some(Box::new(f));
    }

    fn fire(&self, end: bool) {
        let i = &self.0;
        let high = self.get();
        if let Some(low) = i.low.get() {
            let range = RangeSlider(self.clone());
            let slot = if end { &i.on_range_change_end } else { &i.on_range_change };
            call(slot, |f| f(&range, low, high));
        } else {
            let slot = if end { &i.on_change_end } else { &i.on_change };
            call(slot, |f| f(self, high));
        }
    }

    /// Snap the current value(s) again after a setting changed.
    fn resnap(&self) {
        self.0.value.set(self.snap(self.get()));
        if let Some(low) = self.0.low.get() {
            let low = self.snap(low).min(self.get());
            self.0.low.set(Some(low));
        }
    }

    /// Clamp into the range and round to the nearest step (or mark).
    fn snap(&self, value: f64) -> f64 {
        let (min, max, step) = (self.min(), self.max(), self.0.step.get());
        if !value.is_finite() {
            return self.get().clamp(min, max);
        }
        let value = value.clamp(min, max);
        if self.0.snap_to_marks.get() {
            let marks = self.0.marks.borrow();
            let nearest = marks
                .iter()
                .map(|m| m.0.clamp(min, max))
                .min_by(|a, b| (a - value).abs().total_cmp(&(b - value).abs()));
            if let Some(v) = nearest {
                return v;
            }
        }
        let mut v = value;
        if step > 0.0 {
            v = min + ((v - min) / step).round() * step;
            // Keep max reachable even when the range is not a whole number of steps.
            if v > max || max - value < (v - value).abs() {
                v = max;
            }
        }
        v.clamp(min, max)
    }

    /// The value of thumb `i` (0 = low end, 1 = value or high end).
    fn thumb_value(&self, i: usize) -> f64 {
        match (i, self.0.low.get()) {
            (0, Some(low)) => low,
            _ => self.get(),
        }
    }

    /// Move thumb `i` to `value`, snapped and kept on its side of the other
    /// thumb. Returns whether it moved.
    fn set_thumb(&self, i: usize, value: f64) -> bool {
        if !value.is_finite() {
            return false;
        }
        let mut v = self.snap(value);
        let Some(low) = self.0.low.get() else {
            if v == self.get() {
                return false;
            }
            self.0.value.set(v);
            return true;
        };
        let (gap, high) = (self.0.min_gap.get(), self.get());
        if i == 0 {
            v = v.min(high - gap).max(self.min());
            if v == low {
                return false;
            }
            self.0.low.set(Some(v));
        } else {
            v = v.max(low + gap).min(self.max());
            if v == high {
                return false;
            }
            self.0.value.set(v);
        }
        true
    }

    /// One arrow-key move.
    fn key_step(&self) -> f64 {
        let step = self.0.step.get();
        if step > 0.0 {
            step
        } else {
            (self.max() - self.min()) / 100.0
        }
    }

    /// One PageUp/PageDown move: at least a step.
    fn page_size(&self) -> f64 {
        let page = self.0.page.get();
        let page = if page > 0.0 { page } else { (self.max() - self.min()) / 10.0 };
        page.max(self.0.step.get())
    }

    /// The mark after `v` (or before it, going `down`), if any.
    fn next_mark(&self, v: f64, down: bool) -> Option<f64> {
        let marks = self.0.marks.borrow();
        let mut values = marks.iter().map(|m| m.0);
        if down {
            values.rfind(|&m| m < v)
        } else {
            values.find(|&m| m > v)
        }
    }

    /// 0..=1: how far along the range `v` is.
    fn fraction(&self, v: f64) -> f32 {
        let range = self.max() - self.min();
        if range <= 0.0 {
            0.0
        } else {
            ((v - self.min()) / range).clamp(0.0, 1.0) as f32
        }
    }

    /// The strip the track and thumbs are drawn in: all of the rect, less
    /// the room for the value bubble and mark labels.
    fn track_area(&self) -> Rect {
        let r = self.rect();
        let before = self.0.before.get();
        let extras = before > 0.0 || self.has_labels();
        if self.0.vertical.get() {
            let w = if extras { THICKNESS } else { (r.w - before).max(0.0) };
            Rect::new(Point::new(r.x + before, r.y), Size::new(w, r.h))
        } else {
            let h = if extras { THICKNESS } else { (r.h - before).max(0.0) };
            Rect::new(Point::new(r.x, r.y + before), Size::new(r.w, h))
        }
    }

    fn has_labels(&self) -> bool {
        self.0.marks.borrow().iter().any(|m| !m.1.is_empty())
    }

    /// The part of the track the thumb's center travels along: (start, length).
    fn travel(&self) -> (f32, f32) {
        let r = self.track_area();
        if self.0.vertical.get() {
            (r.y + r.h - THUMB / 2.0, -(r.h - THUMB).max(0.0))
        } else {
            (r.x + THUMB / 2.0, (r.w - THUMB).max(0.0))
        }
    }

    /// Where along the track `v` is (x, or y when vertical).
    fn along(&self, v: f64) -> f32 {
        let (start, len) = self.travel();
        start + len * self.fraction(v)
    }

    /// The value under the pointer at `p`.
    fn value_at(&self, p: Point) -> f64 {
        let (start, len) = self.travel();
        let pos = if self.0.vertical.get() { p.y } else { p.x };
        let t = if len == 0.0 { 0.0 } else { ((pos - start) / len).clamp(0.0, 1.0) };
        self.min() + (self.max() - self.min()) * t as f64
    }

    /// Which thumb a press at value `v` should grab.
    fn pick_thumb(&self, v: f64) -> usize {
        let Some(low) = self.0.low.get() else { return 1 };
        let high = self.get();
        if v <= low {
            0
        } else if v >= high {
            1
        } else if v - low < high - v {
            0
        } else {
            1
        }
    }

    fn thumb_center(&self, v: f64) -> Point {
        let r = self.track_area();
        let along = self.along(v);
        if self.0.vertical.get() {
            Point::new(r.x + r.w / 2.0, along)
        } else {
            Point::new(along, r.y + r.h / 2.0)
        }
    }

    /// Size of the value bubble holding `s`.
    fn bubble_size(text: &Text, s: &str) -> Size {
        let m = text.measure(s, mark_font());
        Size::new(m.w + 2.0 * BUBBLE_PAD.w, m.h + 2.0 * BUBBLE_PAD.h)
    }

    /// The values the thumbs are at: just one, or low and high.
    fn thumbs(&self) -> Vec<(usize, f64)> {
        match self.0.low.get() {
            Some(low) => vec![(0, low), (1, self.get())],
            None => vec![(1, self.get())],
        }
    }

    /// Values to draw ticks at: every step (if asked and not too many),
    /// and every mark.
    fn tick_values(&self) -> Vec<f64> {
        let (min, max, step) = (self.min(), self.max(), self.0.step.get());
        let mut out: Vec<f64> = self.0.marks.borrow().iter().map(|m| m.0).collect();
        if self.0.ticks.get() && step > 0.0 && (max - min) / step <= MAX_TICKS {
            let n = ((max - min) / step).floor() as usize;
            out.extend((0..=n).map(|k| min + k as f64 * step));
            out.push(max);
        }
        out.retain(|v| (min..=max).contains(v));
        out
    }

    fn paint_slider(&self, canvas: &mut Canvas, input: &Input) {
        let theme = theme::current();
        let r = self.rect();
        let area = self.track_area();
        let vertical = self.0.vertical.get();
        let accent = self.0.color.get().unwrap_or(theme.accent);
        let thumbs = self.thumbs();

        // Track, and the filled part between the ends (or from min up to the thumb).
        let from = match self.0.low.get() {
            Some(low) => self.along(low),
            None if vertical => area.y + area.h - THUMB / 2.0 + TRACK / 2.0,
            None => area.x + THUMB / 2.0 - TRACK / 2.0,
        };
        let to = self.along(self.get());
        let (a, b) = (from.min(to), from.max(to));
        let (track, filled) = if vertical {
            let x = area.x + (area.w - TRACK) / 2.0;
            let top = area.y + THUMB / 2.0 - TRACK / 2.0;
            let bottom = area.y + area.h - THUMB / 2.0 + TRACK / 2.0;
            (
                Rect::new(Point::new(x, top), Size::new(TRACK, (bottom - top).max(0.0))),
                Rect::new(Point::new(x, a), Size::new(TRACK, b - a)),
            )
        } else {
            let y = area.y + (area.h - TRACK) / 2.0;
            let left = area.x + THUMB / 2.0 - TRACK / 2.0;
            let right = area.x + area.w - THUMB / 2.0 + TRACK / 2.0;
            (
                Rect::new(Point::new(left, y), Size::new((right - left).max(0.0), TRACK)),
                Rect::new(Point::new(a, y), Size::new(b - a, TRACK)),
            )
        };
        canvas.fill_rounded_rect(track, TRACK / 2.0, theme.border);
        canvas.fill_rounded_rect(filled, TRACK / 2.0, accent);

        // Ticks just below (or right of) the track.
        for v in self.tick_values() {
            let at = self.along(v);
            let tick = if vertical {
                Rect::new(Point::new(track.x + TRACK + TICK / 2.0, at - 1.0), Size::new(TICK, 2.0))
            } else {
                Rect::new(Point::new(at - 1.0, track.y + TRACK + TICK / 2.0), Size::new(2.0, TICK))
            };
            canvas.fill_rect(tick, theme.text_dim);
        }

        // Mark labels past the ticks, kept inside the rect.
        let font = mark_font();
        for (v, label) in self.0.marks.borrow().iter() {
            if label.is_empty() || !(self.min()..=self.max()).contains(v) {
                continue;
            }
            let m = canvas.text().measure(label, font);
            let at = self.along(*v);
            let pos = if vertical {
                let y = (at - m.h / 2.0).clamp(r.y, (r.y + r.h - m.h).max(r.y));
                Point::new(area.x + area.w + PAD, y)
            } else {
                let x = (at - m.w / 2.0).clamp(r.x, (r.x + r.w - m.w).max(r.x));
                Point::new(x, area.y + area.h + PAD)
            };
            canvas.draw_text(label, pos, font, theme.text_dim);
        }

        // Thumbs.
        let hover = self.is_enabled() && input.mouse.is_some_and(|p| r.contains(p));
        if input.pressed_at.is_none() {
            self.0.dragging.set(false);
        }
        let focused = self.has_focus();
        let custom = self.0.color.get().is_some();
        for &(i, v) in &thumbs {
            let c = self.thumb_center(v);
            let active = i == self.0.active.get();
            let color = if custom {
                accent
            } else if self.0.dragging.get() && active {
                theme.accent_pressed
            } else if hover {
                theme.accent_hover
            } else {
                theme.accent
            };
            if focused && active {
                // A ring just outside the thumb.
                let outer = THUMB / 2.0 + RING * 2.0;
                let inner = THUMB / 2.0 + RING;
                canvas.fill_arc(Arc { inner, ..Arc::ring(c, outer / 2.0, outer) }, accent);
            }
            let thumb = Rect::new(Point::new(c.x - THUMB / 2.0, c.y - THUMB / 2.0), Size::new(THUMB, THUMB));
            canvas.fill_rounded_rect(thumb, THUMB / 2.0, color);
            canvas.fill_rounded_rect(thumb.inset(THUMB * 0.3), THUMB * 0.2, theme.on_accent);
        }

        // Value bubbles, last so they sit on top.
        let label = self.0.thumb_label.get();
        for &(i, v) in &thumbs {
            let active = i == self.0.active.get() && (self.0.dragging.get() || focused);
            let show = match label {
                ThumbLabel::Never => false,
                ThumbLabel::Active => active,
                ThumbLabel::Always => true,
            };
            if !show {
                continue;
            }
            let text = self.format_value(v);
            let size = Self::bubble_size(canvas.text(), &text);
            let c = self.thumb_center(v);
            let origin = if vertical {
                let y = (c.y - size.h / 2.0).clamp(r.y, (r.y + r.h - size.h).max(r.y));
                Point::new(area.x - PAD - size.w, y)
            } else {
                let x = (c.x - size.w / 2.0).clamp(r.x, (r.x + r.w - size.w).max(r.x));
                Point::new(x, area.y - PAD - size.h)
            };
            let bubble = Rect::new(origin, size);
            canvas.fill_rounded_rect(bubble, theme.radius.min(size.h / 2.0), accent);
            let pos = Point::new(origin.x + BUBBLE_PAD.w, origin.y + BUBBLE_PAD.h);
            canvas.draw_text(&text, pos, mark_font(), theme.on_accent);
        }
    }
}

impl Widget for Slider {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        Some(self.access_thumb(1, self.min(), self.max()))
    }

    fn access_action(&self, _part: Option<u64>, action: &AccessAction) -> bool {
        self.access_move(1, action)
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let len = self.0.length.get();
        let vertical = self.0.vertical.get();
        // Room for the value bubble before the track...
        let mut before = 0.0;
        if self.0.thumb_label.get() != ThumbLabel::Never {
            let widest = [self.min(), self.max()]
                .map(|v| Self::bubble_size(text, &self.format_value(v)))
                .into_iter()
                .fold(Size::default(), |a, b| Size::new(a.w.max(b.w), a.h.max(b.h)));
            before = PAD + if vertical { widest.w } else { widest.h };
        }
        self.0.before.set(before);
        // ... and for mark labels after it.
        let mut after = 0.0;
        if self.has_labels() {
            let font = mark_font();
            after = PAD
                + if vertical {
                    let marks = self.0.marks.borrow();
                    marks.iter().map(|m| text.measure(&m.1, font).w).fold(0.0, f32::max)
                } else {
                    text.measure("0", font).h
                };
        }
        let across = before + THICKNESS + after;
        let natural = if vertical { Size::new(across, len) } else { Size::new(len, across) };
        let size = constraints.constrain(natural);
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        if self.is_enabled() {
            self.paint_slider(canvas, input);
        } else {
            canvas.with_opacity(DISABLED, |canvas| self.paint_slider(canvas, input));
        }
    }

    fn drag_start(&self, at: Point) -> Option<DragFn> {
        if !self.is_enabled() || !self.rect().contains(at) {
            return None;
        }
        self.focus();
        let v = self.value_at(at);
        let i = self.pick_thumb(v);
        self.0.active.set(i);
        self.0.dragging.set(true);
        if self.set_thumb(i, v) {
            self.fire(false);
        }
        let slider = self.clone();
        on_drag_release(move |_| {
            slider.0.dragging.set(false);
            slider.fire(true);
            false
        });
        let slider = self.clone();
        Some(Box::new(move |p| {
            if slider.set_thumb(i, slider.value_at(p)) {
                slider.fire(false);
            }
        }))
    }

    fn key(&self, key: &Key) -> bool {
        if !self.is_enabled() {
            return false;
        }
        let i = self.0.active.get();
        let v = self.thumb_value(i);
        let shift = modifiers::current().shift;
        let range = self.0.low.get().is_some();
        // In a range, Tab goes from the low thumb to the high one first.
        if *key == Key::Tab && range {
            let to = if shift { 0 } else { 1 };
            if i == to {
                return false;
            }
            self.0.active.set(to);
            return true;
        }
        let marks = self.0.snap_to_marks.get() && !self.0.marks.borrow().is_empty();
        let step = if shift { self.page_size() } else { self.key_step() };
        let to = match key {
            Key::Left | Key::Down if marks => self.next_mark(v, true).unwrap_or(v),
            Key::Right | Key::Up if marks => self.next_mark(v, false).unwrap_or(v),
            Key::Left | Key::Down => v - step,
            Key::Right | Key::Up => v + step,
            Key::PageDown => v - self.page_size(),
            Key::PageUp => v + self.page_size(),
            Key::Home => self.min(),
            Key::End => self.max(),
            _ => return false,
        };
        if self.set_thumb(i, to) {
            self.fire(false);
            self.fire(true);
        }
        true
    }

    fn blur(&self) {
        // A range starts again from its low thumb when tabbed back into.
        if self.0.low.get().is_some() {
            self.0.active.set(0);
        }
    }

    fn focusable(&self) -> bool {
        self.is_enabled()
    }
}

/// For screen readers.
impl Slider {
    /// The node of thumb `i`, between `min` and `max`.
    fn access_thumb(&self, i: usize, min: f64, max: f64) -> AccessNode {
        let v = self.thumb_value(i);
        AccessNode::new(AccessRole::Slider)
            .value(self.format_value(v))
            .range(v, min, max)
            .step(self.key_step())
            .axis(if self.0.vertical.get() { Axis::Vertical } else { Axis::Horizontal })
            .disabled(!self.is_enabled())
            .adjustable()
    }

    fn access_move(&self, i: usize, action: &AccessAction) -> bool {
        let v = self.thumb_value(i);
        let marks = self.0.snap_to_marks.get() && !self.0.marks.borrow().is_empty();
        let to = match action {
            AccessAction::Increment if marks => self.next_mark(v, false).unwrap_or(v),
            AccessAction::Decrement if marks => self.next_mark(v, true).unwrap_or(v),
            AccessAction::Increment => v + self.key_step(),
            AccessAction::Decrement => v - self.key_step(),
            AccessAction::SetNumber(to) => *to,
            _ => return false,
        };
        self.0.active.set(i);
        if self.set_thumb(i, to) {
            self.fire(false);
            self.fire(true);
        }
        true
    }
}

/// A slider with two thumbs, picking a low and a high end between `min`
/// and `max`.
///
/// ```ignore
/// let price = RangeSlider::new(0.0, 500.0).step(10.0).values(100.0, 300.0);
/// price.on_change(|_, low, high| println!("{low}..{high}"));
/// ```
///
/// Pressing the track moves the nearer thumb; the thumbs never cross and
/// stay at least `.min_gap(..)` apart. With focus, Tab moves from the low
/// thumb to the high one, and the keys work as on a `Slider`.
///
/// Cloning gives another handle to the same slider, not a copy.
#[derive(Clone)]
pub struct RangeSlider(Slider);

impl RangeSlider {
    /// A range slider from `min` to `max` (swapped if given the wrong way
    /// round), covering all of it, with no step.
    pub fn new(min: f64, max: f64) -> Self {
        let s = Slider::new(min, max);
        s.0.low.set(Some(s.min()));
        s.0.value.set(s.max());
        s.0.active.set(0);
        RangeSlider(s)
    }

    /// Start at `low..=high`, without calling `on_change`.
    pub fn values(self, low: f64, high: f64) -> Self {
        self.place(low, high);
        self
    }

    /// Only allow `min + n * step` (and `max`).
    pub fn step(self, step: f64) -> Self {
        RangeSlider(self.0.step(step))
    }

    /// How far PageUp and PageDown move. Default: a tenth of the range.
    pub fn page_step(self, page: f64) -> Self {
        RangeSlider(self.0.page_step(page))
    }

    /// The smallest distance kept between the low and high ends (default 0).
    pub fn min_gap(self, gap: f64) -> Self {
        self.0 .0.min_gap.set(if gap.is_finite() { gap.max(0.0) } else { 0.0 });
        let (low, high) = self.get();
        self.place(low, high);
        self
    }

    /// Stand upright: `min` at the bottom, `max` at the top.
    pub fn vertical(self) -> Self {
        RangeSlider(self.0.vertical())
    }

    /// Length of the track in logical pixels (default 200).
    pub fn length(self, length: f32) -> Self {
        RangeSlider(self.0.length(length))
    }

    /// Labelled points along the track (see `Slider::marks`).
    pub fn marks<S: Into<String>>(self, marks: impl IntoIterator<Item = (f64, S)>) -> Self {
        RangeSlider(self.0.marks(marks))
    }

    /// Show a tick at every step.
    pub fn ticks(self, on: bool) -> Self {
        RangeSlider(self.0.ticks(on))
    }

    /// Only allow the values of the marks.
    pub fn snap_to_marks(self, on: bool) -> Self {
        RangeSlider(self.0.snap_to_marks(on))
    }

    /// When to show each end's value in a bubble over its thumb.
    pub fn thumb_label(self, when: ThumbLabel) -> Self {
        RangeSlider(self.0.thumb_label(when))
    }

    /// How values are written in the bubbles.
    pub fn format(self, f: impl Fn(f64) -> String + 'static) -> Self {
        RangeSlider(self.0.format(f))
    }

    /// Fill and thumb color, instead of the theme's accent.
    pub fn color(self, color: Color) -> Self {
        RangeSlider(self.0.color(color))
    }

    /// Start enabled (the default) or disabled.
    pub fn enabled(self, on: bool) -> Self {
        RangeSlider(self.0.enabled(on))
    }

    /// The low and high ends.
    pub fn get(&self) -> (f64, f64) {
        (self.low(), self.high())
    }

    pub fn low(&self) -> f64 {
        self.0.thumb_value(0)
    }

    pub fn high(&self) -> f64 {
        self.0.get()
    }

    pub fn min(&self) -> f64 {
        self.0.min()
    }

    pub fn max(&self) -> f64 {
        self.0.max()
    }

    pub fn is_enabled(&self) -> bool {
        self.0.is_enabled()
    }

    pub fn set_enabled(&self, on: bool) {
        self.0.set_enabled(on);
    }

    /// The value written the way the bubbles show it.
    pub fn format_value(&self, v: f64) -> String {
        self.0.format_value(v)
    }

    /// Move to `low..=high` (put in order, clamped, snapped and at least the
    /// minimum gap apart). Calls `on_change` if either end changes.
    pub fn set_values(&self, low: f64, high: f64) {
        if self.place(low, high) {
            self.0.fire(false);
        }
    }

    /// Change the range; the ends are clamped into it (without `on_change`).
    pub fn set_range(&self, min: f64, max: f64) {
        self.0.set_range(min, max);
        let (low, high) = self.get();
        self.place(low, high);
    }

    /// Replace the marks.
    pub fn set_marks<S: Into<String>>(&self, marks: impl IntoIterator<Item = (f64, S)>) {
        self.0.set_marks(marks);
    }

    /// What to do when the user (or `set_values`) changes either end. Gets
    /// this slider and the new low and high ends.
    pub fn on_change(&self, f: impl FnMut(&RangeSlider, f64, f64) + 'static) {
        *self.0 .0.on_range_change.borrow_mut() = Some(Box::new(f));
    }

    /// What to do once the user is done: on release after a drag, and after
    /// each key press.
    pub fn on_change_end(&self, f: impl FnMut(&RangeSlider, f64, f64) + 'static) {
        *self.0 .0.on_range_change_end.borrow_mut() = Some(Box::new(f));
    }

    /// Set both ends without calling anything; returns whether they changed.
    fn place(&self, low: f64, high: f64) -> bool {
        if !low.is_finite() || !high.is_finite() {
            return false;
        }
        let s = &self.0;
        let (low, high) = if low <= high { (low, high) } else { (high, low) };
        let gap = s.0.min_gap.get();
        let mut high = s.snap(high);
        let mut low = s.snap(low);
        if high - low < gap {
            high = (low + gap).min(s.max());
            low = (high - gap).max(s.min());
        }
        let changed = (low, high) != self.get();
        s.0.low.set(Some(low));
        s.0.value.set(high);
        changed
    }
}

impl Widget for RangeSlider {
    fn base(&self) -> &WidgetBase {
        self.0.base()
    }

    fn access_node(&self) -> Option<AccessNode> {
        let (low, high) = self.get();
        let place = |v: f64| {
            let c = self.0.thumb_center(v);
            Rect::new(Point::new(c.x - 8.0, c.y - 8.0), Size::new(16.0, 16.0))
        };
        let on = self.0 .0.active.get();
        let from = self.0.access_thumb(0, self.min(), high).name("From").rect(place(low));
        let to = self.0.access_thumb(1, low, self.max()).name("To").rect(place(high));
        let node = AccessNode::new(AccessRole::Group).disabled(!self.is_enabled());
        Some(node.part(0, from.active(on == 0).focusable()).part(1, to.active(on == 1).focusable()))
    }

    fn access_action(&self, part: Option<u64>, action: &AccessAction) -> bool {
        let Some(i) = part.map(|p| p as usize) else { return false };
        if *action == AccessAction::Focus {
            self.0 .0.active.set(i);
            return false;
        }
        self.0.access_move(i, action)
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        self.0.layout(text, origin, constraints)
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        self.0.paint(canvas, input);
    }

    fn drag_start(&self, at: Point) -> Option<DragFn> {
        self.0.drag_start(at)
    }

    fn key(&self, key: &Key) -> bool {
        self.0.key(key)
    }

    fn blur(&self) {
        self.0.blur();
    }

    fn focusable(&self) -> bool {
        self.0.focusable()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::{plain, RangeSlider, Slider};
    use crate::prelude::*;

    #[test]
    fn values_are_clamped_and_snapped() {
        let s = Slider::new(0.0, 10.0).step(3.0);
        s.set_value(4.0);
        assert_eq!(s.get(), 3.0);
        s.set_value(8.0);
        assert_eq!(s.get(), 9.0);
        s.set_value(9.8); // nearer max than the last step
        assert_eq!(s.get(), 10.0);
        s.set_value(-5.0);
        assert_eq!(s.get(), 0.0);
        s.set_value(f64::NAN);
        assert_eq!(s.get(), 0.0);
        assert_eq!(Slider::new(5.0, 1.0).min(), 1.0);
    }

    #[test]
    fn keys_step_and_report_changes_only() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let s = Slider::new(0.0, 4.0).step(1.0).value(1.0);
        let log = seen.clone();
        s.on_change(move |_, v| log.borrow_mut().push(v));
        for key in [Key::Right, Key::Up, Key::Left, Key::End, Key::End, Key::Home, Key::Down] {
            s.key(&key);
        }
        assert_eq!(*seen.borrow(), vec![2.0, 3.0, 2.0, 4.0, 0.0]);
    }

    #[test]
    fn page_keys_move_a_tenth_or_the_page_step() {
        let s = Slider::new(0.0, 100.0).step(1.0).value(50.0);
        s.key(&Key::PageUp);
        assert_eq!(s.get(), 60.0);
        let s = s.page_step(25.0);
        s.key(&Key::PageDown);
        assert_eq!(s.get(), 35.0);
    }

    #[test]
    fn pressing_and_dragging_follow_the_pointer() {
        let s = Slider::new(0.0, 100.0);
        // Thumb center travels from x = 8 to x = 208.
        s.base().set_rect(Rect::new(Point::ZERO, Size::new(216.0, 20.0)));
        assert!(s.drag_start(Point::new(300.0, 10.0)).is_none());
        let mut drag = s.drag_start(Point::new(108.0, 10.0)).unwrap();
        assert_eq!(s.get(), 50.0);
        drag(Point::new(58.0, 50.0));
        assert_eq!(s.get(), 25.0);
        drag(Point::new(-100.0, 0.0));
        assert_eq!(s.get(), 0.0);

        let v = Slider::new(0.0, 100.0).vertical();
        v.base().set_rect(Rect::new(Point::ZERO, Size::new(20.0, 216.0)));
        let _drag = v.drag_start(Point::new(10.0, 8.0)).unwrap();
        assert_eq!(v.get(), 100.0); // top is max
    }

    #[test]
    fn disabled_ignores_input() {
        let s = Slider::new(0.0, 10.0).enabled(false);
        s.base().set_rect(Rect::new(Point::ZERO, Size::new(216.0, 20.0)));
        assert!(s.drag_start(Point::new(108.0, 10.0)).is_none());
        assert!(!s.key(&Key::Right));
        assert!(!s.focusable());
        s.set_enabled(true);
        assert!(s.key(&Key::Right));
    }

    #[test]
    fn marks_can_be_the_only_values() {
        let s = Slider::new(0.0, 100.0).marks([(0.0, "Off"), (30.0, "Low"), (70.0, "High")]).snap_to_marks(true);
        s.set_value(45.0);
        assert_eq!(s.get(), 30.0);
        s.key(&Key::Right);
        assert_eq!(s.get(), 70.0);
        s.key(&Key::Right); // no mark further on
        assert_eq!(s.get(), 70.0);
        s.key(&Key::Left);
        s.key(&Key::Left);
        assert_eq!(s.get(), 0.0);
    }

    #[test]
    fn values_are_formatted() {
        assert_eq!(plain(5.0), "5");
        assert_eq!(plain(2.50), "2.5");
        assert_eq!(plain(1.0 / 3.0), "0.33");
        assert_eq!(plain(-0.001), "0");
        let s = Slider::new(0.0, 1.0).format(|v| format!("{:.0}%", v * 100.0));
        assert_eq!(s.format_value(0.25), "25%");
    }

    #[test]
    fn change_end_fires_after_keys() {
        let ends = Rc::new(RefCell::new(0));
        let s = Slider::new(0.0, 10.0).step(1.0);
        let e = ends.clone();
        s.on_change_end(move |_, _| *e.borrow_mut() += 1);
        s.key(&Key::Right);
        s.key(&Key::Home);
        s.key(&Key::Home); // no change, no call
        assert_eq!(*ends.borrow(), 2);
    }

    #[test]
    fn range_ends_stay_in_order_and_apart() {
        let r = RangeSlider::new(0.0, 100.0).step(5.0).min_gap(10.0).values(80.0, 20.0);
        assert_eq!(r.get(), (20.0, 80.0));
        r.set_values(50.0, 52.0);
        assert_eq!(r.get(), (50.0, 60.0));
        r.set_values(98.0, 100.0);
        assert_eq!(r.get(), (90.0, 100.0));

        let seen = Rc::new(RefCell::new(Vec::new()));
        let log = seen.clone();
        r.on_change(move |_, lo, hi| log.borrow_mut().push((lo, hi)));
        // Keys move the low thumb first; it stops at the gap.
        r.key(&Key::Home);
        r.key(&Key::End);
        assert!(r.key(&Key::Tab));
        r.key(&Key::Home); // the high end can't go below low + gap
        assert!(!r.key(&Key::Tab)); // past the high thumb: focus moves on
        assert_eq!(*seen.borrow(), vec![(0.0, 100.0), (90.0, 100.0)]);
    }

    #[test]
    fn range_press_grabs_the_nearer_thumb() {
        let r = RangeSlider::new(0.0, 100.0).step(1.0).values(20.0, 60.0);
        // Thumb centers travel from x = 8 to x = 208.
        r.base().set_rect(Rect::new(Point::ZERO, Size::new(216.0, 20.0)));
        let mut drag = r.drag_start(Point::new(8.0 + 30.0 * 2.0, 10.0)).unwrap();
        assert_eq!(r.get(), (30.0, 60.0));
        drag(Point::new(208.0, 10.0)); // can't pass the high thumb
        assert_eq!(r.get(), (60.0, 60.0));
        let _drag = r.drag_start(Point::new(8.0 + 90.0 * 2.0, 10.0)).unwrap();
        assert_eq!(r.get(), (60.0, 90.0));
    }
}
