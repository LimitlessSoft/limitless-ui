use std::cell::{Cell, RefCell};
use std::rc::Rc;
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
use crate::ui::widget::{Action, Constraints, Input, Key, Widget, WidgetBase};
use crate::ui::window::{Layer, Window, WindowRef};

use super::dialog::Message;

/// Space inside the drawer's edges.
const PAD: f32 = 20.0;
/// Space between the title and the content.
const GAP: f32 = 16.0;
/// Title size relative to the theme's font size.
const TITLE_SCALE: f32 = 1.2;
/// How dark the backdrop gets (alpha).
const BACKDROP: u8 = 120;
const SLIDE_IN: Duration = Duration::from_millis(180);
/// Size of the close (X) button and the icon in it.
const CLOSE: f32 = 24.0;
const CLOSE_ICON: f32 = 12.0;
/// Default width (or height, from the top or bottom).
const DEFAULT_SIZE: f32 = 320.0;

/// The window edge a `Drawer` slides in from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DrawerSide {
    Left,
    #[default]
    Right,
    Top,
    Bottom,
}

type CloseFn = Box<dyn FnMut()>;

/// A panel that slides in from an edge of the window over a dimmed
/// backdrop (a "side sheet"): settings, details, filters, navigation.
///
/// ```ignore
/// let drawer = Drawer::new("Filters").side(DrawerSide::Right).size(300.0).content(&filters);
/// drawer.on_close(|| apply_filters());
/// button.on_click(move |b| drawer.show(&b.window()));
/// ```
///
/// Like a dialog, nothing behind it can be clicked while it is open, and
/// Tab stays inside it. Escape, its close (X) button or a click on the
/// backdrop closes it (each can be turned off).
///
/// Cloning gives another handle to the same drawer, not a copy.
#[derive(Clone)]
pub struct Drawer(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    children: Children,
    title: RefCell<String>,
    content: RefCell<Option<Box<dyn Widget>>>,
    side: Cell<DrawerSide>,
    size: Cell<f32>,
    close_on_backdrop: Cell<bool>,
    close_button: Cell<bool>,
    dismissable: Cell<bool>,
    on_close: RefCell<Option<CloseFn>>,
    window: RefCell<WindowRef>,
    /// The sliding panel (the drawer's rect is the whole window).
    panel: Cell<Rect>,
    title_height: Cell<f32>,
    opened_at: Cell<Option<Instant>>,
    prev_focus: RefCell<Option<Box<dyn Widget>>>,
}

impl Drawer {
    pub fn new(title: impl Into<String>) -> Self {
        Drawer(Rc::new(Inner {
            base: WidgetBase::default(),
            children: Children::default(),
            title: RefCell::new(title.into()),
            content: RefCell::new(None),
            side: Cell::new(DrawerSide::Right),
            size: Cell::new(DEFAULT_SIZE),
            close_on_backdrop: Cell::new(true),
            close_button: Cell::new(true),
            dismissable: Cell::new(true),
            on_close: RefCell::new(None),
            window: RefCell::new(WindowRef::default()),
            panel: Cell::new(Rect::default()),
            title_height: Cell::new(0.0),
            opened_at: Cell::new(None),
            prev_focus: RefCell::new(None),
        }))
    }

    /// Show `widget` below the title.
    pub fn content(self, widget: &dyn Widget) -> Self {
        self.set_content(widget);
        self
    }

    /// Show text as the content; long text wraps.
    pub fn text(self, text: impl Into<String>) -> Self {
        self.set_content(&Message::new(text.into()));
        self
    }

    /// The edge it slides in from (default the right).
    pub fn side(self, side: DrawerSide) -> Self {
        self.0.side.set(side);
        self
    }

    /// Its width, or height from the top or bottom (default 320; never
    /// more than the window).
    pub fn size(self, size: f32) -> Self {
        self.0.size.set(size.max(0.0));
        self
    }

    /// Close it when the backdrop is clicked (default true).
    pub fn close_on_backdrop(self, on: bool) -> Self {
        self.0.close_on_backdrop.set(on);
        self
    }

    /// Show an X button in its top-right corner (default true).
    pub fn close_button(self, on: bool) -> Self {
        self.0.close_button.set(on);
        self
    }

    /// Whether Escape closes it (default true).
    pub fn dismissable(self, on: bool) -> Self {
        self.0.dismissable.set(on);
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
        self.0.children.clear();
        self.0.children.add(widget);
    }

    /// What to do after it closes, however it was closed.
    pub fn on_close(&self, f: impl FnMut() + 'static) {
        *self.0.on_close.borrow_mut() = Some(Box::new(f));
    }

    /// Slide it in over `window`. Closes any open popup or menu.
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
    }

    /// Close it and call `on_close`.
    pub fn close(&self) {
        let Some(window) = self.0.window.borrow().get() else {
            return;
        };
        if !window.close_layer(&self.0.base) {
            return;
        }
        window.clear_focus();
        if let Some(prev) = self.0.prev_focus.borrow_mut().take() {
            window.set_focus(prev);
        }
        let f = self.0.on_close.borrow_mut().take();
        if let Some(mut f) = f {
            f();
            let mut slot = self.0.on_close.borrow_mut();
            if slot.is_none() {
                *slot = Some(f);
            }
        }
    }

    pub fn is_open(&self) -> bool {
        self.0.window.borrow().get().is_some_and(|w| w.is_popup(&self.0.base))
    }

    /// The sliding panel, inside the window.
    pub fn panel_rect(&self) -> Rect {
        self.0.panel.get()
    }

    /// How far it has slid in, 0..=1 (eased).
    fn progress(&self) -> f32 {
        let k = self.0.opened_at.get().map_or(1.0, |at| at.frame_elapsed().as_secs_f32() / SLIDE_IN.as_secs_f32());
        if k < 1.0 {
            request_frame();
        }
        ease_out(k.min(1.0))
    }

    /// The panel moved by the slide: off-screen at 0, in place at 1.
    fn slid(&self, k: f32) -> Rect {
        let mut p = self.0.panel.get();
        let off = 1.0 - k;
        match self.0.side.get() {
            DrawerSide::Left => p.x -= p.w * off,
            DrawerSide::Right => p.x += p.w * off,
            DrawerSide::Top => p.y -= p.h * off,
            DrawerSide::Bottom => p.y += p.h * off,
        }
        p
    }

    fn close_rect(&self) -> Option<Rect> {
        let p = self.0.panel.get();
        self.0
            .close_button
            .get()
            .then(|| Rect::new(Point::new(p.x + p.w - PAD / 2.0 - CLOSE, p.y + PAD / 2.0), Size::new(CLOSE, CLOSE)))
    }
}

impl Container for Drawer {
    fn children(&self) -> &Children {
        &self.0.children
    }
}

impl Widget for Drawer {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let mut node = AccessNode::new(AccessRole::Dialog)
            .name(self.0.title.borrow().clone())
            .rect(self.0.panel.get())
            .modal(true);
        self.0.children.for_each(|child| node.push_widget(child));
        if let Some(rect) = self.close_rect() {
            node.push_part(0, AccessNode::new(AccessRole::Button).name("Close").rect(rect).clickable());
        }
        Some(node)
    }

    /// `origin` and `constraints.max` are the window's content area: the
    /// drawer covers all of it, its panel along one edge.
    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let area = Rect::new(origin, constraints.max);
        self.0.base.set_rect(area);
        let size = self.0.size.get();
        let panel = match self.0.side.get() {
            DrawerSide::Left => Rect::new(origin, Size::new(size.min(area.w), area.h)),
            DrawerSide::Right => {
                let w = size.min(area.w);
                Rect::new(Point::new(area.x + area.w - w, area.y), Size::new(w, area.h))
            }
            DrawerSide::Top => Rect::new(origin, Size::new(area.w, size.min(area.h))),
            DrawerSide::Bottom => {
                let h = size.min(area.h);
                Rect::new(Point::new(area.x, area.y + area.h - h), Size::new(area.w, h))
            }
        };
        self.0.panel.set(panel);
        let t = theme::current();
        let title = self.0.title.borrow();
        let title_h = if title.is_empty() && !self.0.close_button.get() {
            0.0
        } else {
            text.line_height(t.font_size * TITLE_SCALE).max(CLOSE - PAD / 2.0)
        };
        self.0.title_height.set(title_h);
        let top = panel.y + PAD + if title_h > 0.0 { title_h + GAP } else { 0.0 };
        if let Some(content) = &*self.0.content.borrow() {
            let room = Size::new((panel.w - 2.0 * PAD).max(0.0), (panel.y + panel.h - PAD - top).max(0.0));
            content.layout(text, Point::new(panel.x + PAD, top), Constraints::loose(room));
        }
        constraints.max
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let k = self.progress();
        canvas.fill_rect(self.rect(), Color::rgba(0x000000, (BACKDROP as f32 * k) as u8));
        let panel = self.slid(k);
        let (dx, dy) = (panel.x - self.0.panel.get().x, panel.y - self.0.panel.get().y);
        canvas.fill_rect(panel, t.border);
        // A 1px edge on the side facing the window.
        let inner = match self.0.side.get() {
            DrawerSide::Left => Rect::new(panel.origin(), Size::new(panel.w - 1.0, panel.h)),
            DrawerSide::Right => Rect::new(Point::new(panel.x + 1.0, panel.y), Size::new(panel.w - 1.0, panel.h)),
            DrawerSide::Top => Rect::new(panel.origin(), Size::new(panel.w, panel.h - 1.0)),
            DrawerSide::Bottom => Rect::new(Point::new(panel.x, panel.y + 1.0), Size::new(panel.w, panel.h - 1.0)),
        };
        canvas.fill_rect(inner, t.surface);
        let title = self.0.title.borrow();
        if !title.is_empty() {
            let font = t.font_size * TITLE_SCALE;
            let line_h = canvas.text().line_height(font);
            let y = panel.y + PAD + (self.0.title_height.get() - line_h) / 2.0;
            canvas.with_clip(panel, |c| c.draw_text(&title, Point::new(panel.x + PAD, y), font, t.text));
        }
        if let Some(mut r) = self.close_rect() {
            r.x += dx;
            r.y += dy;
            if k >= 1.0 && input.mouse.is_some_and(|m| r.contains(m)) {
                canvas.fill_rounded_rect(r, (t.radius - 2.0).max(2.0), t.hover);
            }
            icons::draw(canvas, Icon::Close, r.inset((CLOSE - CLOSE_ICON) / 2.0), t.text_dim);
        }
        if k >= 1.0 {
            canvas.with_clip(panel, |c| self.0.children.paint(c, input));
        } else {
            // The content was laid out in place: it fades in there, inside
            // the part of the panel already showing.
            let mut quiet = *input;
            quiet.mouse = None;
            canvas.with_clip(panel, |c| {
                c.with_opacity(k, |c| self.0.children.paint(c, &quiet));
            });
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        if let Some(r) = self.close_rect() {
            if r.contains(press) && r.contains(release) {
                let me = self.clone();
                out.push(Box::new(move || me.close()));
                return;
            }
        }
        let panel = self.0.panel.get();
        if !panel.contains(press) && !panel.contains(release) {
            if self.0.close_on_backdrop.get() {
                let me = self.clone();
                out.push(Box::new(move || me.close()));
            }
            return;
        }
        self.0.children.click(press, release, out);
    }

    fn key(&self, key: &Key) -> bool {
        if *key == Key::Escape && self.0.dismissable.get() {
            self.close();
            return true;
        }
        false
    }

    fn as_container(&self) -> Option<&dyn Container> {
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slides_from_each_side_and_closes() {
        let Ok(text) = Text::load_default() else { return };
        let window = Window::new("test");
        let area = Constraints::loose(Size::new(800.0, 600.0));
        let closed = Rc::new(Cell::new(0));
        for (side, check) in [
            (DrawerSide::Left, Rect::new(Point::ZERO, Size::new(250.0, 600.0))),
            (DrawerSide::Right, Rect::new(Point::new(550.0, 0.0), Size::new(250.0, 600.0))),
            (DrawerSide::Top, Rect::new(Point::ZERO, Size::new(800.0, 250.0))),
            (DrawerSide::Bottom, Rect::new(Point::new(0.0, 350.0), Size::new(800.0, 250.0))),
        ] {
            let drawer = Drawer::new("Filters").side(side).size(250.0).text("Pick some.");
            let c = closed.clone();
            drawer.on_close(move || c.set(c.get() + 1));
            drawer.show(&window);
            assert!(window.has_modal());
            drawer.layout(&text, Point::ZERO, area);
            assert_eq!(drawer.panel_rect(), check, "{side:?}");
            drawer.key(&Key::Escape);
            assert!(!drawer.is_open());
        }
        assert_eq!(closed.get(), 4);

        // Backdrop click closes; a click inside the panel does not.
        let drawer = Drawer::new("x");
        drawer.show(&window);
        drawer.layout(&text, Point::ZERO, area);
        let click = |at: Point| {
            let mut actions = Vec::new();
            drawer.click(at, at, &mut actions);
            actions.into_iter().for_each(|a| a());
        };
        let p = drawer.panel_rect();
        click(Point::new(p.x + 50.0, p.y + 200.0));
        assert!(drawer.is_open());
        click(Point::new(10.0, 10.0));
        assert!(!drawer.is_open());
        // The X closes it too.
        drawer.show(&window);
        drawer.layout(&text, Point::ZERO, area);
        let x = drawer.close_rect().unwrap();
        click(Point::new(x.x + 2.0, x.y + 2.0));
        assert!(!drawer.is_open());
    }
}
