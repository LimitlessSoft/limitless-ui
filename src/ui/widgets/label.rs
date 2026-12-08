use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::theme;
use crate::ui::widget::{Input, Widget, WidgetBase};

/// A piece of text.
///
/// Cloning gives another handle to the same label, not a copy.
#[derive(Clone)]
pub struct Label(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    text: RefCell<String>,
    size: Cell<f32>,
    color: Cell<Color>,
}

impl Label {
    pub fn new(text: impl Into<String>) -> Self {
        Label(Rc::new(Inner {
            base: WidgetBase::default(),
            text: RefCell::new(text.into()),
            size: Cell::new(theme::FONT_SIZE),
            color: Cell::new(theme::TEXT),
        }))
    }

    /// Font size, for `Label::new("..").size(20.0)`.
    pub fn size(self, size: f32) -> Self {
        self.0.size.set(size);
        self
    }

    /// Text color, for `Label::new("..").color(theme::TEXT_DIM)`.
    pub fn color(self, color: Color) -> Self {
        self.0.color.set(color);
        self
    }

    pub fn text(&self) -> String {
        self.0.text.borrow().clone()
    }

    pub fn set_text(&self, text: impl Into<String>) {
        *self.0.text.borrow_mut() = text.into();
    }
}

impl Widget for Label {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, _max: Size) -> Size {
        let size = text.measure(&self.0.text.borrow(), self.0.size.get());
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, _input: &Input) {
        canvas.draw_text(
            &self.0.text.borrow(),
            self.rect().origin(),
            self.0.size.get(),
            self.0.color.get(),
        );
    }
}
