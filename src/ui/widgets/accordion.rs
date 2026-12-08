use std::cell::Cell;
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use crate::base::color::Color;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::container::{ChildData, Children, Container};
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::widget::{self, Action, Constraints, Cursor, DragFn, Input, Sizing, Widget, WidgetBase};
use crate::ui::widgets::{Axis, Button};

const HEADER_PAD_X: f32 = 12.0;
const HEADER_PAD_Y: f32 = 8.0;
/// Size of the open/closed icon, and the room it takes before the title.
const ICON_SIZE: f32 = 8.0;
const MARKER_WIDTH: f32 = 18.0;
/// Gap between a header and its open content, as a share of the spacing
/// (6 with the default spacing of 8), so the look scales with the gaps.
const CONTENT_GAP: f32 = 0.75;
/// Space between the background's edge and the sections, as a share of the
/// spacing.
const INNER_PAD: f32 = 0.75;
/// Headers and content are never closer than this, even with no spacing,
/// so neighbouring sections don't merge into one block.
const MIN_GAP: f32 = 1.0;
/// Width of the scrollbar thumb shown when the sections overflow.
const THUMB: f32 = 4.0;
/// Shortest the thumb gets.
const MIN_THUMB: f32 = 24.0;
/// Space between a section's icon and its title.
const ICON_GAP: f32 = 6.0;
/// How far the pointer must move after pressing an item before it is
/// dragged, so a click with a shaky hand is still a click.
const DRAG_THRESHOLD: f32 = 4.0;
/// Thickness of the line that shows where a dragged item would land.
const DROP_LINE: f32 = 2.0;
/// Size of the hamburger icon, and of button icons in the collapsed strip.
const MENU_ICON_SIZE: f32 = 14.0;
/// Gap between a collapsed accordion and a section's popup.
const POPUP_GAP: f32 = 6.0;
/// Narrowest a section's popup gets.
const POPUP_MIN_WIDTH: f32 = 200.0;
/// How far a popup's shadow reaches past its edge.
const SHADOW: f32 = 8.0;

/// A list of sections, each a clickable header that shows or hides its
/// content. Any number of sections can be open; with `.allow_multiple(false)`
/// opening one closes the others.
///
/// ```ignore
/// let accordion = Accordion::new();
/// accordion.add_section("General", &general_settings);
/// accordion.add_section("Advanced", &advanced_settings);
/// ```
///
/// Content can be any widget; use a `Stack` to put several in one section.
/// Width: `Sizing::Fill` (all offered, the default), `Sizing::Fixed(px)`,
/// or `Sizing::Fit` (as wide as the widest header title). Height: `Fit`
/// (default), `Fill` or `Fixed(px)`.
///
/// It sits on its own background (the theme's `surface`); change it with
/// `.background(color)` or remove it with `.no_background()`.
/// Plain `add` makes a section titled "Section N".
///
/// `add_button` puts a plain button among the sections, at full width.
///
/// With `.collapsible(true)` a hamburger button sits above the sections;
/// clicking it collapses the whole accordion to a narrow strip, and clicking
/// again expands it. Collapsed, every section and button shows as a small
/// square with the first letter of its title, or a button's icon if it has
/// one. A button's square clicks the button; a section's square shows its
/// content in a popup beside the strip.
///
/// `.collapsed(true)` starts it collapsed. Without `collapsible` it then
/// stays a strip for good, e.g. a toolbar of buttons:
///
/// ```ignore
/// let tools = Accordion::new().collapsed(true);
/// tools.add_button(&Button::new("Inspector"));
/// ```
///
/// Items (sections and buttons) can be dragged by their header, to reorder
/// them or to move them to another accordion, when both share a drag group:
///
/// ```ignore
/// let left = Accordion::new().drag_group("tools");
/// let right = Accordion::new().drag_group("tools");
/// right.on_drop(|accordion, item| println!("{} items now", accordion.count()));
/// ```
///
/// Cloning gives another handle to the same accordion, not a copy.
#[derive(Clone)]
pub struct Accordion(Rc<Inner>);

/// Called on the accordion an item was dropped on, with that item.
type DropFn = Box<dyn FnMut(&Accordion, &dyn Widget)>;

/// The item being dragged, while it is.
struct DragState {
    source: Weak<Inner>,
    item: Box<dyn Widget>,
    at: Point,
    /// Where in the item's header it was grabbed, from its top-left.
    grab: Point,
    /// The header's size when the drag started.
    size: Size,
}

impl DragState {
    /// Where the copy that follows the pointer is drawn.
    fn ghost(&self) -> Rect {
        Rect::new(Point::new(self.at.x - self.grab.x, self.at.y - self.grab.y), self.size)
    }
}

/// A released item's copy sliding from where it was let go to its place:
/// back where it was, or the slot it was dropped in.
struct Settling {
    home: Weak<Inner>,
    item: Box<dyn Widget>,
    from: Rect,
    start: Instant,
}

/// How long a released item takes to slide into place.
const SETTLE: Duration = Duration::from_millis(200);

thread_local! {
    /// Accordions with a drag group: where a dragged item may land.
    static DROP_TARGETS: RefCell<Vec<Weak<Inner>>> = const { RefCell::new(Vec::new()) };
    static DRAGGING: RefCell<Option<DragState>> = const { RefCell::new(None) };
    static SETTLING: RefCell<Option<Settling>> = const { RefCell::new(None) };
}

struct Inner {
    base: WidgetBase,
    /// The sections' contents, in order.
    children: Children,
    /// Title, open state and header rect, per content widget.
    sections: ChildData<Section>,
    allow_multiple: Cell<bool>,
    /// `None`: the theme's spacing.
    spacing: Cell<Option<f32>>,
    /// How far open section content sits in from the headers' left edge.
    indent: Cell<f32>,
    width: Cell<Sizing>,
    min_width: Cell<f32>,
    height: Cell<Sizing>,
    /// `None`: the theme's surface color.
    background: Cell<Option<Color>>,
    show_background: Cell<bool>,
    /// Show the hamburger button that collapses the whole accordion.
    collapsible: Cell<bool>,
    collapsed: Cell<bool>,
    /// Which way the collapsed strip runs.
    strip_axis: Cell<Axis>,
    /// Where the hamburger button was drawn in the last layout.
    menu_button: Cell<Rect>,
    /// How far the sections are scrolled up.
    scroll: Cell<f32>,
    /// Where the sections show (below the hamburger button, inside the
    /// padding), and their full height, from the last layout.
    view: Cell<Rect>,
    content_h: Cell<f32>,
    /// The last section popup opened, to close it again.
    popup: RefCell<Option<SectionPopup>>,
    /// Items can be dragged between accordions with the same group.
    group: RefCell<Option<String>>,
    on_drop: RefCell<Option<DropFn>>,
}

#[derive(Clone, Default)]
struct Section {
    title: String,
    open: bool,
    /// Where the header (or, collapsed, the letter square) was drawn in
    /// the last layout.
    header: Rect,
    /// Set for items added with `add_button`: no header, no content.
    button: Option<Button>,
    /// Drawn before the title, and instead of the letter when collapsed.
    icon: Option<Icon>,
}

impl Section {
    fn title(&self) -> String {
        match &self.button {
            Some(button) => button.text(),
            None => self.title.clone(),
        }
    }

    /// What a collapsed accordion shows for this item.
    fn letter(&self) -> String {
        self.title()
            .chars()
            .find(|c| !c.is_whitespace())
            .map(|c| c.to_uppercase().collect())
            .unwrap_or_default()
    }
}

impl Default for Accordion {
    fn default() -> Self {
        Self::new()
    }
}

impl Accordion {
    pub fn new() -> Self {
        Accordion(Rc::new(Inner {
            base: WidgetBase::default(),
            children: Children::default(),
            sections: ChildData::default(),
            allow_multiple: Cell::new(true),
            spacing: Cell::new(None),
            indent: Cell::new(0.0),
            width: Cell::new(Sizing::Fill),
            min_width: Cell::new(0.0),
            height: Cell::new(Sizing::Fit),
            background: Cell::new(None),
            show_background: Cell::new(true),
            collapsible: Cell::new(false),
            collapsed: Cell::new(false),
            strip_axis: Cell::new(Axis::Vertical),
            menu_button: Cell::new(Rect::default()),
            scroll: Cell::new(0.0),
            view: Cell::new(Rect::default()),
            content_h: Cell::new(0.0),
            popup: RefCell::new(None),
            group: RefCell::new(None),
            on_drop: RefCell::new(None),
        }))
    }

    /// Let items be dragged by their header (or square, collapsed) to
    /// reorder them, or to any other accordion in the same window with the
    /// same `group`. Off by default.
    pub fn drag_group(self, group: impl Into<String>) -> Self {
        self.set_drag_group(Some(group.into()));
        self
    }

    /// Change or (with `None`) turn off the drag group.
    pub fn set_drag_group(&self, group: Option<String>) {
        let register = group.is_some() && self.0.group.borrow().is_none();
        *self.0.group.borrow_mut() = group;
        if register {
            DROP_TARGETS.with(|t| {
                let mut targets = t.borrow_mut();
                targets.retain(|w| w.strong_count() > 0);
                targets.push(Rc::downgrade(&self.0));
            });
        }
    }

    /// Run `f` when an item is dropped on this accordion (also when it is
    /// only moved within it), with the item: the section's content, or the
    /// button.
    pub fn on_drop(&self, f: impl FnMut(&Accordion, &dyn Widget) + 'static) {
        *self.0.on_drop.borrow_mut() = Some(Box::new(f));
    }

    /// Let several sections be open at once (default true). With `false`,
    /// opening one section closes the others.
    pub fn allow_multiple(self, allow: bool) -> Self {
        self.0.allow_multiple.set(allow);
        self
    }

    /// Show a hamburger button above the sections that collapses the whole
    /// accordion to a narrow strip (default false).
    pub fn collapsible(self, collapsible: bool) -> Self {
        self.0.collapsible.set(collapsible);
        self
    }

    /// Start collapsed (default false). See `set_collapsed`.
    pub fn collapsed(self, collapsed: bool) -> Self {
        self.0.collapsed.set(collapsed);
        self
    }

    /// Which way the collapsed strip runs (default `Axis::Vertical`).
    /// `Axis::Horizontal` lays the squares out in a row, e.g. for a strip
    /// docked to the bottom of a window; section popups then open above it.
    pub fn strip_axis(self, axis: Axis) -> Self {
        self.set_strip_axis(axis);
        self
    }

    pub fn set_strip_axis(&self, axis: Axis) {
        self.0.strip_axis.set(axis);
    }

    /// Whether this is a collapsed strip running left to right.
    fn horizontal_strip(&self) -> bool {
        self.is_collapsed() && self.0.strip_axis.get() == Axis::Horizontal
    }

    /// Collapse the whole accordion to a strip of letter squares, or expand
    /// it. Works with or without `collapsible`, which only adds the button
    /// that lets the user do this.
    pub fn set_collapsed(&self, collapsed: bool) {
        self.0.collapsed.set(collapsed);
        self.close_popup();
    }

    /// Whether the whole accordion is collapsed.
    pub fn is_collapsed(&self) -> bool {
        self.0.collapsed.get()
    }

    pub fn toggle_collapsed(&self) {
        self.set_collapsed(!self.is_collapsed());
    }

    /// How wide the accordion is (default `Sizing::Fill`).
    pub fn width(self, sizing: Sizing) -> Self {
        self.0.width.set(sizing);
        self
    }

    /// Never narrower than this, even when a parent (e.g. a dragged
    /// `DockPanel` handle) offers less. Default 0. The accordion is also
    /// never narrower than its widest header title.
    pub fn min_width(self, width: f32) -> Self {
        self.0.min_width.set(width);
        self
    }

    /// How tall the accordion is (default `Sizing::Fit`).
    pub fn height(self, sizing: Sizing) -> Self {
        self.0.height.set(sizing);
        self
    }

    /// Color behind the sections (default: the theme's `surface`).
    pub fn background(self, color: Color) -> Self {
        self.0.background.set(Some(color));
        self.0.show_background.set(true);
        self
    }

    /// No background: sections sit directly on whatever is behind.
    pub fn no_background(self) -> Self {
        self.0.show_background.set(false);
        self
    }

    /// Gap between sections.
    pub fn spacing(self, spacing: f32) -> Self {
        self.0.spacing.set(Some(spacing));
        self
    }

    /// Indent open sections' content by `indent` px from the left (default 0).
    pub fn indent(self, indent: f32) -> Self {
        self.0.indent.set(indent.max(0.0));
        self
    }

    /// Add a section with a header reading `title`, showing `content` when open.
    /// Sections start closed.
    pub fn add_section(&self, title: impl Into<String>, content: &dyn Widget) {
        self.0.children.add(content);
        let section = Section {
            title: title.into(),
            ..Section::default()
        };
        self.0.sections.set(content, section);
    }

    /// Add `button` as an item of its own, between sections, at full width.
    /// Collapsed, it shows as its first letter and still clicks.
    pub fn add_button(&self, button: &Button) {
        self.0.children.add(button);
        let section = Section {
            button: Some(button.clone()),
            ..Section::default()
        };
        self.0.sections.set(button, section);
    }

    /// Show `icon` before the section's title; collapsed, the section's
    /// square shows it instead of the first letter.
    pub fn set_icon(&self, content: &dyn Widget, icon: Option<Icon>) {
        let mut section = self.section(content);
        section.icon = icon;
        self.0.sections.set(content, section);
    }

    pub fn is_open(&self, content: &dyn Widget) -> bool {
        self.section(content).open
    }

    /// Open or close the section holding `content`.
    pub fn set_open(&self, content: &dyn Widget, open: bool) {
        if open && !self.0.allow_multiple.get() {
            self.0.children.for_each(|other| {
                let mut section = self.section(other);
                section.open = false;
                self.0.sections.set(other, section);
            });
        }
        let mut section = self.section(content);
        section.open = open;
        self.0.sections.set(content, section);
    }

    pub fn toggle(&self, content: &dyn Widget) {
        self.set_open(content, !self.is_open(content));
    }

    /// Show the section holding `content` in a popup beside the collapsed
    /// strip. Needs the accordion to be in a window.
    fn open_popup(&self, content: &dyn Widget) {
        let Some(window) = self.find_window() else {
            return;
        };
        let popup = SectionPopup(Rc::new(PopupInner {
            base: WidgetBase::default(),
            accordion: Rc::downgrade(&self.0),
            content: content.clone_box(),
            header: Cell::new(Rect::default()),
        }));
        window.open_popup(&popup);
        *self.0.popup.borrow_mut() = Some(popup);
    }

    /// Close a section popup of this accordion, if one is open.
    fn close_popup(&self) {
        let Some(popup) = self.0.popup.borrow_mut().take() else {
            return;
        };
        if let Some(window) = self.find_window() {
            if window.is_popup(popup.base()) {
                window.close_popup();
            }
        }
    }

    fn inner_pad(&self) -> f32 {
        if self.0.show_background.get() {
            (INNER_PAD * self.0.spacing.get().unwrap_or(theme::current().spacing)).round()
        } else {
            0.0
        }
    }

    /// Gap between sections: the set or theme spacing, but at least a hairline.
    fn gap(&self) -> f32 {
        self.0.spacing.get().unwrap_or(theme::current().spacing).max(MIN_GAP)
    }

    /// Whether `widget` is one of this accordion's items.
    pub(crate) fn has_item(&self, widget: &dyn Widget) -> bool {
        self.0.children.index_of(widget).is_some()
    }

    /// Where the item's header (or square) was in the last layout.
    #[cfg(test)]
    pub(crate) fn section_rect(&self, content: &dyn Widget) -> Rect {
        self.section(content).header
    }

    fn section(&self, content: &dyn Widget) -> Section {
        self.0.sections.get(content).unwrap_or_default()
    }
}

impl Accordion {
    fn header_height(&self, text: &Text) -> f32 {
        text.line_height(theme::current().font_size) + 2.0 * HEADER_PAD_Y
    }

    /// Narrowest width that shows every title in full.
    fn titles_fit(&self, text: &Text) -> f32 {
        let mut widest = 0.0f32;
        self.0.children.for_each(|content| {
            let section = self.section(content);
            let title = text.measure(&section.title(), theme::current().font_size);
            let icon = if section.icon.is_some() { MENU_ICON_SIZE + ICON_GAP } else { 0.0 };
            widest = widest.max(title.w + icon);
        });
        widest + 2.0 * HEADER_PAD_X + MARKER_WIDTH + 2.0 * self.inner_pad()
    }

    /// Where sections may show: the background less its top and bottom
    /// padding. Sections that overflow it are cut off there.
    fn view(&self) -> Rect {
        self.0.view.get()
    }

    /// How far the sections can scroll: 0 when they fit.
    fn max_scroll(&self) -> f32 {
        (self.0.content_h.get() - self.view().h).max(0.0)
    }

    /// Scroll the sections to `y` (clamped on the next layout).
    fn scroll_to(&self, y: f32) {
        self.0.scroll.set(y.max(0.0));
    }

    /// Record where the sections show and how tall they are, once laid out.
    /// Returns false if the scroll was past the end and has been pulled
    /// back, so the caller must lay out again.
    fn finish_scroll(&self, origin: Point, size: Size, top: f32, bottom: f32) -> bool {
        let p = self.inner_pad();
        let view = Rect::new(
            Point::new(origin.x, origin.y + top),
            Size::new(size.w, (size.h - top - p).max(0.0)),
        );
        self.0.view.set(view);
        self.0.content_h.set((bottom - top).max(0.0));
        let clamped = self.0.scroll.get().min(self.max_scroll());
        if clamped < self.0.scroll.get() {
            self.0.scroll.set(clamped);
            return false;
        }
        true
    }

    /// The scrollbar's thumb, when the sections overflow.
    fn thumb(&self) -> Option<Rect> {
        let max = self.max_scroll();
        if max <= 0.0 {
            return None;
        }
        let view = self.view();
        let len = (view.h * view.h / self.0.content_h.get()).max(MIN_THUMB).min(view.h);
        let y = view.y + (view.h - len) * self.0.scroll.get() / max;
        let x = view.x + view.w - THUMB - (self.inner_pad() - THUMB).max(0.0) / 2.0;
        Some(Rect::new(Point::new(x, y), Size::new(THUMB, len)))
    }

    /// The strip the thumb moves in; a bit wider than it, to be easy to grab.
    fn track(&self) -> Option<Rect> {
        let thumb = self.thumb()?;
        let view = self.view();
        let w = THUMB + 6.0;
        Some(Rect::new(
            Point::new(thumb.x + THUMB / 2.0 - w / 2.0, view.y),
            Size::new(w, view.h),
        ))
    }

    /// Follow the pointer with the thumb, from a press on the track at `at`.
    fn drag_thumb(&self, at: Point) -> DragFn {
        let thumb = self.thumb().unwrap_or_default();
        let view = self.view();
        let ratio = self.max_scroll() / (view.h - thumb.h).max(1.0);
        // Pressed beside the thumb: jump so it is centered under the pointer.
        if !thumb.contains(at) {
            let s = self.0.scroll.get() + (at.y - (thumb.y + thumb.h / 2.0)) * ratio;
            self.scroll_to(s.min(self.max_scroll()));
        }
        let accordion = self.clone();
        let start = self.0.scroll.get();
        Box::new(move |p: Point| {
            let s = start + (p.y - at.y) * ratio;
            accordion.scroll_to(s.min(accordion.max_scroll()));
        })
    }

    fn final_height(&self, content_bottom: f32, constraints: Constraints) -> f32 {
        match self.0.height.get() {
            Sizing::Fit => content_bottom,
            Sizing::Fill => constraints.max.h,
            Sizing::Fixed(v) => v,
        }
    }

    /// Collapsed, horizontal: a row of squares, one per item, right of the
    /// menu button. No scrolling: squares past the end are cut off.
    fn layout_collapsed_row(&self, origin: Point, constraints: Constraints, mut x: f32, side: f32) -> Size {
        let p = self.inner_pad();
        let spacing = self.gap();
        self.0.children.for_each(|content| {
            x += spacing;
            let mut section = self.section(content);
            section.header = Rect::new(
                Point::new(origin.x + x, origin.y + p),
                Size::new(side, side),
            );
            x += side;
            self.0.sections.set(content, section);
        });
        // As low as the squares; as wide as the parent asks, or the squares.
        let size = Size::new((x + p).max(constraints.min.w), side + 2.0 * p);
        self.0.base.set_rect(Rect::new(origin, size));
        self.0.scroll.set(0.0);
        self.0.view.set(Rect::new(origin, size));
        self.0.content_h.set(0.0);
        size
    }

    /// Collapsed: a strip of squares, one per item, under the menu button.
    fn layout_collapsed(&self, origin: Point, constraints: Constraints, mut y: f32, side: f32) -> Size {
        let p = self.inner_pad();
        let spacing = self.gap();
        let top = y + spacing;
        let scroll = self.0.scroll.get();
        self.0.children.for_each(|content| {
            y += spacing;
            let mut section = self.section(content);
            section.header = Rect::new(
                Point::new(origin.x + p, origin.y + y - scroll),
                Size::new(side, side),
            );
            y += side;
            self.0.sections.set(content, section);
        });
        // As narrow as the squares, whatever the parent asks.
        let height = self.final_height(y + p, constraints).min(constraints.max.h).max(y + p);
        let size = Size::new(side + 2.0 * p, height);
        self.0.base.set_rect(Rect::new(origin, size));
        if !self.finish_scroll(origin, size, top, y) {
            return self.layout_collapsed(origin, constraints, top - spacing, side);
        }
        size
    }
}

impl Widget for Accordion {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        self.0.sections.forget_removed(&self.0.children);
        let titles_fit = self.titles_fit(text);
        // Never narrower than `min_width` or the titles, whatever the parent says.
        let min_width = self.0.min_width.get().max(titles_fit);

        let width = match self.0.width.get() {
            Sizing::Fill => constraints.max.w,
            Sizing::Fixed(v) => v,
            Sizing::Fit => titles_fit,
        };
        let width = width
            .min(constraints.max.w)
            .max(constraints.min.w)
            .max(min_width);
        let header_height = self.header_height(text);
        let spacing = self.gap();
        // Sections sit inset from the background's edge.
        let p = self.inner_pad();

        let mut y = p;
        if self.0.collapsible.get() {
            // A square hamburger button, as tall as a header.
            let button = Rect::new(
                Point::new(origin.x + p, origin.y + y),
                Size::new(header_height, header_height),
            );
            self.0.menu_button.set(button);
            if self.horizontal_strip() {
                return self.layout_collapsed_row(origin, constraints, p + header_height, header_height);
            }
            y += header_height;
            if self.is_collapsed() {
                return self.layout_collapsed(origin, constraints, y, header_height);
            }
            y += spacing;
        } else if self.horizontal_strip() {
            return self.layout_collapsed_row(origin, constraints, p - spacing, header_height);
        } else if self.is_collapsed() {
            // No toggle button: the letter squares start at the top.
            return self.layout_collapsed(origin, constraints, y - spacing, header_height);
        }
        let (left, inner_width) = (origin.x + p, (width - 2.0 * p).max(0.0));
        let top = y;
        let scroll = self.0.scroll.get();

        let mut first = true;
        self.0.children.for_each(|content| {
            if !first {
                y += spacing;
            }
            first = false;

            let mut section = self.section(content);
            section.header = Rect::new(
                Point::new(left, origin.y + y - scroll),
                Size::new(inner_width, header_height),
            );
            if section.button.is_some() {
                // A plain button fills the header's place.
                content.layout(text, section.header.origin(), Constraints::tight(Size::new(section.header.w, section.header.h)));
                y += header_height;
                self.0.sections.set(content, section);
                return;
            }
            y += header_height;

            if section.open {
                y += (CONTENT_GAP * spacing).round().max(MIN_GAP);
                // Content gets the full width less the indent, and up to
                // the whole height the sections show in: they scroll, so
                // the sections above don't take room from it.
                let indent = self.0.indent.get().min(inner_width);
                let content_width = inner_width - indent;
                let room = Size::new(content_width, (constraints.max.h - top - p).max(0.0));
                let content_constraints = Constraints {
                    min: Size::new(content_width, 0.0),
                    max: room,
                };
                let at = Point::new(left + indent, origin.y + y - scroll);
                y += content.layout(text, at, content_constraints).h;
            }
            self.0.sections.set(content, section);
        });

        let height = self.final_height(y + p, constraints);
        let mut size = constraints.constrain(Size::new(width, height));
        // The minimum width beats the parent's limit, so the background and
        // whatever the parent places next both use the real width.
        size.w = size.w.max(min_width);
        self.0.base.set_rect(Rect::new(origin, size));
        if !self.finish_scroll(origin, size, top, y) {
            return self.layout(text, origin, constraints);
        }
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        if self.0.show_background.get() {
            let bg = self.0.background.get().unwrap_or(t.surface);
            canvas.fill_rounded_rect(self.rect(), t.radius, bg);
        }
        let hovered = |r: Rect| input.mouse.is_some_and(|p| r.contains(p));
        if self.0.collapsible.get() {
            let button = self.0.menu_button.get();
            let bg = if hovered(button) { t.hover } else { t.border };
            canvas.fill_rounded_rect(button, t.radius, bg);
            let icon_area = Rect::new(
                Point::new(
                    button.x + (button.w - MENU_ICON_SIZE) / 2.0,
                    button.y + (button.h - MENU_ICON_SIZE) / 2.0,
                ),
                Size::new(MENU_ICON_SIZE, MENU_ICON_SIZE),
            );
            icons::draw(canvas, Icon::Menu, icon_area, t.text_dim);
        }
        let view = self.view();
        let hovered = |r: Rect| input.mouse.is_some_and(|p| r.contains(p) && view.contains(p));
        canvas.with_clip(view, |canvas| {
            self.paint_sections(canvas, input, &hovered);
            self.paint_drag(canvas);
        });
        if let (Some(track), Some(thumb)) = (self.track(), self.thumb()) {
            let dragging = input.pressed_at.is_some_and(|p| track.contains(p));
            let color = if dragging {
                t.text_dim
            } else if input.mouse.is_some_and(|m| track.contains(m)) {
                t.hover
            } else {
                t.border
            };
            canvas.fill_rounded_rect(thumb, THUMB / 2.0, color);
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        if self.0.collapsible.get() {
            let button = self.0.menu_button.get();
            if button.contains(press) && button.contains(release) {
                let accordion = self.clone();
                out.push(Box::new(move || accordion.toggle_collapsed()));
                return;
            }
        }
        // Sections cut off by the edge can't be clicked there, nor through
        // the scrollbar.
        if !self.view().contains(press) || self.track().is_some_and(|t| t.contains(press)) {
            return;
        }
        self.click_sections(press, release, out);
    }

    fn drag_start(&self, at: Point) -> Option<DragFn> {
        if self.track().is_some_and(|t| t.contains(at)) {
            return Some(self.drag_thumb(at));
        }
        if let Some(drag) = self.drag_item(at) {
            return Some(drag);
        }
        if self.is_collapsed() || !self.view().contains(at) {
            return None;
        }
        let mut found = None;
        self.0.children.for_each(|content| {
            if found.is_none() && self.section(content).open {
                found = content.drag_start(at);
            }
        });
        found
    }

    fn cursor_at(&self, at: Point) -> Option<Cursor> {
        if self.is_collapsed() || !self.view().contains(at) {
            return None;
        }
        let mut found = None;
        self.0.children.for_each(|content| {
            if found.is_none() && self.section(content).open {
                found = content.cursor_at(at);
            }
        });
        found
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        if !self.view().contains(at) {
            return false;
        }
        // Something scrollable in an open section goes first.
        if !self.is_collapsed() {
            let mut done = false;
            self.0.children.for_each(|content| {
                if !done && self.section(content).open && self.section(content).button.is_none() {
                    done = content.scroll(at, delta);
                }
            });
            if done {
                return true;
            }
        }
        let before = self.0.scroll.get();
        self.scroll_to((before - delta).min(self.max_scroll()));
        // At the end already: let a scrollable parent have the wheel.
        self.0.scroll.get() != before
    }

    fn as_container(&self) -> Option<&dyn Container> {
        Some(self)
    }
}

impl Accordion {
    /// The squares (collapsed) or headers and open contents.
    fn paint_sections(&self, canvas: &mut Canvas, input: &Input, hovered: &dyn Fn(Rect) -> bool) {
        let t = theme::current();
        if self.is_collapsed() {
            let open_popup = self.0.popup.borrow().clone().filter(|p| {
                self.find_window().is_some_and(|w| w.is_popup(p.base()))
            });
            self.0.children.for_each(|content| {
                let section = self.section(content);
                let square = section.header;
                let showing = open_popup
                    .as_ref()
                    .is_some_and(|p| std::ptr::eq(p.0.content.base(), content.base()));
                // Buttons look like buttons; sections like headers.
                // The square whose popup is open is marked in the accent color.
                let (bg, fg) = match (&section.button, hovered(square)) {
                    (Some(button), hover) => button.colors(hover, false),
                    (None, _) if showing => (t.accent, t.on_accent),
                    (None, true) => (t.hover, t.text),
                    (None, false) => (t.border, t.text),
                };
                canvas.fill_rounded_rect(square, t.radius, bg);
                // A button with an icon shows the icon; anything else its
                // first letter.
                if let Some(icon) = section.button.as_ref().and_then(|b| b.icon()).or(section.icon) {
                    let area = Rect::new(
                        Point::new(
                            square.x + (square.w - MENU_ICON_SIZE) / 2.0,
                            square.y + (square.h - MENU_ICON_SIZE) / 2.0,
                        ),
                        Size::new(MENU_ICON_SIZE, MENU_ICON_SIZE),
                    );
                    icons::draw(canvas, icon, area, fg);
                    return;
                }
                let letter = section.letter();
                let size = canvas.text().measure(&letter, t.font_size);
                let at = Point::new(
                    square.x + (square.w - size.w) / 2.0,
                    square.y + (square.h - size.h) / 2.0,
                );
                canvas.draw_text(&letter, at, t.font_size, fg);
            });
            return;
        }
        self.0.children.for_each(|content| {
            let section = self.section(content);
            if section.button.is_some() {
                crate::ui::widget::paint_with_badge(content, canvas, input);
                return;
            }
            let header = section.header;
            let bg = if hovered(header) { t.hover } else { t.border };
            canvas.fill_rounded_rect(header, t.radius, bg);

            let text_at = Point::new(header.x + HEADER_PAD_X, header.y + HEADER_PAD_Y);
            let icon = if section.open { Icon::ChevronDown } else { Icon::ChevronRight };
            let icon_area = Rect::new(
                Point::new(header.x + HEADER_PAD_X, header.y + (header.h - ICON_SIZE) / 2.0),
                Size::new(ICON_SIZE, ICON_SIZE),
            );
            icons::draw(canvas, icon, icon_area, t.text_dim);
            let mut title_at = Point::new(text_at.x + MARKER_WIDTH, text_at.y);
            if let Some(icon) = section.icon {
                let area = Rect::new(
                    Point::new(title_at.x, header.y + (header.h - MENU_ICON_SIZE) / 2.0),
                    Size::new(MENU_ICON_SIZE, MENU_ICON_SIZE),
                );
                canvas.with_clip(header, |canvas| icons::draw(canvas, icon, area, t.text_dim));
                title_at.x += MENU_ICON_SIZE + ICON_GAP;
            }
            // Keep the title inside its header, even if squeezed.
            canvas.with_clip(header, |canvas| {
                canvas.draw_text(&section.title, title_at, t.font_size, t.text);
            });

            if section.open {
                crate::ui::widget::paint_with_badge(content, canvas, input);
            }
        });
    }

    fn click_sections(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let collapsed = self.is_collapsed();
        self.0.children.for_each(|content| {
            let section = self.section(content);
            let hit = section.header.contains(press) && section.header.contains(release);
            if collapsed {
                if !hit {
                    return;
                }
                if let Some(button) = section.button {
                    out.push(Box::new(move || button.fire()));
                } else {
                    let accordion = self.clone();
                    let content = content.clone_box();
                    out.push(Box::new(move || accordion.open_popup(content.as_ref())));
                }
            } else if section.button.is_some() {
                content.click(press, release, out);
            } else if hit {
                let accordion = self.clone();
                let content = content.clone_box();
                out.push(Box::new(move || accordion.toggle(content.as_ref())));
            } else if section.open {
                content.click(press, release, out);
            }
        });
    }
}

/// Dragging items within and between accordions.
impl Accordion {
    /// Start dragging the item whose header is at `at`, if this accordion
    /// has a drag group. Until the pointer moves a few pixels it is still
    /// a click.
    fn drag_item(&self, at: Point) -> Option<DragFn> {
        self.0.group.borrow().as_ref()?;
        if !self.view().contains(at) {
            return None;
        }
        let mut item = None;
        self.0.children.for_each(|content| {
            if item.is_none() && self.section(content).header.contains(at) {
                item = Some(content.clone_box());
            }
        });
        let item = item?;
        let header = self.section(item.as_ref()).header;
        let grab = Point::new(at.x - header.x, at.y - header.y);
        let size = Size::new(header.w, header.h);
        let moved = Rc::new(Cell::new(false));
        let source = Rc::downgrade(&self.0);
        {
            let (moved, source, item) = (moved.clone(), source.clone(), item.clone_box());
            widget::on_drag_release(move |at| {
                let state = DRAGGING.with(|d| d.borrow_mut().take());
                if !moved.get() {
                    return true; // never moved: a click
                }
                if let (Some(source), Some(state)) = (source.upgrade().map(Accordion), state) {
                    // Released outside the window: nothing is dropped.
                    let home = match at {
                        Some(at) => source.drop_item(item.as_ref(), at),
                        None => source,
                    };
                    let from = DragState { at: at.unwrap_or(state.at), ..state }.ghost();
                    let settling = Settling { home: Rc::downgrade(&home.0), item, from, start: Instant::now() };
                    SETTLING.with(|s| *s.borrow_mut() = Some(settling));
                    crate::ui::animation::request_frame();
                }
                false
            });
        }
        let accordion = self.clone();
        Some(Box::new(move |p: Point| {
            if !moved.get() {
                if (p.x - at.x).hypot(p.y - at.y) < DRAG_THRESHOLD {
                    return;
                }
                moved.set(true);
                accordion.close_popup();
            }
            let state = DragState {
                source: source.clone(),
                item: item.clone_box(),
                at: p,
                grab,
                size,
            };
            DRAGGING.with(|d| *d.borrow_mut() = Some(state));
        }))
    }

    /// The accordion a dragged `item` from this one would land in at `at`:
    /// the innermost one there in the same window and drag group, and not
    /// inside the item itself.
    fn drop_target(&self, item: &dyn Widget, at: Point) -> Option<Accordion> {
        let group = self.0.group.borrow().clone()?;
        let window = self.find_window()?;
        let inside_item = item.as_container().map(|c| c.children().clone());
        let mut best: Option<(f32, Accordion)> = None;
        DROP_TARGETS.with(|t| {
            for target in t.borrow().iter().filter_map(|w| w.upgrade()).map(Accordion) {
                let rect = target.rect();
                let fits = target.0.group.borrow().as_deref() == Some(group.as_str())
                    && rect.contains(at)
                    && target.is_visible()
                    && !std::ptr::eq(target.base(), item.base())
                    && target.find_window().is_some_and(|w| w.same(&window) && w.shows(target.base()))
                    && !inside_item.as_ref().is_some_and(|c| target.parent().is_within(c));
                let area = rect.w * rect.h;
                if fits && best.as_ref().is_none_or(|(a, _)| area < *a) {
                    best = Some((area, target));
                }
            }
        });
        best.map(|(_, target)| target)
    }

    /// Where an item dropped at `at` would go: its index among all items
    /// (hidden ones counted), and the line to draw there.
    fn drop_slot(&self, at: Point) -> (usize, Rect) {
        if self.horizontal_strip() {
            return self.drop_slot_row(at);
        }
        let gap = self.gap();
        let view = self.view();
        let p = self.inner_pad();
        let mut slot = None;
        let mut bottom = view.y;
        let mut span = (view.x + p, (view.w - 2.0 * p).max(0.0));
        let mut index = 0;
        let collapsed = self.is_collapsed();
        self.0.children.for_each_all(|content| {
            let i = index;
            index += 1;
            if !content.is_visible() || slot.is_some() {
                return;
            }
            let section = self.section(content);
            let header = section.header;
            span = (header.x, header.w);
            if at.y < header.y + header.h / 2.0 {
                slot = Some((i, header.y - gap / 2.0));
                return;
            }
            bottom = header.y + header.h;
            if !collapsed && section.open && section.button.is_none() {
                bottom = bottom.max(content.rect().y + content.rect().h);
            }
        });
        let (i, y) = slot.unwrap_or((index, bottom + gap / 2.0));
        let y = y.clamp(view.y, (view.y + view.h - DROP_LINE).max(view.y));
        (i, Rect::new(Point::new(span.0, y - DROP_LINE / 2.0), Size::new(span.1, DROP_LINE)))
    }

    /// `drop_slot` for a horizontal strip: left or right of each square.
    fn drop_slot_row(&self, at: Point) -> (usize, Rect) {
        let gap = self.gap();
        let view = self.view();
        let p = self.inner_pad();
        let mut slot = None;
        let mut right = view.x + p;
        let mut span = (view.y + p, (view.h - 2.0 * p).max(0.0));
        let mut index = 0;
        self.0.children.for_each_all(|content| {
            let i = index;
            index += 1;
            if !content.is_visible() || slot.is_some() {
                return;
            }
            let square = self.section(content).header;
            span = (square.y, square.h);
            if at.x < square.x + square.w / 2.0 {
                slot = Some((i, square.x - gap / 2.0));
                return;
            }
            right = square.x + square.w;
        });
        let (i, x) = slot.unwrap_or((index, right + gap / 2.0));
        let x = x.clamp(view.x, (view.x + view.w - DROP_LINE).max(view.x));
        (i, Rect::new(Point::new(x - DROP_LINE / 2.0, span.0), Size::new(DROP_LINE, span.1)))
    }

    /// Move `item` (one of this accordion's) to wherever `at` points.
    fn drop_item(&self, item: &dyn Widget, at: Point) -> Accordion {
        let Some(target) = self.drop_target(item, at) else {
            return self.clone();
        };
        let (mut index, _) = target.drop_slot(at);
        let Some(from) = self.0.children.index_of(item) else {
            return self.clone();
        };
        let mut section = self.section(item);
        section.header = Rect::default();
        let same = Rc::ptr_eq(&self.0, &target.0);
        if same {
            if index == from || index == from + 1 {
                return self.clone(); // dropped where it already is
            }
            if index > from {
                index -= 1;
            }
        }
        self.0.children.remove(item);
        target.0.children.insert(index, item);
        target.0.sections.set(item, section);
        let f = target.0.on_drop.borrow_mut().take();
        if let Some(mut f) = f {
            f(&target, item);
            let mut slot = target.0.on_drop.borrow_mut();
            if slot.is_none() {
                *slot = Some(f);
            }
        }
        target
    }

    /// While an item is dragged: fade it in its accordion, and show where it
    /// would land if this accordion is where it would go.
    fn paint_drag(&self, canvas: &mut Canvas) {
        SETTLING.with(|s| {
            if let Some(settling) = s.borrow().as_ref() {
                if Weak::ptr_eq(&settling.home, &Rc::downgrade(&self.0)) {
                    self.fade_item(canvas, settling.item.as_ref());
                }
            }
        });
        DRAGGING.with(|d| {
            let d = d.borrow();
            let Some(state) = d.as_ref() else {
                return;
            };
            let t = theme::current();
            let Some(source) = state.source.upgrade().map(Accordion) else {
                return;
            };
            if Rc::ptr_eq(&source.0, &self.0) {
                self.fade_item(canvas, state.item.as_ref());
            }
            let target = source.drop_target(state.item.as_ref(), state.at);
            if target.is_some_and(|target| Rc::ptr_eq(&target.0, &self.0)) {
                let (_, line) = self.drop_slot(state.at);
                canvas.fill_rounded_rect(line, DROP_LINE / 2.0, t.accent);
            }
        });
    }
}

impl Accordion {
    /// Mostly hide an item's header in place, while its copy is elsewhere.
    fn fade_item(&self, canvas: &mut Canvas, item: &dyn Widget) {
        let t = theme::current();
        let header = self.section(item).header;
        let bg = self.0.background.get().unwrap_or(t.surface);
        canvas.fill_rounded_rect(header, t.radius, Color { a: 170, ..bg });
    }

    /// Draw `item`'s header (or, collapsed, its square) at `r`, as hovered,
    /// with a soft shadow: the copy that follows the pointer.
    fn paint_ghost(&self, canvas: &mut Canvas, item: &dyn Widget, r: Rect) {
        let t = theme::current();
        let section = self.section(item);
        let shadow = Rect::new(Point::new(r.x + 2.0, r.y + 3.0), Size::new(r.w, r.h));
        canvas.fill_rounded_rect(shadow, t.radius, Color { a: 70, ..Color::rgb(0x000000) });
        let (bg, fg) = match &section.button {
            Some(button) => button.colors(true, false),
            None => (t.hover, t.text),
        };
        canvas.fill_rounded_rect(r, t.radius, bg);
        let icon = section.button.as_ref().and_then(|b| b.icon()).or(section.icon);
        canvas.with_clip(r, |canvas| {
            if self.is_collapsed() {
                let area = Rect::new(
                    Point::new(r.x + (r.w - MENU_ICON_SIZE) / 2.0, r.y + (r.h - MENU_ICON_SIZE) / 2.0),
                    Size::new(MENU_ICON_SIZE, MENU_ICON_SIZE),
                );
                if let Some(icon) = icon {
                    icons::draw(canvas, icon, area, fg);
                } else {
                    let letter = section.letter();
                    let size = canvas.text().measure(&letter, t.font_size);
                    let at = Point::new(r.x + (r.w - size.w) / 2.0, r.y + (r.h - size.h) / 2.0);
                    canvas.draw_text(&letter, at, t.font_size, fg);
                }
                return;
            }
            let title = section.title();
            let size = canvas.text().measure(&title, t.font_size);
            let icon_w = if icon.is_some() { MENU_ICON_SIZE + ICON_GAP } else { 0.0 };
            // Buttons center their content; sections start it at the left.
            let mut x = if section.button.is_some() {
                r.x + (r.w - size.w - icon_w) / 2.0
            } else {
                r.x + HEADER_PAD_X + MARKER_WIDTH
            };
            if let Some(icon) = icon {
                let area = Rect::new(
                    Point::new(x, r.y + (r.h - MENU_ICON_SIZE) / 2.0),
                    Size::new(MENU_ICON_SIZE, MENU_ICON_SIZE),
                );
                icons::draw(canvas, icon, area, fg);
                x += icon_w;
            }
            canvas.draw_text(&title, Point::new(x, r.y + (r.h - size.h) / 2.0), t.font_size, fg);
        });
    }
}

/// Draw, above everything in `window`, the copy of a dragged item that
/// follows the pointer, or that slides into place after release.
pub(crate) fn paint_drag_ghost(window: &crate::ui::window::Window, canvas: &mut Canvas) {
    let in_window = |a: &Accordion| a.find_window().is_some_and(|w| w.same(window));
    DRAGGING.with(|d| {
        if let Some(state) = d.borrow().as_ref() {
            if let Some(source) = state.source.upgrade().map(Accordion).filter(in_window) {
                source.paint_ghost(canvas, state.item.as_ref(), state.ghost());
            }
        }
    });
    SETTLING.with(|s| {
        let mut slot = s.borrow_mut();
        let Some(settling) = slot.as_ref() else {
            return;
        };
        let Some(home) = settling.home.upgrade().map(Accordion) else {
            *slot = None;
            return;
        };
        if !in_window(&home) {
            return;
        }
        let to = home.section(settling.item.as_ref()).header;
        let t = settling.start.elapsed().as_secs_f32() / SETTLE.as_secs_f32();
        if t >= 1.0 || to.w <= 0.0 || to.h <= 0.0 || !home.is_visible() {
            *slot = None;
            crate::ui::animation::request_frame(); // repaint without the fade
            return;
        }
        let e = crate::ui::animation::ease_out(t);
        let lerp = |a: f32, b: f32| a + (b - a) * e;
        let from = settling.from;
        let r = Rect::new(
            Point::new(lerp(from.x, to.x), lerp(from.y, to.y)),
            Size::new(lerp(from.w, to.w), lerp(from.h, to.h)),
        );
        home.paint_ghost(canvas, settling.item.as_ref(), r);
        crate::ui::animation::request_frame();
    });
}

/// A section's content shown beside a collapsed accordion, in the window's
/// popup layer. Its title sits on top.
#[derive(Clone)]
struct SectionPopup(Rc<PopupInner>);

struct PopupInner {
    base: WidgetBase,
    accordion: Weak<Inner>,
    content: Box<dyn Widget>,
    /// The title row, level with the section's square in the strip.
    header: Cell<Rect>,
}

impl SectionPopup {
    fn accordion(&self) -> Option<Accordion> {
        self.0.accordion.upgrade().map(Accordion)
    }

    fn title(&self) -> String {
        self.accordion()
            .map(|a| a.section(self.0.content.as_ref()).title())
            .unwrap_or_default()
    }
}

impl Widget for SectionPopup {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    /// `origin` and `constraints.max` are the window's content area; the
    /// popup places itself beside its section's square within it, with its
    /// title row level with the square, like the section folded out.
    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let Some(accordion) = self.accordion().filter(|a| a.is_collapsed() && a.is_visible()) else {
            self.0.base.set_rect(Rect::default());
            return Size::default();
        };
        let content = self.0.content.as_ref();
        let anchor = accordion.section(content).header;
        let area = Rect::new(origin, constraints.max);
        let spacing = accordion.gap();
        let p = (INNER_PAD * spacing).round();
        let header_height = accordion.header_height(text);
        let top_part = p + header_height + (CONTENT_GAP * spacing).round().max(MIN_GAP);
        let room = (area.h - top_part - p).max(0.0);

        // As wide as the expanded accordion, but never cramped.
        let width = match accordion.0.width.get() {
            Sizing::Fixed(v) => v,
            _ => 0.0,
        }
        .max(POPUP_MIN_WIDTH)
        .max(accordion.0.min_width.get())
        .max(accordion.titles_fit(text))
        .min(area.w);
        let strip = accordion.rect();
        let row = accordion.horizontal_strip();
        // Beside a vertical strip: to its right, or to its left if there
        // is no room there (a strip at the window's right edge). Above or
        // below a horizontal one, level with the square.
        let x = if row {
            anchor.x - p
        } else if strip.x + strip.w + POPUP_GAP + width > area.x + area.w {
            strip.x - POPUP_GAP - width
        } else {
            strip.x + strip.w + POPUP_GAP
        };
        let x = x.min(area.x + area.w - width).max(area.x);
        let inner_width = (width - 2.0 * p).max(0.0);

        let content_constraints = Constraints {
            min: Size::new(inner_width, 0.0),
            max: Size::new(inner_width, room),
        };
        let content_h = content.layout(text, Point::ZERO, content_constraints).h;
        let height = (top_part + content_h + p).min(area.h);
        let y = if row {
            let above = strip.y - POPUP_GAP - height;
            if above >= area.y { above } else { strip.y + strip.h + POPUP_GAP }
        } else {
            anchor.y - p
        };
        let y = y.min(area.y + area.h - height).max(area.y);

        self.0.header.set(Rect::new(
            Point::new(x + p, y + p),
            Size::new(inner_width, header_height),
        ));
        content.layout(text, Point::new(x + p, y + top_part), content_constraints);
        let size = Size::new(width, height);
        self.0.base.set_rect(Rect::new(Point::new(x, y), size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let rect = self.rect();
        if rect.w <= 0.0 {
            return;
        }
        let t = theme::current();
        let bg = self
            .accordion()
            .and_then(|a| a.0.background.get())
            .unwrap_or(t.surface);
        // A soft shadow: rings of faint black, widest first.
        let steps = 4;
        for i in (1..=steps).rev() {
            let grow = SHADOW * i as f32 / steps as f32;
            let r = Rect::new(
                Point::new(rect.x - grow, rect.y - grow + 2.0),
                Size::new(rect.w + 2.0 * grow, rect.h + 2.0 * grow),
            );
            canvas.fill_rounded_rect(r, t.radius + grow, Color::rgba(0x000000, 18));
        }
        canvas.fill_rounded_rect(rect, t.radius, t.border);
        canvas.fill_rounded_rect(rect.inset(1.0), (t.radius - 1.0).max(0.0), bg);

        // The title row, drawn like an open section's header.
        let header = self.0.header.get();
        canvas.fill_rounded_rect(header, t.radius, t.border);
        let icon_area = Rect::new(
            Point::new(header.x + HEADER_PAD_X, header.y + (header.h - ICON_SIZE) / 2.0),
            Size::new(ICON_SIZE, ICON_SIZE),
        );
        icons::draw(canvas, Icon::ChevronDown, icon_area, t.text_dim);
        let title_at = Point::new(header.x + HEADER_PAD_X + MARKER_WIDTH, header.y + HEADER_PAD_Y);
        canvas.with_clip(rect, |canvas| {
            canvas.with_clip(header, |canvas| {
                canvas.draw_text(&self.title(), title_at, t.font_size, t.text);
            });
            crate::ui::widget::paint_with_badge(&*self.0.content, canvas, input);
        });
    }

    /// Clicks go to the content; one that does something (e.g. a button
    /// in it) also closes the popup, like a menu.
    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let before = out.len();
        self.0.content.click(press, release, out);
        if out.len() > before {
            if let Some(accordion) = self.accordion() {
                out.push(Box::new(move || accordion.close_popup()));
            }
        }
    }

    fn drag_start(&self, at: Point) -> Option<DragFn> {
        self.0.content.drag_start(at)
    }

    fn cursor_at(&self, at: Point) -> Option<Cursor> {
        self.0.content.cursor_at(at)
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        self.0.content.scroll(at, delta)
    }
}

impl Container for Accordion {
    fn children(&self) -> &Children {
        &self.0.children
    }

    /// Adds a section titled "Section N". Prefer `add_section`.
    fn add(&self, widget: &dyn Widget) {
        self.add_section(format!("Section {}", self.count() + 1), widget);
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;

    #[test]
    fn one_section_open_at_a_time_when_not_allow_multiple() {
        let accordion = Accordion::new().allow_multiple(false);
        let (a, b) = (Label::new("a"), Label::new("b"));
        accordion.add_section("A", &a);
        accordion.add_section("B", &b);
        assert!(!accordion.is_open(&a) && !accordion.is_open(&b));

        accordion.toggle(&a);
        assert!(accordion.is_open(&a));
        accordion.toggle(&b);
        assert!(!accordion.is_open(&a) && accordion.is_open(&b));
        accordion.toggle(&b);
        assert!(!accordion.is_open(&b));
    }

    /// Two accordions in a window, side by side, sharing a drag group.
    fn two_lists(text: &Text) -> (Window, Accordion, Accordion, [Button; 3]) {
        let window = Window::new("test");
        let row = Stack::horizontal();
        let (left, right) = (
            Accordion::new().width(Sizing::Fixed(150.0)).drag_group("g"),
            Accordion::new().width(Sizing::Fixed(150.0)).drag_group("g"),
        );
        let buttons = [Button::new("A"), Button::new("B"), Button::new("C")];
        left.add_button(&buttons[0]);
        left.add_button(&buttons[1]);
        right.add_button(&buttons[2]);
        row.add(&left);
        row.add(&right);
        window.add(&row);
        window.begin_layout();
        window.content().layout(text, Point::ZERO, Constraints::loose(Size::new(400.0, 300.0)));
        (window, left, right, buttons)
    }

    fn center(r: Rect) -> Point {
        Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0)
    }

    #[test]
    fn item_drags_to_another_accordion() {
        let Ok(text) = Text::load_default() else { return };
        let (_window, left, right, [a, _, c]) = two_lists(&text);
        let dropped = std::rc::Rc::new(std::cell::Cell::new(false));
        let flag = dropped.clone();
        right.on_drop(move |_, _| flag.set(true));

        // Drop A just below C, at the end of the right accordion.
        let from = center(a.rect());
        let to = Point::new(center(c.rect()).x, c.rect().y + c.rect().h + 2.0);
        let mut drag = left.drag_start(from).expect("drag starts on an item");
        drag(to);
        let release = crate::ui::widget::take_drag_release().expect("release hook");
        assert!(!release(Some(to)), "a real drag is not a click");
        assert_eq!((left.count(), right.count()), (1, 2));
        assert_eq!(right.children().index_of(&a), Some(1));
        assert!(dropped.get());
    }

    #[test]
    fn item_reorders_within_an_accordion() {
        let Ok(text) = Text::load_default() else { return };
        let (_window, left, _, [a, b, _]) = two_lists(&text);
        let to = Point::new(center(a.rect()).x, a.rect().y + 1.0);
        let mut drag = left.drag_start(center(b.rect())).unwrap();
        drag(to);
        assert!(!crate::ui::widget::take_drag_release().unwrap()(Some(to)));
        assert_eq!(left.children().index_of(&b), Some(0));
    }

    #[test]
    fn unmoved_press_is_still_a_click() {
        let Ok(text) = Text::load_default() else { return };
        let (_window, left, _, [a, ..]) = two_lists(&text);
        let at = center(a.rect());
        let mut drag = left.drag_start(at).unwrap();
        drag(Point::new(at.x + 1.0, at.y));
        assert!(crate::ui::widget::take_drag_release().unwrap()(Some(at)));
        assert_eq!(left.count(), 2);
    }

    #[test]
    fn several_sections_can_be_open_by_default() {
        let accordion = Accordion::new();
        let (a, b) = (Label::new("a"), Label::new("b"));
        accordion.add_section("A", &a);
        accordion.add_section("B", &b);
        accordion.set_open(&a, true);
        accordion.set_open(&b, true);
        assert!(accordion.is_open(&a) && accordion.is_open(&b));
    }

    #[test]
    fn open_section_low_down_keeps_its_full_height() {
        let Ok(text) = Text::load_default() else { return };
        let accordion = Accordion::new().height(Sizing::Fill);
        for i in 0..6 {
            accordion.add_section(format!("Section {i}"), &Label::new("x"));
        }
        let list = Stack::vertical();
        for i in 0..8 {
            list.add(&Label::new(format!("Item {i}")));
        }
        accordion.add_section("Long", &list);
        accordion.set_open(&list, true);
        let natural = list.layout(&text, Point::ZERO, Constraints::loose(Size::new(200.0, 1000.0))).h;
        // Only room for part of it below the other headers: it scrolls
        // instead of being squeezed.
        accordion.layout(&text, Point::ZERO, Constraints::loose(Size::new(200.0, 400.0)));
        assert!(accordion.max_scroll() > 0.0);
        assert_eq!(list.rect().h, natural);
    }

    #[test]
    fn overflowing_sections_scroll_and_hide() {
        let Ok(text) = Text::load_default() else { return };
        let accordion = Accordion::new().height(Sizing::Fill);
        let labels: Vec<Label> = (0..20).map(|i| Label::new(format!("{i}"))).collect();
        for (i, l) in labels.iter().enumerate() {
            accordion.add_section(format!("Section {i}"), l);
        }
        let area = Constraints::loose(Size::new(200.0, 150.0));
        accordion.layout(&text, Point::ZERO, area);
        let view = accordion.view();
        assert!(view.y + view.h <= 150.0);
        assert!(accordion.max_scroll() > 0.0 && accordion.thumb().is_some());
        // A press on a header hidden below the edge does nothing.
        let last = accordion.section(&labels[19]).header;
        assert!(last.y > view.y + view.h);
        let mut out = Vec::new();
        let mid = Point::new(last.x + 5.0, last.y + 5.0);
        accordion.click(mid, mid, &mut out);
        assert!(out.is_empty());

        // Wheel down as far as it goes: the last header comes into view.
        let inside = Point::new(50.0, 50.0);
        while accordion.scroll(inside, -40.0) {
            accordion.layout(&text, Point::ZERO, area);
        }
        assert_eq!(accordion.0.scroll.get(), accordion.max_scroll());
        let last = accordion.section(&labels[19]).header;
        assert!(last.y >= view.y && last.y + last.h <= view.y + view.h + 0.01);

        // Room to fit everything: the scroll goes back to 0.
        accordion.layout(&text, Point::ZERO, Constraints::loose(Size::new(200.0, 5000.0)));
        assert_eq!(accordion.0.scroll.get(), 0.0);
        assert!(accordion.thumb().is_none());
    }

    #[test]
    fn min_width_holds_against_a_narrower_parent() {
        let Ok(text) = Text::load_default() else { return };
        let accordion = Accordion::new().min_width(120.0);
        accordion.add_section("A", &Label::new("a"));
        // Like a DockPanel handle dragged down to 40px.
        let tight = Constraints::tight(Size::new(40.0, 300.0));
        let size = accordion.layout(&text, Point::ZERO, tight);
        assert_eq!(size.w, 120.0);
        assert_eq!(accordion.rect().w, 120.0);
    }

    #[test]
    fn collapsing_shrinks_to_the_menu_button() {
        let Ok(text) = Text::load_default() else { return };
        let accordion = Accordion::new().collapsible(true).width(Sizing::Fixed(200.0)).min_width(150.0);
        accordion.add_section("A", &Label::new("a"));
        let loose = Constraints::loose(Size::new(400.0, 300.0));
        let open = accordion.layout(&text, Point::ZERO, loose);
        assert_eq!(open.w, 200.0);

        // Click the hamburger button.
        let button = accordion.0.menu_button.get();
        let at = Point::new(button.x + 1.0, button.y + 1.0);
        let mut actions = Vec::new();
        accordion.click(at, at, &mut actions);
        actions.into_iter().for_each(|a| a());
        assert!(accordion.is_collapsed());

        let collapsed = accordion.layout(&text, Point::ZERO, loose);
        assert!(collapsed.w < 150.0);
        accordion.toggle_collapsed();
        assert_eq!(accordion.layout(&text, Point::ZERO, loose).w, 200.0);
    }

    #[test]
    fn collapsed_without_toggle_is_a_strip_of_buttons() {
        let Ok(text) = Text::load_default() else { return };
        let accordion = Accordion::new().collapsed(true);
        let button = Button::new("Inspector");
        let clicks = std::rc::Rc::new(std::cell::Cell::new(0));
        let count = clicks.clone();
        button.on_click(move |_| count.set(count.get() + 1));
        accordion.add_button(&button);
        let size = accordion.layout(&text, Point::ZERO, Constraints::loose(Size::new(400.0, 300.0)));
        assert!(size.w < 100.0);

        // The square is at the top (no hamburger above it) and clicks the button.
        let square = accordion.section(&button).header;
        assert_eq!(square.y, accordion.inner_pad());
        click_at(&accordion, square);
        assert_eq!(clicks.get(), 1);
        assert!(accordion.is_collapsed());
    }

    fn click_at(widget: &dyn Widget, r: Rect) {
        let at = Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
        let mut actions = Vec::new();
        widget.click(at, at, &mut actions);
        actions.into_iter().for_each(|a| a());
    }

    #[test]
    fn collapsed_button_square_clicks_the_button() {
        let Ok(text) = Text::load_default() else { return };
        let accordion = Accordion::new().collapsible(true);
        let button = Button::new("home");
        let clicks = std::rc::Rc::new(std::cell::Cell::new(0));
        let c = clicks.clone();
        button.on_click(move |_| c.set(c.get() + 1));
        accordion.add_button(&button);
        accordion.set_collapsed(true);
        let loose = Constraints::loose(Size::new(400.0, 300.0));
        accordion.layout(&text, Point::ZERO, loose);

        let square = accordion.section(&button).header;
        assert_eq!(accordion.section(&button).letter(), "H");
        click_at(&accordion, square);
        assert_eq!(clicks.get(), 1);
    }

    #[test]
    fn button_icons_change_the_natural_size() {
        let Ok(text) = Text::load_default() else { return };
        let loose = Constraints::loose(Size::new(400.0, 300.0));
        let plain = Button::new("Save").layout(&text, Point::ZERO, loose);
        let left = Button::new("Save").with_icon(Icon::Sun).layout(&text, Point::ZERO, loose);
        let top = Button::new("Save")
            .with_icon(Icon::Sun)
            .icon_position(IconPosition::Top)
            .layout(&text, Point::ZERO, loose);
        assert!(left.w > plain.w && left.h == plain.h);
        assert!(top.h > plain.h && top.w == plain.w);
        let only = Button::new("").with_icon(Icon::Sun).layout(&text, Point::ZERO, loose);
        assert_eq!(only.w, only.h);
    }

    #[test]
    fn collapsed_section_square_opens_a_popup() {
        let Ok(text) = Text::load_default() else { return };
        let window = Window::new("test");
        let accordion = Accordion::new().collapsible(true);
        let content = Label::new("inside");
        accordion.add_section("General", &content);
        window.add(&accordion);
        accordion.set_collapsed(true);
        let loose = Constraints::loose(Size::new(400.0, 300.0));
        accordion.layout(&text, Point::ZERO, loose);

        click_at(&accordion, accordion.section(&content).header);
        let popup = window.popup().expect("popup opened");
        popup.layout(&text, Point::ZERO, loose);
        assert!(popup.rect().x >= accordion.rect().w);
        assert!(content.rect().x >= popup.rect().x);

        // Expanding closes it.
        accordion.set_collapsed(false);
        assert!(window.popup().is_none());
    }

    #[test]
    fn not_collapsible_by_default() {
        let accordion = Accordion::new();
        assert!(!accordion.is_collapsed());
        assert!(!accordion.0.collapsible.get());
    }

    #[test]
    fn content_inside_finds_its_window() {
        let window = Window::new("test");
        let accordion = Accordion::new();
        let notes = TextArea::new();
        accordion.add_section("Notes", &notes);
        window.add(&accordion);

        notes.focus();
        assert!(notes.has_focus());
        assert_eq!(notes.parent().count(), 1);
    }
}


