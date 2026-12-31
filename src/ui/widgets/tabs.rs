use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessAction, AccessNode, AccessRole};
use crate::ui::animation::FrameClock;
use crate::ui::animation::{ease_out, request_frame};
use crate::ui::container::{ChildData, Children, Container};
use crate::ui::finger;
use crate::ui::icons::{self, Icon};
use crate::ui::modifiers;
use crate::ui::theme;
use crate::ui::widget::{self, Action, Constraints, Cursor, DragFn, Input, Key, Sizing, Widget, WidgetBase};
use crate::ui::widgets::{Axis, Badge, Menu, MenuItem};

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
/// Size of a tab's icon.
const ICON: f32 = 14.0;
/// Space between a tab's icon, title, badge and close button.
const ITEM_GAP: f32 = 6.0;
/// Size of a tab's close button.
const CLOSE: f32 = 14.0;
/// Length of the add, scroll and overflow-menu buttons along the strip.
const CTRL: f32 = 28.0;
/// How far the pointer must move after pressing a tab before it is
/// dragged, so a shaky click is still a click.
const DRAG_THRESHOLD: f32 = 4.0;
/// Space around a pill inside its header.
const PILL_INSET: f32 = 2.0;
/// Gap between a pill strip and the content area.
const PILL_GAP: f32 = 4.0;

/// Which edge of a `TabPanel` the tab headers sit on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabPosition {
    /// A row above the content (the default).
    #[default]
    Top,
    /// A row below the content.
    Bottom,
    /// A column left of the content, as wide as the widest header.
    Left,
    /// A column right of the content.
    Right,
}

/// How a `TabPanel`'s headers look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabStyle {
    /// Filled tabs; the selected one joins the content area and has an
    /// accent line (the default).
    #[default]
    Boxed,
    /// Plain titles on a thin line; the selected one is underlined.
    Underline,
    /// Rounded pills; the selected one is filled with the accent color.
    Pill,
}

type ChangeFn = Box<dyn FnMut(&TabPanel, usize)>;
type CloseFn = Box<dyn FnMut(&TabPanel, &dyn Widget) -> bool>;
type AddFn = Box<dyn FnMut(&TabPanel)>;
type ReorderFn = Box<dyn FnMut(&TabPanel, usize, usize)>;

/// Take a handler out of its slot while it runs (so it may replace itself
/// or touch the panel), then put it back unless it was replaced.
fn call<T: ?Sized, R>(slot: &RefCell<Option<Box<T>>>, f: impl FnOnce(&mut Box<T>) -> R) -> Option<R> {
    let mut handler = slot.borrow_mut().take()?;
    let out = f(&mut handler);
    let mut slot = slot.borrow_mut();
    if slot.is_none() {
        *slot = Some(handler);
    }
    Some(out)
}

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
/// The headers can sit on any edge (`.position(TabPosition::Left)`) and come
/// in three looks (`.style(TabStyle::Pill)`). Each tab can have an icon, a
/// badge (e.g. an unread count), a close button and be disabled:
///
/// ```ignore
/// tabs.set_icon(&inbox, Some(Icon::Bell));
/// tabs.set_badge(&inbox, Some(Badge::count(3)));
/// tabs.set_enabled(&archive, false);
/// ```
///
/// With `.closable(true)` every tab gets a close button (`set_closable`
/// changes one tab); `on_close` may keep a tab open. `on_add` shows a "+"
/// button after the tabs. `.reorderable(true)` lets the user drag tabs
/// into another order. When the tabs don't fit, the strip scrolls (mouse
/// wheel or the arrow buttons) and a menu button lists every tab.
///
/// Once clicked (or reached with Tab) the panel takes keys: Left/Right
/// (Up/Down) and Ctrl+Tab / Ctrl+Shift+Tab switch tabs, Home/End go to the
/// first/last, Delete closes a closable tab. Disabled tabs are skipped.
/// Turn this off with `.keyboard(false)`.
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
/// Hidden content (`set_visible(false)`) hides its tab too. Indices count
/// only the tabs shown.
///
/// Cloning gives another handle to the same tab panel, not a copy.
#[derive(Clone)]
pub struct TabPanel(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    /// The tabs' contents, in order.
    children: Children,
    /// Title, header rect and extras, per content widget.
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
    position: Cell<TabPosition>,
    style: Cell<TabStyle>,
    /// Share the strip's length equally between the tabs.
    stretch: Cell<bool>,
    /// Whether tabs get a close button unless set per tab.
    closable: Cell<bool>,
    keyboard: Cell<bool>,
    reorderable: Cell<bool>,
    /// Where the headers go, and the part of it they show in (less the
    /// scroll and menu buttons), from the last layout.
    strip: Cell<Rect>,
    view: Cell<Rect>,
    /// How far the headers are scrolled along the strip, and how far they can be.
    scroll: Cell<f32>,
    max_scroll: Cell<f32>,
    /// Scroll the selected tab into view on the next layout.
    reveal: Cell<bool>,
    controls: Cell<Controls>,
    dragging: RefCell<Option<Dragging>>,
    on_change: RefCell<Option<ChangeFn>>,
    on_close: RefCell<Option<CloseFn>>,
    on_add: RefCell<Option<AddFn>>,
    on_reorder: RefCell<Option<ReorderFn>>,
}

#[derive(Clone, Default)]
struct Tab {
    title: String,
    /// Where the header was drawn in the last layout.
    header: Rect,
    /// Where its close button was; empty if it has none.
    close: Rect,
    icon: Option<Icon>,
    badge: Option<Badge>,
    disabled: bool,
    /// `None`: as the panel's `closable` says.
    closable: Option<bool>,
}

/// The buttons at the end of the strip, from the last layout.
#[derive(Clone, Copy, Default)]
struct Controls {
    back: Option<Rect>,
    forward: Option<Rect>,
    menu: Option<Rect>,
    add: Option<Rect>,
}

/// A tab being dragged to a new place.
struct Dragging {
    content: Box<dyn Widget>,
    /// Its index when the drag started.
    from: usize,
    press: Point,
    /// Where along the strip the pointer is, and where it grabbed the header.
    at: f32,
    grab: f32,
    moved: bool,
}

/// Where the parts of a header go.
struct Parts {
    icon: Rect,
    title: Point,
    badge: Point,
    close: Option<Rect>,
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
            position: Cell::new(TabPosition::Top),
            style: Cell::new(TabStyle::Boxed),
            stretch: Cell::new(false),
            closable: Cell::new(false),
            keyboard: Cell::new(true),
            reorderable: Cell::new(false),
            strip: Cell::new(Rect::default()),
            view: Cell::new(Rect::default()),
            scroll: Cell::new(0.0),
            max_scroll: Cell::new(0.0),
            reveal: Cell::new(false),
            controls: Cell::new(Controls::default()),
            dragging: RefCell::new(None),
            on_change: RefCell::new(None),
            on_close: RefCell::new(None),
            on_add: RefCell::new(None),
            on_reorder: RefCell::new(None),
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

    /// Which edge the headers sit on (default `TabPosition::Top`).
    pub fn position(self, position: TabPosition) -> Self {
        self.set_position(position);
        self
    }

    pub fn set_position(&self, position: TabPosition) {
        self.0.position.set(position);
        self.0.scroll.set(0.0);
    }

    pub fn tab_position(&self) -> TabPosition {
        self.0.position.get()
    }

    /// How the headers look (default `TabStyle::Boxed`).
    pub fn style(self, style: TabStyle) -> Self {
        self.set_style(style);
        self
    }

    pub fn set_style(&self, style: TabStyle) {
        self.0.style.set(style);
    }

    pub fn tab_style(&self) -> TabStyle {
        self.0.style.get()
    }

    /// Share a top or bottom row equally between the tabs, like a segmented
    /// control (default false). Tabs never get narrower than their titles.
    pub fn stretch_tabs(self, stretch: bool) -> Self {
        self.0.stretch.set(stretch);
        self
    }

    /// Give every tab a close button (default false). `set_closable`
    /// changes single tabs.
    pub fn closable(self, closable: bool) -> Self {
        self.0.closable.set(closable);
        self
    }

    /// Take keys once clicked or reached with Tab (default true): arrows
    /// and Ctrl+Tab switch tabs, Home/End jump, Delete closes.
    pub fn keyboard(self, keyboard: bool) -> Self {
        self.0.keyboard.set(keyboard);
        self
    }

    /// Let the user drag tabs into another order (default false).
    pub fn reorderable(self, reorderable: bool) -> Self {
        self.0.reorderable.set(reorderable);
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
            self.0.animation.set(Some((crate::ui::animation::now(), from)));
        }
    }

    /// How open the panel is right now: 0 = collapsed, 1 = open, in between
    /// while animating (and then asks for another frame).
    fn open_amount(&self) -> f32 {
        let target = if self.is_collapsed() { 0.0 } else { 1.0 };
        let Some((start, from)) = self.0.animation.get() else {
            return target;
        };
        let t = start.frame_elapsed().as_secs_f32() / ANIMATION.as_secs_f32();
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
        let tab = Tab { title: title.into(), ..Tab::default() };
        self.0.tabs.set(content, tab);
    }

    /// Add a tab at `index` (0 = first; past the end adds it last). The
    /// selected tab stays selected.
    pub fn insert_tab(&self, index: usize, title: impl Into<String>, content: &dyn Widget) {
        let selected = self.selected_content();
        let contents = self.contents();
        let at =
            contents.get(index).and_then(|c| self.0.children.index_of(c.as_ref())).unwrap_or(self.0.children.count());
        self.0.children.insert(at, content);
        self.0.tabs.set(content, Tab { title: title.into(), ..Tab::default() });
        if let Some(i) = selected.and_then(|s| self.index_of(s.as_ref())) {
            self.0.selected.set(i);
        }
    }

    /// The header text of the tab holding `content`.
    pub fn title(&self, content: &dyn Widget) -> String {
        self.tab(content).title
    }

    pub fn set_title(&self, content: &dyn Widget, title: impl Into<String>) {
        self.update(content, |tab| tab.title = title.into());
    }

    /// Show `icon` before the tab's title.
    pub fn set_icon(&self, content: &dyn Widget, icon: Option<Icon>) {
        self.update(content, |tab| tab.icon = icon);
    }

    /// Show `badge` after the tab's title, e.g. `Badge::count(3)`. Keep a
    /// handle to update it; a count of 0 hides it.
    pub fn set_badge(&self, content: &dyn Widget, badge: Option<Badge>) {
        self.update(content, |tab| tab.badge = badge);
    }

    /// A disabled tab is greyed out and can't be picked by click or key
    /// (`select` still shows it).
    pub fn set_enabled(&self, content: &dyn Widget, enabled: bool) {
        self.update(content, |tab| tab.disabled = !enabled);
    }

    pub fn is_enabled(&self, content: &dyn Widget) -> bool {
        !self.tab(content).disabled
    }

    /// Give this tab a close button or take it away, whatever `closable` says.
    pub fn set_closable(&self, content: &dyn Widget, closable: bool) {
        self.update(content, |tab| tab.closable = Some(closable));
    }

    fn update(&self, content: &dyn Widget, f: impl FnOnce(&mut Tab)) {
        if self.0.children.index_of(content).is_none() {
            return;
        }
        let mut tab = self.tab(content);
        f(&mut tab);
        self.0.tabs.set(content, tab);
    }

    fn is_closable(&self, tab: &Tab) -> bool {
        tab.closable.unwrap_or(self.0.closable.get())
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
        if index < self.tab_count() && index != self.0.selected.get() {
            self.0.selected.set(index);
            self.0.reveal.set(true);
            self.fire();
        }
    }

    /// Run `f` with the new index whenever another tab gets selected, by a
    /// click or by `select`/`select_index`. Replaces any earlier handler.
    pub fn on_change(&self, f: impl FnMut(&TabPanel, usize) + 'static) {
        *self.0.on_change.borrow_mut() = Some(Box::new(f));
    }

    /// Run `f` when a tab's close button is clicked (or Delete pressed), with
    /// its content, before it closes. Return false to keep it, e.g. to ask
    /// about unsaved changes first.
    pub fn on_close(&self, f: impl FnMut(&TabPanel, &dyn Widget) -> bool + 'static) {
        *self.0.on_close.borrow_mut() = Some(Box::new(f));
    }

    /// Show a "+" button after the tabs that runs `f`. If `f` adds tabs,
    /// the last one gets selected.
    pub fn on_add(&self, f: impl FnMut(&TabPanel) + 'static) {
        *self.0.on_add.borrow_mut() = Some(Box::new(f));
    }

    /// Run `f` with the old and new index after the user drags a tab to
    /// another place (see `reorderable`).
    pub fn on_reorder(&self, f: impl FnMut(&TabPanel, usize, usize) + 'static) {
        *self.0.on_reorder.borrow_mut() = Some(Box::new(f));
    }

    fn fire(&self) {
        let index = self.0.selected.get();
        call(&self.0.on_change, |f| f(self, index));
    }

    /// Close the tab holding `content` as its close button would: ask
    /// `on_close`, then remove it. Returns whether it was closed.
    pub fn close_tab(&self, content: &dyn Widget) -> bool {
        if self.index_of(content).is_none() {
            return false;
        }
        if call(&self.0.on_close, |f| f(self, content)) == Some(false) {
            return false;
        }
        self.remove_tab(content);
        true
    }

    /// Take the tab holding `content` out, without asking `on_close`. If it
    /// was selected, the next tab (or the previous, if it was last) is.
    pub fn remove_tab(&self, content: &dyn Widget) -> bool {
        let Some(index) = self.index_of(content) else {
            return false;
        };
        let before = self.selected_content();
        let selected = self.0.selected.get();
        self.0.children.remove(content);
        let n = self.tab_count();
        let new = if index < selected { selected - 1 } else { selected };
        self.0.selected.set(new.min(n.saturating_sub(1)));
        let after = self.selected_content();
        let same = match (&before, &after) {
            (Some(a), Some(b)) => std::ptr::eq(a.base(), b.base()),
            _ => before.is_none() && after.is_none(),
        };
        if !same && after.is_some() {
            self.0.reveal.set(true);
            self.fire();
        }
        true
    }

    /// Move the tab at `from` to `to` (indices of shown tabs). The selected
    /// tab stays selected. Does not call `on_reorder`.
    pub fn move_tab(&self, from: usize, to: usize) {
        let contents = self.contents();
        if from >= contents.len() || to >= contents.len() || from == to {
            return;
        }
        let selected = self.selected_content();
        let item = contents[from].as_ref();
        self.0.children.remove(item);
        let anchor = self.0.children.index_of(contents[to].as_ref()).unwrap_or(0);
        self.0.children.insert(if to > from { anchor + 1 } else { anchor }, item);
        if let Some(i) = selected.and_then(|s| self.index_of(s.as_ref())) {
            self.0.selected.set(i);
        }
    }

    /// Index of the shown tab, if there are any tabs.
    pub fn selected_index(&self) -> Option<usize> {
        let index = self.0.selected.get();
        (index < self.tab_count()).then_some(index)
    }

    pub fn is_selected(&self, content: &dyn Widget) -> bool {
        self.index_of(content).is_some() && self.index_of(content) == self.selected_index()
    }

    /// Number of tabs shown (hidden content not counted).
    pub fn tab_count(&self) -> usize {
        self.0.children.visible_count()
    }

    /// Where the tab holding `content` is among the shown tabs.
    pub fn index_of(&self, content: &dyn Widget) -> Option<usize> {
        let target: *const WidgetBase = content.base();
        self.contents().iter().position(|c| std::ptr::eq(c.base(), target))
    }

    /// A handle to the content of the tab at `index` (among shown tabs).
    pub fn content_at(&self, index: usize) -> Option<Box<dyn Widget>> {
        self.contents().into_iter().nth(index)
    }

    /// Handles to the shown tabs' contents, in order.
    fn contents(&self) -> Vec<Box<dyn Widget>> {
        let mut out = Vec::new();
        self.0.children.for_each(|c| out.push(c.clone_box()));
        out
    }

    fn selected_content(&self) -> Option<Box<dyn Widget>> {
        self.contents().into_iter().nth(self.0.selected.get())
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

    /// Select the next enabled tab `step` places on (negative: back),
    /// wrapping around.
    fn step(&self, step: isize) {
        let contents = self.contents();
        let n = contents.len() as isize;
        if n == 0 {
            return;
        }
        let mut i = self.0.selected.get().min(n as usize - 1) as isize;
        for _ in 0..n {
            i = (i + step).rem_euclid(n);
            if !self.tab(contents[i as usize].as_ref()).disabled {
                self.select_index(i as usize);
                return;
            }
        }
    }

    /// Select the first (or, from the end, last) enabled tab.
    fn select_edge(&self, last: bool) {
        let contents = self.contents();
        let mut order: Vec<usize> = (0..contents.len()).collect();
        if last {
            order.reverse();
        }
        if let Some(i) = order.into_iter().find(|&i| !self.tab(contents[i].as_ref()).disabled) {
            self.select_index(i);
        }
    }

    /// The "+" button was clicked.
    fn add_clicked(&self) {
        let before = self.tab_count();
        call(&self.0.on_add, |f| f(self));
        let after = self.tab_count();
        if after > before {
            self.select_index(after - 1);
            self.set_collapsed(false);
        }
    }

    /// Scroll the headers by `by` px along the strip.
    fn scroll_by(&self, by: f32) {
        let s = (self.0.scroll.get() + by).clamp(0.0, self.0.max_scroll.get());
        self.0.scroll.set(s);
    }

    /// List every tab in a menu below (or beside) `at`.
    fn open_menu(&self, at: Rect) {
        let Some(window) = self.find_window() else {
            return;
        };
        let menu = Menu::new();
        let selected = self.selected_index();
        for (i, content) in self.contents().iter().enumerate() {
            let tab = self.tab(content.as_ref());
            let tabs = self.clone();
            let mut item = MenuItem::new(tab.title).enabled(!tab.disabled).on_click(move || {
                tabs.select_index(i);
                tabs.set_collapsed(false);
            });
            if selected == Some(i) {
                item = item.icon(Icon::Check);
            } else if let Some(icon) = tab.icon {
                item = item.icon(icon);
            }
            menu.add_item(item);
        }
        menu.open_at(&window, Point::new(at.x, at.y + at.h));
    }
}

/// Geometry along the strip.
impl TabPanel {
    fn is_vertical(&self) -> bool {
        matches!(self.0.position.get(), TabPosition::Left | TabPosition::Right)
    }

    /// Thickness of the accent band along a header's inner edge.
    fn band(&self) -> f32 {
        if self.0.style.get() == TabStyle::Pill {
            0.0
        } else {
            UNDERLINE
        }
    }

    /// The coordinate of `p` along the strip.
    fn main(&self, p: Point) -> f32 {
        if self.is_vertical() {
            p.y
        } else {
            p.x
        }
    }

    /// Start and length of `r` along the strip.
    fn span(&self, r: Rect) -> (f32, f32) {
        if self.is_vertical() {
            (r.y, r.h)
        } else {
            (r.x, r.w)
        }
    }

    /// The piece of `strip` from `start` (along it) that is `len` long.
    fn along(&self, strip: Rect, start: f32, len: f32) -> Rect {
        if self.is_vertical() {
            Rect::new(Point::new(strip.x, strip.y + start), Size::new(strip.w, len))
        } else {
            Rect::new(Point::new(strip.x + start, strip.y), Size::new(len, strip.h))
        }
    }

    /// The `thickness` wide band of `r` on the side facing the content.
    fn edge(&self, r: Rect, thickness: f32) -> Rect {
        let th = thickness.min(r.w).min(r.h);
        match self.0.position.get() {
            TabPosition::Top => Rect::new(Point::new(r.x, r.y + r.h - th), Size::new(r.w, th)),
            TabPosition::Bottom => Rect::new(r.origin(), Size::new(r.w, th)),
            TabPosition::Left => Rect::new(Point::new(r.x + r.w - th, r.y), Size::new(th, r.h)),
            TabPosition::Right => Rect::new(r.origin(), Size::new(th, r.h)),
        }
    }

    /// A header less its accent band: where its icon, title and buttons go.
    fn body(&self, header: Rect) -> Rect {
        let b = self.band();
        match self.0.position.get() {
            TabPosition::Top => Rect::new(header.origin(), Size::new(header.w, header.h - b)),
            TabPosition::Bottom => Rect::new(Point::new(header.x, header.y + b), Size::new(header.w, header.h - b)),
            TabPosition::Left => Rect::new(header.origin(), Size::new(header.w - b, header.h)),
            TabPosition::Right => Rect::new(Point::new(header.x + b, header.y), Size::new(header.w - b, header.h)),
        }
    }

    fn badge_size(text: &Text, badge: &Badge) -> Size {
        badge.layout(text, Point::ZERO, Constraints::loose(Size::new(f32::INFINITY, f32::INFINITY)))
    }

    /// How wide a header wants to be for its contents.
    fn natural_width(&self, text: &Text, tab: &Tab) -> f32 {
        let mut w = 2.0 * TAB_PAD_X + text.measure(&tab.title, theme::current().font_size).w;
        if tab.icon.is_some() {
            w += ICON + ITEM_GAP;
        }
        if let Some(badge) = &tab.badge {
            let size = Self::badge_size(text, badge);
            if size.w > 0.0 {
                w += ITEM_GAP + size.w;
            }
        }
        if self.is_closable(tab) {
            w += ITEM_GAP + CLOSE;
        }
        w
    }

    /// Where the icon, title, badge and close button of `tab` go in `header`.
    fn parts(&self, text: &Text, tab: &Tab, header: Rect) -> Parts {
        let font = theme::current().font_size;
        let body = self.body(header);
        let natural = self.natural_width(text, tab);
        // Stretched tabs center their contents; side tabs start them at the left.
        let lead = if self.is_vertical() { 0.0 } else { ((body.w - natural) / 2.0).max(0.0) };
        let cy = body.y + body.h / 2.0;
        let mut x = body.x + lead + TAB_PAD_X;
        let icon = Rect::new(Point::new(x, cy - ICON / 2.0), Size::new(ICON, ICON));
        if tab.icon.is_some() {
            x += ICON + ITEM_GAP;
        }
        let title = Point::new(x, cy - text.line_height(font) / 2.0);
        x += text.measure(&tab.title, font).w;
        let mut badge = Point::new(x, cy);
        if let Some(b) = &tab.badge {
            let size = Self::badge_size(text, b);
            if size.w > 0.0 {
                badge = Point::new(x + ITEM_GAP, cy - size.h / 2.0);
                x += ITEM_GAP + size.w;
            }
        }
        let close = self.is_closable(tab).then(|| {
            let cx = if self.is_vertical() { body.x + body.w - TAB_PAD_X - CLOSE } else { x + ITEM_GAP };
            Rect::new(Point::new(cx, cy - CLOSE / 2.0), Size::new(CLOSE, CLOSE))
        });
        Parts { icon, title, badge, close }
    }

    /// Place the headers and the buttons at the end of `strip`, scrolling
    /// if they don't fit.
    fn place_tabs(&self, text: &Text, strip: Rect, contents: &[Box<dyn Widget>], mut lens: Vec<f32>) {
        let n = lens.len();
        let avail = self.span(strip).1;
        let add = self.0.on_add.borrow().is_some();
        let add_len = if add { TAB_GAP + CTRL } else { 0.0 };
        let gaps = TAB_GAP * n.saturating_sub(1) as f32;
        if self.0.stretch.get() && !self.is_vertical() && n > 0 {
            let equal = (avail - add_len - gaps) / n as f32;
            if lens.iter().all(|&l| l <= equal) {
                lens = vec![equal; n];
            }
        }
        let total: f32 = lens.iter().sum::<f32>() + gaps;
        let overflow = n > 0 && total + add_len > avail + 0.5;
        let buttons = if overflow { 3 + add as usize } else { 0 };
        let view_len = (avail - buttons as f32 * CTRL).max(0.0);
        let max_scroll = if overflow { (total - view_len).max(0.0) } else { 0.0 };
        self.0.max_scroll.set(max_scroll);

        let mut scroll = self.0.scroll.get();
        if self.0.reveal.replace(false) {
            let sel = self.0.selected.get().min(n.saturating_sub(1));
            let start: f32 = lens[..sel.min(n)].iter().sum::<f32>() + TAB_GAP * sel as f32;
            let end = start + lens.get(sel).copied().unwrap_or(0.0);
            if start < scroll {
                scroll = start;
            } else if end > scroll + view_len {
                scroll = end - view_len;
            }
        }
        let scroll = scroll.clamp(0.0, max_scroll);
        self.0.scroll.set(scroll);
        self.0.view.set(self.along(strip, 0.0, view_len));

        let mut m = -scroll;
        for (content, len) in contents.iter().zip(&lens) {
            let mut tab = self.tab(content.as_ref());
            tab.header = self.along(strip, m, *len);
            tab.close = self.parts(text, &tab, tab.header).close.unwrap_or_default();
            self.0.tabs.set(content.as_ref(), tab);
            m += len + TAB_GAP;
        }
        let mut controls = Controls::default();
        if overflow {
            let at = |i: usize| Some(self.along(strip, view_len + i as f32 * CTRL, CTRL));
            controls.back = at(0);
            controls.forward = at(1);
            controls.menu = at(2);
            controls.add = if add { at(3) } else { None };
        } else if add {
            let start = if n == 0 { 0.0 } else { m };
            controls.add = Some(self.along(strip, start, CTRL));
        }
        self.0.controls.set(controls);
    }
}

impl Widget for TabPanel {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        const CLOSE: u64 = 1 << 32;
        const OTHER: u64 = 2 << 32;
        let controls = self.0.controls.get();
        let contents = self.contents();
        let open = !self.is_collapsed();
        let mut list = AccessNode::new(AccessRole::TabList).rect(self.0.strip.get()).axis(if self.is_vertical() {
            Axis::Vertical
        } else {
            Axis::Horizontal
        });
        let mut shown = None;
        for (i, content) in contents.iter().enumerate() {
            let tab = self.tab(content.as_ref());
            let (key, on) = (content.base().access_id(), self.0.selected.get() == i);
            let mut part = AccessNode::new(AccessRole::Tab)
                .name(&tab.title)
                .description(tab.badge.as_ref().map(Badge::text).unwrap_or_default())
                .rect(tab.header)
                .position(i, contents.len())
                .disabled(tab.disabled)
                .selected(on)
                .active(on)
                .focusable()
                .clickable();
            if self.0.collapsible.get() {
                part = part.expanded(on && open);
            }
            if on && open {
                let node = AccessNode::new(AccessRole::TabPanel).name(&tab.title).rect(content.rect());
                shown = Some(node.widget(content.as_ref()));
            }
            list.push_part(key, part);
            if self.is_closable(&tab) && !tab.disabled {
                let close = AccessNode::new(AccessRole::Button).name(format!("Close {}", tab.title));
                list.push_part(CLOSE | key, close.rect(tab.close).clickable());
            }
        }
        let controls = [
            ("Scroll back", controls.back),
            ("Scroll forward", controls.forward),
            ("All tabs", controls.menu),
            ("New tab", controls.add),
        ];
        for (i, (name, rect)) in controls.into_iter().enumerate() {
            if let Some(rect) = rect {
                let button = AccessNode::new(AccessRole::Button).name(name).rect(rect).clickable();
                list.push_part(OTHER + i as u64, button);
            }
        }
        let mut node = AccessNode::new(AccessRole::Group).part(OTHER + 8, list).only();
        if let Some(shown) = shown {
            node.push_part(OTHER + 9, shown);
        }
        Some(node)
    }

    /// Tabs scrolled out of the strip are out of a click's reach.
    fn access_action(&self, part: Option<u64>, action: &AccessAction) -> bool {
        let Some(key) = part else { return false };
        let content = self.contents().into_iter().enumerate().find(|(_, c)| c.base().access_id() == key & 0xffff_ffff);
        match (key >> 32, content, action) {
            (0, Some((i, _)), AccessAction::Click | AccessAction::Expand | AccessAction::Collapse) => {
                self.header_clicked(i);
                if self.0.keyboard.get() {
                    self.focus();
                }
                true
            }
            (1, Some((_, content)), AccessAction::Click) => {
                self.close_tab(content.as_ref());
                true
            }
            _ => false,
        }
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        self.0.tabs.forget_removed(&self.0.children);
        let vertical = self.is_vertical();
        let band = self.band();
        let header_height = text.line_height(theme::current().font_size) + 2.0 * TAB_PAD_Y + band;
        let contents = self.contents();
        let naturals: Vec<f32> = contents.iter().map(|c| self.natural_width(text, &self.tab(c.as_ref()))).collect();
        // Thickness of the strip across: a header's height in a row, the
        // widest header in a column.
        let strip_w = naturals.iter().fold(0.0f32, |a, &b| a.max(b)) + band;
        let across = if vertical { strip_w } else { header_height };
        let lens = if vertical { vec![header_height; contents.len()] } else { naturals };
        let add_len = if self.0.on_add.borrow().is_some() { TAB_GAP + CTRL } else { 0.0 };
        let headers_len = lens.iter().sum::<f32>() + TAB_GAP * lens.len().saturating_sub(1) as f32 + add_len;

        // Content area beside the headers; content sits inset within it.
        let p = CONTENT_PAD;
        let max_w = match self.0.width.get() {
            Sizing::Fill => constraints.max.w,
            Sizing::Fixed(v) => v.min(constraints.max.w),
            Sizing::Fit => constraints.max.w,
        };
        let fill_w = !matches!(self.0.width.get(), Sizing::Fit);
        let inner_max = if vertical {
            Size::new((max_w - across - 2.0 * p).max(0.0), (constraints.max.h - 2.0 * p).max(0.0))
        } else {
            Size::new((max_w - 2.0 * p).max(0.0), (constraints.max.h - across - 2.0 * p).max(0.0))
        };
        let content_constraints =
            Constraints { min: Size::new(if fill_w { inner_max.w } else { 0.0 }, 0.0), max: inner_max };
        let at = match self.0.position.get() {
            TabPosition::Top => Point::new(origin.x + p, origin.y + across + p),
            TabPosition::Left => Point::new(origin.x + across + p, origin.y + p),
            TabPosition::Bottom | TabPosition::Right => Point::new(origin.x + p, origin.y + p),
        };
        let content = self.with_selected(|child| child.layout(text, at, content_constraints)).unwrap_or_default();

        let width = match (self.0.width.get(), vertical) {
            (Sizing::Fit, false) => headers_len.max(content.w + 2.0 * p),
            (Sizing::Fit, true) => across + content.w + 2.0 * p,
            _ => max_w,
        };
        let height = match (self.0.height.get(), vertical) {
            (Sizing::Fit, false) => across + content.h + 2.0 * p,
            (Sizing::Fit, true) => headers_len.max(content.h + 2.0 * p),
            (Sizing::Fill, _) => constraints.max.h,
            (Sizing::Fixed(v), _) => v,
        };
        let mut size = constraints.constrain(Size::new(width, height));
        let open = self.open_amount();
        if open < 1.0 {
            // Collapsed (or on the way): the content area shrinks to nothing,
            // whatever size the parent asked for.
            if vertical {
                size.w = across + (size.w - across).max(0.0) * open;
            } else {
                size.h = across + (size.h - across).max(0.0) * open;
            }
        }
        self.0.base.set_rect(Rect::new(origin, size));

        let strip = match self.0.position.get() {
            TabPosition::Top => Rect::new(origin, Size::new(size.w, across)),
            TabPosition::Bottom => {
                Rect::new(Point::new(origin.x, origin.y + size.h - across), Size::new(size.w, across))
            }
            TabPosition::Left => Rect::new(origin, Size::new(across, size.h)),
            TabPosition::Right => {
                Rect::new(Point::new(origin.x + size.w - across, origin.y), Size::new(across, size.h))
            }
        };
        self.0.strip.set(strip);
        self.place_tabs(text, strip, &contents, lens);
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let rect = self.rect();
        let bg = self.0.background.get().unwrap_or(t.surface);
        let strip = self.0.strip.get();
        let view = self.0.view.get();
        let open = self.open_amount();
        let collapsed = open == 0.0;
        let style = self.0.style.get();

        // The content area: the panel less the strip.
        let mut area = match self.0.position.get() {
            TabPosition::Top => Rect::new(Point::new(rect.x, strip.y + strip.h), Size::new(rect.w, rect.h - strip.h)),
            TabPosition::Bottom => Rect::new(rect.origin(), Size::new(rect.w, rect.h - strip.h)),
            TabPosition::Left => Rect::new(Point::new(strip.x + strip.w, rect.y), Size::new(rect.w - strip.w, rect.h)),
            TabPosition::Right => Rect::new(rect.origin(), Size::new(rect.w - strip.w, rect.h)),
        };
        if style == TabStyle::Pill {
            // Pills float apart from the content.
            let g = PILL_GAP;
            area = match self.0.position.get() {
                TabPosition::Top => Rect::new(Point::new(area.x, area.y + g), Size::new(area.w, area.h - g)),
                TabPosition::Bottom => Rect::new(area.origin(), Size::new(area.w, area.h - g)),
                TabPosition::Left => Rect::new(Point::new(area.x + g, area.y), Size::new(area.w - g, area.h)),
                TabPosition::Right => Rect::new(area.origin(), Size::new(area.w - g, area.h)),
            };
        }
        let area = Rect::new(area.origin(), Size::new(area.w.max(0.0), area.h.max(0.0)));
        if !collapsed && area.w > 0.0 && area.h > 0.0 {
            canvas.fill_rounded_rect(area, t.radius, bg);
            // Boxed: re-square the corner under the first tab, so it joins.
            if style == TabStyle::Boxed && self.tab_count() > 0 && self.0.scroll.get() == 0.0 {
                let r = t.radius.min(area.w).min(area.h);
                let corner = match self.0.position.get() {
                    TabPosition::Top | TabPosition::Left => area.origin(),
                    TabPosition::Bottom => Point::new(area.x, area.y + area.h - r),
                    TabPosition::Right => Point::new(area.x + area.w - r, area.y),
                };
                canvas.fill_rect(Rect::new(corner, Size::new(r, r)), bg);
            }
        }

        if style == TabStyle::Underline {
            canvas.fill_rect(self.edge(strip, 1.0), t.border);
        }
        let dragged = self
            .0
            .dragging
            .borrow()
            .as_ref()
            .filter(|d| d.moved)
            .map(|d| (d.content.base() as *const WidgetBase, d.at - d.grab));
        let selected = self.selected_index();
        canvas.with_clip(view, |canvas| {
            let mut ghost = None;
            for (i, content) in self.contents().iter().enumerate() {
                let tab = self.tab(content.as_ref());
                if let Some((_, start)) = dragged.filter(|(ptr, _)| std::ptr::eq(*ptr, content.base())) {
                    ghost = Some((tab, i, start));
                    continue;
                }
                self.paint_tab(canvas, input, &tab, tab.header, selected == Some(i), open);
            }
            // The dragged tab follows the pointer, kept inside the strip.
            if let Some((tab, i, start)) = ghost {
                let (v0, vlen) = self.span(view);
                let len = self.span(tab.header).1;
                let start = start.clamp(v0, (v0 + vlen - len).max(v0));
                let r = self.along(strip, start - self.span(strip).0, len);
                let shadow = Rect::new(Point::new(r.x + 1.0, r.y + 2.0), Size::new(r.w, r.h));
                canvas.fill_rounded_rect(shadow, t.radius, Color { a: 60, ..Color::rgb(0x000000) });
                self.paint_tab(canvas, &Input::default(), &tab, r, selected == Some(i), open);
            }
        });
        self.paint_controls(canvas, input);

        if collapsed {
            return;
        }
        // Clip so content doesn't spill out while the area is animating.
        canvas.with_clip(area, |canvas| {
            self.with_selected(|child| widget::paint_with_badge(child, canvas, input));
        });
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let both = |r: Rect| r.contains(press) && r.contains(release);
        let controls = self.0.controls.get();
        let step = (self.span(self.0.view.get()).1 * 0.75).max(CTRL);
        let tabs = self.clone();
        if controls.back.is_some_and(both) {
            out.push(Box::new(move || tabs.scroll_by(-step)));
            return;
        }
        if controls.forward.is_some_and(both) {
            out.push(Box::new(move || tabs.scroll_by(step)));
            return;
        }
        if let Some(menu) = controls.menu.filter(|r| both(*r)) {
            out.push(Box::new(move || tabs.open_menu(menu)));
            return;
        }
        if controls.add.is_some_and(both) {
            out.push(Box::new(move || tabs.add_clicked()));
            return;
        }
        if self.0.view.get().contains(press) {
            for (i, content) in self.contents().into_iter().enumerate() {
                let tab = self.tab(content.as_ref());
                if tab.disabled {
                    continue;
                }
                if self.is_closable(&tab) && both(tab.close) {
                    let tabs = self.clone();
                    out.push(Box::new(move || {
                        tabs.close_tab(content.as_ref());
                    }));
                    return;
                }
                if both(tab.header) {
                    let tabs = self.clone();
                    out.push(Box::new(move || {
                        tabs.header_clicked(i);
                        if tabs.0.keyboard.get() {
                            tabs.focus();
                        }
                    }));
                    return;
                }
            }
        }
        if self.0.strip.get().contains(press) {
            return;
        }
        self.with_selected(|child| child.click(press, release, out));
    }

    fn drag_start(&self, at: Point) -> Option<DragFn> {
        if self.0.strip.get().contains(at) {
            return self.drag_tab(at);
        }
        self.with_selected(|child| child.drag_start(at)).flatten()
    }

    fn cursor_at(&self, at: Point) -> Option<Cursor> {
        if self.0.strip.get().contains(at) {
            return None;
        }
        self.with_selected(|child| child.cursor_at(at)).flatten()
    }

    /// Over the headers the wheel scrolls them, if they don't fit; over the
    /// content it goes to the shown tab only.
    fn scroll(&self, at: Point, delta: f32) -> bool {
        if self.0.strip.get().contains(at) {
            let along = if self.is_vertical() { Axis::Vertical } else { Axis::Horizontal };
            if finger::axis().is_some_and(|a| a != along) {
                return false;
            }
            let before = self.0.scroll.get();
            self.scroll_by(-delta);
            return self.0.scroll.get() != before;
        }
        self.with_selected(|child| child.scroll(at, delta)).unwrap_or(false)
    }

    fn key(&self, key: &Key) -> bool {
        if !self.0.keyboard.get() || self.tab_count() == 0 {
            return false;
        }
        let m = modifiers::current();
        match key {
            Key::Tab if m.ctrl => self.step(if m.shift { -1 } else { 1 }),
            Key::Tab => return false,
            Key::Left | Key::Up | Key::PageUp => self.step(-1),
            Key::Right | Key::Down | Key::PageDown => self.step(1),
            Key::Home => self.select_edge(false),
            Key::End => self.select_edge(true),
            Key::Delete => {
                let Some(content) = self.selected_content() else {
                    return false;
                };
                if !self.is_closable(&self.tab(content.as_ref())) {
                    return false;
                }
                self.close_tab(content.as_ref());
            }
            _ => return false,
        }
        true
    }

    fn focusable(&self) -> bool {
        self.0.keyboard.get() && self.tab_count() > 0
    }

    /// Collapsed, there is nothing to resize.
    fn resizable(&self) -> bool {
        !self.is_collapsed()
    }

    fn as_container(&self) -> Option<&dyn Container> {
        Some(self)
    }
}

impl TabPanel {
    /// Draw one header at `header` in the panel's style.
    fn paint_tab(&self, canvas: &mut Canvas, input: &Input, tab: &Tab, header: Rect, selected: bool, open: f32) {
        let t = theme::current();
        let bg = self.0.background.get().unwrap_or(t.surface);
        let collapsed = open == 0.0;
        let view = self.0.view.get();
        let hover = !tab.disabled && input.mouse.is_some_and(|p| header.contains(p) && view.contains(p));
        let style = self.0.style.get();
        match style {
            TabStyle::Boxed => {
                // Collapsed: no tab looks attached to the (hidden) content area.
                let attached = selected && !collapsed;
                let fill = match (attached, hover) {
                    (true, _) => bg,
                    (false, true) => t.hover,
                    (false, false) => t.border,
                };
                canvas.fill_rounded_rect(header, t.radius, fill);
                if !collapsed {
                    // Square off the inner corners so the tab joins the content area.
                    canvas.fill_rect(self.edge(header, t.radius), fill);
                }
                // The accent line shows only when fully open: it goes as soon
                // as collapsing starts, and comes back once opening has finished.
                if attached && open == 1.0 {
                    canvas.fill_rect(self.edge(header, UNDERLINE), t.accent);
                }
            }
            TabStyle::Underline => {
                if hover && !selected {
                    canvas.fill_rounded_rect(self.body(header).inset(2.0), t.radius, t.border);
                }
                if selected && open == 1.0 {
                    canvas.fill_rect(self.edge(header, UNDERLINE), t.accent);
                }
            }
            TabStyle::Pill => {
                let pill = header.inset(PILL_INSET);
                if selected {
                    canvas.fill_rounded_rect(pill, t.radius, t.accent);
                } else if hover {
                    canvas.fill_rounded_rect(pill, t.radius, t.border);
                }
            }
        }

        let fg = if tab.disabled {
            Color { a: 110, ..t.text_dim }
        } else if selected && style == TabStyle::Pill {
            t.on_accent
        } else if selected {
            t.text
        } else {
            t.text_dim
        };
        let parts = self.parts(canvas.text(), tab, header);
        canvas.with_clip(header, |canvas| {
            if let Some(icon) = tab.icon {
                icons::draw(canvas, icon, parts.icon, fg);
            }
            canvas.draw_text(&tab.title, parts.title, t.font_size, fg);
            if let Some(badge) = &tab.badge {
                let size = Self::badge_size(canvas.text(), badge);
                if size.w > 0.0 {
                    badge.layout(canvas.text(), parts.badge, Constraints::tight(size));
                    badge.paint(canvas, input);
                }
            }
            if let Some(close) = parts.close {
                if !tab.disabled && input.mouse.is_some_and(|p| close.inset(-3.0).contains(p)) {
                    let shade = if selected && style == TabStyle::Pill { t.accent_hover } else { t.hover };
                    canvas.fill_rounded_rect(close.inset(-3.0), 4.0, shade);
                }
                icons::draw(canvas, Icon::Close, close.inset(2.0), fg);
            }
        });

        // Keyboard focus: a thin ring inside the selected header.
        if selected && self.has_focus() {
            let ring =
                if style == TabStyle::Pill { header.inset(PILL_INSET + 2.0) } else { self.body(header).inset(3.0) };
            let color = if style == TabStyle::Pill { t.on_accent } else { t.accent };
            for side in [
                Rect::new(ring.origin(), Size::new(ring.w, 1.0)),
                Rect::new(Point::new(ring.x, ring.y + ring.h - 1.0), Size::new(ring.w, 1.0)),
                Rect::new(ring.origin(), Size::new(1.0, ring.h)),
                Rect::new(Point::new(ring.x + ring.w - 1.0, ring.y), Size::new(1.0, ring.h)),
            ] {
                canvas.fill_rect(side, color);
            }
        }
    }

    /// The scroll, menu and add buttons.
    fn paint_controls(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let c = self.0.controls.get();
        let scroll = self.0.scroll.get();
        let max = self.0.max_scroll.get();
        let vertical = self.is_vertical();
        let buttons = [(c.back, scroll > 0.0, 0), (c.forward, scroll < max, 1), (c.menu, true, 2), (c.add, true, 3)];
        for (rect, enabled, kind) in buttons {
            let Some(r) = rect else { continue };
            let pad = if self.0.style.get() == TabStyle::Pill { PILL_INSET } else { 3.0 };
            let face = self.body(r).inset(pad);
            if enabled && input.mouse.is_some_and(|p| r.contains(p)) {
                canvas.fill_rounded_rect(face, t.radius, t.hover);
            }
            let fg = if enabled { t.text_dim } else { Color { a: 90, ..t.text_dim } };
            let center = Point::new(face.x + face.w / 2.0, face.y + face.h / 2.0);
            let icon_area = Rect::new(Point::new(center.x - ICON / 2.0, center.y - ICON / 2.0), Size::new(ICON, ICON));
            match kind {
                0 | 1 => {
                    // A small triangle pointing back or on along the strip.
                    let s = 4.0;
                    let d = if kind == 0 { -1.0 } else { 1.0 };
                    let (tip, a, b) = if vertical {
                        (
                            Point::new(center.x, center.y + d * s),
                            Point::new(center.x - s * 1.5, center.y - d * s),
                            Point::new(center.x + s * 1.5, center.y - d * s),
                        )
                    } else {
                        (
                            Point::new(center.x + d * s, center.y),
                            Point::new(center.x - d * s, center.y - s * 1.5),
                            Point::new(center.x - d * s, center.y + s * 1.5),
                        )
                    };
                    canvas.fill_triangle(tip, a, b, fg);
                }
                2 => icons::draw(canvas, Icon::ChevronDown, icon_area.inset(2.0), fg),
                _ => icons::draw(canvas, Icon::Plus, icon_area, fg),
            }
        }
    }

    /// Start dragging the tab under `at`, if tabs can be reordered. Until
    /// the pointer moves a few pixels it is still a click.
    fn drag_tab(&self, at: Point) -> Option<DragFn> {
        if !self.0.reorderable.get() || !self.0.view.get().contains(at) {
            return None;
        }
        let (from, content) = self.contents().into_iter().enumerate().find(|(_, c)| {
            let tab = self.tab(c.as_ref());
            !tab.disabled && tab.header.contains(at) && !tab.close.contains(at)
        })?;
        let header = self.tab(content.as_ref()).header;
        let grab = self.main(at) - self.span(header).0;
        *self.0.dragging.borrow_mut() =
            Some(Dragging { content, from, press: at, at: self.main(at), grab, moved: false });
        let tabs = self.clone();
        widget::on_drag_release(move |_| {
            let Some(drag) = tabs.0.dragging.borrow_mut().take() else {
                return true;
            };
            if !drag.moved {
                return true; // never moved: a click
            }
            if let Some(to) = tabs.index_of(drag.content.as_ref()).filter(|&to| to != drag.from) {
                call(&tabs.0.on_reorder, |f| f(&tabs, drag.from, to));
            }
            request_frame();
            false
        });
        let tabs = self.clone();
        Some(Box::new(move |p: Point| tabs.drag_to(p)))
    }

    /// Follow the pointer with the dragged tab, moving it past neighbours
    /// whose middle it crosses.
    fn drag_to(&self, p: Point) {
        let (content, center) = {
            let mut slot = self.0.dragging.borrow_mut();
            let Some(drag) = slot.as_mut() else { return };
            if !drag.moved {
                if (p.x - drag.press.x).hypot(p.y - drag.press.y) < DRAG_THRESHOLD {
                    return;
                }
                drag.moved = true;
            }
            drag.at = self.main(p);
            let len = self.span(self.tab(drag.content.as_ref()).header).1;
            (drag.content.clone_box(), drag.at - drag.grab + len / 2.0)
        };
        request_frame();
        let contents = self.contents();
        let Some(current) = self.index_of(content.as_ref()) else { return };
        let target = contents
            .iter()
            .enumerate()
            .filter(|(i, c)| {
                let (start, len) = self.span(self.tab(c.as_ref()).header);
                *i != current && start + len / 2.0 < center
            })
            .count();
        if target != current {
            self.move_tab(current, target);
        }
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

    /// Same as `remove_tab`: keeps a sensible tab selected.
    fn remove(&self, widget: &dyn Widget) -> bool {
        if self.index_of(widget).is_some() {
            return self.remove_tab(widget);
        }
        self.0.children.remove(widget)
    }

    fn clear(&self) {
        self.0.children.clear();
        self.0.selected.set(0);
        self.0.scroll.set(0.0);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::{TabPosition, TabStyle};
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

    fn three() -> (TabPanel, Label, Label, Label) {
        let tabs = TabPanel::new();
        let (a, b, c) = (Label::new("a"), Label::new("b"), Label::new("c"));
        tabs.add_tab("A", &a);
        tabs.add_tab("B", &b);
        tabs.add_tab("C", &c);
        (tabs, a, b, c)
    }

    #[test]
    fn closing_keeps_a_neighbour_selected_and_can_be_refused() {
        let (tabs, a, b, c) = three();
        let changes = Rc::new(Cell::new(0));
        let n = changes.clone();
        tabs.on_change(move |_, _| n.set(n.get() + 1));

        // Closing the selected middle tab selects the one after it.
        tabs.select(&b);
        assert!(tabs.close_tab(&b));
        assert!(tabs.is_selected(&c));
        assert_eq!(tabs.tab_count(), 2);
        // Closing a tab before the selected one keeps that one selected.
        assert!(tabs.close_tab(&a));
        assert!(tabs.is_selected(&c));
        assert_eq!(changes.get(), 2, "select b, then c; closing a changed nothing");

        // on_close can say no.
        tabs.on_close(|_, _| false);
        assert!(!tabs.close_tab(&c));
        assert_eq!(tabs.tab_count(), 1);
    }

    #[test]
    fn closing_the_last_tab_selects_the_one_before() {
        let (tabs, _, b, c) = three();
        tabs.select(&c);
        tabs.remove(&c);
        assert!(tabs.is_selected(&b));
    }

    #[test]
    fn moving_tabs_keeps_the_selection() {
        let (tabs, a, b, c) = three();
        tabs.select(&b);
        tabs.move_tab(0, 2); // b, c, a
        assert_eq!(tabs.index_of(&a), Some(2));
        assert_eq!(tabs.index_of(&b), Some(0));
        assert!(tabs.is_selected(&b));
        tabs.move_tab(2, 0); // a, b, c
        assert_eq!(tabs.index_of(&c), Some(2));
        assert!(tabs.is_selected(&b));
    }

    #[test]
    fn keys_switch_tabs_and_skip_disabled_ones() {
        let (tabs, a, b, c) = three();
        tabs.set_enabled(&b, false);
        assert!(tabs.key(&Key::Right));
        assert!(tabs.is_selected(&c), "b is disabled");
        tabs.key(&Key::Right);
        assert!(tabs.is_selected(&a), "wraps around");
        tabs.key(&Key::End);
        assert!(tabs.is_selected(&c));
        tabs.key(&Key::Home);
        assert!(tabs.is_selected(&a));

        modifiers::set(Modifiers { ctrl: true, shift: true, ..Modifiers::default() });
        assert!(tabs.key(&Key::Tab));
        modifiers::set(Modifiers::default());
        assert!(tabs.is_selected(&c), "Ctrl+Shift+Tab goes back");
        // Plain Tab moves focus on.
        assert!(!tabs.key(&Key::Tab));

        // Delete closes only closable tabs.
        assert!(!tabs.key(&Key::Delete));
        tabs.set_closable(&c, true);
        assert!(tabs.key(&Key::Delete));
        assert_eq!(tabs.tab_count(), 2);
    }

    #[test]
    fn add_button_selects_the_new_tab() {
        let tabs = TabPanel::new();
        tabs.add_tab("One", &Label::new("1"));
        tabs.on_add(|tabs| tabs.add_tab("New", &Label::new("new")));
        tabs.add_clicked();
        assert_eq!(tabs.tab_count(), 2);
        assert_eq!(tabs.selected_index(), Some(1));
    }

    #[test]
    fn too_many_tabs_scroll_and_reveal_the_selected_one() {
        let Ok(text) = Text::load_default() else { return };
        let tabs = TabPanel::new();
        let pages: Vec<Label> = (0..12).map(|i| Label::new(format!("{i}"))).collect();
        for (i, page) in pages.iter().enumerate() {
            tabs.add_tab(format!("Document {i}"), page);
        }
        let room = Constraints::tight(Size::new(300.0, 200.0));
        tabs.layout(&text, Point::ZERO, room);
        let controls = tabs.0.controls.get();
        assert!(controls.back.is_some() && controls.menu.is_some());
        assert!(tabs.0.max_scroll.get() > 0.0);

        tabs.select(&pages[11]);
        tabs.layout(&text, Point::ZERO, room);
        let view = tabs.0.view.get();
        let header = tabs.tab(&pages[11]).header;
        assert!(header.x >= view.x - 0.5 && header.x + header.w <= view.x + view.w + 0.5);
    }

    #[test]
    fn side_tabs_put_the_content_beside_them() {
        let Ok(text) = Text::load_default() else { return };
        let content = Panel::new();
        let tabs = TabPanel::new().position(TabPosition::Left).style(TabStyle::Pill);
        tabs.add_tab("Profile", &content);
        tabs.add_tab("Security", &Panel::new());
        tabs.layout(&text, Point::ZERO, Constraints::tight(Size::new(400.0, 200.0)));
        let strip = tabs.0.strip.get();
        assert_eq!((strip.x, strip.h), (0.0, 200.0));
        assert!(content.rect().x >= strip.w);
        // Headers stack downwards.
        let (first, second) = (tabs.tab(&content).header, tabs.tab(tabs.contents()[1].as_ref()).header);
        assert!(second.y > first.y && second.x == first.x);

        let bottom = TabPanel::new().position(TabPosition::Bottom);
        let page = Panel::new();
        bottom.add_tab("A", &page);
        bottom.layout(&text, Point::ZERO, Constraints::tight(Size::new(400.0, 200.0)));
        assert!(bottom.0.strip.get().y > page.rect().y);
    }

    #[test]
    fn disabled_tabs_ignore_clicks() {
        let Ok(text) = Text::load_default() else { return };
        let (tabs, _, b, _) = three();
        tabs.set_enabled(&b, false);
        tabs.layout(&text, Point::ZERO, Constraints::tight(Size::new(400.0, 200.0)));
        let header = tabs.tab(&b).header;
        let mid = Point::new(header.x + header.w / 2.0, header.y + header.h / 2.0);
        let mut out = Vec::new();
        tabs.click(mid, mid, &mut out);
        assert!(out.is_empty());
    }
}
