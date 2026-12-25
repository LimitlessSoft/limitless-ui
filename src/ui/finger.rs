//! Lets widgets tell a finger from a mouse while they handle a scroll or
//! the start of a drag.
//!
//! A finger moves the content under it, along the way it moved, so it needs
//! different answers than a wheel: a sideways swipe must not scroll down,
//! and swiping across a calendar must not flip through its months.

use std::cell::Cell;

use crate::ui::modifiers;
use crate::ui::widgets::Axis;

thread_local! {
    static AXIS: Cell<Option<Axis>> = const { Cell::new(None) };
}

/// The way the finger being handled moved; `None` for the mouse (and for a
/// drag that began by holding the finger still).
pub(crate) fn axis() -> Option<Axis> {
    AXIS.with(Cell::get)
}

/// Whether a finger swipe is being handled.
pub(crate) fn swiping() -> bool {
    axis().is_some()
}

/// Run `f` for a finger that moved along `axis`.
pub(crate) fn along<R>(axis: Axis, f: impl FnOnce() -> R) -> R {
    let before = AXIS.with(|a| a.replace(Some(axis)));
    let result = f();
    AXIS.with(|a| a.set(before));
    result
}

/// Which way to scroll something that can move sideways (`can_x`) and up
/// and down (`can_y`). A finger scrolls the way it moves or not at all; the
/// wheel scrolls up and down, or sideways with Shift held or if only that
/// is possible.
pub(crate) fn scroll_axis(can_x: bool, can_y: bool) -> Option<Axis> {
    match axis() {
        Some(Axis::Horizontal) => can_x.then_some(Axis::Horizontal),
        Some(Axis::Vertical) => can_y.then_some(Axis::Vertical),
        None if can_y && !(modifiers::current().shift && can_x) => Some(Axis::Vertical),
        None => Some(Axis::Horizontal),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    /// `widget` alone in a 100x100 window, laid out.
    fn shown(widget: &dyn Widget) -> Option<Window> {
        let text = Text::load_default().ok()?;
        let window = Window::new("test");
        window.add(widget);
        window.begin_layout();
        window.content().layout(&text, Point::ZERO, Constraints::tight(Size::new(100.0, 100.0)));
        Some(window)
    }

    #[test]
    fn a_finger_scrolls_only_the_way_it_moves() {
        for (x, y) in [(true, true), (true, false), (false, true), (false, false)] {
            along(Axis::Horizontal, || assert_eq!(scroll_axis(x, y).is_some(), x));
            along(Axis::Vertical, || assert_eq!(scroll_axis(x, y).is_some(), y));
        }
        assert!(!swiping(), "only while handling it");
    }

    #[test]
    fn a_sideways_swipe_does_not_scroll_a_vertical_view() {
        let tall = Stack::vertical().width(Sizing::Fixed(50.0)).height(Sizing::Fixed(500.0));
        let view = ScrollView::new(&tall).width(Sizing::Fixed(100.0)).height(Sizing::Fixed(100.0));
        let Some(window) = shown(&view) else { return };
        let at = Point::new(20.0, 20.0);
        assert!(!along(Axis::Horizontal, || window.scroll(at, -30.0)));
        assert!(along(Axis::Vertical, || window.scroll(at, -30.0)));
        assert!(window.scroll(at, -30.0), "the wheel still works");
    }

    #[test]
    fn swiping_over_a_calendar_keeps_its_month() {
        let calendar = Calendar::new();
        let Some(window) = shown(&calendar) else { return };
        let at = Point::new(20.0, 20.0);
        assert!(!along(Axis::Vertical, || window.scroll(at, -30.0)));
        assert!(window.scroll(at, -30.0), "the wheel turns months");
    }

    #[test]
    fn a_swipe_over_text_does_not_select_it() {
        let area = TextArea::new();
        area.set_text("some text");
        let Some(window) = shown(&area) else { return };
        let r = area.rect();
        let at = Point::new(r.x + 10.0, r.y + 10.0);
        assert!(along(Axis::Horizontal, || window.content().drag_start(at)).is_none());
        assert!(window.content().drag_start(at).is_some(), "the mouse selects");
        crate::ui::widget::take_drag_release();
    }
}
