use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::theme;
use crate::ui::widget::{Action, Input, Widget, WidgetBase};

const PAD_X: f32 = 16.0;
const PAD_Y: f32 = 8.0;

type ClickFn = Box<dyn FnMut(&Button)>;

/// A clickable button.
///
/// ```ignore
/// let button = Button::new("Click me");
/// button.on_click(|button| button.set_text("Clicked!"));
/// window.add(&button);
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
}

impl Button {
    pub fn new(text: impl Into<String>) -> Self {
        Button(Rc::new(Inner {
            text: RefCell::new(text.into()),
            base: WidgetBase::default(),
            on_click: RefCell::new(None),
            text_size: Cell::new(Size::default()),
        }))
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

    fn fire(&self) {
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

    fn layout(&self, text: &Text, origin: Point, _max: Size) -> Size {
        let text_size = text.measure(&self.0.text.borrow(), theme::FONT_SIZE);
        self.0.text_size.set(text_size);
        let size = Size::new(text_size.w + 2.0 * PAD_X, text_size.h + 2.0 * PAD_Y);
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let rect = self.rect();
        let text_size = self.0.text_size.get();
        let hover = input.mouse.is_some_and(|p| rect.contains(p));
        let pressed = hover && input.pressed_at.is_some_and(|p| rect.contains(p));
        let bg = if pressed {
            theme::ACCENT_PRESSED
        } else if hover {
            theme::ACCENT_HOVER
        } else {
            theme::ACCENT
        };
        canvas.fill_rounded_rect(rect, theme::RADIUS, bg);

        let pos = Point::new(
            rect.x + (rect.w - text_size.w) / 2.0,
            rect.y + (rect.h - text_size.h) / 2.0,
        );
        canvas.draw_text(&self.0.text.borrow(), pos, theme::FONT_SIZE, theme::TEXT);
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let rect = self.rect();
        if rect.contains(press) && rect.contains(release) {
            let button = self.clone();
            out.push(Box::new(move || button.fire()));
        }
    }
}
