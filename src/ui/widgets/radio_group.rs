use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::animation::{ease_out, request_frame};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Key, Widget, WidgetBase};
use super::checkbox::faded;
use crate::ui::widgets::Axis;

/// Diameter of an option's circle.
const CIRCLE: f32 = 18.0;
/// Gap between a circle and its label.
const LABEL_GAP: f32 = 8.0;
/// Width of a circle's edge.
const EDGE: f32 = 1.5;
/// Gap between a circle and its focus ring.
const FOCUS_GAP: f32 = 2.0;
/// Gap between options laid out side by side (vertically: `theme.spacing`).
const ROW_GAP: f32 = 16.0;
const ANIMATION: Duration = Duration::from_millis(140);

type ChangeFn = Box<dyn FnMut(&RadioGroup, usize)>;

/// A set of options of which at most one is selected, each a circle with a
/// label. Clicking an option selects it. While the group has focus, the
/// arrow keys move the selection (wrapping around).
///
/// ```ignore
/// let size = RadioGroup::vertical(["Small", "Medium", "Large"]).selected(1);
/// size.on_change(|_, i| println!("picked option {i}"));
/// let align = RadioGroup::horizontal(["Left", "Center", "Right"]);
/// ```
///
/// Cloning gives another handle to the same group, not a copy.
#[derive(Clone)]
pub struct RadioGroup(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    axis: Axis,
    options: RefCell<Vec<String>>,
    selected: Cell<Option<usize>>,
    on_change: RefCell<Option<ChangeFn>>,
    /// Animation in progress: when it started and which option was
    /// selected before (its dot shrinks while the new one grows).
    animation: Cell<Option<(Instant, Option<usize>)>>,
    /// Where each option was placed in the last layout, and its label height.
    rects: RefCell<Vec<(Rect, f32)>>,
}

impl RadioGroup {
    /// Options one above the other.
    pub fn vertical<S: Into<String>>(options: impl IntoIterator<Item = S>) -> Self {
        Self::new(Axis::Vertical, options)
    }

    /// Options side by side.
    pub fn horizontal<S: Into<String>>(options: impl IntoIterator<Item = S>) -> Self {
        Self::new(Axis::Horizontal, options)
    }

    pub fn new<S: Into<String>>(axis: Axis, options: impl IntoIterator<Item = S>) -> Self {
        RadioGroup(Rc::new(Inner {
            base: WidgetBase::default(),
            axis,
            options: RefCell::new(options.into_iter().map(Into::into).collect()),
            selected: Cell::new(None),
            on_change: RefCell::new(None),
            animation: Cell::new(None),
            rects: RefCell::new(Vec::new()),
        }))
    }

    /// Start with option `index` selected (default none), without animating
    /// or calling `on_change`. Out of range selects nothing.
    pub fn selected(self, index: usize) -> Self {
        self.0.selected.set((index < self.len()).then_some(index));
        self
    }

    /// The selected option's index, if any.
    pub fn selected_index(&self) -> Option<usize> {
        self.0.selected.get()
    }

    /// The selected option's text, if any.
    pub fn selected_text(&self) -> Option<String> {
        self.selected_index().map(|i| self.0.options.borrow()[i].clone())
    }

    /// Select option `index`. Calls `on_change` if the selection actually
    /// changes; out of range does nothing.
    pub fn set_selected(&self, index: usize) {
        if index >= self.len() || Some(index) == self.selected_index() {
            return;
        }
        let before = self.0.selected.replace(Some(index));
        self.0.animation.set(Some((Instant::now(), before)));
        self.fire(index);
    }

    /// Select nothing. Does not call `on_change`.
    pub fn clear_selection(&self) {
        let before = self.0.selected.take();
        if before.is_some() {
            self.0.animation.set(Some((Instant::now(), before)));
        }
    }

    /// What to do when an option is selected. Gets this group and its index.
    pub fn on_change(&self, f: impl FnMut(&RadioGroup, usize) + 'static) {
        *self.0.on_change.borrow_mut() = Some(Box::new(f));
    }

    pub fn options(&self) -> Vec<String> {
        self.0.options.borrow().clone()
    }

    /// Replace the options. Keeps the selection if it is still in range.
    pub fn set_options<S: Into<String>>(&self, options: impl IntoIterator<Item = S>) {
        *self.0.options.borrow_mut() = options.into_iter().map(Into::into).collect();
        if self.selected_index().is_some_and(|i| i >= self.len()) {
            self.0.selected.set(None);
        }
        self.0.animation.set(None);
    }

    pub fn len(&self) -> usize {
        self.0.options.borrow().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn fire(&self, index: usize) {
        // Take the handler out while it runs, so it may call `on_change` itself.
        let Some(mut f) = self.0.on_change.borrow_mut().take() else {
            return;
        };
        f(self, index);
        let mut slot = self.0.on_change.borrow_mut();
        if slot.is_none() {
            *slot = Some(f);
        }
    }

    /// How selected option `i` looks: 0 = empty, 1 = filled, in between while moving.
    fn level(&self, i: usize, progress: Option<(f32, Option<usize>)>) -> f32 {
        let on = self.selected_index() == Some(i);
        match progress {
            Some((t, before)) if on => t.max(if before == Some(i) { 1.0 } else { 0.0 }),
            Some((t, Some(before))) if before == i => 1.0 - t,
            _ if on => 1.0,
            _ => 0.0,
        }
    }

    /// The animation's eased progress and the option selected before, if moving.
    fn progress(&self) -> Option<(f32, Option<usize>)> {
        let (start, before) = self.0.animation.get()?;
        let t = start.elapsed().as_secs_f32() / ANIMATION.as_secs_f32();
        if t >= 1.0 {
            self.0.animation.set(None);
            return None;
        }
        request_frame();
        Some((ease_out(t), before))
    }

    /// The option whose area holds `p`.
    fn option_at(&self, p: Point) -> Option<usize> {
        self.0.rects.borrow().iter().position(|(r, _)| r.contains(p))
    }
}

impl Widget for RadioGroup {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let theme = theme::current();
        let lead = CIRCLE + 2.0 * (FOCUS_GAP + EDGE);
        let vertical = self.0.axis == Axis::Vertical;
        let gap = if vertical { theme.spacing } else { ROW_GAP };
        let mut rects = Vec::new();
        let (mut x, mut y) = (origin.x, origin.y);
        let (mut w, mut h) = (0.0f32, 0.0f32);
        for (i, option) in self.0.options.borrow().iter().enumerate() {
            let label = text.measure(option, theme.font_size);
            let size = Size::new(
                if label.w > 0.0 { lead + LABEL_GAP + label.w } else { lead },
                label.h.max(lead),
            );
            if vertical {
                if i > 0 {
                    y += gap;
                }
                rects.push((Rect::new(Point::new(x, y), size), label.h));
                y += size.h;
                w = w.max(size.w);
                h = y - origin.y;
            } else {
                if i > 0 {
                    x += gap;
                }
                rects.push((Rect::new(Point::new(x, y), size), label.h));
                x += size.w;
                w = x - origin.x;
                h = h.max(size.h);
            }
        }
        // Side by side, options share the row's height so they line up.
        if !vertical {
            for (r, _) in &mut rects {
                r.h = h;
            }
        }
        *self.0.rects.borrow_mut() = rects;
        let size = constraints.constrain(Size::new(w, h));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let theme = theme::current();
        let progress = self.progress();
        let hovered = input.mouse.and_then(|p| self.option_at(p));
        let focused = self.has_focus().then(|| self.selected_index().unwrap_or(0));
        let options = self.0.options.borrow();
        let rects = self.0.rects.borrow();
        for (i, (option, &(r, label_h))) in options.iter().zip(rects.iter()).enumerate() {
            let hover = hovered == Some(i);
            let circle = Rect::new(
                Point::new(r.x + FOCUS_GAP + EDGE, r.y + (r.h - CIRCLE) / 2.0),
                Size::new(CIRCLE, CIRCLE),
            );
            if focused == Some(i) {
                let ring = circle.inset(-(FOCUS_GAP + EDGE));
                canvas.fill_rounded_rect(ring, ring.w / 2.0, theme.accent);
                let gap = circle.inset(-FOCUS_GAP);
                canvas.fill_rounded_rect(gap, gap.w / 2.0, theme.background);
            }
            let edge = if hover { theme.hover } else { theme.border };
            canvas.fill_rounded_rect(circle, CIRCLE / 2.0, edge);
            let inner = circle.inset(EDGE);
            canvas.fill_rounded_rect(inner, inner.w / 2.0, theme.background);

            let level = self.level(i, progress);
            if level > 0.0 {
                let fill = if hover { theme.switch_on_hover } else { theme.switch_on };
                canvas.fill_rounded_rect(circle, CIRCLE / 2.0, faded(fill, level));
                // The dot grows from the center.
                let dot = circle.inset(CIRCLE / 2.0 - CIRCLE * 0.2 * level);
                canvas.fill_rounded_rect(dot, dot.w / 2.0, theme.switch_knob_on);
            }

            let x = circle.x + CIRCLE + FOCUS_GAP + EDGE + LABEL_GAP;
            let y = r.y + (r.h - label_h) / 2.0;
            canvas.draw_text(option, Point::new(x, y), theme.font_size, theme.text);
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let Some(i) = self.option_at(press) else { return };
        if self.option_at(release) != Some(i) {
            return;
        }
        let this = self.clone();
        out.push(Box::new(move || {
            this.focus();
            this.set_selected(i);
        }));
    }

    fn key(&self, key: &Key) -> bool {
        let len = self.len();
        if len == 0 {
            return false;
        }
        let next = match (key, self.selected_index()) {
            (Key::Text(s), None) if s == " " => 0,
            (Key::Down | Key::Right, None) => 0,
            (Key::Up | Key::Left, None) => len - 1,
            (Key::Down | Key::Right, Some(i)) => (i + 1) % len,
            (Key::Up | Key::Left, Some(i)) => (i + len - 1) % len,
            (Key::Home, _) => 0,
            (Key::End, _) => len - 1,
            _ => return false,
        };
        self.set_selected(next);
        true
    }

    fn focusable(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use crate::prelude::*;

    #[test]
    fn arrow_keys_move_and_wrap() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let group = RadioGroup::vertical(["a", "b", "c"]);
        let s = seen.clone();
        group.on_change(move |_, i| s.borrow_mut().push(i));

        group.key(&Key::Down); // nothing selected: the first
        group.key(&Key::Down);
        group.key(&Key::Right);
        group.key(&Key::Down); // wraps to the first
        group.key(&Key::Up); // wraps to the last
        group.key(&Key::Enter); // ignored
        assert_eq!(*seen.borrow(), vec![0, 1, 2, 0, 2]);
        assert_eq!(group.selected_text().as_deref(), Some("c"));
    }

    #[test]
    fn selecting_reports_changes_only() {
        let calls = Rc::new(RefCell::new(0));
        let group = RadioGroup::horizontal(["x", "y"]).selected(1);
        let c = calls.clone();
        group.on_change(move |_, _| *c.borrow_mut() += 1);
        group.set_selected(1); // already selected
        group.set_selected(5); // out of range
        assert_eq!(*calls.borrow(), 0);
        group.set_selected(0);
        assert_eq!(*calls.borrow(), 1);
        assert_eq!(group.selected_index(), Some(0));
        group.clear_selection();
        assert_eq!(group.selected_index(), None);
        assert_eq!(RadioGroup::vertical(["x"]).selected(3).selected_index(), None);
    }

    #[test]
    fn lays_out_along_its_axis_and_clicks_pick_an_option() {
        let Ok(text) = Text::load_default() else { return };
        let loose = Constraints::loose(Size::new(1000.0, 1000.0));

        let column = RadioGroup::vertical(["One", "Two", "Three"]);
        let size = column.layout(&text, Point::ZERO, loose);
        let rects: Vec<Rect> = column.0.rects.borrow().iter().map(|(r, _)| *r).collect();
        assert!(rects.iter().all(|r| r.x == 0.0));
        assert!(rects[1].y > rects[0].y + rects[0].h - 0.01);
        assert_eq!(size.h, rects[2].y + rects[2].h);

        let row = RadioGroup::horizontal(["One", "Two", "Three"]);
        let size = row.layout(&text, Point::ZERO, loose);
        let rects: Vec<Rect> = row.0.rects.borrow().iter().map(|(r, _)| *r).collect();
        assert!(rects.iter().all(|r| r.y == 0.0 && r.h == size.h));
        assert!(rects[1].x > rects[0].x + rects[0].w - 0.01);
        assert_eq!(size.w, rects[2].x + rects[2].w);

        let p = Point::new(rects[1].x + rects[1].w - 2.0, size.h / 2.0);
        let mut out = Vec::new();
        row.click(p, p, &mut out);
        out.into_iter().for_each(|a| a());
        assert_eq!(row.selected_index(), Some(1));
    }
}
