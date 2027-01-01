//! Accessibility: what screen readers and other assistive tools are told
//! about a window, and what they may do in it.
//!
//! We draw every widget ourselves, so the system knows nothing about them.
//! Each widget describes itself with an `AccessNode` (`Widget::access_node`):
//! what it is, its name, its value and state. An `AccessTree` collects those
//! of a whole window; `platform/accessibility.rs` hands it to the system
//! while a screen reader is running. What the user does there comes back as
//! an `AccessAction`.
//!
//! ```ignore
//! // A button with only an icon needs a name:
//! let close = Button::from_icon(Icon::Close).accessible_name("Close");
//!
//! // A widget of your own:
//! impl Widget for Knob {
//!     fn access_node(&self) -> Option<AccessNode> {
//!         Some(AccessNode::new(AccessRole::Slider).range(self.value(), 0.0, 10.0).step(1.0).adjustable())
//!     }
//!     fn access_action(&self, _part: Option<u64>, action: &AccessAction) -> bool {
//!         match action {
//!             AccessAction::Increment => self.set(self.value() + 1.0),
//!             AccessAction::Decrement => self.set(self.value() - 1.0),
//!             AccessAction::SetNumber(v) => self.set(*v),
//!             _ => return false, // clicks and focus need no code
//!         }
//!         true
//!     }
//!     // ...
//! }
//! ```

use std::cell::Cell;
use std::collections::HashMap;
use std::fmt;
use std::ops::Range;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::text::Text;
use crate::ui::finger;
use crate::ui::widget::{self, Action, Constraints, Key, Widget, WidgetBase};
use crate::ui::widgets::{Axis, Badge, CheckState, SortOrder, Tooltip};
use crate::ui::window::{Layer, Window, WindowRef};

/// What a node is. Decides what a screen reader calls it and which keys it
/// offers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AccessRole {
    /// Things that belong together; read out only if it has a name.
    #[default]
    Group,
    Window,
    TitleBar,
    /// Plain text: its name.
    Label,
    /// Set its size with `level`.
    Heading,
    Link,
    /// Left out if it has no name.
    Image,
    /// A chart or another drawing; the description sums it up.
    Figure,
    Code,
    /// A key or key combination to press.
    Keyboard,
    Button,
    CheckBox,
    Switch,
    RadioGroup,
    RadioButton,
    Slider,
    /// A number to type or step through.
    SpinButton,
    ProgressBar,
    /// A measured value, such as a gauge.
    Meter,
    TextField,
    TextArea,
    PasswordField,
    ComboBox,
    /// A combo box one can also type into.
    EditableComboBox,
    DateField,
    TimeField,
    ColorField,
    List,
    ListItem,
    Table,
    Row,
    Cell,
    ColumnHeader,
    RowHeader,
    Tree,
    TreeItem,
    TabList,
    Tab,
    TabPanel,
    Toolbar,
    /// Links to the places one can go in the app.
    Navigation,
    Menu,
    MenuBar,
    MenuItem,
    MenuItemCheckBox,
    MenuItemRadio,
    Dialog,
    /// A dialog that asks or warns.
    AlertDialog,
    /// Something important that just came up.
    Alert,
    /// Something that is good to know.
    Status,
    ScrollArea,
    /// A divider one can drag.
    Splitter,
}

/// How a change of a node is read out without the user going there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessLive {
    /// When the screen reader has finished what it is saying.
    Polite,
    /// At once.
    Assertive,
}

/// A number between two others.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AccessRange {
    pub now: f64,
    pub min: f64,
    pub max: f64,
    /// How far one step goes; 0 if there are none.
    pub step: f64,
}

/// How far something is scrolled along one axis, in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AccessScroll {
    pub at: f32,
    pub max: f32,
}

/// Text with a caret in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccessText {
    /// The text; for passwords, the dots that are shown.
    pub text: String,
    /// Where the caret is, in bytes.
    pub caret: usize,
    /// The other end of the selection; the same as `caret` without one.
    pub anchor: usize,
    /// The rows it is drawn in: their bytes, and where they are in the
    /// window. Together they cover the whole text. Left empty, each line of
    /// it is a row somewhere in the node.
    pub rows: Vec<(Range<usize>, Rect)>,
}

/// Something a screen reader (or the tool in use instead of a mouse and
/// keyboard) wants done.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum AccessAction {
    Click,
    Focus,
    Blur,
    Expand,
    Collapse,
    /// One step up.
    Increment,
    /// One step down.
    Decrement,
    SetNumber(f64),
    /// Replace the whole text or value.
    SetText(String),
    /// Type this over the selected text.
    InsertText(String),
    /// Select from `anchor` to `caret` (bytes of `AccessText::text`).
    Select {
        anchor: usize,
        caret: usize,
    },
    /// Scroll by this many logical pixels, toward the end if positive.
    Scroll(Axis, f32),
    /// Scroll whatever this is in until it shows.
    ScrollIntoView,
    /// Open the context menu.
    ShowMenu,
}

/// What a node has below it: a part of the same widget, or another widget.
#[allow(clippy::large_enum_variant)] // nearly all are parts
pub enum AccessChild {
    Part(AccessNode),
    Widget(Box<dyn Widget>),
}

impl Clone for AccessChild {
    fn clone(&self) -> Self {
        match self {
            AccessChild::Part(node) => AccessChild::Part(node.clone()),
            AccessChild::Widget(widget) => AccessChild::Widget(widget.clone_box()),
        }
    }
}

impl fmt::Debug for AccessChild {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AccessChild::Part(node) => node.fmt(f),
            AccessChild::Widget(_) => f.write_str("Widget"),
        }
    }
}

impl PartialEq for AccessChild {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (AccessChild::Part(a), AccessChild::Part(b)) => a == b,
            (AccessChild::Widget(a), AccessChild::Widget(b)) => std::ptr::eq(a.base(), b.base()),
            _ => false,
        }
    }
}

/// What a widget, or a part of one, tells assistive tools about itself. Made
/// with `AccessNode::new(role)` and the methods below.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct AccessNode {
    pub role: AccessRole,
    /// Which part of its widget this is; see `part`.
    pub key: u64,
    /// What it is called: a button's text, a field's label.
    pub name: Option<String>,
    /// More about it, read out after the rest.
    pub description: Option<String>,
    /// What is chosen or entered in it, as text.
    pub value: Option<String>,
    /// The hint shown while it is empty.
    pub placeholder: Option<String>,
    /// The keys that do the same from anywhere: "Ctrl+S".
    pub shortcut: Option<String>,
    /// Where it is in the window; the widget's own rect if `None`.
    pub rect: Option<Rect>,
    pub disabled: bool,
    pub read_only: bool,
    /// Still loading.
    pub busy: bool,
    /// What was entered is not valid.
    pub invalid: bool,
    /// Blocks everything behind it.
    pub modal: bool,
    /// More than one of the items in it can be selected.
    pub multiselect: bool,
    pub checked: Option<CheckState>,
    pub selected: Option<bool>,
    pub expanded: Option<bool>,
    /// The item the keyboard is on inside the focused widget (or an open
    /// menu).
    pub active: bool,
    /// How deep it is in a tree, or how large a heading; from 1.
    pub level: Option<usize>,
    /// Which one it is (from 0), of how many.
    pub position: Option<(usize, usize)>,
    /// A table's rows and columns, those not in view included.
    pub table_size: Option<(usize, usize)>,
    /// Which row and column of the table it is in, from 0.
    pub cell: Option<(usize, usize)>,
    /// How a column is sorted.
    pub sort: Option<SortOrder>,
    /// Lies on its side or stands up (sliders, dividers, tabs).
    pub axis: Option<Axis>,
    pub range: Option<AccessRange>,
    pub text: Option<AccessText>,
    pub scroll_x: Option<AccessScroll>,
    pub scroll_y: Option<AccessScroll>,
    pub live: Option<AccessLive>,
    /// Takes `Click`.
    pub clickable: bool,
    /// Takes `Increment`, `Decrement` and `SetNumber`.
    pub adjustable: bool,
    /// Takes `SetText`, and with a `text` also `InsertText` and `Select`.
    pub editable: bool,
    /// Takes `Focus`. Set for every widget that is `focusable`.
    pub focusable: bool,
    /// Takes `ShowMenu`. Set for every widget with a context menu.
    pub has_menu: bool,
    pub children: Vec<AccessChild>,
    /// Nothing is in it but its `children`: see `only`.
    pub only: bool,
}

impl AccessNode {
    pub fn new(role: AccessRole) -> Self {
        AccessNode { role, ..AccessNode::default() }
    }

    /// What it is called. Empty names are ignored.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = filled(name);
        self
    }

    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = filled(text);
        self
    }

    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = filled(value);
        self
    }

    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = filled(text);
        self
    }

    pub fn shortcut(mut self, keys: impl Into<String>) -> Self {
        self.shortcut = filled(keys);
        self
    }

    /// Where a part is. The widget itself is where it was laid out.
    pub fn rect(mut self, rect: Rect) -> Self {
        self.rect = Some(rect);
        self
    }

    pub fn disabled(mut self, on: bool) -> Self {
        self.disabled = on;
        self
    }

    pub fn read_only(mut self, on: bool) -> Self {
        self.read_only = on;
        self
    }

    pub fn busy(mut self, on: bool) -> Self {
        self.busy = on;
        self
    }

    pub fn invalid(mut self, on: bool) -> Self {
        self.invalid = on;
        self
    }

    pub fn modal(mut self, on: bool) -> Self {
        self.modal = on;
        self
    }

    pub fn multiselect(mut self, on: bool) -> Self {
        self.multiselect = on;
        self
    }

    pub fn checked(mut self, on: bool) -> Self {
        self.checked = Some(if on { CheckState::Checked } else { CheckState::Unchecked });
        self
    }

    pub fn check_state(mut self, state: CheckState) -> Self {
        self.checked = Some(state);
        self
    }

    pub fn selected(mut self, on: bool) -> Self {
        self.selected = Some(on);
        self
    }

    /// Opens and closes, and is open now or not. Takes `Expand` and
    /// `Collapse`; clicking it does those too unless you handle them.
    pub fn expanded(mut self, open: bool) -> Self {
        self.expanded = Some(open);
        self
    }

    pub fn active(mut self, on: bool) -> Self {
        self.active = on;
        self
    }

    pub fn level(mut self, level: usize) -> Self {
        self.level = Some(level.max(1));
        self
    }

    /// It is number `index` (from 0) of `count`.
    pub fn position(mut self, index: usize, count: usize) -> Self {
        self.position = Some((index, count));
        self
    }

    pub fn table_size(mut self, rows: usize, columns: usize) -> Self {
        self.table_size = Some((rows, columns));
        self
    }

    pub fn cell(mut self, row: usize, column: usize) -> Self {
        self.cell = Some((row, column));
        self
    }

    pub fn sort(mut self, order: Option<SortOrder>) -> Self {
        self.sort = order;
        self
    }

    pub fn axis(mut self, axis: Axis) -> Self {
        self.axis = Some(axis);
        self
    }

    pub fn range(mut self, now: f64, min: f64, max: f64) -> Self {
        self.range = Some(AccessRange { now, min, max, step: 0.0 });
        self
    }

    /// How far one step of the `range` goes.
    pub fn step(mut self, step: f64) -> Self {
        if let Some(range) = &mut self.range {
            range.step = step;
        }
        self
    }

    pub fn text(mut self, text: AccessText) -> Self {
        self.text = Some(text);
        self
    }

    /// Scrolls up and down: `at` of at most `max` logical pixels.
    pub fn scroll_y(mut self, at: f32, max: f32) -> Self {
        self.scroll_y = (max > 0.0).then_some(AccessScroll { at, max });
        self
    }

    /// Scrolls sideways.
    pub fn scroll_x(mut self, at: f32, max: f32) -> Self {
        self.scroll_x = (max > 0.0).then_some(AccessScroll { at, max });
        self
    }

    pub fn live(mut self, live: AccessLive) -> Self {
        self.live = Some(live);
        self
    }

    /// Can be clicked. Unless `access_action` takes `Click`, the widget gets
    /// a mouse click in the middle of this node.
    pub fn clickable(mut self) -> Self {
        self.clickable = true;
        self
    }

    /// Its `range` can be changed: `access_action` takes `Increment`,
    /// `Decrement` and `SetNumber`.
    pub fn adjustable(mut self) -> Self {
        self.adjustable = true;
        self
    }

    /// The keyboard can get to this part. `Focus` goes to `access_action`
    /// first, then the widget gets the focus.
    pub fn focusable(mut self) -> Self {
        self.focusable = true;
        self
    }

    /// Its text or value can be changed: `access_action` takes `SetText`.
    pub fn editable(mut self) -> Self {
        self.editable = true;
        self
    }

    /// Add a part of the widget that is not a widget itself: a row, a tab.
    /// `key` tells it from the widget's other parts, those inside parts
    /// included, and comes back with its actions. It should stay the same
    /// while the part does, e.g. when rows are sorted.
    pub fn part(mut self, key: u64, node: AccessNode) -> Self {
        self.push_part(key, node);
        self
    }

    /// `part` for loops.
    pub fn push_part(&mut self, key: u64, mut node: AccessNode) {
        node.key = key;
        self.children.push(AccessChild::Part(node));
    }

    /// Put a widget here. Only needed to choose the order, or for widgets
    /// not in a container: a container's children that are not mentioned
    /// follow after everything else.
    pub fn widget(mut self, widget: &dyn Widget) -> Self {
        self.push_widget(widget);
        self
    }

    /// `widget` for loops.
    pub fn push_widget(&mut self, widget: &dyn Widget) {
        self.children.push(AccessChild::Widget(widget.clone_box()));
    }

    /// Leave out the container's children that are not mentioned with
    /// `widget`: they are laid out, but closed or behind others.
    pub fn only(mut self) -> Self {
        self.only = true;
        self
    }

    /// Whether `action` can be asked of it.
    pub fn supports(&self, action: &AccessAction) -> bool {
        if *action == AccessAction::ScrollIntoView {
            return true;
        }
        !self.disabled
            && match action {
                AccessAction::Click => self.clickable,
                AccessAction::Focus | AccessAction::Blur => self.focusable,
                AccessAction::Expand | AccessAction::Collapse => self.expanded.is_some(),
                AccessAction::Increment | AccessAction::Decrement | AccessAction::SetNumber(_) => {
                    self.adjustable && !self.read_only
                }
                AccessAction::SetText(_) => self.editable && !self.read_only,
                AccessAction::InsertText(_) => self.editable && !self.read_only && self.text.is_some(),
                // Code is only read.
                AccessAction::Select { .. } => self.text.is_some() && self.role != AccessRole::Code,
                AccessAction::Scroll(Axis::Horizontal, _) => self.scroll_x.is_some(),
                AccessAction::Scroll(Axis::Vertical, _) => self.scroll_y.is_some(),
                AccessAction::ScrollIntoView => true,
                AccessAction::ShowMenu => self.has_menu,
            }
    }
}

fn filled(text: impl Into<String>) -> Option<String> {
    let text: String = text.into();
    (!text.trim().is_empty()).then_some(text)
}

/// What an app said about a widget, over what it says itself.
#[derive(Clone, Debug, Default)]
pub(crate) struct AccessInfo {
    pub(crate) name: Option<String>,
    pub(crate) description: Option<String>,
}

thread_local! {
    /// The number the last widget got. The first ones are for what is in no
    /// widget (`ROOT`, `TITLE_BAR`).
    static LAST_ID: Cell<u64> = const { Cell::new(16) };
}

/// A number no other widget has.
pub(crate) fn new_widget_id() -> u64 {
    LAST_ID.with(|last| {
        last.set(last.get() + 1);
        last.get()
    })
}

/// The window's node.
pub(crate) const ROOT: u64 = 1;
/// Stands for a widget: the title bar we draw.
const TITLE_BAR: u64 = 2;

/// A number for part `key` of what has number `of`, the same every time.
/// (The last step of splitmix64: different pairs giving the same number are
/// not to be expected.)
pub(crate) fn sub_id(of: u64, key: u64) -> u64 {
    let mut z = of.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ key.wrapping_add(0x6a09_e667_f3bc_c909);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (z ^ (z >> 31)).max(ROOT + 1)
}

/// One node of an `AccessTree`.
#[derive(Clone, Debug, PartialEq)]
pub struct AccessItem {
    /// The same from one tree to the next.
    pub id: u64,
    /// `None` for the window itself.
    pub parent: Option<u64>,
    /// In reading order.
    pub children: Vec<u64>,
    /// Without its `children`, which are items of their own.
    pub node: AccessNode,
    pub rect: Rect,
    /// The widget it belongs to, and which part of it.
    widget: u64,
    part: Option<u64>,
}

/// Everything in a window, as a screen reader gets it. `AccessTree::of`
/// makes one without showing the window, to test widgets with:
///
/// ```ignore
/// let tree = AccessTree::of(&window, &text, Size::new(400.0, 300.0));
/// let save = tree.find("Save").unwrap();
/// assert_eq!(save.node.role, AccessRole::Button);
/// tree.perform(save.id, &AccessAction::Click);
/// println!("{tree}"); // an outline of it
/// ```
#[derive(Clone, Default)]
pub struct AccessTree {
    window: WindowRef,
    items: Vec<AccessItem>,
    index: HashMap<u64, usize>,
    focus: u64,
}

/// A button of the title bar we draw ourselves.
#[derive(Clone, Debug)]
pub(crate) struct TitleButton {
    pub(crate) name: &'static str,
    pub(crate) rect: Rect,
}

impl AccessTree {
    /// Lay `window` out at `size` (logical pixels) and describe it.
    pub fn of(window: &Window, text: &Text, size: Size) -> Self {
        let all = Constraints::loose(size);
        window.begin_layout();
        window.content().layout(text, Point::ZERO, Constraints::tight(size));
        for (layer, _) in window.layers() {
            layer.layout(text, Point::ZERO, all);
        }
        window.toasts().layout(text, Point::ZERO, all);
        Self::build(window, Rect::new(Point::ZERO, size), &[])
    }

    /// Describe `window` as it was last laid out. `bar`: the buttons of the
    /// title bar, if we draw it.
    pub(crate) fn build(window: &Window, rect: Rect, bar: &[TitleButton]) -> Self {
        let mut b = Builder { window, items: Vec::new(), index: HashMap::new(), focused: None, active: Vec::new() };
        let root = AccessNode::new(AccessRole::Window).name(window.title());
        b.push(ROOT, None, root, rect, 0, None);

        if !bar.is_empty() {
            let mut node = AccessNode::new(AccessRole::TitleBar).rect(rect);
            for (i, button) in bar.iter().enumerate() {
                let part = AccessNode::new(AccessRole::Button).name(button.name).rect(button.rect).clickable();
                node.push_part(i as u64, part);
            }
            b.node(node, rect, TITLE_BAR, None, ROOT);
        }

        // Only a dialog and what is above it can be used while it is open.
        let layers = window.layers();
        let dialog = layers.iter().rposition(|(_, kind)| *kind == Layer::Modal);
        if dialog.is_none() {
            b.widget(window.content(), ROOT);
        }
        let mut top = None;
        for (layer, kind) in layers.iter().skip(dialog.unwrap_or(0)) {
            let (first, active) = (b.items.len(), b.active.len());
            b.widget(layer.as_ref(), ROOT);
            // The menu's or list's own: widgets in a popover have the focus or not.
            let own = b.active[active..].iter().rfind(|(widget, _)| *widget == layer.base().access_id());
            top = Some((*kind, b.items.get(first).map(|i| i.id), own.copied()));
        }
        b.widget(window.toasts(), ROOT);

        // The last one is the innermost: the field in a row, not the row.
        let focused = b.focused;
        let in_focused =
            b.active.iter().rfind(|(widget, _)| Some(*widget) == focused.map(|(w, _)| w)).map(|(_, id)| *id);
        let focused = focused.map(|(_, id)| id);
        let focus = match top {
            // A menu gets the keys, whatever has the focus.
            Some((Layer::Menu, menu, active)) => active.map(|(_, id)| id).or(menu),
            // The focused field's list of choices.
            Some((Layer::Popup, _, active)) => active.map(|(_, id)| id).or(in_focused).or(focused),
            Some((Layer::Modal, dialog, _)) => in_focused.or(focused).or(dialog),
            None => in_focused.or(focused),
        };
        let focus = focus.unwrap_or(ROOT);
        AccessTree { window: window.downgrade(), items: b.items, index: b.index, focus }
    }

    /// The window's node.
    pub fn root(&self) -> &AccessItem {
        &self.items[0]
    }

    /// Every node, parents before their children.
    pub fn items(&self) -> &[AccessItem] {
        &self.items
    }

    pub fn get(&self, id: u64) -> Option<&AccessItem> {
        self.items.get(*self.index.get(&id)?)
    }

    /// The node the keyboard is on; the window if nothing has focus.
    pub fn focus(&self) -> &AccessItem {
        self.get(self.focus).unwrap_or(self.root())
    }

    /// The first node called `name`.
    pub fn find(&self, name: &str) -> Option<&AccessItem> {
        self.items.iter().find(|i| i.node.name.as_deref() == Some(name))
    }

    /// Every node that is a `role`, in reading order of their parents.
    pub fn all(&self, role: AccessRole) -> Vec<&AccessItem> {
        self.items.iter().filter(|i| i.node.role == role).collect()
    }

    /// The nodes right below `item`.
    pub fn children<'a>(&'a self, item: &'a AccessItem) -> impl Iterator<Item = &'a AccessItem> {
        item.children.iter().filter_map(|id| self.get(*id))
    }

    /// Which of the title bar's buttons node `id` is.
    #[cfg_attr(not(all(feature = "accessibility", not(target_os = "android"))), allow(dead_code))]
    pub(crate) fn title_button(&self, id: u64) -> Option<usize> {
        let item = self.get(id).filter(|i| i.widget == TITLE_BAR)?;
        item.part.map(|key| key as usize)
    }

    /// Do `action` with node `id`, the way a click or key press would.
    /// Returns whether it was done: false if it can't be, or if the node is
    /// gone. Handlers may have run then, which may have changed anything.
    pub fn perform(&self, id: u64, action: &AccessAction) -> bool {
        let (Some(window), Some(item)) = (self.window.get(), self.get(id)) else {
            return false;
        };
        if !item.node.supports(action) {
            return false;
        }
        let Some((widget, transient)) = find_widget(&window, item.widget) else {
            return false;
        };
        window.hide_tooltip();
        let widget = widget.as_ref();
        // As a press outside of them does.
        let close_popups = || !transient && window.close_transient_layers();
        match action {
            AccessAction::ScrollIntoView => {
                // First in the widget (a list's row), then what that is in.
                widget.access_action(item.part, action);
                window.scroll_to_show(widget.base(), within(item.rect, widget.rect()));
                true
            }
            AccessAction::Blur => {
                if window.is_focused(widget.base()) {
                    window.clear_focus();
                }
                true
            }
            AccessAction::Scroll(axis, by) => {
                widget.access_action(item.part, action)
                    || finger::along(*axis, || widget.scroll(middle(item.rect, widget.rect()), -by))
            }
            AccessAction::ShowMenu => {
                let Some(open) = widget.base().context() else { return false };
                close_popups();
                open(&window, middle(item.rect, widget.rect()));
                true
            }
            AccessAction::Focus => {
                if !window.is_focused(widget.base()) {
                    close_popups();
                }
                let taken = widget.access_action(item.part, action);
                if !taken && !widget.focusable() {
                    return false;
                }
                if widget.focusable() && !window.is_focused(widget.base()) {
                    window.set_focus(widget.clone_box());
                }
                true
            }
            AccessAction::Expand | AccessAction::Collapse => {
                let open = *action == AccessAction::Expand;
                if item.node.expanded == Some(open) {
                    return true;
                }
                let taken = widget.access_action(item.part, action);
                if !taken && !(close_popups() && !open) {
                    click(&window, widget, middle(item.rect, widget.rect()));
                }
                true
            }
            AccessAction::Click => {
                // A field's open list: a click on the field closes it.
                let closed = close_popups();
                if closed && item.part.is_none() && item.node.expanded == Some(true) {
                    return true;
                }
                if !widget.access_action(item.part, action) {
                    click(&window, widget, middle(item.rect, widget.rect()));
                }
                true
            }
            AccessAction::InsertText(text) => {
                if widget.access_action(item.part, action) {
                    return true;
                }
                if !window.is_focused(widget.base()) {
                    close_popups();
                    window.set_focus(widget.clone_box());
                }
                widget.key(&Key::Text(text.clone()))
            }
            AccessAction::Increment
            | AccessAction::Decrement
            | AccessAction::SetNumber(_)
            | AccessAction::SetText(_)
            | AccessAction::Select { .. } => widget.access_action(item.part, action),
        }
    }
}

/// An outline: one node per line, indented below its parent.
impl fmt::Display for AccessTree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fn line(tree: &AccessTree, item: &AccessItem, depth: usize, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            let n = &item.node;
            write!(f, "{:indent$}{:?}", "", n.role, indent = depth * 2)?;
            if let Some(name) = &n.name {
                write!(f, " {name:?}")?;
            }
            if let Some(value) = &n.value {
                write!(f, " value={value:?}")?;
            }
            if let Some(text) = &n.text {
                write!(f, " text={:?}", text.text)?;
            }
            if let Some(r) = &n.range {
                write!(f, " {} ({} to {})", r.now, r.min, r.max)?;
            }
            if let Some(text) = &n.description {
                write!(f, " ({text})")?;
            }
            if let Some((i, of)) = n.position {
                write!(f, " {}/{of}", i + 1)?;
            }
            for (state, on) in [
                ("checked", n.checked == Some(CheckState::Checked)),
                ("partly-checked", n.checked == Some(CheckState::Indeterminate)),
                ("selected", n.selected == Some(true)),
                ("open", n.expanded == Some(true)),
                ("closed", n.expanded == Some(false)),
                ("disabled", n.disabled),
                ("read-only", n.read_only),
                ("busy", n.busy),
                ("invalid", n.invalid),
                ("modal", n.modal),
                ("focused", item.id == tree.focus && item.parent.is_some()),
            ] {
                if on {
                    write!(f, " {state}")?;
                }
            }
            writeln!(f)?;
            tree.children(item).try_for_each(|child| line(tree, child, depth + 1, f))
        }
        line(self, self.root(), 0, f)
    }
}

struct Builder<'a> {
    window: &'a Window,
    items: Vec<AccessItem>,
    index: HashMap<u64, usize>,
    /// The focused widget and its node.
    focused: Option<(u64, u64)>,
    /// Nodes with `active` set, and their widgets.
    active: Vec<(u64, u64)>,
}

impl Builder<'_> {
    /// Add a node. Returns the number it got.
    fn push(
        &mut self,
        mut id: u64,
        parent: Option<u64>,
        node: AccessNode,
        rect: Rect,
        widget: u64,
        part: Option<u64>,
    ) -> u64 {
        // Two parts with one key: they must differ all the same.
        while self.index.contains_key(&id) {
            id = sub_id(id, 1);
        }
        if let Some(parent) = parent.and_then(|p| self.index.get(&p)) {
            self.items[*parent].children.push(id);
        }
        if node.active {
            self.active.push((widget, id));
        }
        self.index.insert(id, self.items.len());
        self.items.push(AccessItem { id, parent, children: Vec::new(), node, rect, widget, part });
        id
    }

    /// Add `widget` and what is in it below `parent`.
    fn widget(&mut self, widget: &dyn Widget, parent: u64) {
        let base = widget.base();
        if !widget.is_visible() || !self.window.shows(base) {
            return;
        }
        let info = base.access_info();
        let node = match widget.access_node() {
            Some(node) => node,
            // Someone named it, so it means something.
            None if info.name.is_some() => AccessNode::new(AccessRole::Group),
            None => {
                self.children_of(widget, parent, &[]);
                return;
            }
        };
        let node = complete(node, widget, info);
        // A picture nobody described says nothing, and so does an empty text.
        let says = matches!(node.role, AccessRole::Image | AccessRole::Label);
        if says && node.name.is_none() && node.value.is_none() && node.children.is_empty() {
            return;
        }
        let id = base.access_id();
        let (only, mentioned) = (node.only, node_widgets(&node));
        let at = self.node(node, base.rect(), id, None, parent);
        if self.window.is_focused(base) {
            self.focused = Some((id, at));
        }
        if !only {
            self.children_of(widget, at, &mentioned);
        }
    }

    /// Add a container's children, but not those in `mentioned`.
    fn children_of(&mut self, widget: &dyn Widget, parent: u64, mentioned: &[*const WidgetBase]) {
        if let Some(container) = widget.as_container() {
            container.children().for_each(|child| {
                if !mentioned.contains(&(child.base() as *const _)) {
                    self.widget(child, parent);
                }
            });
        }
    }

    /// Add `node`, of a widget at `rect`, and what it says is in it.
    fn node(&mut self, mut node: AccessNode, rect: Rect, widget: u64, part: Option<u64>, parent: u64) -> u64 {
        let children = std::mem::take(&mut node.children);
        let own = node.rect.unwrap_or(rect);
        let id = part.map_or(widget, |key| sub_id(widget, key));
        let id = self.push(id, Some(parent), node, own, widget, part);
        for child in children {
            match child {
                AccessChild::Part(node) => {
                    let key = node.key;
                    self.node(node, rect, widget, Some(key), id);
                }
                AccessChild::Widget(w) => self.widget(w.as_ref(), id),
            }
        }
        id
    }
}

/// Fill in what comes from elsewhere: the app, the tooltip, the badge.
fn complete(mut node: AccessNode, widget: &dyn Widget, info: AccessInfo) -> AccessNode {
    node.focusable |= widget.focusable();
    node.has_menu |= widget.base().context().is_some();
    if info.name.is_some() {
        node.name = info.name;
    }
    if info.description.is_some() {
        node.description = info.description;
    }
    if node.name.is_none() || node.description.is_none() {
        if let Some(tip) = Tooltip::text(widget).filter(|t| !t.trim().is_empty()) {
            if node.name.is_none() {
                node.name = Some(tip);
            } else if node.name.as_deref() != Some(&*tip) {
                node.description = Some(tip);
            }
        }
    }
    if let Some(badge) = Badge::of(widget).map(|b| b.text()).filter(|t| !t.is_empty()) {
        node.description = Some(match node.description {
            Some(text) => format!("{badge}, {text}"),
            None => badge,
        });
    }
    node
}

/// The widgets that `node` and its parts mention.
fn node_widgets(node: &AccessNode) -> Vec<*const WidgetBase> {
    let mut out = Vec::new();
    for child in &node.children {
        match child {
            AccessChild::Part(node) => out.extend(node_widgets(node)),
            AccessChild::Widget(w) => out.push(w.base() as *const _),
        }
    }
    out
}

/// The widget with number `id` in `window`, and whether it is in a popup or
/// menu.
fn find_widget(window: &Window, id: u64) -> Option<(Box<dyn Widget>, bool)> {
    fn in_node(node: AccessNode, id: u64) -> Option<Box<dyn Widget>> {
        node.children.into_iter().find_map(|child| match child {
            AccessChild::Part(node) => in_node(node, id),
            AccessChild::Widget(w) => find(w.as_ref(), id),
        })
    }
    fn find(widget: &dyn Widget, id: u64) -> Option<Box<dyn Widget>> {
        if !widget.is_visible() {
            return None;
        }
        if widget.base().access_id() == id {
            return Some(widget.clone_box());
        }
        let mut found = None;
        if let Some(container) = widget.as_container() {
            container.children().for_each(|child| {
                if found.is_none() {
                    found = find(child, id);
                }
            });
        }
        found.or_else(|| in_node(widget.access_node()?, id))
    }
    if let Some(widget) = find(window.content(), id) {
        return Some((widget, false));
    }
    for (layer, kind) in window.layers() {
        if let Some(widget) = find(layer.as_ref(), id) {
            return Some((widget, kind != Layer::Modal));
        }
    }
    // Using a toast leaves an open menu alone, as pressing it does.
    find(window.toasts(), id).map(|widget| (widget, true))
}

/// The part of `rect` inside `widget`; all of `widget` if none is.
fn within(rect: Rect, widget: Rect) -> Rect {
    let (x, y) = (rect.x.max(widget.x), rect.y.max(widget.y));
    let w = (rect.x + rect.w).min(widget.x + widget.w) - x;
    let h = (rect.y + rect.h).min(widget.y + widget.h) - y;
    if w > 0.0 && h > 0.0 {
        Rect::new(Point::new(x, y), Size::new(w, h))
    } else {
        widget
    }
}

/// The middle of the part of `rect` that is inside `widget`.
fn middle(rect: Rect, widget: Rect) -> Point {
    let clamp = |at: f32, size: f32, from: f32, room: f32| {
        let (a, b) = (at.max(from), (at + size).min(from + room));
        if a < b {
            (a + b) / 2.0
        } else {
            at + size / 2.0
        }
    };
    Point::new(clamp(rect.x, rect.w, widget.x, widget.w), clamp(rect.y, rect.h, widget.y, widget.h))
}

/// Press and release the mouse on `widget` at `at`, as `View` does.
fn click(window: &Window, widget: &dyn Widget, at: Point) {
    window.drop_focus_for_press();
    let _ = widget::take_drag_release(); // a leftover
    let drag = widget.drag_start(at);
    let release = widget::take_drag_release();
    let dragged = drag.is_some();
    drop(drag);
    if !dragged || release.is_some_and(|f| f(Some(at))) {
        let mut actions: Vec<Action> = Vec::new();
        widget.click(at, at, &mut actions);
        actions.into_iter().for_each(|action| action());
    }
    window.settle_focus();
}

#[cfg(test)]
#[path = "access_tests.rs"]
mod tests;
