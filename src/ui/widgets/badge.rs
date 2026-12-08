use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::theme;
use crate::ui::widget::{Constraints, Input, Widget, WidgetBase};

/// Badge text size, as a share of the theme's font size.
const TEXT_SCALE: f32 = 0.85;
/// Space left and right of the text.
const PAD_X: f32 = 7.0;
/// Space above and below the text.
const PAD_Y: f32 = 1.0;
/// Diameter of a dot badge.
const DOT: f32 = 8.0;
/// How strongly a subtle badge's background shows its color.
const SUBTLE_ALPHA: u8 = 0x40;

/// What a badge is about; decides its color.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BadgeKind {
    /// Gray, for plain tags.
    Neutral,
    /// The theme's accent color.
    #[default]
    Accent,
    Success,
    Warning,
    Error,
}

impl BadgeKind {
    fn color(self) -> Color {
        let theme = theme::current();
        match self {
            BadgeKind::Neutral => theme.button,
            BadgeKind::Accent => theme.accent,
            BadgeKind::Success => Color::rgb(0x3FB950),
            BadgeKind::Warning => Color::rgb(0xD29922),
            BadgeKind::Error => Color::rgb(0xF85149),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Content {
    Text,
    /// A number, shown as `max+` above `max`; hidden at zero.
    Count { value: u32, max: u32 },
    Dot,
}

/// A small pill with a label or a number, like "Beta" or "3".
///
/// ```ignore
/// let tag = Badge::new("Beta").kind(BadgeKind::Warning);
/// let unread = Badge::count(120); // shows "99+"
/// unread.set_count(0);            // hides until the count is above zero
/// let online = Badge::dot().kind(BadgeKind::Success);
/// ```
///
/// Attach one to any widget to show it over that widget's top-right
/// corner, e.g. an unread count on a button. Keep a handle to update it.
///
/// ```ignore
/// let inbox = Button::new("").with_icon(Icon::Bell);
/// let unread = Badge::count(3).kind(BadgeKind::Error);
/// unread.attach(&inbox);
/// unread.set_count(4); // the button's badge updates
/// ```
///
/// `subtle(true)` tints the background and colors the text instead of
/// filling the pill solid.
///
/// Cloning gives another handle to the same badge, not a copy.
#[derive(Clone)]
pub struct Badge(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    content: Cell<Content>,
    text: RefCell<String>,
    kind: Cell<BadgeKind>,
    /// `Some`: overrides the kind's color.
    color: Cell<Option<Color>>,
    subtle: Cell<bool>,
}

impl Badge {
    /// A badge with a label.
    pub fn new(text: impl Into<String>) -> Self {
        Self::with(Content::Text, text.into())
    }

    /// A badge with a number, shown as "99+" above 99 (see [`Badge::max`])
    /// and hidden at zero.
    pub fn count(value: u32) -> Self {
        Self::with(Content::Count { value, max: 99 }, String::new())
    }

    /// A small dot with no text, e.g. for "online" or "unsaved".
    pub fn dot() -> Self {
        Self::with(Content::Dot, String::new())
    }

    fn with(content: Content, text: String) -> Self {
        Badge(Rc::new(Inner {
            base: WidgetBase::default(),
            content: Cell::new(content),
            text: RefCell::new(text),
            kind: Cell::new(BadgeKind::default()),
            color: Cell::new(None),
            subtle: Cell::new(false),
        }))
    }

    pub fn kind(self, kind: BadgeKind) -> Self {
        self.set_kind(kind);
        self
    }

    /// A color of your own instead of the kind's.
    pub fn color(self, color: Color) -> Self {
        self.0.color.set(Some(color));
        self
    }

    /// Tinted background and colored text instead of a solid fill.
    pub fn subtle(self, on: bool) -> Self {
        self.0.subtle.set(on);
        self
    }

    /// Largest number a count badge shows before switching to "max+".
    pub fn max(self, max: u32) -> Self {
        if let Content::Count { value, .. } = self.0.content.get() {
            self.0.content.set(Content::Count { value, max: max.max(1) });
        }
        self
    }

    pub fn set_kind(&self, kind: BadgeKind) {
        self.0.kind.set(kind);
    }

    /// Change the label; turns a count or dot badge into a text one.
    pub fn set_text(&self, text: impl Into<String>) {
        *self.0.text.borrow_mut() = text.into();
        self.0.content.set(Content::Text);
    }

    /// Change the number; turns a text or dot badge into a count one.
    pub fn set_count(&self, value: u32) {
        let max = match self.0.content.get() {
            Content::Count { max, .. } => max,
            _ => 99,
        };
        self.0.content.set(Content::Count { value, max });
    }

    /// The count, or `None` for text and dot badges.
    pub fn get_count(&self) -> Option<u32> {
        match self.0.content.get() {
            Content::Count { value, .. } => Some(value),
            _ => None,
        }
    }

    /// What the badge shows: its label, its formatted count, or "" for a dot
    /// or a zero count.
    pub fn text(&self) -> String {
        match self.0.content.get() {
            Content::Text => self.0.text.borrow().clone(),
            Content::Count { value: 0, .. } | Content::Dot => String::new(),
            Content::Count { value, max } if value > max => format!("{max}+"),
            Content::Count { value, .. } => value.to_string(),
        }
    }

    /// Show this badge over `widget`'s top-right corner, replacing any
    /// badge it had. The badge takes no clicks; they go to the widget.
    pub fn attach(&self, widget: &dyn Widget) {
        widget.base().set_badge(Some(self.clone()));
    }

    /// Remove `widget`'s badge.
    pub fn detach(widget: &dyn Widget) {
        widget.base().set_badge(None);
    }

    /// The badge attached to `widget`, if any.
    pub fn of(widget: &dyn Widget) -> Option<Badge> {
        widget.base().badge()
    }

    /// Lay out and paint this badge straddling the top-right corner of
    /// `target`: it sticks out up by a third of its height and overlaps the
    /// target by two thirds of its height, so wide labels grow outward
    /// instead of covering the target.
    pub(crate) fn paint_on(&self, target: Rect, canvas: &mut Canvas, input: &Input) {
        let loose = Constraints::loose(Size::new(f32::INFINITY, f32::INFINITY));
        let size = self.layout(canvas.text(), Point::ZERO, loose);
        if size.w <= 0.0 || size.h <= 0.0 {
            return;
        }
        let out = size.h / 3.0;
        let overlap = size.h - out;
        let origin = Point::new(target.x + target.w - overlap, target.y - out);
        self.0.base.set_rect(Rect::new(origin, size));
        self.paint(canvas, input);
    }

    fn font_size() -> f32 {
        theme::current().font_size * TEXT_SCALE
    }

    fn fill(&self) -> Color {
        self.0.color.get().unwrap_or_else(|| self.0.kind.get().color())
    }
}

/// Black or white, whichever reads better on `bg`.
fn contrast(bg: Color) -> Color {
    let luma = 0.299 * bg.r as f32 + 0.587 * bg.g as f32 + 0.114 * bg.b as f32;
    if luma > 160.0 {
        Color::rgb(0x111111)
    } else {
        Color::rgb(0xFFFFFF)
    }
}

impl Widget for Badge {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let size = match self.0.content.get() {
            Content::Dot => Size::new(DOT, DOT),
            Content::Count { value: 0, .. } => Size::new(0.0, 0.0),
            _ => {
                let m = text.measure(&self.text(), Self::font_size());
                let h = m.h + PAD_Y * 2.0;
                // Never narrower than tall, so "3" is a circle.
                Size::new((m.w + PAD_X * 2.0).max(h), h)
            }
        };
        let size = constraints.constrain(size);
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, _input: &Input) {
        let r = self.rect();
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let fill = self.fill();
        let subtle = self.0.subtle.get() && self.0.content.get() != Content::Dot;
        let (bg, fg) = if subtle {
            (Color { a: SUBTLE_ALPHA, ..fill }, fill)
        } else {
            (fill, contrast(fill))
        };
        canvas.fill_rounded_rect(r, r.h / 2.0, bg);

        let label = self.text();
        if label.is_empty() {
            return;
        }
        let size = Self::font_size();
        let w = canvas.text().measure(&label, size).w;
        let pos = Point::new(r.x + (r.w - w) / 2.0, r.y + PAD_Y);
        canvas.with_clip(r, |canvas| canvas.draw_text(&label, pos, size, fg));
    }
}

#[cfg(test)]
mod tests {
    use super::Badge;

    #[test]
    fn counts_cap_at_max_and_hide_at_zero() {
        assert_eq!(Badge::count(5).text(), "5");
        assert_eq!(Badge::count(120).text(), "99+");
        assert_eq!(Badge::count(12).max(9).text(), "9+");
        assert_eq!(Badge::count(0).text(), "");
    }

    #[test]
    fn switching_content() {
        let b = Badge::new("New");
        assert_eq!(b.get_count(), None);
        b.set_count(3);
        assert_eq!((b.get_count(), b.text().as_str()), (Some(3), "3"));
        b.set_text("Done");
        assert_eq!((b.get_count(), b.text().as_str()), (None, "Done"));
        assert_eq!(Badge::dot().text(), "");
    }
}
