use std::cell::Cell;
use std::rc::Rc;

use crate::base::color::Color;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::container::{ChildData, Children, Container};
use crate::ui::style::{Border, BoxShadow};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Widget, WidgetBase};

/// The simplest container: puts each child at the x/y you give it
/// (0,0 if you use plain `add`), and fills the space it is given.
/// Every window has one.
///
/// The positions belong to the panel, not to the widgets.
///
/// It can also be dressed as a box: `border`, `radius`, `shadow` and
/// `padding` (which moves every child in from the edges), and `clip` keeps
/// children from drawing outside it:
///
/// ```ignore
/// let boxed = Panel::new().surface().border(true).shadow(true).padding(12.0);
/// ```
///
/// Cloning gives another handle to the same panel, not a copy.
#[derive(Clone, Default)]
pub struct Panel(Rc<Inner>);

#[derive(Default)]
struct Inner {
    base: WidgetBase,
    children: Children,
    /// Child position relative to the panel's top-left corner.
    positions: ChildData<Point>,
    background: Cell<Option<Color>>,
    /// Fill with the current theme's `surface` (follows theme changes).
    surface: Cell<bool>,
    padding: Cell<f32>,
    border: Cell<Border>,
    border_color: Cell<Option<Color>>,
    /// `None`: the theme's radius.
    radius: Cell<Option<f32>>,
    shadow: Cell<BoxShadow>,
    clip: Cell<bool>,
}

impl Panel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Fill the panel's whole area with `color` (corners rounded by the theme's `radius`).
    pub fn background(self, color: Color) -> Self {
        self.0.background.set(Some(color));
        self
    }

    /// Fill the panel with the theme's `surface` color, following theme
    /// switches (unlike `.background(theme::current().surface)`, which
    /// copies today's color).
    pub fn surface(self) -> Self {
        self.0.surface.set(true);
        self
    }

    /// Move every child in by `padding` from the top-left corner, and keep
    /// that much room at the right and bottom (default 0).
    pub fn padding(self, padding: f32) -> Self {
        self.0.padding.set(padding.max(0.0));
        self
    }

    /// Draw a border around the panel: `true` for a thin line, or a
    /// `Border` with its own widths, color and dashes (default false).
    pub fn border(self, border: impl Into<Border>) -> Self {
        self.0.border.set(border.into());
        self
    }

    /// Color of the border (default: the theme's border color). Turns the
    /// border on.
    pub fn border_color(self, color: Color) -> Self {
        self.0.border_color.set(Some(color));
        if self.0.border.get().is_none() {
            self.0.border.set(true.into());
        }
        self
    }

    /// Corner radius of the background and border (default: the theme's).
    pub fn radius(self, radius: f32) -> Self {
        self.0.radius.set(Some(radius.max(0.0)));
        self
    }

    /// Draw a soft shadow around the panel (default false): `true` for the
    /// theme's, or a `Shadow` of your own. Looks best with a background.
    pub fn shadow(self, shadow: impl Into<BoxShadow>) -> Self {
        self.0.shadow.set(shadow.into());
        self
    }

    /// Cut off children where they stick out of the panel (default false).
    pub fn clip(self, on: bool) -> Self {
        self.0.clip.set(on);
        self
    }

    /// Add a widget at `x`, `y` (relative to the panel's top-left corner).
    pub fn add_at(&self, widget: &dyn Widget, x: f32, y: f32) {
        self.add(widget);
        self.move_to(widget, x, y);
    }

    /// Move a widget that is already in this panel.
    pub fn move_to(&self, widget: &dyn Widget, x: f32, y: f32) {
        self.0.positions.set(widget, Point::new(x, y));
    }

    /// Where a widget sits in this panel (0,0 if never moved).
    pub fn position_of(&self, widget: &dyn Widget) -> Point {
        self.0.positions.get(widget).unwrap_or(Point::ZERO)
    }
}

impl Widget for Panel {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let max = constraints.max;
        self.0.positions.forget_removed(&self.0.children);
        // How far the children reach, for an axis with unlimited room (as
        // inside a ScrollView): the panel is then as big as its content.
        let pad = self.0.padding.get();
        let mut extent = Size::default();
        self.0.children.for_each(|child| {
            let p = self.position_of(child);
            let p = Point::new(p.x + pad, p.y + pad);
            let child_origin = Point::new(origin.x + p.x, origin.y + p.y);
            let room = Size::new((max.w - p.x - pad).max(0.0), (max.h - p.y - pad).max(0.0));
            let s = child.layout(text, child_origin, Constraints::loose(room));
            extent = Size::new(extent.w.max(p.x + s.w + pad), extent.h.max(p.y + s.h + pad));
        });
        let size = Size::new(
            if max.w.is_finite() { max.w } else { extent.w },
            if max.h.is_finite() { max.h } else { extent.h },
        );
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let (r, radius) = (self.rect(), self.0.radius.get().unwrap_or(t.radius));
        canvas.draw_shadow(r, radius, self.0.shadow.get().resolve());
        let surface = self.0.surface.get().then_some(t.surface);
        if let Some(bg) = self.0.background.get().or(surface) {
            canvas.fill_rounded_rect(r, radius, bg);
        }
        if self.0.clip.get() {
            canvas.with_clip(r, |canvas| self.0.children.paint(canvas, input));
        } else {
            self.0.children.paint(canvas, input);
        }
        self.0.border.get().paint(canvas, r, radius, self.0.border_color.get().unwrap_or(t.border));
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        self.0.children.click(press, release, out);
    }

    fn as_container(&self) -> Option<&dyn Container> {
        Some(self)
    }
}

impl Container for Panel {
    fn children(&self) -> &Children {
        &self.0.children
    }
}

/// Draw the outline of a rounded rectangle, `width` thick, inside `r`.
/// Unlike filling a bigger rectangle and a smaller one on top, it leaves
/// the inside as it was.
pub(crate) fn stroke_rounded_rect(canvas: &mut Canvas, r: Rect, radius: f32, width: f32, color: Color) {
    canvas.stroke_rounded_rect(r, radius, width, color);
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;

    #[test]
    fn positions_follow_the_widget_not_the_handle() {
        let panel = Panel::new();
        let button = Button::new("a");
        panel.add_at(&button, 10.0, 20.0);

        // Another handle to the same button finds the same position.
        let same = button.clone();
        assert_eq!(panel.position_of(&same), Point::new(10.0, 20.0));

        panel.move_to(&same, 5.0, 6.0);
        assert_eq!(panel.position_of(&button), Point::new(5.0, 6.0));

        // A different widget is unaffected.
        assert_eq!(panel.position_of(&Button::new("b")), Point::ZERO);
    }

    #[test]
    fn padding_moves_children_in() {
        let Ok(text) = Text::load_default() else { return };
        let panel = Panel::new().padding(10.0);
        let label = Label::new("x");
        panel.add_at(&label, 5.0, 6.0);
        panel.layout(&text, Point::ZERO, Constraints::loose(Size::new(200.0, 100.0)));
        assert_eq!((label.rect().x, label.rect().y), (15.0, 16.0));
    }
}
