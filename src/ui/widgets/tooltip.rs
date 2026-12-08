use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::animation::request_frame;
use crate::ui::theme;
use crate::ui::timer::{after, Timer};
use crate::ui::widget::{Constraints, Input, Widget, WidgetBase};

/// How long the pointer must rest on a widget before its tooltip shows.
const DELAY: Duration = Duration::from_millis(600);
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
const WIDGET_MAX_W: f32 = 360.0;

/// What a tooltip shows: plain text or any widget.
#[derive(Clone)]
pub(crate) enum TooltipContent {
    Text(Rc<str>),
    Widget(Rc<dyn Widget>),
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
/// It stays inside the window. `\n` starts a new line.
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
/// The widget is only shown, not used: the tooltip hides as soon as the
/// pointer leaves the widget it is attached to, so it never gets clicks or
/// keys. Keep a handle to it to update it while it shows.
pub struct Tooltip;

impl Tooltip {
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
        match widget.base().tooltip()? {
            TooltipContent::Text(t) => Some(t.to_string()),
            TooltipContent::Widget(_) => None,
        }
    }

    /// Whether `widget` has a tooltip of either kind.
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
    /// Pressed on the target: stay hidden until the pointer leaves it.
    suppressed: Cell<bool>,
    /// Waits out `DELAY` before showing.
    timer: RefCell<Option<Timer>>,
    line_height: Cell<f32>,
}

impl TooltipLayer {
    pub(crate) fn new() -> Self {
        TooltipLayer(Rc::new(Inner {
            base: WidgetBase::default(),
            target: RefCell::new(None),
            anchor: Cell::new(Point::ZERO),
            shown_at: Cell::new(None),
            suppressed: Cell::new(false),
            timer: RefCell::new(None),
            line_height: Cell::new(0.0),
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
        self.0.shown_at.set(None);
        self.0.suppressed.set(false);
        self.0.anchor.set(at);
        let waiting = target.is_some();
        *self.0.target.borrow_mut() = target;
        if waiting {
            let me: Weak<Inner> = Rc::downgrade(&self.0);
            let timer = after(DELAY, move || {
                if let Some(me) = me.upgrade() {
                    TooltipLayer(me).show_now();
                }
            });
            *self.0.timer.borrow_mut() = Some(timer);
        }
    }

    /// Hide the tooltip until the pointer moves to another widget.
    pub(crate) fn suppress(&self) {
        self.stop_timer();
        self.0.shown_at.set(None);
        self.0.suppressed.set(true);
    }

    /// Show the hovered widget's tooltip now, without waiting.
    pub(crate) fn show_now(&self) {
        if self.0.target.borrow().is_some() && !self.0.suppressed.get() {
            self.0.shown_at.set(Some(Instant::now()));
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
        match self.content()? {
            TooltipContent::Text(t) => Some(t),
            TooltipContent::Widget(_) => None,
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
        let tip = match content {
            TooltipContent::Text(tip) => tip,
            TooltipContent::Widget(w) => {
                // Measure, place, then lay out again where it ended up.
                let room = Size::new(
                    (area.w - 2.0 * (MARGIN + WIDGET_PAD)).clamp(0.0, WIDGET_MAX_W),
                    (area.h - 2.0 * (MARGIN + WIDGET_PAD)).max(0.0),
                );
                let inner = w.layout(text, origin, Constraints::loose(room));
                let size = Size::new(inner.w + 2.0 * WIDGET_PAD, inner.h + 2.0 * WIDGET_PAD);
                let rect = place_near(self.0.anchor.get(), size, area);
                let at = Point::new(rect.x + WIDGET_PAD, rect.y + WIDGET_PAD);
                w.layout(text, at, Constraints::tight(inner));
                self.0.base.set_rect(rect);
                return size;
            }
        };
        let font = theme::current().font_size * TEXT_SCALE;
        let line_h = text.line_height(font);
        self.0.line_height.set(line_h);
        let lines = tip.split('\n').count().max(1) as f32;
        let width = tip
            .split('\n')
            .map(|l| text.measure(l, font).w)
            .fold(0.0, f32::max);
        let size = Size::new(width + 2.0 * PAD_X, lines * line_h + 2.0 * PAD_Y);
        let rect = place_near(self.0.anchor.get(), size, area);
        self.0.base.set_rect(rect);
        size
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
        let k = shown.elapsed().as_secs_f32() / FADE_IN.as_secs_f32();
        if k < 1.0 {
            request_frame();
        }
        let fade = |c: Color| Color {
            a: (c.a as f32 * k.clamp(0.0, 1.0)) as u8,
            ..c
        };
        let radius = (t.radius - 2.0).max(2.0);
        canvas.fill_rounded_rect(rect, radius, fade(t.border));
        canvas.fill_rounded_rect(rect.inset(1.0), radius - 1.0, fade(t.surface));
        let tip = match content {
            TooltipContent::Text(tip) => tip,
            TooltipContent::Widget(w) => {
                // Shown, not used: nothing in it looks hovered or pressed.
                let mut quiet = *input;
                quiet.mouse = None;
                quiet.pressed_at = None;
                canvas.with_clip(rect, |canvas| {
                    canvas.with_opacity(k, |canvas| w.paint(canvas, &quiet));
                });
                return;
            }
        };
        let line_h = self.0.line_height.get();
        for (i, line) in tip.split('\n').enumerate() {
            let at = Point::new(rect.x + PAD_X, rect.y + PAD_Y + i as f32 * line_h);
            canvas.draw_text(line, at, t.font_size * TEXT_SCALE, fade(t.text));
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
        tip.show_now();
        assert!(tip.is_showing());
        assert_eq!(tip.text().as_deref(), Some("b"));
        let size = tip.layout(&text, Point::ZERO, Constraints::loose(Size::new(400.0, 300.0)));
        assert!(size.w > 0.0);

        // Moving to a widget without one shows its container's.
        window.pointer_moved(Some(center(a.rect())));
        assert!(!tip.is_showing());
        assert_eq!(tip.text().as_deref(), Some("row"));

        // A press hides it until the pointer moves elsewhere.
        tip.show_now();
        window.hide_tooltip();
        tip.show_now();
        assert!(!tip.is_showing());

        window.pointer_moved(None);
        assert_eq!(tip.text(), None);
    }
}
