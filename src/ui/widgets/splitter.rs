use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessAction, AccessNode, AccessRole};
use crate::ui::container::{Children, Container};
use crate::ui::theme;
use crate::ui::widget::{
    on_drag_release, paint_with_badge, Action, Constraints, Cursor, DragFn, Input, Widget, WidgetBase,
};
use crate::ui::widgets::stack::{join, split};
use crate::ui::widgets::Axis;

type ChangeFn = Box<dyn FnMut(&Splitter, f32)>;

/// One of the two panes of a `Splitter`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitPane {
    /// Left, or top.
    First,
    /// Right, or bottom.
    Second,
}

/// Where the divider of a `Splitter` sits.
#[derive(Clone, Copy, Debug, PartialEq)]
enum SplitPos {
    /// The first pane's part of the room, 0..=1.
    Ratio(f32),
    /// The first pane's size in px.
    First(f32),
    /// The second pane's size in px.
    Second(f32),
}

/// Panes are kept at least this big unless `min_sizes` says otherwise.
const MIN_PANE: f32 = 40.0;
/// Default thickness of the divider.
const DIVIDER: f32 = 6.0;

/// Two panes side by side (`Splitter::horizontal`) or one above the other
/// (`Splitter::vertical`), with a divider between them that can be dragged
/// to share the room differently. Each pane fills its part.
///
/// ```ignore
/// let split = Splitter::horizontal(&files, &editor).first_size(220.0);
/// split.on_change(|_, size| println!("sidebar is {size}px"));
/// ```
///
/// The divider's place is kept as a ratio (`ratio`, the default: half
/// each) or as a fixed size of one pane (`first_size`, `second_size`), so
/// that pane stays the same size when the splitter is resized; dragging
/// keeps whichever it is. `min_sizes` stops either pane getting too small.
///
/// With `collapsible(true)` dragging a pane below half its minimum size
/// collapses it, leaving the divider at the edge; a click on the divider
/// (or `expand`) brings it back. `collapse` does the same from code.
///
/// Cloning gives another handle to the same splitter, not a copy.
#[derive(Clone)]
pub struct Splitter(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    children: Children,
    /// Horizontal: panes side by side.
    axis: Axis,
    position: Cell<SplitPos>,
    min: Cell<(f32, f32)>,
    divider: Cell<f32>,
    collapsible: Cell<bool>,
    collapsed: Cell<Option<SplitPane>>,
    on_change: RefCell<Option<ChangeFn>>,
    // From the last layout:
    handle: Cell<Rect>,
    /// The first pane's size along the axis.
    first: Cell<f32>,
    /// Room for both panes (without the divider) along the axis.
    room: Cell<f32>,
    /// Each pane's rect (empty when collapsed).
    panes: Cell<(Rect, Rect)>,
}

impl Splitter {
    /// `first` on the left, `second` on the right.
    pub fn horizontal(first: &dyn Widget, second: &dyn Widget) -> Self {
        Self::new(Axis::Horizontal, first, second)
    }

    /// `first` on top, `second` below.
    pub fn vertical(first: &dyn Widget, second: &dyn Widget) -> Self {
        Self::new(Axis::Vertical, first, second)
    }

    fn new(axis: Axis, first: &dyn Widget, second: &dyn Widget) -> Self {
        let split = Splitter(Rc::new(Inner {
            base: WidgetBase::default(),
            children: Children::default(),
            axis,
            position: Cell::new(SplitPos::Ratio(0.5)),
            min: Cell::new((MIN_PANE, MIN_PANE)),
            divider: Cell::new(DIVIDER),
            collapsible: Cell::new(false),
            collapsed: Cell::new(None),
            on_change: RefCell::new(None),
            handle: Cell::new(Rect::default()),
            first: Cell::new(0.0),
            room: Cell::new(0.0),
            panes: Cell::new((Rect::default(), Rect::default())),
        }));
        split.0.children.add(first);
        split.0.children.add(second);
        split
    }

    /// Give the first pane this part of the room (0..=1), keeping the
    /// ratio as the splitter resizes.
    pub fn ratio(self, ratio: f32) -> Self {
        self.0.position.set(SplitPos::Ratio(ratio.clamp(0.0, 1.0)));
        self
    }

    /// Keep the first pane this many px, whatever the splitter's size.
    pub fn first_size(self, size: f32) -> Self {
        self.0.position.set(SplitPos::First(size.max(0.0)));
        self
    }

    /// Keep the second pane this many px, whatever the splitter's size.
    pub fn second_size(self, size: f32) -> Self {
        self.0.position.set(SplitPos::Second(size.max(0.0)));
        self
    }

    /// Smallest sizes of the first and second pane (default 40 each).
    pub fn min_sizes(self, first: f32, second: f32) -> Self {
        self.0.min.set((first.max(0.0), second.max(0.0)));
        self
    }

    /// Thickness of the divider (default 6).
    pub fn divider(self, thickness: f32) -> Self {
        self.0.divider.set(thickness.max(1.0));
        self
    }

    /// Whether dragging a pane below half its minimum collapses it
    /// (default false).
    pub fn collapsible(self, on: bool) -> Self {
        self.0.collapsible.set(on);
        self
    }

    /// Hide `pane`, giving all the room to the other one.
    pub fn collapse(&self, pane: SplitPane) {
        self.0.collapsed.set(Some(pane));
    }

    /// Bring back a collapsed pane at its old size.
    pub fn expand(&self) {
        self.0.collapsed.set(None);
    }

    /// The collapsed pane, if any.
    pub fn collapsed(&self) -> Option<SplitPane> {
        self.0.collapsed.get()
    }

    /// Move the divider so the first pane is `size` px (kept the way the
    /// position is kept: as a ratio, or as one pane's size).
    pub fn set_first_size(&self, size: f32) {
        let (min1, min2) = self.0.min.get();
        let room = self.0.room.get();
        let size = size.min(room - min2).max(min1).min(room).max(0.0);
        self.0.position.set(match self.0.position.get() {
            SplitPos::Ratio(_) if room > 0.0 => SplitPos::Ratio(size / room),
            SplitPos::Ratio(r) => SplitPos::Ratio(r),
            SplitPos::First(_) => SplitPos::First(size),
            SplitPos::Second(_) => SplitPos::Second(room - size),
        });
    }

    /// The first pane's size (width, or height in a vertical splitter) in
    /// the last layout.
    pub fn first_pane_size(&self) -> f32 {
        self.0.first.get()
    }

    /// Run `f` with the first pane's new size whenever the divider is
    /// dragged.
    pub fn on_change(&self, f: impl FnMut(&Splitter, f32) + 'static) {
        *self.0.on_change.borrow_mut() = Some(Box::new(f));
    }

    fn changed(&self) {
        let f = self.0.on_change.borrow_mut().take();
        if let Some(mut f) = f {
            f(self, self.0.first.get());
            let mut slot = self.0.on_change.borrow_mut();
            if slot.is_none() {
                *slot = Some(f);
            }
        }
    }

    /// The two children (fewer if some were removed).
    fn panes(&self) -> Vec<Box<dyn Widget>> {
        let mut kids = Vec::new();
        self.0.children.for_each_all(|c| kids.push(c.clone_box()));
        kids
    }

    /// The first pane's size for `room`, before collapsing.
    fn first_for(&self, room: f32) -> f32 {
        let (min1, min2) = self.0.min.get();
        let want = match self.0.position.get() {
            SplitPos::Ratio(r) => room * r,
            SplitPos::First(px) => px,
            SplitPos::Second(px) => room - px,
        };
        // Both minimums, while they fit; the first wins if they don't.
        want.min(room - min2).max(min1.min(room)).max(0.0)
    }

    /// Children shown (not collapsed and not hidden), with their pane.
    fn shown(&self) -> Vec<(Box<dyn Widget>, Rect)> {
        let (a, b) = self.0.panes.get();
        self.panes().into_iter().zip([a, b]).filter(|(c, r)| c.is_visible() && r.w > 0.0 && r.h > 0.0).collect()
    }
}

/// How far a screen reader moves the divider at a time.
const ACCESS_STEP: f64 = 20.0;

impl Widget for Splitter {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let mut node = AccessNode::new(AccessRole::Group).only();
        let (first, _) = self.0.panes.get();
        let handle = AccessNode::new(AccessRole::Splitter)
            .axis(if self.0.axis == Axis::Horizontal { Axis::Vertical } else { Axis::Horizontal })
            .range(self.first_pane_size().into(), 0.0, self.0.room.get().max(self.first_pane_size()).into())
            .step(ACCESS_STEP)
            .rect(self.0.handle.get())
            .adjustable();
        let mut handle = Some(handle);
        for (pane, rect) in self.shown() {
            if rect != first {
                handle.take().into_iter().for_each(|h| node.push_part(0, h));
            }
            node.push_widget(pane.as_ref());
        }
        handle.into_iter().for_each(|h| node.push_part(0, h));
        Some(node)
    }

    fn access_action(&self, _part: Option<u64>, action: &AccessAction) -> bool {
        let now = f64::from(self.first_pane_size());
        let to = match action {
            AccessAction::Increment => now + ACCESS_STEP,
            AccessAction::Decrement => now - ACCESS_STEP,
            AccessAction::SetNumber(to) => *to,
            _ => return false,
        };
        self.expand();
        self.set_first_size(to as f32);
        self.0.first.set(self.first_for(self.0.room.get()));
        self.changed();
        true
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let axis = self.0.axis;
        let d = self.0.divider.get();
        let kids = self.panes();
        let (mut main, mut cross) = split(axis, constraints.max);
        // Unlimited room: as big as the children want.
        if !main.is_finite() || !cross.is_finite() {
            let (mut m, mut c) = (d, 0.0f32);
            for kid in &kids {
                let (sm, sc) = split(axis, kid.layout(text, origin, Constraints::loose(constraints.max)));
                m += sm;
                c = c.max(sc);
            }
            if !main.is_finite() {
                main = m;
            }
            if !cross.is_finite() {
                cross = c;
            }
        }
        let room = (main - d).max(0.0);
        self.0.room.set(room);
        let first = match self.0.collapsed.get() {
            Some(SplitPane::First) => 0.0,
            Some(SplitPane::Second) => room,
            None => self.first_for(room),
        };
        self.0.first.set(first);
        let second = room - first;

        let at = |offset: f32| {
            let o = join(axis, offset, 0.0);
            Point::new(origin.x + o.w, origin.y + o.h)
        };
        let rect = |offset: f32, len: f32| Rect::new(at(offset), join(axis, len, cross));
        let panes = (rect(0.0, first), rect(first + d, second));
        self.0.panes.set(panes);
        self.0.handle.set(rect(first, d));
        for (kid, pane) in kids.iter().zip([panes.0, panes.1]) {
            // A collapsed pane is not laid out (and not drawn).
            if pane.w > 0.0 && pane.h > 0.0 {
                kid.layout(text, pane.origin(), Constraints::tight(Size::new(pane.w, pane.h)));
            }
        }
        let size = constraints.constrain(join(axis, main, cross));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        for (kid, pane) in self.shown() {
            canvas.with_clip(pane, |canvas| paint_with_badge(kid.as_ref(), canvas, input));
        }
        let t = theme::current();
        let handle = self.0.handle.get();
        let over = |p: Option<Point>| p.is_some_and(|p| handle.contains(p));
        let hot = over(input.mouse) || over(input.pressed_at);
        if hot || self.0.collapsed.get().is_some() {
            let color = if hot { t.hover } else { t.border };
            canvas.fill_rounded_rect(handle, (handle.w.min(handle.h) / 2.0).min(t.radius), color);
        }
        // A grip: three dots in the middle.
        let (cx, cy) = (handle.x + handle.w / 2.0, handle.y + handle.h / 2.0);
        let dot = 3.0f32.min(handle.w.min(handle.h));
        for i in [-1.0, 0.0, 1.0] {
            let (x, y) = match self.0.axis {
                Axis::Horizontal => (cx, cy + i * 6.0),
                Axis::Vertical => (cx + i * 6.0, cy),
            };
            let r = Rect::new(Point::new(x - dot / 2.0, y - dot / 2.0), Size::new(dot, dot));
            canvas.fill_rounded_rect(r, dot / 2.0, if hot { t.text } else { t.text_dim });
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let handle = self.0.handle.get();
        if handle.contains(press) && handle.contains(release) {
            if self.0.collapsed.get().is_some() {
                let split = self.clone();
                out.push(Box::new(move || {
                    split.expand();
                    split.changed();
                }));
            }
            return;
        }
        for (kid, pane) in self.shown() {
            if pane.contains(press) {
                kid.click(press, release, out);
            }
        }
    }

    fn drag_start(&self, at: Point) -> Option<DragFn> {
        if self.0.handle.get().contains(at) {
            let split = self.clone();
            let start = self.0.first.get();
            let moved = Rc::new(Cell::new(false));
            let seen = moved.clone();
            // A press that doesn't move is a click (opens a collapsed pane).
            on_drag_release(move |_| !seen.get());
            return Some(Box::new(move |p: Point| {
                let (from, to) = (split_point(split.0.axis, at), split_point(split.0.axis, p));
                if !moved.get() && (to - from).abs() < 3.0 {
                    return;
                }
                moved.set(true);
                let size = start + (to - from);
                let (min1, min2) = split.0.min.get();
                let room = split.0.room.get();
                let collapse = split.0.collapsible.get();
                if collapse && size < min1 / 2.0 {
                    split.collapse(SplitPane::First);
                    split.0.first.set(0.0);
                } else if collapse && room - size < min2 / 2.0 {
                    split.collapse(SplitPane::Second);
                    split.0.first.set(room);
                } else {
                    split.expand();
                    split.set_first_size(size);
                    split.0.first.set(split.first_for(room));
                }
                split.changed();
            }));
        }
        for (kid, pane) in self.shown() {
            if pane.contains(at) {
                if let Some(drag) = kid.drag_start(at) {
                    return Some(drag);
                }
            }
        }
        None
    }

    fn cursor_at(&self, at: Point) -> Option<Cursor> {
        if self.0.handle.get().contains(at) {
            return Some(match self.0.axis {
                Axis::Horizontal => Cursor::ResizeColumn,
                Axis::Vertical => Cursor::ResizeRow,
            });
        }
        self.shown().into_iter().find(|(_, pane)| pane.contains(at)).and_then(|(kid, _)| kid.cursor_at(at))
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        self.shown().into_iter().any(|(kid, pane)| pane.contains(at) && kid.scroll(at, delta))
    }

    fn as_container(&self) -> Option<&dyn Container> {
        Some(self)
    }
}

/// The coordinate of `p` along `axis`.
fn split_point(axis: Axis, p: Point) -> f32 {
    match axis {
        Axis::Horizontal => p.x,
        Axis::Vertical => p.y,
    }
}

impl Container for Splitter {
    fn children(&self) -> &Children {
        &self.0.children
    }
}
