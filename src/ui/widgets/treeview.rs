use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::icons::{self, Icon};
use crate::ui::modifiers;
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, DragFn, Input, Key, Sizing, Widget, WidgetBase};
use crate::ui::widgets::rows::{self, rect, Rows, SelectionMode, BORDER, PAD_X};

/// How far each level is indented; also the room for the chevron.
const INDENT: f32 = 16.0;
const CHEVRON: f32 = 8.0;

type SelectFn = Box<dyn FnMut(&TreeView)>;
type ActivateFn = Box<dyn FnMut(&TreeView, TreeId)>;

/// Names one node of a `TreeView`. Stays valid until `clear`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TreeId(usize);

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
    children: Vec<TreeItem>,
}

impl TreeItem {
    pub fn new(text: impl Into<String>) -> Self {
        TreeItem {
            text: text.into(),
            ..TreeItem::default()
        }
    }

    /// Start with the children showing (default false).
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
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
    parent: Option<TreeId>,
    children: Vec<TreeId>,
    expanded: bool,
}

/// A hierarchy of text rows that open and close. Only the rows in view are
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
/// Left closes it (or goes to its parent), Enter opens/closes and
/// activates. `SelectionMode::Multiple` allows Ctrl/Shift selection.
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
    width: Cell<Sizing>,
    height: Cell<Sizing>,
    on_select: RefCell<Option<SelectFn>>,
    on_activate: RefCell<Option<ActivateFn>>,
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
            width: Cell::new(Sizing::Fill),
            height: Cell::new(Sizing::Fill),
            on_select: RefCell::new(None),
            on_activate: RefCell::new(None),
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

    /// Add a top-level node (and its children).
    pub fn add(&self, item: impl Into<TreeItem>) -> TreeId {
        let id = self.insert(None, item.into());
        self.0.roots.borrow_mut().push(id);
        self.refresh();
        id
    }

    /// Add a node under `parent`, at the end.
    pub fn add_child(&self, parent: TreeId, item: impl Into<TreeItem>) -> TreeId {
        let id = self.insert(Some(parent), item.into());
        self.0.nodes.borrow_mut()[parent.0].children.push(id);
        self.refresh();
        id
    }

    fn insert(&self, parent: Option<TreeId>, item: TreeItem) -> TreeId {
        let id = {
            let mut nodes = self.0.nodes.borrow_mut();
            nodes.push(Node {
                text: item.text,
                parent,
                children: Vec::new(),
                expanded: item.expanded,
            });
            TreeId(nodes.len() - 1)
        };
        for child in item.children {
            let c = self.insert(Some(id), child);
            self.0.nodes.borrow_mut()[id.0].children.push(c);
        }
        id
    }

    /// Remove every node.
    pub fn clear(&self) {
        self.0.nodes.borrow_mut().clear();
        self.0.roots.borrow_mut().clear();
        self.0.rows.sel().clear();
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
    }

    pub fn parent(&self, id: TreeId) -> Option<TreeId> {
        self.0.nodes.borrow()[id.0].parent
    }

    pub fn children(&self, id: TreeId) -> Vec<TreeId> {
        self.0.nodes.borrow()[id.0].children.clone()
    }

    pub fn is_expanded(&self, id: TreeId) -> bool {
        self.0.nodes.borrow()[id.0].expanded
    }

    /// Open or close a node. Selected rows that get hidden are dropped from
    /// the selection, which moves to `id` if nothing else is left.
    pub fn set_expanded(&self, id: TreeId, expanded: bool) {
        self.expand(id, expanded);
    }

    /// Like `set_expanded`; returns whether the selection changed.
    fn expand(&self, id: TreeId, expanded: bool) -> bool {
        if self.is_expanded(id) == expanded {
            return false;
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

    pub fn toggle(&self, id: TreeId) {
        self.set_expanded(id, !self.is_expanded(id));
    }

    pub fn expand_all(&self) {
        self.0.nodes.borrow_mut().iter_mut().for_each(|n| n.expanded = true);
        self.refresh();
    }

    pub fn collapse_all(&self) {
        self.0.nodes.borrow_mut().iter_mut().for_each(|n| n.expanded = false);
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
        let mut up = self.parent(id);
        while let Some(p) = up {
            self.0.nodes.borrow_mut()[p.0].expanded = true;
            up = self.parent(p);
        }
        self.refresh();
        if let Some(pos) = self.position(id) {
            self.0.rows.sel().select([pos]);
            self.0.rows.reveal(pos);
        }
    }

    pub fn clear_selection(&self) {
        self.0.rows.sel().clear();
    }

    /// What to do when the user changes the selection.
    pub fn on_select(&self, f: impl FnMut(&TreeView) + 'static) {
        *self.0.on_select.borrow_mut() = Some(Box::new(f));
    }

    /// What to do on a double-click or Enter. Gets the node.
    pub fn on_activate(&self, f: impl FnMut(&TreeView, TreeId) + 'static) {
        *self.0.on_activate.borrow_mut() = Some(Box::new(f));
    }

    fn id_at(&self, pos: usize) -> Option<TreeId> {
        self.0.visible.borrow().get(pos).map(|&(id, _)| id)
    }

    fn position(&self, id: TreeId) -> Option<usize> {
        self.0.visible.borrow().iter().position(|&(v, _)| v == id)
    }

    /// Rebuild the visible rows, keeping the same nodes selected where
    /// still shown. Returns whether the selection changed.
    fn refresh(&self) -> bool {
        let old = std::mem::take(&mut *self.0.visible.borrow_mut());
        let mut visible = Vec::new();
        {
            let nodes = self.0.nodes.borrow();
            fn walk(nodes: &[Node], id: TreeId, depth: usize, out: &mut Vec<(TreeId, usize)>) {
                out.push((id, depth));
                if nodes[id.0].expanded {
                    for &c in &nodes[id.0].children {
                        walk(nodes, c, depth + 1, out);
                    }
                }
            }
            for &r in self.0.roots.borrow().iter() {
                walk(&nodes, r, 0, &mut visible);
            }
        }
        let new_pos: HashMap<TreeId, usize> =
            visible.iter().enumerate().map(|(i, &(id, _))| (id, i)).collect();
        let len = visible.len();
        *self.0.visible.borrow_mut() = visible;
        let changed = self
            .0
            .rows
            .sel()
            .remap(|pos| old.get(pos).and_then(|(id, _)| new_pos.get(id).copied()));
        self.0.rows.set_len(len);
        changed
    }

    fn fire_select(&self) {
        rows::fire(&self.0.on_select, |f| f(self));
    }

    fn fire_activate(&self, id: TreeId) {
        rows::fire(&self.0.on_activate, |f| f(self, id));
    }

    fn has_children(&self, id: TreeId) -> bool {
        !self.0.nodes.borrow()[id.0].children.is_empty()
    }

    /// Open/close `id` and report it activated.
    fn activate(&self, id: TreeId) {
        if self.has_children(id) && self.expand(id, !self.is_expanded(id)) {
            self.fire_select();
        }
        self.fire_activate(id);
    }

    /// Where row `pos`'s chevron is clickable.
    fn chevron_zone(&self, pos: usize) -> Option<Rect> {
        let (id, depth) = *self.0.visible.borrow().get(pos)?;
        if !self.has_children(id) {
            return None;
        }
        let r = self.0.rows.row_rect(pos);
        Some(rect(r.x + PAD_X / 2.0 + depth as f32 * INDENT, r.y, INDENT, r.h))
    }

    fn press_row(&self, pos: usize, at: Point) {
        let Some(id) = self.id_at(pos) else { return };
        if self.chevron_zone(pos).is_some_and(|z| z.contains(at)) {
            if self.expand(id, !self.is_expanded(id)) {
                self.fire_select();
            }
            return;
        }
        let rows = &self.0.rows;
        let double = rows.double_click(pos);
        if rows.sel().click(pos, modifiers::current()) {
            self.fire_select();
        }
        if double {
            self.activate(id);
        }
    }
}

impl Widget for TreeView {
    fn base(&self) -> &WidgetBase {
        &self.0.base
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
        let t = theme::current();
        let focused = self.has_focus();
        let rows = &self.0.rows;
        rows.paint_frame(canvas, self.rect(), focused);
        let visible = self.0.visible.borrow();
        let nodes = self.0.nodes.borrow();
        let line_h = canvas.text().line_height(t.font_size);
        rows.paint(canvas, input, focused, |canvas, pos, r, color| {
            let (id, depth) = visible[pos];
            let node = &nodes[id.0];
            let x = r.x + PAD_X / 2.0 + depth as f32 * INDENT;
            if !node.children.is_empty() {
                let icon = if node.expanded { Icon::ChevronDown } else { Icon::ChevronRight };
                let area = rect(x + (INDENT - CHEVRON) / 2.0, r.y + (r.h - CHEVRON) / 2.0, CHEVRON, CHEVRON);
                let tint = if color == t.text { t.text_dim } else { color };
                icons::draw(canvas, icon, area, tint);
            }
            let at = Point::new(x + INDENT + 2.0, r.y + (r.h - line_h) / 2.0);
            canvas.draw_text(&node.text, at, t.font_size, color);
        });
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
            if let Some(pos) = row {
                this.press_row(pos, release);
            }
        }));
    }

    fn drag_start(&self, at: Point) -> Option<DragFn> {
        self.0.rows.drag_start(at)
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        self.rect().contains(at) && self.0.rows.wheel(delta)
    }

    fn key(&self, key: &Key) -> bool {
        let rows = &self.0.rows;
        let cursor = rows.sel().cursor();
        let current = cursor.and_then(|p| self.id_at(p));
        let changed = match (key, current) {
            (Key::Enter, Some(id)) => {
                self.activate(id);
                return true;
            }
            (Key::Right, Some(id)) if self.has_children(id) => {
                if self.is_expanded(id) {
                    let child = self.children(id)[0];
                    self.position(child).and_then(|p| rows.go_to(p)).unwrap_or(false)
                } else {
                    self.expand(id, true)
                }
            }
            (Key::Left, Some(id)) => {
                if self.is_expanded(id) {
                    self.expand(id, false)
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

    fn focusable(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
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
}
