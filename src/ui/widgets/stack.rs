use std::cell::Cell;
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::container::{Children, Container};
use crate::ui::theme;
use crate::ui::widget::{Action, Align, Constraints, Input, Sizing, Widget, WidgetBase};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

/// Puts its children one after another: top to bottom (`Stack::vertical`)
/// or left to right (`Stack::horizontal`).
///
/// How the children are sized is set per axis with `content_width` and
/// `content_height`: `Sizing::Fit` (natural size, the default),
/// `Sizing::Fill` (stretch; in the stacking direction they share the space
/// equally) or `Sizing::Fixed(px)`:
///
/// ```ignore
/// // A menu whose buttons are all as wide as the menu.
/// let menu = Stack::vertical().content_width(Sizing::Fill);
/// ```
///
/// The stack's own size is set the same way with `width` and `height`:
/// `Fit` (as big as its children, the default), `Fill` (all the space its
/// parent offers) or `Fixed(px)`. Children that `Fill` fill the stack:
///
/// ```ignore
/// // A 150px sidebar whose buttons are all 150px wide.
/// let sidebar = Stack::vertical()
///     .width(Sizing::Fixed(150.0))
///     .content_width(Sizing::Fill);
/// ```
///
/// Children narrower (or shorter) than the stack line up along its start
/// edge; `content_align` centers them or moves them to the end instead:
///
/// ```ignore
/// // A status bar: a label and a combo box, centered vertically.
/// let bar = Stack::horizontal().content_align(Align::Center);
/// ```
///
/// `main_align` does the same along the stack, for the children as a group:
///
/// ```ignore
/// // A status bar whose contents sit at its right end.
/// let bar = Stack::horizontal().width(Sizing::Fill).main_align(Align::End);
/// ```
///
/// Cloning gives another handle to the same stack, not a copy.
#[derive(Clone)]
pub struct Stack(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    axis: Axis,
    children: Children,
    /// `None`: the theme's spacing.
    spacing: Cell<Option<f32>>,
    padding: Cell<f32>,
    background: Cell<Option<Color>>,
    width: Cell<Sizing>,
    height: Cell<Sizing>,
    content_width: Cell<Sizing>,
    content_height: Cell<Sizing>,
    /// Where children sit across the stack (vertically in a horizontal one).
    content_align: Cell<Align>,
    /// Where the children as a group sit along the stack.
    main_align: Cell<Align>,
}

impl Stack {
    pub fn vertical() -> Self {
        Self::new(Axis::Vertical)
    }

    pub fn horizontal() -> Self {
        Self::new(Axis::Horizontal)
    }

    pub fn new(axis: Axis) -> Self {
        Stack(Rc::new(Inner {
            base: WidgetBase::default(),
            axis,
            children: Children::default(),
            spacing: Cell::new(None),
            padding: Cell::new(0.0),
            background: Cell::new(None),
            width: Cell::new(Sizing::Fit),
            height: Cell::new(Sizing::Fit),
            content_width: Cell::new(Sizing::Fit),
            content_height: Cell::new(Sizing::Fit),
            content_align: Cell::new(Align::Start),
            main_align: Cell::new(Align::Start),
        }))
    }

    /// Gap between children.
    pub fn spacing(self, spacing: f32) -> Self {
        self.0.spacing.set(Some(spacing));
        self
    }

    /// Empty space around all children (default 0: stacks usually sit inside
    /// another container that already has padding).
    pub fn padding(self, padding: f32) -> Self {
        self.0.padding.set(padding);
        self
    }

    /// How wide the stack itself is (default `Sizing::Fit`).
    pub fn width(self, sizing: Sizing) -> Self {
        self.0.width.set(sizing);
        self
    }

    /// How tall the stack itself is (default `Sizing::Fit`).
    pub fn height(self, sizing: Sizing) -> Self {
        self.0.height.set(sizing);
        self
    }

    /// How wide the children are (default `Sizing::Fit`).
    pub fn content_width(self, sizing: Sizing) -> Self {
        self.0.content_width.set(sizing);
        self
    }

    /// How tall the children are (default `Sizing::Fit`).
    pub fn content_height(self, sizing: Sizing) -> Self {
        self.0.content_height.set(sizing);
        self
    }

    /// Where children sit across the stack when they are smaller than it:
    /// vertically in a horizontal stack, horizontally in a vertical one
    /// (default `Align::Start`).
    pub fn content_align(self, align: Align) -> Self {
        self.0.content_align.set(align);
        self
    }

    /// Where the children, as a group, sit along the stack when they don't
    /// fill it: horizontally in a horizontal stack, vertically in a vertical
    /// one (default `Align::Start`). Give the stack a `Fill` or `Fixed` size
    /// along its axis, or there is no room to move them in.
    pub fn main_align(self, align: Align) -> Self {
        self.0.main_align.set(align);
        self
    }

    pub fn background(self, color: Color) -> Self {
        self.0.background.set(Some(color));
        self
    }
}

/// Split a size into (along the stack, across it).
fn split(axis: Axis, s: Size) -> (f32, f32) {
    match axis {
        Axis::Vertical => (s.h, s.w),
        Axis::Horizontal => (s.w, s.h),
    }
}

/// Inverse of `split`.
fn join(axis: Axis, main: f32, cross: f32) -> Size {
    match axis {
        Axis::Vertical => Size::new(cross, main),
        Axis::Horizontal => Size::new(main, cross),
    }
}

impl Widget for Stack {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let axis = self.0.axis;
        let spacing = self.0.spacing.get().unwrap_or(theme::current().spacing);
        let p = self.0.padding.get();
        let max = constraints.max;
        let (width, height) = (self.0.width.get(), self.0.height.get());
        // The stack's own box, as far as it is known before the children:
        // a fixed size, or else everything the parent offers.
        let own = Size::new(offered(width, max.w), offered(height, max.h));
        let inner = Size::new((own.w - 2.0 * p).max(0.0), (own.h - 2.0 * p).max(0.0));
        let (inner_main, inner_cross) = split(axis, inner);
        let (main_sizing, cross_sizing) = split_sizing(
            axis,
            self.0.content_width.get(),
            self.0.content_height.get(),
        );

        // Fill along the stack: every child gets an equal share.
        let count = self.0.children.visible_count();
        let gaps = spacing * count.saturating_sub(1) as f32;
        let share = ((inner_main - gaps) / count.max(1) as f32).max(0.0);

        let (cross_min, cross_max) = match cross_sizing {
            Sizing::Fit => (0.0, inner_cross),
            Sizing::Fill => (inner_cross, inner_cross),
            Sizing::Fixed(v) => (v, v),
        };

        let mut main = 0.0f32;
        let mut cross = 0.0f32;
        let mut first = true;
        // Per child: where it went, its constraints and its size across.
        let mut placed = Vec::new();
        self.0.children.for_each(|child| {
            if !first {
                main += spacing;
            }
            first = false;
            let (main_min, main_max) = match main_sizing {
                Sizing::Fit => (0.0, (inner_main - main).max(0.0)),
                Sizing::Fill => (share, share),
                Sizing::Fixed(v) => (v, v),
            };
            let child_constraints = Constraints {
                min: join(axis, main_min, cross_min),
                max: join(axis, main_max, cross_max),
            };
            let offset = join(axis, main, 0.0);
            let at = Point::new(origin.x + p + offset.w, origin.y + p + offset.h);
            let (s_main, s_cross) = split(axis, child.layout(text, at, child_constraints));
            placed.push((at, child_constraints, s_cross));
            main += s_main;
            cross = cross.max(s_cross);
        });

        let content = join(axis, main + 2.0 * p, cross + 2.0 * p);
        let size = constraints.constrain(Size::new(
            own_size(width, content.w, max.w),
            own_size(height, content.h, max.h),
        ));
        self.0.base.set_rect(Rect::new(origin, size));

        // Now that the stack's size is known, move children that do not
        // span it across. Laying out again is the only way to move a
        // container's own children along with it.
        let align = self.0.content_align.get();
        let main_align = self.0.main_align.get();
        if align != Align::Start || main_align != Align::Start {
            let (size_main, size_cross) = split(axis, size);
            let room = (size_cross - 2.0 * p).max(0.0);
            let main_shift = main_align.offset((size_main - 2.0 * p).max(0.0), main);
            let mut i = 0;
            self.0.children.for_each(|child| {
                let (at, child_constraints, s_cross) = placed[i];
                i += 1;
                let shift = join(axis, main_shift, align.offset(room, s_cross));
                if shift.w != 0.0 || shift.h != 0.0 {
                    let at = Point::new(at.x + shift.w, at.y + shift.h);
                    child.layout(text, at, child_constraints);
                }
            });
        }
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        if let Some(bg) = self.0.background.get() {
            canvas.fill_rounded_rect(self.rect(), theme::current().radius, bg);
        }
        self.0.children.paint(canvas, input);
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        self.0.children.click(press, release, out);
    }

    fn as_container(&self) -> Option<&dyn Container> {
        Some(self)
    }
}

impl Container for Stack {
    fn children(&self) -> &Children {
        &self.0.children
    }
}

/// (sizing along the stack, sizing across it).
fn split_sizing(axis: Axis, width: Sizing, height: Sizing) -> (Sizing, Sizing) {
    match axis {
        Axis::Vertical => (height, width),
        Axis::Horizontal => (width, height),
    }
}

/// Room the stack has for its children along one axis.
fn offered(sizing: Sizing, available: f32) -> f32 {
    match sizing {
        Sizing::Fixed(v) => v,
        Sizing::Fit | Sizing::Fill => available,
    }
}

/// The stack's final size along one axis.
fn own_size(sizing: Sizing, content: f32, available: f32) -> f32 {
    match sizing {
        Sizing::Fit => content,
        Sizing::Fill => available,
        Sizing::Fixed(v) => v,
    }
}
