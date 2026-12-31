use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessNode, AccessRole};
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Key, Widget, WidgetBase};
use crate::ui::widgets::display_kit;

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
/// Gap between the dot, icon, text and remove button.
const GAP: f32 = 4.0;
/// Diameter of the leading status dot (`with_dot`).
const LEAD_DOT: f32 = 6.0;
/// Corner radius of a `square` badge.
const SQUARE_RADIUS: f32 = 4.0;

/// How big a badge is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BadgeSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl BadgeSize {
    /// Text size as a share of the theme's font size, and padding (x, y).
    fn metrics(self) -> (f32, f32, f32) {
        match self {
            BadgeSize::Small => (0.72, 5.0, 0.0),
            BadgeSize::Medium => (TEXT_SCALE, PAD_X, PAD_Y),
            BadgeSize::Large => (1.0, 10.0, 3.0),
        }
    }
}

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
    Count {
        value: u32,
        max: u32,
    },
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
/// filling the pill solid; `outline(true)` draws only a colored border.
///
/// Badges also make tags and chips: with an icon or a status dot in front,
/// a remove button ("×"), or as a filter chip that toggles on click.
///
/// ```ignore
/// let tag = Badge::new("rust").removable(true);
/// tag.on_remove(|_| println!("removed"));
/// let filter = Badge::new("Open").selectable(true);
/// filter.on_change(|_, on| println!("filter {on}"));
/// let status = Badge::new("Online").with_dot(true).kind(BadgeKind::Success).subtle(true);
/// let big = Badge::new("v2.0").icon(Icon::Star).size(BadgeSize::Large);
/// ```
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
    /// `None`: a tint of the color.
    background: Cell<Option<Color>>,
    subtle: Cell<bool>,
    outline: Cell<bool>,
    size: Cell<BadgeSize>,
    square: Cell<bool>,
    icon: Cell<Option<Icon>>,
    dot: Cell<bool>,
    removable: Cell<bool>,
    on_remove: RefCell<Option<BadgeFn>>,
    selectable: Cell<bool>,
    selected: Cell<bool>,
    on_change: RefCell<Option<ChangeFn>>,
    on_click: RefCell<Option<BadgeFn>>,
}

type BadgeFn = Box<dyn FnMut(&Badge)>;
type ChangeFn = Box<dyn FnMut(&Badge, bool)>;

/// Take the handler out of `slot` while it runs, so it may replace itself.
fn run<F: ?Sized>(slot: &RefCell<Option<Box<F>>>, call: impl FnOnce(&mut F)) {
    let Some(mut f) = slot.borrow_mut().take() else {
        return;
    };
    call(&mut f);
    let mut slot = slot.borrow_mut();
    if slot.is_none() {
        *slot = Some(f);
    }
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
            background: Cell::new(None),
            subtle: Cell::new(false),
            outline: Cell::new(false),
            size: Cell::new(BadgeSize::default()),
            square: Cell::new(false),
            icon: Cell::new(None),
            dot: Cell::new(false),
            removable: Cell::new(false),
            on_remove: RefCell::new(None),
            selectable: Cell::new(false),
            selected: Cell::new(false),
            on_change: RefCell::new(None),
            on_click: RefCell::new(None),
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

    /// The background of a `subtle` badge (default: a tint of its color).
    /// Turns `subtle` on.
    pub fn background(self, color: Color) -> Self {
        self.0.background.set(Some(color));
        self.0.subtle.set(true);
        self
    }

    /// Only a border and text in the badge's color, no fill.
    pub fn outline(self, on: bool) -> Self {
        self.0.outline.set(on);
        self
    }

    /// Small, medium (default) or large.
    pub fn size(self, size: BadgeSize) -> Self {
        self.0.size.set(size);
        self
    }

    /// Slightly rounded corners instead of a pill, for tags.
    pub fn square(self, on: bool) -> Self {
        self.0.square.set(on);
        self
    }

    /// An icon before the text.
    pub fn icon(self, icon: Icon) -> Self {
        self.0.icon.set(Some(icon));
        self
    }

    /// A small status dot before the text, e.g. "● Online".
    pub fn with_dot(self, on: bool) -> Self {
        self.0.dot.set(on);
        self
    }

    /// An "×" button after the text that hides the badge and runs
    /// `on_remove`, for tags the user can take off.
    pub fn removable(self, on: bool) -> Self {
        self.0.removable.set(on);
        self
    }

    /// A filter chip: a click turns it on or off (runs `on_change`). Off
    /// it is outlined in gray; on it is filled with a check mark. Focus it
    /// with Tab and toggle with Enter or Space.
    pub fn selectable(self, on: bool) -> Self {
        self.0.selectable.set(on);
        self
    }

    /// Start a selectable chip on.
    pub fn selected(self, on: bool) -> Self {
        self.0.selected.set(on);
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

    pub fn get_kind(&self) -> BadgeKind {
        self.0.kind.get()
    }

    /// Whether a selectable chip is on.
    pub fn is_selected(&self) -> bool {
        self.0.selected.get()
    }

    /// Turn a selectable chip on or off; runs `on_change` if that changes it.
    pub fn set_selected(&self, on: bool) {
        if self.0.selected.replace(on) != on {
            run(&self.0.on_change, |f| f(self, on));
        }
    }

    /// Run `f` when a selectable chip is turned on or off.
    pub fn on_change(&self, f: impl FnMut(&Badge, bool) + 'static) {
        *self.0.on_change.borrow_mut() = Some(Box::new(f));
    }

    /// Run `f` after the remove button hides the badge.
    pub fn on_remove(&self, f: impl FnMut(&Badge) + 'static) {
        *self.0.on_remove.borrow_mut() = Some(Box::new(f));
    }

    /// Run `f` when the badge is clicked (not on its remove button).
    pub fn on_click(&self, f: impl FnMut(&Badge) + 'static) {
        *self.0.on_click.borrow_mut() = Some(Box::new(f));
    }

    /// Hide it and run `on_remove`, as the remove button does.
    pub fn remove(&self) {
        self.set_visible(false);
        run(&self.0.on_remove, |f| f(self));
    }

    /// What a click on the body does: toggle a chip, run `on_click`.
    fn activate(&self) {
        if self.0.selectable.get() {
            self.set_selected(!self.0.selected.get());
        }
        run(&self.0.on_click, |f| f(self));
    }

    fn interactive(&self) -> bool {
        self.0.selectable.get() || self.0.on_click.borrow().is_some()
    }

    /// Text size and padding (x, y) for the badge's size.
    fn metrics(&self) -> (f32, f32, f32) {
        let (scale, x, y) = self.0.size.get().metrics();
        (theme::current().font_size * scale, x, y)
    }

    /// Icon size: as tall as the text's capitals, roughly.
    fn icon_size(font: f32) -> f32 {
        (font * 0.85).round()
    }

    /// Whether anything is drawn before the text.
    fn lead(&self) -> (bool, Option<Icon>) {
        let check = self.0.selectable.get() && self.0.selected.get();
        let icon = if check { Some(Icon::Check) } else { self.0.icon.get() };
        (self.0.dot.get(), icon)
    }

    /// Where the remove button is, if there is one.
    fn remove_rect(&self) -> Option<Rect> {
        if !self.0.removable.get() || self.0.content.get() == Content::Dot {
            return None;
        }
        let r = self.rect();
        let (font, pad_x, _) = self.metrics();
        let s = Self::icon_size(font);
        Some(Rect::new(
            Point::new(r.x + r.w - pad_x / 2.0 - s - 2.0, r.y + (r.h - s - 4.0) / 2.0),
            Size::new(s + 4.0, s + 4.0),
        ))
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
    /// `target`: it sticks out up and right by a third of its height, so
    /// wide labels grow inward over the target instead of into neighbors.
    pub(crate) fn paint_on(&self, target: Rect, canvas: &mut Canvas, input: &Input) {
        let loose = Constraints::loose(Size::new(f32::INFINITY, f32::INFINITY));
        let size = self.layout(canvas.text(), Point::ZERO, loose);
        if size.w <= 0.0 || size.h <= 0.0 {
            return;
        }
        let out = size.h / 3.0;
        let origin = Point::new(target.x + target.w + out - size.w, target.y - out);
        self.0.base.set_rect(Rect::new(origin, size));
        self.paint(canvas, input);
    }

    fn fill(&self) -> Color {
        self.0.color.get().unwrap_or_else(|| self.0.kind.get().color())
    }
}

impl Widget for Badge {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let mut node = AccessNode::new(AccessRole::Label).name(self.text());
        if self.interactive() {
            node.role = AccessRole::Button;
            node.clickable = true;
            if self.0.selectable.get() {
                node = node.checked(self.is_selected());
            }
        }
        let Some(rect) = self.remove_rect() else { return Some(node) };
        let remove = AccessNode::new(AccessRole::Button).name(format!("Remove {}", self.text())).rect(rect).clickable();
        // Beside it, not in it: a button has nothing inside.
        let own = self.rect();
        let on = self.interactive();
        let mut body = node.rect(Rect::new(own.origin(), Size::new((rect.x - own.x).max(1.0), own.h))).active(on);
        body.focusable = on;
        Some(AccessNode::new(AccessRole::Group).part(0, body).part(1, remove))
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let (font, pad_x, pad_y) = self.metrics();
        let size = match self.0.content.get() {
            Content::Dot => Size::new(DOT, DOT),
            Content::Count { value: 0, .. } => Size::new(0.0, 0.0),
            _ => {
                let m = text.measure(&self.text(), font);
                let h = m.h + pad_y * 2.0;
                let mut w = m.w + pad_x * 2.0;
                let (dot, icon) = self.lead();
                let icon_w = Self::icon_size(font);
                if dot {
                    w += LEAD_DOT + GAP;
                }
                if icon.is_some() {
                    w += icon_w + GAP;
                }
                if self.0.removable.get() {
                    w += icon_w + GAP;
                }
                // Never narrower than tall, so "3" is a circle.
                Size::new(w.max(h), h)
            }
        };
        let size = constraints.constrain(size);
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let r = self.rect();
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let t = theme::current();
        let is_dot = self.0.content.get() == Content::Dot;
        let selectable = self.0.selectable.get();
        let off_chip = selectable && !self.0.selected.get();
        let fill = if off_chip { t.text_dim } else { self.fill() };
        let radius = if self.0.square.get() { SQUARE_RADIUS.min(r.h / 2.0) } else { r.h / 2.0 };
        let hover = self.interactive() && input.mouse.is_some_and(|p| r.contains(p));
        let outline = !is_dot && (self.0.outline.get() || off_chip);
        let subtle = !is_dot && self.0.subtle.get();
        let fg = if outline {
            if hover {
                canvas.fill_rounded_rect(r, radius, t.hover);
            }
            display_kit::ring(canvas, r, radius, 1.0, fill);
            if off_chip {
                t.text
            } else {
                fill
            }
        } else if subtle {
            let a = if hover { SUBTLE_ALPHA * 2 } else { SUBTLE_ALPHA };
            match self.0.background.get() {
                Some(bg) if hover => {
                    canvas.fill_rounded_rect(r, radius, bg);
                    canvas.fill_rounded_rect(r, radius, Color { a: SUBTLE_ALPHA, ..fill });
                }
                Some(bg) => canvas.fill_rounded_rect(r, radius, bg),
                None => canvas.fill_rounded_rect(r, radius, Color { a, ..fill }),
            }
            fill
        } else {
            canvas.fill_rounded_rect(r, radius, fill);
            if hover {
                canvas.fill_rounded_rect(r, radius, Color { a: 0x30, ..Color::rgb(0xFFFFFF) });
            }
            display_kit::contrast(fill)
        };
        if self.has_focus() {
            let ring = Rect::new(Point::new(r.x - 2.0, r.y + r.h + 1.0), Size::new(r.w + 4.0, 1.5));
            canvas.fill_rect(ring, t.accent);
        }

        let label = self.text();
        if label.is_empty() {
            return;
        }
        let (font, _, pad_y) = self.metrics();
        let icon_w = Self::icon_size(font);
        let (dot, icon) = self.lead();
        let text_w = canvas.text().measure(&label, font).w;
        let mut content_w = text_w;
        if dot {
            content_w += LEAD_DOT + GAP;
        }
        if icon.is_some() {
            content_w += icon_w + GAP;
        }
        let remove = self.remove_rect();
        if remove.is_some() {
            content_w += icon_w + GAP;
        }
        let mut x = r.x + (r.w - content_w) / 2.0;
        let mid = r.y + r.h / 2.0;
        canvas.with_clip(r, |canvas| {
            if dot {
                let d = Rect::new(Point::new(x, mid - LEAD_DOT / 2.0), Size::new(LEAD_DOT, LEAD_DOT));
                canvas.fill_rounded_rect(d, LEAD_DOT / 2.0, fg);
                x += LEAD_DOT + GAP;
            }
            if let Some(icon) = icon {
                let a = Rect::new(Point::new(x, mid - icon_w / 2.0), Size::new(icon_w, icon_w));
                icons::draw(canvas, icon, a, fg);
                x += icon_w + GAP;
            }
            canvas.draw_text(&label, Point::new(x, r.y + pad_y), font, fg);
        });
        if let Some(b) = remove {
            let over = input.mouse.is_some_and(|p| b.contains(p));
            if over {
                canvas.fill_rounded_rect(b, b.h / 2.0, Color { a: 0x40, ..fg });
            }
            icons::draw(canvas, Icon::Close, b.inset(3.0), fg);
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let r = self.rect();
        if !(r.contains(press) && r.contains(release)) {
            return;
        }
        if let Some(b) = self.remove_rect() {
            if b.contains(press) && b.contains(release) {
                let badge = self.clone();
                out.push(Box::new(move || badge.remove()));
                return;
            }
        }
        if self.interactive() {
            let badge = self.clone();
            out.push(Box::new(move || badge.activate()));
        }
    }

    fn key(&self, key: &Key) -> bool {
        match key {
            Key::Enter => {
                self.activate();
                true
            }
            Key::Text(s) if s == " " => {
                self.activate();
                true
            }
            Key::Delete | Key::Backspace if self.0.removable.get() => {
                self.remove();
                true
            }
            _ => false,
        }
    }

    fn focusable(&self) -> bool {
        self.interactive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn chips_toggle_and_tags_remove() {
        use std::cell::Cell;
        use std::rc::Rc;
        let chip = Badge::new("Open").selectable(true);
        let seen = Rc::new(Cell::new(None));
        let s = seen.clone();
        chip.on_change(move |_, on| s.set(Some(on)));
        assert!(chip.focusable());
        chip.key(&Key::Enter);
        assert!(chip.is_selected());
        assert_eq!(seen.get(), Some(true));
        chip.set_selected(true); // no change, no call
        seen.set(None);
        chip.set_selected(true);
        assert_eq!(seen.get(), None);

        let tag = Badge::new("rust").removable(true);
        let removed = Rc::new(Cell::new(false));
        let r = removed.clone();
        tag.on_remove(move |_| r.set(true));
        if let Ok(text) = Text::load_default() {
            tag.layout(&text, Point::ZERO, Constraints::loose(Size::new(500.0, 500.0)));
            let b = tag.remove_rect().unwrap();
            assert!(b.x + b.w <= tag.rect().w + 0.5);
            let wide = Badge::new("rust").layout(&text, Point::ZERO, Constraints::loose(Size::new(500.0, 500.0)));
            assert!(tag.rect().w > wide.w);
        }
        tag.key(&Key::Delete);
        assert!(removed.get() && !tag.is_visible());
        assert!(!Badge::new("plain").focusable());
    }
}
