use std::cell::{Cell, RefCell};
use std::f32::consts::TAU;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::animation::request_frame;
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::widget::{Action, Align, Constraints, Input, Key, Widget, WidgetBase};

/// Space between the icon and the text.
const ICON_GAP: f32 = 6.0;
/// How long a button looks pressed after Space or Enter clicked it.
const KEY_FLASH: Duration = Duration::from_millis(120);
/// How faded disabled controls are drawn.
pub(crate) const DISABLED_OPACITY: f32 = 0.45;
/// Colors of `ButtonVariant::Danger`.
pub(crate) const DANGER: Color = Color::rgb(0xD93F3F);
const DANGER_HOVER: Color = Color::rgb(0xE65A5A);
const DANGER_PRESSED: Color = Color::rgb(0xB83232);
const CLEAR: Color = Color::rgba(0, 0);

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

/// How a `Button` (or `ButtonGroup`, `SplitButton`) looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonVariant {
    /// The theme's plain button colors.
    #[default]
    Default,
    /// Filled with the accent color: the main action of a form or dialog.
    Primary,
    /// A quieter fill, for actions next to a primary one.
    Secondary,
    /// Transparent with a thin edge.
    Outline,
    /// Transparent until the pointer is over it. Good in toolbars.
    Ghost,
    /// Red: deleting, discarding, anything hard to undo.
    Danger,
    /// Looks like a link: accent text, underlined under the pointer.
    Link,
}

/// Small, medium (default) or large, for buttons and switches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ControlSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl ControlSize {
    /// How much bigger than medium.
    pub(crate) fn scale(self) -> f32 {
        match self {
            ControlSize::Small => 0.8,
            ControlSize::Medium => 1.0,
            ControlSize::Large => 1.25,
        }
    }

    /// Text size, from the theme's.
    pub(crate) fn font(self) -> f32 {
        let factor = match self {
            ControlSize::Small => 0.875,
            ControlSize::Medium => 1.0,
            ControlSize::Large => 1.125,
        };
        theme::current().font_size * factor
    }

    /// A button's padding: across and down.
    pub(crate) fn padding(self) -> (f32, f32) {
        match self {
            ControlSize::Small => (10.0, 4.0),
            ControlSize::Medium => (16.0, 8.0),
            ControlSize::Large => (22.0, 12.0),
        }
    }

    /// Size of a button's icon.
    pub(crate) fn icon(self) -> f32 {
        match self {
            ControlSize::Small => 12.0,
            ControlSize::Medium => 14.0,
            ControlSize::Large => 17.0,
        }
    }
}

/// Colors for one state of a button-like control.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    pub bg: Color,
    pub fg: Color,
    /// A thin edge around it, if any.
    pub edge: Option<Color>,
    /// Underline the text (links).
    pub underline: bool,
}

impl ButtonVariant {
    /// Colors for this variant, under the pointer or pressed or not.
    pub(crate) fn look(self, hover: bool, pressed: bool) -> Look {
        let t = theme::current();
        let pick = |normal: Color, over: Color, down: Color| match (pressed, hover) {
            (true, _) => down,
            (false, true) => over,
            (false, false) => normal,
        };
        let plain = |bg: Color, fg: Color| Look { bg, fg, edge: None, underline: false };
        match self {
            ButtonVariant::Default => plain(pick(t.button, t.button_hover, t.button_pressed), t.on_button),
            ButtonVariant::Primary => plain(pick(t.accent, t.accent_hover, t.accent_pressed), t.on_accent),
            ButtonVariant::Secondary => plain(pick(t.border, t.hover, t.button_pressed), t.text),
            ButtonVariant::Danger => {
                plain(pick(DANGER, DANGER_HOVER, DANGER_PRESSED), Color::rgb(0xFFFFFF))
            }
            ButtonVariant::Outline => Look {
                bg: pick(CLEAR, t.border, t.hover),
                fg: t.text,
                edge: Some(pick(t.border, t.hover, t.hover)),
                underline: false,
            },
            ButtonVariant::Ghost => plain(pick(CLEAR, t.border, t.hover), t.text),
            ButtonVariant::Link => Look {
                bg: CLEAR,
                fg: pick(t.accent, t.accent_hover, t.accent_pressed),
                edge: None,
                underline: hover,
            },
        }
    }
}

/// Fill `rect` with a look's background and edge.
pub(crate) fn paint_look(canvas: &mut Canvas, rect: Rect, radius: f32, look: &Look) {
    if look.bg.a > 0 {
        canvas.fill_rounded_rect(rect, radius, look.bg);
    }
    if let Some(edge) = look.edge {
        stroke_rounded_rect(canvas, rect, radius, 1.0, edge);
    }
}

/// Whether `p` is inside the rounded rectangle `r`.
fn in_rounded(r: Rect, radius: f32, p: Point) -> bool {
    let radius = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    let qx = (p.x - (r.x + r.w / 2.0)).abs() - (r.w / 2.0 - radius);
    let qy = (p.y - (r.y + r.h / 2.0)).abs() - (r.h / 2.0 - radius);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) <= radius
}

/// An antialiased rounded outline `width` thick, inside `rect`.
pub(crate) fn stroke_rounded_rect(canvas: &mut Canvas, rect: Rect, radius: f32, width: f32, color: Color) {
    let inner = rect.inset(width);
    let inner_radius = (radius - width).max(0.0);
    // Skip the middle quickly: only the band near the edge can be hit.
    let core = rect.inset(width + radius.max(width) + 1.0);
    canvas.fill_shape(rect, color, |p| {
        !core.contains(p) && in_rounded(rect, radius, p) && !in_rounded(inner, inner_radius, p)
    });
}

thread_local! {
    /// Shared clock for spinners, so they all turn together.
    static SPIN_EPOCH: Instant = Instant::now();
}

/// A turning three-quarter ring filling `area`, for busy controls.
/// Keeps asking for frames while drawn.
pub(crate) fn draw_spinner(canvas: &mut Canvas, area: Rect, color: Color) {
    request_frame();
    let t = SPIN_EPOCH.with(|e| e.elapsed().as_secs_f32());
    let start = (t * 1.2).fract() * TAU;
    let size = area.w.min(area.h);
    let width = (size * 0.14).max(1.5);
    let radius = size / 2.0 - width / 2.0;
    let (cx, cy) = (area.x + area.w / 2.0, area.y + area.h / 2.0);
    canvas.fill_shape(area, color, |p| {
        let (dx, dy) = (p.x - cx, p.y - cy);
        let on_ring = ((dx * dx + dy * dy).sqrt() - radius).abs() <= width / 2.0;
        on_ring && (dy.atan2(dx) - start).rem_euclid(TAU) <= TAU * 0.75
    });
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
/// let menu = Button::from_icon(Icon::Menu);
/// ```
///
/// Variants, sizes and states:
///
/// ```ignore
/// let save = Button::new("Save").variant(ButtonVariant::Primary).size(ControlSize::Large);
/// let delete = Button::new("Delete").variant(ButtonVariant::Danger);
/// let later = Button::new("Later").enabled(false);
/// save.on_click(|b| b.set_loading(true)); // spinner, ignores clicks
/// ```
///
/// Space or Enter clicks a focused button. Disabled and loading buttons
/// ignore clicks and keys.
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
    variant: Cell<ButtonVariant>,
    size: Cell<ControlSize>,
    enabled: Cell<bool>,
    loading: Cell<bool>,
    /// Shown instead of the text while loading, if set.
    loading_text: RefCell<Option<String>>,
    /// When a key last clicked it, to show it pressed for a moment.
    key_flash: Cell<Option<Instant>>,
    min_width: Cell<f32>,
    /// Fully rounded ends (a pill, or a circle when icon-only).
    round: Cell<bool>,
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
            variant: Cell::new(ButtonVariant::Default),
            size: Cell::new(ControlSize::Medium),
            enabled: Cell::new(true),
            loading: Cell::new(false),
            loading_text: RefCell::new(None),
            key_flash: Cell::new(None),
            min_width: Cell::new(0.0),
            round: Cell::new(false),
        }))
    }

    /// A square button showing only `icon`. Give it a tooltip so people
    /// know what it does.
    pub fn from_icon(icon: Icon) -> Self {
        Button::new("").with_icon(icon)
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

    /// How it looks (default `ButtonVariant::Default`).
    pub fn variant(self, variant: ButtonVariant) -> Self {
        self.set_variant(variant);
        self
    }

    pub fn set_variant(&self, variant: ButtonVariant) {
        self.0.variant.set(variant);
    }

    pub fn get_variant(&self) -> ButtonVariant {
        self.0.variant.get()
    }

    /// Small, medium (default) or large: padding, text and icon size.
    pub fn size(self, size: ControlSize) -> Self {
        self.set_size(size);
        self
    }

    pub fn set_size(&self, size: ControlSize) {
        self.0.size.set(size);
    }

    pub fn get_size(&self) -> ControlSize {
        self.0.size.get()
    }

    /// Start enabled (default) or disabled. A disabled button is faded,
    /// ignores clicks and keys, and Tab skips it.
    pub fn enabled(self, enabled: bool) -> Self {
        self.set_enabled(enabled);
        self
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.0.enabled.set(enabled);
        if !enabled && self.has_focus() {
            self.window().clear_focus();
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.0.enabled.get()
    }

    /// Start busy or not (see `set_loading`).
    pub fn loading(self, loading: bool) -> Self {
        self.set_loading(loading);
        self
    }

    /// Show a spinner in place of the icon (or before the text) and ignore
    /// clicks until `set_loading(false)`. E.g. while a save is running.
    pub fn set_loading(&self, loading: bool) {
        self.0.loading.set(loading);
    }

    pub fn is_loading(&self) -> bool {
        self.0.loading.get()
    }

    /// Text shown instead of the usual one while loading, e.g. "Saving…".
    pub fn loading_text(self, text: impl Into<String>) -> Self {
        *self.0.loading_text.borrow_mut() = Some(text.into());
        self
    }

    /// Never narrower than `width` (logical px), e.g. so "OK" and "Cancel"
    /// match. The content stays where `content_align` puts it.
    pub fn min_width(self, width: f32) -> Self {
        self.0.min_width.set(width);
        self
    }

    /// Fully rounded ends: a pill, or a circle for an icon-only button.
    pub fn round(self, round: bool) -> Self {
        self.0.round.set(round);
        self
    }

    /// Click it from code: flips a toggle button and runs `on_click`, like
    /// a real click. Does nothing while disabled or loading.
    pub fn perform_click(&self) {
        self.fire();
    }

    /// Whether clicks and keys do anything right now.
    fn interactive(&self) -> bool {
        self.is_enabled() && !self.is_loading()
    }

    /// The text shown now (the loading text while loading, if set).
    fn shown_text(&self) -> String {
        if self.is_loading() {
            if let Some(t) = self.0.loading_text.borrow().as_ref() {
                return t.clone();
            }
        }
        self.0.text.borrow().clone()
    }

    /// Whether something is drawn in the icon's place (an icon or spinner).
    fn has_icon_slot(&self) -> bool {
        self.0.icon.get().is_some() || self.is_loading()
    }

    /// Whether the button shows only an icon.
    fn is_icon_only(&self) -> bool {
        self.has_icon_slot() && self.shown_text().is_empty()
    }

    /// The icon and text together: their box's size, and the icon's and
    /// text's offsets inside it.
    fn content_layout(&self) -> (Size, Point, Point) {
        let text = self.0.text_size.get();
        let side = self.0.size.get().icon();
        let icon = self.has_icon_slot().then_some(Size::new(side, side));
        let text = (!self.shown_text().is_empty() || icon.is_none()).then_some(text);
        self.0.icon_position.get().arrange(icon, text, ICON_GAP)
    }

    /// Padding across: links hug their text.
    fn pad_x(&self) -> f32 {
        let (pad_x, pad_y) = self.0.size.get().padding();
        match self.0.variant.get() {
            _ if self.is_icon_only() => pad_y,
            ButtonVariant::Link => 2.0,
            _ => pad_x,
        }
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
        let look = self.look(hover, pressed);
        (look.bg, look.fg)
    }

    /// Full look for the current state. Toggle buttons of the default
    /// variant keep their own colors; other variants show "on" as pressed.
    fn look(&self, hover: bool, pressed: bool) -> Look {
        let t = theme::current();
        let plain = |bg: Color, fg: Color| Look { bg, fg, edge: None, underline: false };
        let variant = self.0.variant.get();
        match (self.0.toggle.get(), variant) {
            (Some(false), ButtonVariant::Default) => match (pressed, hover) {
                (true, _) => plain(t.button_pressed, t.on_button),
                (false, true) => plain(t.hover, t.text),
                (false, false) => plain(t.border, t.text),
            },
            (Some(true), ButtonVariant::Default) => match (pressed, hover) {
                (true, _) => plain(t.text_dim, t.switch_knob_on),
                (false, true) => plain(t.switch_on_hover, t.switch_knob_on),
                (false, false) => plain(t.switch_on, t.switch_knob_on),
            },
            (Some(true), _) => variant.look(true, true),
            _ => variant.look(hover, pressed),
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
        if !self.interactive() {
            return;
        }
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

    /// Whether a key click is still being shown as a press.
    fn flashing(&self) -> bool {
        let Some(at) = self.0.key_flash.get() else { return false };
        if at.elapsed() >= KEY_FLASH {
            self.0.key_flash.set(None);
            return false;
        }
        request_frame();
        true
    }

    fn paint_content(&self, canvas: &mut Canvas, rect: Rect, look: &Look) {
        let size = self.0.size.get();
        let radius = if self.0.round.get() { rect.h / 2.0 } else { theme::current().radius };
        paint_look(canvas, rect, radius, look);
        if self.has_focus() {
            // A thin inner ring in the text color.
            stroke_rounded_rect(canvas, rect.inset(2.0), (radius - 2.0).max(0.0), 1.0, look.fg);
        }

        let (content, icon_at, text_at) = self.content_layout();
        let pad_x = self.pad_x();
        let x = match self.0.content_align.get() {
            Align::Center => rect.x + (rect.w - content.w) / 2.0,
            align => rect.x + pad_x + align.offset(rect.w - 2.0 * pad_x, content.w),
        };
        let at = Point::new(x, rect.y + (rect.h - content.h) / 2.0);
        let side = size.icon();
        let area = Rect::new(Point::new(at.x + icon_at.x, at.y + icon_at.y), Size::new(side, side));
        if self.is_loading() {
            draw_spinner(canvas, area, look.fg);
        } else if let Some(icon) = self.0.icon.get() {
            icons::draw(canvas, icon, area, look.fg);
        }
        let text = self.shown_text();
        if !text.is_empty() {
            let pos = Point::new(at.x + text_at.x, at.y + text_at.y);
            canvas.draw_text(&text, pos, size.font(), look.fg);
            if look.underline {
                let m = self.0.text_size.get();
                let line = Rect::new(Point::new(pos.x, pos.y + m.h - 2.0), Size::new(m.w, 1.0));
                canvas.fill_rect(line, look.fg);
            }
        }
    }
}

impl Widget for Button {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let size = self.0.size.get();
        let text_size = text.measure(&self.shown_text(), size.font());
        self.0.text_size.set(text_size);
        let (content, _, _) = self.content_layout();
        let (_, pad_y) = size.padding();
        // An icon-only button gets the same padding all round, and is as
        // tall as a text button.
        let pad_x = self.pad_x();
        let height = if self.is_icon_only() { content.h.max(text_size.h) } else { content.h };
        let width = if self.is_icon_only() { height } else { content.w };
        let natural = Size::new(
            (width + 2.0 * pad_x).max(self.0.min_width.get()),
            height + 2.0 * pad_y,
        );
        let size = constraints.constrain(natural);
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let rect = self.rect();
        let live = self.interactive();
        let hover = live && input.mouse.is_some_and(|p| rect.contains(p));
        let pressed = (hover && input.pressed_at.is_some_and(|p| rect.contains(p))) || self.flashing();
        let look = self.look(hover, pressed);
        if self.is_enabled() {
            self.paint_content(canvas, rect, &look);
        } else {
            canvas.with_opacity(DISABLED_OPACITY, |canvas| self.paint_content(canvas, rect, &look));
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let rect = self.rect();
        if self.interactive() && rect.contains(press) && rect.contains(release) {
            let button = self.clone();
            out.push(Box::new(move || button.fire()));
        }
    }

    /// Space or Enter clicks it (once focused with Tab).
    fn key(&self, key: &Key) -> bool {
        let press = matches!(key, Key::Enter) || *key == Key::Text(" ".into());
        if !press || !self.interactive() {
            return false;
        }
        self.0.key_flash.set(Some(Instant::now()));
        self.fire();
        true
    }

    fn focusable(&self) -> bool {
        self.is_enabled()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::in_rounded;
    use crate::prelude::*;

    #[test]
    fn disabled_and_loading_buttons_ignore_clicks_and_keys() {
        let count = Rc::new(Cell::new(0));
        let button = Button::new("Go");
        let c = count.clone();
        button.on_click(move |_| c.set(c.get() + 1));

        assert!(button.key(&Key::Enter));
        assert_eq!(count.get(), 1);

        button.set_enabled(false);
        assert!(!button.focusable());
        assert!(!button.key(&Key::Enter));
        button.perform_click();
        assert_eq!(count.get(), 1);

        button.set_enabled(true);
        button.set_loading(true);
        assert!(button.focusable());
        assert!(!button.key(&Key::Text(" ".into())));
        assert_eq!(count.get(), 1);

        button.set_loading(false);
        button.perform_click();
        assert_eq!(count.get(), 2);
    }

    #[test]
    fn sizes_change_the_natural_size() {
        let Ok(text) = Text::load_default() else { return };
        let loose = Constraints::loose(Size::new(1000.0, 1000.0));
        let measure = |b: Button| b.layout(&text, Point::ZERO, loose);
        let small = measure(Button::new("Save").size(ControlSize::Small));
        let medium = measure(Button::new("Save"));
        let large = measure(Button::new("Save").size(ControlSize::Large));
        assert!(small.w < medium.w && medium.w < large.w);
        assert!(small.h < medium.h && medium.h < large.h);

        let wide = measure(Button::new("OK").min_width(120.0));
        assert_eq!(wide.w, 120.0);
        let icon = measure(Button::from_icon(Icon::Menu));
        assert_eq!(icon.w, icon.h);
        // Loading text replaces the text while loading.
        let busy = Button::new("Go").loading_text("Saving the document");
        let idle = measure(busy.clone());
        busy.set_loading(true);
        assert!(measure(busy).w > idle.w);
    }

    #[test]
    fn rounded_rect_test_matches_corners() {
        let r = Rect::new(Point::ZERO, Size::new(20.0, 10.0));
        assert!(in_rounded(r, 4.0, Point::new(10.0, 5.0)));
        assert!(!in_rounded(r, 4.0, Point::new(0.2, 0.2)));
        assert!(in_rounded(r, 0.0, Point::new(0.2, 0.2)));
    }
}
