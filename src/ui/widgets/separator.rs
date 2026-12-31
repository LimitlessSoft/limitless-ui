use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessNode, AccessRole};
use crate::ui::theme;
use crate::ui::widget::{Align, Constraints, Input, Widget, WidgetBase};
use crate::ui::widgets::Axis;

/// Space between the line and its label.
const LABEL_GAP: f32 = 8.0;
/// Label text size, as a share of the theme's font size.
const LABEL_SCALE: f32 = 0.85;
/// Length of the dashes and the gaps between them, in line thicknesses.
const DASH: f32 = 4.0;
const DASH_GAP: f32 = 3.0;
/// Gap between dots, in line thicknesses.
const DOT_GAP: f32 = 2.0;

/// How a separator's line is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SeparatorStyle {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

/// A thin line between groups of widgets: horizontal (`Separator::horizontal`,
/// for vertical stacks and menus) or vertical (`Separator::vertical`, for
/// toolbars). Drawn in the theme's `border` color unless given one.
///
/// ```ignore
/// let menu = Stack::vertical().width(Sizing::Fixed(160.0)).content_width(Sizing::Fill);
/// menu.add(&Button::new("Open"));
/// menu.add(&Separator::horizontal());
/// menu.add(&Button::new("Quit"));
/// ```
///
/// It takes all the length it is offered (the width of a horizontal one),
/// so in a stack that sizes itself to its children (`Sizing::Fit`) it makes
/// the stack as wide as it can be. Give the stack a size, or the separator
/// a `length`.
///
/// A label puts text in the line, e.g. "OR" between two ways to sign in
/// or a section title; `label_align` moves it to the start or end. Lines
/// can be `Dashed` or `Dotted`, and `inset` shortens them at both ends.
///
/// ```ignore
/// form.add(&Separator::horizontal().label("OR"));
/// form.add(&Separator::horizontal().label("Advanced").label_align(Align::Start));
/// form.add(&Separator::horizontal().style(SeparatorStyle::Dashed));
/// ```
///
/// Cloning gives another handle to the same separator, not a copy.
#[derive(Clone)]
pub struct Separator(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    axis: Axis,
    thickness: Cell<f32>,
    /// Empty space on each side of the line, across it.
    margin: Cell<f32>,
    /// `None`: all the length offered.
    length: Cell<Option<f32>>,
    /// `None`: the theme's `border`.
    color: Cell<Option<Color>>,
    style: Cell<SeparatorStyle>,
    /// Space left empty at both ends of the line.
    inset: Cell<f32>,
    /// Text in the line ("" for none).
    label: RefCell<String>,
    label_align: Cell<Align>,
    /// Label size, measured in `layout`.
    label_size: Cell<Size>,
}

impl Separator {
    /// A line running left to right.
    pub fn horizontal() -> Self {
        Self::new(Axis::Horizontal)
    }

    /// A line running top to bottom.
    pub fn vertical() -> Self {
        Self::new(Axis::Vertical)
    }

    pub fn new(axis: Axis) -> Self {
        Separator(Rc::new(Inner {
            base: WidgetBase::default(),
            axis,
            thickness: Cell::new(1.0),
            margin: Cell::new(4.0),
            length: Cell::new(None),
            color: Cell::new(None),
            style: Cell::new(SeparatorStyle::Solid),
            inset: Cell::new(0.0),
            label: RefCell::new(String::new()),
            label_align: Cell::new(Align::Center),
            label_size: Cell::new(Size::default()),
        }))
    }

    /// How thick the line is (default 1).
    pub fn thickness(self, thickness: f32) -> Self {
        self.0.thickness.set(thickness.max(0.0));
        self
    }

    /// Empty space on each side of the line (default 4), on top of the
    /// container's own spacing.
    pub fn margin(self, margin: f32) -> Self {
        self.0.margin.set(margin.max(0.0));
        self
    }

    /// A fixed length instead of all the room offered.
    pub fn length(self, length: f32) -> Self {
        self.0.length.set(Some(length.max(0.0)));
        self
    }

    pub fn color(self, color: Color) -> Self {
        self.0.color.set(Some(color));
        self
    }

    /// Solid (default), dashed or dotted.
    pub fn style(self, style: SeparatorStyle) -> Self {
        self.0.style.set(style);
        self
    }

    /// Leave this much empty at both ends of the line, e.g. to line up
    /// with indented menu items.
    pub fn inset(self, inset: f32) -> Self {
        self.0.inset.set(inset.max(0.0));
        self
    }

    /// Text in the middle of the line (see `label_align`).
    pub fn label(self, text: impl Into<String>) -> Self {
        self.set_label(text);
        self
    }

    /// Where the label sits along the line (default centered). In a
    /// vertical separator, `Start` is the top.
    pub fn label_align(self, align: Align) -> Self {
        self.0.label_align.set(align);
        self
    }

    /// Change the label; "" removes it.
    pub fn set_label(&self, text: impl Into<String>) {
        *self.0.label.borrow_mut() = text.into();
    }

    pub fn get_label(&self) -> String {
        self.0.label.borrow().clone()
    }

    fn label_font() -> f32 {
        theme::current().font_size * LABEL_SCALE
    }

    /// Draw a line from `a` to `b` along `axis` (`at` is its position across).
    fn draw_line(&self, canvas: &mut Canvas, axis: Axis, from: f32, to: f32, at: f32, color: Color) {
        let t = self.0.thickness.get();
        if to <= from || t <= 0.0 {
            return;
        }
        let seg = |canvas: &mut Canvas, a: f32, b: f32| {
            let r = match axis {
                Axis::Horizontal => Rect::new(Point::new(a, at), Size::new(b - a, t)),
                Axis::Vertical => Rect::new(Point::new(at, a), Size::new(t, b - a)),
            };
            canvas.fill_rect(r, color);
        };
        match self.0.style.get() {
            SeparatorStyle::Solid => seg(canvas, from, to),
            SeparatorStyle::Dashed => {
                let mut p = from;
                while p < to {
                    seg(canvas, p, (p + DASH * t).min(to));
                    p += (DASH + DASH_GAP) * t;
                }
            }
            SeparatorStyle::Dotted => {
                let mut p = from;
                while p < to {
                    let d = t.min(to - p);
                    let r = match axis {
                        Axis::Horizontal => Rect::new(Point::new(p, at), Size::new(d, t)),
                        Axis::Vertical => Rect::new(Point::new(at, p), Size::new(t, d)),
                    };
                    canvas.fill_rounded_rect(r, t / 2.0, color);
                    p += (1.0 + DOT_GAP) * t;
                }
            }
        }
    }
}

impl Widget for Separator {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    /// A plain line says nothing.
    fn access_node(&self) -> Option<AccessNode> {
        Some(AccessNode::new(AccessRole::Label).name(self.get_label()))
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let label = self.0.label.borrow();
        let label_size = if label.is_empty() { Size::default() } else { text.measure(&label, Self::label_font()) };
        self.0.label_size.set(label_size);
        let mut across = self.0.thickness.get() + 2.0 * self.0.margin.get();
        // The label must fit across the line.
        across = across.max(match self.0.axis {
            Axis::Horizontal => label_size.h,
            Axis::Vertical => label_size.w,
        });
        let (min, max) = match self.0.axis {
            Axis::Horizontal => (constraints.min.w, constraints.max.w),
            Axis::Vertical => (constraints.min.h, constraints.max.h),
        };
        // Unlimited room (e.g. in a sideways `ScrollView`): as short as allowed.
        let length = self.0.length.get().unwrap_or(if max.is_finite() { max } else { min });
        let size = constraints.constrain(match self.0.axis {
            Axis::Horizontal => Size::new(length, across),
            Axis::Vertical => Size::new(across, length),
        });
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, _input: &Input) {
        let r = self.rect();
        let t = self.0.thickness.get();
        let axis = self.0.axis;
        let theme = theme::current();
        let color = self.0.color.get().unwrap_or(theme.border);
        let inset = self.0.inset.get();
        let (start, len, at) = match axis {
            Axis::Horizontal => (r.x + inset, r.w - 2.0 * inset, r.y + (r.h - t) / 2.0),
            Axis::Vertical => (r.y + inset, r.h - 2.0 * inset, r.x + (r.w - t) / 2.0),
        };
        let end = start + len.max(0.0);
        let label = self.0.label.borrow();
        if label.is_empty() {
            self.draw_line(canvas, axis, start, end, at, color);
            return;
        }
        // Line, gap, label, gap, line; the label never pushes out of the rect.
        let ls = self.0.label_size.get();
        let along = match axis {
            Axis::Horizontal => ls.w,
            Axis::Vertical => ls.h,
        };
        let room = (end - start - along - 2.0 * LABEL_GAP).max(0.0);
        // Start/End labels keep a short stub of line before/after them.
        let stub = (room * 0.08).min(24.0);
        let before = match self.0.label_align.get() {
            Align::Start => stub,
            Align::Center => room / 2.0,
            Align::End => room - stub,
        };
        let label_at = start + before + LABEL_GAP;
        self.draw_line(canvas, axis, start, start + before, at, color);
        self.draw_line(canvas, axis, label_at + along + LABEL_GAP, end, at, color);
        let pos = match axis {
            Axis::Horizontal => Point::new(label_at, r.y + (r.h - ls.h) / 2.0),
            Axis::Vertical => Point::new(r.x + (r.w - ls.w) / 2.0, label_at),
        };
        canvas.with_clip(r, |canvas| {
            canvas.draw_text(&label, pos, Self::label_font(), theme.text_dim);
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;

    fn lay_out(root: &dyn Widget, w: f32, h: f32) -> Option<Size> {
        let text = Text::load_default().ok()?;
        Some(root.layout(&text, Point::ZERO, Constraints::loose(Size::new(w, h))))
    }

    #[test]
    fn horizontal_spans_a_menu_and_vertical_a_toolbar() {
        let menu = Stack::vertical().width(Sizing::Fixed(160.0)).content_width(Sizing::Fill).spacing(0.0);
        let line = Separator::horizontal().margin(3.0).thickness(2.0);
        menu.add(&Button::new("a"));
        menu.add(&line);
        if lay_out(&menu, 500.0, 500.0).is_none() {
            return;
        }
        assert_eq!(line.rect().w, 160.0);
        assert_eq!(line.rect().h, 8.0);

        let bar = Stack::horizontal().height(Sizing::Fixed(30.0)).spacing(0.0);
        let line = Separator::vertical();
        bar.add(&line);
        lay_out(&bar, 500.0, 500.0);
        assert_eq!((line.rect().w, line.rect().h), (9.0, 30.0));

        let short = Separator::horizontal().length(20.0);
        lay_out(&short, 500.0, 500.0);
        assert_eq!(short.rect().w, 20.0);
    }

    #[test]
    fn label_makes_room_across_the_line() {
        let plain = Separator::horizontal();
        let labeled = Separator::horizontal().label("OR").style(SeparatorStyle::Dashed);
        if lay_out(&plain, 300.0, 300.0).is_none() {
            return;
        }
        lay_out(&labeled, 300.0, 300.0);
        assert!(labeled.rect().h > plain.rect().h);
        assert_eq!(labeled.rect().w, 300.0);
        let tall = Separator::vertical().label("OR").length(100.0);
        lay_out(&tall, 300.0, 300.0);
        assert!(tall.rect().w > 9.0);
        assert_eq!(labeled.get_label(), "OR");
    }
}
