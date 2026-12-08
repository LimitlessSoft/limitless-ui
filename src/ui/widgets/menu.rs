use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::animation::request_frame;
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::timer::{self, Timer};
use crate::ui::widget::{Action, Constraints, Input, Key, Widget, WidgetBase};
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

type ActionFn = Rc<RefCell<dyn FnMut()>>;

/// One entry of a `Menu`.
///
/// ```ignore
/// MenuItem::new("Copy").icon(Icon::Info).shortcut("Ctrl+C").on_click(|| copy())
/// MenuItem::new("Paste").enabled(false)
/// MenuItem::new("Recent").submenu(Menu::new().item(MenuItem::new("a.txt")))
/// ```
#[derive(Clone)]
pub struct MenuItem {
    text: String,
    icon: Option<Icon>,
    shortcut: Option<String>,
    enabled: bool,
    action: Option<ActionFn>,
    submenu: Option<Menu>,
}

impl MenuItem {
    pub fn new(text: impl Into<String>) -> Self {
        MenuItem {
            text: text.into(),
            icon: None,
            shortcut: None,
            enabled: true,
            action: None,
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

    /// A disabled item is greyed out and cannot be picked.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// What to do when the item is picked (after the menu closes).
    pub fn on_click(mut self, f: impl FnMut() + 'static) -> Self {
        self.action = Some(Rc::new(RefCell::new(f)));
        self
    }

    /// Open `menu` beside this item when it is hovered or picked.
    pub fn submenu(mut self, menu: Menu) -> Self {
        self.submenu = Some(menu);
        self
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }
}

#[derive(Clone)]
enum Entry {
    Item(MenuItem),
    Separator,
}

impl Entry {
    fn item(&self) -> Option<&MenuItem> {
        match self {
            Entry::Item(item) => Some(item),
            Entry::Separator => None,
        }
    }

    /// Whether it can be highlighted and picked.
    fn pickable(&self) -> bool {
        self.item().is_some_and(|i| i.enabled)
    }
}

/// Where a menu opens.
#[derive(Clone, Copy, Debug)]
enum Placement {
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
///     .item(MenuItem::new("Cut").shortcut("Ctrl+X").on_click(|| cut()))
///     .item(MenuItem::new("Copy").shortcut("Ctrl+C").on_click(|| copy()))
///     .item(MenuItem::new("Paste").enabled(false))
///     .separator()
///     .item(MenuItem::new("More").submenu(Menu::new().item(MenuItem::new("Select all"))));
///
/// // On right-click:
/// menu.attach(&text_area);
/// // Or below a button:
/// button.on_click(move |b| menu.open_below(b));
/// ```
///
/// Up/Down move through the items, Enter or Space picks one, Right opens a
/// submenu and Left closes it, Escape closes the menu. A click outside it
/// closes it too. It stays inside the window, flipping to the other side
/// of the point or widget where there is no room.
///
/// Cloning gives another handle to the same menu, not a copy.
#[derive(Clone)]
pub struct Menu(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    entries: RefCell<Vec<Entry>>,
    /// The item under the pointer or picked with the arrow keys.
    highlighted: Cell<Option<usize>>,
    placement: Cell<Placement>,
    window: RefCell<WindowRef>,
    /// The menu this one is a submenu of, while open as one.
    parent: RefCell<Weak<Inner>>,
    /// The open submenu, if any.
    child: RefCell<Option<Menu>>,
    /// Each entry's row, from the last layout.
    rows: RefCell<Vec<Rect>>,
    /// Pointer position last seen in `paint`, to react only when it moves.
    last_mouse: Cell<Option<Point>>,
    /// Opens or closes a submenu once the pointer has rested on an item.
    hover_timer: RefCell<Option<Timer>>,
    text_height: Cell<f32>,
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
            placement: Cell::new(Placement::At(Point::ZERO)),
            window: RefCell::new(WindowRef::default()),
            parent: RefCell::new(Weak::new()),
            child: RefCell::new(None),
            rows: RefCell::new(Vec::new()),
            last_mouse: Cell::new(None),
            hover_timer: RefCell::new(None),
            text_height: Cell::new(0.0),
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

    pub fn add_item(&self, item: MenuItem) {
        self.0.entries.borrow_mut().push(Entry::Item(item));
    }

    pub fn add_separator(&self) {
        self.0.entries.borrow_mut().push(Entry::Separator);
    }

    /// Remove every item and separator.
    pub fn clear(&self) {
        self.0.entries.borrow_mut().clear();
        self.0.highlighted.set(None);
    }

    /// Number of entries, separators included.
    pub fn count(&self) -> usize {
        self.0.entries.borrow().len()
    }

    /// Enable or disable entry `index` (counting separators).
    pub fn set_enabled(&self, index: usize, enabled: bool) {
        if let Some(Entry::Item(item)) = self.0.entries.borrow_mut().get_mut(index) {
            item.enabled = enabled;
        }
    }

    /// Open the menu in `window` with its top-left corner at `at`.
    pub fn open_at(&self, window: &Window, at: Point) {
        self.open_root(window, Placement::At(at));
    }

    /// Open the menu below `widget` (above it if there is no room below).
    /// Does nothing if the widget is not in a window.
    pub fn open_below(&self, widget: &dyn Widget) {
        if let Some(window) = widget.find_window() {
            self.open_root(&window, Placement::Below(widget.rect()));
        }
    }

    /// Open this menu at the pointer when `widget` is right-clicked.
    /// The widget keeps the menu alive.
    pub fn attach(&self, widget: &dyn Widget) {
        let menu = self.clone();
        widget
            .base()
            .set_context(Some(Rc::new(move |window: &Window, at: Point| {
                menu.open_at(window, at)
            })));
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

    /// The highlighted entry (counting separators), if any.
    pub fn highlighted(&self) -> Option<usize> {
        self.0.highlighted.get()
    }

    fn window(&self) -> Option<Window> {
        self.0.window.borrow().get()
    }

    fn parent(&self) -> Option<Menu> {
        self.0.parent.borrow().upgrade().map(Menu)
    }

    /// The menu at the top of this one's chain of parents.
    fn root(&self) -> Menu {
        let mut menu = self.clone();
        while let Some(parent) = menu.parent() {
            menu = parent;
        }
        menu
    }

    fn reset(&self, window: &Window, placement: Placement) {
        *self.0.window.borrow_mut() = window.downgrade();
        self.0.placement.set(placement);
        self.0.highlighted.set(None);
        self.0.child.borrow_mut().take();
        self.0.rows.borrow_mut().clear();
        self.0.last_mouse.set(None);
        self.cancel_hover();
    }

    fn open_root(&self, window: &Window, placement: Placement) {
        window.close_popup();
        self.reset(window, placement);
        *self.0.parent.borrow_mut() = Weak::new();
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
        sub.reset(&window, Placement::Beside(row));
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

    /// Pick entry `index`: open its submenu, or close every menu and run
    /// its action.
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

    fn entry_at(&self, p: Point) -> Option<usize> {
        self.0.rows.borrow().iter().position(|r| r.contains(p))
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
            } else if !matches!(entries[i], Entry::Separator) {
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
        let separator = matches!(entries[i], Entry::Separator);
        drop(entries);
        if pickable {
            self.0.highlighted.set(Some(i));
            if has_sub {
                self.open_submenu(i);
            } else {
                self.close_submenu();
            }
        } else if !separator {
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
}

/// Whether `p` is inside (or on the edge of) the triangle `a`, `b`, `c`.
fn in_triangle(p: Point, a: Point, b: Point, c: Point) -> bool {
    let side = |a: Point, b: Point| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
    let (d1, d2, d3) = (side(a, b), side(b, c), side(c, a));
    let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(neg && pos)
}

impl Widget for Menu {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    /// `origin` and `constraints.max` are the window's content area; the
    /// menu places itself in it.
    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let t = theme::current();
        let font = t.font_size;
        let text_h = text.line_height(font);
        self.0.text_height.set(text_h);
        let row_h = text_h + 2.0 * ITEM_PAD_Y;
        let entries = self.0.entries.borrow();
        let items = || entries.iter().filter_map(Entry::item);
        let icon_col = if items().any(|i| i.icon.is_some()) {
            ICON_SIZE + ICON_GAP
        } else {
            0.0
        };
        let text_w = items().map(|i| text.measure(&i.text, font).w).fold(0.0, f32::max);
        let shortcut_w = items()
            .filter_map(|i| i.shortcut.as_ref())
            .map(|s| text.measure(s, font).w)
            .fold(0.0, f32::max);
        let shortcut_col = if shortcut_w > 0.0 { SHORTCUT_GAP + shortcut_w } else { 0.0 };
        let arrow_col = if items().any(|i| i.submenu.is_some()) {
            SHORTCUT_GAP.min(16.0) + ARROW
        } else {
            0.0
        };
        let area = Rect::new(origin, constraints.max);
        let w = (2.0 * PAD + 2.0 * ITEM_PAD_X + icon_col + text_w + shortcut_col + arrow_col)
            .max(MIN_WIDTH)
            .min(area.w);
        let content_h: f32 = entries
            .iter()
            .map(|e| match e {
                Entry::Item(_) => row_h,
                Entry::Separator => SEPARATOR,
            })
            .sum();
        let h = (content_h + 2.0 * PAD).min(area.h);
        let size = Size::new(w, h);
        let origin = place(self.0.placement.get(), size, area);
        let rect = Rect::new(origin, size);
        self.0.base.set_rect(rect);

        let mut rows = self.0.rows.borrow_mut();
        rows.clear();
        let mut y = rect.y + PAD;
        for e in entries.iter() {
            let h = match e {
                Entry::Item(_) => row_h,
                Entry::Separator => SEPARATOR,
            };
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
        let has_icons = entries.iter().filter_map(Entry::item).any(|i| i.icon.is_some());
        let text_h = self.0.text_height.get();
        canvas.with_clip(rect.inset(1.0), |canvas| {
            for (i, (entry, row)) in entries.iter().zip(rows.iter()).enumerate() {
                let item = match entry {
                    Entry::Separator => {
                        let line = Rect::new(
                            Point::new(row.x + ITEM_PAD_X / 2.0, row.y + row.h / 2.0 - 0.5),
                            Size::new(row.w - ITEM_PAD_X, 1.0),
                        );
                        canvas.fill_rect(line, t.border);
                        continue;
                    }
                    Entry::Item(item) => item,
                };
                if self.0.highlighted.get() == Some(i) && item.enabled {
                    canvas.fill_rounded_rect(*row, (t.radius - PAD).max(2.0), t.hover);
                }
                let color = if item.enabled { t.text } else { t.text_dim };
                let mut x = row.x + ITEM_PAD_X;
                let text_y = row.y + (row.h - text_h) / 2.0;
                if has_icons {
                    if let Some(icon) = item.icon {
                        let area = Rect::new(
                            Point::new(x, row.y + (row.h - ICON_SIZE) / 2.0),
                            Size::new(ICON_SIZE, ICON_SIZE),
                        );
                        icons::draw(canvas, icon, area, color);
                    }
                    x += ICON_SIZE + ICON_GAP;
                }
                canvas.draw_text(&item.text, Point::new(x, text_y), t.font_size, color);
                let mut right = row.x + row.w - ITEM_PAD_X;
                if item.submenu.is_some() {
                    let area = Rect::new(
                        Point::new(right - ARROW, row.y + (row.h - ARROW) / 2.0),
                        Size::new(ARROW, ARROW),
                    );
                    icons::draw(canvas, Icon::ChevronRight, area, t.text_dim);
                    right -= ARROW + ITEM_PAD_X;
                }
                if let Some(hint) = &item.shortcut {
                    let w = canvas.text().measure(hint, t.font_size).w;
                    canvas.draw_text(hint, Point::new(right - w, text_y), t.font_size, t.text_dim);
                }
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

    fn key(&self, key: &Key) -> bool {
        self.cancel_hover();
        let highlighted = self.0.highlighted.get();
        match key {
            Key::Down | Key::Up => {
                self.0.highlighted.set(self.step(highlighted, *key == Key::Down));
            }
            Key::Home => self.0.highlighted.set(self.step(None, true)),
            Key::End => self.0.highlighted.set(self.step(None, false)),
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
            Key::Right => {
                let has_sub = highlighted
                    .and_then(|i| self.0.entries.borrow().get(i)?.item().map(|i| i.submenu.is_some()))
                    .unwrap_or(false);
                if let (true, Some(i)) = (has_sub, highlighted) {
                    self.activate(i);
                }
            }
            Key::Left if self.parent().is_some() => self.close(),
            Key::Escape => self.close(),
            _ => return false,
        }
        true
    }
}

/// Where a menu of `size` goes for `placement`, kept inside `area`.
fn place(placement: Placement, size: Size, area: Rect) -> Point {
    let (left, top) = (area.x + MARGIN, area.y + MARGIN);
    let right = area.x + area.w - MARGIN;
    let bottom = area.y + area.h - MARGIN;
    let (x, y) = match placement {
        Placement::At(p) => {
            let x = if p.x + size.w > right { p.x - size.w } else { p.x };
            let y = if p.y + size.h > bottom { p.y - size.h } else { p.y };
            (x, y)
        }
        Placement::Below(r) => {
            let below = r.y + r.h + MARGIN;
            let y = if below + size.h > bottom && r.y - top > bottom - below {
                r.y - MARGIN - size.h
            } else {
                below
            };
            (r.x, y)
        }
        Placement::Beside(row) => {
            // Line the submenu's first item up with the parent's row.
            let after = row.x + row.w + PAD;
            let x = if after + size.w > right {
                row.x - PAD - size.w
            } else {
                after
            };
            (x, row.y - PAD)
        }
    };
    // Clamp, preferring the top-left corner if it does not fit at all.
    let x = x.min(right - size.w).max(left.min(area.x + area.w - size.w).max(area.x));
    let y = y.min(bottom - size.h).max(top.min(area.y + area.h - size.h).max(area.y));
    Point::new(x, y)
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
    fn submenus_open_and_close() {
        let window = Window::new("test");
        let (picked, pick) = counter();
        let sub = Menu::new().item(MenuItem::new("Deep").on_click(pick));
        let menu = Menu::new()
            .item(MenuItem::new("Top"))
            .item(MenuItem::new("More").submenu(sub.clone()));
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
        assert!(matches!(
            window.press_target(Point::new(700.0, 500.0)),
            crate::ui::window::PressTarget::Blocked
        ));
        assert!(!menu.is_open());
    }

    #[test]
    fn submenus_open_after_a_hover_delay_and_survive_aiming() {
        use std::time::Instant;
        let Ok(text) = Text::load_default() else { return };
        let window = Window::new("test");
        let sub = Menu::new()
            .item(MenuItem::new("x"))
            .item(MenuItem::new("y"))
            .item(MenuItem::new("z"));
        let menu = Menu::new()
            .item(MenuItem::new("A"))
            .item(MenuItem::new("More").submenu(sub.clone()))
            .item(MenuItem::new("B"));
        menu.open_at(&window, Point::new(5.0, 5.0));
        let loose = Constraints::loose(Size::new(800.0, 600.0));
        menu.layout(&text, Point::ZERO, loose);
        let rows = menu.0.rows.borrow().clone();
        let center = |r: Rect| Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
        let later = || timer::run_due(Instant::now() + Duration::from_secs(1));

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
        let p = place(Placement::At(Point::new(290.0, 190.0)), size, area);
        assert_eq!((p.x, p.y), (170.0, 110.0)); // flipped left and up
        let p = place(Placement::At(Point::new(10.0, 10.0)), size, area);
        assert_eq!((p.x, p.y), (10.0, 10.0));
        // Below a widget at the bottom: opens above it.
        let button = Rect::new(Point::new(250.0, 170.0), Size::new(40.0, 20.0));
        let p = place(Placement::Below(button), size, area);
        assert!(p.y + size.h <= button.y && p.x + size.w <= 300.0);
        // Too big: pinned to the top-left.
        let p = place(Placement::At(Point::new(50.0, 50.0)), Size::new(400.0, 300.0), area);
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
        window
            .content()
            .layout(&text, Point::ZERO, Constraints::tight(Size::new(400.0, 300.0)));
        let r = target.rect();
        let at = Point::new(r.x + 2.0, r.y + 2.0);
        let open = window.context_at(at).expect("menu attached");
        open(&window, at);
        assert!(menu.is_open());
        assert!(window.context_at(Point::new(390.0, 290.0)).is_none());
        assert!(!menu.is_open()); // the press outside closed it
    }
}
