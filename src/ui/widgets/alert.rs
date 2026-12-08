use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Widget, WidgetBase};
use crate::ui::widgets::toast::wrap;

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
    /// The message, wrapped to lines in the last layout.
    lines: RefCell<Vec<String>>,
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
            lines: RefCell::new(Vec::new()),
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
        Some(Rect::new(
            Point::new(r.x + r.w - PAD / 2.0 - CLOSE, r.y + PAD / 2.0),
            Size::new(CLOSE, CLOSE),
        ))
    }

    /// Width taken by everything but the text.
    fn chrome_w(&self) -> f32 {
        let close = if self.0.closable.get() { GAP + CLOSE - PAD / 2.0 } else { 0.0 };
        2.0 * PAD + ICON + GAP + close
    }
}

impl Widget for Alert {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let font = theme::current().font_size;
        let line_h = text.line_height(font);
        let avail = if constraints.max.w.is_finite() { constraints.max.w } else { MAX_W };
        let chrome = self.chrome_w();
        let text_max = (avail - chrome).max(40.0);
        let lines = wrap(text, &self.0.message.borrow(), font, text_max);
        let title = self.0.title.borrow();
        let mut text_w = lines.iter().map(|l| text.measure(l, font).w).fold(0.0, f32::max);
        let mut text_h = lines.len() as f32 * line_h;
        if !title.is_empty() {
            text_w = text_w.max(text.measure(&title, font).w);
            text_h += line_h + TITLE_GAP;
        }
        let content_h = text_h.max(ICON).max(if self.0.closable.get() { CLOSE - PAD } else { 0.0 });
        let natural = Size::new(text_w.min(text_max) + chrome, content_h + 2.0 * PAD);
        let size = constraints.constrain(natural);
        self.0.base.set_rect(Rect::new(origin, size));
        *self.0.lines.borrow_mut() = lines;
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
        canvas.fill_rounded_rect(r, radius, Color { a: BORDER_ALPHA, ..color });
        let inner = r.inset(1.0);
        let inner_radius = (radius - 1.0).max(0.0);
        canvas.fill_rounded_rect(inner, inner_radius, t.surface);
        canvas.fill_rounded_rect(inner, inner_radius, Color { a: TINT_ALPHA, ..color });

        let line_h = self.0.line_height.get();
        let icon = self.0.icon.get().unwrap_or_else(|| self.0.kind.get().icon());
        // Centered on the first line of text.
        let icon_y = r.y + PAD + (line_h - ICON).max(0.0) / 2.0;
        let icon_area = Rect::new(Point::new(r.x + PAD, icon_y), Size::new(ICON, ICON));
        icons::draw(canvas, icon, icon_area, color);

        let text_x = r.x + PAD + ICON + GAP;
        let text_clip = Rect::new(
            Point::new(text_x, r.y),
            Size::new((r.w - self.chrome_w()).max(0.0), r.h),
        );
        let mut y = r.y + PAD;
        canvas.with_clip(text_clip, |canvas| {
            let title = self.0.title.borrow();
            if !title.is_empty() {
                canvas.draw_text(&title, Point::new(text_x, y), t.font_size, color);
                y += line_h + TITLE_GAP;
            }
            for line in self.0.lines.borrow().iter() {
                canvas.draw_text(line, Point::new(text_x, y), t.font_size, t.text);
                y += line_h;
            }
        });

        if let Some(close) = self.close_rect() {
            let hover = input.mouse.is_some_and(|p| close.contains(p));
            if hover {
                canvas.fill_rounded_rect(close, radius.min(CLOSE / 2.0), t.hover);
            }
            let fg = if hover { t.text } else { t.text_dim };
            icons::draw(canvas, Icon::Close, close.inset(5.0), fg);
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        if let Some(close) = self.close_rect() {
            if close.contains(press) && close.contains(release) {
                let alert = self.clone();
                out.push(Box::new(move || alert.close()));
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
        let alert = Alert::new("A fairly long message that will not fit on one narrow line at all")
            .title("Title");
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
}
