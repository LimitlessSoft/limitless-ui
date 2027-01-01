use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessNode, AccessRole};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Sizing, Widget, WidgetBase};

use super::chart_kit::{fade, percent, plain_format, rect, small_font, Format};

type ClickFn = Box<dyn FnMut(&BarList, &str, f32)>;

/// Width used for `Sizing::Fit`, or when the parent offers unlimited room.
const NATURAL_W: f32 = 360.0;
/// Space above and below a name inside its bar.
const ROW_PAD: f32 = 6.0;
const ROW_GAP: f32 = 6.0;
/// Space between a bar's start and its name.
const NAME_PAD: f32 = 8.0;
/// Space between the longest bar and the value column.
const VALUE_GAP: f32 = 16.0;

#[derive(Clone, Debug, PartialEq)]
struct Item {
    name: String,
    value: f32,
    color: Option<Color>,
}

/// Rows of named values, each with a horizontal bar as long as its share
/// of the largest value: the name sits on the bar, the value at the right.
/// Good for rankings, e.g. visits per page.
///
/// ```ignore
/// let list = BarList::new()
///     .item("/home", 843.0)
///     .item("/pricing", 384.0)
///     .item("/blog", 109.0);
/// ```
///
/// Rows are sorted from largest to smallest unless `.sort(false)`.
/// `.max_rows(n)` shows only the first rows (with a note of how many are
/// left out), `.show_share(true)` adds each row's share of the total, and
/// `on_click` hears which row was clicked.
/// Width: `Sizing::Fill` (default), `Sizing::Fixed(px)` or `Sizing::Fit`
/// (360); the height fits the rows.
///
/// Cloning gives another handle to the same list, not a copy.
#[derive(Clone)]
pub struct BarList(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    items: RefCell<Vec<Item>>,
    color: Cell<Option<Color>>,
    sort: Cell<bool>,
    format: RefCell<Format>,
    width: Cell<Sizing>,
    max_rows: Cell<Option<usize>>,
    share: Cell<bool>,
    on_click: RefCell<Option<ClickFn>>,
    /// Row height from the last layout, for clicks.
    row_h_cache: Cell<f32>,
}

impl Default for BarList {
    fn default() -> Self {
        Self::new()
    }
}

impl BarList {
    pub fn new() -> Self {
        BarList(Rc::new(Inner {
            base: WidgetBase::default(),
            items: RefCell::new(Vec::new()),
            color: Cell::new(None),
            sort: Cell::new(true),
            format: RefCell::new(plain_format()),
            width: Cell::new(Sizing::Fill),
            max_rows: Cell::new(None),
            share: Cell::new(false),
            on_click: RefCell::new(None),
            row_h_cache: Cell::new(0.0),
        }))
    }

    pub fn width(self, sizing: Sizing) -> Self {
        self.0.width.set(sizing);
        self
    }

    /// Add a row, for building.
    pub fn item(self, name: impl Into<String>, value: f32) -> Self {
        self.add_item(name, value, None);
        self
    }

    /// Add a row with its own bar color.
    pub fn item_colored(self, name: impl Into<String>, value: f32, color: Color) -> Self {
        self.add_item(name, value, Some(color));
        self
    }

    /// Color of every bar without its own (default: the theme accent).
    /// Bars are drawn see-through so the names stay readable.
    pub fn color(self, color: Color) -> Self {
        self.0.color.set(Some(color));
        self
    }

    /// Show rows from largest to smallest value (default true), or in the
    /// order they were added.
    pub fn sort(self, sort: bool) -> Self {
        self.0.sort.set(sort);
        self
    }

    /// How values are written, e.g. `|v| format!("${v:.0}")`.
    pub fn format(self, f: impl Fn(f32) -> String + 'static) -> Self {
        *self.0.format.borrow_mut() = Rc::new(f);
        self
    }

    /// Show at most `n` rows; a note under them says how many more there are.
    pub fn max_rows(self, n: usize) -> Self {
        self.0.max_rows.set(Some(n));
        self
    }

    /// Show each row's share of the total next to its value (default false).
    pub fn show_share(self, show: bool) -> Self {
        self.0.share.set(show);
        self
    }

    /// What to do when a row is clicked. The function gets this list and
    /// the row's name and value.
    pub fn on_click(&self, f: impl FnMut(&BarList, &str, f32) + 'static) {
        *self.0.on_click.borrow_mut() = Some(Box::new(f));
    }

    pub fn add_item(&self, name: impl Into<String>, value: f32, color: Option<Color>) {
        self.0.items.borrow_mut().push(Item { name: name.into(), value, color });
    }

    /// Replace every row, e.g. with fresh data.
    pub fn set_items<S: Into<String>>(&self, items: impl IntoIterator<Item = (S, f32)>) {
        *self.0.items.borrow_mut() =
            items.into_iter().map(|(name, value)| Item { name: name.into(), value, color: None }).collect();
    }

    pub fn clear(&self) {
        self.0.items.borrow_mut().clear();
    }

    /// The rows in display order (all of them, also those past `max_rows`).
    fn all_rows(&self) -> Vec<Item> {
        let mut rows = self.0.items.borrow().clone();
        if self.0.sort.get() {
            rows.sort_by(|a, b| b.value.total_cmp(&a.value));
        }
        rows
    }

    /// The rows shown, and how many are left out.
    fn rows(&self) -> Vec<Item> {
        let mut rows = self.all_rows();
        rows.truncate(self.0.max_rows.get().unwrap_or(usize::MAX));
        rows
    }

    fn left_out(&self) -> usize {
        self.0.items.borrow().len().saturating_sub(self.0.max_rows.get().unwrap_or(usize::MAX))
    }

    /// The text in the value column.
    fn value_text(&self, item: &Item, total: f32) -> String {
        let value = (self.0.format.borrow())(item.value);
        if self.0.share.get() {
            format!("{value}  {}", percent(item.value.max(0.0), total))
        } else {
            value
        }
    }

    fn total(&self) -> f32 {
        self.0.items.borrow().iter().map(|i| i.value).filter(|v| v.is_finite() && *v > 0.0).sum()
    }

    /// The row at `p`, by its place in `rows()`.
    fn row_at(&self, p: Point) -> Option<usize> {
        let r = self.rect();
        if !r.contains(p) {
            return None;
        }
        let row_h = self.0.row_h_cache.get();
        let n = ((p.y - r.y) / (row_h + ROW_GAP)) as usize;
        let inside = (p.y - r.y) - n as f32 * (row_h + ROW_GAP) <= row_h;
        (inside && n < self.rows().len()).then_some(n)
    }

    fn fire_click(&self, name: &str, value: f32) {
        let Some(mut f) = self.0.on_click.borrow_mut().take() else { return };
        f(self, name, value);
        let mut slot = self.0.on_click.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }

    fn row_h(text: &Text) -> f32 {
        text.line_height(theme::current().font_size) + 2.0 * ROW_PAD
    }
}

impl Widget for BarList {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let items = self.0.items.borrow();
        let mut order: Vec<usize> = (0..items.len()).collect();
        if self.0.sort.get() {
            order.sort_by(|&a, &b| items[b].value.total_cmp(&items[a].value));
        }
        let (r, h, total) = (self.rect(), self.0.row_h_cache.get(), self.total());
        let mut node = AccessNode::new(AccessRole::List);
        for (n, &i) in order.iter().take(self.0.max_rows.get().unwrap_or(usize::MAX)).enumerate() {
            let mut part = AccessNode::new(AccessRole::ListItem)
                .name(&items[i].name)
                .value(self.value_text(&items[i], total))
                .rect(rect(r.x, r.y + n as f32 * (h + ROW_GAP), r.w, h))
                .position(n, items.len());
            part.clickable = self.0.on_click.borrow().is_some();
            node.push_part(i as u64, part);
        }
        Some(node)
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let n = self.rows().len();
        self.0.row_h_cache.set(Self::row_h(text));
        let w = match self.0.width.get() {
            Sizing::Fill if constraints.max.w.is_finite() => constraints.max.w,
            Sizing::Fixed(v) => v,
            _ => NATURAL_W,
        };
        let mut h = n as f32 * (Self::row_h(text) + ROW_GAP) - if n > 0 { ROW_GAP } else { 0.0 };
        if self.left_out() > 0 {
            h += ROW_GAP + text.line_height(small_font());
        }
        let size = constraints.constrain(Size::new(w, h));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let theme = theme::current();
        let r = self.rect();
        let rows = self.rows();
        let text = canvas.text();
        let font = theme.font_size;
        let lh = text.line_height(font);
        let row_h = Self::row_h(text);

        let total = self.total();
        let values: Vec<String> = rows.iter().map(|i| self.value_text(i, total)).collect();
        let value_w = values.iter().map(|v| text.measure(v, font).w).fold(0.0, f32::max);
        let bar_room = (r.w - value_w - VALUE_GAP).max(0.0);
        let max = rows.iter().map(|i| i.value).filter(|v| v.is_finite()).fold(0.0, f32::max);
        let base_color = self.0.color.get().unwrap_or(theme.accent);

        canvas.with_clip(r, |canvas| {
            for (n, (item, value)) in rows.iter().zip(&values).enumerate() {
                let y = r.y + n as f32 * (row_h + ROW_GAP);
                let row = rect(r.x, y, r.w, row_h);
                let hover = input.mouse.is_some_and(|m| row.contains(m) && r.contains(m));
                if hover {
                    canvas.fill_rounded_rect(row, theme.radius, fade(theme.hover, 0.35));
                }
                let share = if max > 0.0 && item.value > 0.0 { item.value / max } else { 0.0 };
                let bar_w = (bar_room * share).max(if share > 0.0 { 2.0 } else { 0.0 });
                let color = item.color.unwrap_or(base_color);
                let bar = rect(r.x, y, bar_w, row_h);
                canvas.fill_rounded_rect(bar, theme.radius, fade(color, if hover { 0.55 } else { 0.35 }));

                let ty = y + (row_h - lh) / 2.0;
                canvas.draw_text(&item.name, Point::new(r.x + NAME_PAD, ty), font, theme.text);
                let vw = text.measure(value, font).w;
                canvas.draw_text(value, Point::new(r.x + r.w - vw, ty), font, theme.text);
            }
            let more = self.left_out();
            if more > 0 {
                let y = r.y + rows.len() as f32 * (row_h + ROW_GAP);
                let note = format!("and {more} more");
                canvas.draw_text(&note, Point::new(r.x + NAME_PAD, y), small_font(), theme.text_dim);
            }
        });
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        if self.0.on_click.borrow().is_none() {
            return;
        }
        let (Some(a), Some(b)) = (self.row_at(press), self.row_at(release)) else { return };
        if a != b {
            return;
        }
        if let Some(item) = self.rows().into_iter().nth(b) {
            let list = self.clone();
            out.push(Box::new(move || list.fire_click(&item.name, item.value)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_sorted_largest_first_unless_asked_not_to() {
        let list = BarList::new().item("a", 1.0).item("b", 3.0).item("c", 2.0);
        let names = |l: &BarList| l.rows().into_iter().map(|i| i.name).collect::<Vec<_>>();
        assert_eq!(names(&list), ["b", "c", "a"]);
        let list = list.sort(false);
        assert_eq!(names(&list), ["a", "b", "c"]);
        list.set_items([("x", 5.0)]);
        assert_eq!(names(&list), ["x"]);
    }

    #[test]
    fn max_rows_keeps_the_first_rows() {
        let list = BarList::new().item("a", 1.0).item("b", 3.0).item("c", 2.0).max_rows(2).show_share(true);
        assert_eq!(list.rows().len(), 2);
        assert_eq!(list.left_out(), 1);
        let first = &list.rows()[0];
        assert_eq!(list.value_text(first, list.total()), "3  50%");
    }
}
