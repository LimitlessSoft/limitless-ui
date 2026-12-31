use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::button::DISABLED_OPACITY;
use super::checkbox::{paint_box, CheckState, Mark};
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessNode, AccessRole};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Key, Widget, WidgetBase};
use crate::ui::widgets::Axis;

/// Side of each box.
const BOX: f32 = 18.0;
/// Gap between a box and its label.
const LABEL_GAP: f32 = 8.0;
/// Room for the focus ring around a box, on each side.
const RING: f32 = 3.5;
/// Gap between options side by side (one above the other: `theme.spacing`).
const ROW_GAP: f32 = 16.0;
/// How far options are indented under a "select all" box.
const INDENT: f32 = 24.0;

type ChangeFn = Box<dyn FnMut(&CheckGroup)>;

/// A list of check boxes that belong together, any number of which can be
/// checked. Optionally led by a "select all" box that checks or clears
/// every option and shows a dash while only some are checked.
///
/// ```ignore
/// let alerts = CheckGroup::vertical(["Email", "SMS", "Push"])
///     .select_all("All channels")
///     .checked([0, 2]);
/// alerts.on_change(|g| println!("{:?}", g.checked_texts()));
/// ```
///
/// While it has focus, the arrow keys move between rows and Space flips
/// the current one. Options can be disabled one by one; "select all"
/// leaves them as they are.
///
/// Cloning gives another handle to the same group, not a copy.
#[derive(Clone)]
pub struct CheckGroup(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    axis: Axis,
    options: RefCell<Vec<String>>,
    checked: RefCell<Vec<bool>>,
    disabled: RefCell<Vec<usize>>,
    /// Label of the "select all" box, if there is one.
    select_all: RefCell<Option<String>>,
    enabled: Cell<bool>,
    /// The row the keyboard is on: `None` for the "select all" box.
    cursor: Cell<Option<usize>>,
    on_change: RefCell<Option<ChangeFn>>,
    /// The "select all" row, then one per option, from the last layout:
    /// area and label height.
    rects: RefCell<Vec<(Rect, f32)>>,
}

impl CheckGroup {
    /// Options one above the other.
    pub fn vertical<S: Into<String>>(options: impl IntoIterator<Item = S>) -> Self {
        Self::new(Axis::Vertical, options)
    }

    /// Options side by side.
    pub fn horizontal<S: Into<String>>(options: impl IntoIterator<Item = S>) -> Self {
        Self::new(Axis::Horizontal, options)
    }

    pub fn new<S: Into<String>>(axis: Axis, options: impl IntoIterator<Item = S>) -> Self {
        let options: Vec<String> = options.into_iter().map(Into::into).collect();
        let checked = vec![false; options.len()];
        CheckGroup(Rc::new(Inner {
            base: WidgetBase::default(),
            axis,
            options: RefCell::new(options),
            checked: RefCell::new(checked),
            disabled: RefCell::new(Vec::new()),
            select_all: RefCell::new(None),
            enabled: Cell::new(true),
            cursor: Cell::new(Some(0)),
            on_change: RefCell::new(None),
            rects: RefCell::new(Vec::new()),
        }))
    }

    /// Lead the options with a "select all" box labeled `text`. The options
    /// are then indented under it (when one above the other).
    pub fn select_all(self, text: impl Into<String>) -> Self {
        *self.0.select_all.borrow_mut() = Some(text.into());
        self.0.cursor.set(None);
        self
    }

    /// Start with these options checked, without calling `on_change`.
    pub fn checked(self, indices: impl IntoIterator<Item = usize>) -> Self {
        let mut checked = self.0.checked.borrow_mut();
        for i in indices {
            if let Some(c) = checked.get_mut(i) {
                *c = true;
            }
        }
        drop(checked);
        self
    }

    /// Start with these options disabled.
    pub fn disabled_options(self, indices: impl IntoIterator<Item = usize>) -> Self {
        for i in indices {
            self.set_option_enabled(i, false);
        }
        self
    }

    pub fn len(&self) -> usize {
        self.0.options.borrow().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn options(&self) -> Vec<String> {
        self.0.options.borrow().clone()
    }

    pub fn is_checked(&self, index: usize) -> bool {
        self.0.checked.borrow().get(index).copied().unwrap_or(false)
    }

    /// Check or clear option `index`. Calls `on_change` if it changes.
    pub fn set_checked(&self, index: usize, checked: bool) {
        let changed = match self.0.checked.borrow_mut().get_mut(index) {
            Some(c) if *c != checked => {
                *c = checked;
                true
            }
            _ => false,
        };
        if changed {
            self.fire();
        }
    }

    /// Indices of the checked options, in order.
    pub fn checked_indices(&self) -> Vec<usize> {
        let checked = self.0.checked.borrow();
        (0..checked.len()).filter(|&i| checked[i]).collect()
    }

    /// Texts of the checked options, in order.
    pub fn checked_texts(&self) -> Vec<String> {
        let options = self.0.options.borrow();
        self.checked_indices().into_iter().map(|i| options[i].clone()).collect()
    }

    /// Check or clear every enabled option (what the "select all" box
    /// does). Calls `on_change` once if anything changed.
    pub fn set_all(&self, checked: bool) {
        let mut changed = false;
        for i in 0..self.len() {
            if self.is_option_enabled(i) {
                let mut all = self.0.checked.borrow_mut();
                changed |= all[i] != checked;
                all[i] = checked;
            }
        }
        if changed {
            self.fire();
        }
    }

    /// What the "select all" box shows: checked if every option is,
    /// unchecked if none is, else indeterminate.
    pub fn all_state(&self) -> CheckState {
        summary(&self.0.checked.borrow())
    }

    /// Enable or disable one option. A disabled option is faded and keeps
    /// its state when clicked or when "select all" is used.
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

    pub fn set_enabled(&self, enabled: bool) {
        self.0.enabled.set(enabled);
        if !enabled && self.has_focus() {
            self.window().clear_focus();
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.0.enabled.get()
    }

    /// What to do when any option is checked or cleared. Gets this group.
    pub fn on_change(&self, f: impl FnMut(&CheckGroup) + 'static) {
        *self.0.on_change.borrow_mut() = Some(Box::new(f));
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

    fn has_select_all(&self) -> bool {
        self.0.select_all.borrow().is_some()
    }

    /// Flip a row: `None` is the "select all" box.
    fn flip(&self, row: Option<usize>) {
        match row {
            None => self.set_all(self.all_state() != CheckState::Checked),
            Some(i) if self.is_option_enabled(i) => self.set_checked(i, !self.is_checked(i)),
            Some(_) => {}
        }
    }

    /// Rows in keyboard order: "select all" (if any), then enabled options.
    fn rows(&self) -> Vec<Option<usize>> {
        let all = self.has_select_all().then_some(None);
        all.into_iter().chain((0..self.len()).filter(|&i| self.is_option_enabled(i)).map(Some)).collect()
    }

    /// The row whose area holds `p`.
    fn row_at(&self, p: Point) -> Option<Option<usize>> {
        let rects = self.0.rects.borrow();
        let i = rects.iter().position(|(r, _)| r.w > 0.0 && r.contains(p))?;
        Some(if i == 0 { None } else { Some(i - 1) })
    }

    fn paint_all(&self, canvas: &mut Canvas, hovered: Option<Option<usize>>) {
        let theme = theme::current();
        let focused = self.has_focus().then(|| self.0.cursor.get());
        let options = self.0.options.borrow();
        let select_all = self.0.select_all.borrow();
        let rects = self.0.rects.borrow();
        let checked = self.0.checked.borrow();
        for (k, &(r, label_h)) in rects.iter().enumerate() {
            if r.w <= 0.0 {
                continue;
            }
            let row = if k == 0 { None } else { Some(k - 1) };
            let (label, state) = match row {
                None => (select_all.as_deref().unwrap_or(""), summary(&checked)),
                Some(i) => {
                    let on = checked[i];
                    (options[i].as_str(), if on { CheckState::Checked } else { CheckState::Unchecked })
                }
            };
            let enabled = row.is_none_or(|i| self.is_option_enabled(i));
            let hover = enabled && hovered == Some(row);
            let draw = |canvas: &mut Canvas| {
                let bx = Rect::new(Point::new(r.x + RING, r.y + (r.h - BOX) / 2.0), Size::new(BOX, BOX));
                let (level, mark) = match state {
                    CheckState::Unchecked => (0.0, Mark::None),
                    CheckState::Checked => (1.0, Mark::Check),
                    CheckState::Indeterminate => (1.0, Mark::Dash),
                };
                paint_box(canvas, bx, level, mark, hover, focused == Some(row));
                let pos = Point::new(bx.x + BOX + RING + LABEL_GAP, r.y + (r.h - label_h) / 2.0);
                canvas.draw_text(label, pos, theme.font_size, theme.text);
            };
            if enabled {
                draw(canvas);
            } else {
                canvas.with_opacity(DISABLED_OPACITY, draw);
            }
        }
    }
}

/// Checked if all are, unchecked if none are (or there are none), else
/// indeterminate.
fn summary(checked: &[bool]) -> CheckState {
    let on = checked.iter().filter(|&&c| c).count();
    match on {
        0 => CheckState::Unchecked,
        n if n == checked.len() => CheckState::Checked,
        _ => CheckState::Indeterminate,
    }
}

impl Widget for CheckGroup {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let mut node = AccessNode::new(AccessRole::Group).disabled(!self.is_enabled());
        let rects = self.0.rects.borrow();
        let cursor = self.0.cursor.get();
        let options = self.0.options.borrow();
        let row = |name: &str, i: usize| {
            let rect = rects.get(i).map_or(self.rect(), |r| r.0);
            AccessNode::new(AccessRole::CheckBox).name(name).rect(rect).focusable().clickable()
        };
        if let Some(all) = &*self.0.select_all.borrow() {
            let part = row(all, 0).check_state(self.all_state()).disabled(!self.is_enabled());
            node.push_part(1 << 32, part.active(cursor.is_none()));
        }
        for (i, option) in options.iter().enumerate() {
            let part = row(option, i + 1)
                .checked(self.is_checked(i))
                .position(i, options.len())
                .disabled(!self.is_enabled() || !self.is_option_enabled(i))
                .active(cursor == Some(i));
            node.push_part(i as u64, part);
        }
        Some(node)
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let theme = theme::current();
        let lead = BOX + 2.0 * RING;
        let vertical = self.0.axis == Axis::Vertical;
        let measure = |label: &str| {
            let m = text.measure(label, theme.font_size);
            let w = if m.w > 0.0 { lead + LABEL_GAP + m.w } else { lead };
            (Size::new(w, m.h.max(lead)), m.h)
        };

        let mut rects = Vec::new();
        let (mut x, mut y) = (origin.x, origin.y);
        let (mut w, mut h) = (0.0f32, 0.0f32);
        // The "select all" row always sits on top.
        match self.0.select_all.borrow().as_deref() {
            Some(label) => {
                let (size, label_h) = measure(label);
                rects.push((Rect::new(origin, size), label_h));
                y += size.h + theme.spacing;
                w = size.w;
                h = size.h;
                if vertical {
                    x += INDENT;
                }
            }
            None => rects.push((Rect::new(origin, Size::default()), 0.0)),
        }
        let row_top = y;
        let mut row_h = 0.0f32;
        for (i, option) in self.0.options.borrow().iter().enumerate() {
            let (size, label_h) = measure(option);
            if vertical {
                if i > 0 {
                    y += theme.spacing;
                }
                rects.push((Rect::new(Point::new(x, y), size), label_h));
                y += size.h;
                w = w.max(x + size.w - origin.x);
                h = y - origin.y;
            } else {
                if i > 0 {
                    x += ROW_GAP;
                }
                rects.push((Rect::new(Point::new(x, row_top), size), label_h));
                x += size.w;
                row_h = row_h.max(size.h);
                w = w.max(x - origin.x);
                h = row_top + row_h - origin.y;
            }
        }
        // Side by side, options share the row's height so they line up.
        if !vertical {
            for (r, _) in rects.iter_mut().skip(1) {
                r.h = row_h;
            }
        }
        *self.0.rects.borrow_mut() = rects;
        let size = constraints.constrain(Size::new(w, h));
        self.0.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        let hovered = input.mouse.and_then(|p| self.row_at(p));
        if self.is_enabled() {
            self.paint_all(canvas, hovered);
        } else {
            canvas.with_opacity(DISABLED_OPACITY, |canvas| self.paint_all(canvas, None));
        }
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        if !self.is_enabled() {
            return;
        }
        let Some(row) = self.row_at(press) else { return };
        if self.row_at(release) != Some(row) || row.is_some_and(|i| !self.is_option_enabled(i)) {
            return;
        }
        let this = self.clone();
        out.push(Box::new(move || {
            this.focus();
            this.0.cursor.set(row);
            this.flip(row);
        }));
    }

    /// Arrows move between rows (wrapping), Home/End jump to the ends,
    /// Space flips the current row.
    fn key(&self, key: &Key) -> bool {
        if !self.is_enabled() {
            return false;
        }
        let rows = self.rows();
        if rows.is_empty() {
            return false;
        }
        let at = rows.iter().position(|&r| r == self.0.cursor.get()).unwrap_or(0);
        let n = rows.len();
        let to = match key {
            Key::Text(s) if s == " " => {
                self.flip(rows[at]);
                self.0.cursor.set(rows[at]);
                return true;
            }
            Key::Down | Key::Right => (at + 1) % n,
            Key::Up | Key::Left => (at + n - 1) % n,
            Key::Home => 0,
            Key::End => n - 1,
            _ => return false,
        };
        self.0.cursor.set(rows[to]);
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
    fn select_all_follows_and_sets_the_options() {
        let calls = Rc::new(Cell::new(0));
        let group = CheckGroup::vertical(["a", "b", "c"]).select_all("All").checked([0]);
        let c = calls.clone();
        group.on_change(move |_| c.set(c.get() + 1));
        assert_eq!(group.all_state(), CheckState::Indeterminate);

        group.set_all(true);
        assert_eq!(group.checked_indices(), vec![0, 1, 2]);
        assert_eq!(group.all_state(), CheckState::Checked);
        assert_eq!(calls.get(), 1);
        group.set_all(true); // nothing changes: no call
        assert_eq!(calls.get(), 1);

        group.set_checked(1, false);
        assert_eq!(group.checked_texts(), vec!["a".to_string(), "c".to_string()]);
        group.set_all(false);
        assert_eq!(group.all_state(), CheckState::Unchecked);
        assert_eq!(calls.get(), 3);
    }

    #[test]
    fn disabled_options_keep_their_state() {
        let group = CheckGroup::vertical(["a", "b"]).select_all("All").checked([1]).disabled_options([1]);
        group.set_all(false);
        assert_eq!(group.checked_indices(), vec![1]);
        // Keyboard: "All", then "a" (b is skipped).
        group.key(&Key::Down);
        group.key(&Key::Text(" ".into()));
        assert!(group.is_checked(0));
        group.key(&Key::Down); // wraps to "All"
        group.key(&Key::Text(" ".into())); // all checked now: clears enabled ones
        assert_eq!(group.checked_indices(), vec![1]);
    }

    #[test]
    fn clicks_flip_rows() {
        let Ok(text) = Text::load_default() else { return };
        let group = CheckGroup::vertical(["One", "Two"]).select_all("Both");
        group.layout(&text, Point::ZERO, Constraints::loose(Size::new(500.0, 500.0)));
        let click = |row: usize| {
            let (r, _) = group.0.rects.borrow()[row];
            let p = Point::new(r.x + 4.0, r.y + r.h / 2.0);
            let mut out = Vec::new();
            group.click(p, p, &mut out);
            out.into_iter().for_each(|a| a());
        };
        click(2); // "Two"
        assert_eq!(group.checked_indices(), vec![1]);
        click(0); // "Both"
        assert_eq!(group.checked_indices(), vec![0, 1]);
        // Options are indented under "select all".
        let rects = group.0.rects.borrow();
        assert!(rects[1].0.x > rects[0].0.x);
    }
}
