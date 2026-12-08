use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::animation::{ease_out, request_frame};
use crate::ui::container::{ChildData, Children, Container};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Cursor, DragFn, Input, Sizing, Widget, WidgetBase};

const TAB_PAD_X: f32 = 14.0;
const TAB_PAD_Y: f32 = 8.0;
/// Gap between neighbouring tab headers.
const TAB_GAP: f32 = 2.0;
/// Thickness of the accent line under the selected tab.
const UNDERLINE: f32 = 2.0;
/// Space between the content area's edge and the content.
const CONTENT_PAD: f32 = 8.0;
/// How long collapsing or opening takes.
const ANIMATION: Duration = Duration::from_millis(180);

type ChangeFn = Box<dyn FnMut(&TabPanel, usize)>;

/// A row of tab headers above a content area that shows one tab at a time.
/// Clicking a header shows its content. The first tab added is selected.
///
/// ```ignore
/// let tabs = TabPanel::new();
/// tabs.add_tab("General", &general_settings);
/// tabs.add_tab("Advanced", &advanced_settings);
/// ```
///
/// Content can be any widget; use a `Stack` to put several in one tab.
/// Width and height: `Sizing::Fill` (all offered, the default),
/// `Sizing::Fixed(px)`, or `Sizing::Fit` (as wide as the header row or the
/// content, as tall as the content).
///
/// The content area sits on the theme's `surface` color; change it with
/// `.background(color)`. Plain `add` makes a tab titled "Tab N".
///
/// With `.collapsible(true)`, clicking the selected tab collapses the panel
/// to just its header row, and clicking any tab opens it again. While
/// collapsed it is only as tall as the headers, even if a parent (such as a
/// `DockPanel` with a size set) asks for more. Collapsing and opening are
/// animated; turn that off with `.animated(false)`.
///
/// `on_change` runs whenever another tab gets selected, e.g. to keep two
/// tab panels showing the same tab:
///
/// ```ignore
/// let other = other_tabs.clone();
/// tabs.on_change(move |_, index| other.select_index(index));
/// ```
///
/// Cloning gives another handle to the same tab panel, not a copy.
#[derive(Clone)]
pub struct TabPanel(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    /// The tabs' contents, in order.
    children: Children,
    /// Title and header rect, per content widget.
    tabs: ChildData<Tab>,
    /// Index of the shown tab.
    selected: Cell<usize>,
    width: Cell<Sizing>,
    height: Cell<Sizing>,
    /// `None`: the theme's surface color.
    background: Cell<Option<Color>>,
    collapsible: Cell<bool>,
    /// Where the panel is heading: collapsed or open.
    collapsed: Cell<bool>,
    animated: Cell<bool>,
    /// A collapse/open animation in progress: when it started, and how open
    /// the panel was then (0 = collapsed, 1 = open).
    animation: Cell<Option<(Instant, f32)>>,
    on_change: RefCell<Option<ChangeFn>>,
}

#[derive(Clone, Default)]
struct Tab {
    title: String,
    /// Where the header was drawn in the last layout.
    header: Rect,
}

impl Default for TabPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl TabPanel {
    pub fn new() -> Self {
        TabPanel(Rc::new(Inner {
            base: WidgetBase::default(),
            children: Children::default(),
            tabs: ChildData::default(),
            selected: Cell::new(0),
            width: Cell::new(Sizing::Fill),
            height: Cell::new(Sizing::Fill),
            background: Cell::new(None),
            collapsible: Cell::new(false),
            collapsed: Cell::new(false),
            animated: Cell::new(true),
            animation: Cell::new(None),
            on_change: RefCell::new(None),
        }))
    }

    /// How wide the tab panel is (default `Sizing::Fill`).
    pub fn width(self, sizing: Sizing) -> Self {
        self.0.width.set(sizing);
        self
    }

    /// How tall the tab panel is (default `Sizing::Fill`).
    pub fn height(self, sizing: Sizing) -> Self {
        self.0.height.set(sizing);
        self
    }

    /// Color of the selected tab and the content area (default: the theme's `surface`).
    pub fn background(self, color: Color) -> Self {
        self.0.background.set(Some(color));
        self
    }

    /// Let clicking the selected tab collapse the panel to its headers
    /// (default false).
    pub fn collapsible(self, collapsible: bool) -> Self {
        self.0.collapsible.set(collapsible);
        self
    }

    /// Animate collapsing and opening (default true).
    pub fn animated(self, animated: bool) -> Self {
        self.0.animated.set(animated);
        self
    }

    /// Whether the panel is collapsed (or on its way there).
    pub fn is_collapsed(&self) -> bool {
        self.0.collapsed.get()
    }

    /// Collapse to the header row (`true`) or open again (`false`).
    pub fn set_collapsed(&self, collapsed: bool) {
        if collapsed == self.is_collapsed() {
            return;
        }
        // Start from wherever a running animation has got to.
        let from = self.open_amount();
        self.0.collapsed.set(collapsed);
        if self.0.animated.get() {
            self.0.animation.set(Some((Instant::now(), from)));
        }
    }

    /// How open the panel is right now: 0 = collapsed, 1 = open, in between
    /// while animating (and then asks for another frame).
    fn open_amount(&self) -> f32 {
        let target = if self.is_collapsed() { 0.0 } else { 1.0 };
        let Some((start, from)) = self.0.animation.get() else {
            return target;
        };
        let t = start.elapsed().as_secs_f32() / ANIMATION.as_secs_f32();
        if t >= 1.0 {
            self.0.animation.set(None);
            return target;
        }
        request_frame();
        from + (target - from) * ease_out(t)
    }

    /// What clicking the header at `index` does: collapse/expand when it is
    /// the selected tab of a collapsible panel, otherwise select it (and open).
    fn header_clicked(&self, index: usize) {
        if self.0.collapsible.get() && self.selected_index() == Some(index) {
            self.set_collapsed(!self.is_collapsed());
        } else {
            self.select_index(index);
            self.set_collapsed(false);
        }
    }

    /// Add a tab with a header reading `title`, showing `content` when selected.
    pub fn add_tab(&self, title: impl Into<String>, content: &dyn Widget) {
        self.0.children.add(content);
        let tab = Tab {
            title: title.into(),
            ..Tab::default()
        };
        self.0.tabs.set(content, tab);
    }

    /// Show the tab holding `content`. Does nothing if it is not a tab here.
    pub fn select(&self, content: &dyn Widget) {
        if let Some(index) = self.index_of(content) {
            self.select_index(index);
        }
    }

    /// Show the tab at `index` (0 = first). Out-of-range indices are ignored.
    /// Calls `on_change` if the selection actually changes.
    pub fn select_index(&self, index: usize) {
        if index < self.count() && index != self.0.selected.get() {
            self.0.selected.set(index);
            self.fire();
        }
    }

    /// Run `f` with the new index whenever another tab gets selected, by a
    /// click or by `select`/`select_index`. Replaces any earlier handler.
    pub fn on_change(&self, f: impl FnMut(&TabPanel, usize) + 'static) {
        *self.0.on_change.borrow_mut() = Some(Box::new(f));
    }

    fn fire(&self) {
        // Take the handler out while it runs, so it may call `on_change` itself.
        let Some(mut f) = self.0.on_change.borrow_mut().take() else {
            return;
        };
        f(self, self.0.selected.get());
        let mut slot = self.0.on_change.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }

    /// Index of the shown tab, if there are any tabs.
    pub fn selected_index(&self) -> Option<usize> {
        let index = self.0.selected.get();
        (index < self.count()).then_some(index)
    }

    pub fn is_selected(&self, content: &dyn Widget) -> bool {
        self.index_of(content).is_some() && self.index_of(content) == self.selected_index()
    }

    fn index_of(&self, content: &dyn Widget) -> Option<usize> {
        let target: *const WidgetBase = content.base();
        let (mut i, mut found) = (0, None);
        self.0.children.for_each(|child| {
            if found.is_none() && std::ptr::eq(child.base(), target) {
                found = Some(i);
            }
            i += 1;
        });
        found
    }

    fn tab(&self, content: &dyn Widget) -> Tab {
        self.0.tabs.get(content).unwrap_or_default()
    }

    /// Run `f` on the shown tab's content, if any (none while fully collapsed).
    fn with_selected<R>(&self, f: impl FnOnce(&dyn Widget) -> R) -> Option<R> {
        if self.open_amount() == 0.0 {
            return None;
        }
        let selected = self.0.selected.get();
        let (mut i, mut f, mut out) = (0, Some(f), None);
        self.0.children.for_each(|child| {
            if i == selected {
                out = f.take().map(|f| f(child));
            }
            i += 1;
        });
        out
    }
}

impl Widget for TabPanel {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        self.0.tabs.forget_removed(&self.0.children);
        let header_height = text.line_height(theme::current().font_size) + 2.0 * TAB_PAD_Y + UNDERLINE;

        // Header row, left to right.
        let mut x = 0.0;
        self.0.children.for_each(|content| {
            let mut tab = self.tab(content);
            let w = text.measure(&tab.title, theme::current().font_size).w + 2.0 * TAB_PAD_X;
            tab.header = Rect::new(
                Point::new(origin.x + x, origin.y),
                Size::new(w, header_height),
            );
            x += w + TAB_GAP;
            self.0.tabs.set(content, tab);
        });
        let headers_width = (x - TAB_GAP).max(0.0);

        // Content area below the headers; content sits inset within it.
        let p = CONTENT_PAD;
        let max_w = match self.0.width.get() {
            Sizing::Fill => constraints.max.w,
            Sizing::Fixed(v) => v.min(constraints.max.w),
            Sizing::Fit => constraints.max.w,
        };
        let fill_w = !matches!(self.0.width.get(), Sizing::Fit);
        let inner_max = Size::new(
            (max_w - 2.0 * p).max(0.0),
            (constraints.max.h - header_height - 2.0 * p).max(0.0),
        );
        let content_constraints = Constraints {
            min: Size::new(if fill_w { inner_max.w } else { 0.0 }, 0.0),
            max: inner_max,
        };
        let at = Point::new(origin.x + p, origin.y + header_height + p);
        let content = self
            .with_selected(|child| child.layout(text, at, content_constraints))
            .unwrap_or_default();

        let width = match self.0.width.get() {
            Sizing::Fit => headers_width.max(content.w + 2.0 * p),
            _ => max_w,
        };
        let height = match self.0.height.get() {
            Sizing::Fit => header_height + content.h + 2.0 * p,
            Sizing::Fill => constraints.max.h,
            Sizing::Fixed(v) => v,
        };
        let mut size = constraints.constrain(Size::new(width, height));
        let open = self.open_amount();
        if open < 1.0 {
            // Collapsed (or on the way): the content area shrinks to nothing,
            // whatever height the parent asked for.
            size.h = header_height + (size.h - header_height).max(0.0) * open;
        }
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let rect = self.rect();
        let bg = self.0.background.get().unwrap_or(theme::current().surface);
        let selected = self.selected_index();

        let open = self.open_amount();
        let collapsed = open == 0.0;
        // The accent line shows only when fully open: it goes as soon as
        // collapsing starts, and comes back once opening has finished.
        let fully_open = open == 1.0;
        let mut header_height = 0.0f32;
        let mut i = 0;
        self.0.children.for_each(|content| {
            let header = self.tab(content).header;
            header_height = header.h;
            // Collapsed: no tab looks attached to the (hidden) content area.
            let is_selected = selected == Some(i) && !collapsed;
            let hover = input.mouse.is_some_and(|p| header.contains(p));
            let fill = match (is_selected, hover) {
                (true, _) => bg,
                (false, true) => theme::current().hover,
                (false, false) => theme::current().border,
            };
            canvas.fill_rounded_rect(header, theme::current().radius, fill);
            if !collapsed {
                // Square off the bottom corners so the tab joins the content area.
                let bottom = Rect::new(
                    Point::new(header.x, header.y + header.h - theme::current().radius),
                    Size::new(header.w, theme::current().radius),
                );
                canvas.fill_rect(bottom, fill);
            }
            if is_selected && fully_open {
                let line = Rect::new(
                    Point::new(header.x, header.y + header.h - UNDERLINE),
                    Size::new(header.w, UNDERLINE),
                );
                canvas.fill_rect(line, theme::current().accent);
            }

            let color = if selected == Some(i) {
                theme::current().text
            } else {
                theme::current().text_dim
            };
            let at = Point::new(header.x + TAB_PAD_X, header.y + TAB_PAD_Y);
            canvas.draw_text(&self.tab(content).title, at, theme::current().font_size, color);
            i += 1;
        });

        if collapsed {
            return;
        }
        let area = Rect::new(
            Point::new(rect.x, rect.y + header_height),
            Size::new(rect.w, (rect.h - header_height).max(0.0)),
        );
        canvas.fill_rounded_rect(area, theme::current().radius, bg);
        // Re-square the top-left corner under the first tab.
        if header_height > 0.0 {
            let corner = Rect::new(area.origin(), Size::new(theme::current().radius, theme::current().radius));
            canvas.fill_rect(corner, bg);
        }

        // Clip so content doesn't spill out while the area is animating.
        canvas.with_clip(area, |canvas| {
            self.with_selected(|child| crate::ui::widget::paint_with_badge(child, canvas, input));
        });
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let mut i = 0;
        let mut hit = false;
        self.0.children.for_each(|content| {
            let header = self.tab(content).header;
            if header.contains(press) && header.contains(release) {
                let tabs = self.clone();
                let index = i;
                out.push(Box::new(move || tabs.header_clicked(index)));
                hit = true;
            }
            i += 1;
        });
        if !hit {
            self.with_selected(|child| child.click(press, release, out));
        }
    }

    fn drag_start(&self, at: Point) -> Option<DragFn> {
        self.with_selected(|child| child.drag_start(at)).flatten()
    }

    fn cursor_at(&self, at: Point) -> Option<Cursor> {
        self.with_selected(|child| child.cursor_at(at)).flatten()
    }

    /// Collapsed, there is nothing to resize.
    fn resizable(&self) -> bool {
        !self.is_collapsed()
    }

    fn as_container(&self) -> Option<&dyn Container> {
        Some(self)
    }
}

impl Container for TabPanel {
    fn children(&self) -> &Children {
        &self.0.children
    }

    /// Adds a tab titled "Tab N". Prefer `add_tab`.
    fn add(&self, widget: &dyn Widget) {
        self.add_tab(format!("Tab {}", self.count() + 1), widget);
    }

    fn clear(&self) {
        self.0.children.clear();
        self.0.selected.set(0);
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;

    #[test]
    fn first_tab_is_selected_and_select_switches() {
        let tabs = TabPanel::new();
        assert_eq!(tabs.selected_index(), None);
        let (a, b) = (Label::new("a"), Label::new("b"));
        tabs.add_tab("A", &a);
        tabs.add_tab("B", &b);
        assert!(tabs.is_selected(&a) && !tabs.is_selected(&b));

        tabs.select(&b);
        assert_eq!(tabs.selected_index(), Some(1));
        assert!(tabs.is_selected(&b));

        // Not a tab here: ignored.
        tabs.select(&Label::new("stray"));
        tabs.select_index(5);
        assert!(tabs.is_selected(&b));
    }

    #[test]
    fn clear_resets_selection() {
        let tabs = TabPanel::new();
        tabs.add(&Label::new("a"));
        tabs.add(&Label::new("b"));
        tabs.select_index(1);
        tabs.clear();
        assert_eq!(tabs.selected_index(), None);
        let c = Label::new("c");
        tabs.add(&c);
        assert!(tabs.is_selected(&c));
    }

    #[test]
    fn collapsible_panel_toggles_on_selected_tab() {
        let tabs = TabPanel::new().collapsible(true);
        tabs.add_tab("A", &Label::new("a"));
        tabs.add_tab("B", &Label::new("b"));

        tabs.header_clicked(0); // selected tab: collapse
        assert!(tabs.is_collapsed());
        tabs.header_clicked(0); // again: open
        assert!(!tabs.is_collapsed());

        tabs.header_clicked(0);
        tabs.header_clicked(1); // another tab: select it and open
        assert!(!tabs.is_collapsed());
        assert_eq!(tabs.selected_index(), Some(1));

        // Not collapsible: clicking the selected tab does nothing.
        let plain = TabPanel::new();
        plain.add_tab("A", &Label::new("a"));
        plain.header_clicked(0);
        assert!(!plain.is_collapsed());
    }

    #[test]
    fn collapsed_panel_is_only_as_tall_as_its_headers() {
        let Ok(text) = Text::load_default() else { return };
        let tabs = TabPanel::new().collapsible(true).animated(false);
        tabs.add_tab("A", &Panel::new());
        // Like a DockPanel forcing 120px.
        let tight = Constraints::tight(Size::new(300.0, 120.0));
        assert_eq!(tabs.layout(&text, Point::ZERO, tight).h, 120.0);

        tabs.set_collapsed(true);
        let collapsed = tabs.layout(&text, Point::ZERO, tight).h;
        assert!(collapsed > 0.0 && collapsed < 60.0);
    }

    #[test]
    fn collapsing_animates_from_open_to_headers() {
        let Ok(text) = Text::load_default() else { return };
        let tabs = TabPanel::new().collapsible(true);
        tabs.add_tab("A", &Panel::new());
        let tight = Constraints::tight(Size::new(300.0, 120.0));

        tabs.set_collapsed(true);
        // Right after the click it's still (almost) fully open...
        let start = tabs.layout(&text, Point::ZERO, tight).h;
        assert!(start > 100.0);
        // ...and once the animation has run, it's down to the headers.
        std::thread::sleep(super::ANIMATION + std::time::Duration::from_millis(20));
        let end = tabs.layout(&text, Point::ZERO, tight).h;
        assert!(end < 60.0);
    }

    #[test]
    fn content_inside_finds_its_window() {
        let window = Window::new("test");
        let tabs = TabPanel::new();
        let notes = TextArea::new();
        tabs.add_tab("Notes", &notes);
        window.add(&tabs);

        notes.focus();
        assert!(notes.has_focus());
    }
}
