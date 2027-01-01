use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::{Rc, Weak};

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::clusters;
use crate::render::line::Beside;
use crate::render::text::Text;
use crate::ui::access::{AccessAction, AccessNode, AccessRole, AccessText};
use crate::ui::caret::Blink;
use crate::ui::finger;
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Cursor, Input, Key, TextInput, Widget, WidgetBase};
use crate::ui::widgets::{Axis, IconPosition};

const PAD_X: f32 = 12.0;
const PAD_Y: f32 = 8.0;
/// Width of the chevron at the right edge.
const ARROW: f32 = 10.0;
/// Space around the items inside the open list, and between it and the box.
const LIST_PAD: f32 = 4.0;
/// Each item's vertical padding in the open list.
const ITEM_PAD_Y: f32 = 6.0;
/// Size of an item's icon.
const ICON_SIZE: f32 = 14.0;
/// Space between an item's icon and its text.
const ICON_GAP: f32 = 8.0;
/// Size of the check mark by picked items, and of the clear button's ×.
const MARK: f32 = 10.0;
/// Room for the clear button, left of the chevron.
const CLEAR_W: f32 = 20.0;
/// A chip's padding left and right of its text, and the gap between chips.
const CHIP_PAD: f32 = 6.0;
const CHIP_GAP: f32 = 4.0;
/// Size of the × on a chip.
const CHIP_X: f32 = 7.0;
/// Room kept for "+3" when not every chip fits.
const MORE_W: f32 = 28.0;
/// Group headers are drawn this much smaller than items.
const HEADER_FONT: f32 = 0.8;
/// How faded disabled items (and a disabled box) are.
const DISABLED_OPACITY: f32 = 0.45;

type ChangeFn = Box<dyn FnMut(&ComboBox)>;

/// Pick one item (or several) from a drop-down list.
///
/// ```ignore
/// let size = ComboBox::new(["Small", "Medium", "Large"]).selected(1);
/// size.on_change(|combo| println!("{:?}", combo.selected_text()));
///
/// // Items can have icons, beside or above/below their text:
/// let mode = ComboBox::new(["Light", "Dark"])
///     .icons([Icon::Sun, Icon::Moon])
///     .icon_position(IconPosition::Left);
///
/// // Type to filter, headed groups, an item that can't be picked:
/// let food = ComboBox::new(["Apple", "Pear", "Carrot", "Leek"])
///     .searchable(true)
///     .group(0, "Fruit")
///     .group(2, "Vegetables")
///     .disabled_items([3]);
///
/// // Several at once, shown as chips:
/// let tags = ComboBox::new(["Bug", "Feature", "Docs"]).multi(true);
/// tags.on_change(|tags| println!("{:?}", tags.selected_texts()));
/// ```
///
/// Click it (or focus it and press Enter) to open the list. Up/Down move
/// through the items, Enter picks, Escape closes. Typing a letter jumps to
/// the next item starting with it; with `searchable`, typing filters the
/// list instead. The list opens upward when there is more room above, and
/// scrolls with the wheel if it does not fit.
///
/// With `multi`, picking an item checks or unchecks it and the list stays
/// open; the box shows the checked items as chips with a × each, and
/// Backspace removes the last one.
///
/// Cloning gives another handle to the same combo box, not a copy.
#[derive(Clone)]
pub struct ComboBox(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    items: RefCell<Vec<String>>,
    /// One per item; `None` (or missing): no icon.
    icons: RefCell<Vec<Option<Icon>>>,
    icon_position: Cell<IconPosition>,
    selected: Cell<Option<usize>>,
    /// Items that can't be picked.
    disabled: RefCell<HashSet<usize>>,
    /// Headers shown before items: (first item's index, title), sorted.
    groups: RefCell<Vec<(usize, String)>>,
    /// Typing filters the open list.
    searchable: Cell<bool>,
    /// What has been typed to filter the open list.
    query: RefCell<String>,
    blink: Blink,
    /// Several items can be checked.
    multi: Cell<bool>,
    /// The checked items, in item order (`multi`).
    checked: RefCell<Vec<usize>>,
    /// Show a × that clears the selection.
    clearable: Cell<bool>,
    /// Most rows the open list shows before it scrolls.
    max_visible: Cell<Option<usize>>,
    enabled: Cell<bool>,
    width: Cell<Option<f32>>,
    placeholder: RefCell<String>,
    on_change: RefCell<Option<ChangeFn>>,
    text_height: Cell<f32>,
    /// Where each chip's × was drawn, and its item (`multi`).
    chip_hits: RefCell<Vec<(Rect, usize)>>,
    /// The drop-down, shown in the window's popup layer while open.
    list: List,
}

/// One row of the open list.
#[derive(Clone, Debug, PartialEq)]
enum Row {
    Header(String),
    Item(usize),
}

impl ComboBox {
    pub fn new<S: Into<String>>(items: impl IntoIterator<Item = S>) -> Self {
        let inner = Rc::new_cyclic(|me: &Weak<Inner>| Inner {
            base: WidgetBase::default(),
            items: RefCell::new(items.into_iter().map(Into::into).collect()),
            icons: RefCell::new(Vec::new()),
            icon_position: Cell::new(IconPosition::Left),
            selected: Cell::new(None),
            disabled: RefCell::new(HashSet::new()),
            groups: RefCell::new(Vec::new()),
            searchable: Cell::new(false),
            query: RefCell::new(String::new()),
            blink: Blink::default(),
            multi: Cell::new(false),
            checked: RefCell::new(Vec::new()),
            clearable: Cell::new(false),
            max_visible: Cell::new(None),
            enabled: Cell::new(true),
            width: Cell::new(None),
            placeholder: RefCell::new(String::new()),
            on_change: RefCell::new(None),
            text_height: Cell::new(0.0),
            chip_hits: RefCell::new(Vec::new()),
            list: List(Rc::new(ListInner {
                base: WidgetBase::default(),
                combo: me.clone(),
                rows: RefCell::new(Vec::new()),
                highlighted: Cell::new(0),
                scroll: Cell::new(0.0),
                reveal: Cell::new(false),
                item_height: Cell::new(0.0),
            })),
        });
        ComboBox(inner)
    }

    /// Start with item `index` selected.
    pub fn selected(self, index: usize) -> Self {
        self.set_selected(Some(index));
        self
    }

    /// Give the items icons, in order: the first icon goes with the first
    /// item, and so on. Items past the end have none.
    pub fn icons(self, icons: impl IntoIterator<Item = Icon>) -> Self {
        *self.0.icons.borrow_mut() = icons.into_iter().map(Some).collect();
        self
    }

    /// Where each item's icon sits relative to its text, in the box and in
    /// the open list (default `IconPosition::Left`).
    pub fn icon_position(self, position: IconPosition) -> Self {
        self.set_icon_position(position);
        self
    }

    pub fn set_icon_position(&self, position: IconPosition) {
        self.0.icon_position.set(position);
    }

    /// Set or remove the icon of item `index`.
    pub fn set_item_icon(&self, index: usize, icon: Option<Icon>) {
        let mut icons = self.0.icons.borrow_mut();
        if icons.len() <= index {
            icons.resize(index + 1, None);
        }
        icons[index] = icon;
    }

    /// The icon of item `index`, if it has one.
    pub fn item_icon(&self, index: usize) -> Option<Icon> {
        self.0.icons.borrow().get(index).copied().flatten()
    }

    /// Items that are shown greyed out and can't be picked.
    pub fn disabled_items(self, indices: impl IntoIterator<Item = usize>) -> Self {
        self.0.disabled.borrow_mut().extend(indices);
        self
    }

    /// Let item `index` be picked, or grey it out.
    pub fn set_item_enabled(&self, index: usize, on: bool) {
        let mut disabled = self.0.disabled.borrow_mut();
        if on {
            disabled.remove(&index);
        } else {
            disabled.insert(index);
        }
    }

    pub fn is_item_enabled(&self, index: usize) -> bool {
        !self.0.disabled.borrow().contains(&index)
    }

    /// Show a header titled `title` above item `first` in the open list;
    /// the items from there to the next header form its group.
    pub fn group(self, first: usize, title: impl Into<String>) -> Self {
        let mut groups = self.0.groups.borrow_mut();
        groups.retain(|(i, _)| *i != first);
        groups.push((first, title.into()));
        groups.sort_by_key(|(i, _)| *i);
        drop(groups);
        self
    }

    /// Typing while the list is open filters it to items containing the
    /// typed text, ignoring case (default false). Backspace edits it.
    pub fn searchable(self, on: bool) -> Self {
        self.0.searchable.set(on);
        self
    }

    /// What has been typed to filter the open list (`searchable`).
    pub fn query(&self) -> String {
        self.0.query.borrow().clone()
    }

    /// Let several items be checked at once, shown as chips (default false).
    pub fn multi(self, on: bool) -> Self {
        self.0.multi.set(on);
        self
    }

    /// A × in the box that clears the selection (default false).
    pub fn clearable(self, on: bool) -> Self {
        self.0.clearable.set(on);
        self
    }

    /// Most rows the open list shows before it scrolls (default: as many
    /// as fit in the window).
    pub fn max_visible(self, rows: usize) -> Self {
        self.0.max_visible.set(Some(rows.max(1)));
        self
    }

    /// A disabled combo box is faded and can't be opened or focused
    /// (default enabled).
    pub fn enabled(self, on: bool) -> Self {
        self.set_enabled(on);
        self
    }

    pub fn set_enabled(&self, on: bool) {
        self.0.enabled.set(on);
        if !on {
            self.close();
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.0.enabled.get()
    }

    /// Size of an item's icon and text together, and where each goes inside
    /// that box. Empty text with an icon: just the icon.
    fn item_layout(&self, text: &Text, label: &str, icon: Option<Icon>) -> (Size, Point, Point) {
        let font = theme::current().font_size;
        let label_size = Size::new(text.measure(label, font).w, text.line_height(font));
        let icon_size = icon.map(|_| Size::new(ICON_SIZE, ICON_SIZE));
        let label_size = (!label.is_empty() || icon.is_none()).then_some(label_size);
        self.0.icon_position.get().arrange(icon_size, label_size, ICON_GAP)
    }

    /// The tallest item (or the placeholder), so every row is the same height.
    fn content_height(&self, text: &Text) -> f32 {
        let items = self.0.items.borrow();
        let placeholder = self.item_layout(text, &self.0.placeholder.borrow(), None).0.h;
        items
            .iter()
            .enumerate()
            .map(|(i, s)| self.item_layout(text, s, self.item_icon(i)).0.h)
            .fold(placeholder, f32::max)
    }

    /// Draw item `index`'s icon and text (or `label` alone, for the
    /// placeholder) with the box around them starting at `at`.
    fn draw_item(&self, canvas: &mut Canvas, index: Option<usize>, label: &str, at: Point, color: Color) {
        let icon = index.and_then(|i| self.item_icon(i));
        let (_, icon_at, text_at) = self.item_layout(canvas.text(), label, icon);
        if let Some(icon) = icon {
            let area = Rect::new(Point::new(at.x + icon_at.x, at.y + icon_at.y), Size::new(ICON_SIZE, ICON_SIZE));
            icons::draw(canvas, icon, area, color);
        }
        if !label.is_empty() {
            let pos = Point::new(at.x + text_at.x, at.y + text_at.y);
            canvas.draw_text(label, pos, theme::current().font_size, color);
        }
    }

    /// Width in logical pixels (default: fits the widest item).
    pub fn width(self, width: f32) -> Self {
        self.0.width.set(Some(width));
        self
    }

    /// Grey hint shown while nothing is selected.
    pub fn placeholder(self, text: impl Into<String>) -> Self {
        *self.0.placeholder.borrow_mut() = text.into();
        self
    }

    /// What to do after the user picks an item (or, with `multi`, checks
    /// or unchecks one). The function gets this box.
    pub fn on_change(&self, f: impl FnMut(&ComboBox) + 'static) {
        *self.0.on_change.borrow_mut() = Some(Box::new(f));
    }

    pub fn items(&self) -> Vec<String> {
        self.0.items.borrow().clone()
    }

    /// Replace the items (removing their icons, disabled marks and groups).
    /// The selection is kept if it is still in range.
    pub fn set_items<S: Into<String>>(&self, items: impl IntoIterator<Item = S>) {
        *self.0.items.borrow_mut() = items.into_iter().map(Into::into).collect();
        self.0.icons.borrow_mut().clear();
        self.0.disabled.borrow_mut().clear();
        self.0.groups.borrow_mut().clear();
        self.set_selected(self.0.selected.get());
        let len = self.0.items.borrow().len();
        self.0.checked.borrow_mut().retain(|&i| i < len);
        self.0.list.refresh();
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.0.selected.get()
    }

    pub fn selected_text(&self) -> Option<String> {
        let i = self.0.selected.get()?;
        self.0.items.borrow().get(i).cloned()
    }

    /// Select item `index` (`None` or out of range: nothing). Does not call
    /// `on_change`.
    pub fn set_selected(&self, index: Option<usize>) {
        let len = self.0.items.borrow().len();
        self.0.selected.set(index.filter(|&i| i < len));
    }

    /// The checked items, in item order (`multi`).
    pub fn selected_indices(&self) -> Vec<usize> {
        self.0.checked.borrow().clone()
    }

    /// The texts of the checked items (`multi`).
    pub fn selected_texts(&self) -> Vec<String> {
        let items = self.0.items.borrow();
        self.0.checked.borrow().iter().map(|&i| items[i].clone()).collect()
    }

    /// Check exactly these items (`multi`); out-of-range ones are dropped.
    /// Does not call `on_change`.
    pub fn set_selected_indices(&self, indices: impl IntoIterator<Item = usize>) {
        let len = self.0.items.borrow().len();
        let mut checked: Vec<usize> = indices.into_iter().filter(|&i| i < len).collect();
        checked.sort_unstable();
        checked.dedup();
        *self.0.checked.borrow_mut() = checked;
    }

    /// Whether something is selected (or checked).
    fn has_selection(&self) -> bool {
        if self.0.multi.get() {
            !self.0.checked.borrow().is_empty()
        } else {
            self.0.selected.get().is_some()
        }
    }

    /// Select nothing (uncheck all). Calls `on_change` if anything was
    /// selected.
    pub fn clear(&self) {
        if !self.has_selection() {
            return;
        }
        self.0.selected.set(None);
        self.0.checked.borrow_mut().clear();
        self.fire();
    }

    /// Whether the drop-down list is showing.
    pub fn is_open(&self) -> bool {
        self.find_window().is_some_and(|w| w.is_popup(self.0.list.base()))
    }

    pub fn open(&self) {
        if !self.is_enabled() {
            return;
        }
        let Some(window) = self.find_window() else {
            return;
        };
        self.0.query.borrow_mut().clear();
        let list = &self.0.list;
        list.refresh();
        let current = if self.0.multi.get() { self.0.checked.borrow().first().copied() } else { self.0.selected.get() };
        let rows = list.0.rows.borrow().clone();
        let at = current.and_then(|i| rows.iter().position(|r| *r == Row::Item(i))).or_else(|| list.first_pickable());
        list.0.highlighted.set(at.unwrap_or(0));
        list.0.reveal.set(true);
        window.open_popup(list);
    }

    pub fn close(&self) {
        if self.is_open() {
            self.window().close_popup();
        }
    }

    /// The user picked `index`: select it and close, or with `multi`
    /// check or uncheck it and stay open.
    fn pick(&self, index: usize) {
        if !self.is_item_enabled(index) {
            return;
        }
        if self.0.multi.get() {
            {
                let mut checked = self.0.checked.borrow_mut();
                match checked.binary_search(&index) {
                    Ok(at) => {
                        checked.remove(at);
                    }
                    Err(at) => checked.insert(at, index),
                }
            }
            self.fire();
            return;
        }
        let changed = self.0.selected.get() != Some(index);
        self.set_selected(Some(index));
        self.close();
        if changed {
            self.fire();
        }
    }

    /// Uncheck `index` (a chip's ×).
    fn uncheck(&self, index: usize) {
        let removed = {
            let mut checked = self.0.checked.borrow_mut();
            let before = checked.len();
            checked.retain(|&i| i != index);
            checked.len() != before
        };
        if removed {
            self.fire();
        }
    }

    fn fire(&self) {
        // Take the handler out while it runs, so it may call `on_change` itself.
        let Some(mut f) = self.0.on_change.borrow_mut().take() else {
            return;
        };
        f(self);
        let mut slot = self.0.on_change.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }

    /// The rows the open list shows: group headers and the items matching
    /// the query (a header only if one of its items is shown).
    fn rows(&self) -> Vec<Row> {
        let items = self.0.items.borrow();
        let groups = self.0.groups.borrow();
        let query = self.0.query.borrow().to_lowercase();
        let mut rows = Vec::new();
        let mut header = None;
        let mut next_group = 0;
        for (i, item) in items.iter().enumerate() {
            while next_group < groups.len() && groups[next_group].0 <= i {
                header = Some(groups[next_group].1.clone());
                next_group += 1;
            }
            if !query.is_empty() && !item.to_lowercase().contains(&query) {
                continue;
            }
            if let Some(title) = header.take() {
                rows.push(Row::Header(title));
            }
            rows.push(Row::Item(i));
        }
        rows
    }

    /// The next item after `from` (in item order, wrapping around) whose
    /// text starts with `prefix`, ignoring case and disabled items.
    fn find_starting(&self, prefix: &str, from: Option<usize>) -> Option<usize> {
        let items = self.0.items.borrow();
        let len = items.len();
        let prefix = prefix.to_lowercase();
        let start = from.map_or(0, |i| i + 1);
        (0..len)
            .map(|k| (start + k) % len)
            .find(|&i| self.is_item_enabled(i) && items[i].to_lowercase().starts_with(&prefix))
    }

    /// The next pickable item from `index` going `down` (or up), if any.
    fn step_item(&self, index: Option<usize>, down: bool) -> Option<usize> {
        let len = self.0.items.borrow().len();
        let mut i = index;
        loop {
            let next = match i {
                None => 0,
                Some(i) if down => i + 1,
                Some(0) => return None,
                Some(i) => i - 1,
            };
            if next >= len {
                return None;
            }
            if self.is_item_enabled(next) {
                return Some(next);
            }
            i = Some(next);
        }
    }

    /// The clear button, left of the chevron.
    fn clear_rect(&self) -> Rect {
        let r = self.rect();
        Rect::new(Point::new(r.x + r.w - PAD_X - ARROW - CLEAR_W, r.y), Size::new(CLEAR_W, r.h))
    }

    fn clear_shown(&self) -> bool {
        self.0.clearable.get() && self.has_selection() && self.is_enabled()
    }

    /// Where the label or chips go.
    fn text_area(&self) -> Rect {
        let rect = self.rect();
        let clear = if self.0.clearable.get() { CLEAR_W } else { 0.0 };
        Rect::new(
            Point::new(rect.x + PAD_X, rect.y),
            Size::new((rect.w - 3.0 * PAD_X - ARROW - clear).max(0.0), rect.h),
        )
    }

    /// The checked items as chips with a × each, as many as fit, then "+N".
    fn paint_chips(&self, canvas: &mut Canvas, area: Rect) {
        let t = theme::current();
        let font = t.font_size;
        let line = canvas.text().line_height(font);
        let chip_h = (line + 4.0).min(area.h - 4.0);
        let y = area.y + (area.h - chip_h) / 2.0;
        let items = self.0.items.borrow();
        let checked = self.0.checked.borrow();
        let mut hits = Vec::new();
        let mut x = area.x;
        for (n, &i) in checked.iter().enumerate() {
            let label = &items[i];
            let w = canvas.text().measure(label, font).w + 2.0 * CHIP_PAD + CHIP_X + CHIP_GAP;
            let last = n + 1 == checked.len();
            let room = area.x + area.w - if last { 0.0 } else { MORE_W };
            if x + w > room && n > 0 {
                let more = format!("+{}", checked.len() - n);
                canvas.draw_text(&more, Point::new(x, area.y + (area.h - line) / 2.0), font, t.text_dim);
                break;
            }
            let chip = Rect::new(Point::new(x, y), Size::new(w, chip_h));
            canvas.fill_rounded_rect(chip, (chip_h / 2.0).min(t.radius), t.hover);
            canvas.draw_text(label, Point::new(x + CHIP_PAD, y + (chip_h - line) / 2.0), font, t.text);
            let cross = Rect::new(
                Point::new(x + w - CHIP_PAD - CHIP_X, y + (chip_h - CHIP_X) / 2.0),
                Size::new(CHIP_X, CHIP_X),
            );
            icons::draw(canvas, Icon::Close, cross, t.text_dim);
            // A bigger target than the drawn ×.
            hits.push((Rect::new(Point::new(cross.x - 4.0, y), Size::new(CHIP_X + 8.0, chip_h)), i));
            x += w + CHIP_GAP;
        }
        *self.0.chip_hits.borrow_mut() = hits;
    }

    fn paint_box(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let rect = self.rect();
        let hover = input.mouse.is_some_and(|p| rect.contains(p));
        let open = self.is_open();
        let (edge, width) = if self.has_focus() || open {
            (t.accent, 1.5)
        } else if hover {
            (t.hover, 1.0)
        } else {
            (t.border, 1.0)
        };
        canvas.fill_rounded_rect(rect, t.radius, edge);
        canvas.fill_rounded_rect(rect.inset(width), t.radius - width, t.surface);

        let text_area = self.text_area();
        let query = self.0.query.borrow().clone();
        self.0.chip_hits.borrow_mut().clear();
        if !open {
            self.0.blink.stop();
        }
        if open && self.0.searchable.get() {
            // The search text, with a caret after it.
            let font = t.font_size;
            let line = canvas.text().line_height(font);
            let y = rect.y + (rect.h - line) / 2.0;
            canvas.with_clip(text_area, |canvas| {
                let (shown, color) =
                    if query.is_empty() { ("Search...".to_string(), t.text_dim) } else { (query.clone(), t.text) };
                canvas.draw_text(&shown, Point::new(text_area.x, y), font, color);
                let caret_x = canvas.text().stops(&query, None, font).x_of(query.len(), Beside::Previous);
                let caret = Rect::new(Point::new(text_area.x + caret_x, y), Size::new(1.5, line));
                if self.0.blink.shows(query.len(), query.len()) {
                    canvas.fill_rect(caret, t.text);
                }
            });
        } else if self.0.multi.get() && !self.0.checked.borrow().is_empty() {
            canvas.with_clip(text_area, |canvas| self.paint_chips(canvas, text_area));
        } else {
            let selected = if self.0.multi.get() { None } else { self.0.selected.get() };
            let (label, color) = match selected.and_then(|i| self.0.items.borrow().get(i).cloned()) {
                Some(s) => (s, t.text),
                None => (self.0.placeholder.borrow().clone(), t.text_dim),
            };
            let (content, _, _) = self.item_layout(canvas.text(), &label, selected.and_then(|i| self.item_icon(i)));
            let at = Point::new(text_area.x, rect.y + (rect.h - content.h) / 2.0);
            canvas.with_clip(text_area, |canvas| self.draw_item(canvas, selected, &label, at, color));
        }

        if self.clear_shown() {
            let c = self.clear_rect();
            let hover = input.mouse.is_some_and(|p| c.contains(p));
            let area = Rect::new(
                Point::new(c.x + (c.w - MARK * 0.8) / 2.0, c.y + (c.h - MARK * 0.8) / 2.0),
                Size::new(MARK * 0.8, MARK * 0.8),
            );
            icons::draw(canvas, Icon::Close, area, if hover { t.text } else { t.text_dim });
        }
        let arrow = Rect::new(
            Point::new(rect.x + rect.w - PAD_X - ARROW, rect.y + (rect.h - ARROW) / 2.0),
            Size::new(ARROW, ARROW),
        );
        icons::draw(canvas, Icon::ChevronDown, arrow, t.text_dim);
    }

    /// A key while the list is open.
    fn key_open(&self, key: &Key) -> bool {
        let list = &self.0.list;
        let searchable = self.0.searchable.get();
        match key {
            Key::Up | Key::Down => list.step(*key == Key::Down),
            Key::Home => list.highlight(list.first_pickable()),
            Key::End => list.highlight(list.last_pickable()),
            Key::PageUp | Key::PageDown => {
                for _ in 0..8 {
                    list.step(*key == Key::PageDown);
                }
            }
            Key::Enter => {
                if let Some(Row::Item(i)) = list.0.rows.borrow().get(list.0.highlighted.get()).cloned() {
                    self.pick(i);
                }
            }
            Key::Text(s) if s == " " && self.0.multi.get() && !searchable => {
                if let Some(Row::Item(i)) = list.0.rows.borrow().get(list.0.highlighted.get()).cloned() {
                    self.pick(i);
                }
            }
            Key::Text(s) if searchable => {
                self.0.query.borrow_mut().push_str(s);
                list.filter_changed();
            }
            Key::Backspace if searchable => {
                clusters::pop(&mut self.0.query.borrow_mut());
                list.filter_changed();
            }
            Key::Edit(edit) if searchable => {
                edit.apply_to(&mut self.0.query.borrow_mut());
                list.filter_changed();
            }
            Key::Text(s) => {
                // Jump to the next item starting with the typed letter.
                let current = match list.0.rows.borrow().get(list.0.highlighted.get()) {
                    Some(Row::Item(i)) => Some(*i),
                    _ => None,
                };
                if let Some(i) = self.find_starting(s, current) {
                    let at = list.0.rows.borrow().iter().position(|r| *r == Row::Item(i));
                    list.highlight(at);
                }
            }
            _ => return false,
        }
        true
    }
}

impl Widget for ComboBox {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let multi = self.0.multi.get();
        let value = if multi { self.selected_texts().join(", ") } else { self.selected_text().unwrap_or_default() };
        let open = self.is_open();
        let typing = open && self.0.searchable.get();
        let mut node = AccessNode::new(if typing { AccessRole::EditableComboBox } else { AccessRole::ComboBox })
            .value(value)
            .placeholder(self.0.placeholder.borrow().clone())
            .disabled(!self.is_enabled())
            .expanded(open)
            .clickable()
            .editable();
        if typing {
            let text = self.0.query.borrow().clone();
            let end = text.len();
            node = node.text(AccessText { text, caret: end, anchor: end, rows: Vec::new() });
        }
        if self.clear_shown() {
            let clear = AccessNode::new(AccessRole::Button).name("Clear").rect(self.clear_rect()).clickable();
            node.push_part(0, clear);
        }
        Some(node)
    }

    fn access_action(&self, part: Option<u64>, action: &AccessAction) -> bool {
        match action {
            _ if part.is_some() => return false,
            AccessAction::Click | AccessAction::Expand | AccessAction::Collapse => {
                self.focus();
                if self.is_open() {
                    self.close();
                } else if *action != AccessAction::Collapse {
                    self.open();
                }
            }
            // The item with that text.
            AccessAction::SetText(text) => {
                let Some(i) = self.0.items.borrow().iter().position(|item| item == text) else { return false };
                if self.0.multi.get() || !self.is_item_enabled(i) {
                    return false;
                }
                self.pick(i);
            }
            _ => return false,
        }
        true
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let height = self.content_height(text);
        self.0.text_height.set(height);
        let width = self.0.width.get().unwrap_or_else(|| {
            let items = self.0.items.borrow();
            let widest = items
                .iter()
                .enumerate()
                .map(|(i, s)| self.item_layout(text, s, self.item_icon(i)).0.w)
                .fold(self.item_layout(text, &self.0.placeholder.borrow(), None).0.w, f32::max);
            let clear = if self.0.clearable.get() { CLEAR_W } else { 0.0 };
            widest + 3.0 * PAD_X + ARROW + clear
        });
        let size = constraints.constrain(Size::new(width, height + 2.0 * PAD_Y));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let opacity = if self.is_enabled() { 1.0 } else { DISABLED_OPACITY };
        canvas.with_opacity(opacity, |canvas| self.paint_box(canvas, input));
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let rect = self.rect();
        if !self.is_enabled() || !(rect.contains(press) && rect.contains(release)) {
            return;
        }
        let this = self.clone();
        let hit = |r: &Rect| r.contains(press) && r.contains(release);
        let chip = self.0.chip_hits.borrow().iter().find(|(r, _)| hit(r)).map(|(_, i)| *i);
        if let Some(index) = chip {
            out.push(Box::new(move || {
                this.focus();
                this.uncheck(index);
            }));
        } else if self.clear_shown() && hit(&self.clear_rect()) {
            out.push(Box::new(move || {
                this.focus();
                this.clear();
            }));
        } else {
            out.push(Box::new(move || {
                this.focus();
                if this.is_open() {
                    this.close();
                } else {
                    this.open();
                }
            }));
        }
    }

    fn cursor_at(&self, at: Point) -> Option<Cursor> {
        self.rect().contains(at).then_some(Cursor::Arrow)
    }

    fn key(&self, key: &Key) -> bool {
        if !self.is_enabled() || self.0.items.borrow().is_empty() {
            return false;
        }
        if self.is_open() {
            return self.key_open(key);
        }
        let multi = self.0.multi.get();
        match key {
            Key::Up | Key::Down if multi => self.open(),
            Key::Up | Key::Down => {
                let next = self.step_item(self.0.selected.get(), *key == Key::Down);
                if let Some(next) = next.filter(|&n| Some(n) != self.0.selected.get()) {
                    self.0.selected.set(Some(next));
                    self.fire();
                }
            }
            Key::Enter => self.open(),
            Key::Text(s) if s == " " => self.open(),
            Key::Text(s) if self.0.searchable.get() => {
                self.open();
                self.0.query.borrow_mut().push_str(s);
                self.0.list.filter_changed();
            }
            Key::Text(s) if !multi => {
                if let Some(i) = self.find_starting(s, self.0.selected.get()) {
                    if Some(i) != self.0.selected.get() {
                        self.0.selected.set(Some(i));
                        self.fire();
                    }
                }
            }
            Key::Backspace if multi => {
                let last = self.0.checked.borrow().last().copied();
                match last {
                    Some(i) => self.uncheck(i),
                    None => return false,
                }
            }
            Key::Delete | Key::Backspace if self.0.clearable.get() && self.has_selection() => self.clear(),
            _ => return false,
        }
        true
    }

    /// The search text, while the list is open.
    fn text_input(&self) -> Option<TextInput> {
        if !self.is_enabled() || !self.0.searchable.get() || !self.is_open() {
            return None;
        }
        let text = self.0.query.borrow().clone();
        let end = text.len();
        Some(TextInput { text, selection: end..end, area: self.rect(), ..TextInput::default() })
    }

    fn focusable(&self) -> bool {
        self.is_enabled()
    }
}

/// The open drop-down: lives in the window's popup layer, not in a container.
#[derive(Clone)]
struct List(Rc<ListInner>);

struct ListInner {
    base: WidgetBase,
    combo: Weak<Inner>,
    /// What the list shows, from `ComboBox::rows`.
    rows: RefCell<Vec<Row>>,
    /// The row under the pointer or picked with the arrow keys.
    highlighted: Cell<usize>,
    /// How far the items are scrolled up, in logical pixels.
    scroll: Cell<f32>,
    /// Scroll `highlighted` into view on the next layout.
    reveal: Cell<bool>,
    item_height: Cell<f32>,
}

impl List {
    fn combo(&self) -> Option<ComboBox> {
        self.0.combo.upgrade().map(ComboBox)
    }

    /// Recompute the rows (items, filter or groups changed).
    fn refresh(&self) {
        if let Some(combo) = self.combo() {
            *self.0.rows.borrow_mut() = combo.rows();
        }
    }

    /// The query changed: refilter and highlight the first match.
    fn filter_changed(&self) {
        self.refresh();
        self.0.scroll.set(0.0);
        self.highlight(self.first_pickable());
    }

    fn pickable(&self, row: usize) -> bool {
        match self.0.rows.borrow().get(row) {
            Some(Row::Item(i)) => self.combo().is_some_and(|c| c.is_item_enabled(*i)),
            _ => false,
        }
    }

    fn first_pickable(&self) -> Option<usize> {
        (0..self.0.rows.borrow().len()).find(|&r| self.pickable(r))
    }

    fn last_pickable(&self) -> Option<usize> {
        (0..self.0.rows.borrow().len()).rev().find(|&r| self.pickable(r))
    }

    fn highlight(&self, row: Option<usize>) {
        if let Some(row) = row {
            self.0.highlighted.set(row);
            self.0.reveal.set(true);
        }
    }

    /// Move the highlight to the next pickable row down (or up), stopping
    /// at the ends.
    fn step(&self, down: bool) {
        let len = self.0.rows.borrow().len();
        let at = self.0.highlighted.get();
        let next = if down {
            (at + 1..len).find(|&r| self.pickable(r))
        } else {
            (0..at.min(len)).rev().find(|&r| self.pickable(r))
        };
        self.highlight(next.or_else(|| self.pickable(at).then_some(at)).or_else(|| self.first_pickable()));
    }

    /// The area the items scroll inside.
    fn view(&self) -> Rect {
        self.rect().inset(LIST_PAD)
    }

    fn row_at(&self, p: Point) -> Option<usize> {
        let view = self.view();
        if !view.contains(p) {
            return None;
        }
        let i = ((p.y - view.y + self.0.scroll.get()) / self.0.item_height.get()) as usize;
        (i < self.0.rows.borrow().len()).then_some(i)
    }

    fn max_scroll(&self, len: usize) -> f32 {
        (len as f32 * self.0.item_height.get() - self.view().h).max(0.0)
    }
}

impl Widget for List {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let combo = self.combo()?;
        let rows = self.0.rows.borrow();
        let (view, item_h, scroll) = (self.view(), self.0.item_height.get(), self.0.scroll.get());
        let multi = combo.0.multi.get();
        let mut node = AccessNode::new(AccessRole::List)
            .name(combo.0.placeholder.borrow().clone())
            .multiselect(multi)
            .scroll_y(scroll, self.max_scroll(rows.len()));
        if rows.is_empty() {
            node.description = Some("No matches".into());
        }
        for (r, row) in rows.iter().enumerate() {
            let y = view.y + r as f32 * item_h - scroll;
            if y + item_h <= view.y || y >= view.y + view.h {
                continue;
            }
            let rect = Rect::new(Point::new(view.x, y), Size::new(view.w, item_h));
            let (key, part) = match row {
                Row::Header(title) => (r as u64 | 1 << 32, AccessNode::new(AccessRole::Heading).name(title)),
                Row::Item(i) => {
                    let on =
                        if multi { combo.0.checked.borrow().contains(i) } else { combo.0.selected.get() == Some(*i) };
                    let item = AccessNode::new(AccessRole::ListItem)
                        .name(combo.0.items.borrow().get(*i).cloned().unwrap_or_default())
                        .position(r, rows.len())
                        .disabled(!combo.is_item_enabled(*i))
                        .selected(on)
                        .active(r == self.0.highlighted.get())
                        .clickable();
                    (*i as u64, item)
                }
            };
            node.push_part(key, part.rect(rect));
        }
        Some(node)
    }

    /// `origin` and `constraints.max` are the window's content area; the
    /// list places itself under (or over) its combo box within it.
    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let Some(combo) = self.combo().filter(|c| c.is_visible()) else {
            self.0.base.set_rect(Rect::default());
            return Size::default();
        };
        let item_h = combo.content_height(text) + 2.0 * ITEM_PAD_Y;
        self.0.item_height.set(item_h);
        let len = self.0.rows.borrow().len();
        let area = Rect::new(origin, constraints.max);
        let anchor = combo.rect();

        // An empty list still shows its "No matches" row.
        let shown = combo.0.max_visible.get().map_or(len, |m| len.min(m)).max(1);
        let want = shown as f32 * item_h + 2.0 * LIST_PAD;
        let below = area.y + area.h - (anchor.y + anchor.h) - LIST_PAD;
        let above = anchor.y - area.y - LIST_PAD;
        let (y, h) = if want <= below || below >= above {
            let h = want.min(below.max(0.0));
            (anchor.y + anchor.h + LIST_PAD, h)
        } else {
            let h = want.min(above.max(0.0));
            (anchor.y - LIST_PAD - h, h)
        };
        let w = anchor.w.min(area.w);
        let x = anchor.x.min(area.x + area.w - w).max(area.x);
        self.0.base.set_rect(Rect::new(Point::new(x, y), Size::new(w, h)));

        if self.0.reveal.replace(false) {
            let view = self.view().h;
            let top = self.0.highlighted.get() as f32 * item_h;
            let s = self.0.scroll.get();
            if top < s {
                self.0.scroll.set(top);
            } else if top + item_h > s + view {
                self.0.scroll.set(top + item_h - view);
            }
        }
        self.0.scroll.set(self.0.scroll.get().clamp(0.0, self.max_scroll(len)));
        Size::new(w, h)
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let Some(combo) = self.combo() else {
            return;
        };
        let t = theme::current();
        let rect = self.rect();
        if rect.h <= 0.0 {
            return;
        }
        if let Some(r) = input.mouse.and_then(|p| self.row_at(p)).filter(|&r| self.pickable(r)) {
            self.0.highlighted.set(r);
        }
        canvas.draw_shadow(rect, t.radius, t.popup_shadow);
        canvas.fill_rounded_rect(rect, t.radius, t.border);
        canvas.fill_rounded_rect(rect.inset(1.0), t.radius - 1.0, t.surface);

        let view = self.view();
        let item_h = self.0.item_height.get();
        let scroll = self.0.scroll.get();
        let rows = self.0.rows.borrow();
        let items = combo.0.items.borrow();
        let multi = combo.0.multi.get();
        let checked = combo.0.checked.borrow();
        let selected = combo.0.selected.get();
        let font = t.font_size;
        canvas.with_clip(view, |canvas| {
            if rows.is_empty() {
                let line = canvas.text().line_height(font);
                let at = Point::new(view.x + PAD_X - LIST_PAD, view.y + (item_h - line) / 2.0);
                canvas.draw_text("No matches", at, font, t.text_dim);
                return;
            }
            for (r, row) in rows.iter().enumerate() {
                let y = view.y + r as f32 * item_h - scroll;
                if y + item_h < view.y || y > view.y + view.h {
                    continue;
                }
                let bounds = Rect::new(Point::new(view.x, y), Size::new(view.w, item_h));
                let i = match row {
                    Row::Header(title) => {
                        let size = font * HEADER_FONT;
                        let line = canvas.text().line_height(size);
                        let at = Point::new(view.x + PAD_X - LIST_PAD, y + item_h - line - 2.0);
                        canvas.draw_text(title, at, size, t.text_dim);
                        continue;
                    }
                    Row::Item(i) => *i,
                };
                let enabled = combo.is_item_enabled(i);
                if r == self.0.highlighted.get() && enabled {
                    canvas.fill_rounded_rect(bounds, (t.radius - LIST_PAD).max(2.0), t.hover);
                }
                let picked = if multi { checked.contains(&i) } else { Some(i) == selected };
                let color = if picked && !multi { t.accent } else { t.text };
                let item = &items[i];
                let (content, _, _) = combo.item_layout(canvas.text(), item, combo.item_icon(i));
                let at = Point::new(view.x + PAD_X - LIST_PAD, y + (item_h - content.h) / 2.0);
                let opacity = if enabled { 1.0 } else { DISABLED_OPACITY };
                canvas.with_opacity(opacity, |canvas| combo.draw_item(canvas, Some(i), item, at, color));
                if picked {
                    let mark = Rect::new(
                        Point::new(view.x + view.w - PAD_X + LIST_PAD - MARK, y + (item_h - MARK) / 2.0),
                        Size::new(MARK, MARK),
                    );
                    icons::draw(canvas, Icon::Check, mark, t.accent);
                }
            }
        });
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let (Some(a), Some(b)) = (self.row_at(press), self.row_at(release)) else {
            return;
        };
        if a != b || !self.pickable(b) {
            return;
        }
        let Some(Row::Item(i)) = self.0.rows.borrow().get(b).cloned() else {
            return;
        };
        if let Some(combo) = self.combo() {
            out.push(Box::new(move || combo.pick(i)));
        }
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        if !self.rect().contains(at) || finger::axis() == Some(Axis::Horizontal) {
            return false;
        }
        // Clamped on the next layout.
        self.0.scroll.set((self.0.scroll.get() - delta).max(0.0));
        true
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::Row;
    use crate::prelude::*;

    #[test]
    fn selection_stays_in_range() {
        let combo = ComboBox::new(["a", "b", "c"]).selected(1);
        assert_eq!(combo.selected_text().as_deref(), Some("b"));
        combo.set_selected(Some(7));
        assert_eq!(combo.selected_index(), None);
        combo.set_selected(Some(2));
        combo.set_items(["x", "y"]);
        assert_eq!(combo.selected_index(), None);
    }

    #[test]
    fn item_icons() {
        let combo = ComboBox::new(["a", "b", "c"]).icons([Icon::Sun, Icon::Moon]);
        assert_eq!(combo.item_icon(0), Some(Icon::Sun));
        assert_eq!(combo.item_icon(2), None);
        combo.set_item_icon(2, Some(Icon::Info));
        combo.set_item_icon(0, None);
        assert_eq!(combo.item_icon(0), None);
        assert_eq!(combo.item_icon(2), Some(Icon::Info));
        combo.set_items(["x"]);
        assert_eq!(combo.item_icon(0), None);
    }

    #[test]
    fn icon_positions_place_icon_around_text() {
        let icon = Some(Size::new(14.0, 14.0));
        let text = Some(Size::new(40.0, 20.0));
        let (size, i, t) = IconPosition::Left.arrange(icon, text, 8.0);
        assert_eq!(size, Size::new(62.0, 20.0));
        assert!(i.x < t.x);
        let (size, i, t) = IconPosition::Right.arrange(icon, text, 8.0);
        assert_eq!(size.w, 62.0);
        assert!(i.x > t.x);
        let (size, i, t) = IconPosition::Top.arrange(icon, text, 8.0);
        assert_eq!(size, Size::new(40.0, 42.0));
        assert!(i.y < t.y);
        let (_, i, t) = IconPosition::Bottom.arrange(icon, text, 8.0);
        assert!(i.y > t.y);
    }

    #[test]
    fn keys_change_selection_while_closed() {
        let window = Window::new("test");
        let combo = ComboBox::new(["a", "b", "c"]);
        window.add(&combo);
        let changes = Rc::new(Cell::new(0));
        let seen = changes.clone();
        combo.on_change(move |_| seen.set(seen.get() + 1));

        combo.key(&Key::Down); // nothing selected yet: picks the first
        combo.key(&Key::Down);
        combo.key(&Key::Down);
        combo.key(&Key::Down); // already at the end: no change
        assert_eq!(combo.selected_index(), Some(2));
        assert_eq!(changes.get(), 3);

        combo.key(&Key::Enter);
        assert!(combo.is_open());
        combo.key(&Key::Up);
        combo.key(&Key::Enter);
        assert!(!combo.is_open());
        assert_eq!(combo.selected_index(), Some(1));
        assert_eq!(changes.get(), 4);
    }

    #[test]
    fn disabled_items_are_skipped() {
        let window = Window::new("test");
        let combo = ComboBox::new(["a", "b", "c"]).disabled_items([1]);
        window.add(&combo);
        combo.key(&Key::Down);
        combo.key(&Key::Down);
        assert_eq!(combo.selected_index(), Some(2), "b is skipped");
        combo.key(&Key::Enter);
        combo.key(&Key::Up);
        combo.key(&Key::Enter);
        assert_eq!(combo.selected_index(), Some(0));
        combo.pick(1);
        assert_eq!(combo.selected_index(), Some(0), "a disabled item can't be picked");
    }

    #[test]
    fn groups_and_search_filter_rows() {
        let window = Window::new("test");
        let combo = ComboBox::new(["Apple", "Pear", "Carrot", "Leek"])
            .group(0, "Fruit")
            .group(2, "Vegetables")
            .searchable(true);
        window.add(&combo);
        assert_eq!(combo.rows().len(), 6);
        combo.key(&Key::Enter);
        combo.key(&Key::Text("e".into()));
        combo.key(&Key::Text("e".into()));
        assert_eq!(combo.query(), "ee");
        assert_eq!(combo.rows(), [Row::Header("Vegetables".into()), Row::Item(3)]);
        combo.key(&Key::Enter);
        assert_eq!(combo.selected_text().as_deref(), Some("Leek"));
        assert!(!combo.is_open());
    }

    #[test]
    fn type_ahead_jumps_to_items() {
        let combo = ComboBox::new(["Red", "Green", "Grey", "Blue"]);
        combo.key(&Key::Text("g".into()));
        assert_eq!(combo.selected_index(), Some(1));
        combo.key(&Key::Text("g".into()));
        assert_eq!(combo.selected_index(), Some(2));
        combo.key(&Key::Text("g".into()));
        assert_eq!(combo.selected_index(), Some(1), "wraps around");
    }

    #[test]
    fn multi_checks_and_unchecks() {
        let window = Window::new("test");
        let combo = ComboBox::new(["a", "b", "c"]).multi(true).clearable(true);
        window.add(&combo);
        let changes = Rc::new(Cell::new(0));
        let seen = changes.clone();
        combo.on_change(move |_| seen.set(seen.get() + 1));
        combo.key(&Key::Enter);
        combo.key(&Key::Down);
        combo.key(&Key::Enter);
        combo.key(&Key::Up);
        combo.key(&Key::Enter);
        assert!(combo.is_open(), "stays open");
        assert_eq!(combo.selected_texts(), ["a", "b"]);
        combo.key(&Key::Enter); // unchecks a
        assert_eq!(combo.selected_indices(), [1]);
        combo.close();
        combo.key(&Key::Backspace);
        assert!(combo.selected_indices().is_empty());
        assert_eq!(changes.get(), 4);
        combo.set_selected_indices([2, 0, 2, 9]);
        assert_eq!(combo.selected_indices(), [0, 2]);
        combo.clear();
        assert!(combo.selected_indices().is_empty());
    }
}
