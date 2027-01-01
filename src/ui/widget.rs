use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::{Rc, Weak};

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{self, AccessAction, AccessInfo, AccessNode};
use crate::ui::container::{self, Children, Container};
use crate::ui::widgets::{Badge, TooltipContent};
use crate::ui::window::Window;

/// Pointer state the runtime tracks and hands to `paint`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    /// Current pointer position (logical px), if inside the window.
    pub mouse: Option<Point>,
    /// Where the left button went down, while it is held.
    pub pressed_at: Option<Point>,
}

/// How a container sizes its children along one axis (width or height).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Sizing {
    /// Each child keeps its natural size.
    #[default]
    Fit,
    /// Children take all the room (shared equally in a stack's direction).
    Fill,
    /// Every child is exactly this many logical pixels.
    Fixed(f32),
}

/// Where a child sits in the space it was given but did not fill.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    /// Left, or top.
    #[default]
    Start,
    Center,
    /// Right, or bottom.
    End,
}

impl Align {
    /// How far to move something of size `used` within `room`.
    pub fn offset(self, room: f32, used: f32) -> f32 {
        let free = (room - used).max(0.0);
        match self {
            Align::Start => 0.0,
            Align::Center => free / 2.0,
            Align::End => free,
        }
    }

    /// For a line of text: `Start` is where reading starts, so on the right
    /// if the text reads from right to left. `End` is always the right.
    pub(crate) fn for_text(self, rtl: bool) -> Self {
        match self {
            Align::Start if rtl => Align::End,
            align => align,
        }
    }
}

/// The smallest and largest size a parent allows a child in `layout`.
/// A widget picks its natural size, then `constrain`s it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Constraints {
    pub min: Size,
    pub max: Size,
}

impl Constraints {
    /// Anything from nothing up to `max`.
    pub fn loose(max: Size) -> Self {
        Constraints { min: Size::default(), max }
    }

    /// Exactly `size`.
    pub fn tight(size: Size) -> Self {
        Constraints { min: size, max: size }
    }

    /// Clamp `size` into these limits (the minimum wins if they clash).
    pub fn constrain(&self, size: Size) -> Size {
        Size::new(size.w.min(self.max.w).max(self.min.w), size.h.min(self.max.h).max(self.min.h))
    }
}

/// A key press, sent to the focused widget.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    /// Typed text (one or more characters, already shifted/composed).
    Text(String),
    Backspace,
    Delete,
    Enter,
    /// Also Shift+Tab and Ctrl+Tab: check `modifiers::current()`.
    Tab,
    Escape,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    /// Ctrl+A (Command+A on macOS).
    SelectAll,
    /// Ctrl+C (Command+C on macOS).
    Copy,
    /// Ctrl+X (Command+X on macOS).
    Cut,
    /// Ctrl+V (Command+V on macOS).
    Paste,
    /// Ctrl+Z (Command+Z on macOS).
    Undo,
    /// Ctrl+Y or Ctrl+Shift+Z (Command+Shift+Z on macOS).
    Redo,
    /// An on-screen keyboard changed the text in a way no other key does,
    /// e.g. corrected a word. Only sent to widgets with a `text_input`.
    Edit(TextEdit),
}

/// Replaces a part of a widget's text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextEdit {
    /// The bytes to replace.
    pub range: Range<usize>,
    /// What to put there.
    pub text: String,
    /// The bytes selected afterwards; empty for just the caret.
    pub selection: Range<usize>,
}

impl TextEdit {
    /// Make the change in `text`. For widgets whose caret is always at the
    /// end, which don't need `selection`.
    pub(crate) fn apply_to(&self, text: &mut String) {
        if text.get(self.range.clone()).is_some() {
            text.replace_range(self.range.clone(), &self.text);
        }
    }
}

/// What is typed into a widget: decides the keys an on-screen keyboard
/// shows and whether it corrects words.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextKind {
    /// One line of text.
    #[default]
    Line,
    /// Many lines of text.
    Lines,
    /// Code: many lines, taken as typed.
    Code,
    Number,
    /// Not shown and not remembered.
    Password,
}

/// The text of a widget one can type into, for on-screen keyboards.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextInput {
    pub kind: TextKind,
    pub text: String,
    /// The selected bytes; empty at the caret when there are none.
    pub selection: Range<usize>,
    /// What to keep in view while typing: the field, or the caret's line in
    /// a tall one. In window coordinates.
    pub area: Rect,
}

/// Follows the pointer during a drag: called with its position on every
/// move until the mouse button is released.
pub type DragFn = Box<dyn FnMut(Point)>;

/// Run when the mouse button that ended a drag is released, with the
/// pointer position (`None` if it left the window). Returns true if the
/// press should still count as a click (the drag never really started).
pub(crate) type ReleaseFn = Box<dyn FnOnce(Option<Point>) -> bool>;

thread_local! {
    /// Set by a widget whose `drag_start` returned a drag, to hear about
    /// the release (`DragFn` only sees moves).
    static DRAG_RELEASE: RefCell<Option<ReleaseFn>> = const { RefCell::new(None) };
}

/// Call from `drag_start`, along with returning the drag: `f` runs on
/// release. Without it a drag always swallows the click.
pub(crate) fn on_drag_release(f: impl FnOnce(Option<Point>) -> bool + 'static) {
    DRAG_RELEASE.with(|r| *r.borrow_mut() = Some(Box::new(f)));
}

pub(crate) fn take_drag_release() -> Option<ReleaseFn> {
    DRAG_RELEASE.with(|r| r.borrow_mut().take())
}

/// Mouse pointer shapes a widget can ask for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cursor {
    #[default]
    Arrow,
    /// I-beam, over editable text.
    Text,
    /// Left-right arrows, over a vertical divider.
    ResizeColumn,
    /// Up-down arrows, over a horizontal divider.
    ResizeRow,
}

/// Something to run after a click (e.g. a button's `on_click`).
/// Run later, once the runtime has let go of the widget tree.
pub type Action = Box<dyn FnOnce()>;

/// Opens a context menu: called with the window and the pointer position
/// when the widget is right-clicked.
pub(crate) type ContextFn = Rc<dyn Fn(&Window, Point)>;

thread_local! {
    /// Counts layout passes, so stale rects (of widgets a container did not
    /// lay out this time, e.g. an inactive tab) can be told apart.
    static LAYOUT_PASS: Cell<u64> = const { Cell::new(0) };
}

/// Start a new layout pass; returns its number.
pub(crate) fn next_layout_pass() -> u64 {
    LAYOUT_PASS.with(|p| {
        p.set(p.get() + 1);
        p.get()
    })
}

/// What every widget has: the container it is in, and where it was laid out.
#[derive(Default)]
pub struct WidgetBase {
    parent: RefCell<Weak<container::Inner>>,
    rect: Cell<Rect>,
    hidden: Cell<bool>,
    /// The layout pass `rect` was set in.
    laid_out: Cell<u64>,
    /// Hover text or widget (see `Tooltip`).
    tooltip: RefCell<Option<TooltipContent>>,
    /// Right-click handler (see `Menu::attach`).
    context: RefCell<Option<ContextFn>>,
    /// Badge drawn over the top-right corner (see `Badge::attach`).
    badge: RefCell<Option<Badge>>,
    /// Its number in the accessibility tree; 0 until it needs one.
    access_id: Cell<u64>,
    /// The name and description the app gave it for screen readers.
    access_info: RefCell<Option<Box<AccessInfo>>>,
}

impl WidgetBase {
    pub fn rect(&self) -> Rect {
        self.rect.get()
    }

    pub fn set_rect(&self, rect: Rect) {
        self.rect.set(rect);
        self.laid_out.set(LAYOUT_PASS.with(Cell::get));
    }

    /// Whether `rect` was set in layout pass `pass` or later.
    pub(crate) fn laid_out_since(&self, pass: u64) -> bool {
        self.laid_out.get() >= pass
    }

    pub(crate) fn tooltip(&self) -> Option<TooltipContent> {
        let tip = self.tooltip.borrow().clone();
        // A tooltip placed beside its widget needs to know where it is.
        if let Some(tip) = &tip {
            tip.set_target(self.rect());
        }
        tip
    }

    pub(crate) fn set_tooltip(&self, content: Option<TooltipContent>) {
        // Drop the old content after the borrow ends.
        let old = self.tooltip.replace(content);
        drop(old);
    }

    pub(crate) fn context(&self) -> Option<ContextFn> {
        self.context.borrow().clone()
    }

    pub(crate) fn set_context(&self, f: Option<ContextFn>) {
        // Drop the old handler after the borrow ends.
        let old = self.context.replace(f);
        drop(old);
    }

    pub(crate) fn badge(&self) -> Option<Badge> {
        self.badge.borrow().clone()
    }

    pub(crate) fn set_badge(&self, badge: Option<Badge>) {
        let old = self.badge.replace(badge);
        drop(old);
    }

    /// The number this widget has in every `AccessTree`.
    pub(crate) fn access_id(&self) -> u64 {
        if self.access_id.get() == 0 {
            self.access_id.set(access::new_widget_id());
        }
        self.access_id.get()
    }

    pub(crate) fn access_info(&self) -> AccessInfo {
        self.access_info.borrow().as_deref().cloned().unwrap_or_default()
    }

    fn change_access_info(&self, change: impl FnOnce(&mut AccessInfo)) {
        change(self.access_info.borrow_mut().get_or_insert_default());
    }

    /// False after `set_visible(false)`.
    pub fn is_visible(&self) -> bool {
        !self.hidden.get()
    }

    pub(crate) fn set_parent(&self, parent: Weak<container::Inner>) {
        *self.parent.borrow_mut() = parent;
    }
}

/// Paint `widget`, then the badge attached to it, if any. Containers use
/// this for their children so any widget can carry a badge.
pub(crate) fn paint_with_badge(widget: &dyn Widget, canvas: &mut Canvas, input: &Input) {
    widget.paint(canvas, input);
    if let Some(badge) = widget.base().badge() {
        badge.paint_on(widget.rect(), canvas, input);
    }
}

/// Anything that can be put in a window or container.
pub trait Widget: WidgetClone {
    /// The shared part every widget has. Usually `&self.0.base`.
    fn base(&self) -> &WidgetBase;

    /// Pick a size within `constraints`, place children, remember your rect.
    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size;

    /// Draw yourself using the rect computed in `layout`.
    fn paint(&self, canvas: &mut Canvas, input: &Input);

    /// A full click happened (press and release). Push an action if it was yours.
    fn click(&self, _press: Point, _release: Point, _out: &mut Vec<Action>) {}

    /// The mouse button went down at `at`. Return a `DragFn` to follow the
    /// pointer until release. Containers ask their children by default.
    fn drag_start(&self, at: Point) -> Option<DragFn> {
        self.as_container()?.children().drag_start(at)
    }

    /// The pointer shape wanted at `at`, if any. Containers ask their
    /// children by default.
    fn cursor_at(&self, at: Point) -> Option<Cursor> {
        self.as_container()?.children().cursor_at(at)
    }

    /// The mouse wheel turned over `at`; `delta` is in logical pixels,
    /// positive when the wheel moves up (content should move down). Return
    /// true if you scrolled. Containers ask their children by default.
    fn scroll(&self, at: Point, delta: f32) -> bool {
        self.as_container().is_some_and(|c| c.children().scroll(at, delta))
    }

    /// Whether a parent may resize this widget right now (e.g. by a
    /// `DockPanel` drag handle). Default true; a collapsed `TabPanel` says no.
    fn resizable(&self) -> bool {
        true
    }

    /// A key was pressed while this widget has focus. Return true if you
    /// used it; the window acts on keys nobody used (Escape drops focus,
    /// Tab moves it).
    fn key(&self, _key: &Key) -> bool {
        false
    }

    /// What can be typed into this widget right now. While a widget that
    /// returns `Some` has focus, phones show their keyboard.
    fn text_input(&self) -> Option<TextInput> {
        None
    }

    /// Scroll, if this widget can, so that `area` inside it shows (in window
    /// coordinates).
    fn scroll_to_show(&self, _area: Rect) {}

    /// Focus moved away from this widget (to another one, or to none).
    fn blur(&self) {}

    /// Whether Tab can move focus to this widget.
    fn focusable(&self) -> bool {
        false
    }

    /// What this widget tells screen readers about itself. `None` if it has
    /// nothing to say, like a container that only lays out: then its children
    /// stand in its place.
    fn access_node(&self) -> Option<AccessNode> {
        None
    }

    /// Do what a screen reader asks of this widget, or of the part of it that
    /// `access_node` gave the key `part`, as if a click or key had: handlers
    /// run. Return true if you did. What you leave gets done where possible:
    /// a click becomes a mouse click in the middle, focus moves here.
    fn access_action(&self, _part: Option<u64>, _action: &AccessAction) -> bool {
        false
    }

    /// Name this widget for screen readers, where it shows no text that says
    /// what it is: `Button::from_icon(Icon::Close).accessible_name("Close")`.
    /// Without one, its tooltip is used.
    fn accessible_name(self, name: impl Into<String>) -> Self
    where
        Self: Sized,
    {
        self.set_accessible_name(&name.into());
        self
    }

    /// Say more about this widget to screen readers, read out after its name
    /// and state. Without one, its tooltip is used.
    fn accessible_description(self, text: impl Into<String>) -> Self
    where
        Self: Sized,
    {
        self.set_accessible_description(&text.into());
        self
    }

    /// Change the `accessible_name`; empty goes back to the widget's own.
    fn set_accessible_name(&self, name: &str) {
        let name = (!name.is_empty()).then(|| name.to_string());
        self.base().change_access_info(|info| info.name = name);
    }

    /// Change the `accessible_description`; empty goes back to the widget's
    /// own.
    fn set_accessible_description(&self, text: &str) {
        let text = (!text.is_empty()).then(|| text.to_string());
        self.base().change_access_info(|info| info.description = text);
    }

    /// Containers return `Some(self)`.
    fn as_container(&self) -> Option<&dyn Container> {
        None
    }

    /// The children of the container this widget is in.
    ///
    /// Panics if the widget has not been added anywhere.
    fn parent(&self) -> Children {
        Children::from_weak(&self.base().parent.borrow()).expect("widget is not in a container")
    }

    /// The window this widget is in.
    ///
    /// Panics if the widget is not (yet) inside a window.
    fn window(&self) -> Window {
        self.find_window().expect("widget is not in a window")
    }

    /// The window this widget is in, if any.
    fn find_window(&self) -> Option<Window> {
        Children::from_weak(&self.base().parent.borrow()).and_then(|parent| parent.window())
    }

    /// Hide or show this widget. A hidden widget keeps its place in its
    /// container but takes no space, is not drawn and gets no input.
    fn set_visible(&self, visible: bool) {
        self.base().hidden.set(!visible);
        if !visible {
            if let Some(window) = self.find_window() {
                if window.is_focused(self.base()) {
                    window.clear_focus();
                }
            }
        }
    }

    /// False after `set_visible(false)`.
    fn is_visible(&self) -> bool {
        self.base().is_visible()
    }

    /// Take this widget out of the container it is in. Does nothing if it
    /// is not in one. It can be added somewhere again later.
    fn remove_from_parent(&self) {
        // Let go of the parent borrow first: `remove` resets it.
        let parent = Children::from_weak(&self.base().parent.borrow());
        if let Some(parent) = parent {
            parent.remove(self.clone_box().as_ref());
        }
    }

    /// Send key presses to this widget. Does nothing if it is not in a window.
    fn focus(&self) {
        if let Some(window) = self.find_window() {
            window.set_focus(self.clone_box());
        }
    }

    /// Whether key presses go to this widget.
    fn has_focus(&self) -> bool {
        self.find_window().is_some_and(|window| window.is_focused(self.base()))
    }

    /// Where this widget was placed in the last layout.
    fn rect(&self) -> Rect {
        self.base().rect()
    }
}

/// Lets containers store their own copy of a widget handle.
/// Implemented automatically for every `Widget + Clone`.
pub trait WidgetClone {
    fn clone_box(&self) -> Box<dyn Widget>;
}

impl<T: Widget + Clone + 'static> WidgetClone for T {
    fn clone_box(&self) -> Box<dyn Widget> {
        Box::new(self.clone())
    }
}
