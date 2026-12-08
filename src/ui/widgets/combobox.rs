use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Key, Widget, WidgetBase};

const PAD_X: f32 = 12.0;
const PAD_Y: f32 = 8.0;
/// Width of the chevron at the right edge.
const ARROW: f32 = 10.0;
/// Space around the items inside the open list, and between it and the box.
const LIST_PAD: f32 = 4.0;
/// Each item's vertical padding in the open list.
const ITEM_PAD_Y: f32 = 6.0;

type ChangeFn = Box<dyn FnMut(&ComboBox)>;

/// Pick one item from a drop-down list.
///
/// ```ignore
/// let size = ComboBox::new(["Small", "Medium", "Large"]).selected(1);
/// size.on_change(|combo| println!("{:?}", combo.selected_text()));
/// ```
///
/// Click it (or focus it and press Enter) to open the list. Up/Down move
/// through the items, Enter picks, Escape closes. The list opens upward
/// when there is more room above, and scrolls with the wheel if it does
/// not fit.
///
/// Cloning gives another handle to the same combo box, not a copy.
#[derive(Clone)]
pub struct ComboBox(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    items: RefCell<Vec<String>>,
    selected: Cell<Option<usize>>,
    width: Cell<Option<f32>>,
    placeholder: RefCell<String>,
    on_change: RefCell<Option<ChangeFn>>,
    text_height: Cell<f32>,
    /// The drop-down, shown in the window's popup layer while open.
    list: List,
}

impl ComboBox {
    pub fn new<S: Into<String>>(items: impl IntoIterator<Item = S>) -> Self {
        let inner = Rc::new_cyclic(|me: &Weak<Inner>| Inner {
            base: WidgetBase::default(),
            items: RefCell::new(items.into_iter().map(Into::into).collect()),
            selected: Cell::new(None),
            width: Cell::new(None),
            placeholder: RefCell::new(String::new()),
            on_change: RefCell::new(None),
            text_height: Cell::new(0.0),
            list: List(Rc::new(ListInner {
                base: WidgetBase::default(),
                combo: me.clone(),
                highlighted: Cell::new(0),
                scroll: Cell::new(0.0),
                reveal: Cell::new(false),
                item_height: Cell::new(0.0),
            })),
        });
        ComboBox(inner)
    }

    /// Start with item `index` selected.
    pub fn selected(self, index: usize) -> Self {
        self.set_selected(Some(index));
        self
    }

    /// Width in logical pixels (default: fits the widest item).
    pub fn width(self, width: f32) -> Self {
        self.0.width.set(Some(width));
        self
    }

    /// Grey hint shown while nothing is selected.
    pub fn placeholder(self, text: impl Into<String>) -> Self {
        *self.0.placeholder.borrow_mut() = text.into();
        self
    }

    /// What to do after the user picks an item. The function gets this box.
    pub fn on_change(&self, f: impl FnMut(&ComboBox) + 'static) {
        *self.0.on_change.borrow_mut() = Some(Box::new(f));
    }

    pub fn items(&self) -> Vec<String> {
        self.0.items.borrow().clone()
    }

    /// Replace the items. The selection is kept if it is still in range.
    pub fn set_items<S: Into<String>>(&self, items: impl IntoIterator<Item = S>) {
        *self.0.items.borrow_mut() = items.into_iter().map(Into::into).collect();
        self.set_selected(self.0.selected.get());
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.0.selected.get()
    }

    pub fn selected_text(&self) -> Option<String> {
        let i = self.0.selected.get()?;
        self.0.items.borrow().get(i).cloned()
    }

    /// Select item `index` (`None` or out of range: nothing). Does not call
    /// `on_change`.
    pub fn set_selected(&self, index: Option<usize>) {
        let len = self.0.items.borrow().len();
        self.0.selected.set(index.filter(|&i| i < len));
    }

    /// Whether the drop-down list is showing.
    pub fn is_open(&self) -> bool {
        self.find_window()
            .is_some_and(|w| w.is_popup(self.0.list.base()))
    }

    pub fn open(&self) {
        let Some(window) = self.find_window() else {
            return;
        };
        let list = &self.0.list.0;
        list.highlighted.set(self.0.selected.get().unwrap_or(0));
        list.reveal.set(true);
        window.open_popup(&self.0.list);
    }

    pub fn close(&self) {
        if self.is_open() {
            self.window().close_popup();
        }
    }

    /// Select `index` because the user picked it.
    fn pick(&self, index: usize) {
        let changed = self.0.selected.get() != Some(index);
        self.set_selected(Some(index));
        self.close();
        if changed {
            self.fire();
        }
    }

    fn fire(&self) {
        // Take the handler out while it runs, so it may call `on_change` itself.
        let Some(mut f) = self.0.on_change.borrow_mut().take() else {
            return;
        };
        f(self);
        let mut slot = self.0.on_change.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }
}

impl Widget for ComboBox {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let font = theme::current().font_size;
        let height = text.line_height(font);
        self.0.text_height.set(height);
        let width = self.0.width.get().unwrap_or_else(|| {
            let widest = self
                .0
                .items
                .borrow()
                .iter()
                .chain(std::iter::once(&*self.0.placeholder.borrow()))
                .map(|s| text.measure(s, font).w)
                .fold(0.0, f32::max);
            widest + 3.0 * PAD_X + ARROW
        });
        let size = constraints.constrain(Size::new(width, height + 2.0 * PAD_Y));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let rect = self.rect();
        let hover = input.mouse.is_some_and(|p| rect.contains(p));
        let (edge, width) = if self.has_focus() || self.is_open() {
            (t.accent, 1.5)
        } else if hover {
            (t.hover, 1.0)
        } else {
            (t.border, 1.0)
        };
        canvas.fill_rounded_rect(rect, t.radius, edge);
        canvas.fill_rounded_rect(rect.inset(width), t.radius - width, t.surface);

        let text_area = Rect::new(
            Point::new(rect.x + PAD_X, rect.y),
            Size::new((rect.w - 3.0 * PAD_X - ARROW).max(0.0), rect.h),
        );
        let y = rect.y + (rect.h - self.0.text_height.get()) / 2.0;
        canvas.with_clip(text_area, |canvas| match self.selected_text() {
            Some(s) => canvas.draw_text(&s, Point::new(text_area.x, y), t.font_size, t.text),
            None => canvas.draw_text(
                &self.0.placeholder.borrow(),
                Point::new(text_area.x, y),
                t.font_size,
                t.text_dim,
            ),
        });

        let arrow = Rect::new(
            Point::new(rect.x + rect.w - PAD_X - ARROW, rect.y + (rect.h - ARROW) / 2.0),
            Size::new(ARROW, ARROW),
        );
        icons::draw(canvas, Icon::ChevronDown, arrow, t.text_dim);
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let rect = self.rect();
        if rect.contains(press) && rect.contains(release) {
            let this = self.clone();
            out.push(Box::new(move || {
                this.focus();
                this.open();
            }));
        }
    }

    fn key(&self, key: &Key) {
        let len = self.0.items.borrow().len();
        if len == 0 {
            return;
        }
        let list = &self.0.list.0;
        let step = |i: usize, down: bool| if down { (i + 1).min(len - 1) } else { i.saturating_sub(1) };
        match key {
            Key::Up | Key::Down if self.is_open() => {
                list.highlighted.set(step(list.highlighted.get(), *key == Key::Down));
                list.reveal.set(true);
            }
            Key::Up | Key::Down => {
                let next = match self.0.selected.get() {
                    Some(i) => step(i, *key == Key::Down),
                    None => 0,
                };
                if Some(next) != self.0.selected.get() {
                    self.0.selected.set(Some(next));
                    self.fire();
                }
            }
            Key::Home | Key::End if self.is_open() => {
                list.highlighted.set(if *key == Key::Home { 0 } else { len - 1 });
                list.reveal.set(true);
            }
            Key::Enter if self.is_open() => self.pick(list.highlighted.get().min(len - 1)),
            Key::Enter => self.open(),
            Key::Text(s) if s == " " && !self.is_open() => self.open(),
            _ => {}
        }
    }
}

/// The open drop-down: lives in the window's popup layer, not in a container.
#[derive(Clone)]
struct List(Rc<ListInner>);

struct ListInner {
    base: WidgetBase,
    combo: Weak<Inner>,
    /// The item under the pointer or picked with the arrow keys.
    highlighted: Cell<usize>,
    /// How far the items are scrolled up, in logical pixels.
    scroll: Cell<f32>,
    /// Scroll `highlighted` into view on the next layout.
    reveal: Cell<bool>,
    item_height: Cell<f32>,
}

impl List {
    fn combo(&self) -> Option<ComboBox> {
        self.0.combo.upgrade().map(ComboBox)
    }

    /// The area the items scroll inside.
    fn view(&self) -> Rect {
        self.rect().inset(LIST_PAD)
    }

    fn item_at(&self, p: Point) -> Option<usize> {
        let view = self.view();
        if !view.contains(p) {
            return None;
        }
        let i = ((p.y - view.y + self.0.scroll.get()) / self.0.item_height.get()) as usize;
        let len = self.combo()?.0.items.borrow().len();
        (i < len).then_some(i)
    }

    fn max_scroll(&self, len: usize) -> f32 {
        (len as f32 * self.0.item_height.get() - self.view().h).max(0.0)
    }
}

impl Widget for List {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    /// `origin` and `constraints.max` are the window's content area; the
    /// list places itself under (or over) its combo box within it.
    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let Some(combo) = self.combo().filter(|c| c.is_visible()) else {
            self.0.base.set_rect(Rect::default());
            return Size::default();
        };
        let item_h = text.line_height(theme::current().font_size) + 2.0 * ITEM_PAD_Y;
        self.0.item_height.set(item_h);
        let len = combo.0.items.borrow().len();
        let area = Rect::new(origin, constraints.max);
        let anchor = combo.rect();

        let want = len as f32 * item_h + 2.0 * LIST_PAD;
        let below = area.y + area.h - (anchor.y + anchor.h) - LIST_PAD;
        let above = anchor.y - area.y - LIST_PAD;
        let (y, h) = if want <= below || below >= above {
            let h = want.min(below.max(0.0));
            (anchor.y + anchor.h + LIST_PAD, h)
        } else {
            let h = want.min(above.max(0.0));
            (anchor.y - LIST_PAD - h, h)
        };
        let w = anchor.w.min(area.w);
        let x = anchor.x.min(area.x + area.w - w).max(area.x);
        self.0.base.set_rect(Rect::new(Point::new(x, y), Size::new(w, h)));

        if self.0.reveal.replace(false) {
            let view = self.view().h;
            let top = self.0.highlighted.get() as f32 * item_h;
            let s = self.0.scroll.get();
            if top < s {
                self.0.scroll.set(top);
            } else if top + item_h > s + view {
                self.0.scroll.set(top + item_h - view);
            }
        }
        self.0.scroll.set(self.0.scroll.get().clamp(0.0, self.max_scroll(len)));
        Size::new(w, h)
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let Some(combo) = self.combo() else {
            return;
        };
        let t = theme::current();
        let rect = self.rect();
        if rect.h <= 0.0 {
            return;
        }
        if let Some(i) = input.mouse.and_then(|p| self.item_at(p)) {
            self.0.highlighted.set(i);
        }
        canvas.fill_rounded_rect(rect, t.radius, t.border);
        canvas.fill_rounded_rect(rect.inset(1.0), t.radius - 1.0, t.surface);

        let view = self.view();
        let item_h = self.0.item_height.get();
        let scroll = self.0.scroll.get();
        let items = combo.0.items.borrow();
        let selected = combo.0.selected.get();
        canvas.with_clip(view, |canvas| {
            for (i, item) in items.iter().enumerate() {
                let y = view.y + i as f32 * item_h - scroll;
                if y + item_h < view.y || y > view.y + view.h {
                    continue;
                }
                let row = Rect::new(Point::new(view.x, y), Size::new(view.w, item_h));
                if i == self.0.highlighted.get() {
                    canvas.fill_rounded_rect(row, (t.radius - LIST_PAD).max(2.0), t.hover);
                }
                let color = if Some(i) == selected { t.accent } else { t.text };
                let at = Point::new(view.x + PAD_X - LIST_PAD, y + ITEM_PAD_Y);
                canvas.draw_text(item, at, t.font_size, color);
            }
        });
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let (Some(a), Some(b)) = (self.item_at(press), self.item_at(release)) else {
            return;
        };
        if a == b {
            if let Some(combo) = self.combo() {
                out.push(Box::new(move || combo.pick(b)));
            }
        }
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        if !self.rect().contains(at) {
            return false;
        }
        // Clamped on the next layout.
        self.0.scroll.set((self.0.scroll.get() - delta).max(0.0));
        true
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;

    #[test]
    fn selection_stays_in_range() {
        let combo = ComboBox::new(["a", "b", "c"]).selected(1);
        assert_eq!(combo.selected_text().as_deref(), Some("b"));
        combo.set_selected(Some(7));
        assert_eq!(combo.selected_index(), None);
        combo.set_selected(Some(2));
        combo.set_items(["x", "y"]);
        assert_eq!(combo.selected_index(), None);
    }

    #[test]
    fn keys_change_selection_while_closed() {
        let window = Window::new("test");
        let combo = ComboBox::new(["a", "b", "c"]);
        window.add(&combo);
        let changes = std::rc::Rc::new(std::cell::Cell::new(0));
        let seen = changes.clone();
        combo.on_change(move |_| seen.set(seen.get() + 1));

        combo.key(&Key::Down); // nothing selected yet: picks the first
        combo.key(&Key::Down);
        combo.key(&Key::Down);
        combo.key(&Key::Down); // already at the end: no change
        assert_eq!(combo.selected_index(), Some(2));
        assert_eq!(changes.get(), 3);

        combo.key(&Key::Enter);
        assert!(combo.is_open());
        combo.key(&Key::Up);
        combo.key(&Key::Enter);
        assert!(!combo.is_open());
        assert_eq!(combo.selected_index(), Some(1));
        assert_eq!(changes.get(), 4);
    }
}
