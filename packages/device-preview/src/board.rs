//! The widget that shows the devices side by side, each running its own
//! copy of the app. One of them is selected: the controls and the
//! computer's keyboard are for that one.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use limitless_ui::base::geometry::{Point, Rect, Size};
use limitless_ui::prelude::*;

use crate::device::Device;
use crate::stage::{Event, Stage, LARGEST_ZOOM};

#[derive(Clone)]
pub struct Board(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    children: Children,
    /// Makes a copy of the app.
    build: Box<dyn Fn() -> Window>,
    /// What is in `children`, in the same order. Never empty.
    stages: RefCell<Vec<Stage>>,
    selected: Cell<usize>,
    /// Keyboards open when a text field gets focus.
    keyboard: Cell<bool>,
    /// Hears what happens on the devices, after the board handled it.
    listener: RefCell<Rc<dyn Fn(Event)>>,
}

impl Board {
    pub fn new(build: Box<dyn Fn() -> Window>, devices: &[Device]) -> Self {
        let board = Board(Rc::new(Inner {
            base: WidgetBase::default(),
            children: Children::default(),
            build,
            stages: RefCell::default(),
            selected: Cell::new(0),
            keyboard: Cell::new(true),
            listener: RefCell::new(Rc::new(|_| {})),
        }));
        for device in devices {
            board.push(*device);
        }
        if devices.is_empty() {
            board.push(Device::all().next().expect("the list has devices"));
        }
        board
    }

    pub fn listen(&self, f: impl Fn(Event) + 'static) {
        *self.0.listener.borrow_mut() = Rc::new(f);
    }

    /// Every device, in the order shown.
    pub fn stages(&self) -> Vec<Stage> {
        self.0.stages.borrow().clone()
    }

    pub fn selected(&self) -> Stage {
        self.0.stages.borrow()[self.0.selected.get()].clone()
    }

    pub fn select(&self, index: usize) {
        self.0.selected.set(index.min(self.0.stages.borrow().len() - 1));
        self.name_stages();
        self.selected().focus();
    }

    /// Start the app on another device, and select it.
    pub fn add_device(&self, device: Device) {
        // The app may set its theme and UI scale as it starts. They are
        // shared, and may have been changed since: keep them.
        let (theme, scale) = (theme::base(), scale::scale());
        self.push(device);
        set_theme((*theme).clone());
        set_scale(scale);
        self.select(usize::MAX);
    }

    /// Add those of `Device::all` that don't show yet.
    pub fn add_all(&self) {
        let selected = self.0.selected.get();
        for device in self.missing() {
            self.add_device(device);
        }
        self.select(selected);
    }

    /// Add one that doesn't show yet, of a kind that doesn't if possible.
    pub fn add_another(&self) {
        let missing: Vec<Device> = self.missing().collect();
        let new_kind = Device::groups().filter_map(|(first, _)| Device::all().nth(first)).find(|first| {
            missing.contains(first) && !self.stages().iter().any(|s| s.device().group() == first.group())
        });
        let now = self.selected().device();
        self.add_device(new_kind.or(missing.first().copied()).unwrap_or(now));
    }

    /// End the app on the selected device, unless it is the only one.
    pub fn remove_selected(&self) {
        let index = self.0.selected.get();
        if self.0.stages.borrow().len() > 1 {
            let stage = self.0.stages.borrow_mut().remove(index);
            self.0.children.remove(&stage);
            self.select(index);
        }
    }

    /// End the app on all but the selected device.
    pub fn keep_selected(&self) {
        let keep = self.selected();
        let old = self.0.stages.replace(vec![keep.clone()]);
        for stage in old.iter().filter(|s| !s.is(&keep)) {
            self.0.children.remove(stage);
        }
        self.select(0);
    }

    /// Whether keyboards open when a text field gets focus.
    pub fn set_keyboard(&self, on: bool) {
        self.0.keyboard.set(on);
        for stage in self.stages() {
            stage.set_keyboard(on);
        }
    }

    fn missing(&self) -> impl Iterator<Item = Device> {
        let shown: Vec<Device> = self.stages().iter().map(Stage::device).collect();
        Device::all().filter(move |d| !shown.contains(d))
    }

    fn push(&self, device: Device) {
        let stage = Stage::new(&*self.0.build, device);
        stage.set_keyboard(self.0.keyboard.get());
        let (board, this) = (Rc::downgrade(&self.0), stage.downgrade());
        stage.listen(move |event| {
            let (Some(board), Some(stage)) = (board.upgrade().map(Board), this.upgrade()) else { return };
            if let Event::Pressed = event {
                let index = board.0.stages.borrow().iter().position(|s| s.is(&stage));
                board.select(index.unwrap_or(0));
            }
            let listener = board.0.listener.borrow().clone();
            listener(event);
        });
        self.0.children.add(&stage);
        self.0.stages.borrow_mut().push(stage);
        self.name_stages();
    }

    /// With several devices, each has its name over it.
    fn name_stages(&self) {
        let stages = self.0.stages.borrow();
        for (i, stage) in stages.iter().enumerate() {
            stage.set_named((stages.len() > 1).then_some(i == self.0.selected.get()));
        }
    }
}

impl Widget for Board {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn as_container(&self) -> Option<&dyn Container> {
        Some(self)
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let size = constraints.constrain(constraints.max);
        self.0.base.set_rect(Rect::new(origin, size));
        let stages = self.0.stages.borrow();
        let sizes: Vec<Size> = stages.iter().map(Stage::outer_size).collect();
        let places = arrange(&sizes, stages[0].around(), size);
        for (stage, r) in stages.iter().zip(places) {
            stage.layout(text, Point::new(origin.x + r.x, origin.y + r.y), Constraints::tight(Size::new(r.w, r.h)));
        }
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        self.0.children.paint(canvas, input);
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        self.0.children.click(press, release, out);
    }
}

impl Container for Board {
    fn children(&self) -> &Children {
        &self.0.children
    }
}

/// Where things of `sizes` go in `room`, in rows, drawn as large as fits:
/// all by the same factor, so they compare. Each gets `around` in addition,
/// which doesn't grow with them. One gets all the room.
fn arrange(sizes: &[Size], around: Size, room: Size) -> Vec<Rect> {
    if sizes.len() == 1 {
        return vec![Rect::new(Point::new(0.0, 0.0), room)];
    }
    // The rows at `zoom`: the range of things in each, its width and height.
    let rows = |zoom: f32| {
        let mut rows: Vec<(std::ops::Range<usize>, f32, f32)> = Vec::new();
        for (i, size) in sizes.iter().enumerate() {
            let (w, h) = (size.w * zoom + around.w, size.h * zoom + around.h);
            match rows.last_mut() {
                Some((range, row_w, row_h)) if *row_w + w <= room.w => {
                    range.end = i + 1;
                    *row_w += w;
                    *row_h = row_h.max(h);
                }
                _ => rows.push((i..i + 1, w, h)),
            }
        }
        rows
    };
    let height = |zoom: f32| rows(zoom).iter().map(|(_, _, h)| h).sum::<f32>();
    let fits = |zoom: f32| rows(zoom).iter().all(|(_, w, _)| *w <= room.w) && height(zoom) <= room.h;
    let (mut zoom, mut too_large) = (0.0, LARGEST_ZOOM);
    if fits(too_large) {
        zoom = too_large;
    }
    for _ in 0..20 {
        let middle = (zoom + too_large) / 2.0;
        if fits(middle) {
            zoom = middle;
        } else {
            too_large = middle;
        }
    }
    let mut out = Vec::with_capacity(sizes.len());
    let mut y = (room.h - height(zoom)) / 2.0;
    for (range, row_w, row_h) in rows(zoom) {
        let mut x = (room.w - row_w) / 2.0;
        for size in &sizes[range] {
            // They stand on the row's bottom edge.
            let (w, h) = (size.w * zoom + around.w, size.h * zoom + around.h);
            out.push(Rect::new(Point::new(x, y + row_h - h), Size::new(w, h)));
            x += w;
        }
        y += row_h;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arranged_devices_fit_and_do_not_overlap() {
        let sizes: Vec<Size> = Device::all().map(|d| Size::new(d.width, d.height)).collect();
        let around = Size::new(20.0, 40.0);
        for count in 2..=sizes.len() {
            for (w, h) in [(1200.0, 900.0), (500.0, 900.0), (1600.0, 420.0)] {
                let places = arrange(&sizes[..count], around, Size::new(w, h));
                let zoom = (places[0].w - around.w) / sizes[0].w;
                assert!(zoom > 0.02, "{count} in {w} x {h}: {zoom}");
                for (i, r) in places.iter().enumerate() {
                    assert!(r.x >= -0.1 && r.x + r.w <= w + 0.1 && r.y >= -0.1 && r.y + r.h <= h + 0.1, "{r:?}");
                    assert!((r.h - around.h - sizes[i].h * zoom).abs() < 0.1, "all drawn at the same size");
                    let apart = |o: &Rect| {
                        r.x + r.w <= o.x + 0.1
                            || o.x + o.w <= r.x + 0.1
                            || r.y + r.h <= o.y + 0.1
                            || o.y + o.h <= r.y + 0.1
                    };
                    assert!(places.iter().enumerate().all(|(j, o)| i == j || apart(o)));
                }
            }
        }
        // Wide room: a row. Tall room: a column.
        let two = [Size::new(400.0, 800.0), Size::new(400.0, 800.0)];
        let wide = arrange(&two, around, Size::new(1000.0, 500.0));
        assert_eq!(wide[0].y, wide[1].y);
        let tall = arrange(&two, around, Size::new(300.0, 1000.0));
        assert_eq!(tall[0].x, tall[1].x);
    }
}
