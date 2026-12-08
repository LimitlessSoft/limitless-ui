use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use crate::ui::animation::FrameClock;
use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::animation::request_frame;
use crate::ui::theme;
use crate::ui::timer::{after, Timer};
use crate::ui::widget::{Constraints, Input, Widget, WidgetBase};

use super::toast::wrap;

/// How long the pointer must rest on a widget before its tooltip shows.
const DELAY: Duration = Duration::from_millis(600);
/// After a tooltip hides, others show at once for this long (moving along
/// a toolbar shows each button's tooltip without waiting again).
const WARM: Duration = Duration::from_millis(500);
/// How long the tooltip takes to fade in.
const FADE_IN: Duration = Duration::from_millis(120);
const PAD_X: f32 = 8.0;
const PAD_Y: f32 = 5.0;
/// Where the tooltip sits relative to the pointer.
const OFFSET: Point = Point::new(12.0, 20.0);
/// Space kept between the tooltip and the window's edges.
const MARGIN: f32 = 4.0;
/// Text size relative to the theme's font size.
const TEXT_SCALE: f32 = 0.875;
/// Space around a widget shown as a tooltip.
const WIDGET_PAD: f32 = 8.0;
/// Widest a widget tooltip grows, so wrapping content (an `Alert`) wraps.
/// Text tooltips wrap at this width too, unless given their own.
const WIDGET_MAX_W: f32 = 360.0;
/// How far the arrow sticks out.
pub(crate) const ARROW: f32 = 6.0;
/// Space between a widget and a tooltip placed beside it.
const GAP: f32 = 4.0;
/// Space between a tooltip's title and its text.
const TITLE_GAP: f32 = 2.0;

/// Where a tooltip (or a `Popover`) shows up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Placement {
    /// Below-right of the pointer (a popover: below the widget).
    #[default]
    Pointer,
    /// Above the widget, centered.
    Top,
    /// Below the widget, centered.
    Bottom,
    /// Left of the widget, centered.
    Left,
    /// Right of the widget, centered.
    Right,
    /// Whichever side has room: above, below, right, then left.
    Auto,
}

/// The side of a widget a box was put on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

/// What a tooltip shows: plain text, any widget, or either with options
/// (see `Tooltip::new`).
#[derive(Clone)]
pub(crate) enum TooltipContent {
    Text(Rc<str>),
    Widget(Rc<dyn Widget>),
    Styled(Rc<Styled>),
}

/// A tooltip with options, and where its widget was when last hovered.
pub(crate) struct Styled {
    tip: Tooltip,
    target: Cell<Rect>,
}

impl TooltipContent {
    /// The widget showing this tooltip is at `rect`; tooltips placed
    /// beside it need to know.
    pub(crate) fn set_target(&self, rect: Rect) {
        if let TooltipContent::Styled(s) = self {
            s.target.set(rect);
        }
    }

    /// The text or widget itself, without options.
    fn body(&self) -> TooltipContent {
        match self {
            TooltipContent::Styled(s) => s.tip.body.clone(),
            other => other.clone(),
        }
    }

    fn style(&self) -> Option<&Tooltip> {
        match self {
            TooltipContent::Styled(s) => Some(&s.tip),
            _ => None,
        }
    }

    fn delay(&self) -> Duration {
        self.style().map_or(DELAY, |t| t.delay)
    }
}

/// Hover text for any widget.
///
/// ```ignore
/// let save = Button::new("Save");
/// Tooltip::attach(&save, "Save the file (Ctrl+S)");
/// ```
///
/// The tooltip appears near the pointer once it has rested on the widget
/// for a moment, and hides when the pointer leaves or a button is pressed.
/// It stays inside the window. `\n` starts a new line, and long text wraps.
/// Once one tooltip has shown, moving straight to another widget shows its
/// tooltip without waiting again.
///
/// Any widget can be the tooltip instead of text: an `Alert`, a `Stack`
/// of labels and badges, a `ProgressBar`, an `Image`...
///
/// ```ignore
/// let card = Stack::vertical();
/// card.add(&Label::new("Build #412"));
/// card.add(&ProgressBar::new().value(0.6));
/// Tooltip::attach_widget(&status, &card);
/// ```
///
/// For more control, build one with `Tooltip::new` (or `Tooltip::widget`)
/// and `attach_to` it: a title, a side of the widget with an arrow
/// pointing at it, its own delay, a wrap width.
///
/// ```ignore
/// Tooltip::new("Saves every open file")
///     .title("Save all")
///     .placement(Placement::Bottom)
///     .delay(Duration::ZERO)
///     .attach_to(&save_all);
/// ```
///
/// The widget is only shown, not used: the tooltip hides as soon as the
/// pointer leaves the widget it is attached to, so it never gets clicks or
/// keys. Keep a handle to it to update it while it shows. (For content
/// people can click, use a `Popover`.)
#[derive(Clone)]
pub struct Tooltip {
    body: TooltipContent,
    title: Option<Rc<str>>,
    placement: Placement,
    delay: Duration,
    arrow: bool,
    max_width: Option<f32>,
    accent: bool,
}

impl Tooltip {
    /// A text tooltip with options, for `Tooltip::new(..).title(..).attach_to(&w)`.
    pub fn new(text: impl Into<String>) -> Self {
        let text: String = text.into();
        Self::with_body(TooltipContent::Text(text.into()))
    }

    /// A tooltip showing `content`, with options. `content` should not also
    /// be added to a container.
    pub fn widget(content: &dyn Widget) -> Self {
        Self::with_body(TooltipContent::Widget(Rc::from(content.clone_box())))
    }

    fn with_body(body: TooltipContent) -> Self {
        Tooltip {
            body,
            title: None,
            placement: Placement::Pointer,
            delay: DELAY,
            arrow: true,
            max_width: None,
            accent: false,
        }
    }

    /// A heading line above the text or widget.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        let title: String = title.into();
        self.title = Some(title.into());
        self
    }

    /// Where it shows up (default: near the pointer).
    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    /// How long the pointer rests before it shows (default 600 ms;
    /// `Duration::ZERO` shows it at once).
    pub fn delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    /// Whether a tooltip placed beside its widget has an arrow pointing at
    /// it (default true).
    pub fn arrow(mut self, arrow: bool) -> Self {
        self.arrow = arrow;
        self
    }

    /// Wrap text at this width (default 360).
    pub fn max_width(mut self, width: f32) -> Self {
        self.max_width = Some(width.max(40.0));
        self
    }

    /// Draw it in the accent color, to stand out (e.g. a tip for new users).
    pub fn accent(mut self, accent: bool) -> Self {
        self.accent = accent;
        self
    }

    /// Show this tooltip when the pointer rests on `widget`. Replaces any
    /// tooltip it had.
    pub fn attach_to(self, widget: &dyn Widget) {
        let styled = Styled {
            tip: self,
            target: Cell::new(Rect::default()),
        };
        widget
            .base()
            .set_tooltip(Some(TooltipContent::Styled(Rc::new(styled))));
    }

    /// Show `text` when the pointer rests on `widget`. Replaces any
    /// tooltip it had.
    pub fn attach(widget: &dyn Widget, text: impl Into<String>) {
        let text: String = text.into();
        widget
            .base()
            .set_tooltip(Some(TooltipContent::Text(text.into())));
    }

    /// Show `content` when the pointer rests on `widget`. Replaces any
    /// tooltip it had. `content` should not also be added to a container.
    pub fn attach_widget(widget: &dyn Widget, content: &dyn Widget) {
        let content: Rc<dyn Widget> = Rc::from(content.clone_box());
        widget
            .base()
            .set_tooltip(Some(TooltipContent::Widget(content)));
    }

    /// Remove `widget`'s tooltip.
    pub fn detach(widget: &dyn Widget) {
        widget.base().set_tooltip(None);
    }

    /// `widget`'s tooltip text, if it has a text tooltip.
    pub fn text(widget: &dyn Widget) -> Option<String> {
        match widget.base().tooltip()?.body() {
            TooltipContent::Text(t) => Some(t.to_string()),
            _ => None,
        }
    }

    /// Whether `widget` has a tooltip of any kind.
    pub fn has(widget: &dyn Widget) -> bool {
        widget.base().tooltip().is_some()
    }
}

/// The tooltip a window shows above everything else. The window tells it
/// which widget is hovered; it waits, then shows that widget's tooltip.
#[derive(Clone)]
pub(crate) struct TooltipLayer(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    /// The hovered widget (its base's address) and its tooltip.
    target: RefCell<Option<(usize, TooltipContent)>>,
    /// Where the pointer was; the tooltip is placed relative to it.
    anchor: Cell<Point>,
    /// When the tooltip appeared, while it is showing.
    shown_at: Cell<Option<Instant>>,
    /// When a showing tooltip last went away because the pointer moved on.
    hidden_at: Cell<Option<Instant>>,
    /// Pressed on the target: stay hidden until the pointer leaves it.
    suppressed: Cell<bool>,
    /// Waits out the delay before showing.
    timer: RefCell<Option<Timer>>,
    line_height: Cell<f32>,
    /// The text, wrapped, from the last layout.
    lines: RefCell<Vec<String>>,
    /// Height of the title line (0 without one).
    title_height: Cell<f32>,
    /// Which side of its widget the tooltip went, and where along that edge
    /// the arrow points; `None` without an arrow.
    arrow: Cell<Option<(Side, f32)>>,
}

impl TooltipLayer {
    pub(crate) fn new() -> Self {
        TooltipLayer(Rc::new(Inner {
            base: WidgetBase::default(),
            target: RefCell::new(None),
            anchor: Cell::new(Point::ZERO),
            shown_at: Cell::new(None),
            hidden_at: Cell::new(None),
            suppressed: Cell::new(false),
            timer: RefCell::new(None),
            line_height: Cell::new(0.0),
            lines: RefCell::new(Vec::new()),
            title_height: Cell::new(0.0),
            arrow: Cell::new(None),
        }))
    }

    /// The pointer is at `at`, over the widget `target` (its id and
    /// tooltip), or over nothing with a tooltip.
    pub(crate) fn hover(&self, target: Option<(usize, TooltipContent)>, at: Point) {
        let same = {
            let current = self.0.target.borrow();
            match (&*current, &target) {
                (Some((a, _)), Some((b, _))) => a == b,
                (None, None) => true,
                _ => false,
            }
        };
        if same {
            if let Some(t) = target {
                // The content may have changed; keep following the pointer
                // until the tooltip shows.
                *self.0.target.borrow_mut() = Some(t);
                if self.0.shown_at.get().is_none() {
                    self.0.anchor.set(at);
                }
            }
            return;
        }
        self.stop_timer();
        let now = crate::ui::animation::now();
        if self.0.shown_at.take().is_some() {
            self.0.hidden_at.set(Some(now));
        }
        self.0.suppressed.set(false);
        self.0.anchor.set(at);
        let delay = target.as_ref().map(|(_, c)| c.delay());
        *self.0.target.borrow_mut() = target;
        let Some(delay) = delay else { return };
        let warm = self
            .0
            .hidden_at
            .get()
            .is_some_and(|h| now.saturating_duration_since(h) < WARM);
        if warm || delay.is_zero() {
            self.show_now();
            request_frame();
            return;
        }
        let me: Weak<Inner> = Rc::downgrade(&self.0);
        let timer = after(delay, move || {
            if let Some(me) = me.upgrade() {
                TooltipLayer(me).show_now();
            }
        });
        *self.0.timer.borrow_mut() = Some(timer);
    }

    /// Hide the tooltip until the pointer moves to another widget.
    pub(crate) fn suppress(&self) {
        self.stop_timer();
        self.0.shown_at.set(None);
        self.0.hidden_at.set(None);
        self.0.suppressed.set(true);
    }

    /// Show the hovered widget's tooltip now, without waiting.
    pub(crate) fn show_now(&self) {
        if self.0.target.borrow().is_some() && !self.0.suppressed.get() {
            self.0.shown_at.set(Some(crate::ui::animation::now()));
        }
    }

    pub(crate) fn is_showing(&self) -> bool {
        self.0.shown_at.get().is_some()
    }

    fn stop_timer(&self) {
        if let Some(timer) = self.0.timer.borrow_mut().take() {
            timer.stop();
        }
    }

    fn content(&self) -> Option<TooltipContent> {
        self.0.target.borrow().as_ref().map(|(_, c)| c.clone())
    }

    #[cfg(test)]
    fn text(&self) -> Option<Rc<str>> {
        match self.content()?.body() {
            TooltipContent::Text(t) => Some(t),
            _ => None,
        }
    }

    /// Put a box of `size` where `content` wants it, inside `area`.
    fn place(&self, content: &TooltipContent, size: Size, area: Rect) -> Rect {
        self.0.arrow.set(None);
        let beside = match content {
            TooltipContent::Styled(s) if s.tip.placement != Placement::Pointer => {
                Some((s.target.get(), s.tip.placement, s.tip.arrow))
            }
            _ => None,
        };
        match beside {
            Some((target, placement, arrow)) if target.w > 0.0 || target.h > 0.0 => {
                let gap = if arrow { GAP + ARROW } else { GAP };
                let (rect, side) = place_beside(target, size, area, placement, gap);
                if arrow {
                    self.0.arrow.set(Some((side, arrow_along(rect, target, side))));
                }
                rect
            }
            _ => place_near(self.0.anchor.get(), size, area),
        }
    }
}

impl Widget for TooltipLayer {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    /// `origin` and `constraints.max` are the window's content area; the
    /// tooltip places itself near the pointer, inside it.
    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let Some(content) = self.content().filter(|_| self.is_showing()) else {
            self.0.base.set_rect(Rect::default());
            return Size::default();
        };
        let area = Rect::new(origin, constraints.max);
        let font = theme::current().font_size * TEXT_SCALE;
        let style = content.style();
        let title = style.and_then(|s| s.title.clone());
        let title_w = title.as_ref().map_or(0.0, |s| text.measure(s, font).w);
        let title_h = if title.is_some() { text.line_height(font) + TITLE_GAP } else { 0.0 };
        self.0.title_height.set(title_h);
        let max_w = style.and_then(|s| s.max_width).unwrap_or(WIDGET_MAX_W);
        match content.body() {
            TooltipContent::Widget(w) => {
                // Measure, place, then lay out again where it ended up.
                let room = Size::new(
                    (area.w - 2.0 * (MARGIN + WIDGET_PAD)).clamp(0.0, max_w),
                    (area.h - 2.0 * (MARGIN + WIDGET_PAD) - title_h).max(0.0),
                );
                let inner = w.layout(text, origin, Constraints::loose(room));
                let size = Size::new(
                    inner.w.max(title_w) + 2.0 * WIDGET_PAD,
                    inner.h + title_h + 2.0 * WIDGET_PAD,
                );
                let rect = self.place(&content, size, area);
                let at = Point::new(rect.x + WIDGET_PAD, rect.y + WIDGET_PAD + title_h);
                w.layout(text, at, Constraints::tight(inner));
                self.0.base.set_rect(rect);
                size
            }
            TooltipContent::Text(tip) => {
                let line_h = text.line_height(font);
                self.0.line_height.set(line_h);
                let wrap_w = max_w.min(area.w - 2.0 * (MARGIN + PAD_X)).max(40.0);
                let lines = wrap(text, &tip, font, wrap_w);
                let width = lines
                    .iter()
                    .map(|l| text.measure(l, font).w)
                    .fold(title_w, f32::max);
                let size = Size::new(
                    width + 2.0 * PAD_X,
                    lines.len().max(1) as f32 * line_h + title_h + 2.0 * PAD_Y,
                );
                *self.0.lines.borrow_mut() = lines;
                let rect = self.place(&content, size, area);
                self.0.base.set_rect(rect);
                size
            }
            TooltipContent::Styled(_) => unreachable!("body() is never styled"),
        }
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let (Some(content), Some(shown)) = (self.content(), self.0.shown_at.get()) else {
            return;
        };
        let t = theme::current();
        let rect = self.rect();
        if rect.w <= 0.0 {
            return;
        }
        let k = shown.frame_elapsed().as_secs_f32() / FADE_IN.as_secs_f32();
        if k < 1.0 {
            request_frame();
        }
        let fade = |c: Color| Color {
            a: (c.a as f32 * k.clamp(0.0, 1.0)) as u8,
            ..c
        };
        let accent = content.style().is_some_and(|s| s.accent);
        let (fill, edge, ink, dim) = if accent {
            (t.accent, t.accent, t.on_accent, t.on_accent)
        } else {
            (t.surface, t.border, t.text, t.text_dim)
        };
        let radius = (t.radius - 2.0).max(2.0);
        canvas.fill_rounded_rect(rect, radius, fade(edge));
        canvas.fill_rounded_rect(rect.inset(1.0), radius - 1.0, fade(fill));
        if let Some((side, along)) = self.0.arrow.get() {
            paint_arrow(canvas, rect, side, along, fade(fill), fade(edge));
        }
        let font = t.font_size * TEXT_SCALE;
        let title_h = self.0.title_height.get();
        let has_title = title_h > 0.0;
        let pad = match content.body() {
            TooltipContent::Widget(_) => Point::new(WIDGET_PAD, WIDGET_PAD),
            _ => Point::new(PAD_X, PAD_Y),
        };
        if let Some(title) = content.style().and_then(|s| s.title.clone()) {
            canvas.draw_text(&title, Point::new(rect.x + pad.x, rect.y + pad.y), font, fade(ink));
        }
        match content.body() {
            TooltipContent::Widget(w) => {
                // Shown, not used: nothing in it looks hovered or pressed.
                let mut quiet = *input;
                quiet.mouse = None;
                quiet.pressed_at = None;
                canvas.with_clip(rect, |canvas| {
                    canvas.with_opacity(k, |canvas| w.paint(canvas, &quiet));
                });
            }
            _ => {
                // Under a title the text is the secondary part.
                let color = if has_title { dim } else { ink };
                let line_h = self.0.line_height.get();
                for (i, line) in self.0.lines.borrow().iter().enumerate() {
                    let at = Point::new(rect.x + pad.x, rect.y + pad.y + title_h + i as f32 * line_h);
                    canvas.draw_text(line, at, font, fade(color));
                }
            }
        }
    }
}

/// Place a box of `size` below-right of the pointer at `at`, flipped above
/// or left of it where it would leave `area`, and kept inside `area`.
fn place_near(at: Point, size: Size, area: Rect) -> Rect {
    let right = area.x + area.w - MARGIN;
    let bottom = area.y + area.h - MARGIN;
    let mut x = at.x + OFFSET.x;
    if x + size.w > right {
        x = right - size.w;
    }
    let mut y = at.y + OFFSET.y;
    if y + size.h > bottom {
        // Above the pointer instead.
        y = at.y - size.h - MARGIN;
    }
    let x = x.max(area.x + MARGIN);
    let y = y.max(area.y + MARGIN);
    Rect::new(Point::new(x, y), size)
}

/// Place a box of `size` on the side of `target` that `placement` asks for,
/// `gap` away from it, centered on it. Where that side has no room and the
/// opposite one has, it flips. Kept inside `area`. Returns the box and the
/// side it ended up on. `Placement::Pointer` counts as `Bottom`.
pub(crate) fn place_beside(
    target: Rect,
    size: Size,
    area: Rect,
    placement: Placement,
    gap: f32,
) -> (Rect, Side) {
    let room = |side: Side| match side {
        Side::Top => target.y - area.y - MARGIN - gap,
        Side::Bottom => area.y + area.h - MARGIN - (target.y + target.h) - gap,
        Side::Left => target.x - area.x - MARGIN - gap,
        Side::Right => area.x + area.w - MARGIN - (target.x + target.w) - gap,
    };
    let fits = |side: Side| match side {
        Side::Top | Side::Bottom => room(side) >= size.h,
        Side::Left | Side::Right => room(side) >= size.w,
    };
    let opposite = |side: Side| match side {
        Side::Top => Side::Bottom,
        Side::Bottom => Side::Top,
        Side::Left => Side::Right,
        Side::Right => Side::Left,
    };
    let side = match placement {
        Placement::Auto => [Side::Top, Side::Bottom, Side::Right, Side::Left]
            .into_iter()
            .find(|s| fits(*s))
            .unwrap_or(Side::Bottom),
        p => {
            let want = match p {
                Placement::Top => Side::Top,
                Placement::Left => Side::Left,
                Placement::Right => Side::Right,
                _ => Side::Bottom,
            };
            if !fits(want) && fits(opposite(want)) {
                opposite(want)
            } else {
                want
            }
        }
    };
    let cx = target.x + (target.w - size.w) / 2.0;
    let cy = target.y + (target.h - size.h) / 2.0;
    let (x, y) = match side {
        Side::Top => (cx, target.y - gap - size.h),
        Side::Bottom => (cx, target.y + target.h + gap),
        Side::Left => (target.x - gap - size.w, cy),
        Side::Right => (target.x + target.w + gap, cy),
    };
    let (left, top) = (area.x + MARGIN, area.y + MARGIN);
    let right = area.x + area.w - MARGIN - size.w;
    let bottom = area.y + area.h - MARGIN - size.h;
    let x = x.min(right).max(left);
    let y = y.min(bottom).max(top);
    (Rect::new(Point::new(x, y), size), side)
}

/// Where along the edge of `rect` facing `target` an arrow should point:
/// at the middle of `target`, kept clear of the rounded corners.
pub(crate) fn arrow_along(rect: Rect, target: Rect, side: Side) -> f32 {
    let inset = ARROW + 4.0;
    match side {
        Side::Top | Side::Bottom => {
            let c = target.x + target.w / 2.0;
            c.clamp(rect.x + inset, (rect.x + rect.w - inset).max(rect.x + inset))
        }
        Side::Left | Side::Right => {
            let c = target.y + target.h / 2.0;
            c.clamp(rect.y + inset, (rect.y + rect.h - inset).max(rect.y + inset))
        }
    }
}

/// Draw the arrow of a box at `rect` that sits on `side` of its widget,
/// pointing at it from `along` on the facing edge.
pub(crate) fn paint_arrow(canvas: &mut Canvas, rect: Rect, side: Side, along: f32, fill: Color, edge: Color) {
    // The tip and the two base corners, for an arrow `a` long whose base
    // sits `inset` inside the box.
    let points = |a: f32, inset: f32| match side {
        // Above the widget: the arrow hangs from the bottom edge.
        Side::Top => {
            let base = rect.y + rect.h - inset;
            [Point::new(along, base + a), Point::new(along - a, base), Point::new(along + a, base)]
        }
        Side::Bottom => {
            let base = rect.y + inset;
            [Point::new(along, base - a), Point::new(along - a, base), Point::new(along + a, base)]
        }
        Side::Left => {
            let base = rect.x + rect.w - inset;
            [Point::new(base + a, along), Point::new(base, along - a), Point::new(base, along + a)]
        }
        Side::Right => {
            let base = rect.x + inset;
            [Point::new(base - a, along), Point::new(base, along - a), Point::new(base, along + a)]
        }
    };
    let [a, b, c] = points(ARROW, 0.0);
    canvas.fill_triangle(a, b, c, edge);
    let [a, b, c] = points(ARROW - 1.0, 1.0);
    canvas.fill_triangle(a, b, c, fill);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    #[test]
    fn attach_and_detach() {
        let b = Button::new("Save");
        assert_eq!(Tooltip::text(&b), None);
        Tooltip::attach(&b, "Save the file");
        assert_eq!(Tooltip::text(&b).as_deref(), Some("Save the file"));
        Tooltip::detach(&b);
        assert_eq!(Tooltip::text(&b), None);
        Tooltip::new("styled").title("T").attach_to(&b);
        assert_eq!(Tooltip::text(&b).as_deref(), Some("styled"));
        assert!(Tooltip::has(&b));
    }

    #[test]
    fn widget_tooltips() {
        let b = Button::new("Delete");
        let alert = Alert::new("Cannot be undone.");
        Tooltip::attach_widget(&b, &alert);
        assert!(Tooltip::has(&b));
        assert_eq!(Tooltip::text(&b), None);

        let Ok(text) = Text::load_default() else { return };
        let window = Window::new("test");
        window.add(&b);
        window.begin_layout();
        window.content().layout(
            &text,
            Point::ZERO,
            Constraints::tight(Size::new(800.0, 600.0)),
        );
        let r = b.rect();
        window.pointer_moved(Some(Point::new(r.x + 4.0, r.y + 4.0)));
        let tip = window.tooltip();
        tip.show_now();
        let size = tip.layout(&text, Point::ZERO, Constraints::loose(Size::new(800.0, 600.0)));
        // The alert sits inside the tooltip, padded, and wraps to its limit.
        let (outer, inner) = (tip.rect(), alert.rect());
        assert!(size.w > 0.0 && size.w <= WIDGET_MAX_W + 2.0 * WIDGET_PAD);
        assert_eq!(inner.x, outer.x + WIDGET_PAD);
        assert_eq!(inner.y, outer.y + WIDGET_PAD);
    }

    #[test]
    fn stays_inside_the_area() {
        let area = Rect::new(Point::ZERO, Size::new(200.0, 100.0));
        let size = Size::new(80.0, 30.0);
        let r = place_near(Point::new(190.0, 90.0), size, area);
        assert!(r.x >= 0.0 && r.x + r.w <= 200.0);
        assert!(r.y >= 0.0 && r.y + r.h <= 100.0);
        // Room below-right: it goes there.
        let r = place_near(Point::new(10.0, 10.0), size, area);
        assert_eq!((r.x, r.y), (22.0, 30.0));
    }

    #[test]
    fn placed_beside_the_widget_and_flipped_when_needed() {
        let area = Rect::new(Point::ZERO, Size::new(400.0, 300.0));
        let size = Size::new(60.0, 20.0);
        let target = Rect::new(Point::new(170.0, 140.0), Size::new(60.0, 20.0));
        let (r, side) = place_beside(target, size, area, Placement::Top, 4.0);
        assert_eq!(side, Side::Top);
        assert_eq!((r.x, r.y + r.h), (170.0, 136.0));
        let (r, side) = place_beside(target, size, area, Placement::Right, 4.0);
        assert_eq!(side, Side::Right);
        assert_eq!((r.x, r.y), (234.0, 140.0));
        let (r, side) = place_beside(target, size, area, Placement::Left, 4.0);
        assert_eq!(side, Side::Left);
        assert_eq!(r.x + r.w, 166.0);

        // At the top edge, "above" has no room: it goes below.
        let top = Rect::new(Point::new(170.0, 2.0), Size::new(60.0, 20.0));
        let (r, side) = place_beside(top, size, area, Placement::Top, 4.0);
        assert_eq!(side, Side::Bottom);
        assert!(r.y >= 26.0);
        // Auto prefers above, then below.
        assert_eq!(place_beside(target, size, area, Placement::Auto, 4.0).1, Side::Top);
        assert_eq!(place_beside(top, size, area, Placement::Auto, 4.0).1, Side::Bottom);
        // Near the right edge it is pushed back inside.
        let edge = Rect::new(Point::new(390.0, 140.0), Size::new(10.0, 20.0));
        let (r, _) = place_beside(edge, size, area, Placement::Bottom, 4.0);
        assert!(r.x + r.w <= 400.0);
        // The arrow still points at the widget, clear of the corners.
        let along = arrow_along(r, edge, Side::Bottom);
        assert!(along <= r.x + r.w - ARROW && along >= r.x + ARROW);
    }

    #[test]
    fn styled_tooltips_use_their_widget_and_delay() {
        let Ok(text) = Text::load_default() else { return };
        let window = Window::new("test");
        let b = Button::new("Go");
        window.add_at(&b, 100.0, 100.0);
        Tooltip::new("A tip that is long enough to wrap onto a second line for sure")
            .title("Go")
            .placement(Placement::Bottom)
            .max_width(120.0)
            .delay(Duration::ZERO)
            .attach_to(&b);
        window.begin_layout();
        window.content().layout(&text, Point::ZERO, Constraints::tight(Size::new(600.0, 400.0)));
        let r = b.rect();
        window.pointer_moved(Some(Point::new(r.x + 2.0, r.y + 2.0)));
        let tip = window.tooltip();
        assert!(tip.is_showing()); // no delay
        tip.layout(&text, Point::ZERO, Constraints::loose(Size::new(600.0, 400.0)));
        let t = tip.rect();
        assert!(t.y >= r.y + r.h + ARROW);
        assert!(t.w <= 120.0 + 2.0 * PAD_X + 0.01);
        assert!(tip.0.lines.borrow().len() > 1);
        assert!(tip.0.title_height.get() > 0.0);
        assert!(matches!(tip.0.arrow.get(), Some((Side::Bottom, _))));
    }

    #[test]
    fn hovering_finds_the_innermost_widget_with_a_tooltip() {
        let Ok(text) = Text::load_default() else { return };
        let window = Window::new("test");
        let row = Stack::horizontal();
        let a = Button::new("A");
        let b = Button::new("B");
        row.add(&a);
        row.add(&b);
        window.add(&row);
        Tooltip::attach(&row, "row");
        Tooltip::attach(&b, "b");
        window.begin_layout();
        window.content().layout(
            &text,
            Point::ZERO,
            Constraints::tight(Size::new(400.0, 300.0)),
        );
        let tip = window.tooltip();
        let center = |r: Rect| Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);

        window.pointer_moved(Some(center(b.rect())));
        assert!(!tip.is_showing());
        tip.show_now();
        assert!(tip.is_showing());
        assert_eq!(tip.text().as_deref(), Some("b"));
        let size = tip.layout(&text, Point::ZERO, Constraints::loose(Size::new(400.0, 300.0)));
        assert!(size.w > 0.0);

        // Moving to a widget without one shows its container's, at once
        // since a tooltip was just showing.
        window.pointer_moved(Some(center(a.rect())));
        assert!(tip.is_showing());
        assert_eq!(tip.text().as_deref(), Some("row"));

        // A press hides it until the pointer moves elsewhere.
        window.hide_tooltip();
        tip.show_now();
        assert!(!tip.is_showing());

        window.pointer_moved(None);
        assert_eq!(tip.text(), None);
        // Hidden by a press, not by moving on: the next one waits again.
        window.pointer_moved(Some(center(b.rect())));
        assert!(!tip.is_showing());
    }
}
