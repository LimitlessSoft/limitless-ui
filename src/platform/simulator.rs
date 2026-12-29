//! An app's window on a simulated device, drawn inside another window: what
//! `limitless-device-preview` (packages/device-preview) is built on. Input
//! goes through the same `View` as on a real device. Not a stable API.
//!
//! Positions are those of the window the device is drawn in.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

use winit::event::TouchPhase;
use winit::window::CursorIcon;

use crate::base::geometry::{Point, Rect, Size};
use crate::platform::view::{After, Host, Insets, View};
use crate::render::canvas::Canvas;
use crate::ui::chrome::{Decorations, Edge};
use crate::ui::widget::{on_drag_release, Cursor, DragFn, Key, TextKind, Widget};
use crate::ui::window::{take_queued_by, Window};
use crate::ui::{animation, scale, theme, timer};

thread_local! {
    /// The simulators there are.
    static SIMULATORS: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
    /// The number the last one got.
    static LAST: Cell<u64> = const { Cell::new(0) };
    static RUNNING: Cell<Owner> = const { Cell::new(Owner(None)) };
}

/// Whether an app is being simulated. Then the UI scale, and windows passed
/// to `show`, are for the device instead of the desktop.
pub(crate) fn active() -> bool {
    SIMULATORS.with(|s| !s.borrow().is_empty())
}

/// Which simulated app code belongs to, if any: several may run at once,
/// and each one's timers and windows are its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Owner(Option<u64>);

/// Whose code is running now.
pub(crate) fn owner() -> Owner {
    RUNNING.with(Cell::get)
}

impl Owner {
    /// Its app was simulated and no longer is.
    pub(crate) fn is_gone(self) -> bool {
        self.0.is_some_and(|id| !SIMULATORS.with(|s| s.borrow().contains(&id)))
    }

    /// What runs until the result is dropped is this owner's.
    pub(crate) fn enter(self) -> Entered {
        Entered(RUNNING.with(|r| r.replace(self)))
    }
}

#[must_use]
pub(crate) struct Entered(Owner);

impl Drop for Entered {
    fn drop(&mut self) {
        RUNNING.with(|r| r.set(self.0));
    }
}

/// The screen of a simulated device, and where it is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Screen {
    pub rect: Rect,
    /// How large one of the device's logical pixels is drawn.
    pub zoom: f32,
    /// What the system covers of each edge, in the device's logical pixels.
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    /// What the on-screen keyboard covers, from the bottom edge up.
    pub keyboard: f32,
    /// The pointer acts as a finger, not as a mouse.
    pub touch: bool,
}

/// See the module's documentation. Cloning gives another handle to the same
/// simulated app.
#[doc(hidden)]
#[derive(Clone)]
pub struct Simulator(Rc<Inner>);

struct Inner {
    id: u64,
    view: RefCell<View>,
    screen: Cell<Screen>,
    /// The main window closed: the app ended.
    closed: Cell<bool>,
    /// The frame the app was last laid out for.
    frame: Cell<Option<u64>>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        // Not there anymore if the thread is ending.
        let _ = SIMULATORS.try_with(|s| s.borrow_mut().retain(|id| *id != self.id));
    }
}

/// The device as a `Host`. It has no title bar or edges.
impl Host for Screen {
    fn scale(&self) -> f32 {
        (self.zoom * scale::scale()).max(0.01)
    }

    fn logical_size(&self) -> Size {
        let s = Host::scale(self);
        Size::new(self.rect.w / s, self.rect.h / s)
    }

    fn request_redraw(&self) {
        animation::request_frame();
    }

    /// The window the device is in asks for the pointer shape itself.
    fn set_cursor(&self, _cursor: CursorIcon) {}

    fn decorations(&self, _window: &Window) -> Decorations {
        Decorations::System
    }

    fn is_maximized(&self) -> bool {
        true
    }

    fn toggle_maximized(&self) {}
    fn minimize(&self) {}
    fn drag_window(&self) {}
    fn drag_edge(&self, _edge: Edge) {}
}

impl Simulator {
    /// Runs the app whose main window `build` makes, until the last handle
    /// is dropped. That also ends the app's timers.
    pub fn new(build: impl FnOnce() -> Window) -> Self {
        let id = LAST.with(|last| {
            last.set(last.get() + 1);
            last.get()
        });
        SIMULATORS.with(|s| s.borrow_mut().push(id));
        let main = {
            let _running = Owner(Some(id)).enter();
            build()
        };
        Simulator(Rc::new(Inner {
            id,
            view: RefCell::new(View::new(main)),
            screen: Cell::new(Screen { zoom: 1.0, ..Screen::default() }),
            closed: Cell::new(false),
            frame: Cell::new(None),
        }))
    }

    /// Call before running any of the app's code.
    fn enter(&self) -> Entered {
        Owner(Some(self.0.id)).enter()
    }

    /// Whether the app closed its main window, which ends it.
    pub fn has_closed(&self) -> bool {
        self.0.closed.get()
    }

    /// The title of the page showing.
    pub fn title(&self) -> String {
        self.0.view.borrow().window.title().to_string()
    }

    /// Lay the app out on `screen`, once per frame, and draw it there.
    pub fn paint(&self, canvas: &mut Canvas, screen: Screen) {
        let _running = self.enter();
        let frame = Some(animation::frames_drawn());
        let old = self.0.screen.replace(screen);
        if self.0.frame.replace(frame) != frame || old != screen {
            self.settle(After::Handlers); // timers may have run too
            let mut view = self.0.view.borrow_mut();
            if (old.rect, old.touch) != (screen.rect, screen.touch) {
                view.forget_pointer(&screen);
                view.show_field = true;
            }
            view.step_fling();
            let s = Host::scale(&screen);
            let r = screen.rect;
            let content = Rect::new(Point::new(r.x / s, r.y / s), Size::new(r.w / s, r.h / s));
            // `Insets` are in the pixels `s` scales to.
            let insets = Insets {
                left: screen.left * screen.zoom,
                top: screen.top * screen.zoom,
                right: screen.right * screen.zoom,
                bottom: screen.bottom * screen.zoom,
                keyboard: screen.keyboard * screen.zoom,
            };
            view.lay_out(canvas.text(), content, insets, s);
        }
        let view = self.0.view.borrow();
        canvas.with_clip(screen.rect, |c| {
            c.clear(theme::current().background);
            c.with_scale(Host::scale(&screen), |c| view.paint(c));
        });
    }

    /// The button went down at `at`: returns what follows it until it is
    /// let go. Call from `Widget::drag_start`.
    pub fn drag_start(&self, at: Point) -> DragFn {
        let _running = self.enter();
        let screen = self.0.screen.get();
        if screen.touch {
            self.touch(TouchPhase::Started, at);
            // Held still for long enough, it counts as a long press.
            let due = self.0.view.borrow().hold_due();
            if let Some(due) = due {
                let sim = Rc::downgrade(&self.0);
                timer::after(due.saturating_duration_since(Instant::now()), move || {
                    let Some(sim) = sim.upgrade().map(Simulator) else { return };
                    let _running = sim.enter();
                    let after = sim.0.view.borrow_mut().hold(&sim.0.screen.get(), Instant::now());
                    sim.settle(after);
                });
            }
        } else {
            let mut view = self.0.view.borrow_mut();
            view.pointer_moved(&screen, (at.x, at.y));
            view.press(&screen);
        }
        let last = Rc::new(Cell::new(at));
        let (sim, end) = (self.clone(), last.clone());
        on_drag_release(move |_| {
            if screen.touch {
                sim.touch(TouchPhase::Ended, end.get());
            } else {
                let _running = sim.enter();
                let after = sim.0.view.borrow_mut().release(&screen);
                sim.settle(after);
            }
            false
        });
        let sim = self.clone();
        Box::new(move |at| {
            last.set(at);
            if screen.touch {
                sim.touch(TouchPhase::Moved, at);
            } else {
                let _running = sim.enter();
                sim.0.view.borrow_mut().pointer_moved(&screen, (at.x, at.y));
            }
        })
    }

    /// The mouse is over the device at `at`, or not over it. A finger
    /// doesn't hover.
    pub fn hover(&self, at: Option<Point>) {
        let _running = self.enter();
        let screen = self.0.screen.get();
        let mut view = self.0.view.borrow_mut();
        if screen.touch || view.drag.is_some() {
            return;
        }
        let s = Host::scale(&screen);
        let inside = at.map(|p| Point::new(p.x / s, p.y / s));
        if inside != view.input.mouse {
            match at {
                Some(at) => view.pointer_moved(&screen, (at.x, at.y)),
                None => view.pointer_left(&screen),
            }
        }
    }

    /// The pointer shape wanted at `at`.
    pub fn cursor_at(&self, at: Point) -> Option<Cursor> {
        let _running = self.enter();
        let screen = self.0.screen.get();
        let s = Host::scale(&screen);
        let view = self.0.view.borrow();
        (!screen.touch).then(|| view.window.cursor_at(Point::new(at.x / s, at.y / s)))?
    }

    /// The wheel turned by `delta` over `at`.
    pub fn scroll(&self, at: Point, delta: f32) -> bool {
        let _running = self.enter();
        let s = Host::scale(&self.0.screen.get());
        let view = self.0.view.borrow();
        view.window.hide_tooltip();
        view.window.scroll(Point::new(at.x / s, at.y / s), delta / s)
    }

    /// Let a right-click on `widget`, which shows the device, open the
    /// context menu of what is there in the app, after running `first`.
    pub fn take_right_clicks(&self, widget: &dyn Widget, first: impl Fn() + 'static) {
        let sim = Rc::downgrade(&self.0);
        widget.base().set_context(Some(Rc::new(move |_, at| {
            let Some(sim) = sim.upgrade().map(Simulator) else { return };
            first();
            let _running = sim.enter();
            let screen = sim.0.screen.get();
            let opened = {
                let mut view = sim.0.view.borrow_mut();
                view.pointer_moved(&screen, (at.x, at.y));
                let opened = view.context_menu(&screen);
                if screen.touch {
                    view.pointer_left(&screen);
                }
                opened
            };
            sim.settle(if opened { After::Handlers } else { After::Nothing });
        })));
    }

    /// A key press, or a key of the on-screen keyboard.
    pub fn key(&self, key: &Key) {
        let _running = self.enter();
        let window = self.0.view.borrow().window.clone();
        window.hide_tooltip();
        window.dispatch_key(key);
        self.0.view.borrow_mut().show_field = true; // the caret moved
        self.settle(After::Handlers);
    }

    /// The Back button. Returns false on the first page, where it leaves
    /// the app.
    pub fn back(&self) -> bool {
        let _running = self.enter();
        let handled = self.0.view.borrow_mut().back();
        self.settle(After::Handlers);
        handled
    }

    /// What is typed into the focused widget, if anything, and a number
    /// that differs from widget to widget.
    pub fn typing(&self) -> Option<(usize, TextKind)> {
        let widget = self.0.view.borrow().window.typing_in()?;
        let kind = widget.text_input()?.kind;
        Some((widget.base() as *const _ as usize, kind))
    }

    /// Whether a finger tapped the app since the last call.
    pub fn take_tapped(&self) -> bool {
        self.0.view.borrow_mut().take_tapped()
    }

    fn touch(&self, phase: TouchPhase, at: Point) {
        let _running = self.enter();
        let after = self.0.view.borrow_mut().touch(&self.0.screen.get(), 0, phase, (at.x, at.y));
        self.settle(after);
    }

    /// Open and close pages as handlers asked for.
    fn settle(&self, after: After) {
        if after == After::Nothing {
            return;
        }
        let screen = self.0.screen.get();
        let mut view = self.0.view.borrow_mut();
        for window in take_queued_by(owner()) {
            view.push_page(&screen, window);
        }
        if view.close_pages(&screen) {
            self.0.closed.set(true);
        }
        view.sync_scale(&screen);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    use crate::render::text::Text;
    use crate::ui::container::Container;
    use crate::ui::widget::{take_drag_release, Sizing};
    use crate::ui::widgets::{Button, Menu, MenuItem, ScrollView, Stack, TextBox};

    /// 200 x 400 logical pixels, drawn at half size, away from the corner.
    const PHONE: Screen = Screen {
        rect: Rect { x: 50.0, y: 30.0, w: 100.0, h: 200.0 },
        zoom: 0.5,
        left: 0.0,
        top: 20.0,
        right: 0.0,
        bottom: 10.0,
        keyboard: 0.0,
        touch: true,
    };

    fn draw(sim: &Simulator, screen: Screen) -> Vec<u32> {
        let text = Text::from_bytes(include_bytes!("../../tests/fonts/DejaVuSans.ttf").to_vec()).unwrap();
        let mut pixels = vec![0u32; 200 * 260];
        animation::begin_frame(Instant::now());
        sim.paint(&mut Canvas::new(&mut pixels, 200, 260, 1.0, &text), screen);
        animation::end_frame();
        pixels
    }

    /// Go down at the first point, over the others, and let go.
    fn drag(sim: &Simulator, points: &[(f32, f32)]) {
        let mut follow = sim.drag_start(Point::new(points[0].0, points[0].1));
        for (x, y) in &points[1..] {
            follow(Point::new(*x, *y));
        }
        drop(follow);
        let release = take_drag_release().expect("hears the release");
        assert!(!release(None), "not a click on the device itself");
    }

    #[test]
    fn draws_only_on_its_screen_and_taps_what_is_there() {
        let clicks = Rc::new(Cell::new(0));
        for touch in [true, false] {
            let window = Window::new("app");
            let button = Button::new("Tap");
            let n = clicks.clone();
            button.on_click(move |_| n.set(n.get() + 1));
            window.add(&button);
            let sim = Simulator::new(|| window);
            let screen = Screen { touch, ..PHONE };
            let pixels = draw(&sim, screen);
            for (i, p) in pixels.iter().enumerate() {
                let inside = (50..150).contains(&(i % 200)) && (30..230).contains(&(i / 200));
                assert_eq!(*p != 0, inside, "at {}, {}", i % 200, i / 200);
            }
            // At the screen's top left, below the status bar.
            assert_eq!((button.rect().x, button.rect().y), (100.0, 80.0));
            drag(&sim, &[(55.0, 45.0)]);
            drag(&sim, &[(120.0, 200.0)]);
            assert_eq!(sim.take_tapped(), touch);
        }
        assert_eq!(clicks.get(), 2);
        assert!(!active(), "gone with the simulators");
    }

    #[test]
    fn swipes_scroll_and_do_not_click() {
        let list = Stack::vertical();
        for _ in 0..30 {
            let button = Button::new("row");
            button.on_click(|_| panic!("swiped, not tapped"));
            list.add(&button);
        }
        let view = ScrollView::new(&list);
        let window = Window::new("app");
        window.add(&view);
        let sim = Simulator::new(|| window);
        draw(&sim, PHONE);
        drag(&sim, &[(80.0, 150.0), (80.0, 140.0), (80.0, 120.0)]);
        // Twice as far as the pointer went, as it is drawn at half size.
        assert_eq!(view.offset().y, 60.0);
    }

    #[test]
    fn windows_open_as_pages_and_close_with_back() {
        let main = Window::new("main");
        let button = Button::new("Open");
        button.on_click(|_| crate::ui::window::show(Window::new("second")));
        main.add(&button);
        let sim = Simulator::new(|| main.clone());
        draw(&sim, PHONE);
        drag(&sim, &[(55.0, 45.0)]);
        assert_eq!(sim.title(), "second");
        assert!(sim.back());
        assert_eq!(sim.title(), "main");
        assert!(!sim.back(), "leaves the app");
        assert!(!sim.has_closed());
        // From anywhere, noticed with the next frame.
        main.close();
        draw(&sim, PHONE);
        assert!(sim.has_closed());
    }

    #[test]
    fn the_keyboard_covers_the_bottom_and_types() {
        let page = Stack::vertical();
        let (field, rest) = (TextBox::new(), Stack::vertical().height(Sizing::Fill));
        page.add(&field);
        page.add(&rest);
        let window = Window::new("app");
        window.add(&page);
        let sim = Simulator::new(|| window);
        draw(&sim, PHONE);
        assert_eq!(sim.typing(), None);
        drag(&sim, &[(60.0, 45.0)]);
        assert_eq!(sim.typing().map(|(_, kind)| kind), Some(TextKind::Line));
        draw(&sim, Screen { keyboard: 200.0, ..PHONE });
        let end = |w: &dyn Widget| w.rect().y + w.rect().h;
        assert!(end(&rest) <= 60.0 + 200.0, "{:?}", rest.rect());
        sim.key(&Key::Text("hi".into()));
        assert_eq!(field.text(), "hi");
    }

    #[test]
    fn the_ui_scale_is_the_devices() {
        let window = Window::new("app");
        let page = Stack::vertical().width(Sizing::Fill);
        window.add(&page);
        let sim = Simulator::new(|| window);
        scale::set_scale(2.0);
        draw(&sim, PHONE);
        scale::set_scale(1.0);
        assert_eq!((page.rect().x, page.rect().w), (50.0, 100.0));
    }

    #[test]
    fn right_clicks_open_the_apps_menu() {
        let window = Window::new("app");
        let button = Button::new("Menu");
        Menu::new().item(MenuItem::new("One")).attach(&button);
        window.add(&button);
        let sim = Simulator::new(|| window.clone());
        let device = Stack::vertical();
        sim.take_right_clicks(&device, || {});
        draw(&sim, PHONE);
        let open = device.base().context().expect("listens for right-clicks");
        open(&Window::new("preview"), Point::new(55.0, 45.0));
        assert!(window.top_layer().is_some());
        assert!(sim.back(), "closes the menu");
        assert!(window.top_layer().is_none());
    }

    #[test]
    fn timers_and_windows_stay_with_their_app() {
        let ticks = Rc::new(Cell::new(0));
        let build = |name: &'static str| {
            let ticks = ticks.clone();
            move || {
                timer::every(Duration::from_millis(10), move || {
                    ticks.set(ticks.get() + 1);
                    crate::ui::window::show(Window::new(name));
                });
                Window::new("main")
            }
        };
        let (a, b) = (Simulator::new(build("from a")), Simulator::new(build("from b")));
        let start = Instant::now();
        timer::run_due(start + Duration::from_millis(15));
        // Not in the order they were made.
        draw(&b, PHONE);
        draw(&a, PHONE);
        assert_eq!((a.title(), b.title()), ("from a".into(), "from b".into()));
        assert_eq!(ticks.get(), 2);
        // One app ends: its timer does too.
        drop(b);
        assert!(active());
        timer::run_due(start + Duration::from_millis(200));
        assert_eq!(ticks.get(), 3);
        assert_eq!(Rc::strong_count(&ticks), 2, "let go of");
        assert_eq!(owner(), Owner(None));
    }

    #[test]
    fn two_fingers_zoom_and_do_not_click() {
        let button = Button::new("Tap");
        button.on_click(|_| panic!("pinched, not tapped"));
        let window = Window::new("app");
        window.add(&button);
        let sim = Simulator::new(|| window);
        draw(&sim, PHONE);
        let finger = |id, phase, y| {
            let after = sim.0.view.borrow_mut().touch(&PHONE, id, phase, (55.0, y));
            sim.settle(after);
        };
        finger(1, TouchPhase::Started, 45.0);
        finger(2, TouchPhase::Started, 145.0);
        assert!(sim.0.view.borrow().hold_due().is_none(), "no menu either");
        finger(2, TouchPhase::Moved, 155.0);
        finger(2, TouchPhase::Moved, 210.0);
        assert_eq!(scale::scale(), 1.5);
        finger(1, TouchPhase::Ended, 45.0);
        // The one that is left does nothing.
        finger(2, TouchPhase::Moved, 45.0);
        finger(2, TouchPhase::Ended, 45.0);
        assert_eq!(scale::scale(), 1.5);
        assert!(!sim.take_tapped());
        scale::set_scale(1.0);
    }
}
