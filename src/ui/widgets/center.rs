use std::cell::Cell;
use std::rc::Rc;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::container::{Children, Container};
use crate::ui::widget::{Action, Align, Constraints, Input, Widget, WidgetBase};

/// Takes all the room it is given and puts its child in the middle (or,
/// with `align`, at any edge or corner). Inside unlimited room (a
/// ScrollView) it is just as big as the child.
///
/// ```ignore
/// let empty = Center::new(&Label::new("Nothing here yet"));
/// let corner = Center::new(&badge).align(Align::End, Align::Start); // top-right
/// ```
///
/// More children can be added; they are all placed the same way, on top
/// of each other.
///
/// Cloning gives another handle to the same widget, not a copy.
#[derive(Clone)]
pub struct Center(Rc<CenterInner>);

struct CenterInner {
    base: WidgetBase,
    children: Children,
    h: Cell<Align>,
    v: Cell<Align>,
}

impl Center {
    pub fn new(child: &dyn Widget) -> Self {
        let center = Center(Rc::new(CenterInner {
            base: WidgetBase::default(),
            children: Children::default(),
            h: Cell::new(Align::Center),
            v: Cell::new(Align::Center),
        }));
        center.0.children.add(child);
        center
    }

    /// Where the child goes across (`h`) and down (`v`); default centered
    /// both ways.
    pub fn align(self, h: Align, v: Align) -> Self {
        self.0.h.set(h);
        self.0.v.set(v);
        self
    }
}

impl Widget for Center {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let max = constraints.max;
        let mut sizes = Vec::new();
        let mut biggest = Size::default();
        self.0.children.for_each(|c| {
            let s = c.layout(text, origin, Constraints::loose(max));
            biggest = Size::new(biggest.w.max(s.w), biggest.h.max(s.h));
            sizes.push(s);
        });
        let size = constraints.constrain(Size::new(
            if max.w.is_finite() { max.w } else { biggest.w },
            if max.h.is_finite() { max.h } else { biggest.h },
        ));
        let (h, v) = (self.0.h.get(), self.0.v.get());
        let mut i = 0;
        self.0.children.for_each(|c| {
            let s = sizes[i];
            i += 1;
            let at = Point::new(
                origin.x + h.offset(size.w, s.w).round(),
                origin.y + v.offset(size.h, s.h).round(),
            );
            if at != origin {
                c.layout(text, at, Constraints::loose(max));
            }
        });
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        self.0.children.paint(canvas, input);
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        self.0.children.click(press, release, out);
    }

    fn as_container(&self) -> Option<&dyn Container> {
        Some(self)
    }
}

impl Container for Center {
    fn children(&self) -> &Children {
        &self.0.children
    }
}

/// Keeps its child at a fixed width-to-height ratio, as big as the room
/// allows (like a video or image frame): `AspectRatio::new(16.0 / 9.0, &w)`.
/// `max_width` caps how wide it gets. Inside unlimited width it uses
/// `max_width`, or else the child's natural width.
///
/// Cloning gives another handle to the same widget, not a copy.
#[derive(Clone)]
pub struct AspectRatio(Rc<AspectInner>);

struct AspectInner {
    base: WidgetBase,
    children: Children,
    ratio: Cell<f32>,
    max_width: Cell<Option<f32>>,
}

impl AspectRatio {
    /// `ratio` is width divided by height (16/9, 4/3, 1 for a square...).
    pub fn new(ratio: f32, child: &dyn Widget) -> Self {
        let aspect = AspectRatio(Rc::new(AspectInner {
            base: WidgetBase::default(),
            children: Children::default(),
            ratio: Cell::new(ratio.max(0.01)),
            max_width: Cell::new(None),
        }));
        aspect.0.children.add(child);
        aspect
    }

    /// Never wider than this.
    pub fn max_width(self, width: f32) -> Self {
        self.0.max_width.set(Some(width.max(0.0)));
        self
    }

    pub fn set_ratio(&self, ratio: f32) {
        self.0.ratio.set(ratio.max(0.01));
    }

    pub fn ratio(&self) -> f32 {
        self.0.ratio.get()
    }
}

/// The biggest size of `ratio` (w / h) within `max` and no wider than
/// `cap`; `natural` gives the width when nothing else does.
pub(crate) fn fit_ratio(ratio: f32, max: Size, cap: Option<f32>, natural: f32) -> Size {
    let mut w = max.w.min(cap.unwrap_or(f32::INFINITY));
    if !w.is_finite() {
        w = natural;
    }
    let mut h = w / ratio;
    if h > max.h {
        h = max.h;
        w = h * ratio;
    }
    Size::new(w, h)
}

impl Widget for AspectRatio {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let max = constraints.max;
        let ratio = self.0.ratio.get();
        let cap = self.0.max_width.get();
        let mut natural = 0.0f32;
        if !max.w.is_finite() && cap.is_none() {
            self.0
                .children
                .for_each(|c| natural = natural.max(c.layout(text, origin, Constraints::loose(max)).w));
        }
        let size = constraints.constrain(fit_ratio(ratio, max, cap, natural));
        self.0
            .children
            .for_each(|c| {
                c.layout(text, origin, Constraints::tight(size));
            });
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        canvas.with_clip(self.rect(), |canvas| self.0.children.paint(canvas, input));
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        self.0.children.click(press, release, out);
    }

    fn as_container(&self) -> Option<&dyn Container> {
        Some(self)
    }
}

impl Container for AspectRatio {
    fn children(&self) -> &Children {
        &self.0.children
    }
}
