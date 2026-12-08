use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::widget::{Action, Align, Constraints, Input, Key, Widget, WidgetBase};

const PAD_X: f32 = 16.0;
const PAD_Y: f32 = 8.0;
/// Size of a button's icon.
const ICON_SIZE: f32 = 14.0;
/// Space between the icon and the text.
const ICON_GAP: f32 = 6.0;

/// Where an icon sits relative to its text (in a `Button`, or a
/// `ComboBox`'s items).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IconPosition {
    /// Before the text (default).
    #[default]
    Left,
    /// After the text.
    Right,
    /// Above the text.
    Top,
    /// Below the text.
    Bottom,
}

impl IconPosition {
    /// Puts an icon and a text of the given sizes together, `gap` apart.
    /// Either may be missing. Returns the size of the box around both, and
    /// where the icon and the text go inside it.
    pub(crate) fn arrange(self, icon: Option<Size>, text: Option<Size>, gap: f32) -> (Size, Point, Point) {
        let (icon, text) = match (icon, text) {
            (Some(icon), Some(text)) => (icon, text),
            (Some(only), None) | (None, Some(only)) => return (only, Point::ZERO, Point::ZERO),
            (None, None) => return (Size::default(), Point::ZERO, Point::ZERO),
        };
        let center = |outer: f32, inner: f32| (outer - inner) / 2.0;
        match self {
            IconPosition::Left | IconPosition::Right => {
                let size = Size::new(icon.w + gap + text.w, icon.h.max(text.h));
                let (icon_x, text_x) = if self == IconPosition::Left {
                    (0.0, icon.w + gap)
                } else {
                    (text.w + gap, 0.0)
                };
                (
                    size,
                    Point::new(icon_x, center(size.h, icon.h)),
                    Point::new(text_x, center(size.h, text.h)),
                )
            }
            IconPosition::Top | IconPosition::Bottom => {
                let size = Size::new(icon.w.max(text.w), icon.h + gap + text.h);
                let (icon_y, text_y) = if self == IconPosition::Top {
                    (0.0, icon.h + gap)
                } else {
                    (text.h + gap, 0.0)
                };
                (
                    size,
                    Point::new(center(size.w, icon.w), icon_y),
                    Point::new(center(size.w, text.w), text_y),
                )
            }
        }
    }
}

type ClickFn = Box<dyn FnMut(&Button)>;

/// A clickable button.
///
/// ```ignore
/// let button = Button::new("Click me");
/// button.on_click(|button| button.set_text("Clicked!"));
/// window.add(&button);
/// ```
///
/// With `.toggle(true)` it becomes a toggle button: each click flips it
/// on or off (before `on_click` runs), and it looks raised only while on.
///
/// ```ignore
/// let bold = Button::new("Bold").toggle(true);
/// bold.on_click(|b| println!("bold: {}", b.is_on()));
/// ```
///
/// It can show an icon beside its text, or alone with empty text. In a
/// collapsed `Accordion`, a button's icon stands in for its first letter.
///
/// ```ignore
/// let night = Button::new("Night").with_icon(Icon::Moon).icon_position(IconPosition::Top);
/// let menu = Button::new("").with_icon(Icon::Menu);
/// ```
///
/// Cloning gives another handle to the same button, not a copy.
#[derive(Clone)]
pub struct Button(Rc<Inner>);

struct Inner {
    text: RefCell<String>,
    base: WidgetBase,
    on_click: RefCell<Option<ClickFn>>,
    text_size: Cell<Size>,
    /// `Some(on)` for a toggle button.
    toggle: Cell<Option<bool>>,
    icon: Cell<Option<Icon>>,
    icon_position: Cell<IconPosition>,
    content_align: Cell<Align>,
}

impl Button {
    pub fn new(text: impl Into<String>) -> Self {
        Button(Rc::new(Inner {
            text: RefCell::new(text.into()),
            base: WidgetBase::default(),
            on_click: RefCell::new(None),
            text_size: Cell::new(Size::default()),
            toggle: Cell::new(None),
            icon: Cell::new(None),
            icon_position: Cell::new(IconPosition::Left),
            content_align: Cell::new(Align::Center),
        }))
    }

    /// Where the icon and text sit across a button wider than them:
    /// centered (the default), or at the left (`Start`) or right (`End`)
    /// padding. Handy for a column of full-width buttons with icons.
    pub fn content_align(self, align: Align) -> Self {
        self.0.content_align.set(align);
        self
    }

    /// Show `icon` beside the text (or alone, if the text is empty).
    pub fn with_icon(self, icon: Icon) -> Self {
        self.set_icon(Some(icon));
        self
    }

    /// Where the icon sits relative to the text (default `IconPosition::Left`).
    pub fn icon_position(self, position: IconPosition) -> Self {
        self.set_icon_position(position);
        self
    }

    pub fn icon(&self) -> Option<Icon> {
        self.0.icon.get()
    }

    pub fn set_icon(&self, icon: Option<Icon>) {
        self.0.icon.set(icon);
    }

    pub fn set_icon_position(&self, position: IconPosition) {
        self.0.icon_position.set(position);
    }

    /// Whether the button shows only an icon.
    fn icon_only(&self) -> bool {
        self.0.icon.get().is_some() && self.0.text.borrow().is_empty()
    }

    /// The icon and text together: their box's size, and the icon's and
    /// text's offsets inside it.
    fn content_layout(&self) -> (Size, Point, Point) {
        let text = self.0.text_size.get();
        let icon = self.0.icon.get().map(|_| Size::new(ICON_SIZE, ICON_SIZE));
        let text = (!self.0.text.borrow().is_empty() || icon.is_none()).then_some(text);
        self.0.icon_position.get().arrange(icon, text, ICON_GAP)
    }

    /// Make this a toggle button (starting off), or a plain one again.
    pub fn toggle(self, toggle: bool) -> Self {
        self.0.toggle.set(toggle.then_some(false));
        self
    }

    /// Whether this is a toggle button.
    pub fn is_toggle(&self) -> bool {
        self.0.toggle.get().is_some()
    }

    /// Whether a toggle button is on (always false for a plain button).
    pub fn is_on(&self) -> bool {
        self.0.toggle.get() == Some(true)
    }

    /// Turn a toggle button on or off, without calling `on_click`. Does
    /// nothing to a plain button.
    pub fn set_on(&self, on: bool) {
        if self.is_toggle() {
            self.0.toggle.set(Some(on));
        }
    }

    /// Background and text color for the current state. A toggle button
    /// that is off looks like an accordion header, not a button; one that
    /// is on uses the colors of a switch that is on, so the two are easy
    /// to tell apart.
    pub(crate) fn colors(&self, hover: bool, pressed: bool) -> (Color, Color) {
        let t = theme::current();
        match self.0.toggle.get() {
            Some(false) => {
                return match (pressed, hover) {
                    (true, _) => (t.button_pressed, t.on_button),
                    (false, true) => (t.hover, t.text),
                    (false, false) => (t.border, t.text),
                };
            }
            Some(true) => {
                return match (pressed, hover) {
                    (true, _) => (t.text_dim, t.switch_knob_on),
                    (false, true) => (t.switch_on_hover, t.switch_knob_on),
                    (false, false) => (t.switch_on, t.switch_knob_on),
                };
            }
            None => {}
        }
        match (pressed, hover) {
            (true, _) => (t.button_pressed, t.on_button),
            (false, true) => (t.button_hover, t.on_button),
            (false, false) => (t.button, t.on_button),
        }
    }

    /// What to do when clicked. The function gets this button.
    pub fn on_click(&self, f: impl FnMut(&Button) + 'static) {
        *self.0.on_click.borrow_mut() = Some(Box::new(f));
    }

    pub fn text(&self) -> String {
        self.0.text.borrow().clone()
    }

    pub fn set_text(&self, text: impl Into<String>) {
        *self.0.text.borrow_mut() = text.into();
    }

    pub(crate) fn fire(&self) {
        if let Some(on) = self.0.toggle.get() {
            self.0.toggle.set(Some(!on));
        }
        // Take the handler out while it runs, so it may call `on_click` itself.
        let Some(mut f) = self.0.on_click.borrow_mut().take() else {
            return;
        };
        f(self);
        let mut slot = self.0.on_click.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }
}

impl Widget for Button {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let text_size = text.measure(&self.0.text.borrow(), theme::current().font_size);
        self.0.text_size.set(text_size);
        let (content, _, _) = self.content_layout();
        // An icon-only button gets the same padding all round, and is as
        // tall as a text button.
        let pad_x = if self.icon_only() { PAD_Y } else { PAD_X };
        let height = if self.icon_only() { content.h.max(text_size.h) } else { content.h };
        let width = if self.icon_only() { height } else { content.w };
        let natural = Size::new(width + 2.0 * pad_x, height + 2.0 * PAD_Y);
        let size = constraints.constrain(natural);
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let rect = self.rect();
        let hover = input.mouse.is_some_and(|p| rect.contains(p));
        let pressed = hover && input.pressed_at.is_some_and(|p| rect.contains(p));
        let (bg, fg) = self.colors(hover, pressed);
        let radius = theme::current().radius;
        canvas.fill_rounded_rect(rect, radius, bg);
        if self.has_focus() {
            // A thin inner ring in the text color.
            canvas.fill_rounded_rect(rect.inset(2.0), (radius - 2.0).max(0.0), fg);
            canvas.fill_rounded_rect(rect.inset(3.0), (radius - 3.0).max(0.0), bg);
        }

        let (content, icon_at, text_at) = self.content_layout();
        let x = match self.0.content_align.get() {
            Align::Center => rect.x + (rect.w - content.w) / 2.0,
            align => rect.x + PAD_X + align.offset(rect.w - 2.0 * PAD_X, content.w),
        };
        let at = Point::new(x, rect.y + (rect.h - content.h) / 2.0);
        if let Some(icon) = self.0.icon.get() {
            let area = Rect::new(
                Point::new(at.x + icon_at.x, at.y + icon_at.y),
                Size::new(ICON_SIZE, ICON_SIZE),
            );
            icons::draw(canvas, icon, area, fg);
        }
        let text = self.0.text.borrow();
        if !text.is_empty() {
            let pos = Point::new(at.x + text_at.x, at.y + text_at.y);
            canvas.draw_text(&text, pos, theme::current().font_size, fg);
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let rect = self.rect();
        if rect.contains(press) && rect.contains(release) {
            let button = self.clone();
            out.push(Box::new(move || button.fire()));
        }
    }

    /// Space or Enter clicks it (once focused with Tab).
    fn key(&self, key: &Key) -> bool {
        let press = matches!(key, Key::Enter) || *key == Key::Text(" ".into());
        if press {
            self.fire();
        }
        press
    }

    fn focusable(&self) -> bool {
        true
    }
}
