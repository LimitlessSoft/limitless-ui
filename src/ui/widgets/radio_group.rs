use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use super::button::{stroke_rounded_rect, DISABLED_OPACITY};
use super::checkbox::{description_font, faded, DESCRIPTION_GAP};
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessNode, AccessRole};
use crate::ui::animation::FrameClock;
use crate::ui::animation::{ease_out, request_frame};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Key, Widget, WidgetBase};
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
/// Space inside a card's edge (`.cards(true)`).
const CARD_PAD: f32 = 12.0;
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
/// Options can be disabled one by one (clicks and arrow keys skip them),
/// carry a dim description, be laid out in a grid of `columns`, or be drawn
/// as bordered cards:
///
/// ```ignore
/// let plan = RadioGroup::vertical(["Free", "Pro", "Team"])
///     .descriptions(["1 project", "Unlimited projects", "Shared workspaces"])
///     .cards(true)
///     .disabled_options([2]);
/// let grid = RadioGroup::vertical(["XS", "S", "M", "L", "XL", "XXL"]).columns(3);
/// ```
///
/// Cloning gives another handle to the same group, not a copy.
#[derive(Clone)]
pub struct RadioGroup(Rc<Inner>);

/// Where one option was placed in the last layout.
#[derive(Clone, Copy, Debug, Default)]
struct Placed {
    rect: Rect,
    label_h: f32,
    /// 0 without a description.
    description_h: f32,
}

struct Inner {
    base: WidgetBase,
    axis: Axis,
    options: RefCell<Vec<String>>,
    selected: Cell<Option<usize>>,
    on_change: RefCell<Option<ChangeFn>>,
    /// Animation in progress: when it started and which option was
    /// selected before (its dot shrinks while the new one grows).
    animation: Cell<Option<(Instant, Option<usize>)>>,
    /// Where each option was placed in the last layout.
    rects: RefCell<Vec<Placed>>,
    /// One per option; empty for none.
    descriptions: RefCell<Vec<String>>,
    /// Options that can't be picked.
    disabled: RefCell<Vec<usize>>,
    enabled: Cell<bool>,
    /// Options per row, if set (else one row or one column, by axis).
    columns: Cell<Option<usize>>,
    cards: Cell<bool>,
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
            descriptions: RefCell::new(Vec::new()),
            disabled: RefCell::new(Vec::new()),
            enabled: Cell::new(true),
            columns: Cell::new(None),
            cards: Cell::new(false),
        }))
    }

    /// Dim text under each option's label, in option order. Missing ones
    /// (or empty strings) show nothing.
    pub fn descriptions<S: Into<String>>(self, descriptions: impl IntoIterator<Item = S>) -> Self {
        *self.0.descriptions.borrow_mut() = descriptions.into_iter().map(Into::into).collect();
        self
    }

    /// Set the description under option `index` (empty for none).
    pub fn set_description(&self, index: usize, text: impl Into<String>) {
        let mut all = self.0.descriptions.borrow_mut();
        if all.len() <= index {
            all.resize(index + 1, String::new());
        }
        all[index] = text.into();
    }

    /// Start with these options disabled.
    pub fn disabled_options(self, indices: impl IntoIterator<Item = usize>) -> Self {
        for i in indices {
            self.set_option_enabled(i, false);
        }
        self
    }

    /// Enable or disable one option. A disabled option is faded, and
    /// clicks and arrow keys pass it by; it stays selected if it was.
    pub fn set_option_enabled(&self, index: usize, enabled: bool) {
        let mut disabled = self.0.disabled.borrow_mut();
        disabled.retain(|&i| i != index);
        if !enabled {
            disabled.push(index);
        }
    }

    pub fn is_option_enabled(&self, index: usize) -> bool {
        index < self.len() && !self.0.disabled.borrow().contains(&index)
    }

    /// Start enabled (default) or disabled as a whole.
    pub fn enabled(self, enabled: bool) -> Self {
        self.0.enabled.set(enabled);
        self
    }

    /// Enable or disable the whole group: faded, no clicks or keys, and
    /// Tab skips it.
    pub fn set_enabled(&self, enabled: bool) {
        self.0.enabled.set(enabled);
        if !enabled && self.has_focus() {
            self.window().clear_focus();
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.0.enabled.get()
    }

    /// Lay the options out in a grid, `columns` per row (filled row by
    /// row). Overrides the vertical/horizontal choice.
    pub fn columns(self, columns: usize) -> Self {
        self.0.columns.set((columns > 0).then_some(columns));
        self
    }

    /// Draw each option as a bordered card; the selected one's edge is
    /// highlighted. Cards in a column share their width.
    pub fn cards(self, cards: bool) -> Self {
        self.0.cards.set(cards);
        self
    }

    /// Options per row.
    fn per_row(&self) -> usize {
        match (self.0.columns.get(), self.0.axis) {
            (Some(n), _) => n,
            (None, Axis::Vertical) => 1,
            (None, Axis::Horizontal) => self.len().max(1),
        }
    }

    /// The next enabled option from `from`, stepping by `step` (+1 or -1)
    /// and wrapping. `None` if every option is disabled.
    fn step(&self, from: usize, step: isize) -> Option<usize> {
        let len = self.len() as isize;
        (1..=len).map(|k| (from as isize + step * k).rem_euclid(len) as usize).find(|&i| self.is_option_enabled(i))
    }

    /// The first (or last) enabled option.
    fn first_enabled(&self, last: bool) -> Option<usize> {
        let len = self.len();
        if last {
            (0..len).rev().find(|&i| self.is_option_enabled(i))
        } else {
            (0..len).find(|&i| self.is_option_enabled(i))
        }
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
        self.0.animation.set(Some((crate::ui::animation::now(), before)));
        self.fire(index);
    }

    /// Select nothing. Does not call `on_change`.
    pub fn clear_selection(&self) {
        let before = self.0.selected.take();
        if before.is_some() {
            self.0.animation.set(Some((crate::ui::animation::now(), before)));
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
    /// Descriptions and disabled options are kept by index.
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
        let t = start.frame_elapsed().as_secs_f32() / ANIMATION.as_secs_f32();
        if t >= 1.0 {
            self.0.animation.set(None);
            return None;
        }
        request_frame();
        Some((ease_out(t), before))
    }

    /// The option whose area holds `p`.
    fn option_at(&self, p: Point) -> Option<usize> {
        self.0.rects.borrow().iter().position(|o| o.rect.contains(p))
    }

    fn paint_all(&self, canvas: &mut Canvas, hovered: Option<usize>) {
        let theme = theme::current();
        let progress = self.progress();
        let focused = self.has_focus().then(|| self.selected_index().unwrap_or(0));
        let options = self.0.options.borrow();
        let descriptions = self.0.descriptions.borrow();
        let rects = self.0.rects.borrow();
        let cards = self.0.cards.get();
        for (i, (option, placed)) in options.iter().zip(rects.iter()).enumerate() {
            let enabled = self.is_option_enabled(i);
            let hover = enabled && hovered == Some(i);
            let selected = self.selected_index() == Some(i);
            let draw = |canvas: &mut Canvas| {
                let r = placed.rect;
                if cards {
                    canvas.fill_rounded_rect(r, theme.radius, theme.surface);
                    let edge = match (selected, hover) {
                        (true, _) => theme.switch_on,
                        (false, true) => theme.hover,
                        (false, false) => theme.border,
                    };
                    let width = if selected { 2.0 } else { 1.0 };
                    stroke_rounded_rect(canvas, r, theme.radius, width, edge);
                }
                let inner = if cards { r.inset(CARD_PAD) } else { r };
                let lead = CIRCLE + 2.0 * (FOCUS_GAP + EDGE);
                // With a description the circle lines up with the label.
                let line_h = if placed.description_h > 0.0 { placed.label_h.max(lead) } else { inner.h };
                let circle = Rect::new(
                    Point::new(inner.x + FOCUS_GAP + EDGE, inner.y + (line_h - CIRCLE) / 2.0),
                    Size::new(CIRCLE, CIRCLE),
                );
                if focused == Some(i) {
                    let ring = circle.inset(-(FOCUS_GAP + EDGE));
                    canvas.fill_rounded_rect(ring, ring.w / 2.0, theme.accent);
                    let gap = circle.inset(-FOCUS_GAP);
                    let behind = if cards { theme.surface } else { theme.background };
                    canvas.fill_rounded_rect(gap, gap.w / 2.0, behind);
                }
                let edge = if hover { theme.hover } else { theme.border };
                canvas.fill_rounded_rect(circle, CIRCLE / 2.0, edge);
                let hole = circle.inset(EDGE);
                canvas.fill_rounded_rect(hole, hole.w / 2.0, theme.background);

                let level = self.level(i, progress);
                if level > 0.0 {
                    let fill = if hover { theme.switch_on_hover } else { theme.switch_on };
                    canvas.fill_rounded_rect(circle, CIRCLE / 2.0, faded(fill, level));
                    // The dot grows from the center.
                    let dot = circle.inset(CIRCLE / 2.0 - CIRCLE * 0.2 * level);
                    canvas.fill_rounded_rect(dot, dot.w / 2.0, theme.switch_knob_on);
                }

                let x = circle.x + CIRCLE + FOCUS_GAP + EDGE + LABEL_GAP;
                let y = circle.y + CIRCLE / 2.0 - placed.label_h / 2.0;
                canvas.draw_text(option, Point::new(x, y), theme.font_size, theme.text);
                if let Some(d) = descriptions.get(i).filter(|_| placed.description_h > 0.0) {
                    let pos = Point::new(x, y + placed.label_h + DESCRIPTION_GAP);
                    canvas.draw_text(d, pos, description_font(), theme.text_dim);
                }
            };
            if enabled {
                draw(canvas);
            } else {
                canvas.with_opacity(DISABLED_OPACITY, draw);
            }
        }
    }
}

impl Widget for RadioGroup {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let mut node = AccessNode::new(AccessRole::RadioGroup).disabled(!self.is_enabled()).axis(self.0.axis);
        let (options, more) = (self.0.options.borrow(), self.0.descriptions.borrow());
        let on = self.selected_index();
        for (i, (option, placed)) in options.iter().zip(self.0.rects.borrow().iter()).enumerate() {
            let part = AccessNode::new(AccessRole::RadioButton)
                .name(option)
                .description(more.get(i).cloned().unwrap_or_default())
                .rect(placed.rect)
                .position(i, options.len())
                .checked(on == Some(i))
                .disabled(!self.is_enabled() || !self.is_option_enabled(i))
                .active(on == Some(i))
                .focusable()
                .clickable();
            node.push_part(i as u64, part);
        }
        Some(node)
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let theme = theme::current();
        let lead = CIRCLE + 2.0 * (FOCUS_GAP + EDGE);
        let cards = self.0.cards.get();
        let pad = if cards { CARD_PAD } else { 0.0 };
        let per_row = self.per_row();
        let gap_x = if cards { theme.spacing } else { ROW_GAP };
        let gap_y = theme.spacing;
        let descriptions = self.0.descriptions.borrow();

        // Each option's own size first.
        let mut placed = Vec::new();
        let mut sizes = Vec::new();
        for (i, option) in self.0.options.borrow().iter().enumerate() {
            let label = text.measure(option, theme.font_size);
            let below = match descriptions.get(i) {
                Some(d) if !d.is_empty() => text.measure(d, description_font()),
                _ => Size::default(),
            };
            let words = label.w.max(below.w);
            let h = if below.h > 0.0 {
                lead.max(label.h) / 2.0 + label.h / 2.0 + DESCRIPTION_GAP + below.h
            } else {
                label.h
            };
            sizes.push(Size::new(
                if words > 0.0 { lead + LABEL_GAP + words } else { lead } + 2.0 * pad,
                h.max(lead) + 2.0 * pad,
            ));
            placed.push(Placed { rect: Rect::default(), label_h: label.h, description_h: below.h });
        }

        // Then a grid: columns as wide as their widest option, rows as
        // tall as their tallest.
        let rows = sizes.len().div_ceil(per_row);
        let mut col_w = vec![0.0f32; per_row.min(sizes.len())];
        let mut row_h = vec![0.0f32; rows];
        for (i, size) in sizes.iter().enumerate() {
            col_w[i % per_row] = col_w[i % per_row].max(size.w);
            row_h[i / per_row] = row_h[i / per_row].max(size.h);
        }
        let col_x: Vec<f32> = col_w
            .iter()
            .scan(origin.x, |x, w| {
                let at = *x;
                *x += w + gap_x;
                Some(at)
            })
            .collect();
        let row_y: Vec<f32> = row_h
            .iter()
            .scan(origin.y, |y, h| {
                let at = *y;
                *y += h + gap_y;
                Some(at)
            })
            .collect();
        for (i, (p, size)) in placed.iter_mut().zip(&sizes).enumerate() {
            let (col, row) = (i % per_row, i / per_row);
            // Options in a row share its height so they line up; cards
            // also share their column's width.
            let w = if cards { col_w[col] } else { size.w };
            p.rect = Rect::new(Point::new(col_x[col], row_y[row]), Size::new(w, row_h[row]));
        }
        let w = placed.iter().map(|p| p.rect.x + p.rect.w - origin.x).fold(0.0, f32::max);
        let h = placed.iter().map(|p| p.rect.y + p.rect.h - origin.y).fold(0.0, f32::max);
        *self.0.rects.borrow_mut() = placed;
        let size = constraints.constrain(Size::new(w, h));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let hovered = input.mouse.and_then(|p| self.option_at(p));
        if self.is_enabled() {
            self.paint_all(canvas, hovered);
        } else {
            canvas.with_opacity(DISABLED_OPACITY, |canvas| self.paint_all(canvas, None));
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        let Some(i) = self.option_at(press) else { return };
        if self.option_at(release) != Some(i) || !self.is_enabled() || !self.is_option_enabled(i) {
            return;
        }
        let this = self.clone();
        out.push(Box::new(move || {
            this.focus();
            this.set_selected(i);
        }));
    }

    /// Arrows move to the next enabled option (wrapping): Left/Right along
    /// a row, Up/Down by a whole row in a grid. Home/End jump to the ends.
    fn key(&self, key: &Key) -> bool {
        if self.is_empty() || !self.is_enabled() {
            return false;
        }
        let per_row = self.per_row();
        // Up/Down move a row at a time in a grid, else one option.
        let vertical_step = if per_row > 1 && per_row < self.len() { per_row as isize } else { 1 };
        let next = match (key, self.selected_index()) {
            (Key::Text(s), None) if s == " " => self.first_enabled(false),
            (Key::Down | Key::Right, None) => self.first_enabled(false),
            (Key::Up | Key::Left, None) => self.first_enabled(true),
            (Key::Right, Some(i)) => self.step(i, 1),
            (Key::Left, Some(i)) => self.step(i, -1),
            (Key::Down, Some(i)) => self.step_row(i, vertical_step),
            (Key::Up, Some(i)) => self.step_row(i, -vertical_step),
            (Key::Home, _) => self.first_enabled(false),
            (Key::End, _) => self.first_enabled(true),
            _ => return false,
        };
        if let Some(next) = next {
            self.set_selected(next);
        }
        true
    }

    fn focusable(&self) -> bool {
        self.is_enabled()
    }
}

impl RadioGroup {
    /// Move `step` options (a row in a grid), landing on an enabled one:
    /// if that spot is disabled, keep going one by one in the same direction.
    fn step_row(&self, from: usize, step: isize) -> Option<usize> {
        if step.abs() == 1 {
            return self.step(from, step);
        }
        let len = self.len() as isize;
        let spot = (from as isize + step).rem_euclid(len) as usize;
        if self.is_option_enabled(spot) {
            Some(spot)
        } else {
            self.step(spot, step.signum())
        }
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
        let rects: Vec<Rect> = column.0.rects.borrow().iter().map(|o| o.rect).collect();
        assert!(rects.iter().all(|r| r.x == 0.0));
        assert!(rects[1].y > rects[0].y + rects[0].h - 0.01);
        assert_eq!(size.h, rects[2].y + rects[2].h);

        let row = RadioGroup::horizontal(["One", "Two", "Three"]);
        let size = row.layout(&text, Point::ZERO, loose);
        let rects: Vec<Rect> = row.0.rects.borrow().iter().map(|o| o.rect).collect();
        assert!(rects.iter().all(|r| r.y == 0.0 && r.h == size.h));
        assert!(rects[1].x > rects[0].x + rects[0].w - 0.01);
        assert_eq!(size.w, rects[2].x + rects[2].w);

        let p = Point::new(rects[1].x + rects[1].w - 2.0, size.h / 2.0);
        let mut out = Vec::new();
        row.click(p, p, &mut out);
        out.into_iter().for_each(|a| a());
        assert_eq!(row.selected_index(), Some(1));
    }

    #[test]
    fn keys_and_clicks_skip_disabled_options() {
        let group = RadioGroup::vertical(["a", "b", "c", "d"]).disabled_options([1, 3]);
        group.key(&Key::Down);
        assert_eq!(group.selected_index(), Some(0));
        group.key(&Key::Down); // skips b
        assert_eq!(group.selected_index(), Some(2));
        group.key(&Key::Down); // skips d, wraps
        assert_eq!(group.selected_index(), Some(0));
        group.key(&Key::End);
        assert_eq!(group.selected_index(), Some(2));
        group.set_option_enabled(3, true);
        group.key(&Key::Down);
        assert_eq!(group.selected_index(), Some(3));

        let off = RadioGroup::vertical(["a"]).enabled(false);
        assert!(!off.focusable());
        assert!(!off.key(&Key::Down));
        assert_eq!(off.selected_index(), None);
    }

    #[test]
    fn columns_make_a_grid_and_up_down_move_by_rows() {
        let group = RadioGroup::vertical(["1", "2", "3", "4", "5", "6"]).columns(3).selected(1);
        group.key(&Key::Down);
        assert_eq!(group.selected_index(), Some(4));
        group.key(&Key::Right);
        assert_eq!(group.selected_index(), Some(5));

        let Ok(text) = Text::load_default() else { return };
        let size = group.layout(&text, Point::ZERO, Constraints::loose(Size::new(1000.0, 1000.0)));
        let rects: Vec<Rect> = group.0.rects.borrow().iter().map(|o| o.rect).collect();
        assert_eq!(rects[0].y, rects[2].y);
        assert_eq!(rects[0].x, rects[3].x);
        assert!(rects[3].y > rects[0].y);
        assert_eq!(size.h, rects[5].y + rects[5].h);
    }

    #[test]
    fn cards_and_descriptions_grow_options() {
        let Ok(text) = Text::load_default() else { return };
        let loose = Constraints::loose(Size::new(1000.0, 1000.0));
        let plain = RadioGroup::vertical(["Free", "Pro"]).layout(&text, Point::ZERO, loose);
        let rich = RadioGroup::vertical(["Free", "Pro"]).descriptions(["", "Unlimited projects for teams"]).cards(true);
        let size = rich.layout(&text, Point::ZERO, loose);
        assert!(size.h > plain.h && size.w > plain.w);
        // Cards in a column share its width.
        let rects: Vec<Rect> = rich.0.rects.borrow().iter().map(|o| o.rect).collect();
        assert_eq!(rects[0].w, rects[1].w);
    }
}
