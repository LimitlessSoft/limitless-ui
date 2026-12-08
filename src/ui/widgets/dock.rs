use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::container::{ChildData, Children, Container};
use crate::ui::theme;
use crate::ui::widget::{
    on_drag_release, paint_with_badge, Action, Constraints, Cursor, DragFn, Input, Widget,
    WidgetBase,
};

/// Which edge of a `DockPanel` a child sticks to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dock {
    Top,
    Bottom,
    Left,
    Right,
    /// Whatever space the docked children left over.
    Fill,
}

/// Sticks children to its edges, in the order they were added; each one
/// takes its slice and the next gets what is left (like WinForms' `Dock`).
/// Top/Bottom children stretch to the full width, Left/Right to the full
/// height, and `Fill` children fill the rest.
///
/// ```ignore
/// let dock = DockPanel::new();
/// dock.add_docked(&toolbar, Dock::Top);
/// dock.add_docked(&sidebar, Dock::Left);
/// dock.add(&content); // plain `add` = `Dock::Fill`
/// ```
///
/// Docked children can be resized by dragging the gap after them (the
/// pointer turns into a resize arrow there). The dragged size overrides the
/// child's own width (Left/Right) or height (Top/Bottom). Turn this off
/// with `.resizable(false)`. A starting size can be given in pixels
/// (`set_size`) or as a part of the panel (`set_fraction`).
///
/// Docked children can also be collapsed to a thin strip along their edge
/// (`set_collapsed`); clicking the strip, or dragging it out, brings them
/// back. With `.collapsible(true)`, dragging a child below half its minimum
/// size collapses it too, like an editor's sidebar. `on_collapse` hears
/// about both. `set_max_size` caps how big dragging can make a child.
///
/// The dock sides belong to the panel, not to the widgets.
///
/// Cloning gives another handle to the same dock panel, not a copy.
#[derive(Clone)]
pub struct DockPanel(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    children: Children,
    sides: ChildData<Dock>,
    /// Size set by dragging or `set_size`/`set_fraction`: width for
    /// Left/Right, height for Top/Bottom.
    sizes: ChildData<DockSize>,
    /// Smallest size set by `set_min_size` (default `MIN_SIZE`).
    min_sizes: ChildData<f32>,
    /// Where each docked child's drag handle was in the last layout.
    handles: ChildData<Handle>,
    /// Largest size set by `set_max_size`.
    max_sizes: ChildData<f32>,
    /// Docked children shown only as a strip.
    collapsed: ChildData<bool>,
    resizable: Cell<bool>,
    /// Dragging below half the minimum collapses.
    collapsible: Cell<bool>,
    on_collapse: RefCell<Option<Box<dyn FnMut(&dyn Widget, bool)>>>,
    /// `None`: the theme's spacing.
    spacing: Cell<Option<f32>>,
    /// `None`: the theme's padding.
    padding: Cell<Option<f32>>,
}

/// The strip after a docked child that resizes it when dragged.
#[derive(Clone, Copy)]
struct Handle {
    rect: Rect,
    side: Dock,
    /// The child's size when the handle was placed.
    size: f32,
}

/// A docked child's forced size.
#[derive(Clone, Copy)]
enum DockSize {
    Pixels(f32),
    /// Part of the panel's width or height inside its padding, 0..=1.
    Fraction(f32),
}

/// Docked children can't be dragged smaller than this.
const MIN_SIZE: f32 = 40.0;
/// Handles are at least this thick, even with no spacing.
const MIN_HANDLE: f32 = 6.0;

impl Default for DockPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl DockPanel {
    pub fn new() -> Self {
        DockPanel(Rc::new(Inner {
            base: WidgetBase::default(),
            children: Children::default(),
            sides: ChildData::default(),
            sizes: ChildData::default(),
            min_sizes: ChildData::default(),
            handles: ChildData::default(),
            max_sizes: ChildData::default(),
            collapsed: ChildData::default(),
            resizable: Cell::new(true),
            collapsible: Cell::new(false),
            on_collapse: RefCell::new(None),
            spacing: Cell::new(None),
            padding: Cell::new(None),
        }))
    }

    /// Whether docked children can be resized by dragging (default true).
    pub fn resizable(self, resizable: bool) -> Self {
        self.0.resizable.set(resizable);
        self
    }

    /// Set a docked child's size (width for Left/Right, height for
    /// Top/Bottom), as if dragged there.
    pub fn set_size(&self, widget: &dyn Widget, size: f32) {
        let size = size.min(self.0.max_sizes.get(widget).unwrap_or(f32::INFINITY));
        self.0.sizes.set(widget, DockSize::Pixels(size.max(self.min_size(widget))));
    }

    /// Keep a docked child at most `size` wide (Left/Right) or tall
    /// (Top/Bottom) when dragged or sized.
    pub fn set_max_size(&self, widget: &dyn Widget, size: f32) {
        self.0.max_sizes.set(widget, size.max(0.0));
    }

    /// Whether dragging a docked child below half its minimum size
    /// collapses it (default false). Collapsed children can always be
    /// brought back by clicking or dragging their strip.
    pub fn collapsible(self, on: bool) -> Self {
        self.0.collapsible.set(on);
        self
    }

    /// Collapse a docked child to a thin strip along its edge, or bring it
    /// back at its old size. `Fill` children can't collapse.
    pub fn set_collapsed(&self, widget: &dyn Widget, collapsed: bool) {
        let collapsed = collapsed && self.dock_of(widget) != Dock::Fill;
        if self.is_collapsed(widget) == collapsed {
            return;
        }
        self.0.collapsed.set(widget, collapsed);
        let f = self.0.on_collapse.borrow_mut().take();
        if let Some(mut f) = f {
            f(widget, collapsed);
            let mut slot = self.0.on_collapse.borrow_mut();
            if slot.is_none() {
                *slot = Some(f);
            }
        }
    }

    /// Whether a child is collapsed.
    pub fn is_collapsed(&self, widget: &dyn Widget) -> bool {
        self.0.collapsed.get(widget).unwrap_or(false)
    }

    /// Collapse a docked child if it is open, open it if it is collapsed.
    pub fn toggle_collapsed(&self, widget: &dyn Widget) {
        self.set_collapsed(widget, !self.is_collapsed(widget));
    }

    /// Run `f` with the child and its new state whenever a docked child
    /// collapses or opens (from code, a click or a drag).
    pub fn on_collapse(&self, f: impl FnMut(&dyn Widget, bool) + 'static) {
        *self.0.on_collapse.borrow_mut() = Some(Box::new(f));
    }

    /// Keep a docked child at least `size` wide (Left/Right) or tall
    /// (Top/Bottom), however it is dragged or sized, while there is room.
    pub fn set_min_size(&self, widget: &dyn Widget, size: f32) {
        self.0.min_sizes.set(widget, size.max(0.0));
    }

    fn min_size(&self, widget: &dyn Widget) -> f32 {
        self.0.min_sizes.get(widget).unwrap_or(MIN_SIZE)
    }

    /// Size a docked child as a part of the panel (width for Left/Right,
    /// height for Top/Bottom, inside the padding): `0.5` is half. It follows
    /// the panel as it resizes, until the user drags it.
    pub fn set_fraction(&self, widget: &dyn Widget, fraction: f32) {
        self.0.sizes.set(widget, DockSize::Fraction(fraction.clamp(0.0, 1.0)));
    }

    /// Gap left after each docked child.
    pub fn spacing(self, spacing: f32) -> Self {
        self.0.spacing.set(Some(spacing));
        self
    }

    /// Empty space around all children.
    pub fn padding(self, padding: f32) -> Self {
        self.0.padding.set(Some(padding));
        self
    }

    /// Add a widget stuck to `side`.
    pub fn add_docked(&self, widget: &dyn Widget, side: Dock) {
        self.add(widget);
        self.set_dock(widget, side);
    }

    /// Change the side of a widget already in this panel.
    pub fn set_dock(&self, widget: &dyn Widget, side: Dock) {
        self.0.sides.set(widget, side);
    }

    /// The side a widget is docked to (`Fill` if never set).
    pub fn dock_of(&self, widget: &dyn Widget) -> Dock {
        self.0.sides.get(widget).unwrap_or(Dock::Fill)
    }
}

impl Widget for DockPanel {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let max = constraints.max;
        self.0.sides.forget_removed(&self.0.children);
        self.0.sizes.forget_removed(&self.0.children);
        self.0.min_sizes.forget_removed(&self.0.children);
        self.0.handles.forget_removed(&self.0.children);
        self.0.max_sizes.forget_removed(&self.0.children);
        self.0.collapsed.forget_removed(&self.0.children);
        let spacing = self.0.spacing.get().unwrap_or(theme::current().spacing);
        let p = self.0.padding.get().unwrap_or(theme::current().padding);

        // The space not yet taken by docked children.
        let inner = Size::new((max.w - 2.0 * p).max(0.0), (max.h - 2.0 * p).max(0.0));
        let mut free = Rect::new(Point::new(origin.x + p, origin.y + p), inner);

        let grip = spacing.max(MIN_HANDLE);
        self.0.children.for_each(|child| {
            let side = self.dock_of(child);
            if side != Dock::Fill && self.is_collapsed(child) {
                // Just a strip along the edge, to click or drag it back.
                let strip = grip.min(free.w).min(free.h);
                let rect = match side {
                    Dock::Top => Rect::new(free.origin(), Size::new(free.w, strip)),
                    Dock::Bottom => Rect::new(
                        Point::new(free.x, free.y + free.h - strip),
                        Size::new(free.w, strip),
                    ),
                    Dock::Left => Rect::new(free.origin(), Size::new(strip, free.h)),
                    _ => Rect::new(
                        Point::new(free.x + free.w - strip, free.y),
                        Size::new(strip, free.h),
                    ),
                };
                match side {
                    Dock::Top => {
                        free.y += strip;
                        free.h -= strip;
                    }
                    Dock::Bottom => free.h -= strip,
                    Dock::Left => {
                        free.x += strip;
                        free.w -= strip;
                    }
                    _ => free.w -= strip,
                }
                self.0.handles.set(child, Handle { rect, side, size: 0.0 });
                return;
            }
            let mut room = Constraints::loose(Size::new(free.w, free.h));
            // Like WinForms: stretch along the docked edge, and Fill fills.
            match side {
                Dock::Top | Dock::Bottom => room.min.w = free.w,
                Dock::Left | Dock::Right => room.min.h = free.h,
                Dock::Fill => room.min = room.max,
            }
            // Never smaller than a minimum set with `set_min_size`, while it fits.
            if let Some(min) = self.0.min_sizes.get(child) {
                match side {
                    Dock::Left | Dock::Right => room.min.w = room.min.w.max(min).min(free.w),
                    Dock::Top | Dock::Bottom => room.min.h = room.min.h.max(min).min(free.h),
                    Dock::Fill => {}
                }
            }
            let min = self.min_size(child);
            // A dragged size is forced on the child, within the free space.
            if let Some(size) = self.0.sizes.get(child) {
                let size = |whole: f32| match size {
                    DockSize::Pixels(px) => px,
                    DockSize::Fraction(f) => whole * f,
                }
                .max(min);
                match side {
                    Dock::Left | Dock::Right => {
                        let w = size(inner.w).min(free.w);
                        (room.min.w, room.max.w) = (w, w);
                    }
                    Dock::Top | Dock::Bottom => {
                        let h = size(inner.h).min(free.h);
                        (room.min.h, room.max.h) = (h, h);
                    }
                    Dock::Fill => {}
                }
            }
            // Measure at the free area's corner; Bottom/Right then move it.
            let s = child.layout(text, free.origin(), room);
            let handle = match side {
                Dock::Top => {
                    let handle =
                        Rect::new(Point::new(free.x, free.y + s.h), Size::new(free.w, grip));
                    let used = (s.h + spacing).min(free.h);
                    free.y += used;
                    free.h -= used;
                    Some((handle, s.h))
                }
                Dock::Bottom => {
                    let top = free.y + free.h - s.h;
                    child.layout(text, Point::new(free.x, top), room);
                    free.h -= (s.h + spacing).min(free.h);
                    Some((
                        Rect::new(Point::new(free.x, top - grip), Size::new(free.w, grip)),
                        s.h,
                    ))
                }
                Dock::Left => {
                    let handle =
                        Rect::new(Point::new(free.x + s.w, free.y), Size::new(grip, free.h));
                    let used = (s.w + spacing).min(free.w);
                    free.x += used;
                    free.w -= used;
                    Some((handle, s.w))
                }
                Dock::Right => {
                    let left = free.x + free.w - s.w;
                    child.layout(text, Point::new(left, free.y), room);
                    free.w -= (s.w + spacing).min(free.w);
                    Some((
                        Rect::new(Point::new(left - grip, free.y), Size::new(grip, free.h)),
                        s.w,
                    ))
                }
                Dock::Fill => None,
            };
            if let Some((rect, size)) = handle {
                self.0.handles.set(child, Handle { rect, side, size });
            }
        });

        self.0.base.set_rect(Rect::new(origin, max));
        max
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        self.0.children.for_each(|child| {
            if !self.is_collapsed(child) {
                paint_with_badge(child, canvas, input);
            }
        });
        // Collapsed strips, and a line on the handle under the pointer.
        let resizable = self.0.resizable.get();
        self.0.children.for_each(|child| {
            let Some(handle) = self.0.handles.get(child) else { return };
            if self.dock_of(child) == Dock::Fill {
                return;
            }
            let over = |p: Option<Point>| p.is_some_and(|p| handle.rect.contains(p));
            let hot = over(input.mouse) || over(input.pressed_at);
            if self.is_collapsed(child) {
                let color = if hot { t.hover } else { t.border };
                canvas.fill_rounded_rect(handle.rect, t.radius.min(handle.rect.w.min(handle.rect.h) / 2.0), color);
                paint_grip(canvas, handle.rect, handle.side, t.text_dim);
            } else if hot && resizable && child.resizable() {
                let r = handle.rect;
                let line = match handle.side {
                    Dock::Left | Dock::Right => Rect::new(
                        Point::new((r.x + r.w / 2.0 - 1.0).round(), r.y),
                        Size::new(2.0, r.h),
                    ),
                    _ => Rect::new(
                        Point::new(r.x, (r.y + r.h / 2.0 - 1.0).round()),
                        Size::new(r.w, 2.0),
                    ),
                };
                canvas.fill_rect(line, t.accent);
            }
        });
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        // A click on a collapsed child's strip opens it.
        let mut strip = None;
        self.0.children.for_each(|child| {
            if strip.is_none() && self.is_collapsed(child) {
                if let Some(h) = self.0.handles.get(child) {
                    if h.rect.contains(press) && h.rect.contains(release) {
                        strip = Some(child.clone_box());
                    }
                }
            }
        });
        if let Some(child) = strip {
            let dock = self.clone();
            out.push(Box::new(move || dock.set_collapsed(child.as_ref(), false)));
            return;
        }
        self.0.children.for_each(|child| {
            if !self.is_collapsed(child) {
                child.click(press, release, out);
            }
        });
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        let mut open = Vec::new();
        self.0.children.for_each(|child| {
            if !self.is_collapsed(child) {
                open.push(child.clone_box());
            }
        });
        open.iter().any(|child| child.scroll(at, delta))
    }

    fn drag_start(&self, at: Point) -> Option<DragFn> {
        if let Some((child, handle)) = self.handle_at(at) {
            let dock = self.clone();
            // A press that doesn't move still counts as a click (to open a
            // collapsed strip).
            let moved = Rc::new(Cell::new(false));
            let seen = moved.clone();
            on_drag_release(move |_| !seen.get());
            return Some(Box::new(move |p: Point| {
                if (p.x - at.x).abs() + (p.y - at.y).abs() < 3.0 && !moved.get() {
                    return;
                }
                moved.set(true);
                // How far the pointer moved toward the free area grows the child.
                let grow = match handle.side {
                    Dock::Left => p.x - at.x,
                    Dock::Right => at.x - p.x,
                    Dock::Top => p.y - at.y,
                    Dock::Bottom => at.y - p.y,
                    Dock::Fill => 0.0,
                };
                let size = handle.size + grow;
                let min = dock.min_size(child.as_ref());
                if dock.0.collapsible.get() && size < min / 2.0 {
                    dock.set_collapsed(child.as_ref(), true);
                } else if handle.size == 0.0 && size < min / 2.0 {
                    // Dragging a collapsed strip back in: stay collapsed.
                } else {
                    dock.set_collapsed(child.as_ref(), false);
                    dock.set_size(child.as_ref(), size);
                }
            }));
        }
        let mut found = None;
        self.0.children.for_each(|child| {
            if found.is_none() && !self.is_collapsed(child) {
                found = child.drag_start(at);
            }
        });
        found
    }

    fn cursor_at(&self, at: Point) -> Option<Cursor> {
        if let Some((_, handle)) = self.handle_at(at) {
            return Some(match handle.side {
                Dock::Left | Dock::Right => Cursor::ResizeColumn,
                _ => Cursor::ResizeRow,
            });
        }
        let mut found = None;
        self.0.children.for_each(|child| {
            if found.is_none() && !self.is_collapsed(child) {
                found = child.cursor_at(at);
            }
        });
        found
    }

    fn as_container(&self) -> Option<&dyn Container> {
        Some(self)
    }
}

impl DockPanel {
    /// The docked child whose resize handle is under `at`, if resizing is on.
    fn handle_at(&self, at: Point) -> Option<(Box<dyn Widget>, Handle)> {
        let mut found = None;
        self.0.children.for_each(|child| {
            // Collapsed strips always work; open children only if resizing is on.
            let usable = if self.is_collapsed(child) {
                true
            } else {
                self.0.resizable.get() && child.resizable()
            };
            if found.is_none() && self.dock_of(child) != Dock::Fill && usable {
                if let Some(handle) = self.0.handles.get(child) {
                    if handle.rect.contains(at) {
                        found = Some((child.clone_box(), handle));
                    }
                }
            }
        });
        found
    }
}

/// Three small dots across the middle of a collapsed strip.
fn paint_grip(canvas: &mut Canvas, r: Rect, side: Dock, color: crate::base::color::Color) {
    let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
    let d = 2.0f32.min(r.w.min(r.h));
    for i in [-1.0, 0.0, 1.0] {
        let (x, y) = match side {
            Dock::Left | Dock::Right => (cx, cy + i * 5.0),
            _ => (cx + i * 5.0, cy),
        };
        let dot = Rect::new(Point::new(x - d / 2.0, y - d / 2.0), Size::new(d, d));
        canvas.fill_rounded_rect(dot, d / 2.0, color);
    }
}

impl Container for DockPanel {
    fn children(&self) -> &Children {
        &self.0.children
    }
}
