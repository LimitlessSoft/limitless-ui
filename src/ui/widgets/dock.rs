use std::cell::Cell;
use std::rc::Rc;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::container::{ChildData, Children, Container};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Cursor, DragFn, Input, Widget, WidgetBase};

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
    resizable: Cell<bool>,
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
            resizable: Cell::new(true),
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
        self.0.sizes.set(widget, DockSize::Pixels(size.max(self.min_size(widget))));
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
        let spacing = self.0.spacing.get().unwrap_or(theme::current().spacing);
        let p = self.0.padding.get().unwrap_or(theme::current().padding);

        // The space not yet taken by docked children.
        let inner = Size::new((max.w - 2.0 * p).max(0.0), (max.h - 2.0 * p).max(0.0));
        let mut free = Rect::new(Point::new(origin.x + p, origin.y + p), inner);

        let grip = spacing.max(MIN_HANDLE);
        self.0.children.for_each(|child| {
            let side = self.dock_of(child);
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
        self.0.children.paint(canvas, input);
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        self.0.children.click(press, release, out);
    }

    fn drag_start(&self, at: Point) -> Option<DragFn> {
        if let Some((child, handle)) = self.handle_at(at) {
            let dock = self.clone();
            return Some(Box::new(move |p: Point| {
                // How far the pointer moved toward the free area grows the child.
                let grow = match handle.side {
                    Dock::Left => p.x - at.x,
                    Dock::Right => at.x - p.x,
                    Dock::Top => p.y - at.y,
                    Dock::Bottom => at.y - p.y,
                    Dock::Fill => 0.0,
                };
                dock.set_size(child.as_ref(), handle.size + grow);
            }));
        }
        self.0.children.drag_start(at)
    }

    fn cursor_at(&self, at: Point) -> Option<Cursor> {
        if let Some((_, handle)) = self.handle_at(at) {
            return Some(match handle.side {
                Dock::Left | Dock::Right => Cursor::ResizeColumn,
                _ => Cursor::ResizeRow,
            });
        }
        self.0.children.cursor_at(at)
    }

    fn as_container(&self) -> Option<&dyn Container> {
        Some(self)
    }
}

impl DockPanel {
    /// The docked child whose resize handle is under `at`, if resizing is on.
    fn handle_at(&self, at: Point) -> Option<(Box<dyn Widget>, Handle)> {
        if !self.0.resizable.get() {
            return None;
        }
        let mut found = None;
        self.0.children.for_each(|child| {
            if found.is_none() && self.dock_of(child) != Dock::Fill && child.resizable() {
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

impl Container for DockPanel {
    fn children(&self) -> &Children {
        &self.0.children
    }
}
