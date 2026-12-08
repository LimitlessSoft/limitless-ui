use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::modifiers;
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, DragFn, Input, Key, Sizing, Widget, WidgetBase};
use crate::ui::widgets::rows::{self, Rows, SelectionMode, BORDER, PAD_X};

/// Items measured for the natural width; long lists are not measured whole.
const MEASURE_LIMIT: usize = 500;

type SelectFn = Box<dyn FnMut(&ListView)>;
type ActivateFn = Box<dyn FnMut(&ListView, usize)>;

/// A scrolling list of text rows. Only the rows in view are drawn, so it
/// stays fast with many thousands of items.
///
/// ```ignore
/// let files = ListView::new(["main.rs", "lib.rs", "widget.rs"])
///     .selection_mode(SelectionMode::Multiple);
/// files.on_select(|list| println!("selected {:?}", list.selected()));
/// files.on_activate(|list, i| println!("open {}", list.items()[i]));
/// ```
///
/// Click a row to select it; with `SelectionMode::Multiple`, Ctrl+click
/// toggles a row and Shift+click selects a range. Up/Down/Home/End move the
/// selection (Shift extends it), Enter or a double-click activates a row.
/// Scroll with the wheel or the scrollbar.
///
/// Width and height default to `Sizing::Fill`; `Fit` is as wide as the
/// widest item and eight rows tall.
///
/// Cloning gives another handle to the same list, not a copy.
#[derive(Clone)]
pub struct ListView(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    items: RefCell<Vec<String>>,
    rows: Rows,
    width: Cell<Sizing>,
    height: Cell<Sizing>,
    on_select: RefCell<Option<SelectFn>>,
    on_activate: RefCell<Option<ActivateFn>>,
}

impl ListView {
    pub fn new<S: Into<String>>(items: impl IntoIterator<Item = S>) -> Self {
        let list = ListView(Rc::new(Inner {
            base: WidgetBase::default(),
            items: RefCell::new(Vec::new()),
            rows: Rows::default(),
            width: Cell::new(Sizing::Fill),
            height: Cell::new(Sizing::Fill),
            on_select: RefCell::new(None),
            on_activate: RefCell::new(None),
        }));
        list.set_items(items);
        list
    }

    /// Single (default) or multiple selection.
    pub fn selection_mode(self, mode: SelectionMode) -> Self {
        self.0.rows.sel().set_mode(mode);
        self
    }

    pub fn width(self, width: Sizing) -> Self {
        self.0.width.set(width);
        self
    }

    pub fn height(self, height: Sizing) -> Self {
        self.0.height.set(height);
        self
    }

    pub fn items(&self) -> Vec<String> {
        self.0.items.borrow().clone()
    }

    pub fn len(&self) -> usize {
        self.0.items.borrow().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Replace the items. Selected positions still in range stay selected.
    pub fn set_items<S: Into<String>>(&self, items: impl IntoIterator<Item = S>) {
        *self.0.items.borrow_mut() = items.into_iter().map(Into::into).collect();
        self.0.rows.set_len(self.len());
    }

    pub fn push(&self, item: impl Into<String>) {
        self.0.items.borrow_mut().push(item.into());
        self.0.rows.set_len(self.len());
    }

    /// The selected positions, in order.
    pub fn selected(&self) -> Vec<usize> {
        self.0.rows.sel().indices()
    }

    /// The row last clicked or moved to, if it is selected.
    pub fn current(&self) -> Option<usize> {
        let sel = self.0.rows.sel();
        sel.cursor().filter(|&i| sel.contains(i))
    }

    /// The text of the selected items.
    pub fn selected_text(&self) -> Vec<String> {
        let items = self.0.items.borrow();
        self.selected().iter().map(|&i| items[i].clone()).collect()
    }

    /// Select exactly these positions (out of range ones are skipped) and
    /// scroll the first into view. Does not call `on_select`.
    pub fn set_selected(&self, indices: impl IntoIterator<Item = usize>) {
        let len = self.len();
        self.0.rows.sel().select(indices.into_iter().filter(|&i| i < len));
        if let Some(i) = self.0.rows.sel().cursor() {
            self.0.rows.reveal(i);
        }
    }

    pub fn clear_selection(&self) {
        self.0.rows.sel().clear();
    }

    /// Scroll so item `index` is in view.
    pub fn scroll_to(&self, index: usize) {
        self.0.rows.reveal(index);
    }

    /// What to do when the user changes the selection.
    pub fn on_select(&self, f: impl FnMut(&ListView) + 'static) {
        *self.0.on_select.borrow_mut() = Some(Box::new(f));
    }

    /// What to do on a double-click or Enter. Gets the item's position.
    pub fn on_activate(&self, f: impl FnMut(&ListView, usize) + 'static) {
        *self.0.on_activate.borrow_mut() = Some(Box::new(f));
    }

    fn fire_select(&self) {
        rows::fire(&self.0.on_select, |f| f(self));
    }

    fn fire_activate(&self, i: usize) {
        rows::fire(&self.0.on_activate, |f| f(self, i));
    }

    /// Row `i` was clicked.
    fn press_row(&self, i: usize) {
        let rows = &self.0.rows;
        let double = rows.double_click(i);
        if rows.sel().click(i, modifiers::current()) {
            self.fire_select();
        }
        if double {
            self.fire_activate(i);
        }
    }
}

impl Widget for ListView {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let row_h = rows::row_height(text);
        let font = theme::current().font_size;
        let natural_w = if self.0.width.get() == Sizing::Fit {
            let items = self.0.items.borrow();
            let widest = items
                .iter()
                .take(MEASURE_LIMIT)
                .map(|s| text.measure(s, font).w)
                .fold(0.0, f32::max);
            widest + 2.0 * (PAD_X + BORDER) + rows::SCROLLBAR
        } else {
            200.0
        };
        let natural = Size::new(natural_w, rows::natural_height(row_h, 0.0));
        let size = rows::size(constraints, self.0.width.get(), self.0.height.get(), natural);
        let rect = Rect::new(origin, size);
        self.0.base.set_rect(rect);
        self.0.rows.layout(rect.inset(BORDER), row_h, self.len(), 0.0);
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let t = theme::current();
        let focused = self.has_focus();
        let rows = &self.0.rows;
        rows.paint_frame(canvas, self.rect(), focused);
        let items = self.0.items.borrow();
        rows.paint(canvas, input, focused, |canvas, i, r, color| {
            let y = r.y + (r.h - canvas.text().line_height(t.font_size)) / 2.0;
            canvas.draw_text(&items[i], Point::new(r.x + PAD_X, y), t.font_size, color);
        });
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let rect = self.rect();
        if !(rect.contains(press) && rect.contains(release)) {
            return;
        }
        let rows = &self.0.rows;
        let row = rows.row_at(press).filter(|&i| rows.row_at(release) == Some(i));
        let this = self.clone();
        out.push(Box::new(move || {
            this.focus();
            if let Some(i) = row {
                this.press_row(i);
            }
        }));
    }

    fn drag_start(&self, at: Point) -> Option<DragFn> {
        self.0.rows.drag_start(at)
    }

    fn scroll(&self, at: Point, delta: f32) -> bool {
        self.rect().contains(at) && self.0.rows.wheel(delta)
    }

    fn key(&self, key: &Key) -> bool {
        match key {
            Key::Enter => {
                if let Some(i) = self.current() {
                    self.fire_activate(i);
                }
            }
            _ => match self.0.rows.key(key) {
                Some(changed) => {
                    if changed {
                        self.fire_select();
                    }
                }
                None => return false,
            },
        }
        true
    }

    fn focusable(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use crate::prelude::*;
    use crate::ui::modifiers::{self, Modifiers};

    fn click(list: &ListView, p: Point) {
        let mut out = Vec::new();
        list.click(p, p, &mut out);
        out.into_iter().for_each(|a| a());
    }

    #[test]
    fn clicks_select_and_double_click_activates() {
        let Ok(text) = Text::load_default() else { return };
        let items: Vec<String> = (0..1000).map(|i| format!("Item {i}")).collect();
        let list = ListView::new(items).selection_mode(SelectionMode::Multiple);
        list.layout(&text, Point::ZERO, Constraints::loose(Size::new(200.0, 300.0)));
        let selects = Rc::new(Cell::new(0));
        let activated = Rc::new(Cell::new(None));
        let (s, a) = (selects.clone(), activated.clone());
        list.on_select(move |_| s.set(s.get() + 1));
        list.on_activate(move |_, i| a.set(Some(i)));

        let row_h = list.0.rows.row_h();
        let row = |i: usize| Point::new(20.0, 1.0 + (i as f32 + 0.5) * row_h);
        click(&list, row(1));
        assert_eq!(list.selected(), vec![1]);
        modifiers::set(Modifiers { shift: true, ..Default::default() });
        click(&list, row(3));
        assert_eq!(list.selected(), vec![1, 2, 3]);
        modifiers::set(Modifiers { ctrl: true, ..Default::default() });
        click(&list, row(2));
        assert_eq!(list.selected(), vec![1, 3]);
        modifiers::set(Modifiers::default());
        assert_eq!(selects.get(), 3);
        click(&list, row(5));
        click(&list, row(5));
        assert_eq!(activated.get(), Some(5));
        assert!(list.0.rows.visible().len() < 20, "only visible rows are drawn");
    }

    #[test]
    fn keyboard_moves_and_enter_activates() {
        let list = ListView::new(["a", "b", "c"]);
        let activated = Rc::new(Cell::new(None));
        let a = activated.clone();
        list.on_activate(move |_, i| a.set(Some(i)));
        list.key(&Key::Down);
        list.key(&Key::Down);
        assert_eq!(list.selected(), vec![1]);
        list.key(&Key::End);
        list.key(&Key::Enter);
        assert_eq!(activated.get(), Some(2));
        list.set_items(["x"]);
        assert!(list.selected().is_empty());
    }
}
