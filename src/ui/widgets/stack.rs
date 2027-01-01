use std::cell::Cell;
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::container::{ChildData, Children, Container};
use crate::ui::style::{Border, BoxShadow};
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
/// `justify` spreads them out instead (`Justify::SpaceBetween` and so on),
/// and `set_grow` lets some children take the room the others leave:
///
/// ```ignore
/// // A toolbar: buttons on the left, a search box taking the rest.
/// let bar = Stack::horizontal().width(Sizing::Fill);
/// bar.add(&back);
/// bar.add(&search);
/// bar.set_grow(&search, 1.0);
/// ```
///
/// `reverse(true)` lays the children out last to first, and
/// `dividers(true)` draws a thin line in the gap between each two.
///
/// Cloning gives another handle to the same stack, not a copy.
#[derive(Clone)]
pub struct Stack(Rc<Inner>);

/// How a group of children is spread along a line that has room to spare
/// (in a `Stack` or each line of a `Flow`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Justify {
    /// Packed at the start (left or top).
    #[default]
    Start,
    /// Packed in the middle.
    Center,
    /// Packed at the end (right or bottom).
    End,
    /// First at the start, last at the end, the rest evenly between.
    SpaceBetween,
    /// Equal room around each child (half of it at the two ends).
    SpaceAround,
    /// Equal room between the children and at both ends.
    SpaceEvenly,
}

impl Justify {
    /// For `count` children taking `used` of `room` (gaps included): how
    /// far to move the first one, and how much extra to add after each.
    pub fn distribute(self, room: f32, used: f32, count: usize) -> (f32, f32) {
        let free = (room - used).max(0.0);
        if count == 0 || !free.is_finite() {
            return (0.0, 0.0);
        }
        let n = count as f32;
        match self {
            Justify::Start => (0.0, 0.0),
            Justify::Center => (free / 2.0, 0.0),
            Justify::End => (free, 0.0),
            Justify::SpaceBetween if count > 1 => (0.0, free / (n - 1.0)),
            Justify::SpaceBetween => (0.0, 0.0),
            Justify::SpaceAround => (free / n / 2.0, free / n),
            Justify::SpaceEvenly => (free / (n + 1.0), free / (n + 1.0)),
        }
    }
}

impl From<Align> for Justify {
    fn from(align: Align) -> Self {
        match align {
            Align::Start => Justify::Start,
            Align::Center => Justify::Center,
            Align::End => Justify::End,
        }
    }
}

struct Inner {
    base: WidgetBase,
    axis: Axis,
    children: Children,
    /// `None`: the theme's spacing.
    spacing: Cell<Option<f32>>,
    padding: Cell<f32>,
    background: Cell<Option<Color>>,
    border: Cell<Border>,
    shadow: Cell<BoxShadow>,
    /// `None`: the theme's radius.
    radius: Cell<Option<f32>>,
    width: Cell<Sizing>,
    max_width: Cell<f32>,
    height: Cell<Sizing>,
    content_width: Cell<Sizing>,
    content_height: Cell<Sizing>,
    /// Where children sit across the stack (vertically in a horizontal one).
    content_align: Cell<Align>,
    /// Where the children as a group sit along the stack.
    main_align: Cell<Align>,
    /// Overrides `main_align` when set.
    justify: Cell<Option<Justify>>,
    /// Lay children out last to first.
    reverse: Cell<bool>,
    /// Draw a line in the gap between children.
    dividers: Cell<bool>,
    /// `None`: the theme's border color.
    divider_color: Cell<Option<Color>>,
    /// Share of the leftover room each child takes (see `set_grow`).
    grow: ChildData<f32>,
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
            border: Cell::new(Border::NONE),
            shadow: Cell::new(BoxShadow::None),
            radius: Cell::new(None),
            width: Cell::new(Sizing::Fit),
            max_width: Cell::new(f32::INFINITY),
            height: Cell::new(Sizing::Fit),
            content_width: Cell::new(Sizing::Fit),
            content_height: Cell::new(Sizing::Fit),
            content_align: Cell::new(Align::Start),
            main_align: Cell::new(Align::Start),
            justify: Cell::new(None),
            reverse: Cell::new(false),
            dividers: Cell::new(false),
            divider_color: Cell::new(None),
            grow: ChildData::default(),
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

    /// The widest the stack gets, padding included (default: no limit). A
    /// `Fill` stack with one keeps the lines of a page readable in a wide
    /// window.
    pub fn max_width(self, width: f32) -> Self {
        self.0.max_width.set(width.max(0.0));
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

    /// Spread the children along the stack (overrides `main_align`). Like
    /// `main_align`, it needs a `Fill` or `Fixed` size along the axis.
    pub fn justify(self, justify: Justify) -> Self {
        self.0.justify.set(Some(justify));
        self
    }

    /// Lay the children out last to first: bottom up, or right to left
    /// (default false). The order they were added in is kept.
    pub fn reverse(self, reverse: bool) -> Self {
        self.0.reverse.set(reverse);
        self
    }

    /// Draw a thin line in the middle of each gap between two children
    /// (default false). Give the stack some `spacing` to make room for it.
    pub fn dividers(self, on: bool) -> Self {
        self.0.dividers.set(on);
        self
    }

    /// Color of the `dividers` (default: the theme's border color).
    pub fn divider_color(self, color: Color) -> Self {
        self.0.divider_color.set(Some(color));
        self
    }

    pub fn background(self, color: Color) -> Self {
        self.0.background.set(Some(color));
        self
    }

    /// Draw a border around the stack: `true` for a thin line, or a
    /// `Border` with its own widths, color and dashes (default false). It is
    /// drawn over the edge, so give the stack some `padding` as well.
    pub fn border(self, border: impl Into<Border>) -> Self {
        self.0.border.set(border.into());
        self
    }

    /// Draw a soft shadow around the stack (default false): `true` for the
    /// theme's, or a `Shadow` of your own. Looks best with a background.
    pub fn shadow(self, shadow: impl Into<BoxShadow>) -> Self {
        self.0.shadow.set(shadow.into());
        self
    }

    /// Corner radius of the background and border (default: the theme's).
    pub fn radius(self, radius: f32) -> Self {
        self.0.radius.set(Some(radius.max(0.0)));
        self
    }

    /// Let `widget` (a child of this stack) grow along the stack to take
    /// the room the other children leave; children with a `weight` share it
    /// in proportion (like CSS `flex-grow`). 0 stops it growing. Needs a
    /// `Fill` or `Fixed` size along the axis, like `main_align`.
    pub fn set_grow(&self, widget: &dyn Widget, weight: f32) {
        self.0.grow.set(widget, weight.max(0.0));
    }

    /// The `set_grow` weight of a child (0 if never set).
    pub fn grow_of(&self, widget: &dyn Widget) -> f32 {
        self.0.grow.get(widget).unwrap_or(0.0)
    }

    /// The visible children in the order they are laid out.
    fn ordered(&self) -> Vec<Box<dyn Widget>> {
        let mut kids = Vec::new();
        self.0.children.for_each(|child| kids.push(child.clone_box()));
        if self.0.reverse.get() {
            kids.reverse();
        }
        kids
    }
}

/// Split a size into (along the stack, across it).
pub(crate) fn split(axis: Axis, s: Size) -> (f32, f32) {
    match axis {
        Axis::Vertical => (s.h, s.w),
        Axis::Horizontal => (s.w, s.h),
    }
}

/// Inverse of `split`.
pub(crate) fn join(axis: Axis, main: f32, cross: f32) -> Size {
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
        let max = Size::new(constraints.max.w.min(self.0.max_width.get()), constraints.max.h);
        self.0.grow.forget_removed(&self.0.children);
        let (width, height) = (self.0.width.get(), self.0.height.get());
        // The stack's own box, as far as it is known before the children:
        // a fixed size, or else everything the parent offers.
        let own = Size::new(offered(width, max.w).min(self.0.max_width.get()), offered(height, max.h));
        let inner = Size::new((own.w - 2.0 * p).max(0.0), (own.h - 2.0 * p).max(0.0));
        let (inner_main, inner_cross) = split(axis, inner);
        let (main_sizing, cross_sizing) = split_sizing(axis, self.0.content_width.get(), self.0.content_height.get());
        let kids = self.ordered();

        // Fill along the stack: every child gets an equal share.
        let count = kids.len();
        let gaps = spacing * count.saturating_sub(1) as f32;
        let share = ((inner_main - gaps) / count.max(1) as f32).max(0.0);

        let (cross_min, cross_max) = match cross_sizing {
            Sizing::Fit => (0.0, inner_cross),
            Sizing::Fill => (inner_cross, inner_cross),
            Sizing::Fixed(v) => (v, v),
        };
        let constraints_for = |main_min: f32, main_max: f32| Constraints {
            min: join(axis, main_min, cross_min),
            max: join(axis, main_max, cross_max),
        };

        // Growing children share what the others leave, so measure the
        // others first.
        let weights: Vec<f32> = kids.iter().map(|k| self.grow_of(k.as_ref())).collect();
        let total_weight: f32 = weights.iter().sum();
        let grows = total_weight > 0.0 && inner_main.is_finite() && main_sizing != Sizing::Fill;
        let mut leftover = 0.0;
        if grows {
            let mut used = gaps;
            for (kid, &w) in kids.iter().zip(&weights) {
                if w == 0.0 {
                    let c = match main_sizing {
                        Sizing::Fixed(v) => constraints_for(v, v),
                        _ => constraints_for(0.0, inner_main),
                    };
                    used += split(axis, kid.layout(text, origin, c)).0;
                }
            }
            leftover = (inner_main - used).max(0.0);
        }

        let mut main = 0.0f32;
        let mut cross = 0.0f32;
        // Per child: where it went, its constraints and its size across.
        let mut placed = Vec::new();
        for (i, child) in kids.iter().enumerate() {
            if i > 0 {
                main += spacing;
            }
            let (main_min, main_max) = if grows && weights[i] > 0.0 {
                let w = leftover * weights[i] / total_weight;
                (w, w)
            } else {
                match main_sizing {
                    Sizing::Fit => (0.0, (inner_main - main).max(0.0)),
                    Sizing::Fill => (share, share),
                    Sizing::Fixed(v) => (v, v),
                }
            };
            let child_constraints = constraints_for(main_min, main_max);
            let offset = join(axis, main, 0.0);
            let at = Point::new(origin.x + p + offset.w, origin.y + p + offset.h);
            let (s_main, s_cross) = split(axis, child.layout(text, at, child_constraints));
            placed.push((at, child_constraints, s_cross));
            main += s_main;
            cross = cross.max(s_cross);
        }

        let content = join(axis, main + 2.0 * p, cross + 2.0 * p);
        let size = constraints.constrain(Size::new(
            own_size(width, content.w, max.w).min(self.0.max_width.get()),
            own_size(height, content.h, max.h),
        ));
        self.0.base.set_rect(Rect::new(origin, size));

        // Now that the stack's size is known, move children that do not
        // span it across. Laying out again is the only way to move a
        // container's own children along with it.
        let align = self.0.content_align.get();
        let justify = self.0.justify.get().unwrap_or_else(|| self.0.main_align.get().into());
        if align != Align::Start || justify != Justify::Start {
            let (size_main, size_cross) = split(axis, size);
            let room = (size_cross - 2.0 * p).max(0.0);
            let (lead, extra) = justify.distribute((size_main - 2.0 * p).max(0.0), main, count);
            for (i, child) in kids.iter().enumerate() {
                let (at, child_constraints, s_cross) = placed[i];
                let shift = join(axis, lead + extra * i as f32, align.offset(room, s_cross));
                if shift.w != 0.0 || shift.h != 0.0 {
                    let at = Point::new(at.x + shift.w, at.y + shift.h);
                    child.layout(text, at, child_constraints);
                }
            }
        }
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let (r, radius) = (self.rect(), self.0.radius.get().unwrap_or(t.radius));
        canvas.draw_shadow(r, radius, self.0.shadow.get().resolve());
        if let Some(bg) = self.0.background.get() {
            canvas.fill_rounded_rect(r, radius, bg);
        }
        if self.0.dividers.get() {
            self.paint_dividers(canvas);
        }
        self.0.children.paint(canvas, input);
        self.0.border.get().paint(canvas, r, radius, t.border);
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        self.0.children.click(press, release, out);
    }

    fn as_container(&self) -> Option<&dyn Container> {
        Some(self)
    }
}

impl Stack {
    /// A 1px line across the stack in the middle of each gap.
    fn paint_dividers(&self, canvas: &mut Canvas) {
        let color = self.0.divider_color.get().unwrap_or_else(|| theme::current().border);
        let (r, p) = (self.rect(), self.0.padding.get());
        let kids = self.ordered();
        for pair in kids.windows(2) {
            let (a, b) = (pair[0].rect(), pair[1].rect());
            let line = match self.0.axis {
                Axis::Vertical => {
                    let y = ((a.y + a.h + b.y) / 2.0).floor();
                    Rect::new(Point::new(r.x + p, y), Size::new((r.w - 2.0 * p).max(0.0), 1.0))
                }
                Axis::Horizontal => {
                    let x = ((a.x + a.w + b.x) / 2.0).floor();
                    Rect::new(Point::new(x, r.y + p), Size::new(1.0, (r.h - 2.0 * p).max(0.0)))
                }
            };
            canvas.fill_rect(line, color);
        }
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
