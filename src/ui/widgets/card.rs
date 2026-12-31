use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessNode, AccessRole};
use crate::ui::container::{ChildData, Children, Container};
use crate::ui::style::{Border, BoxShadow};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Sizing, Widget, WidgetBase};
use crate::ui::widgets::panel::stroke_rounded_rect;

/// Default room inside a card's edges.
const CARD_PADDING: f32 = 16.0;
/// Gap between the title and the description.
const TITLE_GAP: f32 = 4.0;

/// Which part of a `Card` a child is in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Slot {
    Body,
    /// Top-right corner of the header (a menu button, a badge...).
    Action,
    Footer,
}

/// A raised box with an optional header (a title, a dimmer description and
/// an action widget at its right), a body and a footer:
///
/// ```ignore
/// let card = Card::new()
///     .title("Create project")
///     .description("Deploy your new project in one click.")
///     .width(Sizing::Fixed(320.0));
/// card.add(&name_box);            // the body, top to bottom
/// card.set_footer(&buttons);      // below a line, at the bottom
/// card.set_action(&menu_button);  // top-right of the header
/// ```
///
/// It has the theme's surface color, a border and a soft shadow; each can
/// be changed (`background`, `border`, `shadow`). Body children keep their
/// natural size; `fill_body(true)` stretches them across the card.
///
/// Cloning gives another handle to the same card, not a copy.
#[derive(Clone)]
pub struct Card(Rc<CardInner>);

struct CardInner {
    base: WidgetBase,
    children: Children,
    slots: ChildData<Slot>,
    title: RefCell<String>,
    description: RefCell<String>,
    padding: Cell<f32>,
    /// `None`: the theme's spacing.
    spacing: Cell<Option<f32>>,
    width: Cell<Sizing>,
    height: Cell<Sizing>,
    background: Cell<Option<Color>>,
    border: Cell<Border>,
    /// `None`: the theme's.
    border_color: Cell<Option<Color>>,
    radius: Cell<Option<f32>>,
    shadow: Cell<BoxShadow>,
    fill_body: Cell<bool>,
    /// From the last layout: where the header text goes, and the line
    /// above the footer (if any).
    title_at: Cell<Point>,
    description_at: Cell<Point>,
    footer_line: Cell<Option<Rect>>,
}

impl Default for Card {
    fn default() -> Self {
        Self::new()
    }
}

impl Card {
    pub fn new() -> Self {
        Card(Rc::new(CardInner {
            base: WidgetBase::default(),
            children: Children::default(),
            slots: ChildData::default(),
            title: RefCell::new(String::new()),
            description: RefCell::new(String::new()),
            padding: Cell::new(CARD_PADDING),
            spacing: Cell::new(None),
            width: Cell::new(Sizing::Fit),
            height: Cell::new(Sizing::Fit),
            background: Cell::new(None),
            border: Cell::new(true.into()),
            border_color: Cell::new(None),
            radius: Cell::new(None),
            shadow: Cell::new(true.into()),
            fill_body: Cell::new(false),
            title_at: Cell::new(Point::ZERO),
            description_at: Cell::new(Point::ZERO),
            footer_line: Cell::new(None),
        }))
    }

    /// Bold-ish header line (empty: none).
    pub fn title(self, title: impl Into<String>) -> Self {
        self.set_title(title);
        self
    }

    /// Dimmer line under the title (empty: none).
    pub fn description(self, text: impl Into<String>) -> Self {
        *self.0.description.borrow_mut() = text.into();
        self
    }

    pub fn set_title(&self, title: impl Into<String>) {
        *self.0.title.borrow_mut() = title.into();
    }

    /// Room inside the card's edges (default 16).
    pub fn padding(self, padding: f32) -> Self {
        self.0.padding.set(padding.max(0.0));
        self
    }

    /// Gap between header, body children and footer (default: the theme's
    /// spacing).
    pub fn spacing(self, spacing: f32) -> Self {
        self.0.spacing.set(Some(spacing));
        self
    }

    /// How wide the card is (default `Sizing::Fit`).
    pub fn width(self, sizing: Sizing) -> Self {
        self.0.width.set(sizing);
        self
    }

    /// How tall the card is (default `Sizing::Fit`). With `Fill` or
    /// `Fixed`, the footer sits at the bottom.
    pub fn height(self, sizing: Sizing) -> Self {
        self.0.height.set(sizing);
        self
    }

    /// Fill color (default: the theme's surface).
    pub fn background(self, color: Color) -> Self {
        self.0.background.set(Some(color));
        self
    }

    /// Draw a border (default true): a thin line, or a `Border` with its
    /// own widths, color and dashes.
    pub fn border(self, border: impl Into<Border>) -> Self {
        self.0.border.set(border.into());
        self
    }

    /// Color of the border and of the line above the footer (default: the
    /// theme's border color).
    pub fn border_color(self, color: Color) -> Self {
        self.0.border_color.set(Some(color));
        self
    }

    /// Corner radius (default: the theme's).
    pub fn radius(self, radius: f32) -> Self {
        self.0.radius.set(Some(radius.max(0.0)));
        self
    }

    /// Draw a soft shadow around the card (default true): the theme's, or a
    /// `Shadow` of your own.
    pub fn shadow(self, shadow: impl Into<BoxShadow>) -> Self {
        self.0.shadow.set(shadow.into());
        self
    }

    /// Stretch body children across the card (default false).
    pub fn fill_body(self, on: bool) -> Self {
        self.0.fill_body.set(on);
        self
    }

    /// Put `widget` at the bottom of the card, below a line (replacing any
    /// footer set before).
    pub fn set_footer(&self, widget: &dyn Widget) {
        self.replace_slot(Slot::Footer, widget);
    }

    /// Put `widget` at the right of the header (replacing any set before).
    pub fn set_action(&self, widget: &dyn Widget) {
        self.replace_slot(Slot::Action, widget);
    }

    fn replace_slot(&self, slot: Slot, widget: &dyn Widget) {
        if let Some(old) = self.child_in(slot) {
            self.0.children.remove(old.as_ref());
        }
        self.0.children.add(widget);
        self.0.slots.set(widget, slot);
    }

    fn slot_of(&self, widget: &dyn Widget) -> Slot {
        self.0.slots.get(widget).unwrap_or(Slot::Body)
    }

    fn child_in(&self, slot: Slot) -> Option<Box<dyn Widget>> {
        let mut found = None;
        self.0.children.for_each_all(|c| {
            if found.is_none() && self.slot_of(c) == slot {
                found = Some(c.clone_box());
            }
        });
        found
    }
}

/// The size along one axis of a box sized by `sizing`.
fn own_size(sizing: Sizing, content: f32, available: f32) -> f32 {
    match sizing {
        Sizing::Fit => content.min(available),
        Sizing::Fill if available.is_finite() => available,
        Sizing::Fill => content,
        Sizing::Fixed(v) => v,
    }
}

impl Widget for Card {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let (title, more) = (self.0.title.borrow(), self.0.description.borrow());
        let node = AccessNode::new(AccessRole::Group).name(&*title).description(&*more);
        (!title.is_empty() || !more.is_empty()).then_some(node)
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let t = theme::current();
        let max = constraints.max;
        self.0.slots.forget_removed(&self.0.children);
        let p = self.0.padding.get();
        let gap = self.0.spacing.get().unwrap_or(t.spacing);
        let (width, height) = (self.0.width.get(), self.0.height.get());
        let outer_w = match width {
            Sizing::Fixed(v) => v,
            _ => max.w,
        };
        let inner_w = (outer_w - 2.0 * p).max(0.0);

        // Header: title and description on the left, the action at the right.
        let title = self.0.title.borrow().clone();
        let description = self.0.description.borrow().clone();
        let title_size = t.font_size + 2.0;
        let line = |s: &str, px: f32| if s.is_empty() { Size::default() } else { text.measure(s, px) };
        let (ts, ds) = (line(&title, title_size), line(&description, t.font_size));
        let action = self.child_in(Slot::Action).filter(|a| a.is_visible());
        let action_size = action
            .as_ref()
            .map(|a| a.layout(text, origin, Constraints::loose(Size::new(inner_w, max.h))))
            .unwrap_or_default();
        let text_h = ts.h + ds.h + if ts.h > 0.0 && ds.h > 0.0 { TITLE_GAP } else { 0.0 };
        let header_h = text_h.max(action_size.h);
        let header_w = ts.w.max(ds.w) + if action.is_some() { gap + action_size.w } else { 0.0 };

        // Body children, top to bottom, then the footer.
        let mut body = Vec::new();
        self.0.children.for_each(|c| {
            if self.slot_of(c) == Slot::Body {
                body.push(c.clone_box());
            }
        });
        let footer = self.child_in(Slot::Footer).filter(|f| f.is_visible());
        let fill = self.0.fill_body.get() && inner_w.is_finite();
        let body_room = |w: f32| {
            if fill {
                Constraints { min: Size::new(w, 0.0), max: Size::new(w, f32::INFINITY) }
            } else {
                Constraints::loose(Size::new(w, f32::INFINITY))
            }
        };
        // Measure everything at the room there is to find the natural width.
        let mut widest = header_w;
        for c in body.iter().chain(footer.iter()) {
            widest = widest.max(c.layout(text, origin, body_room(inner_w)).w);
        }
        let w = own_size(width, widest + 2.0 * p, max.w);
        let inner_w = (w - 2.0 * p).max(0.0);

        // Place them for real.
        let mut y = origin.y + p;
        let x = origin.x + p;
        self.0.title_at.set(Point::new(x, y + ((header_h - text_h) / 2.0).max(0.0)));
        self.0
            .description_at
            .set(Point::new(x, self.0.title_at.get().y + ts.h + if ts.h > 0.0 { TITLE_GAP } else { 0.0 }));
        if let Some(a) = &action {
            let at = Point::new(origin.x + w - p - action_size.w, y + (header_h - action_size.h) / 2.0);
            a.layout(text, at, Constraints::loose(Size::new(inner_w, max.h)));
        }
        let mut first = true;
        if header_h > 0.0 {
            y += header_h;
            first = false;
        }
        for c in &body {
            if !first {
                y += gap;
            }
            first = false;
            y += c.layout(text, Point::new(x, y), body_room(inner_w)).h;
        }
        let mut footer_h = 0.0;
        if let Some(f) = &footer {
            footer_h = f.layout(text, Point::new(x, y), body_room(inner_w)).h;
        }
        let content_h = y - origin.y + if footer.is_some() { gap + 1.0 + gap + footer_h } else { 0.0 } + p;
        let h = constraints.constrain(Size::new(w, own_size(height, content_h, max.h))).h;
        let size = constraints.constrain(Size::new(w, h));
        // The footer goes at the bottom, below a line.
        self.0.footer_line.set(None);
        if let Some(f) = &footer {
            let fy = origin.y + size.h - p - footer_h;
            f.layout(text, Point::new(x, fy), body_room(inner_w));
            self.0
                .footer_line
                .set(Some(Rect::new(Point::new(origin.x, (fy - gap - 1.0).round()), Size::new(size.w, 1.0))));
        }
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let r = self.rect();
        let radius = self.0.radius.get().unwrap_or(t.radius.max(4.0));
        let border = self.0.border_color.get().unwrap_or(t.border);
        canvas.draw_shadow(r, radius, self.0.shadow.get().resolve());
        canvas.fill_rounded_rect(r, radius, self.0.background.get().unwrap_or(t.surface));
        canvas.with_clip(r, |canvas| {
            let title = self.0.title.borrow();
            if !title.is_empty() {
                canvas.draw_text(&title, self.0.title_at.get(), t.font_size + 2.0, t.text);
            }
            let description = self.0.description.borrow();
            if !description.is_empty() {
                canvas.draw_text(&description, self.0.description_at.get(), t.font_size, t.text_dim);
            }
            if let Some(line) = self.0.footer_line.get() {
                canvas.fill_rect(line, border);
            }
            self.0.children.paint(canvas, input);
        });
        self.0.border.get().paint(canvas, r, radius, border);
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        self.0.children.click(press, release, out);
    }

    fn as_container(&self) -> Option<&dyn Container> {
        Some(self)
    }
}

impl Container for Card {
    fn children(&self) -> &Children {
        &self.0.children
    }
}

/// A titled frame around one child (WinForms' `GroupBox`, HTML's
/// `<fieldset>`): a thin border with the title set into its top edge.
///
/// ```ignore
/// let options = Stack::vertical();
/// options.add(&CheckBox::new("Bold"));
/// options.add(&CheckBox::new("Italic"));
/// let group = GroupBox::new("Font", &options);
/// ```
///
/// Its size is set with `width` and `height` (default `Fit`: around the
/// child).
///
/// Cloning gives another handle to the same group box, not a copy.
#[derive(Clone)]
pub struct GroupBox(Rc<GroupInner>);

struct GroupInner {
    base: WidgetBase,
    children: Children,
    title: RefCell<String>,
    /// `None`: the theme's padding.
    padding: Cell<Option<f32>>,
    width: Cell<Sizing>,
    height: Cell<Sizing>,
    border_color: Cell<Option<Color>>,
    /// The frame (the top edge runs through the title's middle).
    frame: Cell<Rect>,
}

/// Room left of the title, and around it in the gap of the top edge.
const NOTCH_INSET: f32 = 10.0;
const NOTCH_PAD: f32 = 4.0;

impl GroupBox {
    pub fn new(title: impl Into<String>, content: &dyn Widget) -> Self {
        let group = GroupBox(Rc::new(GroupInner {
            base: WidgetBase::default(),
            children: Children::default(),
            title: RefCell::new(title.into()),
            padding: Cell::new(None),
            width: Cell::new(Sizing::Fit),
            height: Cell::new(Sizing::Fit),
            border_color: Cell::new(None),
            frame: Cell::new(Rect::default()),
        }));
        group.0.children.add(content);
        group
    }

    /// Room between the frame and the child (default: the theme's padding).
    pub fn padding(self, padding: f32) -> Self {
        self.0.padding.set(Some(padding.max(0.0)));
        self
    }

    /// How wide the group box is (default `Sizing::Fit`).
    pub fn width(self, sizing: Sizing) -> Self {
        self.0.width.set(sizing);
        self
    }

    /// How tall the group box is (default `Sizing::Fit`).
    pub fn height(self, sizing: Sizing) -> Self {
        self.0.height.set(sizing);
        self
    }

    /// Color of the frame (default: the theme's border color).
    pub fn border_color(self, color: Color) -> Self {
        self.0.border_color.set(Some(color));
        self
    }

    pub fn set_title(&self, title: impl Into<String>) {
        *self.0.title.borrow_mut() = title.into();
    }

    pub fn title(&self) -> String {
        self.0.title.borrow().clone()
    }
}

impl Widget for GroupBox {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let title = self.0.title.borrow();
        (!title.is_empty()).then(|| AccessNode::new(AccessRole::Group).name(&*title))
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let t = theme::current();
        let max = constraints.max;
        let p = self.0.padding.get().unwrap_or(t.padding);
        let title_h = text.line_height(t.font_size);
        let title_w = text.measure(&self.0.title.borrow(), t.font_size).w;
        let (width, height) = (self.0.width.get(), self.0.height.get());
        let room = |s: Sizing, available: f32| match s {
            Sizing::Fixed(v) => v,
            _ => available,
        };
        let outer = Size::new(room(width, max.w), room(height, max.h));
        let inner = Size::new((outer.w - 2.0 * p).max(0.0), (outer.h - title_h - p).max(0.0));
        let at = Point::new(origin.x + p, origin.y + title_h + p / 2.0);
        let mut content = Size::default();
        self.0.children.for_each(|c| {
            let s = c.layout(text, at, Constraints::loose(inner));
            content = Size::new(content.w.max(s.w), content.h.max(s.h));
        });
        let natural =
            Size::new((content.w + 2.0 * p).max(title_w + 2.0 * (NOTCH_INSET + NOTCH_PAD)), content.h + title_h + p);
        let size =
            constraints.constrain(Size::new(own_size(width, natural.w, max.w), own_size(height, natural.h, max.h)));
        self.0.base.set_rect(Rect::new(origin, size));
        let top = origin.y + (title_h / 2.0).round();
        self.0.frame.set(Rect::new(Point::new(origin.x, top), Size::new(size.w, (size.h - (top - origin.y)).max(0.0))));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let (r, frame) = (self.rect(), self.0.frame.get());
        let color = self.0.border_color.get().unwrap_or(t.border);
        let title = self.0.title.borrow();
        let title_w = canvas.text().measure(&title, t.font_size).w;
        // The frame, with a gap in its top edge for the title.
        let gap_x0 = frame.x + NOTCH_INSET;
        let gap_x1 = (gap_x0 + title_w + 2.0 * NOTCH_PAD).min(frame.x + frame.w - NOTCH_INSET);
        let left = Rect::new(r.origin(), Size::new(gap_x0 - r.x, r.h));
        let right = Rect::new(Point::new(gap_x1, r.y), Size::new((r.x + r.w - gap_x1).max(0.0), r.h));
        let below = Rect::new(Point::new(r.x, frame.y + 2.0), Size::new(r.w, (frame.h - 2.0).max(0.0)));
        for clip in [left, right, below] {
            canvas.with_clip(clip, |canvas| stroke_rounded_rect(canvas, frame, t.radius, 1.0, color));
        }
        canvas.with_clip(r, |canvas| {
            canvas.draw_text(&title, Point::new(gap_x0 + NOTCH_PAD, r.y), t.font_size, t.text_dim);
        });
        self.0.children.paint(canvas, input);
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        self.0.children.click(press, release, out);
    }

    fn as_container(&self) -> Option<&dyn Container> {
        Some(self)
    }
}

impl Container for GroupBox {
    fn children(&self) -> &Children {
        &self.0.children
    }
}
