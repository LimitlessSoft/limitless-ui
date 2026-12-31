use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessNode, AccessRole};
use crate::ui::container::{Children, Container};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Widget, WidgetBase};
use crate::ui::window::{Window, WindowRef};

use super::tooltip::{arrow_along, paint_arrow, place_beside, Placement, Side, ARROW};

/// Space between the popover's edge and its content.
const PAD: f32 = 12.0;
/// Space between the popover (or its arrow) and its widget.
const GAP: f32 = 4.0;
/// Space between the title and the content.
const TITLE_GAP: f32 = 8.0;

/// A box of any widgets that opens beside another widget, with an arrow
/// pointing at it: like a tooltip, but it stays open and can be used. A
/// click outside it or Escape closes it.
///
/// ```ignore
/// let form = Stack::vertical();
/// form.add(&Label::new("Width"));
/// form.add(&NumberBox::new());
/// let pop = Popover::new(&form).title("Dimensions").placement(Placement::Bottom);
/// button.on_click(move |b| pop.toggle(b));
/// ```
///
/// It goes on the side `placement` asks for (below by default), flipping
/// to the other side where there is no room. Keys go to the widget in it
/// that has focus.
///
/// Cloning gives another handle to the same popover, not a copy.
#[derive(Clone)]
pub struct Popover(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    children: Children,
    content: RefCell<Box<dyn Widget>>,
    title: RefCell<Option<String>>,
    placement: Cell<Placement>,
    arrow: Cell<bool>,
    /// The widget it opened beside, where it was then.
    anchor: Cell<Rect>,
    window: RefCell<WindowRef>,
    /// The side it went on and where its arrow points, from the last layout.
    side: Cell<Option<(Side, f32)>>,
    title_height: Cell<f32>,
}

impl Popover {
    /// A popover showing `content`. `content` should not also be added to
    /// a container.
    pub fn new(content: &dyn Widget) -> Self {
        let popover = Popover(Rc::new(Inner {
            base: WidgetBase::default(),
            children: Children::default(),
            content: RefCell::new(content.clone_box()),
            title: RefCell::new(None),
            placement: Cell::new(Placement::Bottom),
            arrow: Cell::new(true),
            anchor: Cell::new(Rect::default()),
            window: RefCell::new(WindowRef::default()),
            side: Cell::new(None),
            title_height: Cell::new(0.0),
        }));
        popover.0.children.add(content);
        popover
    }

    /// Which side of its widget it opens on (default below; `Auto` picks
    /// one with room).
    pub fn placement(self, placement: Placement) -> Self {
        self.0.placement.set(placement);
        self
    }

    /// Whether an arrow points at its widget (default true).
    pub fn arrow(self, arrow: bool) -> Self {
        self.0.arrow.set(arrow);
        self
    }

    /// A heading above the content.
    pub fn title(self, title: impl Into<String>) -> Self {
        *self.0.title.borrow_mut() = Some(title.into());
        self
    }

    /// Show `content` instead.
    pub fn set_content(&self, content: &dyn Widget) {
        *self.0.content.borrow_mut() = content.clone_box();
        self.0.children.clear();
        self.0.children.add(content);
    }

    /// Open it beside `widget`, closing any other popup or menu. Does
    /// nothing if the widget is not in a window.
    pub fn open(&self, widget: &dyn Widget) {
        let Some(window) = widget.find_window() else { return };
        self.0.anchor.set(widget.rect());
        *self.0.window.borrow_mut() = window.downgrade();
        self.0.children.set_window(window.downgrade());
        window.open_popup(self);
    }

    /// Open it beside `widget`, or close it if it is open.
    pub fn toggle(&self, widget: &dyn Widget) {
        if self.is_open() {
            self.close();
        } else {
            self.open(widget);
        }
    }

    pub fn close(&self) {
        if let Some(window) = self.window() {
            window.close_layer(&self.0.base);
        }
    }

    pub fn is_open(&self) -> bool {
        self.window().is_some_and(|w| w.is_popup(&self.0.base))
    }

    fn window(&self) -> Option<Window> {
        self.0.window.borrow().get()
    }
}

impl Container for Popover {
    fn children(&self) -> &Children {
        &self.0.children
    }
}

impl Widget for Popover {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        Some(AccessNode::new(AccessRole::Dialog).name(self.0.title.borrow().clone().unwrap_or_default()))
    }

    /// `origin` and `constraints.max` are the window's content area; the
    /// popover places itself beside its widget, inside it.
    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let area = Rect::new(origin, constraints.max);
        let font = theme::current().font_size;
        let title = self.0.title.borrow().clone();
        let title_h = if title.is_some() { text.line_height(font) + TITLE_GAP } else { 0.0 };
        let title_w = title.as_ref().map_or(0.0, |t| text.measure(t, font).w);
        self.0.title_height.set(title_h);
        let content = self.0.content.borrow();
        let room = Size::new((area.w - 2.0 * PAD - 8.0).max(0.0), (area.h - 2.0 * PAD - title_h - 8.0).max(0.0));
        let inner = content.layout(text, origin, Constraints::loose(room));
        let size = Size::new(inner.w.max(title_w) + 2.0 * PAD, inner.h + title_h + 2.0 * PAD);
        let arrow = self.0.arrow.get();
        let gap = if arrow { GAP + ARROW } else { GAP };
        let anchor = self.0.anchor.get();
        let (rect, side) = place_beside(anchor, size, area, self.0.placement.get(), gap);
        self.0.side.set(arrow.then(|| (side, arrow_along(rect, anchor, side))));
        content.layout(text, Point::new(rect.x + PAD, rect.y + PAD + title_h), Constraints::tight(inner));
        self.0.base.set_rect(rect);
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let rect = self.rect();
        if rect.w <= 0.0 {
            return;
        }
        canvas.fill_rounded_rect(
            Rect::new(Point::new(rect.x, rect.y + 2.0), Size::new(rect.w, rect.h)),
            t.radius,
            Color::rgba(0x000000, 60),
        );
        canvas.fill_rounded_rect(rect, t.radius, t.border);
        canvas.fill_rounded_rect(rect.inset(1.0), t.radius - 1.0, t.surface);
        if let Some((side, along)) = self.0.side.get() {
            paint_arrow(canvas, rect, side, along, t.surface, t.border);
        }
        if let Some(title) = self.0.title.borrow().as_ref() {
            canvas.draw_text(title, Point::new(rect.x + PAD, rect.y + PAD), t.font_size, t.text);
        }
        canvas.with_clip(rect.inset(1.0), |c| self.0.children.paint(c, input));
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        self.0.children.click(press, release, out);
    }

    fn as_container(&self) -> Option<&dyn Container> {
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    #[test]
    fn opens_beside_its_widget_and_toggles() {
        let Ok(text) = Text::load_default() else { return };
        let window = Window::new("test");
        let button = Button::new("Options");
        window.add_at(&button, 100.0, 100.0);
        window.begin_layout();
        window.content().layout(&text, Point::ZERO, Constraints::tight(Size::new(600.0, 400.0)));
        let inside = Button::new("Inside");
        let pop = Popover::new(&inside).title("Options").placement(Placement::Right);
        pop.toggle(&button);
        assert!(pop.is_open());
        pop.layout(&text, Point::ZERO, Constraints::loose(Size::new(600.0, 400.0)));
        let (b, p) = (button.rect(), pop.rect());
        assert!(p.x >= b.x + b.w + ARROW);
        assert!(matches!(pop.0.side.get(), Some((Side::Right, _))));
        // Its content is inside it, below the title, and can be clicked.
        let r = inside.rect();
        assert!(p.contains(r.origin()) && r.y > p.y + PAD);
        let clicked = Rc::new(Cell::new(false));
        let c = clicked.clone();
        inside.on_click(move |_| c.set(true));
        let at = Point::new(r.x + 2.0, r.y + 2.0);
        let mut actions = Vec::new();
        pop.click(at, at, &mut actions);
        actions.into_iter().for_each(|a| a());
        assert!(clicked.get());

        pop.toggle(&button);
        assert!(!pop.is_open());
        // A press outside closes it.
        pop.open(&button);
        window.press_target(Point::new(590.0, 390.0));
        assert!(!pop.is_open());
    }
}
