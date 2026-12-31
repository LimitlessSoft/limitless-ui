use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessAction, AccessNode, AccessRole};
use crate::ui::animation::request_frame;
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::timer::{self, Timer};
use crate::ui::widget::{Action, Constraints, Input, Key, Widget, WidgetBase};
use crate::ui::widgets::Axis;
use crate::ui::window::{Layer, Window, WindowRef};

/// Space around the items, inside the menu's edge.
const PAD: f32 = 4.0;
/// Space left and right of an item's contents.
const ITEM_PAD_X: f32 = 10.0;
/// Space above and below an item's text.
const ITEM_PAD_Y: f32 = 5.0;
/// Height of a separator row.
const SEPARATOR: f32 = 9.0;
const ICON_SIZE: f32 = 14.0;
/// Space after the icon column.
const ICON_GAP: f32 = 8.0;
/// Space between an item's text and its shortcut.
const SHORTCUT_GAP: f32 = 24.0;
/// Size of the submenu arrow.
const ARROW: f32 = 8.0;
/// Narrowest a menu gets.
const MIN_WIDTH: f32 = 160.0;
/// Space kept between a menu and the window's edges, and the gap between
/// a menu and the widget it opens below.
const MARGIN: f32 = 2.0;
/// How long the pointer rests on an item before its submenu opens (or the
/// open one closes).
const HOVER_DELAY: Duration = Duration::from_millis(250);
/// Size of headers and descriptions relative to the theme's font size.
const SMALL_SCALE: f32 = 0.8;
/// Width of the scroll bar of a menu taller than it may be.
const SCROLL_BAR: f32 = 3.0;
/// Space left and right of a menu bar title.
const BAR_PAD_X: f32 = 10.0;
/// Space above and below a menu bar title.
const BAR_PAD_Y: f32 = 6.0;

type ActionFn = Rc<RefCell<dyn FnMut()>>;
type ToggleFn = Rc<RefCell<dyn FnMut(bool)>>;

/// How an item can be checked.
#[derive(Clone, Debug, PartialEq)]
enum Check {
    /// A plain item.
    None,
    /// Picking it turns it on or off.
    Box(bool),
    /// Picking it turns it on and the others of its group off.
    Radio(Rc<str>, bool),
}

/// Split "&File" into "File" and its mnemonic ('f' at byte 0). "&&" is a
/// plain "&".
fn parse_mnemonic(s: &str) -> (String, Option<(usize, char)>) {
    let mut out = String::with_capacity(s.len());
    let mut mnemonic = None;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '&' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('&') => out.push('&'),
            Some(n) => {
                if mnemonic.is_none() {
                    mnemonic = Some((out.len(), n.to_lowercase().next().unwrap_or(n)));
                }
                out.push(n);
            }
            None => {}
        }
    }
    (out, mnemonic)
}

/// Draw `text` at `at` with the character at byte `index` underlined.
fn draw_mnemonic(canvas: &mut Canvas, text: &str, index: usize, at: Point, font: f32, color: Color) {
    canvas.draw_text(text, at, font, color);
    let Some(ch) = text[index..].chars().next() else { return };
    let measure = canvas.text();
    let x = at.x + measure.measure(&text[..index], font).w;
    let w = measure.measure(&text[index..index + ch.len_utf8()], font).w;
    let y = at.y + measure.ascent(font) + 1.5;
    canvas.fill_rect(Rect::new(Point::new(x, y), Size::new(w, 1.0)), color);
}

/// One entry of a `Menu`.
///
/// ```ignore
/// MenuItem::new("&Copy").icon(Icon::Copy).shortcut("Ctrl+C").on_click(|| copy())
/// MenuItem::new("Paste").enabled(false)
/// MenuItem::new("Recent").submenu(Menu::new().item(MenuItem::new("a.txt")))
/// MenuItem::new("Word wrap").checked(true).on_toggle(|on| set_wrap(on))
/// MenuItem::new("Small").radio("size", false)
/// MenuItem::new("Delete").danger(true)
/// ```
///
/// An `&` in the text marks the next letter as the item's mnemonic: it is
/// underlined, and typing it while the menu is open picks the item
/// ("&&" shows a plain "&").
#[derive(Clone)]
pub struct MenuItem {
    text: String,
    mnemonic: Option<(usize, char)>,
    icon: Option<Icon>,
    shortcut: Option<String>,
    description: Option<String>,
    enabled: bool,
    danger: bool,
    check: Check,
    action: Option<ActionFn>,
    on_toggle: Option<ToggleFn>,
    submenu: Option<Menu>,
}

impl MenuItem {
    pub fn new(text: impl Into<String>) -> Self {
        let (text, mnemonic) = parse_mnemonic(&text.into());
        MenuItem {
            text,
            mnemonic,
            icon: None,
            shortcut: None,
            description: None,
            enabled: true,
            danger: false,
            check: Check::None,
            action: None,
            on_toggle: None,
            submenu: None,
        }
    }

    /// An icon left of the text.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// A key hint shown at the right edge, e.g. "Ctrl+S". Only a hint: it
    /// does not bind the key.
    pub fn shortcut(mut self, hint: impl Into<String>) -> Self {
        self.shortcut = Some(hint.into());
        self
    }

    /// A smaller, dimmer second line under the text.
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// A disabled item is greyed out and cannot be picked.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Show it in red, for things like "Delete".
    pub fn danger(mut self, danger: bool) -> Self {
        self.danger = danger;
        self
    }

    /// Make it a check item, on or off. Picking it flips it (see
    /// `on_toggle`); a check mark shows while it is on.
    pub fn checked(mut self, on: bool) -> Self {
        self.check = Check::Box(on);
        self
    }

    /// Make it one of a group of radio items (all with the same `group` in
    /// the same menu): picking it turns it on and the others off.
    pub fn radio(mut self, group: impl Into<String>, on: bool) -> Self {
        let group: String = group.into();
        self.check = Check::Radio(group.into(), on);
        self
    }

    /// What to do when the item is picked (after the menu closes).
    pub fn on_click(mut self, f: impl FnMut() + 'static) -> Self {
        self.action = Some(Rc::new(RefCell::new(f)));
        self
    }

    /// What to do when a check or radio item is picked, with its new state
    /// (a radio item is always turned on). Runs before `on_click`.
    pub fn on_toggle(mut self, f: impl FnMut(bool) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(RefCell::new(f)));
        self
    }

    /// Open `menu` beside this item when it is hovered or picked.
    pub fn submenu(mut self, menu: Menu) -> Self {
        self.submenu = Some(menu);
        self
    }

    /// The text, without the `&` of the mnemonic.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The letter that picks it, lowercase, if its text had an `&`.
    pub fn mnemonic(&self) -> Option<char> {
        self.mnemonic.map(|(_, c)| c)
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Whether a check or radio item is on (false for plain items).
    pub fn is_checked(&self) -> bool {
        matches!(self.check, Check::Box(true) | Check::Radio(_, true))
    }

    /// Whether the item has a check box or radio mark column.
    fn checkable(&self) -> bool {
        self.check != Check::None
    }
}

#[derive(Clone)]
enum Entry {
    Item(MenuItem),
    Separator,
    /// A small dim label over a group of items; cannot be picked.
    Header(String),
}

impl Entry {
    fn item(&self) -> Option<&MenuItem> {
        match self {
            Entry::Item(item) => Some(item),
            _ => None,
        }
    }

    /// Whether it can be highlighted and picked.
    fn pickable(&self) -> bool {
        self.item().is_some_and(|i| i.enabled)
    }

    /// Whether hovering it leaves the highlight alone.
    fn passive(&self) -> bool {
        !matches!(self, Entry::Item(_))
    }
}

/// Where a menu opens.
#[derive(Clone, Copy, Debug)]
enum MenuPlace {
    /// With its top-left corner at a point (e.g. a right-click).
    At(Point),
    /// Below a widget's rect (above if there is no room).
    Below(Rect),
    /// Beside a parent menu's item row (a submenu).
    Beside(Rect),
}

/// A popup list of items: a context menu, or a drop-down from a button.
///
/// ```ignore
/// let menu = Menu::new()
///     .header("Clipboard")
///     .item(MenuItem::new("Cu&t").shortcut("Ctrl+X").on_click(|| cut()))
///     .item(MenuItem::new("&Copy").shortcut("Ctrl+C").on_click(|| copy()))
///     .item(MenuItem::new("Paste").enabled(false))
///     .separator()
///     .item(MenuItem::new("Word wrap").checked(true).on_toggle(|on| wrap(on)))
///     .item(MenuItem::new("More").submenu(Menu::new().item(MenuItem::new("Select all"))));
///
/// // On right-click:
/// menu.attach(&text_area);
/// // Or below a button:
/// button.on_click(move |b| menu.open_below(b));
/// ```
///
/// Up/Down move through the items, Home/End jump to the first and last,
/// Enter or Space picks one, Right opens a submenu and Left closes it,
/// Escape closes the menu. Typing an item's mnemonic letter picks it;
/// another letter jumps to the next item starting with it. A click outside
/// closes it too. It stays inside the window, flipping to the other side
/// of the point or widget where there is no room; a menu taller than the
/// window (or its `max_height`) scrolls.
///
/// Cloning gives another handle to the same menu, not a copy.
#[derive(Clone)]
pub struct Menu(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    entries: RefCell<Vec<Entry>>,
    /// The item under the pointer or picked with the arrow keys.
    highlighted: Cell<Option<usize>>,
    placement: Cell<MenuPlace>,
    window: RefCell<WindowRef>,
    /// The menu this one is a submenu of, while open as one.
    parent: RefCell<Weak<Inner>>,
    /// The open submenu, if any.
    child: RefCell<Option<Menu>>,
    /// The menu bar this menu was opened from, if any.
    bar: RefCell<Weak<BarInner>>,
    /// Each entry's row, from the last layout.
    rows: RefCell<Vec<Rect>>,
    /// Pointer position last seen in `paint`, to react only when it moves.
    last_mouse: Cell<Option<Point>>,
    /// Opens or closes a submenu once the pointer has rested on an item.
    hover_timer: RefCell<Option<Timer>>,
    text_height: Cell<f32>,
    small_height: Cell<f32>,
    /// Tallest and narrowest it gets (besides the window's size).
    max_height: Cell<Option<f32>>,
    min_width: Cell<f32>,
    /// How far the items are scrolled up, and the most they can be.
    scroll: Cell<f32>,
    max_scroll: Cell<f32>,
}

impl Default for Menu {
    fn default() -> Self {
        Menu::new()
    }
}

impl Menu {
    pub fn new() -> Self {
        Menu(Rc::new(Inner {
            base: WidgetBase::default(),
            entries: RefCell::new(Vec::new()),
            highlighted: Cell::new(None),
            placement: Cell::new(MenuPlace::At(Point::ZERO)),
            window: RefCell::new(WindowRef::default()),
            parent: RefCell::new(Weak::new()),
            child: RefCell::new(None),
            bar: RefCell::new(Weak::new()),
            rows: RefCell::new(Vec::new()),
            last_mouse: Cell::new(None),
            hover_timer: RefCell::new(None),
            text_height: Cell::new(0.0),
            small_height: Cell::new(0.0),
            max_height: Cell::new(None),
            min_width: Cell::new(MIN_WIDTH),
            scroll: Cell::new(0.0),
            max_scroll: Cell::new(0.0),
        }))
    }

    /// Add an item, for `Menu::new().item(..).item(..)`.
    pub fn item(self, item: MenuItem) -> Self {
        self.add_item(item);
        self
    }

    /// Add a dividing line.
    pub fn separator(self) -> Self {
        self.add_separator();
        self
    }

    /// Add a small dim heading over the items that follow.
    pub fn header(self, text: impl Into<String>) -> Self {
        self.add_header(text);
        self
    }

    /// Scroll the items when the menu would be taller than `height`.
    pub fn max_height(self, height: f32) -> Self {
        self.0.max_height.set(Some(height.max(40.0)));
        self
    }

    /// Never narrower than `width` (default 160).
    pub fn min_width(self, width: f32) -> Self {
        self.0.min_width.set(width.max(0.0));
        self
    }

    pub fn add_item(&self, item: MenuItem) {
        self.0.entries.borrow_mut().push(Entry::Item(item));
    }

    pub fn add_separator(&self) {
        self.0.entries.borrow_mut().push(Entry::Separator);
    }

    pub fn add_header(&self, text: impl Into<String>) {
        self.0.entries.borrow_mut().push(Entry::Header(text.into()));
    }

    /// Remove every item, separator and header.
    pub fn clear(&self) {
        self.0.entries.borrow_mut().clear();
        self.0.highlighted.set(None);
        self.0.scroll.set(0.0);
    }

    /// Number of entries, separators and headers included.
    pub fn count(&self) -> usize {
        self.0.entries.borrow().len()
    }

    /// Enable or disable entry `index` (counting separators and headers).
    pub fn set_enabled(&self, index: usize, enabled: bool) {
        if let Some(Entry::Item(item)) = self.0.entries.borrow_mut().get_mut(index) {
            item.enabled = enabled;
        }
    }

    /// Set what entry `index` does when picked (replacing its `on_click`),
    /// e.g. a handler that needs the menu itself.
    pub fn set_on_click(&self, index: usize, f: impl FnMut() + 'static) {
        if let Some(Entry::Item(item)) = self.0.entries.borrow_mut().get_mut(index) {
            item.action = Some(Rc::new(RefCell::new(f)));
        }
    }

    /// Turn the check or radio item at `index` on or off (turning a radio
    /// item on turns the others of its group off). Calls nothing.
    pub fn set_checked(&self, index: usize, on: bool) {
        let mut entries = self.0.entries.borrow_mut();
        let group = match entries.get(index).and_then(Entry::item).map(|i| &i.check) {
            Some(Check::Radio(group, _)) if on => Some(group.clone()),
            _ => None,
        };
        if let Some(group) = group {
            for e in entries.iter_mut() {
                if let Entry::Item(MenuItem { check: Check::Radio(g, state), .. }) = e {
                    if *g == group {
                        *state = false;
                    }
                }
            }
        }
        if let Some(Entry::Item(item)) = entries.get_mut(index) {
            match &mut item.check {
                Check::Box(state) | Check::Radio(_, state) => *state = on,
                Check::None => {}
            }
        }
    }

    /// Whether the check or radio item at `index` is on.
    pub fn is_checked(&self, index: usize) -> bool {
        self.0.entries.borrow().get(index).and_then(Entry::item).is_some_and(MenuItem::is_checked)
    }

    /// The text of the item that is on in radio `group`, if any.
    pub fn radio_selected(&self, group: &str) -> Option<String> {
        self.0.entries.borrow().iter().filter_map(Entry::item).find_map(|i| match &i.check {
            Check::Radio(g, true) if &**g == group => Some(i.text.clone()),
            _ => None,
        })
    }

    /// Open the menu in `window` with its top-left corner at `at`.
    pub fn open_at(&self, window: &Window, at: Point) {
        self.open_root(window, MenuPlace::At(at));
    }

    /// Open the menu below `widget` (above it if there is no room below).
    /// Does nothing if the widget is not in a window.
    pub fn open_below(&self, widget: &dyn Widget) {
        if let Some(window) = widget.find_window() {
            self.open_root(&window, MenuPlace::Below(widget.rect()));
        }
    }

    /// Open this menu at the pointer when `widget` is right-clicked.
    /// The widget keeps the menu alive.
    pub fn attach(&self, widget: &dyn Widget) {
        let menu = self.clone();
        widget.base().set_context(Some(Rc::new(move |window: &Window, at: Point| menu.open_at(window, at))));
    }

    /// Stop opening a menu when `widget` is right-clicked.
    pub fn detach(widget: &dyn Widget) {
        widget.base().set_context(None);
    }

    /// Close the menu (and its submenus; a submenu closes alone).
    pub fn close(&self) {
        if let Some(window) = self.window() {
            window.close_layer(&self.0.base);
        }
        if let Some(parent) = self.parent() {
            parent.0.child.borrow_mut().take();
        }
    }

    pub fn is_open(&self) -> bool {
        self.window().is_some_and(|w| w.is_popup(&self.0.base))
    }

    /// The highlighted entry (counting separators and headers), if any.
    pub fn highlighted(&self) -> Option<usize> {
        self.0.highlighted.get()
    }

    fn window(&self) -> Option<Window> {
        self.0.window.borrow().get()
    }

    fn parent(&self) -> Option<Menu> {
        self.0.parent.borrow().upgrade().map(Menu)
    }

    fn bar(&self) -> Option<MenuBar> {
        self.0.bar.borrow().upgrade().map(MenuBar)
    }

    /// The menu at the top of this one's chain of parents.
    fn root(&self) -> Menu {
        let mut menu = self.clone();
        while let Some(parent) = menu.parent() {
            menu = parent;
        }
        menu
    }

    fn reset(&self, window: &Window, placement: MenuPlace) {
        *self.0.window.borrow_mut() = window.downgrade();
        self.0.placement.set(placement);
        self.0.highlighted.set(None);
        self.0.child.borrow_mut().take();
        self.0.rows.borrow_mut().clear();
        self.0.last_mouse.set(None);
        self.0.scroll.set(0.0);
        self.cancel_hover();
    }

    fn open_root(&self, window: &Window, placement: MenuPlace) {
        window.close_popup();
        self.reset(window, placement);
        *self.0.parent.borrow_mut() = Weak::new();
        *self.0.bar.borrow_mut() = Weak::new();
        window.push_layer(self, Layer::Menu);
    }

    /// The open submenu, if it is still open.
    fn open_child(&self) -> Option<Menu> {
        self.0.child.borrow().clone().filter(|c| c.is_open())
    }

    /// Open the submenu of entry `index` beside it, closing any other.
    fn open_submenu(&self, index: usize) -> Option<Menu> {
        let sub = self.0.entries.borrow().get(index)?.item()?.submenu.clone()?;
        if let Some(open) = self.open_child() {
            if Rc::ptr_eq(&open.0, &sub.0) {
                return Some(sub);
            }
            open.close();
        }
        let window = self.window()?;
        let row = self.0.rows.borrow().get(index).copied().unwrap_or_default();
        sub.reset(&window, MenuPlace::Beside(row));
        *sub.0.parent.borrow_mut() = Rc::downgrade(&self.0);
        window.push_layer(&sub, Layer::Menu);
        *self.0.child.borrow_mut() = Some(sub.clone());
        request_frame();
        Some(sub)
    }

    fn close_submenu(&self) {
        let child = self.0.child.borrow_mut().take();
        if let Some(child) = child {
            child.close();
            request_frame();
        }
    }

    /// Pick entry `index`: open its submenu, or close every menu, update
    /// its check mark and run its handlers.
    fn activate(&self, index: usize) {
        let item = match self.0.entries.borrow().get(index) {
            Some(Entry::Item(item)) if item.enabled => item.clone(),
            _ => return,
        };
        if item.submenu.is_some() {
            if let Some(sub) = self.open_submenu(index) {
                sub.0.highlighted.set(sub.step(None, true));
            }
            return;
        }
        self.root().close();
        let toggled = match item.check {
            Check::None => None,
            Check::Box(on) => Some(!on),
            Check::Radio(..) => Some(true),
        };
        if let Some(on) = toggled {
            self.set_checked(index, on);
            if let Some(f) = item.on_toggle {
                (f.borrow_mut())(on);
            }
        }
        if let Some(action) = item.action {
            (action.borrow_mut())();
        }
    }

    /// The next pickable entry after `from` (or before it, if not `down`),
    /// wrapping around. From `None`, the first (or last) one.
    fn step(&self, from: Option<usize>, down: bool) -> Option<usize> {
        let entries = self.0.entries.borrow();
        let len = entries.len();
        if len == 0 {
            return None;
        }
        let mut i = from;
        for _ in 0..len {
            let next = match (i, down) {
                (None, true) => 0,
                (None, false) => len - 1,
                (Some(i), true) => (i + 1) % len,
                (Some(i), false) => (i + len - 1) % len,
            };
            if entries[next].pickable() {
                return Some(next);
            }
            i = Some(next);
        }
        None
    }

    /// A letter was typed: pick the item whose mnemonic it is (or, if
    /// several share it, move to the next of them); otherwise move to the
    /// next item whose text starts with it. Returns whether any matched.
    fn type_letter(&self, c: char) -> bool {
        let c = c.to_lowercase().next().unwrap_or(c);
        let entries = self.0.entries.borrow();
        let len = entries.len();
        let start = self.0.highlighted.get().map_or(0, |i| i + 1);
        let order = (0..len).map(|k| (start + k) % len);
        let by_mnemonic: Vec<usize> = order
            .clone()
            .filter(|&i| entries[i].pickable() && entries[i].item().and_then(MenuItem::mnemonic) == Some(c))
            .collect();
        let found = match by_mnemonic.as_slice() {
            [only] => {
                let only = *only;
                drop(entries);
                self.0.highlighted.set(Some(only));
                self.activate(only);
                return true;
            }
            [first, ..] => Some(*first),
            [] => order.clone().find(|&i| {
                entries[i].pickable()
                    && entries[i]
                        .item()
                        .and_then(|item| item.text.chars().next())
                        .is_some_and(|f| f.to_lowercase().next() == Some(c))
            }),
        };
        drop(entries);
        if let Some(i) = found {
            self.0.highlighted.set(Some(i));
            self.reveal(i);
        }
        found.is_some()
    }

    fn entry_at(&self, p: Point) -> Option<usize> {
        if !self.rect().inset(1.0).contains(p) {
            return None;
        }
        self.0.rows.borrow().iter().position(|r| r.contains(p))
    }

    /// Scroll so entry `index` is in view.
    fn reveal(&self, index: usize) {
        let Some(row) = self.0.rows.borrow().get(index).copied() else {
            return;
        };
        let view = self.rect();
        let (top, bottom) = (view.y + PAD, view.y + view.h - PAD);
        let mut scroll = self.0.scroll.get();
        if row.y < top {
            scroll -= top - row.y;
        } else if row.y + row.h > bottom {
            scroll += row.y + row.h - bottom;
        }
        self.0.scroll.set(scroll.clamp(0.0, self.0.max_scroll.get()));
        request_frame();
    }

    /// The pointer is at `at` over this menu (`None`: not over it).
    ///
    /// The item under it is highlighted right away, but its submenu opens
    /// (or another one closes) only once the pointer has rested for
    /// `HOVER_DELAY`. While the pointer heads for the open submenu, across
    /// other items, nothing changes until it stops.
    fn pointer_at(&self, at: Option<Point>) {
        let Some(at) = at else {
            // Gone (perhaps into the submenu): open or close nothing.
            self.cancel_hover();
            self.0.last_mouse.set(None);
            return;
        };
        // React only when it moves, so it does not undo the arrow keys.
        let prev = self.0.last_mouse.replace(Some(at));
        if prev == Some(at) {
            return;
        }
        let Some(i) = self.entry_at(at) else {
            return;
        };
        if !self.aiming_at_submenu(prev, at) {
            // Still on the same item, already waiting: keep waiting.
            let waiting = self.0.hover_timer.borrow().is_some();
            if waiting && self.0.highlighted.get() == Some(i) {
                return;
            }
            let entries = self.0.entries.borrow();
            if entries[i].pickable() {
                self.0.highlighted.set(Some(i));
            } else if !entries[i].passive() {
                self.0.highlighted.set(None);
            }
            let sub = entries[i].item().and_then(|item| item.submenu.clone());
            drop(entries);
            let open = self.open_child();
            if let (Some(sub), Some(open)) = (sub, open) {
                if Rc::ptr_eq(&sub.0, &open.0) {
                    self.cancel_hover();
                    return;
                }
            }
        }
        let weak = Rc::downgrade(&self.0);
        let timer = timer::after(HOVER_DELAY, move || {
            if let Some(inner) = weak.upgrade() {
                Menu(inner).settle();
            }
        });
        if let Some(old) = self.0.hover_timer.replace(Some(timer)) {
            old.stop();
        }
    }

    fn cancel_hover(&self) {
        if let Some(timer) = self.0.hover_timer.take() {
            timer.stop();
        }
    }

    /// The pointer rested: act on the item under it.
    fn settle(&self) {
        self.0.hover_timer.take();
        let Some(i) = self.0.last_mouse.get().and_then(|p| self.entry_at(p)) else {
            return;
        };
        if !self.is_open() {
            return;
        }
        let entries = self.0.entries.borrow();
        let pickable = entries[i].pickable();
        let has_sub = entries[i].item().is_some_and(|i| i.submenu.is_some());
        let passive = entries[i].passive();
        drop(entries);
        if pickable {
            self.0.highlighted.set(Some(i));
            if has_sub {
                self.open_submenu(i);
            } else {
                self.close_submenu();
            }
        } else if !passive {
            self.0.highlighted.set(None);
            self.close_submenu();
        }
    }

    /// Whether the pointer, moving from `from` to `to`, is heading for the
    /// open submenu: `to` is inside the triangle between `from` and the
    /// submenu's near edge.
    fn aiming_at_submenu(&self, from: Option<Point>, to: Point) -> bool {
        let (Some(from), Some(sub)) = (from, self.open_child()) else {
            return false;
        };
        let sub = sub.rect();
        let x = if sub.x >= from.x { sub.x } else { sub.x + sub.w };
        let (a, b) = (Point::new(x, sub.y), Point::new(x, sub.y + sub.h));
        in_triangle(to, from, a, b)
    }

    /// Height of entry `e`'s row.
    fn entry_height(&self, e: &Entry) -> f32 {
        let (text_h, small_h) = (self.0.text_height.get(), self.0.small_height.get());
        match e {
            Entry::Item(i) if i.description.is_some() => text_h + small_h + 2.0 * ITEM_PAD_Y,
            Entry::Item(_) => text_h + 2.0 * ITEM_PAD_Y,
            Entry::Separator => SEPARATOR,
            Entry::Header(_) => small_h + ITEM_PAD_Y + 2.0,
        }
    }
}

/// Whether `p` is inside (or on the edge of) the triangle `a`, `b`, `c`.
fn in_triangle(p: Point, a: Point, b: Point, c: Point) -> bool {
    let side = |a: Point, b: Point| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
    let (d1, d2, d3) = (side(a, b), side(b, c), side(c, a));
    let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(neg && pos)
}

/// Text color of a red "danger" item.
const DANGER: Color = Color::rgb(0xF85149);

impl Widget for Menu {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let mut node = AccessNode::new(AccessRole::Menu).scroll_y(self.0.scroll.get(), self.0.max_scroll.get());
        let (entries, rows) = (self.0.entries.borrow(), self.0.rows.borrow());
        let count = entries.iter().filter_map(Entry::item).count();
        let open = self.open_child();
        let mut at = 0;
        for (i, (entry, rect)) in entries.iter().zip(rows.iter()).enumerate() {
            let item = match entry {
                Entry::Separator => continue,
                Entry::Header(title) => {
                    node.push_part(i as u64, AccessNode::new(AccessRole::Heading).name(title).rect(*rect));
                    continue;
                }
                Entry::Item(item) => item,
            };
            let role = match item.check {
                Check::None => AccessRole::MenuItem,
                Check::Box(_) => AccessRole::MenuItemCheckBox,
                Check::Radio(..) => AccessRole::MenuItemRadio,
            };
            let mut part = AccessNode::new(role)
                .name(&item.text)
                .description(item.description.clone().unwrap_or_default())
                .shortcut(item.shortcut.clone().unwrap_or_default())
                .rect(*rect)
                .disabled(!item.enabled)
                .position(at, count)
                .active(self.0.highlighted.get() == Some(i))
                .focusable()
                .clickable();
            if let Check::Box(on) | Check::Radio(_, on) = item.check {
                part = part.checked(on);
            }
            if let Some(sub) = &item.submenu {
                part = part.expanded(open.as_ref().is_some_and(|open| Rc::ptr_eq(&open.0, &sub.0)));
            }
            node.push_part(i as u64, part);
            at += 1;
        }
        Some(node)
    }

    fn access_action(&self, part: Option<u64>, action: &AccessAction) -> bool {
        let Some(i) = part.map(|p| p as usize) else { return false };
        self.cancel_hover();
        match action {
            AccessAction::Focus | AccessAction::ScrollIntoView => {
                self.0.highlighted.set(Some(i));
                self.reveal(i);
            }
            AccessAction::Click | AccessAction::Expand => {
                self.0.highlighted.set(Some(i));
                self.activate(i);
            }
            AccessAction::Collapse => self.close_submenu(),
            _ => return false,
        }
        true
    }

    /// `origin` and `constraints.max` are the window's content area; the
    /// menu places itself in it.
    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let t = theme::current();
        let font = t.font_size;
        let small = font * SMALL_SCALE;
        self.0.text_height.set(text.line_height(font));
        self.0.small_height.set(text.line_height(small));
        let entries = self.0.entries.borrow();
        let items = || entries.iter().filter_map(Entry::item);
        let icon_col = if items().any(|i| i.icon.is_some() || i.checkable()) { ICON_SIZE + ICON_GAP } else { 0.0 };
        let text_w = items()
            .map(|i| {
                let d = i.description.as_ref().map_or(0.0, |d| text.measure(d, small).w);
                text.measure(&i.text, font).w.max(d)
            })
            .chain(entries.iter().filter_map(|e| match e {
                Entry::Header(h) => Some(text.measure(h, small).w - icon_col),
                _ => None,
            }))
            .fold(0.0, f32::max);
        let shortcut_w =
            items().filter_map(|i| i.shortcut.as_ref()).map(|s| text.measure(s, font).w).fold(0.0, f32::max);
        let shortcut_col = if shortcut_w > 0.0 { SHORTCUT_GAP + shortcut_w } else { 0.0 };
        let arrow_col = if items().any(|i| i.submenu.is_some()) { SHORTCUT_GAP.min(16.0) + ARROW } else { 0.0 };
        let area = Rect::new(origin, constraints.max);
        let w = (2.0 * PAD + 2.0 * ITEM_PAD_X + icon_col + text_w + shortcut_col + arrow_col)
            .max(self.0.min_width.get())
            .min(area.w);
        let content_h: f32 = entries.iter().map(|e| self.entry_height(e)).sum::<f32>() + 2.0 * PAD;
        let max_h = self.0.max_height.get().unwrap_or(f32::INFINITY);
        let h = content_h.min(max_h).min(area.h);
        let size = Size::new(w, h);
        let origin = place(self.0.placement.get(), size, area);
        let rect = Rect::new(origin, size);
        self.0.base.set_rect(rect);
        self.0.max_scroll.set((content_h - h).max(0.0));
        let scroll = self.0.scroll.get().clamp(0.0, self.0.max_scroll.get());
        self.0.scroll.set(scroll);

        let mut rows = self.0.rows.borrow_mut();
        rows.clear();
        let mut y = rect.y + PAD - scroll;
        for e in entries.iter() {
            let h = self.entry_height(e);
            rows.push(Rect::new(Point::new(rect.x + PAD, y), Size::new(w - 2.0 * PAD, h)));
            y += h;
        }
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let rect = self.rect();
        if rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        self.pointer_at(input.mouse);

        canvas.fill_rounded_rect(
            Rect::new(Point::new(rect.x, rect.y + 2.0), Size::new(rect.w, rect.h)),
            t.radius,
            Color::rgba(0x000000, 60),
        );
        canvas.fill_rounded_rect(rect, t.radius, t.border);
        canvas.fill_rounded_rect(rect.inset(1.0), t.radius - 1.0, t.surface);

        let entries = self.0.entries.borrow();
        let rows = self.0.rows.borrow();
        let has_icons = entries.iter().filter_map(Entry::item).any(|i| i.icon.is_some() || i.checkable());
        let text_h = self.0.text_height.get();
        let small = t.font_size * SMALL_SCALE;
        canvas.with_clip(rect.inset(1.0), |canvas| {
            for (i, (entry, row)) in entries.iter().zip(rows.iter()).enumerate() {
                if row.y + row.h < rect.y || row.y > rect.y + rect.h {
                    continue;
                }
                let item = match entry {
                    Entry::Separator => {
                        let line = Rect::new(
                            Point::new(row.x + ITEM_PAD_X / 2.0, row.y + row.h / 2.0 - 0.5),
                            Size::new(row.w - ITEM_PAD_X, 1.0),
                        );
                        canvas.fill_rect(line, t.border);
                        continue;
                    }
                    Entry::Header(h) => {
                        let at = Point::new(row.x + ITEM_PAD_X, row.y + ITEM_PAD_Y);
                        canvas.draw_text(h, at, small, t.text_dim);
                        continue;
                    }
                    Entry::Item(item) => item,
                };
                if self.0.highlighted.get() == Some(i) && item.enabled {
                    canvas.fill_rounded_rect(*row, (t.radius - PAD).max(2.0), t.hover);
                }
                let color = match (item.enabled, item.danger) {
                    (false, _) => t.text_dim,
                    (true, true) => DANGER,
                    (true, false) => t.text,
                };
                let mut x = row.x + ITEM_PAD_X;
                let text_y =
                    if item.description.is_some() { row.y + ITEM_PAD_Y } else { row.y + (row.h - text_h) / 2.0 };
                if has_icons {
                    let area =
                        Rect::new(Point::new(x, text_y + (text_h - ICON_SIZE) / 2.0), Size::new(ICON_SIZE, ICON_SIZE));
                    match (&item.check, item.icon) {
                        (Check::Box(true), _) => icons::draw(canvas, Icon::Check, area, color),
                        (Check::Radio(_, true), _) => {
                            let dot = area.inset(ICON_SIZE / 2.0 - 3.5);
                            canvas.fill_rounded_rect(dot, dot.w / 2.0, color);
                        }
                        (Check::None, Some(icon)) => icons::draw(canvas, icon, area, color),
                        _ => {}
                    }
                    x += ICON_SIZE + ICON_GAP;
                }
                match item.mnemonic {
                    Some((index, _)) => {
                        draw_mnemonic(canvas, &item.text, index, Point::new(x, text_y), t.font_size, color)
                    }
                    None => canvas.draw_text(&item.text, Point::new(x, text_y), t.font_size, color),
                }
                if let Some(d) = &item.description {
                    canvas.draw_text(d, Point::new(x, text_y + text_h), small, t.text_dim);
                }
                let mut right = row.x + row.w - ITEM_PAD_X;
                if item.submenu.is_some() {
                    let area =
                        Rect::new(Point::new(right - ARROW, text_y + (text_h - ARROW) / 2.0), Size::new(ARROW, ARROW));
                    icons::draw(canvas, Icon::ChevronRight, area, t.text_dim);
                    right -= ARROW + ITEM_PAD_X;
                }
                if let Some(hint) = &item.shortcut {
                    let w = canvas.text().measure(hint, t.font_size).w;
                    canvas.draw_text(hint, Point::new(right - w, text_y), t.font_size, t.text_dim);
                }
            }
            // A thin bar on the right shows where a scrolling menu is.
            let max = self.0.max_scroll.get();
            if max > 0.0 {
                let track = rect.h - 2.0 * PAD;
                let thumb = (track * rect.h / (rect.h + max)).max(16.0);
                let y = rect.y + PAD + (track - thumb) * self.0.scroll.get() / max;
                let bar =
                    Rect::new(Point::new(rect.x + rect.w - PAD / 2.0 - SCROLL_BAR, y), Size::new(SCROLL_BAR, thumb));
                canvas.fill_rounded_rect(bar, SCROLL_BAR / 2.0, t.text_dim);
            }
        });
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let (Some(a), Some(b)) = (self.entry_at(press), self.entry_at(release)) else {
            return;
        };
        if a == b {
            let menu = self.clone();
            out.push(Box::new(move || menu.activate(b)));
        }
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        let max = self.0.max_scroll.get();
        if max <= 0.0 || !self.rect().contains(at) {
            return false;
        }
        self.0.scroll.set((self.0.scroll.get() - delta).clamp(0.0, max));
        // The rows move under the pointer: highlight afresh.
        self.0.last_mouse.set(None);
        request_frame();
        true
    }

    fn key(&self, key: &Key) -> bool {
        self.cancel_hover();
        let highlighted = self.0.highlighted.get();
        let has_sub = |i: Option<usize>| {
            i.and_then(|i| self.0.entries.borrow().get(i)?.item().map(|i| i.submenu.is_some())).unwrap_or(false)
        };
        let moved = |i: Option<usize>| {
            self.0.highlighted.set(i);
            if let Some(i) = i {
                self.reveal(i);
            }
        };
        match key {
            Key::Down | Key::Up => moved(self.step(highlighted, *key == Key::Down)),
            Key::Home => moved(self.step(None, true)),
            Key::End => moved(self.step(None, false)),
            Key::Enter => {
                if let Some(i) = highlighted {
                    self.activate(i);
                }
            }
            Key::Text(s) if s == " " => {
                if let Some(i) = highlighted {
                    self.activate(i);
                }
            }
            Key::Right if has_sub(highlighted) => {
                if let Some(i) = highlighted {
                    self.activate(i);
                }
            }
            // Past the edge of a menu from a menu bar: its next menu.
            Key::Right => {
                let root = self.root();
                if let Some(bar) = root.bar() {
                    bar.step_open(&root, true);
                }
            }
            Key::Left if self.parent().is_some() => self.close(),
            Key::Left => {
                if let Some(bar) = self.bar() {
                    bar.step_open(self, false);
                }
            }
            Key::Escape => self.close(),
            Key::Text(s) => {
                if let Some(c) = s.chars().next() {
                    self.type_letter(c);
                }
            }
            _ => return false,
        }
        true
    }
}

/// Where a menu of `size` goes for `placement`, kept inside `area`.
fn place(placement: MenuPlace, size: Size, area: Rect) -> Point {
    let (left, top) = (area.x + MARGIN, area.y + MARGIN);
    let right = area.x + area.w - MARGIN;
    let bottom = area.y + area.h - MARGIN;
    let (x, y) = match placement {
        MenuPlace::At(p) => {
            let x = if p.x + size.w > right { p.x - size.w } else { p.x };
            let y = if p.y + size.h > bottom { p.y - size.h } else { p.y };
            (x, y)
        }
        MenuPlace::Below(r) => {
            let below = r.y + r.h + MARGIN;
            let y = if below + size.h > bottom && r.y - top > bottom - below { r.y - MARGIN - size.h } else { below };
            (r.x, y)
        }
        MenuPlace::Beside(row) => {
            // Line the submenu's first item up with the parent's row.
            let after = row.x + row.w + PAD;
            let x = if after + size.w > right { row.x - PAD - size.w } else { after };
            (x, row.y - PAD)
        }
    };
    // Clamp, preferring the top-left corner if it does not fit at all.
    let x = x.min(right - size.w).max(left.min(area.x + area.w - size.w).max(area.x));
    let y = y.min(bottom - size.h).max(top.min(area.y + area.h - size.h).max(area.y));
    Point::new(x, y)
}

/// A row of menu titles along the top of a window: "File", "Edit", ...
///
/// ```ignore
/// let bar = MenuBar::new()
///     .menu("&File", Menu::new().item(MenuItem::new("&New").on_click(|| new_file())))
///     .menu("&Edit", Menu::new().item(MenuItem::new("&Undo")));
/// stack.add(&bar);
/// ```
///
/// Clicking a title opens its menu below it; while one is open, moving the
/// pointer to another title opens that one instead, and Left/Right in the
/// menu move to the next menu. With focus (Tab), Left/Right move between
/// titles, Down, Enter or Space open one, and typing a title's mnemonic
/// (the letter after `&`) opens it.
///
/// Cloning gives another handle to the same bar, not a copy.
#[derive(Clone)]
pub struct MenuBar(Rc<BarInner>);

/// A menu of the bar: its title (without `&`), its mnemonic and the menu.
type BarMenu = (String, Option<(usize, char)>, Menu);

struct BarInner {
    base: WidgetBase,
    menus: RefCell<Vec<BarMenu>>,
    /// Each title's rect, from the last layout.
    titles: RefCell<Vec<Rect>>,
    /// The title picked with the keyboard while the bar has focus.
    current: Cell<Option<usize>>,
    text_height: Cell<f32>,
}

impl Default for MenuBar {
    fn default() -> Self {
        MenuBar::new()
    }
}

impl MenuBar {
    pub fn new() -> Self {
        MenuBar(Rc::new(BarInner {
            base: WidgetBase::default(),
            menus: RefCell::new(Vec::new()),
            titles: RefCell::new(Vec::new()),
            current: Cell::new(None),
            text_height: Cell::new(0.0),
        }))
    }

    /// Add a menu under `title`, for `MenuBar::new().menu(..).menu(..)`.
    pub fn menu(self, title: impl Into<String>, menu: Menu) -> Self {
        self.add_menu(title, menu);
        self
    }

    pub fn add_menu(&self, title: impl Into<String>, menu: Menu) {
        let (title, mnemonic) = parse_mnemonic(&title.into());
        self.0.menus.borrow_mut().push((title, mnemonic, menu));
    }

    /// Number of menus.
    pub fn count(&self) -> usize {
        self.0.menus.borrow().len()
    }

    /// The menu at `index`, e.g. to add items to it later.
    pub fn get(&self, index: usize) -> Option<Menu> {
        self.0.menus.borrow().get(index).map(|(_, _, m)| m.clone())
    }

    /// Which menu is open, if any.
    pub fn open_index(&self) -> Option<usize> {
        self.0.menus.borrow().iter().position(|(_, _, m)| m.is_open())
    }

    /// Open menu `index` below its title, with its first item highlighted
    /// if `highlight_first`. Does nothing if the bar is not in a window.
    pub fn open(&self, index: usize, highlight_first: bool) {
        let Some(window) = self.find_window() else { return };
        let Some(menu) = self.get(index) else { return };
        let title = self.0.titles.borrow().get(index).copied().unwrap_or(self.rect());
        menu.open_root(&window, MenuPlace::Below(title));
        *menu.0.bar.borrow_mut() = Rc::downgrade(&self.0);
        if highlight_first {
            menu.0.highlighted.set(menu.step(None, true));
        }
        self.0.current.set(Some(index));
        request_frame();
    }

    /// From the open `menu`, open the next (or previous) one, wrapping.
    fn step_open(&self, menu: &Menu, forward: bool) {
        let n = self.count();
        let Some(i) = self.0.menus.borrow().iter().position(|(_, _, m)| Rc::ptr_eq(&m.0, &menu.0)) else {
            return;
        };
        if n > 1 {
            self.open(if forward { (i + 1) % n } else { (i + n - 1) % n }, true);
        }
    }

    fn title_at(&self, p: Point) -> Option<usize> {
        self.0.titles.borrow().iter().position(|r| r.contains(p))
    }
}

impl Widget for MenuBar {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let mut node = AccessNode::new(AccessRole::MenuBar).axis(Axis::Horizontal);
        let open = self.open_index();
        let count = self.count();
        for (i, ((title, _, _), rect)) in self.0.menus.borrow().iter().zip(self.0.titles.borrow().iter()).enumerate() {
            let part = AccessNode::new(AccessRole::MenuItem)
                .name(title)
                .rect(*rect)
                .position(i, count)
                .expanded(open == Some(i))
                .active(self.0.current.get() == Some(i))
                .focusable()
                .clickable();
            node.push_part(i as u64, part);
        }
        Some(node)
    }

    fn access_action(&self, part: Option<u64>, action: &AccessAction) -> bool {
        let Some(i) = part.map(|p| p as usize) else { return false };
        match action {
            AccessAction::Click | AccessAction::Expand => self.open(i, true),
            AccessAction::Focus => {
                self.0.current.set(Some(i));
                self.focus();
            }
            _ => return false,
        }
        true
    }

    /// As wide as its titles, or the width it is given if more.
    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let font = theme::current().font_size;
        let text_h = text.line_height(font);
        self.0.text_height.set(text_h);
        let h = text_h + 2.0 * BAR_PAD_Y;
        let mut titles = self.0.titles.borrow_mut();
        titles.clear();
        let mut x = origin.x;
        for (title, _, _) in self.0.menus.borrow().iter() {
            let w = text.measure(title, font).w + 2.0 * BAR_PAD_X;
            titles.push(Rect::new(Point::new(x, origin.y), Size::new(w, h)));
            x += w;
        }
        let size = constraints.constrain(Size::new(x - origin.x, h));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let rect = self.rect();
        canvas.fill_rect(rect, t.surface);
        canvas.fill_rect(Rect::new(Point::new(rect.x, rect.y + rect.h - 1.0), Size::new(rect.w, 1.0)), t.border);
        let open = self.open_index();
        let hovered = input.mouse.and_then(|p| self.title_at(p));
        // While a menu is open, pointing at another title opens its menu.
        if let (Some(o), Some(h)) = (open, hovered) {
            if o != h {
                self.open(h, false);
            }
        }
        let open = self.open_index();
        let focused = self.has_focus();
        let text_h = self.0.text_height.get();
        let menus = self.0.menus.borrow();
        for (i, ((title, mnemonic, _), r)) in menus.iter().zip(self.0.titles.borrow().iter()).enumerate() {
            let lit = open == Some(i) || (open.is_none() && hovered == Some(i));
            let keyed = focused && open.is_none() && self.0.current.get() == Some(i);
            if lit || keyed {
                let fill = if open == Some(i) { t.hover } else { t.border };
                canvas.fill_rounded_rect(r.inset(2.0), (t.radius - 2.0).max(2.0), fill);
            }
            let at = Point::new(r.x + BAR_PAD_X, r.y + (r.h - text_h) / 2.0);
            match mnemonic {
                Some((index, _)) => draw_mnemonic(canvas, title, *index, at, t.font_size, t.text),
                None => canvas.draw_text(title, at, t.font_size, t.text),
            }
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let Some(i) = self.title_at(press).filter(|&i| self.title_at(release) == Some(i)) else {
            return;
        };
        let bar = self.clone();
        out.push(Box::new(move || bar.open(i, false)));
    }

    fn key(&self, key: &Key) -> bool {
        let n = self.count();
        if n == 0 {
            return false;
        }
        let current = self.0.current.get().filter(|&i| i < n);
        match key {
            Key::Right => self.0.current.set(Some(current.map_or(0, |i| (i + 1) % n))),
            Key::Left => self.0.current.set(Some(current.map_or(n - 1, |i| (i + n - 1) % n))),
            Key::Home => self.0.current.set(Some(0)),
            Key::End => self.0.current.set(Some(n - 1)),
            Key::Down | Key::Enter => self.open(current.unwrap_or(0), true),
            Key::Text(s) if s == " " => self.open(current.unwrap_or(0), true),
            Key::Text(s) => {
                let Some(c) = s.chars().next().and_then(|c| c.to_lowercase().next()) else {
                    return false;
                };
                let found = self.0.menus.borrow().iter().position(|(_, m, _)| m.map(|(_, k)| k) == Some(c));
                match found {
                    Some(i) => self.open(i, true),
                    None => return false,
                }
            }
            _ => return false,
        }
        true
    }

    fn focusable(&self) -> bool {
        self.count() > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    fn counter() -> (Rc<Cell<u32>>, impl FnMut() + 'static) {
        let n = Rc::new(Cell::new(0));
        let m = n.clone();
        (n, move || m.set(m.get() + 1))
    }

    #[test]
    fn keys_skip_separators_and_disabled_items() {
        let window = Window::new("test");
        let (copied, copy) = counter();
        let menu = Menu::new()
            .item(MenuItem::new("Cut").enabled(false))
            .item(MenuItem::new("Copy").shortcut("Ctrl+C").on_click(copy))
            .separator()
            .item(MenuItem::new("Paste"));
        menu.open_at(&window, Point::new(10.0, 10.0));
        assert!(menu.is_open());

        menu.key(&Key::Down);
        assert_eq!(menu.highlighted(), Some(1));
        menu.key(&Key::Down);
        assert_eq!(menu.highlighted(), Some(3));
        menu.key(&Key::Down); // wraps, skipping "Cut"
        assert_eq!(menu.highlighted(), Some(1));
        menu.key(&Key::Up);
        assert_eq!(menu.highlighted(), Some(3));
        menu.key(&Key::Up);
        menu.key(&Key::Enter);
        assert_eq!(copied.get(), 1);
        assert!(!menu.is_open());

        menu.open_at(&window, Point::ZERO);
        assert_eq!(menu.highlighted(), None);
        menu.key(&Key::Escape);
        assert!(!menu.is_open());
    }

    #[test]
    fn mnemonics_are_parsed() {
        assert_eq!(parse_mnemonic("&File"), ("File".to_string(), Some((0, 'f'))));
        assert_eq!(parse_mnemonic("Save &As"), ("Save As".to_string(), Some((5, 'a'))));
        assert_eq!(parse_mnemonic("R&&D"), ("R&D".to_string(), None));
        assert_eq!(parse_mnemonic("Plain"), ("Plain".to_string(), None));
        assert_eq!(MenuItem::new("E&xit").text(), "Exit");
        assert_eq!(MenuItem::new("E&xit").mnemonic(), Some('x'));
    }

    #[test]
    fn letters_pick_by_mnemonic_or_jump_by_first_letter() {
        let window = Window::new("test");
        let (saved, save) = counter();
        let menu = Menu::new()
            .item(MenuItem::new("New"))
            .item(MenuItem::new("Open"))
            .item(MenuItem::new("Save &As").on_click(save))
            .item(MenuItem::new("Options"));
        menu.open_at(&window, Point::ZERO);
        // No mnemonic "o": jump between items starting with it.
        menu.key(&Key::Text("o".into()));
        assert_eq!(menu.highlighted(), Some(1));
        menu.key(&Key::Text("O".into()));
        assert_eq!(menu.highlighted(), Some(3));
        assert!(menu.is_open());
        // A mnemonic picks its item at once.
        menu.key(&Key::Text("a".into()));
        assert_eq!(saved.get(), 1);
        assert!(!menu.is_open());
    }

    #[test]
    fn check_and_radio_items() {
        let window = Window::new("test");
        let seen = Rc::new(RefCell::new(Vec::new()));
        let s = seen.clone();
        let menu = Menu::new()
            .item(MenuItem::new("Wrap").checked(false).on_toggle(move |on| s.borrow_mut().push(on)))
            .header("Size")
            .item(MenuItem::new("Small").radio("size", true))
            .item(MenuItem::new("Large").radio("size", false));
        menu.open_at(&window, Point::ZERO);
        menu.key(&Key::Enter); // nothing highlighted
        menu.key(&Key::Down);
        menu.key(&Key::Enter);
        assert!(menu.is_checked(0));
        menu.open_at(&window, Point::ZERO);
        menu.key(&Key::Down);
        menu.key(&Key::Enter);
        assert!(!menu.is_checked(0));
        assert_eq!(*seen.borrow(), vec![true, false]);

        // Headers are skipped by the keys.
        menu.open_at(&window, Point::ZERO);
        menu.key(&Key::End);
        assert_eq!(menu.highlighted(), Some(3));
        menu.key(&Key::Enter);
        assert!(menu.is_checked(3) && !menu.is_checked(2));
        assert_eq!(menu.radio_selected("size").as_deref(), Some("Large"));
        menu.set_checked(2, true);
        assert!(menu.is_checked(2) && !menu.is_checked(3));
    }

    #[test]
    fn tall_menus_scroll() {
        let Ok(text) = Text::load_default() else { return };
        let window = Window::new("test");
        let menu = Menu::new().max_height(100.0);
        for i in 0..30 {
            menu.add_item(MenuItem::new(format!("Item {i}")));
        }
        menu.open_at(&window, Point::ZERO);
        let loose = Constraints::loose(Size::new(800.0, 600.0));
        menu.layout(&text, Point::ZERO, loose);
        assert_eq!(menu.rect().h, 100.0);
        assert!(menu.0.max_scroll.get() > 0.0);
        // End scrolls the last item into view.
        menu.key(&Key::End);
        menu.layout(&text, Point::ZERO, loose);
        let last = menu.0.rows.borrow()[29];
        let r = menu.rect();
        assert!(last.y + last.h <= r.y + r.h + 0.01);
        // The wheel scrolls back.
        assert!(menu.scroll(Point::new(r.x + 5.0, r.y + 5.0), 10_000.0));
        assert_eq!(menu.0.scroll.get(), 0.0);
    }

    #[test]
    fn menu_bar_opens_and_moves_between_menus() {
        let Ok(text) = Text::load_default() else { return };
        let window = Window::new("test");
        let file = Menu::new().item(MenuItem::new("New"));
        let edit = Menu::new().item(MenuItem::new("Undo"));
        let bar = MenuBar::new().menu("&File", file.clone()).menu("&Edit", edit.clone());
        window.add(&bar);
        window.begin_layout();
        window.content().layout(&text, Point::ZERO, Constraints::tight(Size::new(400.0, 300.0)));
        let titles = bar.0.titles.borrow().clone();
        assert_eq!(titles.len(), 2);
        assert!(titles[1].x >= titles[0].x + titles[0].w);

        let at = Point::new(titles[0].x + 2.0, titles[0].y + 2.0);
        let mut actions = Vec::new();
        bar.click(at, at, &mut actions);
        actions.into_iter().for_each(|a| a());
        assert!(file.is_open());
        assert_eq!(bar.open_index(), Some(0));
        // Right in the menu moves to the next one.
        file.key(&Key::Right);
        assert!(edit.is_open() && !file.is_open());
        edit.key(&Key::Left);
        assert!(file.is_open());
        file.key(&Key::Escape);
        assert_eq!(bar.open_index(), None);
        // Mnemonic with the bar focused.
        assert!(bar.key(&Key::Text("e".into())));
        assert!(edit.is_open());
        assert_eq!(edit.highlighted(), Some(0));
    }

    #[test]
    fn submenus_open_and_close() {
        let window = Window::new("test");
        let (picked, pick) = counter();
        let sub = Menu::new().item(MenuItem::new("Deep").on_click(pick));
        let menu = Menu::new().item(MenuItem::new("Top")).item(MenuItem::new("More").submenu(sub.clone()));
        menu.open_at(&window, Point::ZERO);
        menu.key(&Key::End);
        menu.key(&Key::Right);
        assert!(sub.is_open());
        assert_eq!(sub.highlighted(), Some(0));
        sub.key(&Key::Left);
        assert!(!sub.is_open() && menu.is_open());

        menu.key(&Key::Enter);
        assert!(sub.is_open());
        sub.key(&Key::Enter);
        assert_eq!(picked.get(), 1);
        assert!(!sub.is_open() && !menu.is_open());
    }

    #[test]
    fn a_press_outside_closes_the_whole_menu() {
        let Ok(text) = Text::load_default() else { return };
        let window = Window::new("test");
        let sub = Menu::new().item(MenuItem::new("Deep"));
        let menu = Menu::new().item(MenuItem::new("More").submenu(sub.clone()));
        menu.open_at(&window, Point::new(5.0, 5.0));
        let loose = Constraints::loose(Size::new(800.0, 600.0));
        menu.layout(&text, Point::ZERO, loose);
        menu.key(&Key::Down);
        menu.key(&Key::Enter);
        assert!(sub.is_open());
        sub.layout(&text, Point::ZERO, loose);
        assert!(sub.rect().x >= menu.rect().x + menu.rect().w);

        // Inside the parent: only the submenu closes.
        let r = menu.rect();
        assert!(matches!(
            window.press_target(Point::new(r.x + 3.0, r.y + 3.0)),
            crate::ui::window::PressTarget::Layer(..)
        ));
        assert!(!sub.is_open() && menu.is_open());
        assert!(matches!(window.press_target(Point::new(700.0, 500.0)), crate::ui::window::PressTarget::Blocked));
        assert!(!menu.is_open());
    }

    #[test]
    fn submenus_open_after_a_hover_delay_and_survive_aiming() {
        let Ok(text) = Text::load_default() else { return };
        let window = Window::new("test");
        let sub = Menu::new().item(MenuItem::new("x")).item(MenuItem::new("y")).item(MenuItem::new("z"));
        let menu = Menu::new()
            .item(MenuItem::new("A"))
            .item(MenuItem::new("More").submenu(sub.clone()))
            .item(MenuItem::new("B"));
        menu.open_at(&window, Point::new(5.0, 5.0));
        let loose = Constraints::loose(Size::new(800.0, 600.0));
        menu.layout(&text, Point::ZERO, loose);
        let rows = menu.0.rows.borrow().clone();
        let center = |r: Rect| Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
        let later = || timer::run_due(crate::ui::animation::now() + Duration::from_secs(1));

        // Hovering highlights at once, but the submenu waits.
        menu.pointer_at(Some(center(rows[1])));
        assert_eq!(menu.highlighted(), Some(1));
        assert!(!sub.is_open());
        later();
        assert!(sub.is_open());
        sub.layout(&text, Point::ZERO, loose);

        // Leaving before the delay cancels it.
        menu.pointer_at(Some(center(rows[0])));
        menu.pointer_at(None);
        later();
        assert!(sub.is_open());

        // Heading for the submenu across "B" changes nothing...
        menu.pointer_at(Some(center(rows[1])));
        let r = menu.rect();
        menu.pointer_at(Some(Point::new(r.x + r.w - PAD - 2.0, center(rows[2]).y)));
        assert_eq!(menu.highlighted(), Some(1));
        assert!(sub.is_open());
        // ...unless the pointer stops there.
        later();
        assert_eq!(menu.highlighted(), Some(2));
        assert!(!sub.is_open());
    }

    #[test]
    fn triangle_test() {
        let (a, b, c) = (Point::new(0.0, 0.0), Point::new(10.0, -10.0), Point::new(10.0, 10.0));
        assert!(in_triangle(Point::new(5.0, 2.0), a, b, c));
        assert!(!in_triangle(Point::new(5.0, 8.0), a, b, c));
        assert!(!in_triangle(Point::new(-1.0, 0.0), a, b, c));
    }

    #[test]
    fn stays_inside_the_window() {
        let area = Rect::new(Point::ZERO, Size::new(300.0, 200.0));
        let size = Size::new(120.0, 80.0);
        let p = place(MenuPlace::At(Point::new(290.0, 190.0)), size, area);
        assert_eq!((p.x, p.y), (170.0, 110.0)); // flipped left and up
        let p = place(MenuPlace::At(Point::new(10.0, 10.0)), size, area);
        assert_eq!((p.x, p.y), (10.0, 10.0));
        // Below a widget at the bottom: opens above it.
        let button = Rect::new(Point::new(250.0, 170.0), Size::new(40.0, 20.0));
        let p = place(MenuPlace::Below(button), size, area);
        assert!(p.y + size.h <= button.y && p.x + size.w <= 300.0);
        // Too big: pinned to the top-left.
        let p = place(MenuPlace::At(Point::new(50.0, 50.0)), Size::new(400.0, 300.0), area);
        assert_eq!((p.x, p.y), (0.0, 0.0));
    }

    #[test]
    fn right_click_finds_the_attached_menu() {
        let Ok(text) = Text::load_default() else { return };
        let window = Window::new("test");
        let target = Button::new("Right-click me");
        window.add(&target);
        let menu = Menu::new().item(MenuItem::new("Hello"));
        menu.attach(&target);
        window.begin_layout();
        window.content().layout(&text, Point::ZERO, Constraints::tight(Size::new(400.0, 300.0)));
        let r = target.rect();
        let at = Point::new(r.x + 2.0, r.y + 2.0);
        let open = window.context_at(at).expect("menu attached");
        open(&window, at);
        assert!(menu.is_open());
        assert!(window.context_at(Point::new(390.0, 290.0)).is_none());
        assert!(!menu.is_open()); // the press outside closed it
    }
}
