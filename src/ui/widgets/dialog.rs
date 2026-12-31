use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessNode, AccessRole};
use crate::ui::animation::FrameClock;
use crate::ui::animation::{ease_out, request_frame};
use crate::ui::container::{Children, Container};
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::widget::{Action, Align, Constraints, Input, Key, Widget, WidgetBase};
use crate::ui::widgets::{Button, ButtonVariant, Stack, TextBox};
use crate::ui::window::{Layer, Window, WindowRef};

use super::toast::wrap;

/// Space inside the dialog box's edges.
const PAD: f32 = 20.0;
/// Space between the title, the content and the buttons.
const GAP: f32 = 16.0;
/// Space between the buttons.
const BUTTON_GAP: f32 = 8.0;
/// Narrowest the box gets.
const MIN_WIDTH: f32 = 300.0;
/// Space kept between the box and the window's edges.
const MARGIN: f32 = 24.0;
/// Title size relative to the theme's font size.
const TITLE_SCALE: f32 = 1.2;
/// How dark the backdrop gets (alpha).
const BACKDROP: u8 = 140;
const FADE_IN: Duration = Duration::from_millis(120);
/// Size of the icon beside the title of an info, warning... dialog.
const KIND_ICON: f32 = 20.0;
/// Space after that icon.
const KIND_GAP: f32 = 10.0;
/// Size of the close (X) button and the icon in it.
const CLOSE: f32 = 24.0;
const CLOSE_ICON: f32 = 12.0;
/// Widest a text message grows before wrapping.
const MESSAGE_W: f32 = 420.0;

type ResultFn = Box<dyn FnMut(&Dialog, Option<usize>)>;

/// What a dialog is about: decides the icon and color beside its title.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DialogKind {
    /// No icon.
    #[default]
    Plain,
    Info,
    Success,
    Warning,
    /// Something went wrong, or is dangerous.
    Error,
    /// Asking the user to decide.
    Question,
}

impl DialogKind {
    /// Its icon and color, or `None` for `Plain`.
    pub(crate) fn look(self) -> Option<(Icon, Color)> {
        let accent = theme::current().accent;
        match self {
            DialogKind::Plain => None,
            DialogKind::Info => Some((Icon::Info, accent)),
            DialogKind::Question => Some((Icon::Info, Color::rgb(0xA371F7))),
            DialogKind::Success => Some((Icon::Check, Color::rgb(0x3FB950))),
            DialogKind::Warning => Some((Icon::Warning, Color::rgb(0xD29922))),
            DialogKind::Error => Some((Icon::Error, Color::rgb(0xF85149))),
        }
    }
}

/// How wide a dialog's box is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum DialogSize {
    /// As wide as its content needs (at least 300).
    #[default]
    Auto,
    /// 360 wide.
    Small,
    /// 480 wide.
    Medium,
    /// 640 wide.
    Large,
    /// The whole window, less a margin.
    Full,
    /// This many logical pixels wide.
    Width(f32),
}

impl DialogSize {
    /// The box's width, or `None` to fit the content.
    fn width(self, room: f32) -> Option<f32> {
        match self {
            DialogSize::Auto => None,
            DialogSize::Small => Some(360.0),
            DialogSize::Medium => Some(480.0),
            DialogSize::Large => Some(640.0),
            DialogSize::Full => Some(room),
            DialogSize::Width(w) => Some(w.max(MIN_WIDTH)),
        }
    }
}

/// A modal dialog: a box with a title, your content and a row of buttons,
/// over a dimmed window. Nothing behind it can be clicked while it is open.
///
/// ```ignore
/// let dialog = Dialog::new("Delete file?")
///     .text("This cannot be undone.")
///     .kind(DialogKind::Warning)
///     .buttons(["Cancel", "Delete"])
///     .cancel_button(0)
///     .danger_button(1);
/// dialog.on_result(|_, result| {
///     if result == Some(1) {
///         delete_file();
///     }
/// });
/// dialog.show(&window);
/// ```
///
/// `on_result` gets the index of the button clicked, or `None` if the
/// dialog was dismissed (Escape, the close button, or a click on the
/// backdrop if `close_on_backdrop` is on); with a `cancel_button`, being
/// dismissed reports that button instead. Enter clicks the default button
/// (the last one, unless set with `default_button`; it is drawn in the
/// accent color) when no widget in the dialog has focus. Either way the
/// dialog closes first.
///
/// Ready-made ones: `Dialog::info`, `success`, `warning`, `error`,
/// `confirm` (Cancel / OK) and `prompt` (asks for a line of text, see
/// `on_input`).
///
/// Cloning gives another handle to the same dialog, not a copy.
#[derive(Clone)]
pub struct Dialog(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    /// The content (if any) first, then the buttons.
    children: Children,
    title: RefCell<String>,
    kind: Cell<DialogKind>,
    size: Cell<DialogSize>,
    content: RefCell<Option<Box<dyn Widget>>>,
    buttons: RefCell<Vec<Button>>,
    default_button: Cell<Option<usize>>,
    cancel_button: Cell<Option<usize>>,
    danger_button: Cell<Option<usize>>,
    button_align: Cell<Align>,
    /// Whether Escape, the close button and the backdrop may close it.
    dismissable: Cell<bool>,
    close_on_backdrop: Cell<bool>,
    close_button: Cell<bool>,
    backdrop: Cell<bool>,
    on_result: RefCell<Option<ResultFn>>,
    window: RefCell<WindowRef>,
    /// The box itself (the dialog's rect is the whole window).
    panel: Cell<Rect>,
    title_height: Cell<f32>,
    opened_at: Cell<Option<Instant>>,
    /// The widget that had focus before the dialog opened, given back on close.
    prev_focus: RefCell<Option<Box<dyn Widget>>>,
    /// The widget to focus when the dialog opens.
    initial_focus: RefCell<Option<Box<dyn Widget>>>,
    /// The text box of a `prompt` dialog.
    input: RefCell<Option<TextBox>>,
}

impl Dialog {
    /// A dialog with an "OK" button.
    pub fn new(title: impl Into<String>) -> Self {
        let dialog = Dialog(Rc::new(Inner {
            base: WidgetBase::default(),
            children: Children::default(),
            title: RefCell::new(title.into()),
            kind: Cell::new(DialogKind::Plain),
            size: Cell::new(DialogSize::Auto),
            content: RefCell::new(None),
            buttons: RefCell::new(Vec::new()),
            default_button: Cell::new(None),
            cancel_button: Cell::new(None),
            danger_button: Cell::new(None),
            button_align: Cell::new(Align::End),
            dismissable: Cell::new(true),
            close_on_backdrop: Cell::new(false),
            close_button: Cell::new(false),
            backdrop: Cell::new(true),
            on_result: RefCell::new(None),
            window: RefCell::new(WindowRef::default()),
            panel: Cell::new(Rect::default()),
            title_height: Cell::new(0.0),
            opened_at: Cell::new(None),
            prev_focus: RefCell::new(None),
            initial_focus: RefCell::new(None),
            input: RefCell::new(None),
        }));
        dialog.set_buttons(["OK"]);
        dialog
    }

    /// An "OK" dialog with an info icon and `text`.
    pub fn info(title: impl Into<String>, text: impl Into<String>) -> Self {
        Dialog::new(title).text(text).kind(DialogKind::Info)
    }

    /// An "OK" dialog with a success icon and `text`.
    pub fn success(title: impl Into<String>, text: impl Into<String>) -> Self {
        Dialog::new(title).text(text).kind(DialogKind::Success)
    }

    /// An "OK" dialog with a warning icon and `text`.
    pub fn warning(title: impl Into<String>, text: impl Into<String>) -> Self {
        Dialog::new(title).text(text).kind(DialogKind::Warning)
    }

    /// An "OK" dialog with an error icon and `text`.
    pub fn error(title: impl Into<String>, text: impl Into<String>) -> Self {
        Dialog::new(title).text(text).kind(DialogKind::Error)
    }

    /// A question with "Cancel" (0, also what dismissing it reports) and
    /// "OK" (1, the default).
    pub fn confirm(title: impl Into<String>, text: impl Into<String>) -> Self {
        Dialog::new(title).text(text).kind(DialogKind::Question).buttons(["Cancel", "OK"]).cancel_button(0)
    }

    /// Ask for a line of text: `text` above a text box, with "Cancel" (0)
    /// and "OK" (1). The box has focus when it opens; Enter in it clicks
    /// OK. Use `on_input` to get the answer, and `input` to set the box up.
    pub fn prompt(title: impl Into<String>, text: impl Into<String>) -> Self {
        let dialog = Dialog::new(title).buttons(["Cancel", "OK"]).cancel_button(0);
        let field = TextBox::new().width(MESSAGE_W.min(320.0));
        let me: Weak<Inner> = Rc::downgrade(&dialog.0);
        field.on_submit(move |_| {
            if let Some(me) = me.upgrade() {
                let dialog = Dialog(me);
                let ok = dialog.default_index();
                dialog.finish(ok);
            }
        });
        let body = Stack::vertical().spacing(10.0);
        let text: String = text.into();
        if !text.is_empty() {
            body.add(&Message::new(text));
        }
        body.add(&field);
        dialog.set_content(&body);
        *dialog.0.initial_focus.borrow_mut() = Some(Box::new(field.clone()));
        *dialog.0.input.borrow_mut() = Some(field);
        dialog
    }

    /// Show `widget` between the title and the buttons.
    pub fn content(self, widget: &dyn Widget) -> Self {
        self.set_content(widget);
        self
    }

    /// Show text as the content; long text wraps, `\n` starts a new line.
    pub fn text(self, text: impl Into<String>) -> Self {
        self.set_content(&Message::new(text.into()));
        self
    }

    /// Info, warning... : puts an icon beside the title (default none).
    pub fn kind(self, kind: DialogKind) -> Self {
        self.0.kind.set(kind);
        self
    }

    /// How wide the box is (default: as wide as the content).
    pub fn size(self, size: DialogSize) -> Self {
        self.0.size.set(size);
        self
    }

    /// The buttons, left to right (default: just "OK").
    pub fn buttons<S: Into<String>>(self, labels: impl IntoIterator<Item = S>) -> Self {
        self.set_buttons(labels);
        self
    }

    /// The button Enter clicks (default: the last one).
    pub fn default_button(self, index: usize) -> Self {
        self.0.default_button.set(Some(index));
        self.style_buttons();
        self
    }

    /// The button that dismissing the dialog (Escape, close button,
    /// backdrop) reports, instead of `None`.
    pub fn cancel_button(self, index: usize) -> Self {
        self.0.cancel_button.set(Some(index));
        self
    }

    /// Draw this button in red, for actions that are hard to undo.
    pub fn danger_button(self, index: usize) -> Self {
        self.0.danger_button.set(Some(index));
        self.style_buttons();
        self
    }

    /// Where the buttons sit in their row (default `Align::End`, the right).
    pub fn button_align(self, align: Align) -> Self {
        self.0.button_align.set(align);
        self
    }

    /// Whether Escape, the close button and a click on the backdrop may
    /// close it (default true). Off, only its buttons close it.
    pub fn dismissable(self, on: bool) -> Self {
        self.0.dismissable.set(on);
        self
    }

    /// Close it when the dimmed area around the box is clicked (default
    /// false).
    pub fn close_on_backdrop(self, on: bool) -> Self {
        self.0.close_on_backdrop.set(on);
        self
    }

    /// Show an X button in the top-right corner of the box (default false).
    pub fn close_button(self, on: bool) -> Self {
        self.0.close_button.set(on);
        self
    }

    /// Dim the window behind the box (default true). Without it, the
    /// window still cannot be clicked.
    pub fn backdrop(self, on: bool) -> Self {
        self.0.backdrop.set(on);
        self
    }

    /// Give `widget` (somewhere in the content) focus when the dialog opens.
    pub fn initial_focus(self, widget: &dyn Widget) -> Self {
        *self.0.initial_focus.borrow_mut() = Some(widget.clone_box());
        self
    }

    pub fn set_title(&self, title: impl Into<String>) {
        *self.0.title.borrow_mut() = title.into();
    }

    pub fn title(&self) -> String {
        self.0.title.borrow().clone()
    }

    pub fn set_kind(&self, kind: DialogKind) {
        self.0.kind.set(kind);
    }

    pub fn dialog_kind(&self) -> DialogKind {
        self.0.kind.get()
    }

    pub fn set_size(&self, size: DialogSize) {
        self.0.size.set(size);
    }

    pub fn set_content(&self, widget: &dyn Widget) {
        *self.0.content.borrow_mut() = Some(widget.clone_box());
        self.rebuild_children();
    }

    pub fn set_buttons<S: Into<String>>(&self, labels: impl IntoIterator<Item = S>) {
        let buttons: Vec<Button> = labels
            .into_iter()
            .enumerate()
            .map(|(i, label)| {
                let button = Button::new(label);
                let me: Weak<Inner> = Rc::downgrade(&self.0);
                button.on_click(move |_| {
                    if let Some(me) = me.upgrade() {
                        Dialog(me).finish(Some(i));
                    }
                });
                button
            })
            .collect();
        *self.0.buttons.borrow_mut() = buttons;
        self.style_buttons();
        self.rebuild_children();
    }

    /// The button widgets, left to right, e.g. to give one an icon.
    pub fn button_widgets(&self) -> Vec<Button> {
        self.0.buttons.borrow().clone()
    }

    /// The text box of a `prompt` dialog, e.g. to set its text or
    /// placeholder.
    pub fn input(&self) -> Option<TextBox> {
        self.0.input.borrow().clone()
    }

    /// What to do when the dialog closes because a button was clicked
    /// (`Some(index)`) or it was dismissed (`None`, or the cancel button).
    pub fn on_result(&self, f: impl FnMut(&Dialog, Option<usize>) + 'static) {
        *self.0.on_result.borrow_mut() = Some(Box::new(f));
    }

    /// For a `prompt`: what to do when it closes, with the text typed if
    /// the default button (OK) was clicked, or `None` if not. Replaces
    /// `on_result`.
    pub fn on_input(&self, mut f: impl FnMut(Option<String>) + 'static) {
        self.on_result(move |dialog, result| {
            let ok = result.is_some() && result == dialog.default_index();
            f(dialog.input().filter(|_| ok).map(|t| t.text()));
        });
    }

    /// Open the dialog over `window`. Closes any open popup or menu.
    pub fn show(&self, window: &Window) {
        if self.is_open() {
            return;
        }
        window.close_popup();
        *self.0.window.borrow_mut() = window.downgrade();
        self.0.children.set_window(window.downgrade());
        *self.0.prev_focus.borrow_mut() = window.focused();
        window.clear_focus();
        self.0.opened_at.set(Some(crate::ui::animation::now()));
        window.push_layer(self, Layer::Modal);
        let first = self.0.initial_focus.borrow().as_ref().map(|w| w.clone_box());
        if let Some(first) = first {
            window.set_focus(first);
        }
    }

    /// Close the dialog without calling `on_result`.
    pub fn close(&self) {
        let Some(window) = self.0.window.borrow().get() else {
            return;
        };
        if window.close_layer(&self.0.base) {
            window.clear_focus();
            if let Some(prev) = self.0.prev_focus.borrow_mut().take() {
                window.set_focus(prev);
            }
        }
    }

    pub fn is_open(&self) -> bool {
        self.0.window.borrow().get().is_some_and(|w| w.is_popup(&self.0.base))
    }

    /// Close and report `result`.
    fn finish(&self, result: Option<usize>) {
        if !self.is_open() {
            return;
        }
        self.close();
        // Take the handler out while it runs, so it may call `on_result`.
        let Some(mut f) = self.0.on_result.borrow_mut().take() else {
            return;
        };
        f(self, result);
        let mut slot = self.0.on_result.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }

    /// Escape, the close button or the backdrop: close, if allowed.
    fn dismiss(&self) {
        if self.0.dismissable.get() {
            let cancel = self.0.cancel_button.get().filter(|&i| i < self.0.buttons.borrow().len());
            self.finish(cancel);
        }
    }

    fn rebuild_children(&self) {
        self.0.children.clear();
        if let Some(content) = &*self.0.content.borrow() {
            self.0.children.add(content.as_ref());
        }
        for button in self.0.buttons.borrow().iter() {
            self.0.children.add(button);
        }
    }

    /// The default button in the accent color, a danger one in red.
    fn style_buttons(&self) {
        let default = self.default_index();
        let danger = self.0.danger_button.get();
        for (i, b) in self.0.buttons.borrow().iter().enumerate() {
            b.set_variant(match i {
                _ if Some(i) == danger => ButtonVariant::Danger,
                // A single button needs no emphasis.
                _ if Some(i) == default && self.0.buttons.borrow().len() > 1 => ButtonVariant::Primary,
                _ => ButtonVariant::Default,
            });
        }
    }

    fn default_index(&self) -> Option<usize> {
        let len = self.0.buttons.borrow().len();
        match self.0.default_button.get() {
            Some(i) if i < len => Some(i),
            _ => len.checked_sub(1),
        }
    }

    /// The box, inside the window.
    pub fn panel_rect(&self) -> Rect {
        self.0.panel.get()
    }

    /// The close button's rect, if it has one.
    fn close_rect(&self) -> Option<Rect> {
        let p = self.0.panel.get();
        self.0
            .close_button
            .get()
            .then(|| Rect::new(Point::new(p.x + p.w - PAD / 2.0 - CLOSE, p.y + PAD / 2.0), Size::new(CLOSE, CLOSE)))
    }

    /// Lay the box's parts out with its top-left corner at `at`, `inner`
    /// wide at most. Returns the box's size.
    fn layout_box(&self, text: &Text, at: Point, inner: Size) -> Size {
        let t = theme::current();
        let title = self.0.title.borrow();
        let has_icon = self.0.kind.get().look().is_some();
        let icon_w = if has_icon { KIND_ICON + KIND_GAP } else { 0.0 };
        let close_w = if self.0.close_button.get() { CLOSE } else { 0.0 };
        let title_w = text.measure(&title, t.font_size * TITLE_SCALE).w + icon_w + close_w;
        let title_h = if title.is_empty() && !has_icon {
            0.0
        } else {
            let h = text.line_height(t.font_size * TITLE_SCALE);
            if has_icon {
                h.max(KIND_ICON)
            } else {
                h
            }
        };
        self.0.title_height.set(title_h);
        let mut y = at.y + PAD + if title_h > 0.0 { title_h + GAP } else { 0.0 };
        let fixed = self.0.size.get().width(inner.w + 2.0 * PAD).map(|w| (w - 2.0 * PAD).min(inner.w));
        let inner = Size::new(fixed.unwrap_or(inner.w), inner.h);

        // Buttons first: they get the height they need, content the rest.
        let buttons = self.0.buttons.borrow();
        let loose = Constraints::loose(inner);
        let sizes: Vec<Size> = buttons.iter().map(|b| b.layout(text, Point::ZERO, loose)).collect();
        let row_w = sizes.iter().map(|s| s.w).sum::<f32>() + BUTTON_GAP * sizes.len().saturating_sub(1) as f32;
        let row_h = sizes.iter().map(|s| s.h).fold(0.0, f32::max);

        let content_max =
            Size::new(inner.w, (inner.h - (y - at.y) - PAD - if row_h > 0.0 { row_h + GAP } else { 0.0 }).max(0.0));
        let content = match &*self.0.content.borrow() {
            Some(c) if c.is_visible() => {
                let size = c.layout(text, Point::new(at.x + PAD, y), Constraints::loose(content_max));
                y += size.h + GAP;
                size
            }
            _ => Size::default(),
        };

        let inner_w =
            fixed.unwrap_or_else(|| content.w.max(row_w).max(title_w).max(MIN_WIDTH - 2.0 * PAD).min(inner.w));
        let mut x = at.x + PAD + self.0.button_align.get().offset(inner_w, row_w);
        for (button, size) in buttons.iter().zip(&sizes) {
            button.layout(text, Point::new(x, y + (row_h - size.h) / 2.0), Constraints::tight(*size));
            x += size.w + BUTTON_GAP;
        }
        if row_h == 0.0 && content.h > 0.0 {
            y -= GAP;
        }
        Size::new(inner_w + 2.0 * PAD, y + row_h + PAD - at.y)
    }
}

impl Container for Dialog {
    fn children(&self) -> &Children {
        &self.0.children
    }
}

impl Widget for Dialog {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let urgent = matches!(self.0.kind.get(), DialogKind::Warning | DialogKind::Error | DialogKind::Question);
        let mut node = AccessNode::new(if urgent { AccessRole::AlertDialog } else { AccessRole::Dialog })
            .name(self.title())
            .rect(self.0.panel.get())
            .modal(true);
        // What it says is read out as it opens.
        let content = self.0.content.borrow().as_ref().and_then(|c| c.access_node());
        node.description = content.filter(|c| c.role == AccessRole::Label).and_then(|c| c.name);
        self.0.children.for_each(|child| node.push_widget(child));
        if let Some(rect) = self.close_rect() {
            node.push_part(0, AccessNode::new(AccessRole::Button).name("Close").rect(rect).clickable());
        }
        Some(node)
    }

    /// `origin` and `constraints.max` are the window's content area: the
    /// dialog covers all of it, with its box in the middle.
    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let area = Rect::new(origin, constraints.max);
        self.0.base.set_rect(area);
        let inner = Size::new((area.w - 2.0 * MARGIN - 2.0 * PAD).max(0.0), (area.h - 2.0 * MARGIN).max(0.0));
        // Measure, then place in the middle.
        let size = self.layout_box(text, origin, inner);
        let at = Point::new(area.x + ((area.w - size.w) / 2.0).max(0.0), area.y + ((area.h - size.h) / 2.0).max(0.0));
        let size = self.layout_box(text, at, inner);
        self.0.panel.set(Rect::new(at, size));
        constraints.max
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let k = self.0.opened_at.get().map_or(1.0, |at| at.frame_elapsed().as_secs_f32() / FADE_IN.as_secs_f32());
        if k < 1.0 {
            request_frame();
        }
        let k = ease_out(k);
        if self.0.backdrop.get() {
            canvas.fill_rect(self.rect(), Color::rgba(0x000000, (BACKDROP as f32 * k) as u8));
        }

        let mut panel = self.0.panel.get();
        // Drop in slightly as it fades in.
        let shift = 8.0 * (1.0 - k);
        panel.y -= shift;
        canvas.fill_rounded_rect(
            Rect::new(Point::new(panel.x - 2.0, panel.y + 2.0), Size::new(panel.w + 4.0, panel.h + 4.0)),
            t.radius + 2.0,
            Color::rgba(0x000000, 70),
        );
        canvas.fill_rounded_rect(panel, t.radius, t.border);
        canvas.fill_rounded_rect(panel.inset(1.0), t.radius - 1.0, t.surface);
        let title = self.0.title.borrow();
        let title_h = self.0.title_height.get();
        let mut x = panel.x + PAD;
        if let Some((icon, color)) = self.0.kind.get().look() {
            let area =
                Rect::new(Point::new(x, panel.y + PAD + (title_h - KIND_ICON) / 2.0), Size::new(KIND_ICON, KIND_ICON));
            icons::draw(canvas, icon, area, color);
            x += KIND_ICON + KIND_GAP;
        }
        if !title.is_empty() {
            let font = t.font_size * TITLE_SCALE;
            let line_h = canvas.text().line_height(font);
            canvas.with_clip(panel.inset(PAD / 2.0), |c| {
                c.draw_text(&title, Point::new(x, panel.y + PAD + (title_h - line_h) / 2.0), font, t.text);
            });
        }
        if let Some(mut r) = self.close_rect() {
            r.y -= shift;
            if input.mouse.is_some_and(|m| r.contains(m)) {
                canvas.fill_rounded_rect(r, (t.radius - 2.0).max(2.0), t.hover);
            }
            let icon = r.inset((CLOSE - CLOSE_ICON) / 2.0);
            icons::draw(canvas, Icon::Close, icon, t.text_dim);
        }
        canvas.with_clip(self.0.panel.get(), |c| self.0.children.paint(c, input));
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        if let Some(r) = self.close_rect() {
            if r.contains(press) && r.contains(release) {
                let me = self.clone();
                out.push(Box::new(move || me.dismiss()));
                return;
            }
        }
        let panel = self.0.panel.get();
        if self.0.close_on_backdrop.get() && !panel.contains(press) && !panel.contains(release) {
            let me = self.clone();
            out.push(Box::new(move || me.dismiss()));
            return;
        }
        self.0.children.click(press, release, out);
    }

    fn key(&self, key: &Key) -> bool {
        match key {
            Key::Escape => self.dismiss(),
            Key::Enter => {
                if let Some(i) = self.default_index() {
                    self.finish(Some(i));
                }
            }
            _ => return false,
        }
        true
    }

    fn as_container(&self) -> Option<&dyn Container> {
        Some(self)
    }
}

/// A paragraph of text that wraps (at 420 or the room it gets, whichever
/// is less). What `Dialog::text` and `Drawer::text` show.
#[derive(Clone)]
pub(crate) struct Message(Rc<MessageInner>);

pub(crate) struct MessageInner {
    base: WidgetBase,
    text: String,
    lines: RefCell<Vec<String>>,
    line_height: Cell<f32>,
}

impl Message {
    pub(crate) fn new(text: String) -> Self {
        Message(Rc::new(MessageInner {
            base: WidgetBase::default(),
            text,
            lines: RefCell::new(Vec::new()),
            line_height: Cell::new(0.0),
        }))
    }
}

impl Widget for Message {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        Some(AccessNode::new(AccessRole::Label).name(&self.0.text))
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let font = theme::current().font_size;
        let line_h = text.line_height(font);
        let lines = wrap(text, &self.0.text, font, constraints.max.w.clamp(40.0, MESSAGE_W));
        let w = lines.iter().map(|l| text.measure(l, font).w).fold(0.0, f32::max);
        let size = constraints.constrain(Size::new(w, lines.len() as f32 * line_h));
        *self.0.lines.borrow_mut() = lines;
        self.0.line_height.set(line_h);
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, _input: &Input) {
        let t = theme::current();
        let r = self.rect();
        let line_h = self.0.line_height.get();
        for (i, line) in self.0.lines.borrow().iter().enumerate() {
            canvas.draw_text(line, Point::new(r.x, r.y + i as f32 * line_h), t.font_size, t.text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    fn results(dialog: &Dialog) -> Rc<RefCell<Vec<Option<usize>>>> {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let s = seen.clone();
        dialog.on_result(move |_, r| s.borrow_mut().push(r));
        seen
    }

    #[test]
    fn escape_and_enter() {
        let window = Window::new("test");
        let dialog = Dialog::new("Sure?").text("Really?").buttons(["No", "Yes"]);
        let seen = results(&dialog);
        dialog.show(&window);
        assert!(dialog.is_open() && window.has_modal());
        dialog.key(&Key::Escape);
        assert!(!dialog.is_open() && !window.has_modal());

        dialog.show(&window);
        dialog.key(&Key::Enter);
        let dialog = dialog.default_button(0);
        dialog.show(&window);
        dialog.key(&Key::Enter);
        assert_eq!(*seen.borrow(), vec![None, Some(1), Some(0)]);
    }

    #[test]
    fn cancel_button_and_dismissable() {
        let window = Window::new("test");
        let dialog = Dialog::confirm("Quit?", "Unsaved changes will be lost.");
        let seen = results(&dialog);
        dialog.show(&window);
        dialog.key(&Key::Escape);
        assert_eq!(*seen.borrow(), vec![Some(0)]);

        let locked = Dialog::new("Wait").dismissable(false);
        locked.show(&window);
        locked.key(&Key::Escape);
        assert!(locked.is_open());
        locked.key(&Key::Enter);
        assert!(!locked.is_open());
    }

    #[test]
    fn backdrop_and_close_button() {
        let Ok(text) = Text::load_default() else { return };
        let window = Window::new("test");
        let dialog = Dialog::info("Hi", "Hello").close_on_backdrop(true).close_button(true);
        let seen = results(&dialog);
        let click = |at: Point| {
            let mut actions = Vec::new();
            dialog.click(at, at, &mut actions);
            actions.into_iter().for_each(|a| a());
        };
        dialog.show(&window);
        dialog.layout(&text, Point::ZERO, Constraints::loose(Size::new(600.0, 400.0)));
        click(Point::new(2.0, 2.0));
        assert!(!dialog.is_open());

        dialog.show(&window);
        dialog.layout(&text, Point::ZERO, Constraints::loose(Size::new(600.0, 400.0)));
        let x = dialog.close_rect().unwrap();
        assert!(dialog.panel_rect().contains(x.origin()));
        click(Point::new(x.x + x.w / 2.0, x.y + x.h / 2.0));
        assert!(!dialog.is_open());
        assert_eq!(*seen.borrow(), vec![None, None]);
    }

    #[test]
    fn sizes_and_wrapping_text() {
        let Ok(text) = Text::load_default() else { return };
        let window = Window::new("test");
        let long = "word ".repeat(200);
        let area = Constraints::loose(Size::new(1200.0, 800.0));
        let auto = Dialog::new("Auto").text(long.clone());
        auto.show(&window);
        auto.layout(&text, Point::ZERO, area);
        // The text wraps instead of stretching the box across the window.
        assert!(auto.panel_rect().w <= MESSAGE_W + 2.0 * PAD + 0.01);
        auto.close();

        for (size, w) in [(DialogSize::Small, 360.0), (DialogSize::Large, 640.0), (DialogSize::Width(500.0), 500.0)] {
            let d = Dialog::new("Sized").text("short").size(size);
            d.show(&window);
            d.layout(&text, Point::ZERO, area);
            assert!((d.panel_rect().w - w).abs() < 0.01, "{size:?}");
            d.close();
        }
        let full = Dialog::new("Full").size(DialogSize::Full);
        full.show(&window);
        full.layout(&text, Point::ZERO, area);
        assert!((full.panel_rect().w - (1200.0 - 2.0 * MARGIN)).abs() < 0.01);
    }

    #[test]
    fn prompt_reports_the_text() {
        let window = Window::new("test");
        let dialog = Dialog::prompt("Rename", "New name:");
        let got = Rc::new(RefCell::new(Vec::new()));
        let g = got.clone();
        dialog.on_input(move |s| g.borrow_mut().push(s));
        dialog.input().unwrap().set_text("notes.txt");
        dialog.show(&window);
        // The text box has focus.
        assert!(dialog.input().unwrap().has_focus());
        dialog.key(&Key::Enter);
        dialog.show(&window);
        dialog.key(&Key::Escape);
        assert_eq!(*got.borrow(), vec![Some("notes.txt".to_string()), None]);
    }

    #[test]
    fn buttons_report_their_index_and_block_input_below() {
        let Ok(text) = Text::load_default() else { return };
        let window = Window::new("test");
        let below = Button::new("below");
        window.add(&below);
        let dialog = Dialog::new("Pick").buttons(["A", "B", "C"]);
        let seen = results(&dialog);
        dialog.show(&window);
        let area = Size::new(600.0, 400.0);
        dialog.layout(&text, Point::ZERO, Constraints::loose(area));
        let panel = dialog.panel_rect();
        assert!(panel.x > 0.0 && panel.x + panel.w < area.w);
        assert!(panel.y > 0.0 && panel.y + panel.h < area.h);

        // A press anywhere goes to the dialog, never to the content.
        match window.press_target(Point::new(1.0, 1.0)) {
            crate::ui::window::PressTarget::Layer(_, kind) => assert_eq!(kind, Layer::Modal),
            _ => panic!("press should go to the dialog"),
        }
        // Without close_on_backdrop, a click there does nothing.
        let mut actions = Vec::new();
        dialog.click(Point::new(1.0, 1.0), Point::new(1.0, 1.0), &mut actions);
        assert!(actions.is_empty());

        let b = dialog.button_widgets()[1].rect();
        assert!(panel.contains(b.origin()));
        let at = Point::new(b.x + b.w / 2.0, b.y + b.h / 2.0);
        let mut actions = Vec::new();
        dialog.click(at, at, &mut actions);
        actions.into_iter().for_each(|a| a());
        assert_eq!(*seen.borrow(), vec![Some(1)]);
        assert!(!dialog.is_open());
    }

    #[test]
    fn popups_open_above_a_dialog_and_close_alone() {
        let window = Window::new("test");
        let dialog = Dialog::new("With combo");
        let combo = ComboBox::new(["a", "b"]);
        dialog.set_content(&combo);
        dialog.show(&window);
        // The content can find its window, so the combo box can open.
        combo.open();
        assert!(combo.is_open());
        window.close_popup();
        assert!(!combo.is_open());
        assert!(dialog.is_open());
    }
}
