use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessNode, AccessRole};
use crate::ui::theme;
use crate::ui::widget::{Constraints, Input, Widget, WidgetBase};

/// Key text size, as a share of the theme's font size.
const TEXT_SCALE: f32 = 0.8;
/// Space left/right and above/below the key's text.
const PAD_X: f32 = 6.0;
const PAD_Y: f32 = 2.0;
/// Height of the key's darker bottom edge.
const EDGE: f32 = 2.0;
/// Space around the "+" between keys.
const JOIN_GAP: f32 = 4.0;

/// A keyboard key or shortcut drawn as key caps, e.g. for "press Ctrl+K"
/// hints in menus, tooltips and help pages.
///
/// ```ignore
/// row.add(&Kbd::new("Ctrl+Shift+P"));   // three caps joined by "+"
/// row.add(&Kbd::new("Esc"));
/// row.add(&Kbd::keys(&["⌘", "K"]).joiner(""));
/// ```
///
/// Cloning gives another handle to the same widget, not a copy.
#[derive(Clone)]
pub struct Kbd(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    keys: RefCell<Vec<String>>,
    /// Drawn between keys ("+" by default, "" for none).
    joiner: RefCell<String>,
    /// `None`: a share of the theme's font size.
    size: Cell<Option<f32>>,
}

impl Kbd {
    /// A shortcut written with "+" between keys: "Ctrl+C", "Alt+F4".
    /// A lone "+" is the plus key ("Ctrl++").
    pub fn new(shortcut: &str) -> Self {
        Self::keys(&split_shortcut(shortcut))
    }

    /// Key caps for each of `keys`, in order.
    pub fn keys<S: AsRef<str>>(keys: &[S]) -> Self {
        Kbd(Rc::new(Inner {
            base: WidgetBase::default(),
            keys: RefCell::new(keys.iter().map(|k| k.as_ref().to_string()).collect()),
            joiner: RefCell::new("+".to_string()),
            size: Cell::new(None),
        }))
    }

    /// What is drawn between keys (default "+"; "" for nothing, or e.g.
    /// "then" for a sequence).
    pub fn joiner(self, joiner: impl Into<String>) -> Self {
        *self.0.joiner.borrow_mut() = joiner.into();
        self
    }

    /// Text size of the keys.
    pub fn size(self, size: f32) -> Self {
        self.0.size.set(Some(size.max(4.0)));
        self
    }

    /// Show another shortcut ("Ctrl+S").
    pub fn set_shortcut(&self, shortcut: &str) {
        *self.0.keys.borrow_mut() = split_shortcut(shortcut);
    }

    pub fn get_keys(&self) -> Vec<String> {
        self.0.keys.borrow().clone()
    }

    fn font(&self) -> f32 {
        self.0.size.get().unwrap_or(theme::current().font_size * TEXT_SCALE)
    }

    /// Width of each cap and of the joiner, at the current font.
    fn widths(&self, text: &Text) -> (Vec<f32>, f32) {
        let font = self.font();
        let keys = self.0.keys.borrow();
        let h = text.line_height(font) + 2.0 * PAD_Y;
        let caps = keys.iter().map(|k| (text.measure(k, font).w + 2.0 * PAD_X).max(h)).collect();
        let joiner = self.0.joiner.borrow();
        let join = if joiner.is_empty() { JOIN_GAP } else { text.measure(&joiner, font).w + 2.0 * JOIN_GAP };
        (caps, join)
    }
}

/// "Ctrl+Shift+P" -> ["Ctrl", "Shift", "P"]; "Ctrl++" -> ["Ctrl", "+"].
fn split_shortcut(s: &str) -> Vec<String> {
    let mut keys = Vec::new();
    let mut cur = String::new();
    for ch in s.chars() {
        if ch == '+' && !cur.is_empty() {
            keys.push(std::mem::take(&mut cur));
        } else if ch == '+' && keys.last().is_some_and(|k: &String| k != "+") && cur.is_empty() {
            // "++": the second "+" is the key itself.
            cur.push('+');
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        keys.push(cur.trim().to_string());
    }
    keys.into_iter().map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).collect()
}

impl Widget for Kbd {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        Some(AccessNode::new(AccessRole::Keyboard).name(self.get_keys().join(" + ")))
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let (caps, join) = self.widths(text);
        let w = caps.iter().sum::<f32>() + join * caps.len().saturating_sub(1) as f32;
        let h = text.line_height(self.font()) + 2.0 * PAD_Y + EDGE;
        let size = constraints.constrain(Size::new(w, h));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, _input: &Input) {
        let r = self.rect();
        let t = theme::current();
        let font = self.font();
        let (caps, join) = self.widths(canvas.text());
        let keys = self.0.keys.borrow();
        let joiner = self.0.joiner.borrow();
        let radius = 4.0f32.min(r.h / 3.0);
        let line_h = canvas.text().line_height(font);
        let mut x = r.x;
        canvas.with_clip(r, |canvas| {
            for (i, (key, w)) in keys.iter().zip(&caps).enumerate() {
                if i > 0 {
                    if !joiner.is_empty() {
                        let pos = Point::new(x + JOIN_GAP, r.y + PAD_Y);
                        canvas.draw_text(&joiner, pos, font, t.text_dim);
                    }
                    x += join;
                }
                let cap = Rect::new(Point::new(x, r.y), Size::new(*w, r.h));
                // A darker bottom edge under a lighter face, like a real key.
                canvas.fill_rounded_rect(cap, radius, t.border);
                let face = Rect::new(cap.origin(), Size::new(cap.w, cap.h - EDGE));
                canvas.fill_rounded_rect(face.inset(1.0), (radius - 1.0).max(0.0), t.surface);
                let tw = canvas.text().measure(key, font).w;
                let pos = Point::new(x + (w - tw) / 2.0, r.y + (face.h - line_h) / 2.0);
                canvas.draw_text(key, pos, font, t.text);
                x += w;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_shortcuts() {
        assert_eq!(split_shortcut("Ctrl+Shift+P"), ["Ctrl", "Shift", "P"]);
        assert_eq!(split_shortcut("Ctrl++"), ["Ctrl", "+"]);
        assert_eq!(split_shortcut("Esc"), ["Esc"]);
        assert_eq!(split_shortcut("+"), ["+"]);
        assert_eq!(split_shortcut("Alt + F4"), ["Alt", "F4"]);
    }

    #[test]
    fn grows_with_keys() {
        let Ok(text) = Text::load_default() else { return };
        let c = Constraints::loose(Size::new(500.0, 500.0));
        let one = Kbd::new("K").layout(&text, Point::ZERO, c);
        let two = Kbd::new("Ctrl+K").layout(&text, Point::ZERO, c);
        assert!(two.w > one.w && two.h == one.h);
        assert!(one.w >= one.h - EDGE); // a single letter is at least square
    }
}
