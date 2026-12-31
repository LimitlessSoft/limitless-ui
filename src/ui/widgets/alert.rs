use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessLive, AccessNode, AccessRole};
use crate::ui::animation::request_frame;
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::timer::{self, Timer};
use crate::ui::widget::{Action, Constraints, Input, Sizing, Widget, WidgetBase};
use crate::ui::widgets::display_kit;

/// Space between the edge and the content.
const PAD: f32 = 12.0;
/// Size of the kind's icon.
const ICON: f32 = 16.0;
/// Space between the icon, the text and the close button.
const GAP: f32 = 10.0;
/// Size of the close button.
const CLOSE: f32 = 20.0;
/// Space between the title and the message.
const TITLE_GAP: f32 = 2.0;
/// Widest an alert grows when its container sets no limit.
const MAX_W: f32 = 480.0;
/// How strongly the background shows the kind's color.
const TINT_ALPHA: u8 = 0x22;
/// How strongly the border shows the kind's color.
const BORDER_ALPHA: u8 = 0x90;
/// Space between the edge and the content in a compact alert.
const COMPACT_PAD: f32 = 7.0;
/// Height of the action buttons, space above them and between them.
const ACTION_H: f32 = 26.0;
const ACTION_GAP: f32 = 8.0;
/// Space left and right of an action button's text.
const ACTION_PAD: f32 = 10.0;
/// Width of the stripe on the left of an `AlertStyle::Accent` alert.
const STRIPE: f32 = 4.0;
/// Height of the auto-dismiss countdown bar.
const COUNTDOWN: f32 = 2.0;

/// How an alert is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AlertStyle {
    /// Tinted background and a colored border.
    #[default]
    Subtle,
    /// Solid in the kind's color, with white or black text.
    Filled,
    /// A colored border on the plain surface.
    Outline,
    /// The plain surface with a colored stripe down the left edge.
    Accent,
}

/// What an alert is about; decides its color and icon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AlertKind {
    #[default]
    Info,
    Success,
    Warning,
    Error,
}

impl AlertKind {
    fn color(self) -> Color {
        match self {
            AlertKind::Info => theme::current().accent,
            AlertKind::Success => Color::rgb(0x3FB950),
            AlertKind::Warning => Color::rgb(0xD29922),
            AlertKind::Error => Color::rgb(0xF85149),
        }
    }

    fn icon(self) -> Icon {
        match self {
            AlertKind::Info => Icon::Info,
            AlertKind::Success => Icon::Check,
            AlertKind::Warning => Icon::Warning,
            AlertKind::Error => Icon::Error,
        }
    }
}

type CloseFn = Box<dyn FnMut(&Alert)>;

/// A button drawn at the bottom of an alert.
struct AlertAction {
    label: String,
    run: Rc<RefCell<CloseFn>>,
    /// Where it was laid out.
    rect: Cell<Rect>,
}

/// A banner inside the layout that tells the user something: an icon, an
/// optional title, and a message that wraps to the width it is given.
///
/// ```ignore
/// let alert = Alert::new("Your trial ends in 3 days.")
///     .title("Heads up")
///     .kind(AlertKind::Warning)
///     .closable(true);
/// alert.on_close(|_| println!("dismissed"));
/// list.add(&alert);
/// ```
///
/// A closable alert has an "×" button that hides it (see
/// [`Widget::set_visible`]); show it again with `set_visible(true)`.
///
/// Alerts can carry action buttons, be `compact` (the title runs into the
/// message on one line), close themselves after a while (`auto_dismiss`,
/// paused while the pointer is over them) and come in several styles.
///
/// ```ignore
/// let update = Alert::new("Version 2.1 is ready.")
///     .title("Update")
///     .style(AlertStyle::Accent)
///     .action("Restart now", |a| a.close())
///     .action("Later", |a| a.close());
/// let saved = Alert::new("Saved.").kind(AlertKind::Success).compact(true)
///     .auto_dismiss(Duration::from_secs(5));
/// ```
///
/// Cloning gives another handle to the same alert, not a copy.
#[derive(Clone)]
pub struct Alert(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    title: RefCell<String>,
    message: RefCell<String>,
    kind: Cell<AlertKind>,
    /// `Some`: overrides the kind's icon.
    icon: Cell<Option<Icon>>,
    closable: Cell<bool>,
    on_close: RefCell<Option<CloseFn>>,
    style: Cell<AlertStyle>,
    compact: Cell<bool>,
    show_icon: Cell<bool>,
    width: Cell<Sizing>,
    actions: RefCell<Vec<AlertAction>>,
    /// Close after this long on screen.
    auto_dismiss: Cell<Option<Duration>>,
    /// When it closes, while counting down.
    deadline: Cell<Option<Instant>>,
    /// Time left while paused (pointer over the alert).
    paused_left: Cell<Option<Duration>>,
    timer: RefCell<Option<Timer>>,
    /// The text, wrapped in the last layout: byte ranges of `wrapped`.
    lines: RefCell<Vec<(usize, usize)>>,
    /// What was wrapped: the message, or in a compact alert the title and
    /// the message on one line.
    wrapped: RefCell<String>,
    line_height: Cell<f32>,
}

impl Alert {
    pub fn new(message: impl Into<String>) -> Self {
        Alert(Rc::new(Inner {
            base: WidgetBase::default(),
            title: RefCell::new(String::new()),
            message: RefCell::new(message.into()),
            kind: Cell::new(AlertKind::default()),
            icon: Cell::new(None),
            closable: Cell::new(false),
            on_close: RefCell::new(None),
            style: Cell::new(AlertStyle::default()),
            compact: Cell::new(false),
            show_icon: Cell::new(true),
            width: Cell::new(Sizing::Fit),
            actions: RefCell::new(Vec::new()),
            auto_dismiss: Cell::new(None),
            deadline: Cell::new(None),
            paused_left: Cell::new(None),
            timer: RefCell::new(None),
            lines: RefCell::new(Vec::new()),
            wrapped: RefCell::new(String::new()),
            line_height: Cell::new(0.0),
        }))
    }

    /// Info (the default), success, warning or error.
    pub fn kind(self, kind: AlertKind) -> Self {
        self.set_kind(kind);
        self
    }

    /// A line above the message.
    pub fn title(self, title: impl Into<String>) -> Self {
        self.set_title(title);
        self
    }

    /// An icon of your own instead of the kind's.
    pub fn icon(self, icon: Icon) -> Self {
        self.0.icon.set(Some(icon));
        self
    }

    /// Show an "×" button that hides the alert.
    pub fn closable(self, on: bool) -> Self {
        self.0.closable.set(on);
        self
    }

    /// Subtle (default), filled, outline or accent stripe.
    pub fn style(self, style: AlertStyle) -> Self {
        self.0.style.set(style);
        self
    }

    /// Less padding, and the title runs into the message instead of
    /// sitting on a line of its own.
    pub fn compact(self, on: bool) -> Self {
        self.0.compact.set(on);
        self
    }

    /// How wide the alert is (default `Sizing::Fit`: as wide as its text).
    pub fn width(self, sizing: Sizing) -> Self {
        self.0.width.set(sizing);
        self
    }

    /// Show the kind's icon (default true).
    pub fn show_icon(self, on: bool) -> Self {
        self.0.show_icon.set(on);
        self
    }

    /// Add a button under the message that runs `f`; the first one added
    /// is filled, the others outlined.
    pub fn action(self, label: impl Into<String>, f: impl FnMut(&Alert) + 'static) -> Self {
        self.add_action(label, f);
        self
    }

    /// Close by itself after `after` on screen, with a thin bar counting
    /// down. The countdown pauses while the pointer is over the alert and
    /// starts again each time it is shown.
    pub fn auto_dismiss(self, after: Duration) -> Self {
        self.0.auto_dismiss.set(Some(after));
        self
    }

    /// Add an action button (see [`Alert::action`]).
    pub fn add_action(&self, label: impl Into<String>, f: impl FnMut(&Alert) + 'static) {
        self.0.actions.borrow_mut().push(AlertAction {
            label: label.into(),
            run: Rc::new(RefCell::new(Box::new(f))),
            rect: Cell::new(Rect::default()),
        });
    }

    /// Remove all action buttons.
    pub fn clear_actions(&self) {
        self.0.actions.borrow_mut().clear();
    }

    /// Run action `index` as its button does; false if there is none.
    pub fn run_action(&self, index: usize) -> bool {
        let run = self.0.actions.borrow().get(index).map(|a| a.run.clone());
        match run {
            Some(run) => {
                if let Ok(mut f) = run.try_borrow_mut() {
                    f(self);
                }
                true
            }
            None => false,
        }
    }

    pub fn set_style(&self, style: AlertStyle) {
        self.0.style.set(style);
    }

    /// Change the auto-dismiss delay; `None` turns it off.
    pub fn set_auto_dismiss(&self, after: Option<Duration>) {
        self.0.auto_dismiss.set(after);
        self.stop_countdown();
    }

    /// How much of the auto-dismiss time is left (0..=1), if counting.
    pub fn countdown(&self) -> Option<f32> {
        let total = self.0.auto_dismiss.get()?.as_secs_f32().max(f32::MIN_POSITIVE);
        let left = match (self.0.deadline.get(), self.0.paused_left.get()) {
            (Some(d), _) => d.saturating_duration_since(crate::ui::animation::now()),
            (None, Some(left)) => left,
            (None, None) => return None,
        };
        Some((left.as_secs_f32() / total).clamp(0.0, 1.0))
    }

    fn stop_countdown(&self) {
        self.0.deadline.set(None);
        self.0.paused_left.set(None);
        if let Some(t) = self.0.timer.borrow_mut().take() {
            t.stop();
        }
    }

    /// Count down `left`, then close.
    fn start_countdown(&self, left: Duration) {
        self.stop_countdown();
        self.0.deadline.set(Some(crate::ui::animation::now() + left));
        let weak: Weak<Inner> = Rc::downgrade(&self.0);
        let timer = timer::after(left, move || {
            if let Some(inner) = weak.upgrade() {
                inner.timer.borrow_mut().take();
                Alert(inner).close();
            }
        });
        *self.0.timer.borrow_mut() = Some(timer);
    }

    /// Start, pause or resume the countdown for this frame.
    fn tick_countdown(&self, hover: bool) {
        let Some(total) = self.0.auto_dismiss.get() else { return };
        match (self.0.deadline.get(), self.0.paused_left.get()) {
            (None, None) => self.start_countdown(total),
            (Some(d), _) if hover => {
                let left = d.saturating_duration_since(crate::ui::animation::now());
                self.stop_countdown();
                self.0.paused_left.set(Some(left));
            }
            (None, Some(left)) if !hover => self.start_countdown(left),
            _ => {}
        }
    }

    fn pad(&self) -> f32 {
        if self.0.compact.get() {
            COMPACT_PAD
        } else {
            PAD
        }
    }

    fn icon_w(&self) -> f32 {
        if self.0.show_icon.get() {
            ICON + GAP
        } else {
            0.0
        }
    }

    pub fn set_kind(&self, kind: AlertKind) {
        self.0.kind.set(kind);
    }

    pub fn get_kind(&self) -> AlertKind {
        self.0.kind.get()
    }

    /// Change the title; "" removes it.
    pub fn set_title(&self, title: impl Into<String>) {
        *self.0.title.borrow_mut() = title.into();
    }

    pub fn set_message(&self, message: impl Into<String>) {
        *self.0.message.borrow_mut() = message.into();
    }

    pub fn message(&self) -> String {
        self.0.message.borrow().clone()
    }

    /// Run `f` after the close button hides the alert.
    pub fn on_close(&self, f: impl FnMut(&Alert) + 'static) {
        *self.0.on_close.borrow_mut() = Some(Box::new(f));
    }

    /// Hide it and run `on_close`, as the close button does.
    pub fn close(&self) {
        self.stop_countdown();
        self.set_visible(false);
        // Take the handler out while it runs, so it may call `on_close` itself.
        let Some(mut f) = self.0.on_close.borrow_mut().take() else {
            return;
        };
        f(self);
        let mut slot = self.0.on_close.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }

    fn color(&self) -> Color {
        self.0.kind.get().color()
    }

    /// Where the close button is, if there is one.
    fn close_rect(&self) -> Option<Rect> {
        if !self.0.closable.get() {
            return None;
        }
        let r = self.rect();
        let pad = self.pad();
        Some(Rect::new(
            Point::new(r.x + r.w - pad / 2.0 - CLOSE, r.y + (pad / 2.0).min((r.h - CLOSE) / 2.0)),
            Size::new(CLOSE, CLOSE),
        ))
    }

    /// Width taken by everything but the text.
    fn chrome_w(&self) -> f32 {
        let pad = self.pad();
        let close = if self.0.closable.get() { GAP + CLOSE - pad / 2.0 } else { 0.0 };
        let stripe = if self.0.style.get() == AlertStyle::Accent { STRIPE } else { 0.0 };
        2.0 * pad + self.icon_w() + close + stripe
    }

    /// Where the text starts.
    fn text_x(&self) -> f32 {
        let stripe = if self.0.style.get() == AlertStyle::Accent { STRIPE } else { 0.0 };
        self.rect().x + self.pad() + stripe + self.icon_w()
    }
}

impl Widget for Alert {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let kind = self.get_kind();
        let urgent = matches!(kind, AlertKind::Warning | AlertKind::Error);
        let title = self.0.title.borrow().clone();
        let (name, more) = if title.is_empty() { (self.message(), String::new()) } else { (title, self.message()) };
        let mut node = AccessNode::new(if urgent { AccessRole::Alert } else { AccessRole::Status })
            .name(name)
            .description(more)
            .value(format!("{kind:?}"))
            .live(if urgent { AccessLive::Assertive } else { AccessLive::Polite });
        for (i, action) in self.0.actions.borrow().iter().enumerate() {
            let button = AccessNode::new(AccessRole::Button).name(&action.label).rect(action.rect.get()).clickable();
            node.push_part(i as u64 + 1, button);
        }
        if let Some(rect) = self.close_rect() {
            node.push_part(0, AccessNode::new(AccessRole::Button).name("Close").rect(rect).clickable());
        }
        Some(node)
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let font = theme::current().font_size;
        let line_h = text.line_height(font);
        let pad = self.pad();
        let bold = display_kit::bold_extra(font);
        let avail = match self.0.width.get() {
            Sizing::Fixed(v) => v.min(constraints.max.w),
            _ if constraints.max.w.is_finite() => constraints.max.w,
            _ => MAX_W,
        };
        let chrome = self.chrome_w();
        let text_max = (avail - chrome - bold).max(40.0);
        let title = self.0.title.borrow();
        let compact = self.0.compact.get();
        let wrapped = if compact && !title.is_empty() {
            format!("{} {}", title, self.0.message.borrow())
        } else {
            self.0.message.borrow().clone()
        };
        let lines = display_kit::wrap_ranges(text, &wrapped, font, text_max);
        let mut text_w = lines.iter().map(|&(a, b)| text.measure(&wrapped[a..b], font).w + bold).fold(0.0, f32::max);
        let mut text_h = lines.len() as f32 * line_h;
        if !title.is_empty() && !compact {
            text_w = text_w.max(text.measure(&title, font).w + bold);
            text_h += line_h + TITLE_GAP;
        }
        // Action buttons in a row under the text.
        let actions = self.0.actions.borrow();
        if !actions.is_empty() {
            let mut x = 0.0;
            for a in actions.iter() {
                x += text.measure(&a.label, font).w + 2.0 * ACTION_PAD + ACTION_GAP;
            }
            text_w = text_w.max(x - ACTION_GAP);
            text_h += ACTION_GAP + ACTION_H;
        }
        let content_h = text_h.max(ICON).max(if self.0.closable.get() { CLOSE - pad } else { 0.0 });
        let natural = Size::new(text_w.min(text_max + bold) + chrome, content_h + 2.0 * pad);
        let w = match self.0.width.get() {
            Sizing::Fixed(v) => v,
            Sizing::Fill if constraints.max.w.is_finite() => constraints.max.w,
            _ => natural.w,
        };
        let size = constraints.constrain(Size::new(w, natural.h));
        self.0.base.set_rect(Rect::new(origin, size));
        if !actions.is_empty() {
            let mut x = self.text_x();
            let y = origin.y + size.h - pad - ACTION_H;
            for a in actions.iter() {
                let w = text.measure(&a.label, font).w + 2.0 * ACTION_PAD;
                a.rect.set(Rect::new(Point::new(x, y), Size::new(w, ACTION_H)));
                x += w + ACTION_GAP;
            }
        }
        *self.0.lines.borrow_mut() = lines;
        *self.0.wrapped.borrow_mut() = wrapped;
        self.0.line_height.set(line_h);
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let r = self.rect();
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let t = theme::current();
        let color = self.color();
        let radius = t.radius;
        let inner = r.inset(1.0);
        let inner_radius = (radius - 1.0).max(0.0);
        let style = self.0.style.get();
        let hover = input.mouse.is_some_and(|p| r.contains(p));
        let (fg, accent) = match style {
            AlertStyle::Subtle => {
                canvas.fill_rounded_rect(r, radius, Color { a: BORDER_ALPHA, ..color });
                canvas.fill_rounded_rect(inner, inner_radius, t.surface);
                canvas.fill_rounded_rect(inner, inner_radius, Color { a: TINT_ALPHA, ..color });
                (t.text, color)
            }
            AlertStyle::Filled => {
                canvas.fill_rounded_rect(r, radius, color);
                let fg = display_kit::contrast(color);
                (fg, fg)
            }
            AlertStyle::Outline => {
                canvas.fill_rounded_rect(r, radius, t.surface);
                display_kit::ring(canvas, r, radius, 1.0, color);
                (t.text, color)
            }
            AlertStyle::Accent => {
                canvas.fill_rounded_rect(r, radius, t.border);
                canvas.fill_rounded_rect(inner, inner_radius, t.surface);
                canvas.with_clip(Rect::new(r.origin(), Size::new(STRIPE, r.h)), |canvas| {
                    canvas.fill_rounded_rect(r, radius, color);
                });
                (t.text, color)
            }
        };

        let pad = self.pad();
        let font = t.font_size;
        let line_h = self.0.line_height.get();
        if self.0.show_icon.get() {
            let icon = self.0.icon.get().unwrap_or_else(|| self.0.kind.get().icon());
            // Centered on the first line of text.
            let icon_y = r.y + pad + (line_h - ICON).max(0.0) / 2.0;
            let icon_area = Rect::new(Point::new(self.text_x() - GAP - ICON, icon_y), Size::new(ICON, ICON));
            icons::draw(canvas, icon, icon_area, accent);
        }

        let text_x = self.text_x();
        let close_w = if self.0.closable.get() { GAP + CLOSE - pad / 2.0 } else { 0.0 };
        let text_clip =
            Rect::new(Point::new(text_x, r.y), Size::new((r.x + r.w - pad - close_w - text_x + 2.0).max(0.0), r.h));
        let mut y = r.y + pad;
        let compact = self.0.compact.get();
        canvas.with_clip(text_clip, |canvas| {
            let title = self.0.title.borrow();
            if !title.is_empty() && !compact {
                display_kit::draw_text(canvas, &title, Point::new(text_x, y), font, accent, true);
                y += line_h + TITLE_GAP;
            }
            // In a compact alert the title is the start of the wrapped text.
            let title_end = if compact && !title.is_empty() { title.len() } else { 0 };
            let wrapped = self.0.wrapped.borrow();
            for &(a, b) in self.0.lines.borrow().iter() {
                let mut x = text_x;
                if a < title_end {
                    let cut = b.min(title_end);
                    let part = &wrapped[a..cut];
                    display_kit::draw_text(canvas, part, Point::new(x, y), font, accent, true);
                    x += canvas.text().measure(part, font).w + display_kit::bold_extra(font);
                    if cut < b {
                        canvas.draw_text(&wrapped[cut..b], Point::new(x, y), font, fg);
                    }
                } else {
                    canvas.draw_text(&display_kit::wrapped_line(&wrapped, (a, b)), Point::new(x, y), font, fg);
                }
                y += line_h;
            }
        });

        for (i, a) in self.0.actions.borrow().iter().enumerate() {
            let b = a.rect.get();
            let over = input.mouse.is_some_and(|p| b.contains(p));
            let text_color = if i == 0 {
                canvas.fill_rounded_rect(b, radius.min(b.h / 2.0), accent);
                if over {
                    canvas.fill_rounded_rect(b, radius.min(b.h / 2.0), Color { a: 0x30, ..Color::rgb(0xFFFFFF) });
                }
                display_kit::contrast(accent)
            } else {
                if over {
                    canvas.fill_rounded_rect(b, radius.min(b.h / 2.0), Color { a: 0x30, ..accent });
                }
                display_kit::ring(canvas, b, radius.min(b.h / 2.0), 1.0, accent);
                if style == AlertStyle::Filled {
                    fg
                } else {
                    t.text
                }
            };
            let w = canvas.text().measure(&a.label, font).w;
            let pos = Point::new(b.x + (b.w - w) / 2.0, b.y + (b.h - line_h) / 2.0);
            canvas.draw_text(&a.label, pos, font, text_color);
        }

        if let Some(close) = self.close_rect() {
            let over = input.mouse.is_some_and(|p| close.contains(p));
            if over {
                canvas.fill_rounded_rect(close, radius.min(CLOSE / 2.0), Color { a: 0x40, ..t.hover });
            }
            let dim = if style == AlertStyle::Filled { fg } else { t.text_dim };
            icons::draw(canvas, Icon::Close, close.inset(5.0), if over { fg } else { dim });
        }

        self.tick_countdown(hover);
        if let Some(left) = self.countdown() {
            let bar = Rect::new(
                Point::new(r.x + radius / 2.0, r.y + r.h - COUNTDOWN - 1.0),
                Size::new((r.w - radius) * left, COUNTDOWN),
            );
            canvas.fill_rounded_rect(bar, COUNTDOWN / 2.0, Color { a: 0xC0, ..accent });
            if self.0.deadline.get().is_some() {
                request_frame();
            }
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        if let Some(close) = self.close_rect() {
            if close.contains(press) && close.contains(release) {
                let alert = self.clone();
                out.push(Box::new(move || alert.close()));
                return;
            }
        }
        for (i, a) in self.0.actions.borrow().iter().enumerate() {
            let b = a.rect.get();
            if b.contains(press) && b.contains(release) {
                let alert = self.clone();
                out.push(Box::new(move || {
                    alert.run_action(i);
                }));
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_to_the_width_given() {
        let Ok(text) = Text::load_default() else { return };
        let alert = Alert::new("A fairly long message that will not fit on one narrow line at all").title("Title");
        let size = alert.layout(&text, Point::ZERO, Constraints::loose(Size::new(220.0, 1000.0)));
        assert!(size.w <= 220.0);
        assert!(alert.0.lines.borrow().len() > 1);
        let one = Alert::new("Short");
        let small = one.layout(&text, Point::ZERO, Constraints::loose(Size::new(600.0, 1000.0)));
        assert!(small.h < size.h && small.w < 600.0);
    }

    #[test]
    fn close_button_hides_and_calls_back() {
        let Ok(text) = Text::load_default() else { return };
        let alert = Alert::new("Saved").kind(AlertKind::Success).closable(true);
        let closed = Rc::new(Cell::new(0));
        let c = closed.clone();
        alert.on_close(move |_| c.set(c.get() + 1));
        alert.layout(&text, Point::ZERO, Constraints::loose(Size::new(400.0, 400.0)));
        let mut out = Vec::new();
        alert.click(Point::new(PAD + 1.0, PAD + 1.0), Point::new(PAD + 1.0, PAD + 1.0), &mut out);
        assert!(out.is_empty()); // not on the button
        let b = alert.close_rect().unwrap();
        let mid = Point::new(b.x + b.w / 2.0, b.y + b.h / 2.0);
        alert.click(mid, mid, &mut out);
        for action in out {
            action();
        }
        assert!(!alert.is_visible());
        assert_eq!(closed.get(), 1);
        assert!(Alert::new("x").close_rect().is_none());
    }

    #[test]
    fn actions_and_compact() {
        let Ok(text) = Text::load_default() else { return };
        let hits = Rc::new(Cell::new(0));
        let h = hits.clone();
        let alert = Alert::new("Update ready").action("Restart", move |_| h.set(h.get() + 1)).action("Later", |_| {});
        let plain = Alert::new("Update ready");
        let c = Constraints::loose(Size::new(400.0, 400.0));
        let with = alert.layout(&text, Point::ZERO, c);
        let without = plain.layout(&text, Point::ZERO, c);
        assert!(with.h > without.h);
        let b = alert.0.actions.borrow()[0].rect.get();
        assert!(b.y + b.h <= with.h);
        let mid = Point::new(b.x + b.w / 2.0, b.y + b.h / 2.0);
        let mut out = Vec::new();
        alert.click(mid, mid, &mut out);
        for action in out {
            action();
        }
        assert_eq!(hits.get(), 1);
        assert!(!alert.run_action(5));

        let tall = Alert::new("Saved").title("Done").layout(&text, Point::ZERO, c);
        let compact = Alert::new("Saved").title("Done").compact(true).layout(&text, Point::ZERO, c);
        assert!(compact.h < tall.h);
    }

    #[test]
    fn countdown_pauses_on_hover() {
        let alert = Alert::new("x").auto_dismiss(Duration::from_secs(10));
        assert!(alert.countdown().is_none());
        alert.tick_countdown(false);
        let left = alert.countdown().unwrap();
        assert!(left > 0.9 && left <= 1.0);
        alert.tick_countdown(true);
        assert!(alert.0.deadline.get().is_none() && alert.0.paused_left.get().is_some());
        alert.close();
        assert!(alert.countdown().is_none());
    }
}
