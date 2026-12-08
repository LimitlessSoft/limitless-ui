use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::animation::{ease_out, request_frame};
use crate::ui::container::{Children, Container};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Key, Widget, WidgetBase};
use crate::ui::widgets::{Button, Label};
use crate::ui::window::{Layer, Window, WindowRef};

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

type ResultFn = Box<dyn FnMut(&Dialog, Option<usize>)>;

/// A modal dialog: a box with a title, your content and a row of buttons,
/// over a dimmed window. Nothing behind it can be clicked while it is open.
///
/// ```ignore
/// let dialog = Dialog::new("Delete file?")
///     .text("This cannot be undone.")
///     .buttons(["Cancel", "Delete"]);
/// dialog.on_result(|_, result| {
///     if result == Some(1) {
///         delete_file();
///     }
/// });
/// dialog.show(&window);
/// ```
///
/// `on_result` gets the index of the button clicked, or `None` if the
/// dialog was dismissed with Escape. Enter clicks the default button (the
/// last one, unless set with `default_button`) when no widget in the
/// dialog has focus. Either way the dialog closes first.
///
/// Cloning gives another handle to the same dialog, not a copy.
#[derive(Clone)]
pub struct Dialog(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    /// The content (if any) first, then the buttons.
    children: Children,
    title: RefCell<String>,
    content: RefCell<Option<Box<dyn Widget>>>,
    buttons: RefCell<Vec<Button>>,
    default_button: Cell<Option<usize>>,
    on_result: RefCell<Option<ResultFn>>,
    window: RefCell<WindowRef>,
    /// The box itself (the dialog's rect is the whole window).
    panel: Cell<Rect>,
    title_height: Cell<f32>,
    opened_at: Cell<Option<Instant>>,
    /// The widget that had focus before the dialog opened, given back on close.
    prev_focus: RefCell<Option<Box<dyn Widget>>>,
}

impl Dialog {
    /// A dialog with an "OK" button.
    pub fn new(title: impl Into<String>) -> Self {
        let dialog = Dialog(Rc::new(Inner {
            base: WidgetBase::default(),
            children: Children::default(),
            title: RefCell::new(title.into()),
            content: RefCell::new(None),
            buttons: RefCell::new(Vec::new()),
            default_button: Cell::new(None),
            on_result: RefCell::new(None),
            window: RefCell::new(WindowRef::default()),
            panel: Cell::new(Rect::default()),
            title_height: Cell::new(0.0),
            opened_at: Cell::new(None),
            prev_focus: RefCell::new(None),
        }));
        dialog.set_buttons(["OK"]);
        dialog
    }

    /// Show `widget` between the title and the buttons.
    pub fn content(self, widget: &dyn Widget) -> Self {
        self.set_content(widget);
        self
    }

    /// Show a line of text as the content.
    pub fn text(self, text: impl Into<String>) -> Self {
        self.set_content(&Label::new(text));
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
        self
    }

    pub fn set_title(&self, title: impl Into<String>) {
        *self.0.title.borrow_mut() = title.into();
    }

    pub fn title(&self) -> String {
        self.0.title.borrow().clone()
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
        self.rebuild_children();
    }

    /// The button widgets, left to right, e.g. to give one an icon.
    pub fn button_widgets(&self) -> Vec<Button> {
        self.0.buttons.borrow().clone()
    }

    /// What to do when the dialog closes because a button was clicked
    /// (`Some(index)`) or Escape was pressed (`None`).
    pub fn on_result(&self, f: impl FnMut(&Dialog, Option<usize>) + 'static) {
        *self.0.on_result.borrow_mut() = Some(Box::new(f));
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
        self.0.opened_at.set(Some(Instant::now()));
        window.push_layer(self, Layer::Modal);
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
        self.0
            .window
            .borrow()
            .get()
            .is_some_and(|w| w.is_popup(&self.0.base))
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

    fn rebuild_children(&self) {
        self.0.children.clear();
        if let Some(content) = &*self.0.content.borrow() {
            self.0.children.add(content.as_ref());
        }
        for button in self.0.buttons.borrow().iter() {
            self.0.children.add(button);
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

    /// Lay the box's parts out with its top-left corner at `at`, `inner`
    /// wide at most. Returns the box's size.
    fn layout_box(&self, text: &Text, at: Point, inner: Size) -> Size {
        let t = theme::current();
        let title = self.0.title.borrow();
        let title_size = text.measure(&title, t.font_size * TITLE_SCALE);
        let title_h = if title.is_empty() {
            0.0
        } else {
            text.line_height(t.font_size * TITLE_SCALE)
        };
        self.0.title_height.set(title_h);
        let mut y = at.y + PAD + if title_h > 0.0 { title_h + GAP } else { 0.0 };

        // Buttons first: they get the height they need, content the rest.
        let buttons = self.0.buttons.borrow();
        let loose = Constraints::loose(inner);
        let sizes: Vec<Size> = buttons
            .iter()
            .map(|b| b.layout(text, Point::ZERO, loose))
            .collect();
        let row_w = sizes.iter().map(|s| s.w).sum::<f32>()
            + BUTTON_GAP * sizes.len().saturating_sub(1) as f32;
        let row_h = sizes.iter().map(|s| s.h).fold(0.0, f32::max);

        let content_max = Size::new(
            inner.w,
            (inner.h - (y - at.y) - PAD - if row_h > 0.0 { row_h + GAP } else { 0.0 }).max(0.0),
        );
        let content = match &*self.0.content.borrow() {
            Some(c) if c.is_visible() => {
                let size = c.layout(text, Point::new(at.x + PAD, y), Constraints::loose(content_max));
                y += size.h + GAP;
                size
            }
            _ => Size::default(),
        };

        let inner_w = content.w.max(row_w).max(title_size.w).max(MIN_WIDTH - 2.0 * PAD).min(inner.w);
        let mut x = at.x + PAD + inner_w - row_w;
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

    /// `origin` and `constraints.max` are the window's content area: the
    /// dialog covers all of it, with its box in the middle.
    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let area = Rect::new(origin, constraints.max);
        self.0.base.set_rect(area);
        let inner = Size::new(
            (area.w - 2.0 * MARGIN - 2.0 * PAD).max(0.0),
            (area.h - 2.0 * MARGIN).max(0.0),
        );
        // Measure, then place in the middle.
        let size = self.layout_box(text, origin, inner);
        let at = Point::new(
            area.x + ((area.w - size.w) / 2.0).max(0.0),
            area.y + ((area.h - size.h) / 2.0).max(0.0),
        );
        let size = self.layout_box(text, at, inner);
        self.0.panel.set(Rect::new(at, size));
        constraints.max
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let k = self
            .0
            .opened_at
            .get()
            .map_or(1.0, |at| at.elapsed().as_secs_f32() / FADE_IN.as_secs_f32());
        if k < 1.0 {
            request_frame();
        }
        let k = ease_out(k);
        canvas.fill_rect(self.rect(), Color::rgba(0x000000, (BACKDROP as f32 * k) as u8));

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
        if !title.is_empty() {
            canvas.with_clip(panel.inset(PAD / 2.0), |c| {
                c.draw_text(
                    &title,
                    Point::new(panel.x + PAD, panel.y + PAD),
                    t.font_size * TITLE_SCALE,
                    t.text,
                );
            });
        }
        canvas.with_clip(self.0.panel.get(), |c| self.0.children.paint(c, input));
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        self.0.children.click(press, release, out);
    }

    fn key(&self, key: &Key) -> bool {
        match key {
            Key::Escape => self.finish(None),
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
