//! Layout tests for the containers, using a fixed-size test widget.

use std::rc::Rc;

use crate::prelude::*;

/// A widget that always wants the same size.
#[derive(Clone)]
struct Fixed(Rc<(WidgetBase, Size)>);

fn fixed(w: f32, h: f32) -> Fixed {
    Fixed(Rc::new((WidgetBase::default(), Size::new(w, h))))
}

impl Widget for Fixed {
    fn base(&self) -> &WidgetBase {
        &self.0 .0
    }

    fn layout(&self, _text: &Text, origin: Point, constraints: Constraints) -> Size {
        let size = constraints.constrain(self.0 .1);
        self.0 .0.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, _canvas: &mut Canvas, _input: &Input) {}
}

/// Lay `root` out in a `w` x `h` area at 0,0. `None` if no font is installed.
fn lay_out(root: &dyn Widget, w: f32, h: f32) -> Option<Size> {
    let text = Text::load_default().ok()?;
    Some(root.layout(&text, Point::ZERO, Constraints::loose(Size::new(w, h))))
}

fn at(widget: &Fixed) -> (f32, f32) {
    let r = widget.rect();
    (r.x, r.y)
}

#[test]
fn grid_sizes_columns_and_rows_by_largest_child() {
    let grid = Grid::new(2).spacing(10.0).padding(0.0);
    let (a, b, c) = (fixed(50.0, 20.0), fixed(30.0, 40.0), fixed(70.0, 10.0));
    grid.add(&a);
    grid.add(&b);
    grid.add(&c);
    let Some(size) = lay_out(&grid, 500.0, 500.0) else {
        return;
    };

    // Column 0 is 70 wide (c), column 1 is 30; row 0 is 40 tall (b), row 1 is 10.
    assert_eq!(at(&a), (0.0, 0.0));
    assert_eq!(at(&b), (80.0, 0.0));
    assert_eq!(at(&c), (0.0, 50.0));
    assert_eq!(size, Size::new(70.0 + 10.0 + 30.0, 40.0 + 10.0 + 10.0));
}

#[test]
fn flow_wraps_when_the_line_is_full() {
    let flow = Flow::new().spacing(10.0).padding(0.0);
    let (a, b, c) = (fixed(60.0, 20.0), fixed(60.0, 30.0), fixed(60.0, 20.0));
    flow.add(&a);
    flow.add(&b);
    flow.add(&c);
    // Room for two per line: 60 + 10 + 60 = 130 <= 150, a third would need 200.
    let Some(size) = lay_out(&flow, 150.0, 500.0) else {
        return;
    };

    assert_eq!(at(&a), (0.0, 5.0)); // centered on the taller (30) first line
    assert_eq!(at(&b), (70.0, 0.0));
    assert_eq!(at(&c), (0.0, 40.0)); // below the taller (30) first line + 10
    assert_eq!(size, Size::new(130.0, 60.0));
}

#[test]
fn dock_gives_each_side_its_slice_and_fill_the_rest() {
    let dock = DockPanel::new().spacing(0.0).padding(0.0);
    let (top, bottom, left, right, fill) = (
        fixed(100.0, 20.0),
        fixed(100.0, 30.0),
        fixed(40.0, 10.0),
        fixed(50.0, 10.0),
        fixed(10.0, 10.0),
    );
    dock.add_docked(&top, Dock::Top);
    dock.add_docked(&bottom, Dock::Bottom);
    dock.add_docked(&left, Dock::Left);
    dock.add_docked(&right, Dock::Right);
    dock.add(&fill);
    let Some(_) = lay_out(&dock, 300.0, 200.0) else {
        return;
    };

    assert_eq!(at(&top), (0.0, 0.0));
    assert_eq!(at(&bottom), (0.0, 170.0)); // 200 - 30
    assert_eq!(at(&left), (0.0, 20.0)); // below top
    assert_eq!(at(&right), (250.0, 20.0)); // 300 - 50
    assert_eq!(at(&fill), (40.0, 20.0)); // right of left, below top

    // Like WinForms: docked children stretch along their edge, Fill fills.
    assert_eq!(size_of(&top), (300.0, 20.0));
    assert_eq!(size_of(&bottom), (300.0, 30.0));
    assert_eq!(size_of(&left), (40.0, 150.0)); // 200 - top 20 - bottom 30
    assert_eq!(size_of(&right), (50.0, 150.0));
    assert_eq!(size_of(&fill), (210.0, 150.0)); // 300 - 40 - 50
    assert_eq!(dock.dock_of(&fill), Dock::Fill);
}

fn size_of(widget: &Fixed) -> (f32, f32) {
    let r = widget.rect();
    (r.w, r.h)
}

#[test]
fn stack_content_sizing_fit_fill_fixed() {
    let make = |width: Sizing, height: Sizing| {
        let stack = Stack::vertical()
            .spacing(10.0)
            .padding(0.0)
            .content_width(width)
            .content_height(height);
        let (a, b) = (fixed(40.0, 20.0), fixed(60.0, 10.0));
        stack.add(&a);
        stack.add(&b);
        (stack, a, b)
    };

    // Fit: natural sizes; the stack wraps them.
    let (stack, a, b) = make(Sizing::Fit, Sizing::Fit);
    let Some(size) = lay_out(&stack, 300.0, 200.0) else {
        return;
    };
    assert_eq!((size_of(&a), size_of(&b)), ((40.0, 20.0), (60.0, 10.0)));
    assert_eq!(size, Size::new(60.0, 40.0));

    // Fill: full width across; down the stack they split 200 - 10 equally.
    let (stack, a, b) = make(Sizing::Fill, Sizing::Fill);
    let Some(size) = lay_out(&stack, 300.0, 200.0) else {
        return;
    };
    assert_eq!((size_of(&a), size_of(&b)), ((300.0, 95.0), (300.0, 95.0)));
    assert_eq!(at(&b), (0.0, 105.0));
    assert_eq!(size, Size::new(300.0, 200.0));

    // Fixed width, natural height.
    let (stack, a, b) = make(Sizing::Fixed(100.0), Sizing::Fit);
    let Some(_) = lay_out(&stack, 300.0, 200.0) else {
        return;
    };
    assert_eq!((size_of(&a), size_of(&b)), ((100.0, 20.0), (100.0, 10.0)));
}

#[test]
fn stack_own_size_and_fill_children() {
    // A 150px-wide, full-height stack; its children fill its width.
    let stack = Stack::vertical()
        .padding(5.0)
        .width(Sizing::Fixed(150.0))
        .height(Sizing::Fill)
        .content_width(Sizing::Fill);
    let child = fixed(40.0, 20.0);
    stack.add(&child);
    let Some(size) = lay_out(&stack, 600.0, 400.0) else {
        return;
    };

    assert_eq!(size, Size::new(150.0, 400.0));
    assert_eq!(size_of(&child), (140.0, 20.0)); // 150 minus padding on both sides
}

#[test]
fn dragging_a_dock_handle_resizes_the_docked_child() {
    let dock = DockPanel::new().spacing(8.0).padding(0.0);
    let (left, fill) = (fixed(100.0, 50.0), fixed(10.0, 10.0));
    dock.add_docked(&left, Dock::Left);
    dock.add(&fill);
    let Some(_) = lay_out(&dock, 400.0, 300.0) else {
        return;
    };

    // The handle is the 8px gap right after the 100px-wide child.
    assert_eq!(
        dock.cursor_at(Point::new(104.0, 20.0)),
        Some(Cursor::ResizeColumn)
    );
    assert_eq!(dock.cursor_at(Point::new(50.0, 20.0)), None);

    let mut drag = dock
        .drag_start(Point::new(104.0, 20.0))
        .expect("handle under pointer");
    drag(Point::new(164.0, 20.0)); // 60px to the right
    lay_out(&dock, 400.0, 300.0);
    assert_eq!(size_of(&left).0, 160.0);
    assert_eq!(at(&fill).0, 168.0); // fill starts after the child and the gap

    // Can't be dragged below the minimum size.
    let mut drag = dock
        .drag_start(Point::new(164.0, 20.0))
        .expect("handle moved too");
    drag(Point::new(0.0, 20.0));
    lay_out(&dock, 400.0, 300.0);
    assert_eq!(size_of(&left).0, 40.0);
}

#[test]
fn collapsed_tab_panel_has_no_dock_resize_handle() {
    let dock = DockPanel::new().spacing(8.0).padding(0.0);
    let tabs = TabPanel::new().collapsible(true).animated(false);
    tabs.add_tab("A", &fixed(10.0, 10.0));
    dock.add_docked(&tabs, Dock::Top);
    dock.set_size(&tabs, 100.0);
    dock.add(&fixed(10.0, 10.0));
    let Some(_) = lay_out(&dock, 400.0, 300.0) else { return };

    // Open: the gap below the 100px tabs is a handle.
    assert_eq!(dock.cursor_at(Point::new(50.0, 104.0)), Some(Cursor::ResizeRow));

    tabs.set_collapsed(true);
    lay_out(&dock, 400.0, 300.0);
    let below_headers = tabs.rect().h + 4.0;
    assert_eq!(dock.cursor_at(Point::new(50.0, below_headers)), None);
    assert!(dock.drag_start(Point::new(50.0, below_headers)).is_none());
}

#[test]
fn hidden_children_take_no_space_and_come_back_in_place() {
    let flow = Flow::new().spacing(10.0).padding(0.0);
    let (a, b, c) = (fixed(60.0, 20.0), fixed(60.0, 20.0), fixed(60.0, 20.0));
    flow.add(&a);
    flow.add(&b);
    flow.add(&c);

    b.set_visible(false);
    assert!(!b.is_visible());
    assert_eq!(flow.count(), 3);
    assert_eq!(flow.children().visible_count(), 2);
    let Some(size) = lay_out(&flow, 500.0, 500.0) else {
        return;
    };
    assert_eq!(at(&c), (70.0, 0.0)); // right after `a`, no gap for `b`
    assert_eq!(size, Size::new(130.0, 20.0));

    b.set_visible(true);
    lay_out(&flow, 500.0, 500.0);
    assert_eq!(at(&b), (70.0, 0.0));
    assert_eq!(at(&c), (140.0, 0.0));
}

#[test]
fn stack_spacing_ignores_hidden_children() {
    let stack = Stack::vertical().spacing(10.0);
    let (a, b, c) = (fixed(50.0, 20.0), fixed(50.0, 20.0), fixed(50.0, 20.0));
    stack.add(&a);
    stack.add(&b);
    stack.add(&c);
    c.set_visible(false);
    let Some(size) = lay_out(&stack, 500.0, 500.0) else {
        return;
    };
    assert_eq!(size.h, 50.0); // 20 + 10 + 20, no trailing gap
}

#[test]
fn removed_widgets_leave_and_can_be_added_elsewhere() {
    let (first, second) = (Stack::vertical(), Stack::vertical());
    let (a, b) = (fixed(10.0, 10.0), fixed(10.0, 10.0));
    first.add(&a);
    first.add(&b);

    assert!(first.remove(&a));
    assert!(!first.remove(&a)); // already gone
    assert_eq!(first.count(), 1);

    b.remove_from_parent();
    assert_eq!(first.count(), 0);
    b.remove_from_parent(); // not in anything: no-op

    second.add(&a);
    assert_eq!(a.parent().count(), 1);
    assert_eq!(second.count(), 1);
}

#[test]
fn stack_aligns_children_across() {
    let row = Stack::horizontal().spacing(0.0).content_align(Align::Center);
    let (a, b) = (fixed(10.0, 40.0), fixed(10.0, 20.0));
    row.add(&a);
    row.add(&b);
    if lay_out(&row, 500.0, 500.0).is_none() {
        return;
    }
    assert_eq!(at(&a), (0.0, 0.0));
    assert_eq!(at(&b), (10.0, 10.0));

    let column = Stack::vertical()
        .width(Sizing::Fixed(100.0))
        .padding(5.0)
        .content_align(Align::End);
    let c = fixed(30.0, 10.0);
    column.add(&c);
    lay_out(&column, 500.0, 500.0);
    assert_eq!(at(&c), (65.0, 5.0));
}

#[test]
fn stack_aligns_children_along() {
    let row = Stack::horizontal()
        .width(Sizing::Fill)
        .spacing(10.0)
        .padding(5.0)
        .main_align(Align::End);
    let (a, b) = (fixed(20.0, 10.0), fixed(30.0, 10.0));
    row.add(&a);
    row.add(&b);
    if lay_out(&row, 200.0, 100.0).is_none() {
        return;
    }
    // 60 used of 190: everything moves right by 130.
    assert_eq!(at(&a), (135.0, 5.0));
    assert_eq!(at(&b), (165.0, 5.0));
}

#[test]
fn dock_fraction_follows_the_panel_size() {
    let dock = DockPanel::new().spacing(0.0).padding(10.0);
    let bottom = fixed(10.0, 10.0);
    dock.add_docked(&bottom, Dock::Bottom);
    dock.set_fraction(&bottom, 0.5);
    dock.add(&fixed(10.0, 10.0));
    if lay_out(&dock, 400.0, 220.0).is_none() {
        return;
    }
    // Half of the 200px inside the padding, at the bottom.
    assert_eq!(size_of(&bottom), (380.0, 100.0));
    assert_eq!(at(&bottom), (10.0, 110.0));

    lay_out(&dock, 400.0, 420.0);
    assert_eq!(size_of(&bottom).1, 200.0);
}

#[test]
fn linked_tab_panels_follow_each_other() {
    let (a, b) = (TabPanel::new(), TabPanel::new());
    for tabs in [&a, &b] {
        tabs.add_tab("One", &fixed(10.0, 10.0));
        tabs.add_tab("Two", &fixed(10.0, 10.0));
    }
    let other = b.clone();
    a.on_change(move |_, i| other.select_index(i));
    let other = a.clone();
    b.on_change(move |_, i| other.select_index(i));

    a.select_index(1);
    assert_eq!(b.selected_index(), Some(1));
    b.select_index(0);
    assert_eq!(a.selected_index(), Some(0));
}

#[test]
fn toggle_button_flips_before_on_click() {
    let button = Button::new("Bold").toggle(true);
    let seen = std::rc::Rc::new(std::cell::Cell::new(None));
    let s = seen.clone();
    button.on_click(move |b| s.set(Some(b.is_on())));
    assert!(!button.is_on());
    button.fire();
    assert_eq!(seen.get(), Some(true));
    button.fire();
    assert_eq!(seen.get(), Some(false));

    // Plain buttons never turn on.
    let plain = Button::new("OK");
    plain.set_on(true);
    plain.fire();
    assert!(!plain.is_on());
}

#[test]
fn dock_min_size_holds_against_dragging_and_fractions() {
    let dock = DockPanel::new().padding(0.0).spacing(0.0);
    let side = Panel::new();
    dock.add_docked(&side, Dock::Right);
    dock.set_min_size(&side, 200.0);
    let lay = || {
        let Ok(text) = Text::load_default() else { return None };
        dock.layout(&text, Point::ZERO, Constraints::tight(Size::new(800.0, 400.0)));
        Some(side.rect().w)
    };
    dock.set_size(&side, 50.0); // as if dragged narrow
    let Some(w) = lay() else { return };
    assert_eq!(w, 200.0);
    dock.set_fraction(&side, 0.1);
    assert_eq!(lay(), Some(200.0));
    dock.set_size(&side, 300.0);
    assert_eq!(lay(), Some(300.0));
}
