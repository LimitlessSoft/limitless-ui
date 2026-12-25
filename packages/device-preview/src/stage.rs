//! The widget that draws a device with the app on it.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use limitless_ui::base::geometry::{Point, Rect, Size};
use limitless_ui::prelude::*;
use limitless_ui::{Screen, Simulator};

use crate::device::{Camera, Device};
use crate::keyboard::{Cap, Keys};

const FRAME: Color = Color::rgb(0x0B0C0E);
const FRAME_EDGE: Color = Color::rgb(0x4A4D55);
/// Space kept around the device.
const MARGIN: f32 = 16.0;
/// The height of the name over the device.
const NAME: f32 = 22.0;
/// Small devices are not drawn larger than this.
pub const LARGEST_ZOOM: f32 = 1.5;

/// What happened on a device.
#[derive(Clone, Copy, Debug)]
pub enum Event {
    /// The mouse went down on it, or beside it.
    Pressed,
    /// Back would leave the app.
    BackOut,
    /// The app or Ctrl+Plus changed the UI scale.
    Scale(f32),
}

#[derive(Clone)]
pub struct Stage(Rc<Inner>);

pub struct WeakStage(Weak<Inner>);

impl WeakStage {
    pub fn upgrade(&self) -> Option<Stage> {
        self.0.upgrade().map(Stage)
    }
}

struct Inner {
    base: WidgetBase,
    app: Simulator,
    device: Cell<Device>,
    turned: Cell<bool>,
    /// The keyboard opens when a text field gets focus.
    keyboard: Cell<bool>,
    /// The user closed the keyboard; it opens again with the next tap.
    dismissed: Cell<bool>,
    keys: Cell<Keys>,
    /// The field last typed into.
    field: Cell<Option<usize>>,
    /// How the last frame was drawn.
    shown: Cell<Shown>,
    /// The device's name shows over it; `true` if it is the selected one.
    named: Cell<Option<bool>>,
    /// Only the screen shows, without the device around it.
    bare: Cell<bool>,
    listener: RefCell<Rc<dyn Fn(Event)>>,
    /// The UI scale the last frame was drawn at.
    scale: Cell<f32>,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Shown {
    screen: Screen,
    /// Where the keyboard's keys are, in the device's logical pixels.
    keys: Option<Rect>,
}

impl Stage {
    /// Runs the app whose main window `build` makes.
    pub fn new(build: &dyn Fn() -> Window, device: Device) -> Self {
        let stage = Stage(Rc::new(Inner {
            base: WidgetBase::default(),
            app: Simulator::new(build),
            device: Cell::new(device),
            turned: Cell::new(false),
            keyboard: Cell::new(true),
            dismissed: Cell::new(false),
            keys: Cell::new(Keys::default()),
            field: Cell::new(None),
            shown: Cell::new(Shown::default()),
            named: Cell::new(None),
            bare: Cell::new(false),
            listener: RefCell::new(Rc::new(|_| {})),
            scale: Cell::new(1.0),
        }));
        let this = stage.downgrade();
        stage.0.app.take_right_clicks(&stage, move || {
            if let Some(stage) = this.upgrade() {
                stage.tell(Event::Pressed);
            }
        });
        stage
    }

    pub fn downgrade(&self) -> WeakStage {
        WeakStage(Rc::downgrade(&self.0))
    }

    /// Whether `other` is this same stage.
    pub fn is(&self, other: &Stage) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    pub fn device(&self) -> Device {
        self.0.device.get()
    }

    pub fn set_device(&self, device: Device) {
        self.0.device.set(device);
    }

    pub fn is_turned(&self) -> bool {
        self.0.turned.get()
    }

    /// Put the device on its side, or upright again.
    pub fn turn(&self) {
        self.0.turned.set(!self.0.turned.get());
    }

    /// Whether the keyboard opens when a text field gets focus.
    pub fn set_keyboard(&self, on: bool) {
        self.0.keyboard.set(on);
        self.0.dismissed.set(false);
    }

    #[cfg(test)]
    pub(crate) fn keyboard_shows(&self) -> bool {
        self.0.shown.get().keys.is_some()
    }

    /// Run `f` when something happens on the device.
    pub fn listen(&self, f: impl Fn(Event) + 'static) {
        *self.0.listener.borrow_mut() = Rc::new(f);
    }

    fn tell(&self, event: Event) {
        let listener = self.0.listener.borrow().clone();
        listener(event);
    }

    /// Show the device's name over it: `Some(true)` if it is the selected one.
    pub fn set_named(&self, named: Option<bool>) {
        self.0.named.set(named);
    }

    /// Show only the screen, with square corners and nothing around it, as
    /// a screenshot does.
    pub fn set_bare(&self, bare: bool) {
        self.0.bare.set(bare);
    }

    /// The frame around the screen.
    fn bezel(&self) -> f32 {
        if self.0.bare.get() {
            0.0
        } else {
            self.device().bezel()
        }
    }

    /// How large the device is with its frame, in its logical pixels.
    pub fn outer_size(&self) -> Size {
        let (w, h) = self.device().size(self.is_turned());
        Size::new(w + 2.0 * self.bezel(), h + 2.0 * self.bezel())
    }

    /// The room this widget takes in addition, however large the device
    /// is drawn.
    pub fn around(&self) -> Size {
        match self.0.named.get() {
            _ if self.0.bare.get() => Size::new(0.0, 0.0),
            Some(_) => Size::new(MARGIN, MARGIN + NAME),
            None => Size::new(2.0 * MARGIN, 2.0 * MARGIN),
        }
    }

    /// The name, cut to the width there is.
    fn paint_name(&self, canvas: &mut Canvas, frame_top: f32, selected: bool) {
        let theme = theme::current();
        let r = self.rect();
        let device = self.device();
        let (w, h) = device.size(self.is_turned());
        let mut name = device.name.to_string();
        if !Device::all().any(|d| d == device) {
            name = format!("{name} {w:.0} x {h:.0}");
        }
        let fits = |canvas: &Canvas, s: &str| canvas.text().measure(s, 13.0).w <= r.w - 4.0;
        if !fits(canvas, &name) {
            while !name.is_empty() && !fits(canvas, &format!("{name}…")) {
                name.pop();
            }
            name = format!("{}…", name.trim_end());
        }
        let used = canvas.text().measure(&name, 13.0);
        let at = Point::new(r.x + (r.w - used.w) / 2.0, frame_top - NAME + (NAME - used.h) / 2.0 - 2.0);
        canvas.draw_text(&name, at, 13.0, if selected { theme.accent } else { theme.text_dim });
    }

    /// Back closes the keyboard, then whatever is open in the app.
    pub fn back(&self) {
        if self.0.shown.get().keys.is_some() {
            self.0.dismissed.set(true);
        } else if !self.0.app.back() {
            self.tell(Event::BackOut);
        }
    }

    /// Decide whether the keyboard shows, and with which keys.
    fn update_keyboard(&self) -> bool {
        let inner = &*self.0;
        let typing = inner.app.typing();
        let field = typing.map(|(id, _)| id);
        let tapped = inner.app.take_tapped();
        if inner.field.replace(field) != field {
            inner.dismissed.set(false);
            inner.keys.set(Keys::default());
        } else if tapped {
            inner.dismissed.set(false);
        }
        let Some((_, kind)) = typing else { return false };
        inner.keys.set(Keys { kind, ..inner.keys.get() });
        inner.device.get().is_touch() && inner.keyboard.get() && !inner.dismissed.get()
    }

    /// Where the device goes in this widget, as large as fits.
    fn place(&self, keyboard: bool) -> Shown {
        let (device, turned, r) = (self.device(), self.is_turned(), self.rect());
        let (w, h) = device.size(turned);
        let (all, around) = (self.outer_size(), self.around());
        let room = Size::new((r.w - around.w).max(1.0), (r.h - around.h).max(1.0));
        let zoom = (room.w / all.w).min(room.h / all.h).min(LARGEST_ZOOM);
        let name = around.h - around.w;
        let origin = Point::new(r.x + (r.w - w * zoom) / 2.0, r.y + (r.h + name - h * zoom) / 2.0);
        let (left, top, right, bottom) = device.bars(turned);
        let height = device.keyboard(turned);
        let screen = Screen {
            rect: Rect::new(origin, Size::new(w * zoom, h * zoom)),
            zoom,
            left,
            top,
            right,
            bottom,
            keyboard: if keyboard { height } else { 0.0 },
            touch: device.is_touch(),
        };
        let keys = keyboard.then(|| {
            let at = Point::new(origin.x / zoom + left, origin.y / zoom + h - height);
            Rect::new(at, Size::new(w - left - right, height - bottom))
        });
        Shown { screen, keys }
    }

    /// `at` in the device's logical pixels, if the keyboard is there.
    fn on_keyboard(&self, at: Point) -> Option<Point> {
        let Shown { screen, keys } = self.0.shown.get();
        let at = Point::new(at.x / screen.zoom, at.y / screen.zoom);
        keys.filter(|keys| at.y >= keys.y).map(|_| at)
    }

    pub(crate) fn press_key(&self, cap: Cap) {
        let inner = &*self.0;
        let mut keys = inner.keys.get();
        let send = |key: Key| inner.app.key(&key);
        match cap {
            Cap::Char(c) => {
                keys.shift = false;
                send(Key::Text(c.to_string()));
            }
            Cap::Space => send(Key::Text(" ".into())),
            Cap::Shift => keys.shift = !keys.shift,
            Cap::Switch => keys.symbols = !keys.symbols,
            Cap::Backspace => send(Key::Backspace),
            Cap::Enter => {
                if !keys.many_lines() {
                    inner.dismissed.set(true);
                }
                send(Key::Enter);
            }
            Cap::Hide => inner.dismissed.set(true),
        }
        inner.keys.set(keys);
    }

    /// The bars, the camera and the keyboard, over the app. In the device's
    /// logical pixels.
    fn paint_system(&self, canvas: &mut Canvas, screen: Rect, keys: Option<Rect>, pressed: Option<Point>) {
        let (device, turned) = (self.device(), self.is_turned());
        if !device.is_touch() {
            return;
        }
        let theme = theme::current();
        let (left, top, right, bottom) = device.bars(turned);
        if let Some(keys) = keys {
            let all = Rect::new(Point::new(screen.x, keys.y), Size::new(screen.w, screen.y + screen.h - keys.y));
            canvas.fill_rect(all, theme.surface);
            self.0.keys.get().paint(canvas, keys, pressed);
        }
        if top > 0.0 {
            // The clock and the battery.
            let bar = Rect::new(Point::new(screen.x + left, screen.y), Size::new(screen.w - left - right, top));
            let used = canvas.text().measure("9:41", 13.0);
            let middle = bar.y + bar.h / 2.0;
            canvas.draw_text("9:41", Point::new(bar.x + 24.0, middle - used.h / 2.0), 13.0, theme.text);
            let battery = Rect::new(Point::new(bar.x + bar.w - 46.0, middle - 5.0), Size::new(20.0, 10.0));
            canvas.stroke_rounded_rect(battery, 3.0, 1.0, theme.text);
            canvas.fill_rect(Rect::new(Point::new(battery.x + 2.0, battery.y + 2.0), Size::new(12.0, 6.0)), theme.text);
        }
        if bottom > 0.0 {
            let w = (screen.w * 0.33).min(140.0);
            let at = Point::new(screen.x + (screen.w - w) / 2.0, screen.y + screen.h - bottom.min(24.0) / 2.0 - 2.0);
            canvas.fill_rounded_rect(Rect::new(at, Size::new(w, 4.0)), 2.0, theme.text_dim);
        }
        // How long and thick the camera is, and how far from the edge.
        let (long, thick, gap) = match device.camera {
            Camera::None => return,
            Camera::Hole => (20.0, 20.0, (device.top - 20.0) / 2.0),
            Camera::Island => (125.0, 36.0, 12.0),
        };
        let r = if turned {
            Rect::new(Point::new(screen.x + gap, screen.y + (screen.h - long) / 2.0), Size::new(thick, long))
        } else {
            Rect::new(Point::new(screen.x + (screen.w - long) / 2.0, screen.y + gap), Size::new(long, thick))
        };
        canvas.fill_rounded_rect(r, thick / 2.0, Color::rgb(0x000000));
    }
}

impl Widget for Stage {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let size = constraints.constrain(constraints.max);
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let r = self.rect();
        if r.w < 1.0 || r.h < 1.0 {
            return;
        }
        let scale = scale::scale();
        if self.0.scale.replace(scale) != scale {
            self.tell(Event::Scale(scale));
            request_frame(); // the controls may be drawn already
        }
        let device = self.device();
        let shown = self.place(self.update_keyboard());
        self.0.shown.set(shown);
        let (screen, zoom) = (shown.screen, shown.screen.zoom);
        let on_screen = |p: &Point| screen.rect.contains(*p) && self.on_keyboard(*p).is_none();
        self.0.app.hover(input.mouse.filter(on_screen));

        // The frame. Its corners are round enough to cover the screen's.
        let inside = Rect::new(
            Point::new(screen.rect.x / zoom, screen.rect.y / zoom),
            Size::new(screen.rect.w / zoom, screen.rect.h / zoom),
        );
        let (bezel, bare) = (self.bezel(), self.0.bare.get());
        let outside = inside.inset(-bezel);
        if !bare || self.0.app.has_closed() {
            canvas.with_scale(zoom, |c| {
                c.fill_rounded_rect(outside, if bare { 0.0 } else { device.corners + bezel }, FRAME);
            });
        }
        if self.0.app.has_closed() {
            let note = "The app closed its main window, which ends it.";
            canvas.with_scale(zoom, |c| {
                let used = c.text().measure(note, 14.0);
                let at = Point::new(inside.x + (inside.w - used.w) / 2.0, inside.y + (inside.h - used.h) / 2.0);
                c.draw_text(note, at, 14.0, Color::rgb(0xC8CBD2));
            });
        } else {
            self.0.app.paint(canvas, screen);
        }
        canvas.with_scale(zoom, |c| {
            if !self.0.app.has_closed() {
                let pressed = input.pressed_at.map(|p| Point::new(p.x / zoom, p.y / zoom));
                c.with_clip(inside, |c| self.paint_system(c, inside, shown.keys, pressed));
            }
            if bare {
                return;
            }
            round_off(c, inside, device.corners);
            // Covers a part of a pixel the app may have drawn too far.
            c.stroke_rounded_rect(inside.inset(-1.0), device.corners + 1.0, 1.0, FRAME);
            let edge = if self.0.named.get() == Some(true) { theme::current().accent } else { FRAME_EDGE };
            // At least a pixel or so wide, however small the device is drawn.
            let width = if edge == FRAME_EDGE { 1.5 } else { (2.0 / zoom).max(1.5) };
            c.stroke_rounded_rect(outside, device.corners + bezel, width, edge);
        });
        if let Some(selected) = self.0.named.get() {
            self.paint_name(canvas, outside.y * zoom, selected);
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let (Some(press), Some(release)) = (self.on_keyboard(press), self.on_keyboard(release)) else {
            return;
        };
        let Some(area) = self.0.shown.get().keys else { return };
        let keys = self.0.keys.get().layout(area);
        if let Some((cap, _)) = keys.into_iter().find(|(_, r)| r.contains(press) && r.contains(release)) {
            let stage = self.clone();
            out.push(Box::new(move || stage.press_key(cap)));
        }
    }

    fn drag_start(&self, at: Point) -> Option<DragFn> {
        if !self.rect().contains(at) {
            return None;
        }
        self.focus(); // key presses go to the app
        self.tell(Event::Pressed);
        let app = self.0.shown.get().screen.rect.contains(at) && self.on_keyboard(at).is_none();
        (app && !self.0.app.has_closed()).then(|| self.0.app.drag_start(at))
    }

    fn cursor_at(&self, at: Point) -> Option<Cursor> {
        self.0.shown.get().screen.rect.contains(at).then(|| self.0.app.cursor_at(at))?
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        self.0.shown.get().screen.rect.contains(at) && self.on_keyboard(at).is_none() && self.0.app.scroll(at, delta)
    }

    fn key(&self, key: &Key) -> bool {
        if *key == Key::Escape && self.device().is_touch() {
            self.back();
        } else {
            self.0.app.key(key);
        }
        true
    }

    fn focusable(&self) -> bool {
        true
    }
}

/// Paint over what of `r` is outside corners of `radius`.
fn round_off(canvas: &mut Canvas, r: Rect, radius: f32) {
    if radius <= 0.0 {
        return;
    }
    for (right, low) in [(false, false), (true, false), (false, true), (true, true)] {
        let x = if right { r.x + r.w - radius } else { r.x };
        let y = if low { r.y + r.h - radius } else { r.y };
        let center = Point::new(if right { x } else { x + radius }, if low { y } else { y + radius });
        // A bit past the edge, where the app may have drawn part of a pixel.
        let corner = Rect::new(
            Point::new(if right { x } else { x - 2.0 }, if low { y } else { y - 2.0 }),
            Size::new(radius + 2.0, radius + 2.0),
        );
        canvas.keyed(corner, ("device corner", right, low, radius.to_bits()), |c| {
            c.fill_shape(corner, FRAME, |p| (p.x - center.x).hypot(p.y - center.y) > radius);
        });
    }
}
