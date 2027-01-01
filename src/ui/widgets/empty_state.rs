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
use crate::ui::widgets::display_kit;

/// Space inside the edge.
const PAD: f32 = 24.0;
/// Size of the circle behind the icon, and of the icon.
const BUBBLE: f32 = 56.0;
const ICON: f32 = 26.0;
/// Space between the icon, title, description and buttons.
const GAP: f32 = 10.0;
/// Widest the text gets when the container sets no limit.
const MAX_W: f32 = 380.0;
/// Action button height, the space around its text, between buttons.
const BUTTON_H: f32 = 32.0;
const BUTTON_PAD: f32 = 14.0;
const BUTTON_GAP: f32 = 8.0;
/// Dashed border: dash length and gap.
const DASH: f32 = 6.0;
const DASH_GAP: f32 = 4.0;

type ActionFn = Rc<RefCell<Box<dyn FnMut(&EmptyState)>>>;

struct Button {
    label: String,
    run: ActionFn,
    rect: Cell<Rect>,
}

/// What to show where a list, table or search has nothing yet: an icon,
/// a title, a short explanation and buttons to get started, centered.
///
/// ```ignore
/// let empty = EmptyState::new("No projects yet")
///     .icon(Icon::Layers)
///     .description("Projects you create or are invited to show up here.")
///     .action("New project", |_| println!("create"))
///     .action("Import", |_| println!("import"));
/// ```
///
/// `bordered(true)` draws a dashed outline, e.g. for a drop zone. The
/// first button is focused with Tab and pressed with Enter.
///
/// Cloning gives another handle to the same widget, not a copy.
#[derive(Clone)]
pub struct EmptyState(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    title: RefCell<String>,
    description: RefCell<String>,
    icon: Cell<Option<Icon>>,
    bordered: Cell<bool>,
    buttons: RefCell<Vec<Button>>,
    // From `layout`:
    lines: RefCell<Vec<String>>,
}

impl EmptyState {
    pub fn new(title: impl Into<String>) -> Self {
        EmptyState(Rc::new(Inner {
            base: WidgetBase::default(),
            title: RefCell::new(title.into()),
            description: RefCell::new(String::new()),
            icon: Cell::new(Some(Icon::Layers)),
            bordered: Cell::new(false),
            buttons: RefCell::new(Vec::new()),
            lines: RefCell::new(Vec::new()),
        }))
    }

    /// Dim text under the title; wraps.
    pub fn description(self, text: impl Into<String>) -> Self {
        self.set_description(text);
        self
    }

    /// The icon above the title (default `Icon::Layers`).
    pub fn icon(self, icon: Icon) -> Self {
        self.0.icon.set(Some(icon));
        self
    }

    /// No icon.
    pub fn no_icon(self) -> Self {
        self.0.icon.set(None);
        self
    }

    /// A dashed outline around it.
    pub fn bordered(self, on: bool) -> Self {
        self.0.bordered.set(on);
        self
    }

    /// Add a button that runs `f`; the first is filled, the others outlined.
    pub fn action(self, label: impl Into<String>, f: impl FnMut(&EmptyState) + 'static) -> Self {
        self.0.buttons.borrow_mut().push(Button {
            label: label.into(),
            run: Rc::new(RefCell::new(Box::new(f))),
            rect: Cell::new(Rect::default()),
        });
        self
    }

    pub fn set_title(&self, title: impl Into<String>) {
        *self.0.title.borrow_mut() = title.into();
    }

    pub fn set_description(&self, text: impl Into<String>) {
        *self.0.description.borrow_mut() = text.into();
    }

    /// Run button `index` as a click does; false if there is none.
    pub fn run_action(&self, index: usize) -> bool {
        let run = self.0.buttons.borrow().get(index).map(|b| b.run.clone());
        match run {
            Some(run) => {
                if let Ok(mut f) = run.try_borrow_mut() {
                    f(self);
                }
                true
            }
            None => false,
        }
    }

    fn fonts() -> (f32, f32) {
        let f = theme::current().font_size;
        (f * 1.15, f * 0.92)
    }
}

impl Widget for EmptyState {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let mut node = AccessNode::new(AccessRole::Group)
            .name(self.0.title.borrow().clone())
            .description(self.0.description.borrow().clone());
        for (i, button) in self.0.buttons.borrow().iter().enumerate() {
            let part = AccessNode::new(AccessRole::Button)
                .name(&button.label)
                .rect(button.rect.get())
                .active(i == 0)
                .focusable()
                .clickable();
            node.push_part(i as u64, part);
        }
        Some(node)
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let (title_font, body_font) = Self::fonts();
        let room = if constraints.max.w.is_finite() { constraints.max.w } else { MAX_W + 2.0 * PAD };
        let text_max = (room - 2.0 * PAD).clamp(40.0, MAX_W);
        let title = self.0.title.borrow();
        let title_w = text.measure(&title, title_font).w + display_kit::bold_extra(title_font);
        let description = self.0.description.borrow();
        let lines: Vec<String> = if description.is_empty() {
            Vec::new()
        } else {
            display_kit::wrap_ranges(text, &description, body_font, text_max)
                .into_iter()
                .map(|line| display_kit::wrapped_line(&description, line).into_owned())
                .collect()
        };
        let body_w = lines.iter().map(|l| text.measure(l, body_font).w).fold(0.0, f32::max);
        let buttons = self.0.buttons.borrow();
        let widths: Vec<f32> = buttons.iter().map(|b| text.measure(&b.label, body_font).w + 2.0 * BUTTON_PAD).collect();
        let row_w = widths.iter().sum::<f32>() + BUTTON_GAP * widths.len().saturating_sub(1) as f32;

        let mut h = 0.0;
        if self.0.icon.get().is_some() {
            h += BUBBLE + GAP;
        }
        h += text.line_height(title_font);
        if !lines.is_empty() {
            h += GAP / 2.0 + lines.len() as f32 * text.line_height(body_font);
        }
        if !buttons.is_empty() {
            h += GAP * 1.5 + BUTTON_H;
        }
        let w = title_w.min(text_max).max(body_w).max(row_w).max(BUBBLE) + 2.0 * PAD;
        let size = constraints.constrain(Size::new(w, h + 2.0 * PAD));
        self.0.base.set_rect(Rect::new(origin, size));

        // Buttons centered in a row at the bottom of the content.
        let top = origin.y + (size.h - h) / 2.0;
        let mut x = origin.x + (size.w - row_w) / 2.0;
        let y = top + h - BUTTON_H;
        for (b, w) in buttons.iter().zip(widths) {
            b.rect.set(Rect::new(Point::new(x, y), Size::new(w, BUTTON_H)));
            x += w + BUTTON_GAP;
        }
        *self.0.lines.borrow_mut() = lines;
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let r = self.rect();
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let t = theme::current();
        let (title_font, body_font) = Self::fonts();
        if self.0.bordered.get() {
            dashed_rect(canvas, r, t.border);
        }
        let title_h = canvas.text().line_height(title_font);
        let body_h = canvas.text().line_height(body_font);
        let lines = self.0.lines.borrow();
        let buttons = self.0.buttons.borrow();
        // Content height, to center it vertically.
        let mut h = title_h;
        if self.0.icon.get().is_some() {
            h += BUBBLE + GAP;
        }
        if !lines.is_empty() {
            h += GAP / 2.0 + lines.len() as f32 * body_h;
        }
        if !buttons.is_empty() {
            h += GAP * 1.5 + BUTTON_H;
        }
        let cx = r.x + r.w / 2.0;
        let mut y = r.y + (r.h - h) / 2.0;
        canvas.with_clip(r, |canvas| {
            if let Some(icon) = self.0.icon.get() {
                let bubble = Rect::new(Point::new(cx - BUBBLE / 2.0, y), Size::new(BUBBLE, BUBBLE));
                canvas.fill_rounded_rect(bubble, BUBBLE, t.surface);
                let a = Rect::new(Point::new(cx - ICON / 2.0, y + (BUBBLE - ICON) / 2.0), Size::new(ICON, ICON));
                icons::draw(canvas, icon, a, t.text_dim);
                y += BUBBLE + GAP;
            }
            let title = self.0.title.borrow();
            let shown = display_kit::ellipsize(canvas.text(), &title, title_font, r.w - 2.0 * PAD);
            let w = canvas.text().measure(&shown, title_font).w;
            display_kit::draw_text(canvas, &shown, Point::new(cx - w / 2.0, y), title_font, t.text, true);
            y += title_h;
            if !lines.is_empty() {
                y += GAP / 2.0;
                for line in lines.iter() {
                    let w = canvas.text().measure(line, body_font).w;
                    canvas.draw_text(line, Point::new(cx - w / 2.0, y), body_font, t.text_dim);
                    y += body_h;
                }
            }
            for (i, b) in buttons.iter().enumerate() {
                let br = b.rect.get();
                let over = input.mouse.is_some_and(|p| br.contains(p));
                let radius = t.radius.min(br.h / 2.0);
                let fg = if i == 0 {
                    let bg = if over { t.accent_hover } else { t.accent };
                    canvas.fill_rounded_rect(br, radius, bg);
                    t.on_accent
                } else {
                    if over {
                        canvas.fill_rounded_rect(br, radius, t.hover);
                    }
                    display_kit::ring(canvas, br, radius, 1.0, t.border);
                    t.text
                };
                if i == 0 && self.has_focus() {
                    display_kit::ring(canvas, br.inset(-3.0), radius + 3.0, 2.0, t.accent);
                }
                let w = canvas.text().measure(&b.label, body_font).w;
                let pos = Point::new(br.x + (br.w - w) / 2.0, br.y + (br.h - body_h) / 2.0);
                canvas.draw_text(&b.label, pos, body_font, fg);
            }
        });
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        for (i, b) in self.0.buttons.borrow().iter().enumerate() {
            let br = b.rect.get();
            if br.contains(press) && br.contains(release) {
                let me = self.clone();
                out.push(Box::new(move || {
                    me.run_action(i);
                }));
                return;
            }
        }
    }

    fn key(&self, key: &Key) -> bool {
        matches!(key, Key::Enter) && self.run_action(0)
    }

    fn focusable(&self) -> bool {
        !self.0.buttons.borrow().is_empty()
    }
}

/// A dashed outline just inside `r`.
fn dashed_rect(canvas: &mut Canvas, r: Rect, color: Color) {
    let edge = |canvas: &mut Canvas, horizontal: bool, at: f32, from: f32, to: f32| {
        let mut p = from;
        while p < to {
            let len = DASH.min(to - p);
            let seg = if horizontal {
                Rect::new(Point::new(p, at), Size::new(len, 1.0))
            } else {
                Rect::new(Point::new(at, p), Size::new(1.0, len))
            };
            canvas.fill_rect(seg, color);
            p += DASH + DASH_GAP;
        }
    };
    edge(canvas, true, r.y, r.x, r.x + r.w);
    edge(canvas, true, r.y + r.h - 1.0, r.x, r.x + r.w);
    edge(canvas, false, r.x, r.y, r.y + r.h);
    edge(canvas, false, r.x + r.w - 1.0, r.y, r.y + r.h);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lays_out_and_runs_actions() {
        let Ok(text) = Text::load_default() else { return };
        let hits = Rc::new(Cell::new(0));
        let h = hits.clone();
        let empty = EmptyState::new("Nothing here")
            .description("A long explanation that should wrap onto more than one line when narrow.")
            .action("Create", move |_| h.set(h.get() + 1));
        let size = empty.layout(&text, Point::ZERO, Constraints::loose(Size::new(240.0, 800.0)));
        assert!(size.w <= 240.0);
        assert!(empty.0.lines.borrow().len() > 1);
        let b = empty.0.buttons.borrow()[0].rect.get();
        assert!(b.y + b.h <= size.h);
        let mid = Point::new(b.x + b.w / 2.0, b.y + b.h / 2.0);
        let mut out = Vec::new();
        empty.click(mid, mid, &mut out);
        for a in out {
            a();
        }
        assert!(empty.key(&Key::Enter));
        assert_eq!(hits.get(), 2);
        assert!(!EmptyState::new("x").focusable());
    }
}
