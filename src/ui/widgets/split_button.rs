use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::button::{paint_look, stroke_rounded_rect, ButtonVariant, ControlSize, DISABLED_OPACITY};
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessNode, AccessRole};
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Key, Widget, WidgetBase};
use crate::ui::widgets::Menu;

/// Space between the icon and the text.
const ICON_GAP: f32 = 6.0;

type ClickFn = Box<dyn FnMut(&SplitButton)>;

/// A button with a small arrow part at its right. Clicking the main part
/// runs `on_click`; clicking the arrow opens a menu of related actions
/// below it.
///
/// ```ignore
/// let save = SplitButton::new("Save")
///     .variant(ButtonVariant::Primary)
///     .menu(Menu::new()
///         .item(MenuItem::new("Save as…").on_click(|| println!("save as")))
///         .item(MenuItem::new("Save all").on_click(|| println!("save all"))));
/// save.on_click(|_| println!("save"));
/// ```
///
/// While focused, Space or Enter clicks the main part and Down opens the
/// menu.
///
/// Cloning gives another handle to the same button, not a copy.
#[derive(Clone)]
pub struct SplitButton(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    text: RefCell<String>,
    icon: Cell<Option<Icon>>,
    menu: RefCell<Option<Menu>>,
    variant: Cell<ButtonVariant>,
    size: Cell<ControlSize>,
    enabled: Cell<bool>,
    on_click: RefCell<Option<ClickFn>>,
    text_size: Cell<Size>,
    /// Width of the arrow part from the last layout.
    arrow_w: Cell<f32>,
}

impl SplitButton {
    pub fn new(text: impl Into<String>) -> Self {
        SplitButton(Rc::new(Inner {
            base: WidgetBase::default(),
            text: RefCell::new(text.into()),
            icon: Cell::new(None),
            menu: RefCell::new(None),
            variant: Cell::new(ButtonVariant::Default),
            size: Cell::new(ControlSize::Medium),
            enabled: Cell::new(true),
            on_click: RefCell::new(None),
            text_size: Cell::new(Size::default()),
            arrow_w: Cell::new(0.0),
        }))
    }

    /// The menu the arrow opens.
    pub fn menu(self, menu: Menu) -> Self {
        self.set_menu(Some(menu));
        self
    }

    pub fn set_menu(&self, menu: Option<Menu>) {
        let old = self.0.menu.replace(menu);
        drop(old);
    }

    /// Show `icon` before the text.
    pub fn with_icon(self, icon: Icon) -> Self {
        self.0.icon.set(Some(icon));
        self
    }

    /// How it looks (default `ButtonVariant::Default`).
    pub fn variant(self, variant: ButtonVariant) -> Self {
        self.0.variant.set(variant);
        self
    }

    /// Small, medium (default) or large.
    pub fn size(self, size: ControlSize) -> Self {
        self.0.size.set(size);
        self
    }

    /// Start enabled (default) or disabled.
    pub fn enabled(self, enabled: bool) -> Self {
        self.0.enabled.set(enabled);
        self
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.0.enabled.set(enabled);
        if !enabled && self.has_focus() {
            self.window().clear_focus();
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.0.enabled.get()
    }

    pub fn text(&self) -> String {
        self.0.text.borrow().clone()
    }

    pub fn set_text(&self, text: impl Into<String>) {
        *self.0.text.borrow_mut() = text.into();
    }

    /// What to do when the main part is clicked.
    pub fn on_click(&self, f: impl FnMut(&SplitButton) + 'static) {
        *self.0.on_click.borrow_mut() = Some(Box::new(f));
    }

    /// Open the menu below the button, as clicking the arrow does.
    pub fn open_menu(&self) {
        let menu = self.0.menu.borrow().clone();
        if let Some(menu) = menu {
            menu.open_below(self);
        }
    }

    fn fire(&self) {
        if !self.is_enabled() {
            return;
        }
        // Take the handler out while it runs, so it may call `on_click` itself.
        let Some(mut f) = self.0.on_click.borrow_mut().take() else {
            return;
        };
        f(self);
        let mut slot = self.0.on_click.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }

    /// The main part and the arrow part, from the last layout.
    fn parts(&self) -> (Rect, Rect) {
        let r = self.rect();
        let arrow_w = self.0.arrow_w.get().min(r.w);
        let main = Rect::new(r.origin(), Size::new(r.w - arrow_w, r.h));
        let arrow = Rect::new(Point::new(r.x + r.w - arrow_w, r.y), Size::new(arrow_w, r.h));
        (main, arrow)
    }

    fn paint_all(&self, canvas: &mut Canvas, input: &Input, live: bool) {
        let t = theme::current();
        let size = self.0.size.get();
        let rect = self.rect();
        let variant = self.0.variant.get();
        let radius = t.radius;
        let (main, arrow) = self.parts();
        let menu_open = self.0.menu.borrow().as_ref().is_some_and(Menu::is_open);
        let state = |part: Rect| {
            let hover = live && input.mouse.is_some_and(|p| part.contains(p));
            let pressed = hover && input.pressed_at.is_some_and(|p| part.contains(p));
            (hover, pressed)
        };
        let (main_hover, main_pressed) = state(main);
        let (arrow_hover, arrow_pressed) = state(arrow);
        let base = variant.look(false, false);
        paint_look(canvas, rect, radius, &base);
        for (part, hover, pressed) in
            [(main, main_hover, main_pressed), (arrow, arrow_hover, arrow_pressed || menu_open)]
        {
            let look = variant.look(hover, pressed);
            if (hover || pressed) && look.bg.a > 0 {
                canvas.with_clip(part, |canvas| canvas.fill_rounded_rect(rect, radius, look.bg));
            }
        }
        let fg = base.fg;
        if self.has_focus() {
            stroke_rounded_rect(canvas, rect.inset(2.0), (radius - 2.0).max(0.0), 1.0, fg);
        }

        // Divider between the parts.
        let divider = Rect::new(Point::new(arrow.x - 0.5, rect.y + 6.0), Size::new(1.0, (rect.h - 12.0).max(0.0)));
        canvas.fill_rect(divider, base.edge.unwrap_or(t.background));

        // Icon and text, centered in the main part.
        let icon_side = size.icon();
        let text_size = self.0.text_size.get();
        let has_icon = self.0.icon.get().is_some();
        let content_w = text_size.w + if has_icon { icon_side + ICON_GAP } else { 0.0 };
        let mut x = main.x + (main.w - content_w) / 2.0;
        if let Some(icon) = self.0.icon.get() {
            let area = Rect::new(Point::new(x, main.y + (main.h - icon_side) / 2.0), Size::new(icon_side, icon_side));
            icons::draw(canvas, icon, area, fg);
            x += icon_side + ICON_GAP;
        }
        let pos = Point::new(x, main.y + (main.h - text_size.h) / 2.0);
        canvas.draw_text(&self.0.text.borrow(), pos, size.font(), fg);

        let chevron = Rect::new(
            Point::new(arrow.x + (arrow.w - icon_side) / 2.0, arrow.y + (arrow.h - icon_side) / 2.0),
            Size::new(icon_side, icon_side),
        );
        icons::draw(canvas, Icon::ChevronDown, chevron, fg);
    }
}

impl Widget for SplitButton {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let (main, arrow) = self.parts();
        let off = !self.is_enabled();
        let icon = self.0.icon.get().map(|icon| format!("{icon:?}")).unwrap_or_default();
        let text = self.text();
        let button = AccessNode::new(AccessRole::Button)
            .name(if text.is_empty() { icon } else { text })
            .rect(main)
            .disabled(off)
            .active(true)
            .focusable()
            .clickable();
        let more = AccessNode::new(AccessRole::Button)
            .name("More")
            .rect(arrow)
            .disabled(off)
            .expanded(self.0.menu.borrow().as_ref().is_some_and(Menu::is_open))
            .clickable();
        Some(AccessNode::new(AccessRole::Group).disabled(off).part(0, button).part(1, more))
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let size = self.0.size.get();
        let (pad_x, pad_y) = size.padding();
        let m = text.measure(&self.0.text.borrow(), size.font());
        self.0.text_size.set(m);
        let icon = if self.0.icon.get().is_some() { size.icon() + ICON_GAP } else { 0.0 };
        let arrow_w = size.icon() + 2.0 * pad_y + 4.0;
        self.0.arrow_w.set(arrow_w);
        let natural = Size::new(icon + m.w + 2.0 * pad_x + arrow_w, m.h + 2.0 * pad_y);
        let size = constraints.constrain(natural);
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        if self.is_enabled() {
            self.paint_all(canvas, input, true);
        } else {
            canvas.with_opacity(DISABLED_OPACITY, |canvas| self.paint_all(canvas, input, false));
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        if !self.is_enabled() {
            return;
        }
        let (main, arrow) = self.parts();
        let this = self.clone();
        if main.contains(press) && main.contains(release) {
            out.push(Box::new(move || this.fire()));
        } else if arrow.contains(press) && arrow.contains(release) {
            out.push(Box::new(move || this.open_menu()));
        }
    }

    /// Space or Enter clicks the main part; Down opens the menu.
    fn key(&self, key: &Key) -> bool {
        if !self.is_enabled() {
            return false;
        }
        match key {
            Key::Enter => self.fire(),
            Key::Text(s) if s == " " => self.fire(),
            Key::Down => self.open_menu(),
            _ => return false,
        }
        true
    }

    fn focusable(&self) -> bool {
        self.is_enabled()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use crate::prelude::*;

    #[test]
    fn main_part_clicks_and_arrow_does_not() {
        let Ok(text) = Text::load_default() else { return };
        let count = Rc::new(Cell::new(0));
        let button = SplitButton::new("Save").menu(Menu::new().item(MenuItem::new("Save as")));
        let c = count.clone();
        button.on_click(move |_| c.set(c.get() + 1));
        let size = button.layout(&text, Point::ZERO, Constraints::loose(Size::new(500.0, 100.0)));
        let click = |x: f32| {
            let p = Point::new(x, size.h / 2.0);
            let mut out = Vec::new();
            button.click(p, p, &mut out);
            out.into_iter().for_each(|a| a());
        };
        click(4.0);
        assert_eq!(count.get(), 1);
        click(size.w - 4.0); // the arrow: opens the menu (no window here)
        assert_eq!(count.get(), 1);
        assert!(button.key(&Key::Enter));
        assert_eq!(count.get(), 2);

        let off = SplitButton::new("x").enabled(false);
        assert!(!off.key(&Key::Enter));
        assert!(!off.focusable());
    }
}
