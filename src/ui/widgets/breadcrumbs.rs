use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessNode, AccessRole};
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Widget, WidgetBase};
use crate::ui::widgets::display_kit::{self, ELLIPSIS};

/// Space left and right of each item's text (its hover area).
const PAD_X: f32 = 4.0;
/// Size of the chevron between items, and of the first item's icon.
const SEP_ICON: f32 = 12.0;
const ICON: f32 = 15.0;
/// Space on both sides of a separator.
const SEP_GAP: f32 = 4.0;

type NavigateFn = Box<dyn FnMut(&Breadcrumbs, usize)>;

/// One thing drawn in the trail.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    /// Item `i`.
    Item(usize),
    /// "…" standing for the items `max_items` hides; a click shows them.
    More,
}

/// The path to where the user is, e.g. "Home › Projects › Website".
/// Every item but the last (the current page) is a link: clicking it runs
/// `on_navigate` with its index and, unless `trim_on_click(false)`, drops
/// the items after it.
///
/// ```ignore
/// let path = Breadcrumbs::new(&["Home", "Projects", "Website", "Settings"])
///     .home_icon(Icon::Layout)
///     .max_items(3);           // Home › … › Website › Settings
/// path.on_navigate(|_, i| println!("go to level {i}"));
/// path.push("Members");
/// ```
///
/// Cloning gives another handle to the same trail, not a copy.
#[derive(Clone)]
pub struct Breadcrumbs(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    items: RefCell<Vec<String>>,
    /// `Some`: drawn between items instead of a chevron, e.g. "/".
    separator: RefCell<Option<String>>,
    home_icon: Cell<Option<Icon>>,
    /// Most items shown; the ones after the first are folded into "…".
    max_items: Cell<Option<usize>>,
    /// The user clicked "…": show everything.
    expanded: Cell<bool>,
    trim_on_click: Cell<bool>,
    on_navigate: RefCell<Option<NavigateFn>>,
    /// Where each part was laid out.
    parts: RefCell<Vec<(Part, Rect)>>,
}

impl Breadcrumbs {
    pub fn new<S: AsRef<str>>(items: &[S]) -> Self {
        Breadcrumbs(Rc::new(Inner {
            base: WidgetBase::default(),
            items: RefCell::new(items.iter().map(|s| s.as_ref().to_string()).collect()),
            separator: RefCell::new(None),
            home_icon: Cell::new(None),
            max_items: Cell::new(None),
            expanded: Cell::new(false),
            trim_on_click: Cell::new(true),
            on_navigate: RefCell::new(None),
            parts: RefCell::new(Vec::new()),
        }))
    }

    /// Text between items instead of the chevron, e.g. "/".
    pub fn separator(self, text: impl Into<String>) -> Self {
        *self.0.separator.borrow_mut() = Some(text.into());
        self
    }

    /// An icon before the first item.
    pub fn home_icon(self, icon: Icon) -> Self {
        self.0.home_icon.set(Some(icon));
        self
    }

    /// Show at most `n` items: the first, "…", and the last `n - 1`.
    /// Clicking "…" shows them all.
    pub fn max_items(self, n: usize) -> Self {
        self.0.max_items.set(Some(n.max(2)));
        self
    }

    /// Whether clicking an item drops the items after it (default true).
    pub fn trim_on_click(self, on: bool) -> Self {
        self.0.trim_on_click.set(on);
        self
    }

    /// Run `f` with the index of the item clicked.
    pub fn on_navigate(&self, f: impl FnMut(&Breadcrumbs, usize) + 'static) {
        *self.0.on_navigate.borrow_mut() = Some(Box::new(f));
    }

    pub fn items(&self) -> Vec<String> {
        self.0.items.borrow().clone()
    }

    pub fn set_items<S: AsRef<str>>(&self, items: &[S]) {
        *self.0.items.borrow_mut() = items.iter().map(|s| s.as_ref().to_string()).collect();
        self.0.expanded.set(false);
    }

    /// Go one level deeper.
    pub fn push(&self, item: impl Into<String>) {
        self.0.items.borrow_mut().push(item.into());
    }

    /// Keep items up to and including `index`.
    pub fn pop_to(&self, index: usize) {
        self.0.items.borrow_mut().truncate(index + 1);
    }

    /// Click item `index` from code: trim (unless turned off) and run
    /// `on_navigate`. The last item (the current page) does nothing.
    pub fn navigate(&self, index: usize) {
        if index + 1 >= self.0.items.borrow().len() {
            return;
        }
        if self.0.trim_on_click.get() {
            self.pop_to(index);
        }
        let Some(mut f) = self.0.on_navigate.borrow_mut().take() else { return };
        f(self, index);
        let mut slot = self.0.on_navigate.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }

    /// What is drawn, in order.
    fn visible(&self) -> Vec<Part> {
        let n = self.0.items.borrow().len();
        match self.0.max_items.get() {
            Some(max) if n > max && !self.0.expanded.get() => {
                let mut parts = vec![Part::Item(0), Part::More];
                parts.extend((n - (max - 1)..n).map(Part::Item));
                parts
            }
            _ => (0..n).map(Part::Item).collect(),
        }
    }

    fn label(&self, part: Part) -> String {
        match part {
            Part::Item(i) => self.0.items.borrow()[i].clone(),
            Part::More => ELLIPSIS.to_string(),
        }
    }

    fn separator_w(&self, text: &Text, font: f32) -> f32 {
        match &*self.0.separator.borrow() {
            Some(s) => text.measure(s, font).w + 2.0 * SEP_GAP,
            None => SEP_ICON + 2.0 * SEP_GAP,
        }
    }

    fn is_current(&self, part: Part) -> bool {
        part == Part::Item(self.0.items.borrow().len().saturating_sub(1))
    }
}

impl Widget for Breadcrumbs {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let mut node = AccessNode::new(AccessRole::Navigation).name("Breadcrumbs");
        let count = self.0.items.borrow().len();
        for &(part, rect) in self.0.parts.borrow().iter() {
            let (key, item) = match part {
                Part::More => (1 << 32, AccessNode::new(AccessRole::Button).name("Show all").clickable()),
                // Not laid out again since the items changed.
                Part::Item(i) if i >= count => continue,
                Part::Item(i) => {
                    let link = AccessNode::new(AccessRole::Link).name(self.label(part));
                    (i as u64, if self.is_current(part) { link.selected(true) } else { link.clickable() })
                }
            };
            node.push_part(key, item.rect(rect));
        }
        Some(node)
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let font = theme::current().font_size;
        let h = text.line_height(font);
        let sep = self.separator_w(text, font);
        let mut x = origin.x;
        let mut parts = Vec::new();
        for (i, part) in self.visible().into_iter().enumerate() {
            if i > 0 {
                x += sep;
            }
            let mut w = text.measure(&self.label(part), font).w + 2.0 * PAD_X;
            if part == Part::Item(0) && self.0.home_icon.get().is_some() {
                w += ICON + 4.0;
            }
            if self.is_current(part) {
                w += display_kit::bold_extra(font);
            }
            parts.push((part, Rect::new(Point::new(x, origin.y), Size::new(w, h))));
            x += w;
        }
        *self.0.parts.borrow_mut() = parts;
        let size = constraints.constrain(Size::new(x - origin.x, h));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let r = self.rect();
        let t = theme::current();
        let font = t.font_size;
        let separator = self.0.separator.borrow();
        canvas.with_clip(r, |canvas| {
            for (i, &(part, pr)) in self.0.parts.borrow().iter().enumerate() {
                if i > 0 {
                    let sx = pr.x - self.separator_w(canvas.text(), font) + SEP_GAP;
                    match &*separator {
                        Some(s) => canvas.draw_text(s, Point::new(sx, pr.y), font, t.text_dim),
                        None => {
                            let a = Rect::new(
                                Point::new(sx, pr.y + (pr.h - SEP_ICON) / 2.0),
                                Size::new(SEP_ICON, SEP_ICON),
                            );
                            icons::draw(canvas, Icon::ChevronRight, a, t.text_dim);
                        }
                    }
                }
                let current = self.is_current(part);
                let over = !current && input.mouse.is_some_and(|p| pr.contains(p));
                let color = if current {
                    t.text
                } else if over {
                    t.accent
                } else {
                    t.text_dim
                };
                let mut x = pr.x + PAD_X;
                if part == Part::Item(0) {
                    if let Some(icon) = self.0.home_icon.get() {
                        let a = Rect::new(Point::new(x, pr.y + (pr.h - ICON) / 2.0), Size::new(ICON, ICON));
                        icons::draw(canvas, icon, a, color);
                        x += ICON + 4.0;
                    }
                }
                let label = self.label(part);
                display_kit::draw_text(canvas, &label, Point::new(x, pr.y), font, color, current);
                if over {
                    let w = canvas.text().measure(&label, font).w;
                    let y = pr.y + canvas.text().ascent(font) + 1.5;
                    canvas.fill_rect(Rect::new(Point::new(x, y), Size::new(w, 1.0)), color);
                }
            }
        });
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let hit =
            self.0.parts.borrow().iter().find(|(_, r)| r.contains(press) && r.contains(release)).map(|&(part, _)| part);
        let me = self.clone();
        match hit {
            Some(Part::More) => out.push(Box::new(move || me.0.expanded.set(true))),
            Some(Part::Item(i)) if !self.is_current(Part::Item(i)) => out.push(Box::new(move || me.navigate(i))),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_and_navigates() {
        let path = Breadcrumbs::new(&["Home", "A", "B", "C", "D"]).max_items(3);
        assert_eq!(path.visible(), [Part::Item(0), Part::More, Part::Item(3), Part::Item(4)]);
        path.0.expanded.set(true);
        assert_eq!(path.visible().len(), 5);

        let seen = Rc::new(Cell::new(None));
        let s = seen.clone();
        path.on_navigate(move |_, i| s.set(Some(i)));
        path.navigate(4); // the current page: nothing
        assert_eq!(seen.get(), None);
        path.navigate(1);
        assert_eq!(seen.get(), Some(1));
        assert_eq!(path.items(), ["Home", "A"]);
        path.push("New");
        assert_eq!(path.items().len(), 3);
    }

    #[test]
    fn click_hits_items() {
        let Ok(text) = Text::load_default() else { return };
        let path = Breadcrumbs::new(&["Home", "Docs", "Page"]).trim_on_click(false);
        let size = path.layout(&text, Point::ZERO, Constraints::loose(Size::new(800.0, 100.0)));
        assert!(size.w > 0.0);
        let docs = path.0.parts.borrow()[1].1;
        let mid = Point::new(docs.x + docs.w / 2.0, docs.y + docs.h / 2.0);
        let hits = Rc::new(Cell::new(0));
        let h = hits.clone();
        path.on_navigate(move |_, i| h.set(i + 10));
        let mut out = Vec::new();
        path.click(mid, mid, &mut out);
        for a in out {
            a();
        }
        assert_eq!(hits.get(), 11);
        assert_eq!(path.items().len(), 3); // not trimmed
    }
}
