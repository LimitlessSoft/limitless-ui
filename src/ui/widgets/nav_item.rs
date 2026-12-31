use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::color::Color;
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessNode, AccessRole};
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Key, Widget, WidgetBase};
use crate::ui::widgets::button::stroke_rounded_rect;
use crate::ui::widgets::display_kit;

/// Space left and right of the content, and above and below the text.
const PAD_X: f32 = 14.0;
const PAD_Y: f32 = 10.0;
/// Size of the icon, and the gap between it and the text.
const ICON: f32 = 16.0;
const GAP: f32 = 10.0;

type ClickFn = Box<dyn FnMut(&NavItem)>;

/// The colors of a [`NavItem`], for a sidebar that doesn't look like the
/// rest of the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavColors {
    pub text: Color,
    /// Background under the pointer or with the keyboard focus.
    pub hover: Color,
    /// Background of the selected item.
    pub selected: Color,
    /// Text on `selected`.
    pub selected_text: Color,
}

impl NavColors {
    /// The colors the current theme gives.
    pub fn from_theme() -> Self {
        let t = theme::current();
        NavColors { text: t.text, hover: t.hover, selected: t.accent, selected_text: t.on_accent }
    }
}

/// An entry in a sidebar that opens a page of the app. It is as wide as it
/// may be, and the one whose page is open is `selected`:
///
/// ```ignore
/// let side = Stack::vertical().width(Sizing::Fixed(200.0)).spacing(4.0);
/// let home = NavItem::new("Home").icon(Icon::Layout).selected(true);
/// home.on_click(|item| { item.set_selected(true); /* show the page */ });
/// side.add(&home);
/// ```
///
/// Clicking doesn't select it by itself, as only the app knows whether the
/// page did change. With the keyboard, Tab goes to it and Enter or Space
/// opens it. A name that doesn't fit ends in "…".
///
/// Cloning gives another handle to the same item, not a copy.
#[derive(Clone)]
pub struct NavItem(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    text: RefCell<String>,
    icon: Cell<Option<Icon>>,
    selected: Cell<bool>,
    /// `None`: the theme's.
    colors: Cell<Option<NavColors>>,
    on_click: RefCell<Option<ClickFn>>,
}

impl NavItem {
    pub fn new(text: impl Into<String>) -> Self {
        NavItem(Rc::new(Inner {
            base: WidgetBase::default(),
            text: RefCell::new(text.into()),
            icon: Cell::new(None),
            selected: Cell::new(false),
            colors: Cell::new(None),
            on_click: RefCell::new(None),
        }))
    }

    /// Show an icon before the text.
    pub fn icon(self, icon: Icon) -> Self {
        self.0.icon.set(Some(icon));
        self
    }

    /// Whether its page is the one that is open (default false).
    pub fn selected(self, on: bool) -> Self {
        self.set_selected(on);
        self
    }

    /// Colors of its own, instead of the theme's.
    pub fn colors(self, colors: NavColors) -> Self {
        self.0.colors.set(Some(colors));
        self
    }

    pub fn set_selected(&self, on: bool) {
        self.0.selected.set(on);
    }

    pub fn is_selected(&self) -> bool {
        self.0.selected.get()
    }

    pub fn text(&self) -> String {
        self.0.text.borrow().clone()
    }

    pub fn set_text(&self, text: impl Into<String>) {
        *self.0.text.borrow_mut() = text.into();
    }

    /// Runs when the item is clicked, or opened with the keyboard.
    pub fn on_click(&self, f: impl FnMut(&NavItem) + 'static) {
        *self.0.on_click.borrow_mut() = Some(Box::new(f));
    }

    fn open(&self) {
        // Taken out while it runs, so it may set another.
        let Some(mut f) = self.0.on_click.borrow_mut().take() else { return };
        f(self);
        self.0.on_click.borrow_mut().get_or_insert(f);
    }

    fn icon_room(&self) -> f32 {
        if self.0.icon.get().is_some() {
            ICON + GAP
        } else {
            0.0
        }
    }
}

impl Widget for NavItem {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        Some(AccessNode::new(AccessRole::Link).name(self.text()).selected(self.is_selected()).clickable())
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let font = theme::current().font_size;
        let w = if constraints.max.w.is_finite() {
            constraints.max.w
        } else {
            text.measure(&self.0.text.borrow(), font).w + self.icon_room() + 2.0 * PAD_X
        };
        let size = constraints.constrain(Size::new(w, text.line_height(font) + 2.0 * PAD_Y));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let r = self.rect();
        let t = theme::current();
        let colors = self.0.colors.get().unwrap_or_else(NavColors::from_theme);
        let (selected, focus) = (self.is_selected(), self.has_focus());
        if selected {
            canvas.fill_rounded_rect(r, t.radius, colors.selected);
        } else if focus || input.mouse.is_some_and(|p| r.contains(p)) {
            canvas.fill_rounded_rect(r, t.radius, colors.hover);
        }
        let color = if selected { colors.selected_text } else { colors.text };
        if focus {
            stroke_rounded_rect(canvas, r, t.radius, 1.0, color);
        }
        let mut x = r.x + PAD_X;
        if let Some(icon) = self.0.icon.get() {
            let at = Point::new(x, r.y + (r.h - ICON) / 2.0);
            icons::draw(canvas, icon, Rect::new(at, Size::new(ICON, ICON)), color);
            x += ICON + GAP;
        }
        let room = (r.x + r.w - PAD_X - x).max(0.0);
        let shown = display_kit::ellipsize(canvas.text(), &self.0.text.borrow(), t.font_size, room);
        let y = r.y + (r.h - canvas.text().line_height(t.font_size)) / 2.0;
        canvas.with_clip(r, |canvas| canvas.draw_text(&shown, Point::new(x, y), t.font_size, color));
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let r = self.rect();
        if r.contains(press) && r.contains(release) {
            let me = self.clone();
            out.push(Box::new(move || me.open()));
        }
    }

    fn key(&self, key: &Key) -> bool {
        let press = matches!(key, Key::Enter) || *key == Key::Text(" ".into());
        if press {
            self.open();
        }
        press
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

    fn font() -> Text {
        Text::from_bytes(include_bytes!("../../../tests/fonts/DejaVuSans.ttf").to_vec()).unwrap()
    }

    #[test]
    fn opens_with_the_mouse_and_the_keyboard() {
        let item = NavItem::new("Home").icon(Icon::Layout);
        let size = item.layout(&font(), Point::ZERO, Constraints::loose(Size::new(200.0, 500.0)));
        assert_eq!(size.w, 200.0, "as wide as it may be");
        assert!(size.h < 60.0);

        let opened = Rc::new(Cell::new(0));
        let n = opened.clone();
        item.on_click(move |item| {
            n.set(n.get() + 1);
            item.set_selected(true);
        });
        let (inside, outside) = (Point::new(20.0, 10.0), Point::new(20.0, 400.0));
        let press = |from, to| {
            let mut todo: Vec<Action> = Vec::new();
            item.click(from, to, &mut todo);
            todo.into_iter().for_each(|f| f());
        };
        press(inside, outside);
        assert_eq!(opened.get(), 0, "let go somewhere else");
        press(inside, inside);
        assert_eq!(opened.get(), 1);
        assert!(item.is_selected());
        assert!(item.key(&Key::Enter) && item.key(&Key::Text(" ".into())));
        assert!(!item.key(&Key::Down));
        assert_eq!(opened.get(), 3);
    }

    #[test]
    fn the_handler_may_be_replaced_while_it_runs() {
        let item = NavItem::new("Home");
        let opened = Rc::new(Cell::new(0));
        let n = opened.clone();
        item.on_click(move |item| {
            let n = n.clone();
            item.on_click(move |_| n.set(n.get() + 10));
        });
        item.key(&Key::Enter);
        item.key(&Key::Enter);
        assert_eq!(opened.get(), 10);
    }
}
