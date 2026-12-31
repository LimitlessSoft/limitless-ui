use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessAction, AccessNode, AccessRole};
use crate::ui::icons::{self, Icon};
use crate::ui::modifiers;
use crate::ui::theme;
use crate::ui::widget::{self, Action, Constraints, DragFn, Input, Key, Sizing, Widget, WidgetBase};
use crate::ui::widgets::rows::{
    self, check_state, find_ci, mix, rect, EditKey, InlineEdit, Rows, SelectionMode, TypeAhead, BORDER, CHECK, GAP,
    PAD_X,
};
use crate::ui::widgets::{CheckState, Menu};
use crate::ui::window::Window;

/// How far each level is indented; also the room for the chevron.
const INDENT: f32 = 16.0;
const CHEVRON: f32 = 8.0;
const ICON: f32 = 16.0;
/// Trailing text, as a share of the font size.
const SMALL: f32 = 0.85;
/// How far the pointer moves before a press on a row becomes a drag.
const DRAG_THRESHOLD: f32 = 4.0;

/// A node being dragged, and where it would land.
type NodeDrag = (TreeId, Option<(TreeId, DropPosition)>);
type SelectFn = Box<dyn FnMut(&TreeView)>;
type ActivateFn = Box<dyn FnMut(&TreeView, TreeId)>;
type ExpandFn = Box<dyn FnMut(&TreeView, TreeId, bool)>;
type LoadFn = Box<dyn FnMut(&TreeView, TreeId)>;
type CheckFn = Box<dyn FnMut(&TreeView, TreeId, bool)>;
type RenameFn = Box<dyn FnMut(&TreeView, TreeId, &str) -> bool>;
type CanDropFn = Box<dyn FnMut(&TreeView, TreeId, TreeId, DropPosition) -> bool>;
type DropFn = Box<dyn FnMut(&TreeView, TreeId, TreeId, DropPosition)>;
type ContextMenuFn = Box<dyn FnMut(&TreeView, Option<TreeId>, &Window, Point)>;

/// Names one node of a `TreeView`. Stays valid until `clear` (a removed
/// node's id is never reused).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TreeId(usize);

/// Where a dragged node goes, relative to the node it is dropped on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DropPosition {
    /// Just above it, as a sibling.
    Before,
    /// Just below it, as a sibling.
    After,
    /// Into it, as its last child.
    Inside,
}

/// A node to add to a `TreeView`, with its children.
///
/// ```ignore
/// let src = TreeItem::new("src").expanded(true).child("main.rs").child("lib.rs");
/// ```
///
/// `&str` and `String` convert into a leaf item.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TreeItem {
    text: String,
    expanded: bool,
    icon: Option<Icon>,
    open_icon: Option<Icon>,
    trailing: Option<String>,
    checked: bool,
    lazy: bool,
    children: Vec<TreeItem>,
}

impl TreeItem {
    pub fn new(text: impl Into<String>) -> Self {
        TreeItem { text: text.into(), ..TreeItem::default() }
    }

    /// Start with the children showing (default false).
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }

    /// An icon before the text.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// A different icon while the node is open (e.g. an open folder).
    pub fn open_icon(mut self, icon: Icon) -> Self {
        self.open_icon = Some(icon);
        self
    }

    /// Dim text at the right end of the row (a count, a size).
    pub fn trailing(mut self, trailing: impl Into<String>) -> Self {
        self.trailing = Some(trailing.into());
        self
    }

    /// Start checked (only shown with `TreeView::checkboxes`). A checked
    /// node checks all its children.
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// The children are not known yet: the node shows a chevron, and
    /// opening it the first time calls `TreeView::on_load` to add them.
    pub fn lazy(mut self, lazy: bool) -> Self {
        self.lazy = lazy;
        self
    }

    pub fn child(mut self, child: impl Into<TreeItem>) -> Self {
        self.children.push(child.into());
        self
    }

    pub fn children<I: Into<TreeItem>>(mut self, children: impl IntoIterator<Item = I>) -> Self {
        self.children.extend(children.into_iter().map(Into::into));
        self
    }
}

impl From<&str> for TreeItem {
    fn from(text: &str) -> Self {
        TreeItem::new(text)
    }
}

impl From<String> for TreeItem {
    fn from(text: String) -> Self {
        TreeItem::new(text)
    }
}

struct Node {
    text: String,
    icon: Option<Icon>,
    open_icon: Option<Icon>,
    trailing: Option<String>,
    parent: Option<TreeId>,
    children: Vec<TreeId>,
    expanded: bool,
    checked: CheckState,
    /// Children still to be loaded by `on_load`.
    lazy: bool,
    removed: bool,
}

/// A hierarchy of rows that open and close. Only the rows in view are
/// drawn.
///
/// ```ignore
/// let tree = TreeView::new();
/// let src = tree.add(TreeItem::new("src").expanded(true).children(["main.rs", "lib.rs"]));
/// tree.add_child(src, "widgets");
/// tree.on_select(|t| println!("{:?}", t.selected().map(|id| t.text(id))));
/// ```
///
/// Click a chevron (or double-click a row) to open or close a node. Keys:
/// Up/Down/Home/End move, Right opens a node (or goes to its first child),
/// Left closes it (or goes to its parent), `*` opens everything under it,
/// Enter opens/closes and activates, Space toggles check boxes, and typing
/// jumps to the next node starting with the typed text.
/// `SelectionMode::Multiple` allows Ctrl/Shift selection.
///
/// Options: check boxes whose state flows down to children and up to
/// parents (`checkboxes`), indent guide lines (`guides`), children loaded
/// when first opened (`TreeItem::lazy` and `on_load`), a filter that keeps
/// the ancestors of matches (`set_filter`), renaming in place (`editable`)
/// and moving nodes by dragging (`draggable`).
///
/// Width and height default to `Sizing::Fill`.
///
/// Cloning gives another handle to the same tree, not a copy.
#[derive(Clone)]
pub struct TreeView(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    nodes: RefCell<Vec<Node>>,
    roots: RefCell<Vec<TreeId>>,
    /// The rows shown: each open node's children follow it.
    visible: RefCell<Vec<(TreeId, usize)>>,
    rows: Rows,
    filter: RefCell<String>,
    checkboxes: Cell<bool>,
    guides: Cell<bool>,
    editable: Cell<bool>,
    draggable: Cell<bool>,
    empty_text: RefCell<String>,
    type_ahead: TypeAhead,
    edit: InlineEdit,
    /// The node being renamed.
    editing: Cell<Option<TreeId>>,
    drag: Cell<Option<NodeDrag>>,
    width: Cell<Sizing>,
    height: Cell<Sizing>,
    on_select: RefCell<Option<SelectFn>>,
    on_activate: RefCell<Option<ActivateFn>>,
    on_expand: RefCell<Option<ExpandFn>>,
    on_load: RefCell<Option<LoadFn>>,
    on_check: RefCell<Option<CheckFn>>,
    on_rename: RefCell<Option<RenameFn>>,
    can_drop: RefCell<Option<CanDropFn>>,
    on_drop: RefCell<Option<DropFn>>,
    on_context_menu: RefCell<Option<ContextMenuFn>>,
}

impl Default for TreeView {
    fn default() -> Self {
        Self::new()
    }
}

impl TreeView {
    pub fn new() -> Self {
        TreeView(Rc::new(Inner {
            base: WidgetBase::default(),
            nodes: RefCell::new(Vec::new()),
            roots: RefCell::new(Vec::new()),
            visible: RefCell::new(Vec::new()),
            rows: Rows::default(),
            filter: RefCell::new(String::new()),
            checkboxes: Cell::new(false),
            guides: Cell::new(false),
            editable: Cell::new(false),
            draggable: Cell::new(false),
            empty_text: RefCell::new(String::new()),
            type_ahead: TypeAhead::default(),
            edit: InlineEdit::default(),
            editing: Cell::new(None),
            drag: Cell::new(None),
            width: Cell::new(Sizing::Fill),
            height: Cell::new(Sizing::Fill),
            on_select: RefCell::new(None),
            on_activate: RefCell::new(None),
            on_expand: RefCell::new(None),
            on_load: RefCell::new(None),
            on_check: RefCell::new(None),
            on_rename: RefCell::new(None),
            can_drop: RefCell::new(None),
            on_drop: RefCell::new(None),
            on_context_menu: RefCell::new(None),
        }))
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

    /// Show a check box on every node (default false). Checking a node
    /// checks everything under it; a node with some children checked shows
    /// a dash (`CheckState::Indeterminate`).
    pub fn checkboxes(self, on: bool) -> Self {
        self.0.checkboxes.set(on);
        self
    }

    /// Draw a thin vertical line for each level of indent (default false).
    pub fn guides(self, on: bool) -> Self {
        self.0.guides.set(on);
        self
    }

    /// Let the user rename nodes in place: click the selected node again
    /// (or call `rename`), type, then Enter to keep or Escape to cancel.
    pub fn editable(self, on: bool) -> Self {
        self.0.editable.set(on);
        self
    }

    /// Let the user drag nodes before, after or into other nodes (default
    /// false). Not while a filter is set. See `can_drop` and `on_drop`.
    pub fn draggable(self, on: bool) -> Self {
        self.0.draggable.set(on);
        self
    }

    /// Give every other row a slightly different background.
    pub fn striped(self, on: bool) -> Self {
        self.0.rows.set_striped(on);
        self
    }

    /// Text shown in the middle when there are no rows (also when a filter
    /// matches nothing).
    pub fn empty_text(self, text: impl Into<String>) -> Self {
        self.set_empty_text(text);
        self
    }

    pub fn set_empty_text(&self, text: impl Into<String>) {
        *self.0.empty_text.borrow_mut() = text.into();
    }

    /// Add a top-level node (and its children).
    pub fn add(&self, item: impl Into<TreeItem>) -> TreeId {
        let len = self.0.roots.borrow().len();
        self.insert_at(None, len, item)
    }

    /// Add a node under `parent`, at the end.
    pub fn add_child(&self, parent: TreeId, item: impl Into<TreeItem>) -> TreeId {
        let len = self.children(parent).len();
        self.insert_at(Some(parent), len, item)
    }

    /// Add a node under `parent` (`None`: at the top level) at `index`
    /// among its siblings (at most their number).
    pub fn insert_at(&self, parent: Option<TreeId>, index: usize, item: impl Into<TreeItem>) -> TreeId {
        let id = self.insert(parent, item.into());
        {
            let mut nodes = self.0.nodes.borrow_mut();
            let mut roots = self.0.roots.borrow_mut();
            let list = match parent {
                Some(p) => {
                    nodes[p.0].lazy = false;
                    &mut nodes[p.0].children
                }
                None => &mut *roots,
            };
            list.insert(index.min(list.len()), id);
        }
        // A checked parent checks what is added under it.
        if parent.is_some_and(|p| self.check_state(p) == CheckState::Checked) {
            self.set_subtree_check(id, CheckState::Checked);
        } else {
            self.normalize_checks(id);
        }
        self.update_ancestors(parent);
        self.refresh();
        id
    }

    fn insert(&self, parent: Option<TreeId>, item: TreeItem) -> TreeId {
        let id = {
            let mut nodes = self.0.nodes.borrow_mut();
            nodes.push(Node {
                text: item.text,
                icon: item.icon,
                open_icon: item.open_icon,
                trailing: item.trailing,
                parent,
                children: Vec::new(),
                expanded: item.expanded,
                checked: check_state(item.checked),
                lazy: item.lazy && item.children.is_empty(),
                removed: false,
            });
            TreeId(nodes.len() - 1)
        };
        for child in item.children {
            let c = self.insert(Some(id), child);
            self.0.nodes.borrow_mut()[id.0].children.push(c);
        }
        id
    }

    /// Take `id` and everything under it out of the tree.
    pub fn remove(&self, id: TreeId) {
        if self.is_removed(id) {
            return;
        }
        let parent = self.detach(id);
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            let mut nodes = self.0.nodes.borrow_mut();
            nodes[n.0].removed = true;
            stack.extend(nodes[n.0].children.iter().copied());
        }
        self.update_ancestors(parent);
        self.refresh();
    }

    /// Move `id` (with everything under it) under `parent` (`None`: to the
    /// top level), at `index` among its new siblings. Returns false (and
    /// does nothing) if `parent` is `id` itself or under it.
    pub fn move_node(&self, id: TreeId, parent: Option<TreeId>, index: usize) -> bool {
        if self.is_removed(id) || parent.is_some_and(|p| self.is_removed(p) || self.is_within(p, id)) {
            return false;
        }
        let old_parent = self.detach(id);
        {
            let mut nodes = self.0.nodes.borrow_mut();
            nodes[id.0].parent = parent;
            let mut roots = self.0.roots.borrow_mut();
            let list = match parent {
                Some(p) => {
                    nodes[p.0].lazy = false;
                    &mut nodes[p.0].children
                }
                None => &mut *roots,
            };
            list.insert(index.min(list.len()), id);
        }
        if parent.is_some_and(|p| self.check_state(p) == CheckState::Checked) {
            self.set_subtree_check(id, CheckState::Checked);
        }
        self.update_ancestors(old_parent);
        self.update_ancestors(parent);
        self.refresh();
        true
    }

    /// Take `id` out of its parent's (or the top level's) children.
    fn detach(&self, id: TreeId) -> Option<TreeId> {
        let parent = self.parent(id);
        match parent {
            Some(p) => self.0.nodes.borrow_mut()[p.0].children.retain(|&c| c != id),
            None => self.0.roots.borrow_mut().retain(|&c| c != id),
        }
        parent
    }

    fn is_removed(&self, id: TreeId) -> bool {
        self.0.nodes.borrow().get(id.0).is_none_or(|n| n.removed)
    }

    /// Whether `id` is `ancestor` or somewhere under it.
    pub fn is_within(&self, id: TreeId, ancestor: TreeId) -> bool {
        let mut at = Some(id);
        while let Some(n) = at {
            if n == ancestor {
                return true;
            }
            at = self.parent(n);
        }
        false
    }

    /// Remove every node.
    pub fn clear(&self) {
        self.0.nodes.borrow_mut().clear();
        self.0.roots.borrow_mut().clear();
        self.0.rows.sel().clear();
        self.0.editing.set(None);
        self.0.drag.set(None);
        self.refresh();
    }

    pub fn roots(&self) -> Vec<TreeId> {
        self.0.roots.borrow().clone()
    }

    pub fn text(&self, id: TreeId) -> String {
        self.0.nodes.borrow()[id.0].text.clone()
    }

    pub fn set_text(&self, id: TreeId, text: impl Into<String>) {
        self.0.nodes.borrow_mut()[id.0].text = text.into();
        if !self.0.filter.borrow().is_empty() {
            self.refresh();
        }
    }

    pub fn set_icon(&self, id: TreeId, icon: Option<Icon>) {
        self.0.nodes.borrow_mut()[id.0].icon = icon;
    }

    pub fn set_trailing(&self, id: TreeId, trailing: Option<String>) {
        self.0.nodes.borrow_mut()[id.0].trailing = trailing;
    }

    pub fn parent(&self, id: TreeId) -> Option<TreeId> {
        self.0.nodes.borrow()[id.0].parent
    }

    pub fn children(&self, id: TreeId) -> Vec<TreeId> {
        self.0.nodes.borrow()[id.0].children.clone()
    }

    /// How many levels `id` is below the top (top-level nodes are 0).
    pub fn depth(&self, id: TreeId) -> usize {
        let mut depth = 0;
        let mut at = self.parent(id);
        while let Some(p) = at {
            depth += 1;
            at = self.parent(p);
        }
        depth
    }

    /// The first node (in tree order) whose text is exactly `text`.
    pub fn find(&self, text: &str) -> Option<TreeId> {
        self.all_ids().into_iter().find(|&id| self.0.nodes.borrow()[id.0].text == text)
    }

    /// Every node in tree order (parents before their children).
    fn all_ids(&self) -> Vec<TreeId> {
        let nodes = self.0.nodes.borrow();
        let mut out = Vec::new();
        let mut stack: Vec<TreeId> = self.0.roots.borrow().iter().rev().copied().collect();
        while let Some(id) = stack.pop() {
            out.push(id);
            stack.extend(nodes[id.0].children.iter().rev().copied());
        }
        out
    }

    pub fn is_expanded(&self, id: TreeId) -> bool {
        self.0.nodes.borrow()[id.0].expanded
    }

    /// Whether `id` has children, or may have once loaded (`TreeItem::lazy`).
    pub fn has_children(&self, id: TreeId) -> bool {
        let nodes = self.0.nodes.borrow();
        !nodes[id.0].children.is_empty() || nodes[id.0].lazy
    }

    /// Open or close a node (opening a lazy node loads it). Selected rows
    /// that get hidden are dropped from the selection, which moves to `id`
    /// if nothing else is left.
    pub fn set_expanded(&self, id: TreeId, expanded: bool) {
        self.expand(id, expanded);
    }

    /// Like `set_expanded`; returns whether the selection changed.
    fn expand(&self, id: TreeId, expanded: bool) -> bool {
        if self.is_expanded(id) == expanded {
            return false;
        }
        if expanded && self.0.nodes.borrow()[id.0].lazy {
            self.0.nodes.borrow_mut()[id.0].lazy = false;
            rows::fire(&self.0.on_load, |f| f(self, id));
        }
        self.0.nodes.borrow_mut()[id.0].expanded = expanded;
        let had = !self.0.rows.sel().indices().is_empty();
        let mut changed = self.refresh();
        if had && self.0.rows.sel().indices().is_empty() {
            if let Some(pos) = self.position(id) {
                self.0.rows.sel().select([pos]);
                changed = true;
            }
        }
        changed
    }

    /// The user opened or closed `id`: do it and tell.
    fn user_expand(&self, id: TreeId, expanded: bool) {
        if self.is_expanded(id) == expanded {
            return;
        }
        let changed = self.expand(id, expanded);
        rows::fire(&self.0.on_expand, |f| f(self, id, expanded));
        if changed {
            self.fire_select();
        }
    }

    pub fn toggle(&self, id: TreeId) {
        self.set_expanded(id, !self.is_expanded(id));
    }

    /// Open every node (lazy nodes not loaded yet stay closed).
    pub fn expand_all(&self) {
        self.0.nodes.borrow_mut().iter_mut().filter(|n| !n.lazy).for_each(|n| n.expanded = true);
        self.refresh();
    }

    pub fn collapse_all(&self) {
        self.0.nodes.borrow_mut().iter_mut().for_each(|n| n.expanded = false);
        self.refresh();
    }

    /// Open `id` and every node under it (lazy nodes not loaded yet stay
    /// closed).
    pub fn expand_subtree(&self, id: TreeId) {
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            let mut nodes = self.0.nodes.borrow_mut();
            if !nodes[n.0].lazy {
                nodes[n.0].expanded = true;
            }
            stack.extend(nodes[n.0].children.iter().copied());
        }
        self.refresh();
    }

    /// Open the nodes less than `levels` deep and close the rest:
    /// `expand_to_depth(1)` shows the top level's children.
    pub fn expand_to_depth(&self, levels: usize) {
        for id in self.all_ids() {
            let open = self.depth(id) < levels && !self.0.nodes.borrow()[id.0].lazy;
            self.0.nodes.borrow_mut()[id.0].expanded = open;
        }
        self.refresh();
    }

    /// The node last clicked or moved to, if it is selected.
    pub fn selected(&self) -> Option<TreeId> {
        let sel = self.0.rows.sel();
        let pos = sel.cursor().filter(|&i| sel.contains(i))?;
        self.id_at(pos)
    }

    /// Every selected node, top to bottom.
    pub fn selected_ids(&self) -> Vec<TreeId> {
        let visible = self.0.visible.borrow();
        self.0.rows.sel().indices().iter().map(|&i| visible[i].0).collect()
    }

    /// Select `id` alone, opening its ancestors and scrolling it into view.
    /// Does not call `on_select`.
    pub fn select(&self, id: TreeId) {
        self.reveal(id);
        if let Some(pos) = self.position(id) {
            self.0.rows.sel().select([pos]);
        }
    }

    /// Open the ancestors of `id` and scroll it into view.
    pub fn reveal(&self, id: TreeId) {
        let mut up = self.parent(id);
        while let Some(p) = up {
            self.0.nodes.borrow_mut()[p.0].expanded = true;
            up = self.parent(p);
        }
        self.refresh();
        if let Some(pos) = self.position(id) {
            self.0.rows.reveal(pos);
        }
    }

    pub fn clear_selection(&self) {
        self.0.rows.sel().clear();
    }

    /// Show only nodes whose text contains `text` (ignoring case), with the
    /// match highlighted, and the nodes above them, open or not. An empty
    /// text shows the tree as it was.
    pub fn set_filter(&self, text: impl Into<String>) {
        *self.0.filter.borrow_mut() = text.into();
        self.refresh();
    }

    pub fn filter(&self) -> String {
        self.0.filter.borrow().clone()
    }

    /// The nodes shown, top to bottom.
    pub fn visible_ids(&self) -> Vec<TreeId> {
        self.0.visible.borrow().iter().map(|&(id, _)| id).collect()
    }

    /// Checked, unchecked, or `Indeterminate` when only some of the
    /// children are checked.
    pub fn check_state(&self, id: TreeId) -> CheckState {
        self.0.nodes.borrow()[id.0].checked
    }

    pub fn is_checked(&self, id: TreeId) -> bool {
        self.check_state(id) == CheckState::Checked
    }

    /// Check or uncheck `id` and everything under it, then update the
    /// nodes above. Does not call `on_check`.
    pub fn set_checked(&self, id: TreeId, checked: bool) {
        self.set_subtree_check(id, check_state(checked));
        self.update_ancestors(self.parent(id));
    }

    /// Every checked node, in tree order.
    pub fn checked(&self) -> Vec<TreeId> {
        self.all_ids().into_iter().filter(|&id| self.is_checked(id)).collect()
    }

    /// The checked nodes without children: usually the actual picks.
    pub fn checked_leaves(&self) -> Vec<TreeId> {
        self.checked().into_iter().filter(|&id| self.children(id).is_empty()).collect()
    }

    fn set_subtree_check(&self, id: TreeId, state: CheckState) {
        let mut nodes = self.0.nodes.borrow_mut();
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            nodes[n.0].checked = state;
            stack.extend(nodes[n.0].children.iter().copied());
        }
    }

    /// Make the new subtree at `id` consistent: checked nodes check their
    /// children, other parents follow their children.
    fn normalize_checks(&self, id: TreeId) -> CheckState {
        let (state, children) = {
            let nodes = self.0.nodes.borrow();
            (nodes[id.0].checked, nodes[id.0].children.clone())
        };
        if state == CheckState::Checked {
            self.set_subtree_check(id, state);
            return state;
        }
        if children.is_empty() {
            return state;
        }
        let states: Vec<CheckState> = children.iter().map(|&c| self.normalize_checks(c)).collect();
        let state = combine(&states).unwrap_or(state);
        self.0.nodes.borrow_mut()[id.0].checked = state;
        state
    }

    /// Recompute the check state of `from` and each node above it from
    /// their children.
    fn update_ancestors(&self, from: Option<TreeId>) {
        let mut at = from;
        while let Some(id) = at {
            let mut nodes = self.0.nodes.borrow_mut();
            let states: Vec<CheckState> = nodes[id.0].children.iter().map(|c| nodes[c.0].checked).collect();
            if let Some(state) = combine(&states) {
                nodes[id.0].checked = state;
            }
            at = nodes[id.0].parent;
        }
    }

    /// Start renaming `id` in place (opening its ancestors), as if the user
    /// had clicked it again. Works without `editable` too.
    pub fn rename(&self, id: TreeId) {
        self.commit_edit();
        self.reveal(id);
        self.0.edit.start(&self.text(id));
        self.0.editing.set(Some(id));
        self.focus();
    }

    /// The node being renamed, if any.
    pub fn renaming(&self) -> Option<TreeId> {
        self.0.editing.get()
    }

    /// What to do when the user changes the selection.
    pub fn on_select(&self, f: impl FnMut(&TreeView) + 'static) {
        *self.0.on_select.borrow_mut() = Some(Box::new(f));
    }

    /// What to do on a double-click or Enter. Gets the node.
    pub fn on_activate(&self, f: impl FnMut(&TreeView, TreeId) + 'static) {
        *self.0.on_activate.borrow_mut() = Some(Box::new(f));
    }

    /// What to do when the user opens (true) or closes a node.
    pub fn on_expand(&self, f: impl FnMut(&TreeView, TreeId, bool) + 'static) {
        *self.0.on_expand.borrow_mut() = Some(Box::new(f));
    }

    /// Add the children of a `TreeItem::lazy` node the first time it opens:
    /// gets the node; call `add_child` for each child.
    pub fn on_load(&self, f: impl FnMut(&TreeView, TreeId) + 'static) {
        *self.0.on_load.borrow_mut() = Some(Box::new(f));
    }

    /// What to do when the user checks or unchecks a node (its children
    /// and parents have been updated already).
    pub fn on_check(&self, f: impl FnMut(&TreeView, TreeId, bool) + 'static) {
        *self.0.on_check.borrow_mut() = Some(Box::new(f));
    }

    /// Decide on a rename: gets the node and the new text, returns whether
    /// to keep it. Without a handler every non-empty name is kept.
    pub fn on_rename(&self, f: impl FnMut(&TreeView, TreeId, &str) -> bool + 'static) {
        *self.0.on_rename.borrow_mut() = Some(Box::new(f));
    }

    /// Decide where a dragged node may go: gets the dragged node, the
    /// node under the pointer and the drop position. Without a handler
    /// any place is fine (except inside the dragged node itself).
    pub fn can_drop(&self, f: impl FnMut(&TreeView, TreeId, TreeId, DropPosition) -> bool + 'static) {
        *self.0.can_drop.borrow_mut() = Some(Box::new(f));
    }

    /// What to do after the user dropped a node: gets the dragged node,
    /// the node it was dropped on and the position. The move is done.
    pub fn on_drop(&self, f: impl FnMut(&TreeView, TreeId, TreeId, DropPosition) + 'static) {
        *self.0.on_drop.borrow_mut() = Some(Box::new(f));
    }

    /// What to do on a right-click: gets the node under the pointer (which
    /// gets selected first), the window and the pointer position, e.g. to
    /// open a `Menu` there.
    pub fn on_context_menu(&self, f: impl FnMut(&TreeView, Option<TreeId>, &Window, Point) + 'static) {
        *self.0.on_context_menu.borrow_mut() = Some(Box::new(f));
        let weak: Weak<Inner> = Rc::downgrade(&self.0);
        let open = move |window: &Window, at: Point| {
            if let Some(inner) = weak.upgrade() {
                TreeView(inner).context_click(window, at);
            }
        };
        self.0.base.set_context(Some(Rc::new(open)));
    }

    /// Open `menu` on a right-click, after selecting the node under the
    /// pointer, so the menu's actions can use `selected`.
    pub fn context_menu(self, menu: &Menu) -> Self {
        let menu = menu.clone();
        self.on_context_menu(move |_, _, window, at| menu.open_at(window, at));
        self
    }

    fn id_at(&self, pos: usize) -> Option<TreeId> {
        self.0.visible.borrow().get(pos).map(|&(id, _)| id)
    }

    fn position(&self, id: TreeId) -> Option<usize> {
        self.0.visible.borrow().iter().position(|&(v, _)| v == id)
    }

    fn filtering(&self) -> bool {
        !self.0.filter.borrow().is_empty()
    }

    /// Rebuild the visible rows, keeping the same nodes selected where
    /// still shown. Returns whether the selection changed.
    fn refresh(&self) -> bool {
        let old = std::mem::take(&mut *self.0.visible.borrow_mut());
        let mut visible = Vec::new();
        {
            let nodes = self.0.nodes.borrow();
            let filter = self.0.filter.borrow();
            // With a filter: the nodes that match or have a match below.
            let keep: Option<Vec<bool>> = (!filter.is_empty()).then(|| {
                let mut keep = vec![false; nodes.len()];
                fn mark(nodes: &[Node], id: TreeId, filter: &str, keep: &mut [bool]) -> bool {
                    let mut any = find_ci(&nodes[id.0].text, filter).is_some();
                    for &c in &nodes[id.0].children {
                        any |= mark(nodes, c, filter, keep);
                    }
                    keep[id.0] = any;
                    any
                }
                for &r in self.0.roots.borrow().iter() {
                    mark(&nodes, r, &filter, &mut keep);
                }
                keep
            });
            fn walk(nodes: &[Node], keep: Option<&[bool]>, id: TreeId, depth: usize, out: &mut Vec<(TreeId, usize)>) {
                if keep.is_some_and(|k| !k[id.0]) {
                    return;
                }
                out.push((id, depth));
                if nodes[id.0].expanded || keep.is_some() {
                    for &c in &nodes[id.0].children {
                        walk(nodes, keep, c, depth + 1, out);
                    }
                }
            }
            for &r in self.0.roots.borrow().iter() {
                walk(&nodes, keep.as_deref(), r, 0, &mut visible);
            }
        }
        let new_pos: HashMap<TreeId, usize> = visible.iter().enumerate().map(|(i, &(id, _))| (id, i)).collect();
        let len = visible.len();
        *self.0.visible.borrow_mut() = visible;
        let changed = self.0.rows.sel().remap(|pos| old.get(pos).and_then(|(id, _)| new_pos.get(id).copied()));
        self.0.rows.set_len(len);
        if self.0.editing.get().is_some_and(|id| !new_pos.contains_key(&id)) {
            self.0.editing.set(None);
        }
        changed
    }

    fn fire_select(&self) {
        rows::fire(&self.0.on_select, |f| f(self));
    }

    fn fire_activate(&self, id: TreeId) {
        rows::fire(&self.0.on_activate, |f| f(self, id));
    }

    /// Open/close `id` and report it activated.
    fn activate(&self, id: TreeId) {
        if self.has_children(id) && !self.filtering() {
            self.user_expand(id, !self.is_expanded(id));
        }
        self.fire_activate(id);
    }

    /// The user checked or unchecked `id`.
    fn user_check(&self, id: TreeId, checked: bool) {
        self.set_checked(id, checked);
        rows::fire(&self.0.on_check, |f| f(self, id, checked));
    }

    /// Left edge of row `pos`'s chevron, at its depth.
    fn indent_x(&self, r: Rect, depth: usize) -> f32 {
        r.x + PAD_X / 2.0 + depth as f32 * INDENT
    }

    /// Where row `pos`'s chevron is clickable.
    fn chevron_zone(&self, pos: usize) -> Option<Rect> {
        let (id, depth) = *self.0.visible.borrow().get(pos)?;
        if !self.has_children(id) {
            return None;
        }
        let r = self.0.rows.row_rect(pos);
        Some(rect(self.indent_x(r, depth), r.y, INDENT, r.h))
    }

    /// Where row `pos`'s check box is clickable.
    fn check_zone(&self, pos: usize) -> Option<Rect> {
        if !self.0.checkboxes.get() {
            return None;
        }
        let (_, depth) = *self.0.visible.borrow().get(pos)?;
        let r = self.0.rows.row_rect(pos);
        let x = self.indent_x(r, depth) + INDENT + 2.0;
        Some(rect(x - 3.0, r.y, CHECK + 6.0, r.h))
    }

    fn press_row(&self, pos: usize, at: Point) {
        let Some(id) = self.id_at(pos) else { return };
        if self.chevron_zone(pos).is_some_and(|z| z.contains(at)) {
            self.commit_edit();
            if !self.filtering() {
                self.user_expand(id, !self.is_expanded(id));
            }
            return;
        }
        if self.check_zone(pos).is_some_and(|z| z.contains(at)) {
            self.user_check(id, !self.is_checked(id));
            return;
        }
        let rows = &self.0.rows;
        let double = rows.double_click(pos);
        if self.0.editing.get() == Some(id) {
            if double {
                // The first click of a double-click started the rename.
                self.0.editing.set(None);
                self.activate(id);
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
            self.activate(id);
        } else if again && self.0.editable.get() && !m.shift && !m.command() {
            self.rename(id);
        }
    }

    /// A right-click at `at`: select the node there (unless it is already
    /// selected), then call the handler.
    fn context_click(&self, window: &Window, at: Point) {
        self.focus();
        self.commit_edit();
        let pos = self.0.rows.row_at(at);
        if let Some(p) = pos {
            if !self.0.rows.sel().contains(p) && self.0.rows.sel().select([p]) {
                self.fire_select();
            }
        }
        let id = pos.and_then(|p| self.id_at(p));
        rows::fire(&self.0.on_context_menu, |f| f(self, id, window, at));
    }

    fn commit_edit(&self) {
        let Some(id) = self.0.editing.take() else { return };
        let text = self.0.edit.text();
        if text.is_empty() || text == self.text(id) {
            return;
        }
        let mut keep = true;
        rows::fire(&self.0.on_rename, |f| keep = f(self, id, &text));
        if keep {
            self.set_text(id, text);
        }
    }

    /// Space: check or uncheck the selected nodes, all to the opposite of
    /// the current one's.
    fn toggle_selected_checks(&self) {
        let ids = self.selected_ids();
        let Some(&first) = self.selected().as_ref().or(ids.first()) else { return };
        let to = !self.is_checked(first);
        for id in ids {
            self.user_check(id, to);
        }
    }

    /// Typed text: jump to the next shown node starting with it.
    fn type_to_find(&self, s: &str) -> bool {
        let rows = &self.0.rows;
        let found = {
            let nodes = self.0.nodes.borrow();
            let visible = self.0.visible.borrow();
            let label = |p: usize| Some(nodes[visible[p].0 .0].text.clone());
            self.0.type_ahead.find(s, rows.sel().cursor(), visible.len(), label)
        };
        if let Some(p) = found {
            rows.reveal(p);
            if rows.sel().move_to(p, false) {
                self.fire_select();
            }
        }
        true
    }

    /// Where `dragged` would land with the pointer at `p`, if it may.
    fn drop_target(&self, dragged: TreeId, p: Point) -> Option<(TreeId, DropPosition)> {
        let rows = &self.0.rows;
        let (target, place) = match rows.row_at(p) {
            Some(pos) => {
                let r = rows.row_rect(pos);
                let k = (p.y - r.y) / r.h.max(1.0);
                let place = if k < 0.25 {
                    DropPosition::Before
                } else if k > 0.75 {
                    DropPosition::After
                } else {
                    DropPosition::Inside
                };
                (self.id_at(pos)?, place)
            }
            // Below the last row: after the last top-level node.
            None if rows.view().contains(p) => (*self.0.roots.borrow().last()?, DropPosition::After),
            None => return None,
        };
        if self.is_within(target, dragged) {
            return None;
        }
        let mut ok = true;
        rows::fire(&self.0.can_drop, |f| ok = f(self, dragged, target, place));
        ok.then_some((target, place))
    }

    /// Drop `dragged` at `place` relative to `target`.
    fn drop_node(&self, dragged: TreeId, target: TreeId, place: DropPosition) {
        let moved = match place {
            DropPosition::Inside => {
                let len = self.children(target).len();
                let ok = self.move_node(dragged, Some(target), len);
                if ok {
                    self.expand(target, true);
                }
                ok
            }
            DropPosition::Before | DropPosition::After => {
                let parent = self.parent(target);
                let siblings: Vec<TreeId> = match parent {
                    Some(p) => self.children(p),
                    None => self.roots(),
                };
                let without: Vec<TreeId> = siblings.into_iter().filter(|&s| s != dragged).collect();
                let Some(at) = without.iter().position(|&s| s == target) else { return };
                let index = if place == DropPosition::After { at + 1 } else { at };
                self.move_node(dragged, parent, index)
            }
        };
        if moved {
            if let Some(pos) = self.position(dragged) {
                let changed = self.0.rows.sel().select([pos]);
                self.0.rows.reveal(pos);
                if changed {
                    self.fire_select();
                }
            }
            rows::fire(&self.0.on_drop, |f| f(self, dragged, target, place));
        }
    }

    fn paint_row(&self, canvas: &mut Canvas, pos: usize, r: Rect, color: Color) {
        let t = theme::current();
        let visible = self.0.visible.borrow();
        let nodes = self.0.nodes.borrow();
        let (id, depth) = visible[pos];
        let node = &nodes[id.0];
        let text = canvas.text();
        let line_h = text.line_height(t.font_size);
        let dim = if color == t.text { t.text_dim } else { color };
        let x = self.indent_x(r, depth);
        if self.0.guides.get() {
            let c = if color == t.text { mix(t.surface, t.text_dim, 0.35) } else { Color { a: 110, ..color } };
            for k in 0..depth {
                let gx = self.indent_x(r, k) + INDENT / 2.0;
                canvas.fill_rect(rect(gx.floor(), r.y, 1.0, r.h), c);
            }
        }
        let open = node.expanded || self.filtering();
        if !node.children.is_empty() || node.lazy {
            let icon = if open && !node.lazy { Icon::ChevronDown } else { Icon::ChevronRight };
            let area = rect(x + (INDENT - CHEVRON) / 2.0, r.y + (r.h - CHEVRON) / 2.0, CHEVRON, CHEVRON);
            icons::draw(canvas, icon, area, dim);
        }
        let mut x = x + INDENT + 2.0;
        if self.0.checkboxes.get() {
            rows::paint_check(canvas, rect(x, r.y + (r.h - CHECK) / 2.0, CHECK, CHECK), node.checked);
            x += CHECK + GAP;
        }
        let icon = if open && !node.children.is_empty() { node.open_icon.or(node.icon) } else { node.icon };
        if let Some(icon) = icon {
            icons::draw(canvas, icon, rect(x, r.y + (r.h - ICON) / 2.0, ICON, ICON), dim);
            x += ICON + GAP;
        }
        let mut right = r.x + r.w - PAD_X;
        if let Some(trailing) = &node.trailing {
            let small = t.font_size * SMALL;
            let w = text.measure(trailing, small).w;
            let at = Point::new(right - w, r.y + (r.h - text.line_height(small)) / 2.0);
            canvas.draw_text(trailing, at, small, dim);
            right -= w + 2.0 * GAP;
        }
        if self.0.editing.get() == Some(id) {
            let h = line_h + 6.0;
            self.0.edit.paint(canvas, rect(x - 4.0, r.y + (r.h - h) / 2.0, right - x + 4.0, h));
            return;
        }
        let filter = self.0.filter.borrow();
        let at = Point::new(x, r.y + (r.h - line_h) / 2.0);
        canvas.with_clip(rect(x, r.y, right - x, r.h), |canvas| {
            rows::draw_marked(canvas, &node.text, at, t.font_size, color, find_ci(&node.text, &filter));
        });
    }

    /// The drop marker: a line between rows, or a frame around the row a
    /// node would go into.
    fn paint_drop(&self, canvas: &mut Canvas, target: TreeId, place: DropPosition) {
        let Some(pos) = self.position(target) else { return };
        let rows = &self.0.rows;
        let depth = self.0.visible.borrow()[pos].1;
        let r = rows.row_rect(pos);
        let indent = self.indent_x(r, depth) - r.x + INDENT;
        match place {
            DropPosition::Before => rows.paint_drop_line(canvas, pos, indent),
            DropPosition::After => {
                // After an open node with children: below its last row.
                let mut end = pos + 1;
                let visible = self.0.visible.borrow();
                while visible.get(end).is_some_and(|&(_, d)| d > depth) {
                    end += 1;
                }
                drop(visible);
                rows.paint_drop_line(canvas, end, indent);
            }
            DropPosition::Inside => {
                let t = theme::current();
                canvas.with_clip(rows.view(), |canvas| {
                    let f = r.inset(1.0);
                    canvas.fill_rounded_rect(f, 4.0, t.accent);
                    canvas.fill_rounded_rect(f.inset(2.0), 3.0, Color { a: 40, ..t.accent });
                });
            }
        }
    }
}

/// The state of a parent whose children are in `states`; `None` if it has
/// none.
fn combine(states: &[CheckState]) -> Option<CheckState> {
    let first = *states.first()?;
    Some(if states.iter().all(|&s| s == first) && first != CheckState::Indeterminate {
        first
    } else {
        CheckState::Indeterminate
    })
}

impl Widget for TreeView {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let rows = &self.0.rows;
        let (nodes, visible) = (self.0.nodes.borrow(), self.0.visible.borrow());
        let mut node = rows.access_rows(AccessNode::new(AccessRole::Tree));
        if visible.is_empty() {
            node.description = Some(self.0.empty_text.borrow().clone()).filter(|t| !t.is_empty());
        }
        for pos in rows.access_range() {
            let Some(&(id, depth)) = visible.get(pos) else { continue };
            let item = &nodes[id.0];
            let editing = self.0.editing.get() == Some(id);
            let mut part = AccessNode::new(AccessRole::TreeItem)
                .name(if editing { self.0.edit.text() } else { item.text.clone() })
                .description(item.trailing.clone().unwrap_or_default())
                .rect(rows.row_rect(pos))
                .level(depth + 1)
                .position(pos, visible.len())
                .selected(rows.sel().contains(pos))
                .active(rows.sel().cursor() == Some(pos))
                .focusable()
                .clickable();
            if item.lazy || !item.children.is_empty() {
                part = part.expanded(item.expanded || self.filtering());
            }
            if self.0.checkboxes.get() {
                part = part.check_state(item.checked);
            }
            node.push_part(id.0 as u64, part);
        }
        Some(node)
    }

    /// Focus selects a row; a click does too, or flips its check box.
    fn access_action(&self, part: Option<u64>, action: &AccessAction) -> bool {
        let Some(id) = part.map(|key| TreeId(key as usize)) else {
            return self.0.rows.access_scroll(action);
        };
        let Some(pos) = self.position(id) else { return false };
        match action {
            AccessAction::ScrollIntoView => self.0.rows.reveal(pos),
            AccessAction::Expand | AccessAction::Collapse => {
                self.commit_edit();
                // A filter keeps everything open.
                if !self.filtering() {
                    self.user_expand(id, *action == AccessAction::Expand);
                }
            }
            AccessAction::Click if self.0.checkboxes.get() => {
                self.focus();
                self.user_check(id, !self.is_checked(id));
            }
            AccessAction::Click => {
                self.focus();
                self.0.rows.reveal(pos);
                // Past every chevron and check box.
                self.press_row(pos, Point::new(f32::MAX, self.0.rows.row_rect(pos).y));
            }
            AccessAction::Focus => {
                self.focus();
                self.commit_edit();
                if self.0.rows.go_to(pos) == Some(true) {
                    self.fire_select();
                }
            }
            _ => return false,
        }
        true
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let row_h = rows::row_height(text);
        let natural = Size::new(200.0, rows::natural_height(row_h, 0.0));
        let size = rows::size(constraints, self.0.width.get(), self.0.height.get(), natural);
        let r = Rect::new(origin, size);
        self.0.base.set_rect(r);
        let len = self.0.visible.borrow().len();
        self.0.rows.layout(r.inset(BORDER), row_h, len, 0.0);
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let focused = self.has_focus();
        let rows = &self.0.rows;
        rows.paint_frame(canvas, self.rect(), focused);
        let drag = self.0.drag.get();
        let dragged = drag.map(|(id, _)| id);
        rows.paint(canvas, input, focused, |canvas, pos, r, color| {
            if dragged.is_some_and(|d| self.id_at(pos) == Some(d)) {
                canvas.with_opacity(0.4, |canvas| self.paint_row(canvas, pos, r, color));
            } else {
                self.paint_row(canvas, pos, r, color);
            }
        });
        if let Some((_, Some((target, place)))) = drag {
            self.paint_drop(canvas, target, place);
        }
        if rows.len() == 0 {
            rows.paint_empty(canvas, &self.0.empty_text.borrow());
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let r = self.rect();
        if !(r.contains(press) && r.contains(release)) {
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
        if !self.0.draggable.get() || self.filtering() || self.0.editing.get().is_some() || !self.rect().contains(at) {
            return None;
        }
        let pos = rows.row_at(at)?;
        let on_control = |zone: Option<Rect>| zone.is_some_and(|z| z.contains(at));
        if on_control(self.chevron_zone(pos)) || on_control(self.check_zone(pos)) {
            return None;
        }
        let dragged = self.id_at(pos)?;
        let moved = Rc::new(Cell::new(false));
        {
            let (moved, tree) = (moved.clone(), self.clone());
            widget::on_drag_release(move |_| {
                let drag = tree.0.drag.take();
                if !moved.get() {
                    return true; // never moved: a click
                }
                if let Some((dragged, Some((target, place)))) = drag {
                    tree.drop_node(dragged, target, place);
                }
                false
            });
        }
        let tree = self.clone();
        Some(Box::new(move |p: Point| {
            if !moved.get() {
                if (p.x - at.x).hypot(p.y - at.y) < DRAG_THRESHOLD {
                    return;
                }
                moved.set(true);
            }
            tree.0.rows.edge_scroll(p);
            let target = tree.drop_target(dragged, p);
            tree.0.drag.set(Some((dragged, target)));
        }))
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        self.rect().contains(at) && self.0.rows.wheel(delta)
    }

    fn key(&self, key: &Key) -> bool {
        if self.0.editing.get().is_some() {
            match self.0.edit.key(key) {
                EditKey::Commit => self.commit_edit(),
                EditKey::Cancel => self.0.editing.set(None),
                EditKey::Edited => {}
                EditKey::Ignored => {
                    self.commit_edit();
                    return false;
                }
            }
            return true;
        }
        let rows = &self.0.rows;
        let cursor = rows.sel().cursor();
        let current = cursor.and_then(|p| self.id_at(p));
        let changed = match (key, current) {
            (Key::Enter, Some(id)) => {
                self.activate(id);
                return true;
            }
            (Key::Text(s), Some(id)) if s == "*" => {
                self.expand_subtree(id);
                return true;
            }
            (Key::Text(s), _) if s == " " && self.0.checkboxes.get() && !self.0.type_ahead.is_typing() => {
                self.toggle_selected_checks();
                return true;
            }
            (Key::Text(s), _) if !modifiers::current().command() => return self.type_to_find(s),
            (Key::Right, Some(id)) if self.has_children(id) && !self.filtering() => {
                if self.is_expanded(id) {
                    let child = self.children(id).first().copied();
                    child.and_then(|c| self.position(c)).and_then(|p| rows.go_to(p)).unwrap_or(false)
                } else {
                    self.user_expand(id, true);
                    false
                }
            }
            (Key::Left, Some(id)) => {
                if self.is_expanded(id) && self.has_children(id) && !self.filtering() {
                    self.user_expand(id, false);
                    false
                } else if let Some(p) = self.parent(id).and_then(|p| self.position(p)) {
                    rows.go_to(p).unwrap_or(false)
                } else {
                    false
                }
            }
            _ => match rows.key(key) {
                Some(changed) => changed,
                None => return false,
            },
        };
        if changed {
            self.fire_select();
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

    use crate::prelude::*;

    fn tree() -> (TreeView, TreeId, TreeId) {
        let tree = TreeView::new();
        let src = tree.add(TreeItem::new("src").children(["main.rs", "lib.rs"]));
        let docs = tree.add(TreeItem::new("docs").expanded(true).child("guide.md"));
        (tree, src, docs)
    }

    #[test]
    fn keys_expand_collapse_and_move() {
        let (tree, src, _) = tree();
        let selects = Rc::new(Cell::new(0));
        let s = selects.clone();
        tree.on_select(move |_| s.set(s.get() + 1));

        tree.key(&Key::Down); // src
        assert_eq!(tree.selected(), Some(src));
        tree.key(&Key::Right); // opens src
        assert!(tree.is_expanded(src));
        tree.key(&Key::Right); // to main.rs
        assert_eq!(tree.selected().map(|id| tree.text(id)).as_deref(), Some("main.rs"));
        tree.key(&Key::Down); // lib.rs
        tree.key(&Key::Left); // lib.rs is a leaf: up to src
        assert_eq!(tree.selected(), Some(src));
        tree.key(&Key::Left); // closes src
        assert!(!tree.is_expanded(src));
        tree.key(&Key::End);
        assert_eq!(tree.selected().map(|id| tree.text(id)).as_deref(), Some("guide.md"));
        assert_eq!(selects.get(), 5);
    }

    #[test]
    fn collapsing_moves_selection_to_the_parent() {
        let (tree, _, docs) = tree();
        let guide = tree.children(docs)[0];
        tree.select(guide);
        tree.set_expanded(docs, false);
        assert_eq!(tree.selected_ids(), vec![docs]);
        tree.select(guide); // opens docs again
        assert!(tree.is_expanded(docs));
        assert_eq!(tree.selected(), Some(guide));
    }

    #[test]
    fn chevron_click_toggles() {
        let Ok(text) = Text::load_default() else { return };
        let (tree, src, _) = tree();
        tree.layout(&text, Point::ZERO, Constraints::loose(Size::new(200.0, 300.0)));
        let row_h = tree.0.rows.row_h();
        let p = Point::new(1.0 + 4.0 + 8.0, 1.0 + row_h / 2.0);
        let mut out = Vec::new();
        tree.click(p, p, &mut out);
        out.into_iter().for_each(|a| a());
        assert!(tree.is_expanded(src));
        assert!(tree.selected().is_none(), "the chevron does not select");
    }

    #[test]
    fn checks_flow_down_and_up() {
        let tree = TreeView::new().checkboxes(true);
        let root =
            tree.add(TreeItem::new("all").children([
                TreeItem::new("a").children(["a1", "a2"]),
                TreeItem::new("b").checked(true).children(["b1"]),
            ]));
        let [a, b] = tree.children(root)[..] else { panic!() };
        let b1 = tree.children(b)[0];
        assert!(tree.is_checked(b1), "a checked parent checks its children");
        assert_eq!(tree.check_state(root), CheckState::Indeterminate);
        let a1 = tree.children(a)[0];
        tree.set_checked(a1, true);
        assert_eq!(tree.check_state(a), CheckState::Indeterminate);
        tree.set_checked(tree.children(a)[1], true);
        assert!(tree.is_checked(a));
        assert!(tree.is_checked(root), "everything is checked now");
        tree.set_checked(root, false);
        assert!(tree.checked().is_empty());
        tree.add_child(b, "b2");
        tree.set_checked(b, true);
        assert_eq!(tree.checked_leaves().len(), 2);
        // Space checks the selected node.
        tree.select(a);
        tree.key(&Key::Text(" ".into()));
        assert!(tree.is_checked(tree.children(a)[0]));
    }

    #[test]
    fn lazy_children_load_on_first_open() {
        let tree = TreeView::new();
        let loads = Rc::new(Cell::new(0));
        let l = loads.clone();
        tree.on_load(move |tree, id| {
            l.set(l.get() + 1);
            tree.add_child(id, TreeItem::new("child").lazy(true));
        });
        let root = tree.add(TreeItem::new("root").lazy(true));
        assert!(tree.has_children(root));
        assert_eq!(tree.visible_ids().len(), 1);
        tree.set_expanded(root, true);
        assert_eq!(tree.visible_ids().len(), 2);
        tree.set_expanded(root, false);
        tree.set_expanded(root, true);
        assert_eq!(loads.get(), 1, "loaded once");
        tree.expand_all();
        assert_eq!(loads.get(), 1, "expand_all does not load");
    }

    #[test]
    fn filter_keeps_ancestors() {
        let (tree, src, docs) = tree();
        tree.set_filter("LIB");
        let shown: Vec<String> = tree.visible_ids().iter().map(|&id| tree.text(id)).collect();
        assert_eq!(shown, ["src", "lib.rs"]);
        assert!(!tree.is_expanded(src), "filtering does not open nodes for good");
        tree.set_filter("");
        assert_eq!(tree.visible_ids(), vec![src, docs, tree.children(docs)[0]]);
        tree.set_filter("nothing");
        assert!(tree.visible_ids().is_empty());
    }

    #[test]
    fn moving_and_dropping_nodes() {
        let (tree, src, docs) = tree();
        let guide = tree.children(docs)[0];
        assert!(!tree.move_node(src, Some(src), 0), "not into itself");
        tree.drop_node(guide, src, DropPosition::Inside);
        assert_eq!(tree.children(src).last(), Some(&guide));
        assert!(tree.is_expanded(src));
        assert_eq!(tree.selected(), Some(guide));
        tree.drop_node(docs, src, DropPosition::Before);
        assert_eq!(tree.roots(), vec![docs, src]);
        let main = tree.children(src)[0];
        tree.drop_node(main, src, DropPosition::After);
        assert_eq!(tree.roots(), vec![docs, src, main]);
        assert_eq!(tree.parent(main), None);
        tree.remove(src);
        assert_eq!(tree.roots(), vec![docs, main]);
        assert_eq!(tree.find("lib.rs"), None);
        assert_eq!(tree.find("main.rs"), Some(main));
        assert_eq!(tree.depth(main), 0);
    }

    #[test]
    fn rename_and_type_to_find() {
        let (tree, src, docs) = tree();
        let names = Rc::new(RefCell::new(Vec::new()));
        let n = names.clone();
        tree.on_rename(move |_, _, name| {
            n.borrow_mut().push(name.to_string());
            true
        });
        tree.rename(src);
        tree.key(&Key::Text("source".into()));
        tree.key(&Key::Enter);
        assert_eq!(tree.text(src), "source");
        assert_eq!(names.borrow().as_slice(), ["source"]);
        tree.key(&Key::Text("d".into()));
        assert_eq!(tree.selected(), Some(docs));
        tree.0.type_ahead.reset();
        tree.select(src);
        tree.key(&Key::Text("*".into()));
        assert!(tree.is_expanded(src));
    }
}
