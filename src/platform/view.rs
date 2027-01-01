//! One window's pages and what the pointer, or a finger, is doing in them.
//!
//! This is the runtime's part that needs no OS window: whatever shows the
//! pages is a `Host`. That is an OS window (runtime.rs) or a device on
//! screen in the device preview (simulator.rs), so both act the same.

use std::time::{Duration, Instant};

use winit::event::TouchPhase;
use winit::window::CursorIcon;

use crate::base::geometry::{Point, Rect, Size};
use crate::platform::touch::{Fingers, Fling, Lift, Mode, Move, Touch, BACK_EDGE};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::chrome::{ChromeButton, Decorations, Edge, Hit};
use crate::ui::finger;
use crate::ui::scale;
use crate::ui::widget::{self, Action, Constraints, Cursor, DragFn, Input, ReleaseFn, Widget, WidgetClone};
use crate::ui::widgets::Axis;
use crate::ui::window::{Layer, PressTarget, Window};

/// Two title bar clicks closer together than this maximize the window.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// What a `View` is shown in.
pub(crate) trait Host {
    /// Physical pixels per logical pixel.
    fn scale(&self) -> f32;
    fn logical_size(&self) -> Size;
    fn request_redraw(&self);
    fn set_cursor(&self, cursor: CursorIcon);
    /// Who draws `window`'s title bar and border here.
    fn decorations(&self, window: &Window) -> Decorations;
    // What the title bar and the window's edges do.
    fn is_maximized(&self) -> bool;
    fn toggle_maximized(&self);
    /// The title bar's maximize button was clicked.
    fn maximize_clicked(&self) {
        self.toggle_maximized();
    }
    fn minimize(&self);
    fn drag_window(&self);
    fn drag_edge(&self, edge: Edge);
}

/// What is left to do after input was handled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub(crate) enum After {
    Nothing,
    /// Handlers ran, which may have changed anything.
    Handlers,
    /// The title bar's close button was clicked.
    Close,
}

/// A window and the pages below it, with the state of the pointer.
pub(crate) struct View {
    pub(crate) window: Window,
    /// Pages below `window`, the main one first. Only where an app has a
    /// single OS window.
    pub(crate) under: Vec<Window>,
    pub(crate) input: Input,
    /// A drag in progress (from mouse down until release).
    pub(crate) drag: Option<DragFn>,
    /// What the dragged widget runs when the drag ends.
    drag_release: Option<ReleaseFn>,
    /// The layer (popup, menu, dialog) the held mouse button went down
    /// in; `None` for the window's content.
    press_layer: Option<Box<dyn Widget>>,
    /// The pointer shape currently shown.
    cursor: CursorIcon,
    /// A custom title bar button held down (from press until release).
    pub(crate) chrome_pressed: Option<ChromeButton>,
    /// When the custom title bar was last clicked, to spot double-clicks.
    last_caption_click: Option<Instant>,
    /// Pointer position in physical pixels, to recompute `input.mouse`
    /// when the scale changes.
    cursor_px: Option<(f32, f32)>,
    /// The finger that taps, scrolls and drags: the first on the screen.
    pub(crate) touch: Option<Touch>,
    /// All of them, for pinching.
    pub(crate) fingers: Fingers,
    /// Scrolling that goes on after the finger let go.
    pub(crate) fling: Option<Fling>,
    /// Swiping in from the left edge goes back: where phones have no Back.
    edge_back: bool,
    /// A finger tapped since the last `take_tapped`.
    tapped: bool,
    /// The covered edges the last frame was drawn for.
    pub(crate) insets: Insets,
    /// The room for the contents in the last frame, keyboard or not.
    area: Rect,
    /// Where the last frame's contents went.
    place: Place,
    /// Bring what is typed into back into view with the next frame.
    pub(crate) show_field: bool,
}

impl View {
    pub(crate) fn new(window: Window) -> Self {
        View {
            window,
            under: Vec::new(),
            input: Input::default(),
            drag: None,
            drag_release: None,
            press_layer: None,
            cursor: CursorIcon::Default,
            chrome_pressed: None,
            last_caption_click: None,
            cursor_px: None,
            touch: None,
            fingers: Fingers::default(),
            fling: None,
            edge_back: cfg!(target_os = "ios"),
            tapped: false,
            insets: Insets::default(),
            area: Rect::default(),
            place: Place::default(),
            show_field: false,
        }
    }

    /// What part of the window (title bar, edge, content) `at` is over.
    fn hit(&self, host: &dyn Host, at: Point) -> Hit {
        host.decorations(&self.window).hit(at, host.logical_size(), host.is_maximized(), self.window.is_resizable())
    }

    fn set_cursor(&mut self, host: &dyn Host, cursor: CursorIcon) {
        if cursor != self.cursor {
            self.cursor = cursor;
            host.set_cursor(cursor);
        }
    }

    /// The pointer moved to `x`, `y` (physical pixels).
    pub(crate) fn pointer_moved(&mut self, host: &dyn Host, (x, y): (f32, f32)) {
        self.cursor_px = Some((x, y));
        let s = host.scale();
        let at = Point::new(x / s, y / s);
        self.input.mouse = Some(at);
        if let Some(drag) = self.drag.as_mut() {
            drag(at);
            self.window.pointer_moved(None);
        } else if self.chrome_pressed.is_none() {
            let hit = self.hit(host, at);
            let cursor = match hit {
                Hit::Resize(edge) => resize_icon(edge),
                Hit::Content => icon(self.window.cursor_at(at).unwrap_or_default()),
                Hit::Caption | Hit::Button(_) => CursorIcon::Default,
            };
            self.set_cursor(host, cursor);
            self.window.pointer_moved((hit == Hit::Content).then_some(at));
        }
        host.request_redraw();
    }

    pub(crate) fn pointer_left(&mut self, host: &dyn Host) {
        self.cursor_px = None;
        self.input.mouse = None;
        self.window.pointer_moved(None);
        host.request_redraw();
    }

    /// The left button went down (or a finger did what counts as that).
    pub(crate) fn press(&mut self, host: &dyn Host) {
        // Presses on our own title bar, buttons and edges.
        let hit = self.input.mouse.map_or(Hit::Content, |at| self.hit(host, at));
        self.window.hide_tooltip();
        self.press_layer = None;
        if hit != Hit::Content {
            // Outside the content: just close open popups and menus.
            if self.window.close_transient_layers() {
                host.request_redraw();
                return;
            }
        } else if let Some(at) = self.input.mouse {
            // A toast takes the press (and goes away); an open
            // popup takes presses inside it, a press anywhere else
            // just closes it; a dialog takes them all.
            if self.window.toasts().press(at) {
                host.request_redraw();
                return;
            }
            match self.window.press_target(at) {
                PressTarget::Content => {}
                PressTarget::Blocked => {
                    host.request_redraw();
                    return;
                }
                PressTarget::Layer(layer, kind) => {
                    if kind == Layer::Modal {
                        self.window.drop_focus_for_press();
                    }
                    self.input.pressed_at = Some(at);
                    self.start_drag(layer.as_ref(), at);
                    self.press_layer = Some(layer);
                    host.request_redraw();
                    return;
                }
            }
        }
        match hit {
            Hit::Resize(edge) => {
                host.drag_edge(edge);
                return;
            }
            Hit::Caption => {
                let now = Instant::now();
                let double = self.last_caption_click.is_some_and(|t| now.duration_since(t) < DOUBLE_CLICK);
                if double && self.window.is_resizable() {
                    self.last_caption_click = None;
                    host.toggle_maximized();
                } else {
                    self.last_caption_click = Some(now);
                    host.drag_window();
                }
                return;
            }
            Hit::Button(button) => {
                self.chrome_pressed = Some(button);
                host.request_redraw();
                return;
            }
            Hit::Content => {}
        }
        self.input.pressed_at = self.input.mouse;
        // Clicking anywhere drops focus; a text box under the
        // pointer takes it back when the click completes.
        self.window.drop_focus_for_press();
        if let Some(at) = self.input.mouse {
            let content = self.window.content().clone_box();
            self.start_drag(content.as_ref(), at);
        }
        host.request_redraw();
    }

    /// Press `widget` at `at`: it may start a drag.
    fn start_drag(&mut self, widget: &dyn Widget, at: Point) {
        let _ = widget::take_drag_release(); // a leftover
        self.drag = widget.drag_start(at);
        // Kept here, so that a drag in a window drawn inside another one
        // doesn't mix with that one's.
        let release = widget::take_drag_release();
        self.drag_release = release.filter(|_| self.drag.is_some());
    }

    /// `press` for a finger at `at`.
    fn press_at(&mut self, host: &dyn Host, at: Point) {
        let s = host.scale();
        self.cursor_px = Some((at.x * s, at.y * s));
        self.input.mouse = Some(at);
        self.input.pressed_at = None; // only shown so far
        self.press(host);
    }

    /// The finger just turned out to be swiping, `by` so far, and is now at
    /// `px`. Up and down scrolls what is under it if that can scroll, else
    /// drags it; sideways it is the other way around, so sliders and the
    /// like work inside something that scrolls.
    fn swipe(&mut self, host: &dyn Host, axis: Axis, by: f32, px: (f32, f32)) {
        let Some(start) = self.touch.as_ref().map(|t| t.start) else {
            return;
        };
        self.input.pressed_at = None;
        let mut mode = Mode::Done;
        let from_edge = axis == Axis::Horizontal && by > 0.0 && start.x < self.area.x + BACK_EDGE;
        if self.edge_back && from_edge && self.can_go_back() {
            mode = Mode::Back;
        } else if axis == Axis::Vertical && self.starts_scrolling(start, axis, by) {
            mode = Mode::Scroll(axis);
        } else {
            finger::along(axis, || self.press_at(host, start));
            if self.drag.is_some() {
                mode = Mode::Drag;
                self.pointer_moved(host, px);
            } else {
                // Nothing to drag.
                self.take_press_back();
                if axis == Axis::Horizontal && self.starts_scrolling(start, axis, by) {
                    mode = Mode::Scroll(axis);
                }
            }
        }
        if mode != Mode::Drag {
            self.pointer_left(host);
        }
        if let Some(touch) = &mut self.touch {
            touch.set_mode(mode);
        }
        host.request_redraw();
    }

    /// The press turned out not to be one.
    fn take_press_back(&mut self) {
        self.input.pressed_at = None;
        self.drag_release = None;
        self.press_layer = None;
        self.chrome_pressed = None;
        self.window.settle_focus();
    }

    /// A second finger came down: from now on the two only zoom.
    fn start_pinch(&mut self, host: &dyn Host) {
        self.fling = None;
        self.window.hide_tooltip();
        self.take_press_back();
        if let Some(touch) = &mut self.touch {
            touch.set_mode(Mode::Done);
        }
        self.pointer_left(host);
    }

    /// Scroll what is at `at`, if it can scroll along `axis` at all: at its
    /// end it doesn't move, but the finger may still turn around.
    fn starts_scrolling(&self, at: Point, axis: Axis, by: f32) -> bool {
        finger::along(axis, || {
            if self.window.scroll(at, by) {
                return true;
            }
            let back = -0.5 * by.signum();
            let turns = self.window.scroll(at, back);
            if turns {
                self.window.scroll(at, -back);
            }
            turns
        })
    }

    /// The left button was let go: finish a drag, or click.
    pub(crate) fn release(&mut self, host: &dyn Host) -> After {
        // A title bar button acts if released over the same button.
        if let Some(button) = self.chrome_pressed.take() {
            let over = self.input.mouse.map(|at| self.hit(host, at));
            if over == Some(Hit::Button(button)) {
                match button {
                    ChromeButton::Minimize => host.minimize(),
                    ChromeButton::Maximize => host.maximize_clicked(),
                    ChromeButton::Close => return After::Close,
                }
            }
            host.request_redraw();
            return After::Nothing;
        }
        // A finished drag is not also a click, unless the widget
        // that started it says it never really started.
        if let Some(drag) = self.drag.take() {
            drop(drag);
            let release = self.drag_release.take();
            let click = release.is_some_and(|f| f(self.input.mouse));
            if !click {
                self.input.pressed_at = None;
                self.press_layer = None;
                self.window.settle_focus();
                host.request_redraw();
                return After::Nothing;
            }
        }
        let mut actions: Vec<Action> = Vec::new();
        if let (Some(press), Some(release)) = (self.input.pressed_at.take(), self.input.mouse) {
            match self.press_layer.take() {
                Some(layer) => layer.click(press, release, &mut actions),
                None => self.window.content().click(press, release, &mut actions),
            }
        }
        if actions.is_empty() {
            self.window.settle_focus();
            host.request_redraw();
            return After::Nothing;
        }
        // The tree is no longer borrowed, so handlers may change it.
        let window = self.window.clone();
        for action in actions {
            action();
        }
        window.settle_focus();
        After::Handlers
    }

    /// Open the context menu of the widget under the pointer, if it has one.
    /// Returns whether it did: then a handler ran.
    pub(crate) fn context_menu(&mut self, host: &dyn Host) -> bool {
        // Right-click: open the context menu of the widget under
        // the pointer, if it has one.
        let Some(at) = self.input.mouse else {
            return false;
        };
        if self.drag.is_some() || self.chrome_pressed.is_some() || self.hit(host, at) != Hit::Content {
            return false;
        }
        self.window.hide_tooltip();
        match self.window.context_at(at) {
            Some(open) => {
                let window = self.window.clone();
                open(&window, at);
                true
            }
            None => {
                host.request_redraw();
                false
            }
        }
    }

    /// A finger touched the screen, moved or was lifted. The first one acts;
    /// with a second one it pinches, which sets the UI scale.
    pub(crate) fn touch(&mut self, host: &dyn Host, id: u64, phase: TouchPhase, px: (f32, f32)) -> After {
        let now = Instant::now();
        let s = host.scale();
        let at = Point::new(px.0 / s, px.1 / s);
        if phase == TouchPhase::Started {
            if self.fingers.pressed(id, px, scale::scale(), self.drag.is_none()) {
                self.start_pinch(host);
            } else if self.touch.is_none() && !self.fingers.pinching() {
                // A finger that stops the scrolling does nothing else.
                let stopped = self.fling.take().is_some();
                self.touch = Some(Touch::new(id, at, now, !stopped));
                if !stopped {
                    // Show what is under it as pressed. The press itself
                    // waits until it turns out not to be a swipe.
                    self.cursor_px = Some(px);
                    self.input.mouse = Some(at);
                    self.input.pressed_at = Some(at);
                }
                host.request_redraw();
            }
            return After::Nothing;
        }
        if phase == TouchPhase::Moved {
            if let Some(scale) = self.fingers.moved(id, px).filter(|s| *s != scale::scale()) {
                scale::set_scale(scale);
                self.show_field = true;
                host.request_redraw();
                return After::Handlers;
            }
        } else {
            self.fingers.lifted(id);
        }
        let Some(touch) = self.touch.as_mut().filter(|t| t.id == id) else {
            return After::Nothing;
        };
        let mut after = After::Nothing;
        match phase {
            TouchPhase::Started => {}
            TouchPhase::Moved => {
                let start = touch.start;
                match touch.moved(at, now) {
                    Move::Nothing => {}
                    Move::Swipe(axis, by) => self.swipe(host, axis, by, px),
                    Move::Scroll(axis, by) => {
                        if finger::along(axis, || self.window.scroll(start, by)) {
                            host.request_redraw();
                        }
                    }
                    Move::Drag => self.pointer_moved(host, px),
                }
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                let (start, lift) = (touch.start, touch.lifted(now));
                self.touch = None;
                let cancelled = phase == TouchPhase::Cancelled;
                match lift {
                    Lift::Tap if !cancelled => {
                        self.press_at(host, start);
                        after = self.release(host);
                        self.tapped = true;
                    }
                    Lift::Drop => after = self.release(host),
                    Lift::Back if !cancelled => {
                        self.back();
                        after = After::Handlers;
                    }
                    Lift::Fling(axis, speed) if !cancelled => {
                        self.fling = Some(Fling::new(start, axis, speed, now));
                    }
                    _ => {}
                }
                // No finger, no pointer: nothing stays hovered.
                self.input.pressed_at = None;
                self.pointer_left(host);
            }
        }
        after
    }

    /// Show `window` over the current page (where apps have one window).
    pub(crate) fn push_page(&mut self, host: &dyn Host, window: Window) {
        self.under.push(std::mem::replace(&mut self.window, window));
        self.forget_pointer(host);
    }

    /// Another page is showing: what the pointer was doing is over.
    pub(crate) fn forget_pointer(&mut self, host: &dyn Host) {
        self.drag = None;
        self.drag_release = None;
        self.press_layer = None;
        self.chrome_pressed = None;
        self.touch = None;
        self.fling = None;
        self.cursor_px = None;
        self.input = Input::default();
        host.request_redraw();
    }

    /// Fingers held still long enough open the context menu of what is
    /// under them, or else act as the mouse with its button held.
    pub(crate) fn hold(&mut self, host: &dyn Host, now: Instant) -> After {
        let due = self.hold_due().is_some_and(|due| due <= now);
        let Some(touch) = self.touch.as_mut().filter(|_| due) else {
            return After::Nothing;
        };
        let at = touch.start;
        touch.set_mode(Mode::Drag);
        self.input.mouse = Some(at);
        // Outside an open popup, holding just closes it, as a tap does.
        let outside = self.window.top_layer().is_some_and(|(layer, _)| !layer.rect().contains(at));
        if !outside && self.context_menu(host) {
            if let Some(touch) = &mut self.touch {
                touch.set_mode(Mode::Done);
            }
            self.input.pressed_at = None;
            self.pointer_left(host);
            return After::Handlers;
        }
        self.press_at(host, at);
        After::Nothing
    }

    /// When the finger on the screen will count as held.
    pub(crate) fn hold_due(&self) -> Option<Instant> {
        self.touch.as_ref()?.hold_due()
    }

    /// Whether a finger tapped since the last call.
    pub(crate) fn take_tapped(&mut self) -> bool {
        std::mem::take(&mut self.tapped)
    }

    /// Whether there is something on top to close, or a page below.
    fn can_go_back(&self) -> bool {
        self.window.top_layer().is_some() || !self.under.is_empty()
    }

    /// Back, as on a phone: close what is on top, then this page. Returns
    /// false on the first page, where it leaves the app.
    pub(crate) fn back(&mut self) -> bool {
        if self.window.top_layer().is_some() {
            self.window.dispatch_key(&widget::Key::Escape);
        } else if !self.under.is_empty() {
            self.window.close();
        } else {
            return false;
        }
        true
    }

    /// Drop the pages that asked to close. Returns true if the main one
    /// did: then the app ends.
    pub(crate) fn close_pages(&mut self, host: &dyn Host) -> bool {
        let shown = self.window.clone();
        let close = close_pages(&mut self.window, &mut self.under);
        if !self.window.same(&shown) {
            self.forget_pointer(host);
        }
        close
    }

    /// The scale may have changed: keep the pointer's position in step.
    pub(crate) fn sync_scale(&mut self, host: &dyn Host) {
        if let Some((x, y)) = self.cursor_px {
            let s = host.scale();
            self.input.mouse = Some(Point::new(x / s, y / s));
        }
    }

    /// A let-go swipe scrolls on, a bit further every frame.
    pub(crate) fn step_fling(&mut self) {
        if let Some(fling) = &mut self.fling {
            let by = fling.step(Instant::now());
            let moved = finger::along(fling.axis, || self.window.scroll(fling.at, by));
            if moved && !fling.done() {
                crate::ui::animation::request_frame();
            } else {
                self.fling = None;
            }
        }
    }

    /// Lay the window out in `content` (logical pixels, `scale` physical
    /// ones each), of which the system covers `insets`.
    pub(crate) fn lay_out(&mut self, text: &Text, content: Rect, insets: Insets, scale: f32) {
        if insets != self.insets {
            self.insets = insets;
            self.show_field = true;
        }
        self.area = insets.inside(content, scale);
        let free = insets.with_keyboard().inside(content, scale);
        // Once in place, the field may be scrolled away from.
        if std::mem::take(&mut self.show_field) {
            self.place = lay_out_showing_field(text, &self.window, self.area, free);
        } else {
            let page = if self.place.ignores_keyboard { self.area } else { free };
            self.place = Place { page, free, ..self.place };
            lay_out(text, &self.window, self.place);
        }
    }

    /// Draw the window's contents where `lay_out` put them.
    pub(crate) fn paint(&self, canvas: &mut Canvas) {
        let window = &self.window;
        // Only what gets the pointer should look hovered.
        let owner = window.pointer_owner(self.input.mouse);
        let input_for = |who: Option<usize>| {
            let mut input = self.input;
            if owner != who {
                input.mouse = None;
            }
            input
        };
        canvas.with_clip(self.area, |c| {
            window.content().paint(c, &input_for(None));
            for (i, (layer, _)) in window.layers().iter().enumerate() {
                layer.paint(c, &input_for(Some(i)));
            }
            window.toasts().paint(c, &self.input);
            window.tooltip().paint(c, &self.input);
            // A dragged accordion item follows the pointer above all.
            crate::ui::widgets::paint_drag_ghost(window, c);
        });
    }
}

/// Drop the pages that asked to close; the one below the top one shows
/// next. Returns true if the main (first) one did: then everything closes.
fn close_pages(window: &mut Window, under: &mut Vec<Window>) -> bool {
    if under.first().unwrap_or(window).close_requested() {
        return true;
    }
    under.retain(|w| !w.close_requested());
    if window.close_requested() {
        if let Some(below) = under.pop() {
            *window = below;
        }
    }
    false
}

/// Space kept between what is typed into and the keyboard.
const FIELD_MARGIN: f32 = 8.0;

/// Where a window's contents go.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Place {
    /// For the page, or the dialog open over it.
    pub(crate) page: Rect,
    /// How far the page (or dialog) is moved up from there.
    pub(crate) pan: f32,
    /// What the on-screen keyboard leaves free, for everything else.
    pub(crate) free: Rect,
    /// The page ignores the keyboard, instead of being fitted into `free`.
    pub(crate) ignores_keyboard: bool,
}

/// Lay out everything in `window`.
fn lay_out(text: &Text, window: &Window, place: Place) {
    window.begin_layout();
    let page_at = Point::new(place.page.x, place.page.y - place.pan);
    let page_size = Size::new(place.page.w, place.page.h);
    let free = Constraints::loose(Size::new(place.free.w, place.free.h));
    let layers = window.layers();
    let dialog = layers.iter().rposition(|(_, kind)| *kind == Layer::Modal);
    let origin = if dialog.is_none() { page_at } else { place.page.origin() };
    window.content().layout(text, origin, Constraints::tight(page_size));
    // Popups, menus and dialogs, bottom to top, then toasts and the
    // tooltip. They get all the room there is and place themselves.
    for (i, (layer, _)) in layers.iter().enumerate() {
        if dialog == Some(i) {
            layer.layout(text, page_at, Constraints::loose(page_size));
        } else {
            layer.layout(text, place.free.origin(), free);
        }
    }
    window.toasts().layout(text, place.free.origin(), free);
    window.tooltip().layout(text, place.free.origin(), free);
}

/// Lay out `window` so that what is typed into shows. `area` is all the
/// room, `free` what the keyboard leaves of it. The page is fitted into
/// `free`; where that squeezes the field out, it keeps its size and moves up
/// instead. Returns what it settled on.
fn lay_out_showing_field(text: &Text, window: &Window, area: Rect, free: Rect) -> Place {
    let fitted = Place { page: free, free, ..Place::default() };
    let whole = Place { page: area, free, ignores_keyboard: true, ..Place::default() };
    // Lay out as `place` says, scroll to the field, and see where it is.
    let field_in = |place: Place| {
        lay_out(text, window, place);
        let widget = window.typing_in()?;
        window.scroll_to_show(widget.base(), widget.text_input()?.area);
        lay_out(text, window, place);
        let field = widget.text_input()?.area;
        Some((field, window.shows_area(widget.base(), field, place.page)))
    };
    let height = if area == free { None } else { field_in(whole).map(|(field, _)| field.h) };
    match (field_in(fitted), height) {
        (Some((field, shows)), Some(height)) if !shows || field.h < height - 0.5 => {}
        _ => return fitted,
    }
    let Some((field, _)) = field_in(whole) else {
        return whole;
    };
    let below = field.y + field.h + FIELD_MARGIN - (free.y + free.h);
    // Rather show its top than its bottom.
    let place = Place { pan: below.min(field.y - area.y).max(0.0), ..whole };
    lay_out(text, window, place);
    place
}

/// How much of each edge of the window the system covers (status bar,
/// camera cutout), in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Insets {
    pub(crate) left: f32,
    pub(crate) top: f32,
    pub(crate) right: f32,
    pub(crate) bottom: f32,
    /// How much the on-screen keyboard covers, from the bottom edge up.
    pub(crate) keyboard: f32,
}

impl Insets {
    /// How much of `window` a keyboard at `keyboard` covers from the bottom
    /// up. One that floats, as on tablets, is left to cover what it does.
    #[cfg(any(test, target_os = "ios"))]
    pub(crate) fn covered_by_keyboard(window: Rect, keyboard: Rect) -> f32 {
        let bottom = window.y + window.h;
        let docked = keyboard.y + keyboard.h >= bottom - 1.0 && keyboard.w >= window.w * 0.9;
        if docked {
            (bottom - keyboard.y).clamp(0.0, window.h)
        } else {
            0.0
        }
    }

    /// `area` (logical pixels, `scale` physical ones each) without the
    /// covered edges.
    fn inside(&self, area: Rect, scale: f32) -> Rect {
        let (l, t) = (self.left / scale, self.top / scale);
        let (r, b) = (self.right / scale, self.bottom / scale);
        Rect::new(Point::new(area.x + l, area.y + t), Size::new((area.w - l - r).max(0.0), (area.h - t - b).max(0.0)))
    }

    /// These, with the keyboard covering the bottom edge too.
    fn with_keyboard(&self) -> Insets {
        Insets { bottom: self.bottom.max(self.keyboard), ..*self }
    }
}

fn icon(cursor: Cursor) -> CursorIcon {
    match cursor {
        Cursor::Arrow => CursorIcon::Default,
        Cursor::Text => CursorIcon::Text,
        Cursor::ResizeColumn => CursorIcon::ColResize,
        Cursor::ResizeRow => CursorIcon::RowResize,
    }
}

fn resize_icon(edge: Edge) -> CursorIcon {
    match edge {
        Edge::N => CursorIcon::NResize,
        Edge::S => CursorIcon::SResize,
        Edge::E => CursorIcon::EResize,
        Edge::W => CursorIcon::WResize,
        Edge::NE => CursorIcon::NeResize,
        Edge::NW => CursorIcon::NwResize,
        Edge::SE => CursorIcon::SeResize,
        Edge::SW => CursorIcon::SwResize,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::container::Container;
    use crate::ui::widget::Sizing;
    use crate::ui::widgets::{ScrollView, Stack, TextBox};

    #[test]
    fn closing_a_page_shows_the_one_below() {
        let (main, second, third) = (Window::new("main"), Window::new("2"), Window::new("3"));
        let mut under = vec![main.clone(), second.clone()];
        let mut top = third.clone();
        assert!(!close_pages(&mut top, &mut under));
        assert!(top.same(&third), "nothing asked to close");

        // One in the middle and the top one at once.
        second.close();
        third.close();
        assert!(!close_pages(&mut top, &mut under));
        assert!(top.same(&main) && under.is_empty());

        main.close();
        assert!(close_pages(&mut top, &mut under), "the main one quits");
    }

    #[test]
    fn closing_the_main_page_quits_from_under_others() {
        let main = Window::new("main");
        let mut under = vec![main.clone()];
        main.close();
        assert!(close_pages(&mut Window::new("2"), &mut under));
    }

    /// A page 400 x 800 of which a keyboard leaves the upper half, with
    /// `field` focused.
    fn with_keyboard(content: &dyn Widget, field: &dyn Widget) -> (Window, Place) {
        let text = Text::from_bytes(include_bytes!("../../tests/fonts/DejaVuSans.ttf").to_vec()).unwrap();
        let window = Window::new("test");
        window.add(content);
        let area = Rect::new(Point::ZERO, Size::new(400.0, 800.0));
        let free = Rect::new(Point::ZERO, Size::new(400.0, 400.0));
        lay_out(&text, &window, Place { page: area, free: area, ..Place::default() });
        field.focus();
        let place = lay_out_showing_field(&text, &window, area, free);
        (window, place)
    }

    #[test]
    fn a_page_that_fits_shrinks_for_the_keyboard() {
        let (page, field) = (Stack::vertical(), TextBox::new());
        let rest = ScrollView::new(&Stack::vertical());
        page.add(&field);
        page.add(&rest);
        let (_, place) = with_keyboard(&page, &field);
        assert!(!place.ignores_keyboard);
        assert!(rest.rect().y + rest.rect().h <= 400.0, "{:?}", rest.rect());
    }

    #[test]
    fn a_page_that_does_not_fit_moves_up() {
        let page = Stack::vertical().spacing(0.0);
        let (above, field) = (Stack::vertical().height(Sizing::Fixed(600.0)), TextBox::new());
        page.add(&above);
        page.add(&field);
        let (_, place) = with_keyboard(&page, &field);
        assert!(place.ignores_keyboard && place.pan > 0.0);
        let r = field.rect();
        assert!(r.y >= 0.0 && r.y + r.h + FIELD_MARGIN <= 400.5, "{r:?}");
        // Already above the keyboard: stays where it is.
        let page = Stack::vertical().spacing(0.0);
        let (field, below) = (TextBox::new(), Stack::vertical().height(Sizing::Fixed(600.0)));
        page.add(&field);
        page.add(&below);
        let (_, place) = with_keyboard(&page, &field);
        assert_eq!(place.pan, 0.0);
    }

    #[test]
    fn a_scrolled_page_scrolls_to_the_field() {
        let list = Stack::vertical();
        let fields: Vec<TextBox> = (0..30).map(|_| TextBox::new()).collect();
        fields.iter().for_each(|f| list.add(f));
        let view = ScrollView::new(&list);
        let (_, place) = with_keyboard(&view, &fields[15]);
        assert!(!place.ignores_keyboard, "scrolling was enough");
        let r = fields[15].rect();
        assert!(r.y >= 0.0 && r.y + r.h <= 400.5, "{r:?}");
        assert!(view.offset().y > 0.0);
    }

    /// A phone's screen, 400 x 800.
    struct Phone;

    impl Host for Phone {
        fn scale(&self) -> f32 {
            1.0
        }
        fn logical_size(&self) -> Size {
            Size::new(400.0, 800.0)
        }
        fn request_redraw(&self) {}
        fn set_cursor(&self, _: CursorIcon) {}
        fn decorations(&self, _: &Window) -> Decorations {
            Decorations::System
        }
        fn is_maximized(&self) -> bool {
            true
        }
        fn toggle_maximized(&self) {}
        fn minimize(&self) {}
        fn drag_window(&self) {}
        fn drag_edge(&self, _: Edge) {}
    }

    /// A desktop that notes what the title bar asks for.
    #[derive(Default)]
    struct Desktop(std::cell::RefCell<Vec<&'static str>>);

    impl Host for Desktop {
        fn scale(&self) -> f32 {
            1.0
        }
        fn logical_size(&self) -> Size {
            Size::new(400.0, 300.0)
        }
        fn request_redraw(&self) {}
        fn set_cursor(&self, _: CursorIcon) {}
        fn decorations(&self, window: &Window) -> Decorations {
            window.decorations_now()
        }
        fn is_maximized(&self) -> bool {
            false
        }
        fn toggle_maximized(&self) {
            self.0.borrow_mut().push("fill");
        }
        fn maximize_clicked(&self) {
            self.0.borrow_mut().push("button");
        }
        fn minimize(&self) {
            self.0.borrow_mut().push("minimize");
        }
        fn drag_window(&self) {}
        fn drag_edge(&self, _: Edge) {}
    }

    /// On macOS the button enters full screen and a double-click doesn't.
    #[test]
    fn the_maximize_button_is_not_a_double_click() {
        use crate::ui::chrome::TitleBar;
        let bar = Decorations::Custom(TitleBar::new());
        let center = |bar: &Decorations, which: ChromeButton| {
            let buttons = bar.access_buttons(Size::new(400.0, 300.0), false, true);
            buttons
                .into_iter()
                .find(|(button, _)| *button == which)
                .map(|(_, b)| Point::new(b.rect.x + b.rect.w / 2.0, b.rect.y + b.rect.h / 2.0))
        };
        let at = center(&bar, ChromeButton::Maximize).unwrap();
        let mut view = View::new(Window::new("main").decorations(bar.clone()));
        let host = Desktop::default();
        let mut click = |x: f32, y: f32| {
            view.pointer_moved(&host, (x, y));
            view.press(&host);
            let _ = view.release(&host);
        };
        click(at.x, at.y);
        assert_eq!(*host.0.borrow(), ["button"]);
        click(100.0, 15.0);
        click(100.0, 15.0);
        assert_eq!(*host.0.borrow(), ["button", "fill"]);

        let full_screen = bar.without_minimize();
        assert!(center(&full_screen, ChromeButton::Minimize).is_none());
        assert!(center(&full_screen, ChromeButton::Maximize).is_some());
    }

    #[test]
    fn swiping_in_from_the_edge_goes_back() {
        let main = Window::new("main");
        let mut view = View::new(main.clone());
        view.edge_back = true;
        // From `x` by `by`; whether that closed a page.
        let swipe = |view: &mut View, x: f32, by: f32, end: TouchPhase| {
            let _ = view.touch(&Phone, 1, TouchPhase::Started, (x, 300.0));
            let _ = view.touch(&Phone, 1, TouchPhase::Moved, (x + by / 2.0, 305.0));
            let _ = view.touch(&Phone, 1, TouchPhase::Moved, (x + by, 305.0));
            let after = view.touch(&Phone, 1, end, (x + by, 305.0));
            assert!(!view.close_pages(&Phone), "the main page stays");
            after == After::Handlers
        };
        let ended = TouchPhase::Ended;
        assert!(!swipe(&mut view, 5.0, 200.0, ended), "nowhere to go back to");

        view.push_page(&Phone, Window::new("2"));
        assert!(!swipe(&mut view, 100.0, 200.0, ended), "not from the edge");
        assert!(!swipe(&mut view, 5.0, 30.0, ended), "not far enough");
        assert!(!swipe(&mut view, 5.0, 200.0, TouchPhase::Cancelled));
        assert!(!view.window.same(&main));
        assert!(swipe(&mut view, 5.0, 200.0, ended));
        assert!(view.window.same(&main) && view.under.is_empty());

        // Where there is a Back button, swipes are left alone.
        view.edge_back = false;
        view.push_page(&Phone, Window::new("2"));
        assert!(!swipe(&mut view, 5.0, 200.0, ended));
    }

    #[test]
    fn a_keyboard_covers_the_bottom_when_docked() {
        let rect = |x, y, w, h| Rect::new(Point::new(x, y), Size::new(w, h));
        let covered = |keyboard| Insets::covered_by_keyboard(rect(0.0, 0.0, 400.0, 800.0), keyboard);
        assert_eq!(covered(rect(0.0, 500.0, 400.0, 300.0)), 300.0);
        assert_eq!(covered(rect(0.0, 800.0, 400.0, 300.0)), 0.0, "slid out");
        assert_eq!(covered(rect(200.0, 400.0, 180.0, 250.0)), 0.0, "floating");
        assert_eq!(covered(rect(0.0, 300.0, 400.0, 300.0)), 0.0, "undocked");
        assert_eq!(covered(Rect::default()), 0.0);
        // A window that covers part of the screen, in its own coordinates.
        assert_eq!(covered(rect(-300.0, 700.0, 1000.0, 400.0)), 100.0);
    }

    #[test]
    fn insets_shrink_the_content() {
        let insets = Insets { left: 0.0, top: 100.0, right: 20.0, bottom: 50.0, keyboard: 0.0 };
        let area = insets.inside(Rect::new(Point::ZERO, Size::new(400.0, 800.0)), 2.0);
        assert_eq!((area.x, area.y, area.w, area.h), (0.0, 50.0, 390.0, 725.0));
        // More covered than there is: empty, not negative.
        let area = insets.inside(Rect::new(Point::ZERO, Size::new(5.0, 5.0)), 1.0);
        assert_eq!((area.w, area.h), (0.0, 0.0));
    }
}
