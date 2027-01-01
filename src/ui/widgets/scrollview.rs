use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessAction, AccessNode, AccessRole};
use crate::ui::animation::request_frame;
use crate::ui::animation::FrameClock;
use crate::ui::container::{Children, Container};
use crate::ui::finger;
use crate::ui::theme;
use crate::ui::timer;
use crate::ui::widget::{
    on_drag_release, Action, Align, Constraints, Cursor, DragFn, Input, Sizing, Widget, WidgetBase,
};
use crate::ui::widgets::Axis;

type ScrollFn = Box<dyn FnMut(&ScrollView, Point)>;

/// Room a scrollbar takes along the edge of the view.
const BAR: f32 = 10.0;
/// Gap between the thumb and the edges of its bar.
const THUMB_INSET: f32 = 2.0;
/// Shortest a thumb gets, however long the content.
const MIN_THUMB: f32 = 24.0;
/// How fast smooth scrolling closes in on its target (per second).
const SMOOTH_RATE: f32 = 14.0;
/// How fast a fling slows down (per second).
const FRICTION: f32 = 3.5;
/// A fling stops below this speed (px per second).
const MIN_SPEED: f32 = 20.0;
/// How far the pointer moves before a press on the content pans it.
const PAN_SLOP: f32 = 4.0;
/// Width of the shadows hinting at more content past an edge.
const EDGE_SHADOW: f32 = 10.0;

/// When a `ScrollView` shows its scrollbars.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollBars {
    /// Only when the content doesn't fit (the default).
    #[default]
    Auto,
    /// Always, along every axis that scrolls, even with nothing to scroll.
    Always,
    /// Never; the view still scrolls with the wheel, from code, or by
    /// dragging the content (`drag_to_scroll`).
    Hidden,
}

/// Shows one child through a window that scrolls: vertically (the default)
/// and, if asked, horizontally. The wheel scrolls it, and themed scrollbars
/// appear on the right and bottom edges when the child does not fit; drag
/// their thumbs, or press on a bar to jump there.
///
/// ```ignore
/// let list = Stack::vertical().content_width(Sizing::Fill);
/// for i in 0..100 {
///     list.add(&Button::new(format!("Item {i}")));
/// }
/// let scroll = ScrollView::new(&list).height(Sizing::Fixed(300.0));
/// ```
///
/// The child is laid out with unlimited room along each scrolling axis, so
/// it takes its natural size there: don't give it `Sizing::Fill` along that
/// axis. Across a vertical-only view it gets the view's width, so a stack
/// with `width(Sizing::Fill)` spans it.
///
/// The view's own size is set with `width` and `height`: `Fill` (all the
/// space offered, the default), `Fixed(px)`, or `Fit` (as big as the child,
/// up to the space offered).
///
/// Move it from code with `scroll_to`, `scroll_by`, `scroll_to_end` or
/// `scroll_into_view`; read the position with `offset`:
///
/// ```ignore
/// let log = ScrollView::new(&lines).horizontal(true);
/// lines.add(&Label::new("new line"));
/// log.scroll_to_end(); // follow the newest line
/// ```
///
/// `scroll_to_widget` brings a widget inside the content to the top (or
/// middle, or bottom) of the view; `on_scroll` hears about every move.
///
/// More behavior can be turned on: `smooth(true)` glides to where the wheel
/// or `smooth_scroll_to` points instead of jumping, `drag_to_scroll(true)`
/// lets the content be dragged like on a touch screen (it keeps going a
/// little after a quick fling), `scrollbars` picks when bars are shown,
/// and `edge_shadows(true)` shades an edge while there is more past it:
///
/// ```ignore
/// let view = ScrollView::new(&list)
///     .both()
///     .smooth(true)
///     .drag_to_scroll(true)
///     .scrollbars(ScrollBars::Always);
/// view.on_scroll(|_, offset| println!("at {}", offset.y));
/// ```
///
/// The child can be swapped with `set_content`. Cloning gives another
/// handle to the same view, not a copy.
#[derive(Clone)]
pub struct ScrollView(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    children: Children,
    vertical: Cell<bool>,
    horizontal: Cell<bool>,
    width: Cell<Sizing>,
    height: Cell<Sizing>,
    /// How far the content is scrolled: its top-left corner sits this far
    /// up and left of the view's.
    offset: Cell<Point>,

    // Filled in by `layout`:
    /// The visible area, scrollbars excluded.
    view: Cell<Rect>,
    /// The child's size.
    content: Cell<Size>,
    /// Whether each bar is shown: (vertical, horizontal).
    bars: Cell<(bool, bool)>,

    bar_mode: Cell<ScrollBars>,
    smooth: Cell<bool>,
    drag_to_scroll: Cell<bool>,
    edge_shadows: Cell<bool>,
    /// Pixels per wheel step, as a multiple of what the system sends.
    wheel_speed: Cell<f32>,
    /// Where a smooth scroll is heading.
    target: Cell<Option<Point>>,
    /// A fling's speed, in px per second (positive: offset grows).
    velocity: Cell<Point>,
    /// When the last animation step ran.
    last_tick: Cell<Option<Instant>>,
    on_scroll: RefCell<Option<ScrollFn>>,
    /// The offset `on_scroll` last heard about.
    reported: Cell<Point>,
    /// An `on_scroll` call is waiting to run.
    report_pending: Cell<bool>,
}

/// Which scrollbar.
#[derive(Clone, Copy, PartialEq)]
enum Bar {
    Vertical,
    Horizontal,
}

impl ScrollView {
    /// A view scrolling `content` vertically.
    pub fn new(content: &dyn Widget) -> Self {
        let view = ScrollView(Rc::new(Inner {
            base: WidgetBase::default(),
            children: Children::default(),
            vertical: Cell::new(true),
            horizontal: Cell::new(false),
            width: Cell::new(Sizing::Fill),
            height: Cell::new(Sizing::Fill),
            offset: Cell::new(Point::ZERO),
            view: Cell::new(Rect::default()),
            content: Cell::new(Size::default()),
            bars: Cell::new((false, false)),
            bar_mode: Cell::new(ScrollBars::Auto),
            smooth: Cell::new(false),
            drag_to_scroll: Cell::new(false),
            edge_shadows: Cell::new(false),
            wheel_speed: Cell::new(1.0),
            target: Cell::new(None),
            velocity: Cell::new(Point::ZERO),
            last_tick: Cell::new(None),
            on_scroll: RefCell::new(None),
            reported: Cell::new(Point::ZERO),
            report_pending: Cell::new(false),
        }));
        view.0.children.add(content);
        view
    }

    /// Scroll up and down (default true).
    pub fn vertical(self, on: bool) -> Self {
        self.0.vertical.set(on);
        self
    }

    /// Scroll left and right too (default false).
    pub fn horizontal(self, on: bool) -> Self {
        self.0.horizontal.set(on);
        self
    }

    /// Scroll both ways: same as `.vertical(true).horizontal(true)`.
    pub fn both(self) -> Self {
        self.vertical(true).horizontal(true)
    }

    /// When the scrollbars show (default `ScrollBars::Auto`).
    pub fn scrollbars(self, mode: ScrollBars) -> Self {
        self.0.bar_mode.set(mode);
        self
    }

    /// Glide to where the wheel points instead of jumping (default false).
    pub fn smooth(self, on: bool) -> Self {
        self.0.smooth.set(on);
        self
    }

    /// Let the content be dragged with the mouse, like on a touch screen;
    /// a quick drag flings it on for a moment (default false). Presses on
    /// children that drag themselves (sliders, ...) still go to them, and
    /// a press that hardly moves is still a click.
    pub fn drag_to_scroll(self, on: bool) -> Self {
        self.0.drag_to_scroll.set(on);
        self
    }

    /// Shade the edges past which there is more content (default false).
    pub fn edge_shadows(self, on: bool) -> Self {
        self.0.edge_shadows.set(on);
        self
    }

    /// How far one wheel step scrolls, as a multiple of the usual distance
    /// (default 1).
    pub fn wheel_speed(self, speed: f32) -> Self {
        self.0.wheel_speed.set(speed.max(0.0));
        self
    }

    /// Run `f` with the new offset whenever the view scrolls (by the wheel,
    /// a bar, a drag, an animation or code). It runs just after the frame
    /// the move shows up in.
    pub fn on_scroll(&self, f: impl FnMut(&ScrollView, Point) + 'static) {
        *self.0.on_scroll.borrow_mut() = Some(Box::new(f));
    }

    /// How wide the view is (default `Sizing::Fill`).
    pub fn width(self, sizing: Sizing) -> Self {
        self.0.width.set(sizing);
        self
    }

    /// How tall the view is (default `Sizing::Fill`).
    pub fn height(self, sizing: Sizing) -> Self {
        self.0.height.set(sizing);
        self
    }

    /// Show `content` instead of the current child, scrolled to the top.
    pub fn set_content(&self, content: &dyn Widget) {
        self.0.children.clear();
        self.0.children.add(content);
        self.0.offset.set(Point::ZERO);
    }

    /// How far the content is scrolled right (`x`) and down (`y`).
    pub fn offset(&self) -> Point {
        self.0.offset.get()
    }

    /// The largest `offset` the last layout allows.
    pub fn max_offset(&self) -> Point {
        let (view, content) = (self.0.view.get(), self.0.content.get());
        Point::new(
            if self.0.horizontal.get() { (content.w - view.w).max(0.0) } else { 0.0 },
            if self.0.vertical.get() { (content.h - view.h).max(0.0) } else { 0.0 },
        )
    }

    /// Scroll so the content's point `x`, `y` is at the view's top-left
    /// corner (as close as the content allows; kept in range from the next
    /// layout on, as the content may still grow).
    pub fn scroll_to(&self, x: f32, y: f32) {
        self.stop();
        self.0.offset.set(Point::new(x.max(0.0), y.max(0.0)));
    }

    /// Like `scroll_to`, but glide there over a few frames.
    pub fn smooth_scroll_to(&self, x: f32, y: f32) {
        self.0.velocity.set(Point::ZERO);
        let max = self.max_offset();
        self.0.target.set(Some(Point::new(x.clamp(0.0, max.x), y.clamp(0.0, max.y))));
        request_frame();
    }

    /// Scroll back to the top-left corner.
    pub fn scroll_to_top(&self) {
        self.scroll_to(0.0, 0.0);
    }

    /// Scroll so `widget` (somewhere inside the content) sits at the top
    /// (`Align::Start`), middle or bottom of the view, as far as the
    /// content allows; likewise left to right in a horizontal view. Glides
    /// there if the view is `smooth`.
    pub fn scroll_to_widget(&self, widget: &dyn Widget, align: Align) {
        let (r, view, o) = (widget.rect(), self.0.view.get(), self.offset());
        // The widget's place in the content, not on screen.
        let (cx, cy) = (r.x - view.x + o.x, r.y - view.y + o.y);
        let x = if self.0.horizontal.get() { cx - align.offset(view.w, r.w) } else { o.x };
        let y = if self.0.vertical.get() { cy - align.offset(view.h, r.h) } else { o.y };
        if self.0.smooth.get() {
            self.smooth_scroll_to(x, y);
        } else {
            self.scroll_to(x, y);
            self.clamp();
        }
    }

    /// How far along the content the view is, 0 (start) to 1 (end), across
    /// (`x`) and down (`y`); 0 along an axis with nothing to scroll.
    pub fn progress(&self) -> Point {
        let (o, max) = (self.offset(), self.max_offset());
        let part = |o: f32, m: f32| if m > 0.0 { (o / m).clamp(0.0, 1.0) } else { 0.0 };
        Point::new(part(o.x, max.x), part(o.y, max.y))
    }

    /// Whether a smooth scroll or fling is still moving.
    pub fn is_animating(&self) -> bool {
        self.0.target.get().is_some() || self.0.velocity.get() != Point::ZERO
    }

    /// Stop any smooth scroll or fling where it is.
    pub fn stop(&self) {
        self.0.target.set(None);
        self.0.velocity.set(Point::ZERO);
    }

    /// Move a smooth scroll or fling on by the time since the last frame.
    fn step(&self) {
        let now = crate::ui::animation::now();
        let dt = self.0.last_tick.replace(Some(now)).map_or(0.0, |t| now.duration_since(t).as_secs_f32().min(0.05));
        if !self.is_animating() {
            return;
        }
        request_frame();
        let (mut o, max) = (self.offset(), self.max_offset());
        if let Some(t) = self.0.target.get() {
            let k = 1.0 - (-dt * SMOOTH_RATE).exp();
            o = Point::new(o.x + (t.x - o.x) * k, o.y + (t.y - o.y) * k);
            if (t.x - o.x).abs() < 0.5 && (t.y - o.y).abs() < 0.5 {
                o = t;
                self.0.target.set(None);
            }
        }
        let v = self.0.velocity.get();
        if v != Point::ZERO {
            o = Point::new(o.x + v.x * dt, o.y + v.y * dt);
            let decay = (-dt * FRICTION).exp();
            let mut v = Point::new(v.x * decay, v.y * decay);
            // Stop at the ends, and once slow enough.
            if o.x <= 0.0 || o.x >= max.x || v.x.abs() < MIN_SPEED {
                v.x = 0.0;
            }
            if o.y <= 0.0 || o.y >= max.y || v.y.abs() < MIN_SPEED {
                v.y = 0.0;
            }
            self.0.velocity.set(v);
        }
        self.0.offset.set(Point::new(o.x.clamp(0.0, max.x), o.y.clamp(0.0, max.y)));
    }

    /// Call `on_scroll` (soon, outside layout) if the offset moved.
    fn report(&self) {
        if self.0.offset.get() == self.0.reported.get()
            || self.0.report_pending.get()
            || self.0.on_scroll.borrow().is_none()
        {
            return;
        }
        self.0.report_pending.set(true);
        let view = self.clone();
        timer::after(Duration::ZERO, move || {
            view.0.report_pending.set(false);
            let o = view.offset();
            if o == view.0.reported.get() {
                return;
            }
            view.0.reported.set(o);
            let f = view.0.on_scroll.borrow_mut().take();
            if let Some(mut f) = f {
                f(&view, o);
                let mut slot = view.0.on_scroll.borrow_mut();
                if slot.is_none() {
                    *slot = Some(f);
                }
            }
        });
    }

    /// Pan the content with the pointer, from a press at `at`; a fling
    /// keeps it going after release.
    fn drag_content(&self, at: Point) -> DragFn {
        self.stop();
        let view = self.clone();
        let start = self.offset();
        // Last pointer position and time, and the smoothed speed.
        let last = Rc::new(Cell::new((at, crate::ui::animation::now())));
        let speed = Rc::new(Cell::new(Point::ZERO));
        let moved = Rc::new(Cell::new(false));
        {
            let (view, last, speed, moved) = (view.clone(), last.clone(), speed.clone(), moved.clone());
            on_drag_release(move |_| {
                if !moved.get() {
                    return true; // never really dragged: a click
                }
                // Let go while moving: fling.
                if last.get().1.frame_elapsed() < Duration::from_millis(80) {
                    view.0.velocity.set(speed.get());
                    request_frame();
                }
                false
            });
        }
        Box::new(move |p: Point| {
            let (dx, dy) = (p.x - at.x, p.y - at.y);
            if !moved.get() && dx.abs().max(dy.abs()) < PAN_SLOP {
                return;
            }
            moved.set(true);
            view.0.offset.set(Point::new((start.x - dx).max(0.0), (start.y - dy).max(0.0)));
            view.clamp();
            let (prev, then) = last.get();
            let now = crate::ui::animation::now();
            let dt = now.duration_since(then).as_secs_f32();
            if dt > 0.0 {
                let v = Point::new(-(p.x - prev.x) / dt, -(p.y - prev.y) / dt);
                let s = speed.get();
                speed.set(Point::new(s.x * 0.5 + v.x * 0.5, s.y * 0.5 + v.y * 0.5));
            }
            last.set((p, now));
        })
    }

    /// Scroll by `dx`, `dy` (positive: further right / down).
    pub fn scroll_by(&self, dx: f32, dy: f32) {
        let o = self.offset();
        self.scroll_to(o.x + dx, o.y + dy);
    }

    /// Scroll to the bottom (and, for a horizontal view, the left edge).
    /// The bottom is found on the next layout, so content added just
    /// before is included.
    pub fn scroll_to_end(&self) {
        self.scroll_to(0.0, f32::INFINITY);
    }

    /// Scroll just enough to show `widget` (somewhere inside the content),
    /// as placed by the last layout. Does nothing if it is already shown.
    pub fn scroll_into_view(&self, widget: &dyn Widget) {
        self.show_area(widget.rect());
    }

    fn show_area(&self, r: Rect) {
        let view = self.0.view.get();
        let o = self.offset();
        let fit = |pos: f32, len: f32, start: f32, room: f32, off: f32| {
            if pos < start {
                off - (start - pos)
            } else if pos + len > start + room {
                off + (pos + len - start - room).min(pos - start)
            } else {
                off
            }
        };
        self.scroll_to(fit(r.x, r.w, view.x, view.w, o.x), fit(r.y, r.h, view.y, view.h, o.y));
    }

    /// The visible area of the content in the last layout (window coordinates).
    pub fn viewport(&self) -> Rect {
        self.0.view.get()
    }

    /// The child's size in the last layout.
    pub fn content_size(&self) -> Size {
        self.0.content.get()
    }

    /// Keep `offset` in range for the last layout.
    fn clamp(&self) {
        let (o, max) = (self.offset(), self.max_offset());
        self.0.offset.set(Point::new(o.x.clamp(0.0, max.x), o.y.clamp(0.0, max.y)));
    }

    /// The area of a bar (thumb's track), if it is shown.
    fn track(&self, bar: Bar) -> Option<Rect> {
        let (view, (v, h)) = (self.0.view.get(), self.0.bars.get());
        match bar {
            Bar::Vertical if v => Some(Rect::new(Point::new(view.x + view.w, view.y), Size::new(BAR, view.h))),
            Bar::Horizontal if h => Some(Rect::new(Point::new(view.x, view.y + view.h), Size::new(view.w, BAR))),
            _ => None,
        }
    }

    /// (track length, thumb length, how far the thumb moves per content px)
    /// along `bar`.
    fn thumb_metrics(&self, bar: Bar) -> (f32, f32, f32) {
        let (view, content) = (self.0.view.get(), self.0.content.get());
        let (room, total) = match bar {
            Bar::Vertical => (view.h, content.h),
            Bar::Horizontal => (view.w, content.w),
        };
        let track = (room - 2.0 * THUMB_INSET).max(0.0);
        let thumb = (track * room / total.max(1.0)).max(MIN_THUMB).min(track);
        let scrollable = (total - room).max(0.0);
        let ratio = if scrollable > 0.0 { (track - thumb) / scrollable } else { 0.0 };
        (track, thumb, ratio)
    }

    /// Where the thumb of `bar` is drawn, if the bar is shown.
    fn thumb(&self, bar: Bar) -> Option<Rect> {
        let track = self.track(bar)?;
        let (_, len, ratio) = self.thumb_metrics(bar);
        let o = self.offset();
        let thick = BAR - 2.0 * THUMB_INSET;
        Some(match bar {
            Bar::Vertical => {
                Rect::new(Point::new(track.x + THUMB_INSET, track.y + THUMB_INSET + o.y * ratio), Size::new(thick, len))
            }
            Bar::Horizontal => {
                Rect::new(Point::new(track.x + THUMB_INSET + o.x * ratio, track.y + THUMB_INSET), Size::new(len, thick))
            }
        })
    }

    /// Follow the pointer with the thumb of `bar`, from a press at `at`.
    fn drag_bar(&self, bar: Bar, at: Point) -> DragFn {
        let thumb = self.thumb(bar).unwrap_or_default();
        // Pressed on the bar beside the thumb: jump so the thumb is centered
        // under the pointer, then drag from there.
        if !thumb.contains(at) {
            let (_, len, ratio) = self.thumb_metrics(bar);
            if ratio > 0.0 {
                let o = self.offset();
                match bar {
                    Bar::Vertical => {
                        let y = o.y + (at.y - (thumb.y + len / 2.0)) / ratio;
                        self.scroll_to(o.x, y);
                    }
                    Bar::Horizontal => {
                        let x = o.x + (at.x - (thumb.x + len / 2.0)) / ratio;
                        self.scroll_to(x, o.y);
                    }
                }
                self.clamp();
            }
        }
        let view = self.clone();
        let start = self.offset();
        Box::new(move |p: Point| {
            let (_, _, ratio) = view.thumb_metrics(bar);
            if ratio <= 0.0 {
                return;
            }
            match bar {
                Bar::Vertical => view.scroll_to(start.x, start.y + (p.y - at.y) / ratio),
                Bar::Horizontal => view.scroll_to(start.x + (p.x - at.x) / ratio, start.y),
            }
            view.clamp();
        })
    }

    /// Lay the child out in a view of `size` at `origin` with the current
    /// offset; returns its size.
    fn layout_child(&self, text: &Text, origin: Point, size: Size) -> Size {
        let o = self.offset();
        let max = Size::new(
            if self.0.horizontal.get() { f32::INFINITY } else { size.w },
            if self.0.vertical.get() { f32::INFINITY } else { size.h },
        );
        let at = Point::new(origin.x - o.x, origin.y - o.y);
        let mut content = Size::default();
        self.0.children.for_each(|child| {
            let s = child.layout(text, at, Constraints::loose(max));
            content = Size::new(content.w.max(s.w), content.h.max(s.h));
        });
        // A child that took all the "unlimited" room: show what fits.
        if !content.w.is_finite() {
            content.w = size.w;
        }
        if !content.h.is_finite() {
            content.h = size.h;
        }
        content
    }
}

impl ScrollView {
    /// Faint shadows along the edges that have more content past them.
    fn paint_edge_shadows(&self, canvas: &mut Canvas) {
        let (view, o, max) = (self.0.view.get(), self.offset(), self.max_offset());
        const STEPS: usize = 6;
        let band = EDGE_SHADOW / STEPS as f32;
        for i in 0..STEPS {
            let alpha = (40.0 * (1.0 - i as f32 / STEPS as f32)) as u8;
            let color = Color::rgba(0x000000, alpha);
            let d = i as f32 * band;
            if o.y > 0.5 {
                canvas.fill_rect(Rect::new(Point::new(view.x, view.y + d), Size::new(view.w, band)), color);
            }
            if o.y < max.y - 0.5 {
                let y = view.y + view.h - d - band;
                canvas.fill_rect(Rect::new(Point::new(view.x, y), Size::new(view.w, band)), color);
            }
            if o.x > 0.5 {
                canvas.fill_rect(Rect::new(Point::new(view.x + d, view.y), Size::new(band, view.h)), color);
            }
            if o.x < max.x - 0.5 {
                let x = view.x + view.w - d - band;
                canvas.fill_rect(Rect::new(Point::new(x, view.y), Size::new(band, view.h)), color);
            }
        }
    }
}

/// The view's size along one axis.
fn own_size(sizing: Sizing, content: f32, available: f32) -> f32 {
    match sizing {
        Sizing::Fit => content.min(available),
        Sizing::Fill => available,
        Sizing::Fixed(v) => v,
    }
}

impl Widget for ScrollView {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let (at, max) = (self.offset(), self.max_offset());
        Some(AccessNode::new(AccessRole::ScrollArea).scroll_y(at.y, max.y).scroll_x(at.x, max.x))
    }

    fn access_action(&self, _part: Option<u64>, action: &AccessAction) -> bool {
        match action {
            AccessAction::Scroll(Axis::Horizontal, by) => self.scroll_by(*by, 0.0),
            AccessAction::Scroll(Axis::Vertical, by) => self.scroll_by(0.0, *by),
            _ => return false,
        }
        true
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let max = constraints.max;
        let (width, height) = (self.0.width.get(), self.0.height.get());
        let room = |s: Sizing, available: f32| match s {
            Sizing::Fixed(v) => v,
            _ => available,
        };
        let outer = constraints.constrain(Size::new(room(width, max.w), room(height, max.h)));
        let (vertical, horizontal) = (self.0.vertical.get(), self.0.horizontal.get());

        // Find which bars are needed: each one takes room from the other
        // direction, which may make the other one needed too.
        let inner = |bars: (bool, bool), outer: Size| {
            Size::new(
                (outer.w - if bars.0 { BAR } else { 0.0 }).max(0.0),
                (outer.h - if bars.1 { BAR } else { 0.0 }).max(0.0),
            )
        };
        let mode = self.0.bar_mode.get();
        let mut bars = match mode {
            ScrollBars::Always => (vertical, horizontal),
            _ => (false, false),
        };
        let mut content = Size::default();
        self.step();
        for _ in 0..3 {
            content = self.layout_child(text, origin, inner(bars, outer));
            let view = inner(bars, outer);
            let needed = if mode == ScrollBars::Hidden {
                (false, false)
            } else {
                (bars.0 || (vertical && content.h > view.h + 0.5), bars.1 || (horizontal && content.w > view.w + 0.5))
            };
            if needed == bars {
                break;
            }
            bars = needed;
        }

        let bar = |on: bool| if on { BAR } else { 0.0 };
        let size = constraints.constrain(Size::new(
            own_size(width, content.w + bar(bars.0), outer.w),
            own_size(height, content.h + bar(bars.1), outer.h),
        ));
        self.0.base.set_rect(Rect::new(origin, size));
        let view = Rect::new(origin, inner(bars, size));
        self.0.view.set(view);
        self.0.bars.set(bars);
        self.0.content.set(content);
        self.clamp();

        // Again, now at the final size and the clamped offset.
        let content = self.layout_child(text, origin, Size::new(view.w, view.h));
        self.0.content.set(content);
        self.clamp();
        self.report();
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let view = self.0.view.get();
        // Parts of the content scrolled out of sight must not look hovered.
        let mut inside = *input;
        if !inside.mouse.is_some_and(|m| view.contains(m)) {
            inside.mouse = None;
        }
        canvas.with_clip(view, |canvas| {
            self.0.children.paint(canvas, &inside);
            if self.0.edge_shadows.get() {
                self.paint_edge_shadows(canvas);
            }
        });

        let t = theme::current();
        for bar in [Bar::Vertical, Bar::Horizontal] {
            let (Some(track), Some(thumb)) = (self.track(bar), self.thumb(bar)) else {
                continue;
            };
            let dragging = input.pressed_at.is_some_and(|p| track.contains(p));
            let hovered = input.mouse.is_some_and(|m| track.contains(m));
            let color = if dragging {
                t.text_dim
            } else if hovered {
                t.hover
            } else {
                t.border
            };
            let radius = (BAR - 2.0 * THUMB_INSET) / 2.0;
            canvas.fill_rounded_rect(thumb, radius, color);
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let view = self.0.view.get();
        if view.contains(press) && view.contains(release) {
            self.0.children.click(press, release, out);
        }
    }

    fn drag_start(&self, at: Point) -> Option<DragFn> {
        for bar in [Bar::Vertical, Bar::Horizontal] {
            if self.track(bar).is_some_and(|t| t.contains(at)) {
                return Some(self.drag_bar(bar, at));
            }
        }
        if self.0.view.get().contains(at) {
            let inner = self.0.children.drag_start(at);
            if inner.is_none() && self.0.drag_to_scroll.get() {
                return Some(self.drag_content(at));
            }
            return inner;
        }
        None
    }

    fn cursor_at(&self, at: Point) -> Option<Cursor> {
        if self.0.view.get().contains(at) {
            return self.0.children.cursor_at(at);
        }
        None
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        if !self.rect().contains(at) {
            return false;
        }
        // Something scrollable inside goes first.
        if self.0.view.get().contains(at) && self.0.children.scroll(at, delta) {
            return true;
        }
        let (before, max) = (self.offset(), self.max_offset());
        // A finger drags the content along with it, exactly and at once.
        let swiping = finger::swiping();
        let delta = if swiping { delta } else { delta * self.0.wheel_speed.get() };
        let (dx, dy) = match finger::scroll_axis(max.x > 0.0, max.y > 0.0) {
            Some(Axis::Vertical) => (0.0, -delta),
            Some(Axis::Horizontal) => (-delta, 0.0),
            None => return false,
        };
        if self.0.smooth.get() && !swiping {
            // Head on from where the last turn was heading.
            let from = self.0.target.get().unwrap_or(before);
            let to = Point::new((from.x + dx).clamp(0.0, max.x), (from.y + dy).clamp(0.0, max.y));
            if to == from {
                return self.0.target.get().is_some();
            }
            self.0.velocity.set(Point::ZERO);
            self.0.target.set(Some(to));
            request_frame();
            return true;
        }
        self.scroll_by(dx, dy);
        self.clamp();
        // At the end already: let a scrollable parent have the wheel.
        self.offset() != before
    }

    fn scroll_to_show(&self, area: Rect) {
        self.show_area(area);
    }

    fn as_container(&self) -> Option<&dyn Container> {
        Some(self)
    }
}

impl Container for ScrollView {
    fn children(&self) -> &Children {
        &self.0.children
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use crate::prelude::*;

    /// A widget that always wants the same size.
    #[derive(Clone)]
    struct Fixed(Rc<(WidgetBase, Size)>);

    fn fixed(w: f32, h: f32) -> Fixed {
        Fixed(Rc::new((WidgetBase::default(), Size::new(w, h))))
    }

    impl Widget for Fixed {
        fn base(&self) -> &WidgetBase {
            &self.0 .0
        }

        fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
            let size = constraints.constrain(self.0 .1);
            self.0 .0.set_rect(Rect::new(origin, size));
            size
        }

        fn paint(&self, _canvas: &mut Canvas, _input: &Input) {}
    }

    /// Lay `root` out in a `w` x `h` area at 0,0. `None` if no font is installed.
    fn lay_out(root: &dyn Widget, w: f32, h: f32) -> Option<Size> {
        let text = Text::load_default().ok()?;
        Some(root.layout(&text, Point::ZERO, Constraints::loose(Size::new(w, h))))
    }

    #[test]
    fn child_gets_unlimited_height_and_the_view_scrolls() {
        let child = fixed(50.0, 1000.0);
        let view = ScrollView::new(&child).height(Sizing::Fixed(200.0));
        let Some(size) = lay_out(&view, 300.0, 500.0) else {
            return;
        };
        assert_eq!(size, Size::new(300.0, 200.0));
        assert_eq!(child.rect().h, 1000.0);
        assert_eq!(view.content_size(), Size::new(50.0, 1000.0));
        // A vertical bar takes room from the view's width.
        assert_eq!(view.viewport().w, 300.0 - super::BAR);
        assert_eq!(view.max_offset(), Point::new(0.0, 800.0));

        // Wheel down 100px moves the content up.
        assert!(view.scroll(Point::new(10.0, 10.0), -100.0));
        lay_out(&view, 300.0, 500.0);
        assert_eq!(child.rect().y, -100.0);

        // Clamped to the ends; at an end the wheel is not taken.
        assert!(view.scroll(Point::new(10.0, 10.0), 500.0));
        assert_eq!(view.offset().y, 0.0);
        view.scroll_to_end();
        lay_out(&view, 300.0, 500.0);
        assert_eq!(view.offset().y, 800.0);
        assert_eq!(child.rect().y, -800.0);
        assert!(!view.scroll(Point::new(10.0, 10.0), -10.0));
        // Outside the view: not ours.
        assert!(!view.scroll(Point::new(10.0, 300.0), 10.0));
    }

    #[test]
    fn content_that_fits_shows_no_bars_and_fit_shrinks_to_it() {
        let child = fixed(80.0, 40.0);
        let view = ScrollView::new(&child).width(Sizing::Fit).height(Sizing::Fit);
        let Some(size) = lay_out(&view, 300.0, 500.0) else {
            return;
        };
        assert_eq!(size, Size::new(80.0, 40.0));
        assert_eq!((view.viewport().w, view.viewport().h), (size.w, size.h));
        assert_eq!(view.max_offset(), Point::ZERO);
        assert!(!view.scroll(Point::new(10.0, 10.0), -50.0));
    }

    #[test]
    fn horizontal_scrolling_and_both_bars() {
        let child = fixed(500.0, 500.0);
        let view = ScrollView::new(&child).horizontal(true).width(Sizing::Fixed(200.0)).height(Sizing::Fixed(100.0));
        if lay_out(&view, 1000.0, 1000.0).is_none() {
            return;
        }
        let bar = super::BAR;
        assert_eq!((view.viewport().w, view.viewport().h), (200.0 - bar, 100.0 - bar));
        assert_eq!(view.max_offset(), Point::new(300.0 + bar, 400.0 + bar));

        view.scroll_to(50.0, 60.0);
        lay_out(&view, 1000.0, 1000.0);
        assert_eq!((child.rect().x, child.rect().y), (-50.0, -60.0));
    }

    #[test]
    fn shift_wheel_scrolls_sideways() {
        use crate::ui::modifiers::{self, Modifiers};
        let child = fixed(500.0, 500.0);
        let view = ScrollView::new(&child).horizontal(true).width(Sizing::Fixed(200.0)).height(Sizing::Fixed(100.0));
        if lay_out(&view, 1000.0, 1000.0).is_none() {
            return;
        }
        let at = Point::new(10.0, 10.0);
        modifiers::set(Modifiers { shift: true, ..Modifiers::default() });
        assert!(view.scroll(at, -40.0));
        modifiers::set(Modifiers::default());
        assert_eq!(view.offset(), Point::new(40.0, 0.0));
        assert!(view.scroll(at, -40.0));
        assert_eq!(view.offset(), Point::new(40.0, 40.0));
    }

    #[test]
    fn vertical_only_view_limits_the_child_width() {
        let list = Stack::vertical().width(Sizing::Fill);
        let item = fixed(1000.0, 30.0);
        list.add(&item);
        let view = ScrollView::new(&list);
        if lay_out(&view, 300.0, 200.0).is_none() {
            return;
        }
        assert_eq!(list.rect().w, 300.0);
        assert_eq!(item.rect().w, 300.0);
        assert_eq!(view.max_offset(), Point::ZERO);
    }

    #[test]
    fn dragging_the_thumb_scrolls_proportionally() {
        let child = fixed(50.0, 1000.0);
        let view = ScrollView::new(&child).width(Sizing::Fixed(100.0)).height(Sizing::Fixed(100.0));
        if lay_out(&view, 500.0, 500.0).is_none() {
            return;
        }
        let thumb = view.thumb(super::Bar::Vertical).unwrap();
        let start = Point::new(thumb.x + 1.0, thumb.y + 1.0);
        let mut drag = view.drag_start(start).expect("thumb drags");
        // Dragging the thumb to the bottom of its track reaches the end.
        drag(Point::new(start.x, start.y + 1000.0));
        assert_eq!(view.offset().y, 900.0);
        drag(start);
        assert_eq!(view.offset().y, 0.0);

        // Pressing on the content does not drag.
        assert!(view.drag_start(Point::new(10.0, 10.0)).is_none());
    }

    #[test]
    fn scrollbar_modes() {
        let child = fixed(50.0, 50.0);
        let view = ScrollView::new(&child).scrollbars(ScrollBars::Always).height(Sizing::Fixed(100.0));
        if lay_out(&view, 200.0, 500.0).is_none() {
            return;
        }
        // Shown even though everything fits.
        assert_eq!(view.viewport().w, 200.0 - super::BAR);

        let tall = fixed(50.0, 500.0);
        let hidden = ScrollView::new(&tall).scrollbars(ScrollBars::Hidden).height(Sizing::Fixed(100.0));
        lay_out(&hidden, 200.0, 500.0);
        assert_eq!(hidden.viewport().w, 200.0);
        // Still scrolls.
        assert!(hidden.scroll(Point::new(10.0, 10.0), -30.0));
        assert_eq!(hidden.offset().y, 30.0);
    }

    #[test]
    fn smooth_wheel_heads_for_a_target() {
        let child = fixed(50.0, 1000.0);
        let view = ScrollView::new(&child).smooth(true).height(Sizing::Fixed(100.0));
        if lay_out(&view, 200.0, 500.0).is_none() {
            return;
        }
        assert!(view.scroll(Point::new(10.0, 10.0), -100.0));
        assert!(view.scroll(Point::new(10.0, 10.0), -100.0));
        // Not there yet, but heading for 200.
        assert_eq!(view.offset().y, 0.0);
        assert!(view.is_animating());
        for _ in 0..200 {
            std::thread::sleep(std::time::Duration::from_millis(5));
            lay_out(&view, 200.0, 500.0);
            if !view.is_animating() {
                break;
            }
        }
        assert_eq!(view.offset().y, 200.0);
        // A jump cancels the glide.
        view.smooth_scroll_to(0.0, 500.0);
        view.scroll_to(0.0, 10.0);
        assert!(!view.is_animating());
    }

    #[test]
    fn scroll_to_widget_puts_it_at_the_top_or_middle() {
        let list = Stack::vertical().spacing(0.0);
        let rows: Vec<Fixed> = (0..20).map(|_| fixed(50.0, 20.0)).collect();
        for row in &rows {
            list.add(row);
        }
        let view = ScrollView::new(&list).height(Sizing::Fixed(100.0));
        if lay_out(&view, 200.0, 500.0).is_none() {
            return;
        }
        view.scroll_to_widget(&rows[10], Align::Start);
        assert_eq!(view.offset().y, 200.0);
        lay_out(&view, 200.0, 500.0);
        view.scroll_to_widget(&rows[10], Align::Center);
        assert_eq!(view.offset().y, 160.0); // 200 - (100 - 20) / 2
        lay_out(&view, 200.0, 500.0);
        view.scroll_to_widget(&rows[19], Align::Start); // clamped to the end
        assert_eq!(view.offset().y, 300.0);
        assert_eq!(view.progress().y, 1.0);
    }

    #[test]
    fn dragging_the_content_pans_it() {
        let child = fixed(50.0, 1000.0);
        let view = ScrollView::new(&child).drag_to_scroll(true).height(Sizing::Fixed(100.0));
        if lay_out(&view, 200.0, 500.0).is_none() {
            return;
        }
        let mut drag = view.drag_start(Point::new(20.0, 80.0)).expect("pans");
        drag(Point::new(20.0, 78.0)); // within the slop: nothing yet
        assert_eq!(view.offset().y, 0.0);
        drag(Point::new(20.0, 30.0));
        assert_eq!(view.offset().y, 50.0);
        let release = crate::ui::widget::take_drag_release().expect("hears the release");
        assert!(!release(None)); // a real drag is not a click
    }

    #[test]
    fn clicks_outside_the_view_do_not_reach_hidden_content() {
        let button = Button::new("hidden");
        let list = Stack::vertical();
        list.add(&fixed(10.0, 300.0));
        list.add(&button);
        let view = ScrollView::new(&list).height(Sizing::Fixed(100.0));
        let clicked = Rc::new(std::cell::Cell::new(false));
        let seen = clicked.clone();
        button.on_click(move |_| seen.set(true));
        let Some(size) = lay_out(&view, 200.0, 500.0) else {
            return;
        };
        let r = button.rect();
        let p = Point::new(r.x + 2.0, r.y + 2.0);
        assert!(p.y > size.h);
        let mut out = Vec::new();
        view.click(p, p, &mut out);
        assert!(out.is_empty());

        // Scrolled into view, it can be clicked.
        view.scroll_into_view(&button);
        lay_out(&view, 200.0, 500.0);
        let r = button.rect();
        assert!(r.y >= 0.0 && r.y + r.h <= 100.0 + 0.01);
        let p = Point::new(r.x + 2.0, r.y + 2.0);
        view.click(p, p, &mut out);
        for action in out {
            action();
        }
        assert!(clicked.get());
    }
}
