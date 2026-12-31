//! Tells assistive tools (screen readers, voice control, switches) what is
//! in our windows, through AccessKit: AT-SPI on Linux and the BSDs, UI
//! Automation on Windows, NSAccessibility on macOS, UIKit on iOS.
//!
//! What there is to tell comes from `ui::access`. Nothing is built until a
//! tool asks, and then only what changed is sent.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use accesskit::{
    Action, ActionData, ActionHandler, ActionRequest, ActivationHandler, Affine, AriaCurrent, AutoComplete,
    DeactivationHandler, HasPopup, Invalid, Live, Node, NodeId, Orientation, Role, ScrollUnit, SortDirection,
    TextPosition, TextSelection, Toggled, TreeId, TreeInfo, TreeUpdate,
};
use accesskit_winit::Adapter;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::window::Window as OsWindow;
use zeroize::Zeroize;

use crate::base::geometry::Rect;
use crate::render::clusters::clusters;
use crate::ui::access::{
    sub_id, AccessAction, AccessItem, AccessLive, AccessNode, AccessRole, AccessText, AccessTree, TitleButton, ROOT,
};
use crate::ui::widgets::{Axis, CheckState, SortOrder};
use crate::ui::window::Window;

/// How far one line of scrolling goes, in logical pixels.
const LINE: f32 = 40.0;

/// AT-SPI knows values as numbers only, so there text goes elsewhere.
const NUMBERS_ONLY: bool = cfg!(all(unix, not(target_vendor = "apple")));

/// What the platform tells us, from whichever thread it likes.
#[derive(Default)]
struct Shared {
    requests: Mutex<Vec<ActionRequest>>,
    /// A tool is there.
    active: AtomicBool,
    /// It has nothing yet, so the next update must be everything.
    wants_all: AtomicBool,
}

struct Handler {
    shared: Arc<Shared>,
    /// Ends the event loop's sleep.
    proxy: EventLoopProxy<()>,
}

impl ActivationHandler for Handler {
    /// Widgets live on the UI thread, so it comes with the next update.
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.shared.wants_all.store(true, Ordering::Release);
        self.shared.active.store(true, Ordering::Release);
        let _ = self.proxy.send_event(());
        None
    }
}

impl ActionHandler for Handler {
    fn do_action(&mut self, request: ActionRequest) {
        self.shared.requests.lock().unwrap_or_else(|e| e.into_inner()).push(request);
        let _ = self.proxy.send_event(());
    }
}

impl DeactivationHandler for Handler {
    fn deactivate_accessibility(&mut self) {
        self.shared.active.store(false, Ordering::Release);
        let _ = self.proxy.send_event(());
    }
}

/// One OS window's connection to the assistive tools.
pub(crate) struct Access {
    adapter: Adapter,
    shared: Arc<Shared>,
    tree: Option<AccessTree>,
    /// What the tools have now.
    sent: HashMap<u64, Node>,
    /// Something may have changed that the picture doesn't show.
    stale: bool,
}

/// Whether windows must be created hidden, for `Access::new`.
pub(crate) const HIDDEN_FIRST: bool = true;

impl Access {
    /// Connect `os`, which must not have been shown yet.
    pub(crate) fn new(el: &ActiveEventLoop, os: &OsWindow, proxy: &EventLoopProxy<()>) -> Self {
        let shared = Arc::new(Shared::default());
        let handler = || Handler { shared: shared.clone(), proxy: proxy.clone() };
        let adapter = Adapter::with_direct_handlers(el, os, handler(), handler(), handler());
        Access { adapter, shared, tree: None, sent: HashMap::new(), stale: true }
    }

    /// Every event of the window goes through here first.
    pub(crate) fn process_event(&mut self, os: &OsWindow, event: &WindowEvent) {
        self.adapter.process_event(os, event);
    }

    /// Handlers ran: look again even if the next frame looks the same.
    pub(crate) fn mark_stale(&mut self) {
        self.stale = true;
    }

    /// Whether a tool has just come and needs a frame to be told about.
    pub(crate) fn wants_frame(&mut self) -> bool {
        if !self.shared.active.load(Ordering::Acquire) {
            self.tree = None;
            self.sent = HashMap::new();
            return false;
        }
        self.shared.wants_all.load(Ordering::Acquire)
    }

    /// After a frame: tell the tools what changed. `changed`: the picture
    /// did. `bar`: the title bar's buttons, if we draw it.
    pub(crate) fn update(
        &mut self,
        window: &Window,
        area: Rect,
        scale: f32,
        changed: bool,
        bar: impl FnOnce() -> Vec<TitleButton>,
    ) {
        let new = changed || self.stale || self.shared.wants_all.load(Ordering::Acquire);
        if !new || !self.shared.active.load(Ordering::Acquire) {
            return;
        }
        self.stale = false;
        let tree = AccessTree::build(window, area, &bar());
        let nodes = to_nodes(&tree, scale);
        let (sent, shared) = (&self.sent, &self.shared);
        self.adapter.update_if_active(|| {
            let all = shared.wants_all.swap(false, Ordering::AcqRel);
            to_update(&tree, &nodes, sent, all)
        });
        self.sent = nodes;
        self.tree = Some(tree);
    }

    /// What the tools want done, with the tree they mean.
    pub(crate) fn take_requests(&mut self) -> Vec<Request> {
        let requests = std::mem::take(&mut *self.shared.requests.lock().unwrap_or_else(|e| e.into_inner()));
        let Some(tree) = &self.tree else { return Vec::new() };
        requests.into_iter().filter_map(|r| to_request(tree, r)).collect()
    }
}

/// Something to do for an assistive tool.
pub(crate) enum Request {
    /// Press this button of our title bar.
    TitleButton(usize),
    Do(AccessTree, u64, AccessAction),
}

impl Request {
    /// Do it as a click or key press would. Handlers may have run after.
    pub(crate) fn perform(self) {
        if let Request::Do(tree, id, mut action) = self {
            tree.perform(id, &action);
            // May be a password.
            if let AccessAction::SetText(text) | AccessAction::InsertText(text) = &mut action {
                text.zeroize();
            }
        }
    }
}

fn to_request(tree: &AccessTree, request: ActionRequest) -> Option<Request> {
    let id = request.target_node.0;
    if let Some(button) = tree.title_button(id) {
        return (request.action == Action::Click).then_some(Request::TitleButton(button));
    }
    let action = to_action(tree.get(id)?, request.action, request.data)?;
    Some(Request::Do(tree.clone(), id, action))
}

fn to_action(item: &AccessItem, action: Action, data: Option<ActionData>) -> Option<AccessAction> {
    let node = &item.node;
    let scroll = |axis: Axis, forward: bool| {
        let page = if axis == Axis::Vertical { item.rect.h } else { item.rect.w } * 0.9;
        let by = if matches!(data, Some(ActionData::ScrollUnit(ScrollUnit::Item))) { LINE } else { page };
        AccessAction::Scroll(axis, if forward { by } else { -by })
    };
    Some(match action {
        Action::Click => AccessAction::Click,
        Action::Focus => AccessAction::Focus,
        Action::Blur => AccessAction::Blur,
        Action::Expand => AccessAction::Expand,
        Action::Collapse => AccessAction::Collapse,
        Action::Increment => AccessAction::Increment,
        Action::Decrement => AccessAction::Decrement,
        Action::ShowContextMenu => AccessAction::ShowMenu,
        Action::ScrollIntoView => AccessAction::ScrollIntoView,
        Action::ScrollUp => scroll(Axis::Vertical, false),
        Action::ScrollDown => scroll(Axis::Vertical, true),
        Action::ScrollLeft => scroll(Axis::Horizontal, false),
        Action::ScrollRight => scroll(Axis::Horizontal, true),
        Action::SetValue => match data? {
            ActionData::NumericValue(v) if node.adjustable => AccessAction::SetNumber(v),
            ActionData::NumericValue(v) => AccessAction::SetText(v.to_string()),
            ActionData::Value(text) if node.editable => AccessAction::SetText(text.into_string()),
            ActionData::Value(text) => AccessAction::SetNumber(text.trim().parse().ok()?),
            _ => return None,
        },
        Action::ReplaceSelectedText => match data? {
            ActionData::Value(text) => AccessAction::InsertText(text.into_string()),
            _ => return None,
        },
        Action::SetScrollOffset => match data? {
            ActionData::SetScrollOffset(to) => match (node.scroll_y, node.scroll_x) {
                (Some(y), _) if (to.y as f32 - y.at).abs() > 0.5 => {
                    AccessAction::Scroll(Axis::Vertical, to.y as f32 - y.at)
                }
                (_, Some(x)) => AccessAction::Scroll(Axis::Horizontal, to.x as f32 - x.at),
                _ => return None,
            },
            _ => return None,
        },
        Action::SetTextSelection => match data? {
            ActionData::SetTextSelection(selection) => {
                let text = node.text.as_ref()?;
                let runs = runs(text);
                let byte = |at: TextPosition| {
                    let run = (0..runs.len()).find(|&i| run_id(item.id, i) == at.node.0)?;
                    let run = &runs[run];
                    let before = run.lengths.iter().take(at.character_index).map(|&n| usize::from(n));
                    Some(run.bytes.start + before.sum::<usize>())
                };
                AccessAction::Select { anchor: byte(selection.anchor)?, caret: byte(selection.focus)? }
            }
            _ => return None,
        },
        _ => return None,
    })
}

/// What of `nodes` is not in `sent`, or `all` of them for a tool that has
/// nothing yet. What is gone needs no mention: its parent no longer lists it.
fn to_update(tree: &AccessTree, nodes: &HashMap<u64, Node>, sent: &HashMap<u64, Node>, all: bool) -> TreeUpdate {
    let new = nodes.iter().filter(|(id, node)| all || sent.get(id) != Some(node));
    let mut info = TreeInfo::new(NodeId(ROOT));
    info.toolkit_name = Some("limitless-ui".into());
    info.toolkit_version = Some(env!("CARGO_PKG_VERSION").into());
    TreeUpdate {
        nodes: new.map(|(id, node)| (NodeId(*id), node.clone())).collect(),
        tree: all.then_some(info),
        tree_id: TreeId::ROOT,
        focus: NodeId(tree.focus().id),
    }
}

/// Everything in `tree`, as AccessKit wants it.
fn to_nodes(tree: &AccessTree, scale: f32) -> HashMap<u64, Node> {
    let mut nodes = HashMap::with_capacity(tree.items().len());
    for item in tree.items() {
        let mut node = to_node(tree, item);
        let mut children: Vec<NodeId> = item.children.iter().map(|id| NodeId(*id)).collect();
        if let Some(text) = text_of(item) {
            // The text comes before the buttons in the field.
            children.splice(0..0, add_text(&mut nodes, &mut node, item, &text));
        }
        node.set_children(children);
        if item.id == ROOT {
            node.set_transform(Affine::scale(scale.into()));
        }
        nodes.insert(item.id, node);
    }
    nodes
}

/// The text to go through letter by letter. A field that has only a `value`
/// shows that.
fn text_of(item: &AccessItem) -> Option<AccessText> {
    let node = &item.node;
    let field = matches!(node.role, AccessRole::DateField | AccessRole::TimeField);
    match (&node.text, &node.value) {
        (Some(text), _) => Some(text.clone()),
        (None, Some(value)) if field && item.children.is_empty() => {
            Some(AccessText { text: value.clone(), ..AccessText::default() })
        }
        _ => None,
    }
}

fn to_role(tree: &AccessTree, item: &AccessItem) -> Role {
    let node = &item.node;
    let options = |item: &AccessItem| tree.children(item).any(|child| child.node.selected.is_some());
    match node.role {
        // Only there to hold others.
        AccessRole::Group if node.name.is_none() && node.description.is_none() && !node.focusable => {
            Role::GenericContainer
        }
        AccessRole::Group => Role::Group,
        AccessRole::Window => Role::Window,
        AccessRole::TitleBar => Role::TitleBar,
        AccessRole::Label => Role::Label,
        AccessRole::Heading => Role::Heading,
        AccessRole::Link => Role::Link,
        AccessRole::Image => Role::Image,
        AccessRole::Figure => Role::Figure,
        // Read line by line.
        AccessRole::Code => Role::Document,
        AccessRole::Keyboard => Role::Keyboard,
        AccessRole::Button => Role::Button,
        AccessRole::CheckBox => Role::CheckBox,
        AccessRole::Switch => Role::Switch,
        AccessRole::RadioGroup => Role::RadioGroup,
        AccessRole::RadioButton => Role::RadioButton,
        AccessRole::Slider => Role::Slider,
        AccessRole::SpinButton => Role::SpinButton,
        AccessRole::ProgressBar => Role::ProgressIndicator,
        AccessRole::Meter => Role::Meter,
        AccessRole::TextField => Role::TextInput,
        AccessRole::TextArea => Role::MultilineTextInput,
        AccessRole::PasswordField => Role::PasswordInput,
        AccessRole::ComboBox => Role::ComboBox,
        AccessRole::EditableComboBox => Role::EditableComboBox,
        AccessRole::DateField => Role::DateInput,
        AccessRole::TimeField => Role::TimeInput,
        AccessRole::ColorField => Role::ColorWell,
        AccessRole::List if options(item) => Role::ListBox,
        AccessRole::List => Role::List,
        AccessRole::ListItem if node.selected.is_some() => Role::ListBoxOption,
        AccessRole::ListItem => Role::ListItem,
        AccessRole::Table => Role::Table,
        AccessRole::Row => Role::Row,
        AccessRole::Cell => Role::Cell,
        AccessRole::ColumnHeader => Role::ColumnHeader,
        AccessRole::RowHeader => Role::RowHeader,
        AccessRole::Tree => Role::Tree,
        AccessRole::TreeItem => Role::TreeItem,
        AccessRole::TabList => Role::TabList,
        AccessRole::Tab => Role::Tab,
        AccessRole::TabPanel => Role::TabPanel,
        AccessRole::Toolbar => Role::Toolbar,
        AccessRole::Navigation => Role::Navigation,
        AccessRole::Menu => Role::Menu,
        AccessRole::MenuBar => Role::MenuBar,
        AccessRole::MenuItem => Role::MenuItem,
        AccessRole::MenuItemCheckBox => Role::MenuItemCheckBox,
        AccessRole::MenuItemRadio => Role::MenuItemRadio,
        AccessRole::Dialog => Role::Dialog,
        AccessRole::AlertDialog => Role::AlertDialog,
        AccessRole::Alert => Role::Alert,
        AccessRole::Status => Role::Status,
        AccessRole::ScrollArea => Role::ScrollView,
        AccessRole::Splitter => Role::Splitter,
    }
}

fn to_node(tree: &AccessTree, item: &AccessItem) -> Node {
    let n = &item.node;
    let role = to_role(tree, item);
    let mut node = Node::new(role);
    let r = item.rect;
    node.set_bounds(accesskit::Rect::new(r.x.into(), r.y.into(), (r.x + r.w).into(), (r.y + r.h).into()));

    match &n.name {
        // A text is its own value.
        Some(name) if role == Role::Label => node.set_value(name.as_str()),
        Some(name) => node.set_label(name.as_str()),
        None => {}
    }
    let (value, mut about) = spoken_value(n, role);
    if let Some(value) = value {
        node.set_value(value);
    }
    about.extend(n.description.clone());
    if !about.is_empty() {
        node.set_description(about.join(", "));
    }
    if let Some(text) = &n.placeholder {
        node.set_placeholder(text.as_str());
    }
    if let Some(keys) = &n.shortcut {
        node.set_keyboard_shortcut(keys.as_str());
    }

    if n.disabled {
        node.set_disabled();
    }
    if n.read_only || role == Role::Document {
        node.set_read_only();
    }
    if n.busy {
        node.set_busy();
    }
    if n.invalid {
        node.set_invalid(Invalid::True);
    }
    if n.modal {
        node.set_modal();
    }
    if n.multiselect {
        node.set_multiselectable();
    }
    if let Some(state) = n.checked {
        node.set_toggled(match state {
            CheckState::Checked => Toggled::True,
            CheckState::Unchecked => Toggled::False,
            CheckState::Indeterminate => Toggled::Mixed,
        });
    }
    match n.selected {
        // The page we are on.
        Some(on) if role == Role::Link => {
            if on {
                node.set_aria_current(AriaCurrent::Page);
            }
        }
        Some(on) => node.set_selected(on),
        None => {}
    }
    if let Some(open) = n.expanded {
        node.set_expanded(open);
        match role {
            Role::MenuItem => node.set_has_popup(HasPopup::Menu),
            Role::ComboBox | Role::EditableComboBox => node.set_has_popup(HasPopup::Listbox),
            Role::DateInput | Role::ColorWell => node.set_has_popup(HasPopup::Dialog),
            _ => {}
        }
    }
    if role == Role::EditableComboBox {
        node.set_auto_complete(AutoComplete::List);
    }
    if let Some(axis) = n.axis {
        node.set_orientation(if axis == Axis::Vertical { Orientation::Vertical } else { Orientation::Horizontal });
    }
    if let Some(live) = n.live {
        node.set_live(if live == AccessLive::Assertive { Live::Assertive } else { Live::Polite });
    }
    if let Some(level) = n.level {
        node.set_level(level - 1);
    }

    // How many there are goes on what holds them.
    if let Some((i, count)) = n.position.filter(|(i, count)| i < count) {
        if item.parent.and_then(|p| tree.get(p)).and_then(|p| set_size(tree, p)) == Some(count) {
            node.set_position_in_set(i);
        }
    }
    if let Some(count) = set_size(tree, item) {
        node.set_size_of_set(count);
    }
    if let Some((rows, columns)) = n.table_size {
        node.set_row_count(rows);
        node.set_column_count(columns);
    }
    if let Some((row, column)) = n.cell {
        node.set_row_index(row);
        if role != Role::Row {
            node.set_column_index(column);
        }
    }
    if let Some(order) = n.sort {
        node.set_sort_direction(match order {
            SortOrder::Ascending => SortDirection::Ascending,
            SortOrder::Descending => SortDirection::Descending,
        });
    }

    if let Some(range) = n.range {
        node.set_numeric_value(range.now);
        // A number box without limits has infinite ones.
        if range.min.is_finite() {
            node.set_min_numeric_value(range.min);
        }
        if range.max.is_finite() {
            node.set_max_numeric_value(range.max);
        }
        if range.step > 0.0 {
            node.set_numeric_value_step(range.step);
        }
    }
    if let Some(y) = n.scroll_y {
        node.set_scroll_y(y.at.into());
        node.set_scroll_y_min(0.0);
        node.set_scroll_y_max(y.max.into());
    }
    if let Some(x) = n.scroll_x {
        node.set_scroll_x(x.at.into());
        node.set_scroll_x_min(0.0);
        node.set_scroll_x_max(x.max.into());
    }
    if n.scroll_x.is_some() || n.scroll_y.is_some() {
        node.set_clips_children();
    }
    add_actions(&mut node, item);
    node
}

/// What to give as the value, and what to say about it in words where the
/// value alone would not be read out.
fn spoken_value(n: &AccessNode, role: Role) -> (Option<String>, Vec<String>) {
    let Some(value) = n.value.clone().filter(|_| n.text.is_none()) else { return (None, Vec::new()) };
    // "40%" next to the number 40 says it twice.
    let same = n.range.is_some_and(|r| {
        value.trim_end_matches('%').trim().parse::<f64>().is_ok_and(|v| (v - r.now).abs() <= 0.5 || v == r.now)
    });
    match role {
        // Read as text: see `text_of`.
        Role::DateInput => (Some(value), Vec::new()),
        Role::ComboBox
        | Role::ColorWell
        | Role::TimeInput
        | Role::Slider
        | Role::SpinButton
        | Role::ProgressIndicator
        | Role::Meter
        | Role::Splitter => (Some(value.clone()), if NUMBERS_ONLY && !same { vec![value] } else { Vec::new() }),
        _ => (None, vec![value]),
    }
}

/// How many items `item` holds, if its children agree on it.
fn set_size(tree: &AccessTree, item: &AccessItem) -> Option<usize> {
    let mut counts = tree.children(item).filter_map(|child| child.node.position).map(|(_, count)| count);
    let first = counts.next()?;
    counts.all(|count| count == first).then_some(first)
}

fn add_actions(node: &mut Node, item: &AccessItem) {
    let n = &item.node;
    let text = || String::new();
    let all = [
        (AccessAction::Click, &[Action::Click][..]),
        (AccessAction::Focus, &[Action::Focus, Action::Blur]),
        (AccessAction::Expand, &[Action::Expand, Action::Collapse]),
        (AccessAction::Increment, &[Action::Increment, Action::Decrement, Action::SetValue]),
        (AccessAction::SetText(text()), &[Action::SetValue]),
        (AccessAction::InsertText(text()), &[Action::ReplaceSelectedText]),
        (AccessAction::Select { anchor: 0, caret: 0 }, &[Action::SetTextSelection]),
        (AccessAction::Scroll(Axis::Vertical, 1.0), &[Action::ScrollUp, Action::ScrollDown, Action::SetScrollOffset]),
        (
            AccessAction::Scroll(Axis::Horizontal, 1.0),
            &[Action::ScrollLeft, Action::ScrollRight, Action::SetScrollOffset],
        ),
        (AccessAction::ShowMenu, &[Action::ShowContextMenu]),
    ];
    for (action, theirs) in all {
        if n.supports(&action) {
            theirs.iter().for_each(|action| node.add_action(*action));
        }
    }
    if item.id != ROOT {
        node.add_action(Action::ScrollIntoView);
    }
}

/// A piece of a text on one row.
struct Run {
    /// Which bytes of the text.
    bytes: Range<usize>,
    /// How many bytes each of its letters takes.
    lengths: Vec<u8>,
    rect: Option<Rect>,
    /// Goes on in the next run, on the same row.
    continued: bool,
}

/// AccessKit counts the letters of a run in a byte.
const RUN: usize = 255;

fn run_id(of: u64, i: usize) -> u64 {
    sub_id(sub_id(of, 1 << 63), i as u64)
}

/// `text` in rows, and long rows in pieces.
fn runs(text: &AccessText) -> Vec<Run> {
    let whole = &text.text;
    let mut rows: Vec<(Range<usize>, Option<Rect>)> =
        text.rows.iter().map(|(bytes, rect)| (bytes.clone(), Some(*rect))).collect();
    let mut end = 0;
    let covers = rows.iter().all(|(bytes, _)| {
        let fits = bytes.start == end && whole.get(bytes.clone()).is_some();
        end = bytes.end;
        fits
    });
    if rows.is_empty() || !covers || end != whole.len() {
        rows.clear();
        let mut at = 0;
        for line in whole.split_inclusive('\n') {
            rows.push((at..at + line.len(), None));
            at += line.len();
        }
        if whole.is_empty() || whole.ends_with('\n') {
            rows.push((at..at, None));
        }
    }
    let mut runs = Vec::with_capacity(rows.len());
    for (bytes, rect) in rows {
        let row = &whole[bytes.clone()];
        let mut lengths: Vec<u8> = Vec::with_capacity(row.len());
        for (_, letter) in clusters(row) {
            match u8::try_from(letter.len()) {
                Ok(n) => lengths.push(n),
                // A letter under a heap of accents.
                Err(_) => lengths.extend(letter.chars().map(|c| c.len_utf8() as u8)),
            }
        }
        let mut start = bytes.start;
        let pieces = lengths.chunks(RUN).count();
        for (i, piece) in lengths.chunks(RUN).enumerate() {
            let end = start + piece.iter().map(|&n| usize::from(n)).sum::<usize>();
            runs.push(Run { bytes: start..end, lengths: piece.to_vec(), rect, continued: i + 1 < pieces });
            start = end;
        }
        if pieces == 0 {
            runs.push(Run { bytes, lengths: Vec::new(), rect, continued: false });
        }
    }
    runs
}

/// Which letters of `text` start a word.
fn word_starts(text: &str, lengths: &[u8]) -> Vec<u8> {
    let (mut starts, mut at, mut space) = (Vec::new(), 0, true);
    for (i, n) in lengths.iter().enumerate() {
        let blank = text[at..].chars().next().is_none_or(char::is_whitespace);
        if space && !blank {
            starts.push(i as u8);
        }
        space = blank;
        at += usize::from(*n);
    }
    starts
}

/// Add the runs of `text` to `nodes` and the caret to `node`. Returns the
/// runs, as children of `node`.
fn add_text(nodes: &mut HashMap<u64, Node>, node: &mut Node, item: &AccessItem, text: &AccessText) -> Vec<NodeId> {
    let runs = runs(text);
    let id = |i: usize| NodeId(run_id(item.id, i));
    // The last run that starts before it: the next row's start is on that.
    let place = |at: usize| {
        let i = runs.iter().rposition(|run| run.bytes.start <= at).unwrap_or(0);
        let mut left = at.saturating_sub(runs[i].bytes.start);
        let index = runs[i].lengths.iter().take_while(|&&n| {
            let fits = left >= usize::from(n);
            left = left.saturating_sub(usize::from(n));
            fits
        });
        TextPosition { node: id(i), character_index: index.count() }
    };
    for (i, run) in runs.iter().enumerate() {
        let value = &text.text[run.bytes.clone()];
        let mut out = Node::new(Role::TextRun);
        out.set_word_starts(word_starts(value, &run.lengths));
        out.set_value(value);
        out.set_character_lengths(run.lengths.clone());
        let r = run.rect.unwrap_or(item.rect);
        out.set_bounds(accesskit::Rect::new(r.x.into(), r.y.into(), (r.x + r.w).into(), (r.y + r.h).into()));
        if run.continued {
            out.set_next_on_line(id(i + 1));
        }
        if i > 0 && runs[i - 1].continued {
            out.set_previous_on_line(id(i - 1));
        }
        nodes.insert(id(i).0, out);
    }
    if item.node.role != AccessRole::Code {
        node.set_text_selection(TextSelection { anchor: place(text.anchor), focus: place(text.caret) });
    }
    (0..runs.len()).map(id).collect()
}

#[cfg(test)]
#[path = "accessibility_tests.rs"]
mod tests;
