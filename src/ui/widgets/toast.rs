use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::f32::consts::TAU;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::{is_rtl, Text};
use crate::ui::access::{AccessAction, AccessLive, AccessNode, AccessRole};
use crate::ui::animation::FrameClock;
use crate::ui::animation::{ease_out, request_frame};
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::timer::after;
use crate::ui::widget::{Constraints, Input, Widget, WidgetBase};
use crate::ui::widgets::display_kit;
use crate::ui::window::Window;

/// How long a toast stays up by default.
const DEFAULT_DURATION: Duration = Duration::from_secs(4);
const FADE_IN: Duration = Duration::from_millis(150);
const FADE_OUT: Duration = Duration::from_millis(300);
/// Space between the toasts and the window's edges.
const MARGIN: f32 = 16.0;
/// Space between stacked toasts.
const GAP: f32 = 8.0;
const PAD_X: f32 = 14.0;
const PAD_Y: f32 = 10.0;
/// Width of the colored stripe at a toast's left edge.
const STRIPE: f32 = 4.0;
/// Longest a toast's text runs before wrapping.
const MAX_TEXT_W: f32 = 320.0;
/// How far a toast slides in from.
const SLIDE: f32 = 12.0;
/// Size of the kind icon, and the space after it.
const ICON: f32 = 16.0;
const ICON_GAP: f32 = 10.0;
/// Space left and right of the action button's text, and before it.
const ACTION_PAD: f32 = 8.0;
const ACTION_GAP: f32 = 12.0;
/// Size of the close (X) button, and of the icon in it.
const CLOSE: f32 = 18.0;
const CLOSE_ICON: f32 = 9.0;
/// Height of the countdown bar along the bottom.
const PROGRESS: f32 = 3.0;
/// Space between the title and the text.
const TITLE_GAP: f32 = 2.0;
/// How long one turn of the loading spinner takes.
const SPIN: Duration = Duration::from_millis(900);

type ActionFn = Rc<RefCell<dyn FnMut()>>;

/// What a toast is about; decides its color and icon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToastKind {
    #[default]
    Info,
    Success,
    Warning,
    Error,
    /// Work in progress: a spinner, and it stays until changed with
    /// `set_kind` (then it counts down like any other) or dismissed.
    Loading,
}

impl ToastKind {
    fn color(self) -> Color {
        match self {
            ToastKind::Info | ToastKind::Loading => theme::current().accent,
            ToastKind::Success => Color::rgb(0x3FB950),
            ToastKind::Warning => Color::rgb(0xD29922),
            ToastKind::Error => Color::rgb(0xF85149),
        }
    }

    fn icon(self) -> Option<Icon> {
        match self {
            ToastKind::Info => Some(Icon::Info),
            ToastKind::Success => Some(Icon::Check),
            ToastKind::Warning => Some(Icon::Warning),
            ToastKind::Error => Some(Icon::Error),
            ToastKind::Loading => None,
        }
    }
}

/// Where in the window a toast shows up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToastPosition {
    TopLeft,
    TopCenter,
    TopRight,
    BottomLeft,
    BottomCenter,
    #[default]
    BottomRight,
}

impl ToastPosition {
    const ALL: [ToastPosition; 6] = [
        ToastPosition::TopLeft,
        ToastPosition::TopCenter,
        ToastPosition::TopRight,
        ToastPosition::BottomLeft,
        ToastPosition::BottomCenter,
        ToastPosition::BottomRight,
    ];

    fn is_top(self) -> bool {
        matches!(self, ToastPosition::TopLeft | ToastPosition::TopCenter | ToastPosition::TopRight)
    }

    /// The direction (x, y) a toast slides in along: from the nearest side
    /// edge, or from the top/bottom edge for the centered ones.
    fn slide(self) -> (f32, f32) {
        match self {
            ToastPosition::TopLeft | ToastPosition::BottomLeft => (-1.0, 0.0),
            ToastPosition::TopRight | ToastPosition::BottomRight => (1.0, 0.0),
            ToastPosition::TopCenter => (0.0, -1.0),
            ToastPosition::BottomCenter => (0.0, 1.0),
        }
    }
}

/// A short notification in a corner (bottom-right by default) or at the
/// top/bottom center of the window. It fades out on its own after a few
/// seconds, or when clicked. Newer toasts sit nearest the window's edge
/// and push older ones inward. `scale` makes one toast bigger or smaller
/// (on top of the UI scale).
///
/// ```ignore
/// Toast::new("File saved").kind(ToastKind::Success).show(&window);
/// Toast::new("Connection lost").kind(ToastKind::Error)
///     .duration(Duration::from_secs(8))
///     .show(&button.window());
/// Toast::new("Update available").position(ToastPosition::TopCenter).scale(1.5)
///     .show(&window);
/// ```
///
/// More: a `title`, an `action` button ("Undo"), a `closable` X, a
/// countdown bar (`progress_bar`), `persistent` toasts that stay until
/// dismissed, and `ToastKind::Loading` for work in progress. While the
/// pointer is over a toast its countdown pauses.
///
/// Give a toast an `id` to update it: showing another toast with the same
/// id replaces it in place, and `Toast::find`, `Toast::dismiss_id` reach
/// it later. `Toast::set_max_visible` limits how many stack up.
///
/// ```ignore
/// let t = Toast::new("Uploading...").kind(ToastKind::Loading).id("upload").show(&window);
/// // later:
/// t.set_text("Uploaded");
/// t.set_kind(ToastKind::Success); // now counts down
/// Toast::new("Message deleted").action("Undo", move || restore()).show(&window);
/// ```
///
/// Cloning gives another handle to the same toast, not a copy.
#[derive(Clone)]
pub struct Toast(Rc<Inner>);

struct Inner {
    text: RefCell<String>,
    title: RefCell<Option<String>>,
    id: RefCell<Option<String>>,
    kind: Cell<ToastKind>,
    duration: Cell<Duration>,
    persistent: Cell<bool>,
    position: Cell<ToastPosition>,
    scale: Cell<f32>,
    show_icon: Cell<bool>,
    closable: Cell<bool>,
    progress_bar: Cell<bool>,
    pause_on_hover: Cell<bool>,
    dismiss_on_click: Cell<bool>,
    action: RefCell<Option<(String, ActionFn)>>,
    on_dismiss: RefCell<Option<Box<dyn FnMut()>>>,
    shown_at: Cell<Option<Instant>>,
    /// When it started fading out early (clicked, or `dismiss`).
    dismissed_at: Cell<Option<Instant>>,
    /// Since when the pointer has been over it, and how long it was over
    /// it before: the countdown stops meanwhile.
    paused_since: Cell<Option<Instant>>,
    paused_for: Cell<Duration>,
    rect: Cell<Rect>,
    action_rect: Cell<Option<Rect>>,
    /// Width of the action button, from the last layout.
    action_w: Cell<f32>,
    close_rect: Cell<Option<Rect>>,
    /// Its text, wrapped to lines, and their height.
    lines: RefCell<Vec<String>>,
    line_height: Cell<f32>,
    /// The font size it was laid out with.
    font_size: Cell<f32>,
}

impl Toast {
    pub fn new(text: impl Into<String>) -> Self {
        Toast(Rc::new(Inner {
            text: RefCell::new(text.into()),
            title: RefCell::new(None),
            id: RefCell::new(None),
            kind: Cell::new(ToastKind::Info),
            duration: Cell::new(DEFAULT_DURATION),
            persistent: Cell::new(false),
            position: Cell::new(ToastPosition::default()),
            scale: Cell::new(1.0),
            show_icon: Cell::new(false),
            closable: Cell::new(false),
            progress_bar: Cell::new(false),
            pause_on_hover: Cell::new(true),
            dismiss_on_click: Cell::new(true),
            action: RefCell::new(None),
            on_dismiss: RefCell::new(None),
            shown_at: Cell::new(None),
            dismissed_at: Cell::new(None),
            paused_since: Cell::new(None),
            paused_for: Cell::new(Duration::ZERO),
            rect: Cell::new(Rect::default()),
            action_rect: Cell::new(None),
            action_w: Cell::new(0.0),
            close_rect: Cell::new(None),
            lines: RefCell::new(Vec::new()),
            line_height: Cell::new(0.0),
            font_size: Cell::new(0.0),
        }))
    }

    /// Info (the default), success, warning, error or loading.
    pub fn kind(self, kind: ToastKind) -> Self {
        self.0.kind.set(kind);
        self
    }

    /// How long it stays before fading out (default 4 seconds).
    pub fn duration(self, duration: Duration) -> Self {
        self.0.duration.set(duration);
        self
    }

    /// Stay until clicked, closed or dismissed, instead of fading out.
    pub fn persistent(self, on: bool) -> Self {
        self.0.persistent.set(on);
        self
    }

    /// Where it shows up (default bottom-right).
    pub fn position(self, position: ToastPosition) -> Self {
        self.0.position.set(position);
        self
    }

    /// Size multiplier for its text, padding and width (default 1.0,
    /// clamped to 0.25..=5). Applies on top of the UI scale.
    pub fn scale(self, factor: f32) -> Self {
        let factor = if factor.is_finite() { factor.clamp(0.25, 5.0) } else { 1.0 };
        self.0.scale.set(factor);
        self
    }

    /// A heading line above the text.
    pub fn title(self, title: impl Into<String>) -> Self {
        *self.0.title.borrow_mut() = Some(title.into());
        self
    }

    /// Show the kind's icon (or a spinner for `Loading`) left of the text.
    /// Loading toasts always show their spinner.
    pub fn icon(self, on: bool) -> Self {
        self.0.show_icon.set(on);
        self
    }

    /// Show an X button that dismisses it.
    pub fn closable(self, on: bool) -> Self {
        self.0.closable.set(on);
        self
    }

    /// Show a bar along the bottom that shrinks as the time runs out.
    pub fn progress_bar(self, on: bool) -> Self {
        self.0.progress_bar.set(on);
        self
    }

    /// Stop the countdown while the pointer is over it (default true).
    pub fn pause_on_hover(self, on: bool) -> Self {
        self.0.pause_on_hover.set(on);
        self
    }

    /// Dismiss it when it is clicked anywhere (default true). Off, only
    /// its close and action buttons do.
    pub fn dismiss_on_click(self, on: bool) -> Self {
        self.0.dismiss_on_click.set(on);
        self
    }

    /// A button at its right edge, e.g. "Undo": clicking it runs `f` and
    /// dismisses the toast.
    pub fn action(self, label: impl Into<String>, f: impl FnMut() + 'static) -> Self {
        *self.0.action.borrow_mut() = Some((label.into(), Rc::new(RefCell::new(f))));
        self
    }

    /// A name to find it by: showing another toast with the same id in the
    /// same window replaces this one, in place.
    pub fn id(self, id: impl Into<String>) -> Self {
        *self.0.id.borrow_mut() = Some(id.into());
        self
    }

    /// What to do once it has gone (faded out, clicked away or dismissed;
    /// not when replaced by another toast with its id).
    pub fn on_dismiss(self, f: impl FnMut() + 'static) -> Self {
        *self.0.on_dismiss.borrow_mut() = Some(Box::new(f));
        self
    }

    pub fn text(&self) -> String {
        self.0.text.borrow().clone()
    }

    /// Change the text, also while it shows.
    pub fn set_text(&self, text: impl Into<String>) {
        *self.0.text.borrow_mut() = text.into();
        request_frame();
    }

    /// Change the title (`None` removes it), also while it shows.
    pub fn set_title(&self, title: Option<String>) {
        *self.0.title.borrow_mut() = title;
        request_frame();
    }

    pub fn toast_kind(&self) -> ToastKind {
        self.0.kind.get()
    }

    /// Change the kind, also while it shows. A loading toast that becomes
    /// anything else starts its countdown now.
    pub fn set_kind(&self, kind: ToastKind) {
        let was = self.0.kind.replace(kind);
        if was == ToastKind::Loading && kind != ToastKind::Loading && self.0.shown_at.get().is_some() {
            self.restart();
        }
        request_frame();
    }

    pub fn get_id(&self) -> Option<String> {
        self.0.id.borrow().clone()
    }

    /// Show it in `window`. Returns another handle, e.g. to `dismiss` it.
    /// A toast with the same `id` already there is replaced in place.
    pub fn show(&self, window: &Window) -> Toast {
        self.0.shown_at.set(Some(crate::ui::animation::now()));
        self.0.dismissed_at.set(None);
        self.0.paused_since.set(None);
        self.0.paused_for.set(Duration::ZERO);
        if window.toasts().push(self.clone()) {
            // Replacing one that showed: no fade-in.
            self.restart();
        }
        self.wake_later();
        self.clone()
    }

    /// Start fading it out now.
    pub fn dismiss(&self) {
        if self.0.dismissed_at.get().is_none() {
            self.0.dismissed_at.set(Some(crate::ui::animation::now()));
            request_frame();
        }
    }

    /// The toast with `id` showing in `window`, if any.
    pub fn find(window: &Window, id: &str) -> Option<Toast> {
        window.toasts().find(id)
    }

    /// Dismiss the toast with `id` in `window`. Returns whether there was one.
    pub fn dismiss_id(window: &Window, id: &str) -> bool {
        Toast::find(window, id).map(|t| t.dismiss()).is_some()
    }

    /// Dismiss every toast in `window`.
    pub fn dismiss_all(window: &Window) {
        for t in window.toasts().0.toasts.borrow().iter() {
            t.dismiss();
        }
    }

    /// Show at most `n` toasts at each position of `window` (`None`: no
    /// limit, the default). Older ones beyond it fade out.
    pub fn set_max_visible(window: &Window, n: Option<usize>) {
        window.toasts().0.max_visible.set(n);
        request_frame();
    }

    /// Show it fully at once and start its countdown again.
    fn restart(&self) {
        self.0.shown_at.set(Some(crate::ui::animation::now() - FADE_IN));
        self.0.paused_since.set(None);
        self.0.paused_for.set(Duration::ZERO);
        self.wake_later();
    }

    /// Wake up when it should start fading (timers repaint windows).
    fn wake_later(&self) {
        if let Some(left) = self.time_left(crate::ui::animation::now()) {
            after(left, || {});
        }
    }

    /// Whether it counts down at all.
    fn counts_down(&self) -> bool {
        !self.0.persistent.get() && self.0.kind.get() != ToastKind::Loading
    }

    /// How long the pointer has been over it in all, up to `now`.
    fn paused(&self, now: Instant) -> Duration {
        let ongoing = self.0.paused_since.get().map_or(Duration::ZERO, |p| now.saturating_duration_since(p));
        self.0.paused_for.get() + ongoing
    }

    /// When it starts fading out on its own, if it does.
    fn deadline(&self, now: Instant) -> Option<Instant> {
        let shown = self.0.shown_at.get()?;
        self.counts_down().then(|| shown + self.0.duration.get() + self.paused(now))
    }

    /// Time left before it fades out on its own.
    fn time_left(&self, now: Instant) -> Option<Duration> {
        self.deadline(now).map(|d| d.saturating_duration_since(now))
    }

    /// How visible it is at `now`, 0..=1, and whether it is still animating.
    /// `None` once it has faded out completely.
    fn opacity(&self, now: Instant) -> Option<(f32, bool)> {
        let shown = self.0.shown_at.get()?;
        let fade_from = match (self.0.dismissed_at.get(), self.deadline(now)) {
            (Some(d), Some(e)) => Some(d.min(e)),
            (d, e) => d.or(e),
        };
        let since = |t: Instant| now.saturating_duration_since(t).as_secs_f32();
        if let Some(fade_from) = fade_from.filter(|f| now >= *f) {
            let k = since(fade_from) / FADE_OUT.as_secs_f32();
            return (k < 1.0).then_some((1.0 - k, true));
        }
        let k = since(shown) / FADE_IN.as_secs_f32();
        Some((k.min(1.0), k < 1.0))
    }

    /// The pointer is over it (or not) at `now`: pause or resume the
    /// countdown.
    fn hover(&self, over: bool, now: Instant) {
        if !self.0.pause_on_hover.get() || self.0.dismissed_at.get().is_some() {
            return;
        }
        match (over, self.0.paused_since.get()) {
            (true, None) => self.0.paused_since.set(Some(now)),
            (false, Some(p)) => {
                self.0.paused_for.set(self.0.paused_for.get() + now.saturating_duration_since(p));
                self.0.paused_since.set(None);
                self.wake_later();
            }
            _ => {}
        }
    }

    /// How much of its time is left, 1 down to 0.
    fn remaining(&self, now: Instant) -> f32 {
        let (Some(shown), Some(_)) = (self.0.shown_at.get(), self.deadline(now)) else {
            return 1.0;
        };
        let used = now.saturating_duration_since(shown).saturating_sub(self.paused(now));
        let total = self.0.duration.get().as_secs_f32().max(0.001);
        (1.0 - used.as_secs_f32() / total).clamp(0.0, 1.0)
    }

    /// Run its `on_dismiss`, once.
    fn gone(&self) {
        let f = self.0.on_dismiss.borrow_mut().take();
        if let Some(mut f) = f {
            f();
        }
    }
}

/// A window's toasts, drawn above its content and dialogs.
#[derive(Clone)]
pub(crate) struct ToastStack(Rc<StackInner>);

struct StackInner {
    base: WidgetBase,
    /// Oldest first.
    toasts: RefCell<Vec<Toast>>,
    /// Most toasts shown at one position.
    max_visible: Cell<Option<usize>>,
}

impl ToastStack {
    pub(crate) fn new() -> Self {
        ToastStack(Rc::new(StackInner {
            base: WidgetBase::default(),
            toasts: RefCell::new(Vec::new()),
            max_visible: Cell::new(None),
        }))
    }

    /// Add `toast` on top, or put it in the place of the one with its id.
    /// Returns whether it replaced one that was still showing.
    fn push(&self, toast: Toast) -> bool {
        let mut toasts = self.0.toasts.borrow_mut();
        toasts.retain(|t| !Rc::ptr_eq(&t.0, &toast.0));
        let id = toast.0.id.borrow().clone();
        let same = id.and_then(|id| toasts.iter().position(|t| t.0.id.borrow().as_deref() == Some(id.as_str())));
        match same {
            Some(i) => {
                let old = std::mem::replace(&mut toasts[i], toast);
                old.0.dismissed_at.get().is_none()
            }
            None => {
                toasts.push(toast);
                false
            }
        }
    }

    /// The showing toast with `id`, if any.
    fn find(&self, id: &str) -> Option<Toast> {
        let now = crate::ui::animation::now();
        self.0
            .toasts
            .borrow()
            .iter()
            .find(|t| t.0.id.borrow().as_deref() == Some(id) && t.opacity(now).is_some())
            .cloned()
    }

    /// The toasts not yet faded out, oldest first.
    #[cfg(test)]
    fn toasts(&self) -> Vec<Toast> {
        self.0.toasts.borrow().clone()
    }

    /// A press at `at`: run the action of the toast there, close it, or
    /// dismiss it. Returns whether one was hit.
    pub(crate) fn press(&self, at: Point) -> bool {
        let hit = self
            .0
            .toasts
            .borrow()
            .iter()
            .rev()
            .find(|t| t.0.dismissed_at.get().is_none() && t.0.rect.get().contains(at))
            .cloned();
        let Some(toast) = hit else {
            return false;
        };
        if toast.0.action_rect.get().is_some_and(|r| r.contains(at)) {
            toast.dismiss();
            let action = toast.0.action.borrow().as_ref().map(|(_, f)| f.clone());
            if let Some(f) = action {
                (f.borrow_mut())();
            }
        } else if toast.0.close_rect.get().is_some_and(|r| r.contains(at)) || toast.0.dismiss_on_click.get() {
            toast.dismiss();
        }
        true
    }
}

impl Widget for ToastStack {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    /// Toasts are read out as they appear.
    fn access_node(&self) -> Option<AccessNode> {
        let mut node = AccessNode::new(AccessRole::Group).name("Notifications");
        for toast in self.0.toasts.borrow().iter().filter(|t| t.0.dismissed_at.get().is_none()) {
            let kind = toast.0.kind.get();
            let (role, live) = match kind {
                ToastKind::Warning | ToastKind::Error => (AccessRole::Alert, AccessLive::Assertive),
                _ => (AccessRole::Status, AccessLive::Polite),
            };
            let text = toast.0.text.borrow().clone();
            let name = match &*toast.0.title.borrow() {
                Some(title) => format!("{title}: {text}"),
                None => text,
            };
            let key = access_key(toast);
            let mut part =
                AccessNode::new(role).name(name).busy(kind == ToastKind::Loading).rect(toast.0.rect.get()).live(live);
            part.clickable = toast.0.dismiss_on_click.get();
            let button = |name: &str, rect| AccessNode::new(AccessRole::Button).name(name).rect(rect).clickable();
            if let (Some((label, _)), Some(rect)) = (&*toast.0.action.borrow(), toast.0.action_rect.get()) {
                part.push_part(key + 1, button(label, rect));
            }
            if let Some(rect) = toast.0.close_rect.get() {
                part.push_part(key + 2, button("Dismiss", rect));
            }
            node.push_part(key, part);
        }
        (!node.children.is_empty()).then_some(node)
    }

    fn access_action(&self, part: Option<u64>, action: &AccessAction) -> bool {
        let (Some(key), AccessAction::Click) = (part, action) else { return false };
        let toast = self.0.toasts.borrow().iter().find(|t| access_key(t) == key & !3).cloned();
        let Some(toast) = toast else { return false };
        match (key & 3, toast.0.action_rect.get()) {
            (1, Some(r)) => self.press(Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0)),
            _ => {
                toast.dismiss();
                true
            }
        }
    }

    /// `origin` and `constraints.max` are the window's content area; the
    /// toasts stack up from its bottom-right corner.
    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let now = crate::ui::animation::now();
        let mut gone = Vec::new();
        self.0.toasts.borrow_mut().retain(|t| {
            let keep = t.opacity(now).is_some();
            if !keep {
                gone.push(t.clone());
            }
            keep
        });
        // Told after the borrow ends: the handler may show another toast.
        for t in gone {
            t.gone();
        }
        let base_font = theme::current().font_size;
        let area = Rect::new(origin, constraints.max);
        let mut bounds: Option<Rect> = None;
        let toasts = self.0.toasts.borrow();
        for position in ToastPosition::ALL {
            // Distance from the window's top (or bottom) edge to the next toast.
            let mut offset = MARGIN;
            let mut count = 0;
            for toast in toasts.iter().rev().filter(|t| t.0.position.get() == position) {
                if toast.0.dismissed_at.get().is_none() {
                    count += 1;
                    if self.0.max_visible.get().is_some_and(|max| count > max) {
                        toast.dismiss();
                    }
                }
                let size = lay_out_toast(toast, text, base_font, area);
                let x = match position {
                    ToastPosition::TopLeft | ToastPosition::BottomLeft => area.x + MARGIN,
                    ToastPosition::TopCenter | ToastPosition::BottomCenter => area.x + (area.w - size.w) / 2.0,
                    ToastPosition::TopRight | ToastPosition::BottomRight => area.x + area.w - MARGIN - size.w,
                }
                .max(area.x);
                let y = if position.is_top() { area.y + offset } else { area.y + area.h - offset - size.h };
                let rect = Rect::new(Point::new(x, y), size);
                place_parts(toast, rect);
                offset += size.h + GAP;
                bounds = Some(match bounds {
                    None => rect,
                    Some(b) => union(b, rect),
                });
            }
        }
        let bounds = bounds.unwrap_or_default();
        self.0.base.set_rect(bounds);
        Size::new(bounds.w, bounds.h)
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let now = crate::ui::animation::now();
        for toast in self.0.toasts.borrow().iter() {
            let over = input.mouse.is_some_and(|m| toast.0.rect.get().contains(m));
            toast.hover(over, now);
            paint_toast(toast, canvas, input, now);
        }
    }
}

/// Tells `toast` from the others for screen readers; the three numbers
/// after it are free for its buttons.
fn access_key(toast: &Toast) -> u64 {
    Rc::as_ptr(&toast.0) as usize as u64 * 4
}

/// Wrap `toast`'s text for its width and work out its size (its rect's
/// position comes later, in `place_parts`).
fn lay_out_toast(toast: &Toast, text: &Text, base_font: f32, area: Rect) -> Size {
    let k = toast.0.scale.get();
    let font = base_font * k;
    let line_h = text.line_height(font);
    let (pad_x, pad_y, stripe) = (PAD_X * k, PAD_Y * k, STRIPE * k);
    let icon_w = if has_icon(toast) { (ICON + ICON_GAP) * k } else { 0.0 };
    let button_w =
        toast.0.action.borrow().as_ref().map_or(0.0, |(label, _)| text.measure(label, font).w + 2.0 * ACTION_PAD * k);
    toast.0.action_w.set(button_w);
    let action_w = if button_w > 0.0 { button_w + ACTION_GAP * k } else { 0.0 };
    let close_w = if toast.0.closable.get() { CLOSE * k + 4.0 * k } else { 0.0 };
    let extras = icon_w + action_w + close_w;
    let max_text = (MAX_TEXT_W * k).min(area.w - 2.0 * MARGIN - 2.0 * pad_x - stripe - extras).max(40.0);
    let title = toast.0.title.borrow().clone();
    let title_h = if title.is_some() { line_h + TITLE_GAP * k } else { 0.0 };
    let title_w = title.as_ref().map_or(0.0, |t| text.measure(t, font).w);
    let lines = wrap(text, &toast.0.text.borrow(), font, max_text);
    let text_w = lines.iter().map(|l| text.measure(l, font).w).fold(title_w.min(max_text), f32::max);
    let text_h = lines.len().max(1) as f32 * line_h + title_h;
    let bar_h = if toast.0.progress_bar.get() && toast.counts_down() { PROGRESS * k } else { 0.0 };
    let size =
        Size::new(text_w + extras + 2.0 * pad_x + stripe, text_h.max(icon_w.min(ICON * k)) + 2.0 * pad_y + bar_h);
    toast.0.line_height.set(line_h);
    toast.0.font_size.set(font);
    *toast.0.lines.borrow_mut() = lines;
    size
}

/// Put `toast` at `rect`, and its action and close buttons inside it.
fn place_parts(toast: &Toast, rect: Rect) {
    let k = toast.0.scale.get();
    toast.0.rect.set(rect);
    let mut right = rect.x + rect.w - PAD_X * k;
    let close = toast.0.closable.get().then(|| {
        let r = Rect::new(
            Point::new(rect.x + rect.w - 6.0 * k - CLOSE * k, rect.y + 6.0 * k),
            Size::new(CLOSE * k, CLOSE * k),
        );
        right = r.x - 4.0 * k;
        r
    });
    toast.0.close_rect.set(close);
    let line_h = toast.0.line_height.get();
    let action = toast.0.action.borrow().is_some().then(|| {
        let (w, h) = (toast.0.action_w.get(), line_h + 8.0 * k);
        Rect::new(Point::new(right - w, rect.y + (rect.h - h) / 2.0), Size::new(w, h))
    });
    toast.0.action_rect.set(action);
}

/// Whether `toast` shows an icon (a spinner for a loading one).
fn has_icon(toast: &Toast) -> bool {
    toast.0.show_icon.get() || toast.0.kind.get() == ToastKind::Loading
}

fn paint_toast(toast: &Toast, canvas: &mut Canvas, input: &Input, now: Instant) {
    let t = theme::current();
    let Some((k, animating)) = toast.opacity(now) else {
        return;
    };
    let kind = toast.0.kind.get();
    let counting = toast.0.progress_bar.get() && toast.counts_down() && toast.0.paused_since.get().is_none();
    if animating || kind == ToastKind::Loading || counting {
        request_frame();
    }
    let fade = |c: Color| Color { a: (c.a as f32 * k) as u8, ..c };
    let scale = toast.0.scale.get();
    let radius = t.radius * scale;
    let stripe_w = STRIPE * scale;
    let (dx, dy) = toast.0.position.get().slide();
    let slide = SLIDE * scale * (1.0 - ease_out(k));
    let shift = |mut r: Rect| {
        r.x += dx * slide;
        r.y += dy * slide;
        r
    };
    let rect = shift(toast.0.rect.get());
    canvas.draw_shadow(rect, radius, t.popup_shadow.scaled(scale).faded(k));
    canvas.fill_rounded_rect(rect, radius, fade(t.border));
    canvas.fill_rounded_rect(rect.inset(1.0), radius - 1.0, fade(t.surface));
    let color = kind.color();
    let stripe = Rect::new(Point::new(rect.x + 1.0, rect.y + 1.0), Size::new(stripe_w, rect.h - 2.0));
    canvas.with_clip(stripe, |c| {
        c.fill_rounded_rect(rect.inset(1.0), radius - 1.0, fade(color));
    });
    let line_h = toast.0.line_height.get();
    let font = toast.0.font_size.get();
    let mut x = rect.x + stripe_w + PAD_X * scale;
    let top = rect.y + PAD_Y * scale;
    if has_icon(toast) {
        let icon = Rect::new(Point::new(x, top + (line_h - ICON * scale) / 2.0), Size::new(ICON * scale, ICON * scale));
        match kind.icon() {
            Some(i) => icons::draw(canvas, i, icon, fade(color)),
            None => paint_spinner(canvas, icon, fade(color)),
        }
        x += (ICON + ICON_GAP) * scale;
    }
    let mut y = top;
    if let Some(title) = toast.0.title.borrow().as_ref() {
        canvas.draw_text(title, Point::new(x, y), font, fade(t.text));
        y += line_h + TITLE_GAP * scale;
    }
    let body = if toast.0.title.borrow().is_some() { t.text_dim } else { t.text };
    for (i, line) in toast.0.lines.borrow().iter().enumerate() {
        canvas.draw_text(line, Point::new(x, y + i as f32 * line_h), font, fade(body));
    }
    let hovered = |r: Rect| input.mouse.is_some_and(|m| r.contains(m));
    if let (Some(r), Some((label, _))) = (toast.0.action_rect.get(), toast.0.action.borrow().as_ref()) {
        let r = shift(r);
        let fill = if hovered(r) { t.hover } else { t.border };
        canvas.fill_rounded_rect(r, (t.radius - 2.0).max(2.0) * scale, fade(fill));
        let w = canvas.text().measure(label, font).w;
        let at = Point::new(r.x + (r.w - w) / 2.0, r.y + (r.h - line_h) / 2.0);
        canvas.draw_text(label, at, font, fade(t.accent));
    }
    if let Some(r) = toast.0.close_rect.get() {
        let r = shift(r);
        if hovered(r) {
            canvas.fill_rounded_rect(r, (t.radius - 2.0).max(2.0) * scale, fade(t.hover));
        }
        icons::draw(canvas, Icon::Close, r.inset((CLOSE - CLOSE_ICON) * scale / 2.0), fade(t.text_dim));
    }
    if toast.0.progress_bar.get() && toast.counts_down() {
        let left = toast.remaining(now);
        let h = PROGRESS * scale;
        let inner = rect.inset(1.0);
        let bar =
            Rect::new(Point::new(inner.x + stripe_w, inner.y + inner.h - h), Size::new((inner.w - stripe_w) * left, h));
        canvas.with_clip(inner, |c| c.fill_rect(bar, fade(color)));
    }
}

/// A ring of dots turning around the middle of `area`.
fn paint_spinner(canvas: &mut Canvas, area: Rect, color: Color) {
    const DOTS: usize = 8;
    let turn = epoch_secs() / SPIN.as_secs_f32();
    let head = (turn.fract() * DOTS as f32) as usize;
    let (cx, cy) = (area.x + area.w / 2.0, area.y + area.h / 2.0);
    let r = area.w / 2.0 - 2.0;
    for i in 0..DOTS {
        let a = i as f32 / DOTS as f32 * TAU;
        let age = (head + DOTS - i) % DOTS;
        let alpha = 1.0 - age as f32 / DOTS as f32;
        let dot = Rect::new(Point::new(cx + r * a.cos() - 1.5, cy + r * a.sin() - 1.5), Size::new(3.0, 3.0));
        canvas.fill_rounded_rect(dot, 1.5, Color { a: (color.a as f32 * alpha) as u8, ..color });
    }
}

/// Seconds since the first call: a steady clock for the spinner.
fn epoch_secs() -> f32 {
    thread_local! {
        static START: Instant = crate::ui::animation::now();
    }
    START.with(|s| s.frame_elapsed().as_secs_f32())
}

fn union(a: Rect, b: Rect) -> Rect {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    let r = (a.x + a.w).max(b.x + b.w);
    let bottom = (a.y + a.h).max(b.y + b.h);
    Rect::new(Point::new(x, y), Size::new(r - x, bottom - y))
}

/// Break `s` into lines no wider than `max` (a word longer than that gets a
/// line of its own). `\n` always breaks. Lines read in the direction of the
/// paragraph they are from.
pub(crate) fn wrap(text: &Text, s: &str, font: f32, max: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for para in s.split('\n') {
        let first = lines.len();
        let mut line = String::new();
        for word in para.split(' ') {
            let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if !line.is_empty() && text.measure(&candidate, font).w > max {
                lines.push(std::mem::replace(&mut line, word.to_string()));
            } else {
                line = candidate;
            }
        }
        lines.push(line);
        let rtl = is_rtl(para);
        for line in &mut lines[first..] {
            if let Cow::Owned(marked) = display_kit::directed(line, rtl) {
                *line = marked;
            }
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fades_in_stays_and_fades_out() {
        let toast = Toast::new("hi").duration(Duration::from_secs(2));
        assert!(toast.opacity(crate::ui::animation::now()).is_none()); // not shown yet
        let window = Window::new("test");
        toast.show(&window);
        let start = toast.0.shown_at.get().unwrap();
        let at = |ms: u64| toast.opacity(start + Duration::from_millis(ms));
        assert_eq!(at(0), Some((0.0, true)));
        assert_eq!(at(1000), Some((1.0, false)));
        let (k, animating) = at(2150).unwrap();
        assert!(k > 0.0 && k < 1.0 && animating);
        assert_eq!(at(2400), None);
    }

    #[test]
    fn persistent_and_loading_toasts_stay() {
        let window = Window::new("test");
        let stay = Toast::new("stay").persistent(true).show(&window);
        let start = stay.0.shown_at.get().unwrap();
        assert_eq!(stay.opacity(start + Duration::from_secs(3600)), Some((1.0, false)));
        stay.dismiss();
        assert!(stay.opacity(crate::ui::animation::now() + Duration::from_secs(1)).is_none());

        let busy = Toast::new("Uploading").kind(ToastKind::Loading).show(&window);
        assert!(busy.deadline(crate::ui::animation::now()).is_none());
        busy.set_kind(ToastKind::Success);
        // Done: it counts down from now.
        let left = busy.time_left(crate::ui::animation::now()).unwrap();
        assert!(left > Duration::from_secs(3) && left <= DEFAULT_DURATION);
    }

    #[test]
    fn hovering_pauses_the_countdown() {
        let window = Window::new("test");
        let toast = Toast::new("x").duration(Duration::from_secs(2)).show(&window);
        let start = toast.0.shown_at.get().unwrap();
        toast.hover(true, start + Duration::from_secs(1));
        // Still there long after it would have gone.
        assert!(toast.opacity(start + Duration::from_secs(10)).is_some());
        assert!((toast.remaining(start + Duration::from_secs(10)) - 0.5).abs() < 0.01);
        toast.hover(false, start + Duration::from_secs(10));
        assert!(toast.opacity(start + Duration::from_millis(10_500)).is_some());
        assert!(toast.opacity(start + Duration::from_secs(12)).is_none());

        let fixed = Toast::new("y").pause_on_hover(false).show(&window);
        fixed.hover(true, crate::ui::animation::now());
        assert!(fixed.0.paused_since.get().is_none());
    }

    #[test]
    fn same_id_replaces_in_place() {
        let window = Window::new("test");
        let a = Toast::new("a").id("job").show(&window);
        let b = Toast::new("b").show(&window);
        let c = Toast::new("c").id("job").show(&window);
        let all = window.toasts().toasts();
        assert_eq!(all.len(), 2);
        assert!(Rc::ptr_eq(&all[0].0, &c.0) && Rc::ptr_eq(&all[1].0, &b.0));
        // It took the old one's place without fading in again.
        assert_eq!(c.opacity(crate::ui::animation::now()).map(|(k, _)| k), Some(1.0));
        assert!(Toast::find(&window, "job").is_some_and(|t| Rc::ptr_eq(&t.0, &c.0)));
        assert!(Toast::dismiss_id(&window, "job"));
        assert!(!Toast::dismiss_id(&window, "nope"));
        drop(a);
    }

    #[test]
    fn action_and_close_buttons() {
        let Ok(text) = Text::load_default() else { return };
        let window = Window::new("test");
        let undone = Rc::new(Cell::new(0));
        let u = undone.clone();
        let toast = Toast::new("Deleted")
            .action("Undo", move || u.set(u.get() + 1))
            .closable(true)
            .dismiss_on_click(false)
            .show(&window);
        let stack = window.toasts();
        stack.layout(&text, Point::ZERO, Constraints::loose(Size::new(600.0, 400.0)));
        let (r, a, x) = (toast.0.rect.get(), toast.0.action_rect.get().unwrap(), toast.0.close_rect.get().unwrap());
        assert!(r.contains(a.origin()) && r.contains(x.origin()));
        assert!(a.x + a.w <= x.x);
        // A click on the text does nothing when dismiss_on_click is off.
        assert!(stack.press(Point::new(r.x + 8.0, r.y + r.h / 2.0)));
        assert!(toast.0.dismissed_at.get().is_none());
        assert!(stack.press(Point::new(a.x + 2.0, a.y + 2.0)));
        assert_eq!(undone.get(), 1);
        assert!(toast.0.dismissed_at.get().is_some());

        let other = Toast::new("Closable").closable(true).dismiss_on_click(false).show(&window);
        stack.layout(&text, Point::ZERO, Constraints::loose(Size::new(600.0, 400.0)));
        let x = other.0.close_rect.get().unwrap();
        stack.press(Point::new(x.x + 2.0, x.y + 2.0));
        assert!(other.0.dismissed_at.get().is_some());
    }

    #[test]
    fn max_visible_and_on_dismiss() {
        let Ok(text) = Text::load_default() else { return };
        let window = Window::new("test");
        Toast::set_max_visible(&window, Some(2));
        let gone = Rc::new(Cell::new(false));
        let g = gone.clone();
        let first = Toast::new("1").on_dismiss(move || g.set(true)).show(&window);
        Toast::new("2").show(&window);
        Toast::new("3").show(&window);
        let stack = window.toasts();
        let loose = Constraints::loose(Size::new(600.0, 400.0));
        stack.layout(&text, Point::ZERO, loose);
        assert!(first.0.dismissed_at.get().is_some());
        // Once faded, it leaves and says so.
        first.0.dismissed_at.set(Some(crate::ui::animation::now() - Duration::from_secs(1)));
        stack.layout(&text, Point::ZERO, loose);
        assert!(gone.get());
        assert_eq!(stack.toasts().len(), 2);
    }

    #[test]
    fn stack_in_the_corner_and_click_to_dismiss() {
        let Ok(text) = Text::load_default() else { return };
        let window = Window::new("test");
        let first = Toast::new("First").show(&window);
        let second = Toast::new("Second, a much longer message that will need to wrap onto more lines")
            .kind(ToastKind::Error)
            .show(&window);
        let stack = window.toasts();
        stack.layout(&text, Point::ZERO, Constraints::loose(Size::new(500.0, 400.0)));
        let (a, b) = (first.0.rect.get(), second.0.rect.get());
        // Newest at the bottom, both inside the window's right edge.
        assert!(a.y + a.h <= b.y);
        assert!(b.y + b.h <= 400.0 - MARGIN + 0.01);
        assert!(a.x + a.w <= 500.0 && b.x + b.w <= 500.0 && b.x >= 0.0);
        assert!(second.0.lines.borrow().len() > 1);

        assert!(!stack.press(Point::new(1.0, 1.0)));
        assert!(stack.press(Point::new(a.x + 5.0, a.y + 5.0)));
        assert!(first.0.dismissed_at.get().is_some());
    }

    #[test]
    fn positions_stack_from_their_edge() {
        let Ok(text) = Text::load_default() else { return };
        let window = Window::new("test");
        let tl1 = Toast::new("a").position(ToastPosition::TopLeft).show(&window);
        let tl2 = Toast::new("b").position(ToastPosition::TopLeft).show(&window);
        let tc = Toast::new("c").position(ToastPosition::TopCenter).show(&window);
        let bc = Toast::new("d").position(ToastPosition::BottomCenter).show(&window);
        let br = Toast::new("e").show(&window);
        let (w, h) = (600.0, 400.0);
        window.toasts().layout(&text, Point::ZERO, Constraints::loose(Size::new(w, h)));
        let (a, b) = (tl1.0.rect.get(), tl2.0.rect.get());
        // Newest nearest the top edge.
        assert!((b.y - MARGIN).abs() < 0.01 && (b.x - MARGIN).abs() < 0.01);
        assert!(b.y + b.h <= a.y);
        let c = tc.0.rect.get();
        assert!((c.x + c.w / 2.0 - w / 2.0).abs() < 0.01 && (c.y - MARGIN).abs() < 0.01);
        let d = bc.0.rect.get();
        assert!((d.x + d.w / 2.0 - w / 2.0).abs() < 0.01);
        assert!((d.y + d.h - (h - MARGIN)).abs() < 0.01);
        // Each corner has its own stack.
        let e = br.0.rect.get();
        assert!((e.y + e.h - (h - MARGIN)).abs() < 0.01);
        assert!((e.x + e.w - (w - MARGIN)).abs() < 0.01);
    }

    #[test]
    fn scale_makes_it_bigger() {
        let Ok(text) = Text::load_default() else { return };
        let window = Window::new("test");
        let small = Toast::new("Same text").position(ToastPosition::TopLeft).show(&window);
        let big = Toast::new("Same text").scale(2.0).show(&window);
        window.toasts().layout(&text, Point::ZERO, Constraints::loose(Size::new(800.0, 600.0)));
        let (s, b) = (small.0.rect.get(), big.0.rect.get());
        assert!(b.w > s.w * 1.8 && b.h > s.h * 1.8);
        assert_eq!(big.0.font_size.get(), small.0.font_size.get() * 2.0);
        assert_eq!(Toast::new("x").scale(f32::NAN).0.scale.get(), 1.0);
    }

    #[test]
    fn showing_again_does_not_duplicate() {
        let window = Window::new("test");
        let toast = Toast::new("x");
        toast.show(&window);
        toast.show(&window);
        assert_eq!(window.toasts().toasts().len(), 1);
    }
}
