use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessAction, AccessNode, AccessRole};
use crate::ui::icons::{self, Icon};
use crate::ui::modifiers;
use crate::ui::theme;
use crate::ui::widget::{self, Action, Constraints, DragFn, Input, Key, Sizing, Widget, WidgetBase};
use crate::ui::widgets::rows::{
    self, check_state, find_ci, rect, EditKey, InlineEdit, Rows, SelectionMode, TypeAhead, BORDER, CHECK, GAP, PAD_X,
    PAD_Y,
};
use crate::ui::widgets::Menu;
use crate::ui::window::Window;

/// Items measured for the natural width; long lists are not measured whole.
const MEASURE_LIMIT: usize = 500;
/// Icon size in one-line and two-line rows.
const ICON: f32 = 16.0;
const ICON_TALL: f32 = 22.0;
/// Second-line (detail) and header text, as a share of the font size.
const SMALL: f32 = 0.85;
/// How far the pointer moves before a press on a row becomes a drag.
const DRAG_THRESHOLD: f32 = 4.0;

type SelectFn = Box<dyn FnMut(&ListView)>;
type ActivateFn = Box<dyn FnMut(&ListView, usize)>;
type CheckFn = Box<dyn FnMut(&ListView, usize, bool)>;
type ReorderFn = Box<dyn FnMut(&ListView, usize, usize)>;
type RenameFn = Box<dyn FnMut(&ListView, usize, &str) -> bool>;
type ContextMenuFn = Box<dyn FnMut(&ListView, Option<usize>, &Window, Point)>;

/// One row of a `ListView`: its text, and optionally a second line, an
/// icon, a check mark and text at the right end.
///
/// ```ignore
/// let item = ListItem::new("Inbox").icon(Icon::Bell).detail("3 unread").trailing("12:04");
/// ```
///
/// `&str` and `String` convert into a plain item. `ListItem::header` makes
/// a section title that cannot be selected.
#[derive(Clone, Debug, PartialEq)]
pub struct ListItem {
    text: String,
    detail: Option<String>,
    trailing: Option<String>,
    icon: Option<Icon>,
    checked: bool,
    enabled: bool,
    header: bool,
}

impl ListItem {
    pub fn new(text: impl Into<String>) -> Self {
        ListItem {
            text: text.into(),
            detail: None,
            trailing: None,
            icon: None,
            checked: false,
            enabled: true,
            header: false,
        }
    }

    /// A section title: drawn small and dim, skipped by the keyboard, and
    /// never selected. Hidden by a filter when nothing under it matches.
    pub fn header(text: impl Into<String>) -> Self {
        ListItem { header: true, ..ListItem::new(text) }
    }

    /// A second, dimmer line under the text. Any item with one makes every
    /// row two lines tall.
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Dim text at the right end of the row (a size, a date, a shortcut).
    pub fn trailing(mut self, trailing: impl Into<String>) -> Self {
        self.trailing = Some(trailing.into());
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Start checked (only shown with `ListView::checkboxes`).
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// A disabled item is drawn dim and cannot be selected or checked.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn detail_text(&self) -> Option<&str> {
        self.detail.as_deref()
    }

    pub fn is_header(&self) -> bool {
        self.header
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Whether the user can select it: not a header, not disabled.
    fn selectable(&self) -> bool {
        self.enabled && !self.header
    }
}

impl From<&str> for ListItem {
    fn from(text: &str) -> Self {
        ListItem::new(text)
    }
}

impl From<String> for ListItem {
    fn from(text: String) -> Self {
        ListItem::new(text)
    }
}

impl From<&String> for ListItem {
    fn from(text: &String) -> Self {
        ListItem::new(text.clone())
    }
}

/// A scrolling list of rows. Only the rows in view are drawn, so it
/// stays fast with many thousands of items.
///
/// ```ignore
/// let files = ListView::new(["main.rs", "lib.rs", "widget.rs"])
///     .selection_mode(SelectionMode::Multiple);
/// files.on_select(|list| println!("selected {:?}", list.selected()));
/// files.on_activate(|list, i| println!("open {}", list.items()[i]));
/// ```
///
/// Items can be plain text or `ListItem`s with an icon, a second line,
/// trailing text, a check box (`checkboxes`), or be section headers.
///
/// Click a row to select it; with `SelectionMode::Multiple`, Ctrl+click
/// toggles a row and Shift+click selects a range. Up/Down/PageUp/PageDown/
/// Home/End move the selection (Shift extends it), Enter or a double-click
/// activates a row, Space toggles check boxes, and typing jumps to the next
/// item starting with the typed text. With `reorderable`, rows can be
/// dragged to a new place (or moved with Alt+Up/Down); with `editable`, a
/// click on the selected row renames it in place. Scroll with the wheel or
/// the scrollbar.
///
/// Positions (`selected`, `on_activate`...) always count every item, also
/// those hidden by `set_filter` and the headers.
///
/// Width and height default to `Sizing::Fill`; `Fit` is as wide as the
/// widest item and eight rows tall.
///
/// Cloning gives another handle to the same list, not a copy.
#[derive(Clone)]
pub struct ListView(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    items: RefCell<Vec<ListItem>>,
    /// The items shown, in order: all of them unless filtered.
    shown: RefCell<Vec<usize>>,
    filter: RefCell<String>,
    /// Some item has a detail line.
    two_line: Cell<bool>,
    checkboxes: Cell<bool>,
    reorderable: Cell<bool>,
    editable: Cell<bool>,
    empty_text: RefCell<String>,
    rows: Rows,
    type_ahead: TypeAhead,
    edit: InlineEdit,
    /// The item being renamed.
    editing: Cell<Option<usize>>,
    /// A row being dragged: its position, and the gap it would drop into.
    drag: Cell<Option<(usize, usize)>>,
    width: Cell<Sizing>,
    height: Cell<Sizing>,
    on_select: RefCell<Option<SelectFn>>,
    on_activate: RefCell<Option<ActivateFn>>,
    on_check: RefCell<Option<CheckFn>>,
    on_reorder: RefCell<Option<ReorderFn>>,
    on_rename: RefCell<Option<RenameFn>>,
    on_context_menu: RefCell<Option<ContextMenuFn>>,
}

impl ListView {
    pub fn new<S: Into<ListItem>>(items: impl IntoIterator<Item = S>) -> Self {
        let list = ListView(Rc::new(Inner {
            base: WidgetBase::default(),
            items: RefCell::new(Vec::new()),
            shown: RefCell::new(Vec::new()),
            filter: RefCell::new(String::new()),
            two_line: Cell::new(false),
            checkboxes: Cell::new(false),
            reorderable: Cell::new(false),
            editable: Cell::new(false),
            empty_text: RefCell::new(String::new()),
            rows: Rows::default(),
            type_ahead: TypeAhead::default(),
            edit: InlineEdit::default(),
            editing: Cell::new(None),
            drag: Cell::new(None),
            width: Cell::new(Sizing::Fill),
            height: Cell::new(Sizing::Fill),
            on_select: RefCell::new(None),
            on_activate: RefCell::new(None),
            on_check: RefCell::new(None),
            on_reorder: RefCell::new(None),
            on_rename: RefCell::new(None),
            on_context_menu: RefCell::new(None),
        }));
        list.set_items(items);
        list
    }

    /// Single (default) or multiple selection.
    pub fn selection_mode(self, mode: SelectionMode) -> Self {
        self.0.rows.sel().set_mode(mode);
        self
    }

    pub fn width(self, width: Sizing) -> Self {
        self.0.width.set(width);
        self
    }

    pub fn height(self, height: Sizing) -> Self {
        self.0.height.set(height);
        self
    }

    /// Show a check box at the start of every row (default false).
    pub fn checkboxes(self, on: bool) -> Self {
        self.0.checkboxes.set(on);
        self
    }

    /// Let the user drag rows to a new place, or move the selected one with
    /// Alt+Up/Down (default false). Not while a filter is set.
    pub fn reorderable(self, on: bool) -> Self {
        self.0.reorderable.set(on);
        self
    }

    /// Let the user rename items in place: click the selected row again
    /// (or call `rename`), type, then Enter to keep or Escape to cancel.
    pub fn editable(self, on: bool) -> Self {
        self.0.editable.set(on);
        self
    }

    /// Give every other row a slightly different background.
    pub fn striped(self, on: bool) -> Self {
        self.0.rows.set_striped(on);
        self
    }

    /// Text shown in the middle when there are no rows to show (also when a
    /// filter hides them all).
    pub fn empty_text(self, text: impl Into<String>) -> Self {
        self.set_empty_text(text);
        self
    }

    pub fn set_empty_text(&self, text: impl Into<String>) {
        *self.0.empty_text.borrow_mut() = text.into();
    }

    /// The text of every item (headers too).
    pub fn items(&self) -> Vec<String> {
        self.0.items.borrow().iter().map(|it| it.text.clone()).collect()
    }

    /// Item `index`, with its current check mark. Panics if out of range.
    pub fn item(&self, index: usize) -> ListItem {
        self.0.items.borrow()[index].clone()
    }

    pub fn len(&self) -> usize {
        self.0.items.borrow().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Replace the items. Selected positions still in range stay selected.
    pub fn set_items<S: Into<ListItem>>(&self, items: impl IntoIterator<Item = S>) {
        *self.0.items.borrow_mut() = items.into_iter().map(Into::into).collect();
        let len = self.len();
        self.items_changed(|i| (i < len).then_some(i));
    }

    pub fn push(&self, item: impl Into<ListItem>) {
        self.0.items.borrow_mut().push(item.into());
        self.items_changed(Some);
    }

    /// Put `item` at `index` (at most `len`), moving later items down.
    pub fn insert(&self, index: usize, item: impl Into<ListItem>) {
        let index = index.min(self.len());
        self.0.items.borrow_mut().insert(index, item.into());
        self.items_changed(|i| Some(if i >= index { i + 1 } else { i }));
    }

    /// Take item `index` out. Panics if out of range.
    pub fn remove(&self, index: usize) -> ListItem {
        let item = self.0.items.borrow_mut().remove(index);
        self.items_changed(|i| match i.cmp(&index) {
            std::cmp::Ordering::Less => Some(i),
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(i - 1),
        });
        item
    }

    /// Replace item `index`, keeping its selection.
    pub fn set_item(&self, index: usize, item: impl Into<ListItem>) {
        self.0.items.borrow_mut()[index] = item.into();
        self.items_changed(Some);
    }

    pub fn set_text(&self, index: usize, text: impl Into<String>) {
        self.0.items.borrow_mut()[index].text = text.into();
        self.items_changed(Some);
    }

    /// Move item `from` so it ends up at position `to`; the selection
    /// moves with it. Does not call `on_reorder`.
    pub fn move_item(&self, from: usize, to: usize) {
        let len = self.len();
        if from >= len || from == to {
            return;
        }
        let to = to.min(len - 1);
        let item = self.0.items.borrow_mut().remove(from);
        self.0.items.borrow_mut().insert(to, item);
        self.items_changed(|i| Some(moved(i, from, to)));
    }

    /// The selected positions, in order.
    pub fn selected(&self) -> Vec<usize> {
        let shown = self.0.shown.borrow();
        self.0.rows.sel().indices().iter().map(|&p| shown[p]).collect()
    }

    /// The item last clicked or moved to, if it is selected.
    pub fn current(&self) -> Option<usize> {
        let sel = self.0.rows.sel();
        let pos = sel.cursor().filter(|&i| sel.contains(i))?;
        self.0.shown.borrow().get(pos).copied()
    }

    /// The text of the selected items.
    pub fn selected_text(&self) -> Vec<String> {
        let items = self.0.items.borrow();
        self.selected().iter().map(|&i| items[i].text.clone()).collect()
    }

    /// Select exactly these positions (out of range, hidden, header and
    /// disabled ones are skipped) and scroll the first into view. Does not
    /// call `on_select`.
    pub fn set_selected(&self, indices: impl IntoIterator<Item = usize>) {
        let positions: Vec<usize> = indices
            .into_iter()
            .filter(|&i| self.0.items.borrow().get(i).is_some_and(ListItem::selectable))
            .filter_map(|i| self.position(i))
            .collect();
        self.0.rows.sel().select(positions);
        if let Some(p) = self.0.rows.sel().cursor() {
            self.0.rows.reveal(p);
        }
    }

    pub fn clear_selection(&self) {
        self.0.rows.sel().clear();
    }

    /// Scroll so item `index` is in view (if it is shown).
    pub fn scroll_to(&self, index: usize) {
        if let Some(p) = self.position(index) {
            self.0.rows.reveal(p);
        }
    }

    /// Show only items whose text or detail contains `text` (ignoring
    /// case), with the match highlighted, and the headers above them. An
    /// empty text shows everything. Hidden items drop out of the selection.
    pub fn set_filter(&self, text: impl Into<String>) {
        *self.0.filter.borrow_mut() = text.into();
        self.items_changed(Some);
    }

    pub fn filter(&self) -> String {
        self.0.filter.borrow().clone()
    }

    /// The positions of the items shown (all of them unless filtered).
    pub fn visible_items(&self) -> Vec<usize> {
        self.0.shown.borrow().clone()
    }

    pub fn is_checked(&self, index: usize) -> bool {
        self.0.items.borrow()[index].checked
    }

    /// Check or uncheck item `index`. Does not call `on_check`.
    pub fn set_checked(&self, index: usize, checked: bool) {
        self.0.items.borrow_mut()[index].checked = checked;
    }

    /// Check or uncheck every item that is not a header.
    pub fn set_all_checked(&self, checked: bool) {
        for item in self.0.items.borrow_mut().iter_mut().filter(|it| !it.header) {
            item.checked = checked;
        }
    }

    /// The positions of the checked items, in order.
    pub fn checked(&self) -> Vec<usize> {
        let items = self.0.items.borrow();
        (0..items.len()).filter(|&i| items[i].checked && !items[i].header).collect()
    }

    /// Start renaming item `index` in place (scrolling it into view), as if
    /// the user had clicked it again. Works without `editable` too.
    pub fn rename(&self, index: usize) {
        let Some(pos) = self.position(index) else { return };
        self.commit_edit();
        self.0.edit.start(&self.0.items.borrow()[index].text);
        self.0.editing.set(Some(index));
        self.0.rows.reveal(pos);
        self.focus();
    }

    /// The item being renamed, if any.
    pub fn renaming(&self) -> Option<usize> {
        self.0.editing.get()
    }

    /// What to do when the user changes the selection.
    pub fn on_select(&self, f: impl FnMut(&ListView) + 'static) {
        *self.0.on_select.borrow_mut() = Some(Box::new(f));
    }

    /// What to do on a double-click or Enter. Gets the item's position.
    pub fn on_activate(&self, f: impl FnMut(&ListView, usize) + 'static) {
        *self.0.on_activate.borrow_mut() = Some(Box::new(f));
    }

    /// What to do when the user checks or unchecks an item.
    pub fn on_check(&self, f: impl FnMut(&ListView, usize, bool) + 'static) {
        *self.0.on_check.borrow_mut() = Some(Box::new(f));
    }

    /// What to do after the user moved an item: gets where it was and
    /// where it is now.
    pub fn on_reorder(&self, f: impl FnMut(&ListView, usize, usize) + 'static) {
        *self.0.on_reorder.borrow_mut() = Some(Box::new(f));
    }

    /// Decide on a rename: gets the item and the new text, returns whether
    /// to keep it. Without a handler every non-empty name is kept.
    pub fn on_rename(&self, f: impl FnMut(&ListView, usize, &str) -> bool + 'static) {
        *self.0.on_rename.borrow_mut() = Some(Box::new(f));
    }

    /// What to do on a right-click: gets the item under the pointer (which
    /// gets selected first), the window and the pointer position, e.g. to
    /// open a `Menu` there.
    pub fn on_context_menu(&self, f: impl FnMut(&ListView, Option<usize>, &Window, Point) + 'static) {
        *self.0.on_context_menu.borrow_mut() = Some(Box::new(f));
        let weak: Weak<Inner> = Rc::downgrade(&self.0);
        let open = move |window: &Window, at: Point| {
            if let Some(inner) = weak.upgrade() {
                ListView(inner).context_click(window, at);
            }
        };
        self.0.base.set_context(Some(Rc::new(open)));
    }

    /// Open `menu` on a right-click, after selecting the row under the
    /// pointer, so the menu's actions can use `selected`/`current`.
    pub fn context_menu(self, menu: &Menu) -> Self {
        let menu = menu.clone();
        self.on_context_menu(move |_, _, window, at| menu.open_at(window, at));
        self
    }

    fn fire_select(&self) {
        rows::fire(&self.0.on_select, |f| f(self));
    }

    fn fire_activate(&self, i: usize) {
        rows::fire(&self.0.on_activate, |f| f(self, i));
    }

    /// The row showing item `index`, if it is shown.
    fn position(&self, index: usize) -> Option<usize> {
        self.0.shown.borrow().binary_search(&index).ok()
    }

    fn item_at(&self, pos: usize) -> Option<usize> {
        self.0.shown.borrow().get(pos).copied()
    }

    fn selectable_at(&self, pos: usize) -> bool {
        self.item_at(pos).is_some_and(|i| self.0.items.borrow()[i].selectable())
    }

    /// The items changed; `map` says where each old item went (`None`:
    /// removed). Rebuilds the shown rows, keeping the selection on the same
    /// items. Returns whether the selection changed.
    fn items_changed(&self, map: impl Fn(usize) -> Option<usize>) -> bool {
        let items = self.0.items.borrow();
        self.0.two_line.set(items.iter().any(|it| it.detail.is_some()));
        let filter = self.0.filter.borrow();
        let shown: Vec<usize> = if filter.is_empty() {
            (0..items.len()).collect()
        } else {
            let hit = |it: &ListItem| {
                find_ci(&it.text, &filter).is_some()
                    || it.detail.as_deref().is_some_and(|d| find_ci(d, &filter).is_some())
            };
            let mut shown = Vec::new();
            let mut header = None;
            for (i, it) in items.iter().enumerate() {
                if it.header {
                    header = Some(i);
                } else if hit(it) {
                    // A section's header shows once something under it does.
                    if let Some(h) = header.take() {
                        shown.push(h);
                    }
                    shown.push(i);
                }
            }
            shown
        };
        drop((items, filter));
        let old = std::mem::replace(&mut *self.0.shown.borrow_mut(), shown);
        let new = self.0.shown.borrow();
        let changed =
            self.0.rows.sel().remap(|p| old.get(p).and_then(|&i| map(i)).and_then(|i| new.binary_search(&i).ok()));
        self.0.rows.set_len(new.len());
        drop(new);
        if let Some(i) = self.0.editing.get() {
            let still = map(i).filter(|&i| self.position(i).is_some());
            self.0.editing.set(still);
        }
        if let Some((from, _)) = self.0.drag.get() {
            if from >= self.0.rows.len() {
                self.0.drag.set(None);
            }
        }
        changed
    }

    /// Flip the check mark of item `i` (or set it to `to`), telling `on_check`.
    fn check(&self, i: usize, to: bool) {
        let changed = {
            let mut items = self.0.items.borrow_mut();
            let item = &mut items[i];
            let ok = item.selectable() && item.checked != to;
            if ok {
                item.checked = to;
            }
            ok
        };
        if changed {
            rows::fire(&self.0.on_check, |f| f(self, i, to));
        }
    }

    /// Space: flip the check marks of the selected items, all to the
    /// opposite of the current one's.
    fn toggle_selected_checks(&self) {
        let targets = self.selected();
        let Some(&first) = self.current().as_ref().or(targets.first()) else { return };
        let to = !self.is_checked(first);
        for i in targets {
            self.check(i, to);
        }
    }

    /// Where row `pos`'s check box is clickable.
    fn check_zone(&self, pos: usize) -> Option<Rect> {
        if !self.0.checkboxes.get() || !self.selectable_at(pos) {
            return None;
        }
        let r = self.0.rows.row_rect(pos);
        Some(rect(r.x + PAD_X / 2.0, r.y, CHECK + PAD_X, r.h))
    }

    /// Row `pos` was clicked at `at`.
    fn press_row(&self, pos: usize, at: Point) {
        let Some(i) = self.item_at(pos) else { return };
        if !self.selectable_at(pos) {
            return;
        }
        if self.check_zone(pos).is_some_and(|z| z.contains(at)) {
            let to = !self.is_checked(i);
            self.check(i, to);
            return;
        }
        let rows = &self.0.rows;
        let double = rows.double_click(pos);
        if self.0.editing.get() == Some(i) {
            if double {
                // The first click of a double-click started the rename.
                self.cancel_edit();
                self.fire_activate(i);
            }
            return;
        }
        self.commit_edit();
        self.0.type_ahead.reset();
        let m = modifiers::current();
        let again = rows.sel().indices() == [pos] && rows.sel().cursor() == Some(pos);
        if rows.sel().click(pos, m) {
            self.fire_select();
        }
        if double {
            self.fire_activate(i);
        } else if again && self.0.editable.get() && !m.shift && !m.command() {
            self.rename(i);
        }
    }

    /// A right-click at `at`: select the row there (unless it is already
    /// in the selection), then call the handler.
    fn context_click(&self, window: &Window, at: Point) {
        self.focus();
        self.commit_edit();
        let pos = self.0.rows.row_at(at).filter(|&p| self.selectable_at(p));
        if let Some(p) = pos {
            if !self.0.rows.sel().contains(p) && self.0.rows.sel().select([p]) {
                self.fire_select();
            }
        }
        let item = pos.and_then(|p| self.item_at(p));
        rows::fire(&self.0.on_context_menu, |f| f(self, item, window, at));
    }

    fn commit_edit(&self) {
        let Some(i) = self.0.editing.take() else { return };
        let text = self.0.edit.text();
        if text.is_empty() || text == self.0.items.borrow()[i].text {
            return;
        }
        let mut keep = true;
        rows::fire(&self.0.on_rename, |f| keep = f(self, i, &text));
        if keep {
            self.set_text(i, text);
        }
    }

    fn cancel_edit(&self) {
        self.0.editing.set(None);
    }

    /// Whether rows can be moved by the user right now.
    fn can_reorder(&self) -> bool {
        self.0.reorderable.get() && self.0.filter.borrow().is_empty() && self.0.editing.get().is_none()
    }

    /// A dragged row (item `from`) was dropped into gap `gap`.
    fn drop_row(&self, from: usize, gap: usize) {
        if gap == from || gap == from + 1 {
            return;
        }
        let to = if gap > from { gap - 1 } else { gap };
        self.user_move(from, to);
    }

    /// The user moved item `from` to `to`: move it, select it, tell.
    fn user_move(&self, from: usize, to: usize) {
        self.move_item(from, to);
        let changed = self.0.rows.sel().select([to]);
        self.0.rows.reveal(to);
        rows::fire(&self.0.on_reorder, |f| f(self, from, to));
        if changed {
            self.fire_select();
        }
    }

    /// Alt+Up/Down: move the current item one place, over a header too.
    fn nudge(&self, down: bool) -> bool {
        let Some(i) = self.current() else { return false };
        let to = if down { i + 1 } else { i.wrapping_sub(1) };
        if to < self.len() {
            self.user_move(i, to);
        }
        true
    }

    /// Typed text: jump to the next item starting with it.
    fn type_to_find(&self, s: &str) -> bool {
        let rows = &self.0.rows;
        let found = {
            let items = self.0.items.borrow();
            let shown = self.0.shown.borrow();
            let label = |p: usize| {
                let it = &items[shown[p]];
                it.selectable().then(|| it.text.clone())
            };
            self.0.type_ahead.find(s, rows.sel().cursor(), shown.len(), label)
        };
        if let Some(p) = found {
            rows.reveal(p);
            if rows.sel().move_to(p, false) {
                self.fire_select();
            }
        }
        true
    }

    fn row_height(&self, text: &Text) -> f32 {
        let t = theme::current();
        if self.0.two_line.get() {
            text.line_height(t.font_size) + text.line_height(t.font_size * SMALL) + 2.0 * PAD_Y
        } else {
            rows::row_height(text)
        }
    }

    fn icon_size(&self) -> f32 {
        if self.0.two_line.get() {
            ICON_TALL
        } else {
            ICON
        }
    }

    fn paint_row(&self, canvas: &mut Canvas, pos: usize, r: Rect, color: crate::base::color::Color) {
        let t = theme::current();
        let items = self.0.items.borrow();
        let i = self.0.shown.borrow()[pos];
        let item = &items[i];
        let text = canvas.text();
        let line_h = text.line_height(t.font_size);
        let small = t.font_size * SMALL;
        let small_h = text.line_height(small);
        if item.header {
            // Cover the hover highlight: headers are not picked.
            canvas.fill_rect(r, t.surface);
            if pos > 0 {
                canvas.fill_rect(rect(r.x + PAD_X, r.y, r.w - 2.0 * PAD_X, 1.0), t.border);
            }
            let at = Point::new(r.x + PAD_X, r.y + r.h - small_h - PAD_Y / 2.0);
            canvas.draw_text(&item.text, at, small, t.text_dim);
            return;
        }
        let fg = if item.enabled { color } else { t.text_dim };
        let dim = if fg == t.text { t.text_dim } else { fg };
        let mut x = r.x + PAD_X;
        if self.0.checkboxes.get() {
            let area = rect(x, r.y + (r.h - CHECK) / 2.0, CHECK, CHECK);
            if item.enabled {
                rows::paint_check(canvas, area, check_state(item.checked));
            } else {
                canvas.with_opacity(0.45, |c| rows::paint_check(c, area, check_state(item.checked)));
            }
            x += CHECK + GAP;
        }
        if let Some(icon) = item.icon {
            let s = self.icon_size();
            icons::draw(canvas, icon, rect(x, r.y + (r.h - s) / 2.0, s, s), dim);
            x += s + GAP;
        }
        let mut right = r.x + r.w - PAD_X;
        if let Some(trailing) = &item.trailing {
            let w = text.measure(trailing, small).w;
            let at = Point::new(right - w, r.y + (r.h - small_h) / 2.0);
            canvas.draw_text(trailing, at, small, dim);
            right -= w + 2.0 * GAP;
        }
        if self.0.editing.get() == Some(i) {
            let h = line_h + 6.0;
            self.0.edit.paint(canvas, rect(x - 4.0, r.y + (r.h - h) / 2.0, right - x + 4.0, h));
            return;
        }
        let filter = self.0.filter.borrow();
        let clip = rect(x, r.y, right - x, r.h);
        canvas.with_clip(clip, |canvas| {
            if let Some(detail) = &item.detail {
                let top = r.y + (r.h - line_h - small_h) / 2.0;
                let mark = find_ci(&item.text, &filter);
                rows::draw_marked(canvas, &item.text, Point::new(x, top), t.font_size, fg, mark);
                let mark = find_ci(detail, &filter);
                rows::draw_marked(canvas, detail, Point::new(x, top + line_h), small, dim, mark);
            } else {
                let at = Point::new(x, r.y + (r.h - line_h) / 2.0);
                let mark = find_ci(&item.text, &filter);
                rows::draw_marked(canvas, &item.text, at, t.font_size, fg, mark);
            }
        });
    }
}

/// Where item `i` ends up when item `from` moves to `to`.
fn moved(i: usize, from: usize, to: usize) -> usize {
    if i == from {
        to
    } else if from < to && i > from && i <= to {
        i - 1
    } else if to < from && i >= to && i < from {
        i + 1
    } else {
        i
    }
}

impl Widget for ListView {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let rows = &self.0.rows;
        let (items, shown) = (self.0.items.borrow(), self.0.shown.borrow());
        let mut node = rows.access_rows(AccessNode::new(AccessRole::List));
        if shown.is_empty() {
            node.description = Some(self.0.empty_text.borrow().clone()).filter(|t| !t.is_empty());
        }
        for pos in rows.access_range() {
            let Some((i, item)) = shown.get(pos).and_then(|&i| Some((i, items.get(i)?))) else { continue };
            let rect = rows.row_rect(pos);
            if item.is_header() {
                node.push_part(i as u64, AccessNode::new(AccessRole::Heading).name(&item.text).rect(rect));
                continue;
            }
            let editing = self.0.editing.get() == Some(i);
            let more: Vec<String> = [&item.detail, &item.trailing].into_iter().flatten().cloned().collect();
            let mut part = AccessNode::new(AccessRole::ListItem)
                .name(if editing { self.0.edit.text() } else { item.text.clone() })
                .description(more.join(", "))
                .rect(rect)
                .position(pos, shown.len())
                .disabled(!item.is_enabled())
                .selected(rows.sel().contains(pos))
                .active(rows.sel().cursor() == Some(pos))
                .focusable()
                .clickable();
            if self.0.checkboxes.get() {
                part = part.checked(item.checked);
            }
            node.push_part(i as u64, part);
        }
        Some(node)
    }

    /// Focus selects a row; a click does too, or flips its check box.
    fn access_action(&self, part: Option<u64>, action: &AccessAction) -> bool {
        if part.is_none() {
            return self.0.rows.access_scroll(action);
        }
        let Some((i, pos)) = part.and_then(|i| Some((i as usize, self.position(i as usize)?))) else { return false };
        match action {
            AccessAction::ScrollIntoView => self.0.rows.reveal(pos),
            AccessAction::Click if self.0.checkboxes.get() => {
                self.focus();
                self.check(i, !self.is_checked(i));
            }
            AccessAction::Click => {
                self.focus();
                self.0.rows.reveal(pos);
                self.press_row(pos, self.0.rows.row_rect(pos).origin());
            }
            AccessAction::Focus => {
                self.focus();
                self.commit_edit();
                if self.selectable_at(pos) && self.0.rows.go_to(pos) == Some(true) {
                    self.fire_select();
                }
            }
            _ => return false,
        }
        true
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let row_h = self.row_height(text);
        let font = theme::current().font_size;
        let natural_w = if self.0.width.get() == Sizing::Fit {
            let items = self.0.items.borrow();
            let icon = self.icon_size() + GAP;
            let check = if self.0.checkboxes.get() { CHECK + GAP } else { 0.0 };
            let widest = items
                .iter()
                .take(MEASURE_LIMIT)
                .map(|it| {
                    let main = text.measure(&it.text, font).w;
                    let detail = it.detail.as_deref().map_or(0.0, |d| text.measure(d, font * SMALL).w);
                    let trailing = it.trailing.as_deref().map_or(0.0, |s| text.measure(s, font * SMALL).w + 2.0 * GAP);
                    let icon = if it.icon.is_some() { icon } else { 0.0 };
                    check + icon + main.max(detail) + trailing
                })
                .fold(0.0, f32::max);
            widest + 2.0 * (PAD_X + BORDER) + rows::SCROLLBAR
        } else {
            200.0
        };
        let natural = Size::new(natural_w, rows::natural_height(row_h, 0.0));
        let size = rows::size(constraints, self.0.width.get(), self.0.height.get(), natural);
        let rect = Rect::new(origin, size);
        self.0.base.set_rect(rect);
        let len = self.0.shown.borrow().len();
        self.0.rows.layout(rect.inset(BORDER), row_h, len, 0.0);
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let focused = self.has_focus();
        let rows = &self.0.rows;
        rows.paint_frame(canvas, self.rect(), focused);
        let drag = self.0.drag.get();
        rows.paint(canvas, input, focused, |canvas, pos, r, color| {
            if drag.is_some_and(|(from, _)| from == pos) {
                canvas.with_opacity(0.4, |canvas| self.paint_row(canvas, pos, r, color));
            } else {
                self.paint_row(canvas, pos, r, color);
            }
        });
        if let Some((_, gap)) = drag {
            rows.paint_drop_line(canvas, gap, PAD_X / 2.0);
        }
        if rows.len() == 0 {
            rows.paint_empty(canvas, &self.0.empty_text.borrow());
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let rect = self.rect();
        if !(rect.contains(press) && rect.contains(release)) {
            return;
        }
        let rows = &self.0.rows;
        let row = rows.row_at(press).filter(|&i| rows.row_at(release) == Some(i));
        let this = self.clone();
        out.push(Box::new(move || {
            this.focus();
            match row {
                Some(pos) => this.press_row(pos, release),
                None => this.commit_edit(),
            }
        }));
    }

    fn drag_start(&self, at: Point) -> Option<DragFn> {
        let rows = &self.0.rows;
        if let Some(drag) = rows.drag_start(at) {
            return Some(drag);
        }
        if !self.can_reorder() || !self.rect().contains(at) {
            return None;
        }
        let pos = rows.row_at(at).filter(|&p| self.selectable_at(p))?;
        if self.check_zone(pos).is_some_and(|z| z.contains(at)) {
            return None;
        }
        let moved = Rc::new(Cell::new(false));
        {
            let (moved, list) = (moved.clone(), self.clone());
            widget::on_drag_release(move |_| {
                let drag = list.0.drag.take();
                if !moved.get() {
                    return true; // never moved: a click
                }
                if let Some((from, gap)) = drag {
                    list.drop_row(from, gap);
                }
                false
            });
        }
        let list = self.clone();
        Some(Box::new(move |p: Point| {
            if !moved.get() {
                if (p.x - at.x).hypot(p.y - at.y) < DRAG_THRESHOLD {
                    return;
                }
                moved.set(true);
            }
            let rows = &list.0.rows;
            rows.edge_scroll(p);
            list.0.drag.set(Some((pos, rows.gap_at(p))));
        }))
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        self.rect().contains(at) && self.0.rows.wheel(delta)
    }

    fn key(&self, key: &Key) -> bool {
        if self.0.editing.get().is_some() {
            match self.0.edit.key(key) {
                EditKey::Commit => self.commit_edit(),
                EditKey::Cancel => self.cancel_edit(),
                EditKey::Edited => {}
                EditKey::Ignored => {
                    // Tab and the like: keep the name and let the key through.
                    self.commit_edit();
                    return false;
                }
            }
            return true;
        }
        let alt = modifiers::current().alt;
        match key {
            Key::Enter => {
                if let Some(i) = self.current() {
                    self.fire_activate(i);
                }
            }
            Key::Up | Key::Down if alt && self.can_reorder() => return self.nudge(*key == Key::Down),
            Key::Text(s) if s == " " && self.0.checkboxes.get() && !self.0.type_ahead.is_typing() => {
                self.toggle_selected_checks();
            }
            Key::Text(s) if !modifiers::current().command() => return self.type_to_find(s),
            _ => match self.0.rows.key_where(key, |p| self.selectable_at(p)) {
                Some(changed) => {
                    if changed {
                        self.fire_select();
                    }
                }
                None => return false,
            },
        }
        true
    }

    fn blur(&self) {
        self.commit_edit();
    }

    fn focusable(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use super::moved;
    use crate::prelude::*;
    use crate::ui::modifiers::{self, Modifiers};

    fn click(list: &ListView, p: Point) {
        let mut out = Vec::new();
        list.click(p, p, &mut out);
        out.into_iter().for_each(|a| a());
    }

    #[test]
    fn clicks_select_and_double_click_activates() {
        let Ok(text) = Text::load_default() else { return };
        let items: Vec<String> = (0..1000).map(|i| format!("Item {i}")).collect();
        let list = ListView::new(items).selection_mode(SelectionMode::Multiple);
        list.layout(&text, Point::ZERO, Constraints::loose(Size::new(200.0, 300.0)));
        let selects = Rc::new(Cell::new(0));
        let activated = Rc::new(Cell::new(None));
        let (s, a) = (selects.clone(), activated.clone());
        list.on_select(move |_| s.set(s.get() + 1));
        list.on_activate(move |_, i| a.set(Some(i)));

        let row_h = list.0.rows.row_h();
        let row = |i: usize| Point::new(20.0, 1.0 + (i as f32 + 0.5) * row_h);
        click(&list, row(1));
        assert_eq!(list.selected(), vec![1]);
        modifiers::set(Modifiers { shift: true, ..Default::default() });
        click(&list, row(3));
        assert_eq!(list.selected(), vec![1, 2, 3]);
        modifiers::set(Modifiers { ctrl: true, ..Default::default() });
        click(&list, row(2));
        assert_eq!(list.selected(), vec![1, 3]);
        modifiers::set(Modifiers::default());
        assert_eq!(selects.get(), 3);
        click(&list, row(5));
        click(&list, row(5));
        assert_eq!(activated.get(), Some(5));
        assert!(list.0.rows.visible().len() < 20, "only visible rows are drawn");
    }

    #[test]
    fn keyboard_moves_and_enter_activates() {
        let list = ListView::new(["a", "b", "c"]);
        let activated = Rc::new(Cell::new(None));
        let a = activated.clone();
        list.on_activate(move |_, i| a.set(Some(i)));
        list.key(&Key::Down);
        list.key(&Key::Down);
        assert_eq!(list.selected(), vec![1]);
        list.key(&Key::End);
        list.key(&Key::Enter);
        assert_eq!(activated.get(), Some(2));
        list.set_items(["x"]);
        assert!(list.selected().is_empty());
    }

    #[test]
    fn headers_and_disabled_items_are_skipped() {
        let list = ListView::new([
            ListItem::header("Fruit"),
            ListItem::new("Apple"),
            ListItem::new("Banana").enabled(false),
            ListItem::header("Vegetables"),
            ListItem::new("Carrot"),
        ]);
        list.key(&Key::Down);
        assert_eq!(list.selected(), vec![1]);
        list.key(&Key::Down);
        assert_eq!(list.selected(), vec![4], "past the disabled item and the header");
        list.key(&Key::Home);
        assert_eq!(list.selected(), vec![1]);
        list.set_selected([0, 2]);
        assert!(list.selected().is_empty());
    }

    #[test]
    fn filter_keeps_headers_and_selection() {
        let list = ListView::new([
            ListItem::header("Fruit"),
            ListItem::new("Apple"),
            ListItem::new("Grape").detail("purple"),
            ListItem::header("Vegetables"),
            ListItem::new("Carrot"),
        ]);
        list.set_selected([2]);
        list.set_filter("PURP");
        assert_eq!(list.visible_items(), vec![0, 2]);
        assert_eq!(list.selected(), vec![2], "the selection follows the item");
        list.set_filter("rr");
        assert_eq!(list.visible_items(), vec![3, 4]);
        assert!(list.selected().is_empty());
        list.set_filter("");
        assert_eq!(list.visible_items().len(), 5);
    }

    #[test]
    fn type_to_find_and_space_checks() {
        let list = ListView::new(["Alpha", "Beta", "Bravo", "Charlie"]).checkboxes(true);
        let checks = Rc::new(RefCell::new(Vec::new()));
        let c = checks.clone();
        list.on_check(move |_, i, on| c.borrow_mut().push((i, on)));
        list.key(&Key::Text("b".into()));
        assert_eq!(list.selected(), vec![1]);
        list.key(&Key::Text("r".into()));
        assert_eq!(list.selected(), vec![2], "\"br\" is Bravo");
        list.key(&Key::Text(" ".into())); // still typing: part of the search
        assert!(list.checked().is_empty());
        // Space checks once the search is over.
        list.0.type_ahead.reset();
        list.set_selected([0]);
        list.key(&Key::Text(" ".into()));
        assert!(list.is_checked(0));
        assert_eq!(list.checked(), vec![0]);
        assert_eq!(checks.borrow().last(), Some(&(0, true)));
    }

    #[test]
    fn moving_items_keeps_the_selection() {
        assert_eq!(moved(1, 1, 3), 3);
        assert_eq!(moved(2, 1, 3), 1);
        assert_eq!(moved(0, 3, 1), 0);
        assert_eq!(moved(1, 3, 1), 2);
        let list = ListView::new(["a", "b", "c", "d"]).reorderable(true);
        let moves = Rc::new(Cell::new(None));
        let m = moves.clone();
        list.on_reorder(move |_, from, to| m.set(Some((from, to))));
        list.set_selected([1]);
        modifiers::set(Modifiers { alt: true, ..Default::default() });
        list.key(&Key::Down);
        modifiers::set(Modifiers::default());
        assert_eq!(list.items(), vec!["a", "c", "b", "d"]);
        assert_eq!(list.selected(), vec![2]);
        assert_eq!(moves.get(), Some((1, 2)));
        list.drop_row(2, 0);
        assert_eq!(list.items(), vec!["b", "a", "c", "d"]);
        list.drop_row(0, 1); // its own place
        assert_eq!(list.items(), vec!["b", "a", "c", "d"]);
        list.drop_row(0, 4);
        assert_eq!(list.items(), vec!["a", "c", "d", "b"]);
        list.remove(1);
        list.insert(0, "z");
        assert_eq!(list.items(), vec!["z", "a", "d", "b"]);
        assert_eq!(list.selected(), vec![3]);
    }

    #[test]
    fn rename_in_place() {
        let list = ListView::new(["one", "two"]).editable(true);
        list.on_rename(|_, _, name| name != "bad");
        list.rename(1);
        assert_eq!(list.renaming(), Some(1));
        list.key(&Key::Text("2".into()));
        list.key(&Key::Enter);
        assert_eq!(list.items(), vec!["one", "2"]);
        list.rename(0);
        list.key(&Key::Text("bad".into()));
        list.key(&Key::Enter);
        assert_eq!(list.items()[0], "one", "the handler said no");
        list.rename(0);
        list.key(&Key::Text("x".into()));
        list.key(&Key::Escape);
        assert_eq!(list.items()[0], "one");
        assert_eq!(list.renaming(), None);
    }
}
