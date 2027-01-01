use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::button::{paint_look, stroke_rounded_rect, ButtonVariant, ControlSize, Look, DISABLED_OPACITY};
use crate::base::geometry::{Point, Rect, Size};
use crate::render::canvas::Canvas;
use crate::render::text::Text;
use crate::ui::access::{AccessNode, AccessRole};
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use crate::ui::widget::{Action, Constraints, Input, Key, Widget, WidgetBase};

/// Space between a segment's icon and text.
const ICON_GAP: f32 = 6.0;

/// What clicking a segment of a `ButtonGroup` does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GroupMode {
    /// Exactly one segment is on at a time (a segmented control).
    #[default]
    Single,
    /// Each segment turns on and off by itself (like toggle buttons).
    Multiple,
    /// Segments are plain buttons joined together; none stays on.
    Actions,
}

type ChangeFn = Box<dyn FnMut(&ButtonGroup, usize)>;

struct Segment {
    text: String,
    icon: Option<Icon>,
    on: bool,
    enabled: bool,
}

/// Buttons joined into one bar. By default it is a segmented control:
/// one segment is on at a time, like a `RadioGroup` that looks like
/// buttons. With `GroupMode::Multiple` each segment toggles by itself,
/// and with `GroupMode::Actions` they are plain buttons side by side.
///
/// ```ignore
/// let view = ButtonGroup::new(["Day", "Week", "Month"]).selected(1);
/// view.on_change(|g, i| println!("showing {}", g.text(i)));
///
/// let style = ButtonGroup::new(["", "", ""])
///     .mode(GroupMode::Multiple)
///     .icons([Icon::Check, Icon::Star, Icon::Code]);
///
/// let pager = ButtonGroup::new(["Prev", "Next"]).mode(GroupMode::Actions).variant(ButtonVariant::Outline);
/// ```
///
/// `on_change` gets the index of the segment that was clicked (in
/// `Single` mode only when the selection changes). While focused, Left and
/// Right move between segments (in `Single` mode they select), and Space or
/// Enter clicks the current one.
///
/// Cloning gives another handle to the same group, not a copy.
#[derive(Clone)]
pub struct ButtonGroup(Rc<Inner>);

struct Inner {
    base: WidgetBase,
    segments: RefCell<Vec<Segment>>,
    mode: Cell<GroupMode>,
    variant: Cell<ButtonVariant>,
    size: Cell<ControlSize>,
    enabled: Cell<bool>,
    /// All segments as wide as the widest.
    equal_width: Cell<bool>,
    /// The segment the keyboard is on.
    cursor: Cell<usize>,
    on_change: RefCell<Option<ChangeFn>>,
    /// Each segment's area from the last layout.
    rects: RefCell<Vec<Rect>>,
    /// Each segment's text size from the last layout.
    text_sizes: RefCell<Vec<Size>>,
}

impl ButtonGroup {
    pub fn new<S: Into<String>>(segments: impl IntoIterator<Item = S>) -> Self {
        let segments =
            segments.into_iter().map(|s| Segment { text: s.into(), icon: None, on: false, enabled: true }).collect();
        ButtonGroup(Rc::new(Inner {
            base: WidgetBase::default(),
            segments: RefCell::new(segments),
            mode: Cell::new(GroupMode::Single),
            variant: Cell::new(ButtonVariant::Default),
            size: Cell::new(ControlSize::Medium),
            enabled: Cell::new(true),
            equal_width: Cell::new(false),
            cursor: Cell::new(0),
            on_change: RefCell::new(None),
            rects: RefCell::new(Vec::new()),
            text_sizes: RefCell::new(Vec::new()),
        }))
    }

    /// What clicking does (default `GroupMode::Single`).
    pub fn mode(self, mode: GroupMode) -> Self {
        self.0.mode.set(mode);
        if mode == GroupMode::Actions {
            self.0.segments.borrow_mut().iter_mut().for_each(|s| s.on = false);
        }
        self
    }

    pub fn get_mode(&self) -> GroupMode {
        self.0.mode.get()
    }

    /// Icons for the segments, in order (an empty text makes a segment
    /// icon-only).
    pub fn icons(self, icons: impl IntoIterator<Item = Icon>) -> Self {
        for (segment, icon) in self.0.segments.borrow_mut().iter_mut().zip(icons) {
            segment.icon = Some(icon);
        }
        self
    }

    /// Set or clear the icon of segment `index`.
    pub fn set_icon(&self, index: usize, icon: Option<Icon>) {
        if let Some(s) = self.0.segments.borrow_mut().get_mut(index) {
            s.icon = icon;
        }
    }

    /// How the segments look (default `ButtonVariant::Default`). The
    /// segments that are on are drawn in the accent color, except for the
    /// default variant, which uses the toggle-button "on" colors.
    pub fn variant(self, variant: ButtonVariant) -> Self {
        self.0.variant.set(variant);
        self
    }

    /// Small, medium (default) or large.
    pub fn size(self, size: ControlSize) -> Self {
        self.0.size.set(size);
        self
    }

    /// Make every segment as wide as the widest one.
    pub fn equal_width(self, equal: bool) -> Self {
        self.0.equal_width.set(equal);
        self
    }

    /// Start with segment `index` on (in `Single` mode, the only one).
    /// Does not call `on_change`.
    pub fn selected(self, index: usize) -> Self {
        self.set_on_quietly(index, true);
        self.0.cursor.set(index.min(self.len().saturating_sub(1)));
        self
    }

    /// Start with these segments disabled.
    pub fn disabled(self, indices: impl IntoIterator<Item = usize>) -> Self {
        for i in indices {
            self.set_item_enabled(i, false);
        }
        self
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

    /// Enable or disable one segment. A disabled segment is faded and
    /// can't be clicked; the keyboard skips it.
    pub fn set_item_enabled(&self, index: usize, enabled: bool) {
        if let Some(s) = self.0.segments.borrow_mut().get_mut(index) {
            s.enabled = enabled;
        }
    }

    pub fn is_item_enabled(&self, index: usize) -> bool {
        self.0.segments.borrow().get(index).is_some_and(|s| s.enabled)
    }

    pub fn len(&self) -> usize {
        self.0.segments.borrow().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Text of segment `index` (empty if out of range).
    pub fn text(&self, index: usize) -> String {
        self.0.segments.borrow().get(index).map(|s| s.text.clone()).unwrap_or_default()
    }

    /// Whether segment `index` is on.
    pub fn is_on(&self, index: usize) -> bool {
        self.0.segments.borrow().get(index).is_some_and(|s| s.on)
    }

    /// The first segment that is on (in `Single` mode, the only one).
    pub fn selected_index(&self) -> Option<usize> {
        self.0.segments.borrow().iter().position(|s| s.on)
    }

    /// Every segment that is on.
    pub fn selected_indices(&self) -> Vec<usize> {
        let segments = self.0.segments.borrow();
        (0..segments.len()).filter(|&i| segments[i].on).collect()
    }

    /// Turn segment `index` on or off from code, without calling
    /// `on_change`. In `Single` mode turning one on turns the others off.
    /// Does nothing in `Actions` mode.
    pub fn set_on(&self, index: usize, on: bool) {
        self.set_on_quietly(index, on);
    }

    /// Select segment `index` (in any mode, turns it on and the others off).
    /// Calls `on_change` if anything changed.
    pub fn set_selected(&self, index: usize) {
        if index >= self.len() || self.0.mode.get() == GroupMode::Actions {
            return;
        }
        let before = self.selected_indices();
        for (i, s) in self.0.segments.borrow_mut().iter_mut().enumerate() {
            s.on = i == index;
        }
        if self.selected_indices() != before {
            self.fire(index);
        }
    }

    /// What to do when a segment is clicked. Gets this group and the
    /// segment's index.
    pub fn on_change(&self, f: impl FnMut(&ButtonGroup, usize) + 'static) {
        *self.0.on_change.borrow_mut() = Some(Box::new(f));
    }

    fn set_on_quietly(&self, index: usize, on: bool) {
        let single = match self.0.mode.get() {
            GroupMode::Actions => return,
            mode => mode == GroupMode::Single,
        };
        let mut segments = self.0.segments.borrow_mut();
        if index >= segments.len() {
            return;
        }
        if single && on {
            segments.iter_mut().for_each(|s| s.on = false);
        }
        segments[index].on = on;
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

    /// Click segment `index`, as the pointer or keyboard would.
    fn activate(&self, index: usize) {
        if !self.is_item_enabled(index) {
            return;
        }
        self.0.cursor.set(index);
        match self.0.mode.get() {
            GroupMode::Single => self.set_selected(index),
            GroupMode::Multiple => {
                let on = !self.is_on(index);
                self.set_on_quietly(index, on);
                self.fire(index);
            }
            GroupMode::Actions => self.fire(index),
        }
    }

    /// The next enabled segment from `from` in direction `step`, wrapping.
    fn step(&self, from: usize, step: isize) -> Option<usize> {
        let len = self.len() as isize;
        (1..=len).map(|k| (from as isize + step * k).rem_euclid(len) as usize).find(|&i| self.is_item_enabled(i))
    }

    fn segment_at(&self, p: Point) -> Option<usize> {
        self.0.rects.borrow().iter().position(|r| r.contains(p))
    }

    /// Colors of a segment that is on.
    fn on_look(&self) -> Look {
        let t = theme::current();
        match self.0.variant.get() {
            ButtonVariant::Default => Look { bg: t.switch_on, fg: t.switch_knob_on, edge: None, underline: false },
            ButtonVariant::Danger => ButtonVariant::Danger.look(false, true),
            ButtonVariant::Link => ButtonVariant::Link.look(true, false),
            _ => ButtonVariant::Primary.look(false, false),
        }
    }

    fn paint_all(&self, canvas: &mut Canvas, input: &Input, live: bool) {
        let t = theme::current();
        let size = self.0.size.get();
        let rect = self.rect();
        let radius = t.radius;
        let variant = self.0.variant.get();
        let base = variant.look(false, false);
        paint_look(canvas, rect, radius, &base);

        let rects = self.0.rects.borrow();
        let text_sizes = self.0.text_sizes.borrow();
        let segments = self.0.segments.borrow();
        let focused = self.has_focus().then(|| self.0.cursor.get());
        let pressed_at = input.pressed_at;
        for (i, (segment, &r)) in segments.iter().zip(rects.iter()).enumerate() {
            let enabled = live && segment.enabled;
            let hover = enabled && input.mouse.is_some_and(|p| r.contains(p));
            let pressed = hover && pressed_at.is_some_and(|p| r.contains(p));
            let look = if segment.on { self.on_look() } else { variant.look(hover, pressed) };
            let draw = |canvas: &mut Canvas| {
                // Only the outer corners are rounded: draw the whole bar's
                // shape, clipped to this segment.
                if (segment.on || hover || pressed) && look.bg.a > 0 {
                    canvas.with_clip(r, |canvas| canvas.fill_rounded_rect(rect, radius, look.bg));
                }
                if focused == Some(i) {
                    canvas.with_clip(r, |canvas| {
                        stroke_rounded_rect(canvas, r.inset(2.0), (radius - 2.0).max(0.0), 1.0, look.fg)
                    });
                }
                let text_size = text_sizes.get(i).copied().unwrap_or_default();
                let icon = size.icon();
                let has_text = !segment.text.is_empty();
                let content_w = match (segment.icon.is_some(), has_text) {
                    (true, true) => icon + ICON_GAP + text_size.w,
                    (true, false) => icon,
                    _ => text_size.w,
                };
                let mut x = r.x + (r.w - content_w) / 2.0;
                if let Some(glyph) = segment.icon {
                    let area = Rect::new(Point::new(x, r.y + (r.h - icon) / 2.0), Size::new(icon, icon));
                    icons::draw(canvas, glyph, area, look.fg);
                    x += icon + ICON_GAP;
                }
                if has_text {
                    let pos = Point::new(x, r.y + (r.h - text_size.h) / 2.0);
                    canvas.draw_text(&segment.text, pos, size.font(), look.fg);
                    if look.underline {
                        let line = Rect::new(Point::new(pos.x, pos.y + text_size.h - 2.0), Size::new(text_size.w, 1.0));
                        canvas.fill_rect(line, look.fg);
                    }
                }
            };
            if segment.enabled {
                draw(canvas);
            } else {
                canvas.with_opacity(DISABLED_OPACITY, draw);
            }
        }

        // Dividers between segments, except next to one that is on.
        let divider = base.edge.unwrap_or(t.background);
        for i in 1..rects.len() {
            if segments[i - 1].on || segments[i].on {
                continue;
            }
            let r = rects[i];
            let line = Rect::new(Point::new(r.x - 0.5, rect.y + 6.0), Size::new(1.0, (rect.h - 12.0).max(0.0)));
            canvas.fill_rect(line, divider);
        }
        if let Some(edge) = base.edge {
            stroke_rounded_rect(canvas, rect, radius, 1.0, edge);
        }
    }
}

impl Widget for ButtonGroup {
    fn base(&self) -> &WidgetBase {
        &self.0.base
    }

    fn access_node(&self) -> Option<AccessNode> {
        let mode = self.get_mode();
        let single = mode == GroupMode::Single;
        let mut node = AccessNode::new(if single { AccessRole::RadioGroup } else { AccessRole::Group })
            .disabled(!self.is_enabled());
        let segments = self.0.segments.borrow();
        for (i, (segment, rect)) in segments.iter().zip(self.0.rects.borrow().iter()).enumerate() {
            let icon = segment.icon.map(|icon| format!("{icon:?}")).unwrap_or_default();
            let part = AccessNode::new(if single { AccessRole::RadioButton } else { AccessRole::Button })
                .name(if segment.text.is_empty() { &icon } else { &segment.text })
                .rect(*rect)
                .position(i, segments.len())
                .disabled(!self.is_item_enabled(i))
                .active(self.0.cursor.get() == i)
                .focusable()
                .clickable();
            node.push_part(i as u64, if mode == GroupMode::Actions { part } else { part.checked(segment.on) });
        }
        Some(node)
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        let size = self.0.size.get();
        let (pad_x, pad_y) = size.padding();
        let icon = size.icon();
        let segments = self.0.segments.borrow();
        let line_h = text.measure("", size.font()).h;
        let mut text_sizes = Vec::new();
        let mut widths = Vec::new();
        for s in segments.iter() {
            let m = text.measure(&s.text, size.font());
            let content = match (s.icon.is_some(), !s.text.is_empty()) {
                (true, true) => icon + ICON_GAP + m.w,
                // Icon-only segments are square-ish.
                (true, false) => line_h + 2.0 * pad_y - 2.0 * pad_x,
                _ => m.w,
            };
            widths.push((content + 2.0 * pad_x).max(line_h + 2.0 * pad_y));
            text_sizes.push(m);
        }
        if self.0.equal_width.get() {
            let widest = widths.iter().copied().fold(0.0, f32::max);
            widths.iter_mut().for_each(|w| *w = widest);
        }
        let h = line_h + 2.0 * pad_y;
        let mut x = origin.x;
        let rects: Vec<Rect> = widths
            .iter()
            .map(|&w| {
                let r = Rect::new(Point::new(x, origin.y), Size::new(w, h));
                x += w;
                r
            })
            .collect();
        let size = constraints.constrain(Size::new(x - origin.x, h));
        *self.0.rects.borrow_mut() = rects;
        *self.0.text_sizes.borrow_mut() = text_sizes;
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
        let Some(i) = self.segment_at(press) else { return };
        if self.segment_at(release) != Some(i) || !self.is_item_enabled(i) {
            return;
        }
        let this = self.clone();
        out.push(Box::new(move || this.activate(i)));
    }

    fn key(&self, key: &Key) -> bool {
        if !self.is_enabled() || self.is_empty() {
            return false;
        }
        let cursor = self.0.cursor.get().min(self.len() - 1);
        let step = match key {
            Key::Enter => {
                self.activate(cursor);
                return true;
            }
            Key::Text(s) if s == " " => {
                self.activate(cursor);
                return true;
            }
            Key::Right | Key::Down => 1,
            Key::Left | Key::Up => -1,
            Key::Home => return self.jump((0..self.len()).find(|&i| self.is_item_enabled(i))),
            Key::End => return self.jump((0..self.len()).rev().find(|&i| self.is_item_enabled(i))),
            _ => return false,
        };
        self.jump(self.step(cursor, step))
    }

    fn focusable(&self) -> bool {
        self.is_enabled()
    }
}

impl ButtonGroup {
    /// Move the keyboard to segment `to`; in `Single` mode, select it.
    fn jump(&self, to: Option<usize>) -> bool {
        if let Some(i) = to {
            self.0.cursor.set(i);
            if self.0.mode.get() == GroupMode::Single {
                self.set_selected(i);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use crate::prelude::*;

    #[test]
    fn single_mode_keeps_one_on() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let group = ButtonGroup::new(["a", "b", "c"]).selected(0).disabled([1]);
        let s = seen.clone();
        group.on_change(move |_, i| s.borrow_mut().push(i));
        group.key(&Key::Right); // skips b
        assert_eq!(group.selected_index(), Some(2));
        group.key(&Key::Right); // wraps
        assert_eq!(group.selected_indices(), vec![0]);
        group.set_selected(0); // no change
        assert_eq!(*seen.borrow(), vec![2, 0]);
    }

    #[test]
    fn multiple_and_action_modes() {
        let group = ButtonGroup::new(["B", "I", "U"]).mode(GroupMode::Multiple);
        group.key(&Key::Enter);
        group.key(&Key::Right);
        group.key(&Key::Right);
        group.key(&Key::Text(" ".into()));
        assert_eq!(group.selected_indices(), vec![0, 2]);
        group.key(&Key::Enter);
        assert_eq!(group.selected_indices(), vec![0]);

        let clicks = Rc::new(RefCell::new(Vec::new()));
        let actions = ButtonGroup::new(["Prev", "Next"]).mode(GroupMode::Actions).selected(1);
        let c = clicks.clone();
        actions.on_change(move |_, i| c.borrow_mut().push(i));
        actions.key(&Key::Enter);
        assert_eq!(*clicks.borrow(), vec![1]);
        assert_eq!(actions.selected_index(), None);
    }

    #[test]
    fn segments_sit_side_by_side_and_clicks_pick_them() {
        let Ok(text) = Text::load_default() else { return };
        let group = ButtonGroup::new(["Day", "Week", "Month"]).equal_width(true);
        let size = group.layout(&text, Point::ZERO, Constraints::loose(Size::new(1000.0, 100.0)));
        let rects = group.0.rects.borrow().clone();
        assert_eq!(rects[0].w, rects[2].w);
        assert_eq!(rects[1].x, rects[0].w);
        assert_eq!(size.w, rects[2].x + rects[2].w);
        let p = Point::new(rects[1].x + 2.0, size.h / 2.0);
        let mut out = Vec::new();
        group.click(p, p, &mut out);
        out.into_iter().for_each(|a| a());
        assert_eq!(group.selected_index(), Some(1));
    }
}
