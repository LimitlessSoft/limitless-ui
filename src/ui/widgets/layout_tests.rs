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
    let (top, bottom, left, right, fill) =
        (fixed(100.0, 20.0), fixed(100.0, 30.0), fixed(40.0, 10.0), fixed(50.0, 10.0), fixed(10.0, 10.0));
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
        let stack = Stack::vertical().spacing(10.0).padding(0.0).content_width(width).content_height(height);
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
    let stack =
        Stack::vertical().padding(5.0).width(Sizing::Fixed(150.0)).height(Sizing::Fill).content_width(Sizing::Fill);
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
    assert_eq!(dock.cursor_at(Point::new(104.0, 20.0)), Some(Cursor::ResizeColumn));
    assert_eq!(dock.cursor_at(Point::new(50.0, 20.0)), None);

    let mut drag = dock.drag_start(Point::new(104.0, 20.0)).expect("handle under pointer");
    drag(Point::new(164.0, 20.0)); // 60px to the right
    lay_out(&dock, 400.0, 300.0);
    assert_eq!(size_of(&left).0, 160.0);
    assert_eq!(at(&fill).0, 168.0); // fill starts after the child and the gap

    // Can't be dragged below the minimum size.
    let mut drag = dock.drag_start(Point::new(164.0, 20.0)).expect("handle moved too");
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

    let column = Stack::vertical().width(Sizing::Fixed(100.0)).padding(5.0).content_align(Align::End);
    let c = fixed(30.0, 10.0);
    column.add(&c);
    lay_out(&column, 500.0, 500.0);
    assert_eq!(at(&c), (65.0, 5.0));
}

#[test]
fn stack_aligns_children_along() {
    let row = Stack::horizontal().width(Sizing::Fill).spacing(10.0).padding(5.0).main_align(Align::End);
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

#[test]
fn stack_justify_spreads_children() {
    let make = |justify: Justify| {
        let row = Stack::horizontal().width(Sizing::Fixed(200.0)).spacing(0.0).justify(justify);
        let (a, b) = (fixed(20.0, 10.0), fixed(20.0, 10.0));
        row.add(&a);
        row.add(&b);
        (row, a, b)
    };
    let (row, a, b) = make(Justify::SpaceBetween);
    if lay_out(&row, 500.0, 100.0).is_none() {
        return;
    }
    assert_eq!((at(&a).0, at(&b).0), (0.0, 180.0));
    let (row, a, b) = make(Justify::SpaceEvenly);
    lay_out(&row, 500.0, 100.0);
    // 160 free, in three equal parts.
    let third = 160.0 / 3.0;
    assert_eq!((at(&a).0, at(&b).0), (third, third * 2.0 + 20.0));
    let (row, a, b) = make(Justify::SpaceAround);
    lay_out(&row, 500.0, 100.0);
    assert_eq!((at(&a).0, at(&b).0), (40.0, 140.0));
}

#[test]
fn stack_grow_shares_the_leftover() {
    let row = Stack::horizontal().width(Sizing::Fixed(300.0)).spacing(10.0);
    let (a, b, c) = (fixed(50.0, 10.0), fixed(10.0, 10.0), fixed(10.0, 10.0));
    row.add(&a);
    row.add(&b);
    row.add(&c);
    row.set_grow(&b, 1.0);
    row.set_grow(&c, 3.0);
    if lay_out(&row, 500.0, 100.0).is_none() {
        return;
    }
    // 300 - 50 - 2 gaps = 230 left: 57.5 and 172.5.
    assert_eq!(size_of(&a).0, 50.0);
    assert_eq!(size_of(&b).0, 57.5);
    assert_eq!(size_of(&c).0, 172.5);
    assert_eq!(at(&c).0, 50.0 + 10.0 + 57.5 + 10.0);
}

#[test]
fn stack_reverse_lays_out_last_first() {
    let column = Stack::vertical().spacing(5.0).reverse(true);
    let (a, b) = (fixed(10.0, 20.0), fixed(10.0, 30.0));
    column.add(&a);
    column.add(&b);
    if lay_out(&column, 100.0, 100.0).is_none() {
        return;
    }
    assert_eq!(at(&b), (0.0, 0.0));
    assert_eq!(at(&a), (0.0, 35.0));
}

#[test]
fn grid_spans_and_fixed_cells() {
    let grid = Grid::new(3).spacing(10.0).padding(0.0);
    let (wide, x, y, z) = (fixed(200.0, 20.0), fixed(40.0, 20.0), fixed(40.0, 20.0), fixed(40.0, 20.0));
    grid.add_span(&wide, 2, 1);
    grid.add(&x);
    grid.add(&y);
    grid.add_cell(&z, 2, 2);
    if lay_out(&grid, 500.0, 500.0).is_none() {
        return;
    }
    // The wide child needs 200 over columns 0 and 1 (40 + 0 + gap): both grow by 75.
    assert_eq!(at(&wide), (0.0, 0.0));
    assert_eq!(at(&x), (210.0, 0.0));
    assert_eq!(at(&y), (0.0, 30.0));
    assert_eq!(at(&z), (210.0, 60.0));
    assert_eq!(grid.shape(), (3, 3));
}

#[test]
fn grid_tracks_and_auto_columns() {
    let grid = Grid::new(2)
        .spacing(0.0)
        .padding(0.0)
        .column(0, GridTrack::Fixed(80.0))
        .column(1, GridTrack::Weight(1.0))
        .fill_cells(true);
    let (a, b) = (fixed(10.0, 10.0), fixed(10.0, 10.0));
    grid.add(&a);
    grid.add(&b);
    let Some(size) = lay_out(&grid, 300.0, 100.0) else {
        return;
    };
    assert_eq!(size_of(&a), (80.0, 10.0));
    assert_eq!(size_of(&b), (220.0, 10.0));
    assert_eq!(size.w, 300.0);

    // 330 wide fits three 100px columns (+ 2 gaps of 10), not four.
    let cards = Grid::auto_columns(100.0).spacing(10.0).padding(0.0);
    let items: Vec<Fixed> = (0..5).map(|_| fixed(10.0, 10.0)).collect();
    for item in &items {
        cards.add(item);
    }
    lay_out(&cards, 330.0, 500.0);
    assert_eq!(cards.shape(), (3, 2));
    assert_eq!(size_of(&items[0]).0, 310.0 / 3.0);
    assert_eq!(at(&items[3]).1, 20.0);
}

#[test]
fn grid_cell_align_centers_in_the_cell() {
    let grid = Grid::new(1)
        .padding(0.0)
        .column(0, GridTrack::Fixed(100.0))
        .row(0, GridTrack::Fixed(50.0))
        .cell_align(Align::Center, Align::End);
    let a = fixed(20.0, 10.0);
    grid.add(&a);
    if lay_out(&grid, 500.0, 500.0).is_none() {
        return;
    }
    assert_eq!(at(&a), (40.0, 40.0));
}

#[test]
fn flow_justify_align_and_line_limits() {
    let flow = Flow::new()
        .spacing(10.0)
        .line_spacing(20.0)
        .padding(0.0)
        .justify(Justify::End)
        .align(Align::Start)
        .max_per_line(2);
    let (a, b, c) = (fixed(30.0, 10.0), fixed(30.0, 20.0), fixed(30.0, 10.0));
    flow.add(&a);
    flow.add(&b);
    flow.add(&c);
    let Some(size) = lay_out(&flow, 200.0, 500.0) else {
        return;
    };
    // Two per line, pushed to the right end of the 200px flow.
    assert_eq!(at(&a), (130.0, 0.0));
    assert_eq!(at(&b), (170.0, 0.0));
    assert_eq!(at(&c), (170.0, 40.0)); // 20 tall line + 20 line gap
    assert_eq!(size, Size::new(200.0, 50.0));
}

#[test]
fn vertical_flow_wraps_into_columns() {
    let flow = Flow::vertical().spacing(10.0).padding(0.0).align(Align::Start);
    let (a, b, c) = (fixed(30.0, 40.0), fixed(50.0, 40.0), fixed(30.0, 40.0));
    flow.add(&a);
    flow.add(&b);
    flow.add(&c);
    let Some(size) = lay_out(&flow, 500.0, 100.0) else {
        return;
    };
    assert_eq!(at(&a), (0.0, 0.0));
    assert_eq!(at(&b), (0.0, 50.0));
    assert_eq!(at(&c), (60.0, 0.0)); // next column, after the widest (50) + 10
    assert_eq!(size, Size::new(90.0, 90.0));
}

#[test]
fn dock_collapse_leaves_a_strip_and_comes_back() {
    let dock = DockPanel::new().spacing(8.0).padding(0.0).collapsible(true);
    let (left, fill) = (fixed(100.0, 50.0), fixed(10.0, 10.0));
    dock.add_docked(&left, Dock::Left);
    dock.add(&fill);
    let seen = std::rc::Rc::new(std::cell::Cell::new(None));
    let s = seen.clone();
    dock.on_collapse(move |_, collapsed| s.set(Some(collapsed)));
    if lay_out(&dock, 400.0, 300.0).is_none() {
        return;
    }
    assert_eq!(at(&fill).0, 108.0);

    // Dragging below half the minimum (40) collapses it.
    let mut drag = dock.drag_start(Point::new(104.0, 20.0)).expect("handle");
    drag(Point::new(10.0, 20.0));
    assert!(dock.is_collapsed(&left));
    assert_eq!(seen.get(), Some(true));
    lay_out(&dock, 400.0, 300.0);
    assert_eq!(at(&fill).0, 8.0); // just the 8px strip
    assert_eq!(dock.cursor_at(Point::new(4.0, 20.0)), Some(Cursor::ResizeColumn));

    // A click on the strip opens it again at its old size.
    let mut out = Vec::new();
    let p = Point::new(4.0, 20.0);
    dock.click(p, p, &mut out);
    for action in out {
        action();
    }
    assert!(!dock.is_collapsed(&left));
    assert_eq!(seen.get(), Some(false));
    lay_out(&dock, 400.0, 300.0);
    assert_eq!(at(&fill).0, 108.0);
}

#[test]
fn splitter_shares_room_and_drags() {
    let (a, b) = (fixed(10.0, 10.0), fixed(10.0, 10.0));
    let split = Splitter::horizontal(&a, &b).divider(10.0).ratio(0.25).collapsible(true);
    if lay_out(&split, 410.0, 200.0).is_none() {
        return;
    }
    assert_eq!(size_of(&a), (100.0, 200.0));
    assert_eq!(at(&b), (110.0, 0.0));
    assert_eq!(size_of(&b), (300.0, 200.0));
    assert_eq!(split.cursor_at(Point::new(105.0, 50.0)), Some(Cursor::ResizeColumn));

    // Drag the divider 100px right: the ratio follows.
    let mut drag = split.drag_start(Point::new(105.0, 50.0)).expect("divider");
    drag(Point::new(205.0, 50.0));
    lay_out(&split, 410.0, 200.0);
    assert_eq!(size_of(&a).0, 200.0);
    lay_out(&split, 810.0, 200.0);
    assert_eq!(size_of(&a).0, 400.0); // still half

    // Past half the second pane's minimum: it collapses.
    let mut drag = split.drag_start(Point::new(405.0, 50.0)).expect("divider");
    drag(Point::new(805.0, 50.0));
    assert_eq!(split.collapsed(), Some(SplitPane::Second));
    lay_out(&split, 810.0, 200.0);
    assert_eq!(size_of(&a).0, 800.0);
    split.expand();
    lay_out(&split, 810.0, 200.0);
    assert_eq!(size_of(&a).0, 400.0);

    // A fixed second pane keeps its size when resized.
    let (c, d) = (fixed(10.0, 10.0), fixed(10.0, 10.0));
    let side = Splitter::vertical(&c, &d).divider(10.0).second_size(50.0);
    lay_out(&side, 100.0, 300.0);
    assert_eq!(size_of(&d), (100.0, 50.0));
    lay_out(&side, 100.0, 500.0);
    assert_eq!(size_of(&d).1, 50.0);
}

#[test]
fn expander_opens_and_closes() {
    let content = fixed(100.0, 60.0);
    let more = Expander::new("More", &content).animated(false).padding(10.0);
    let toggled = std::rc::Rc::new(std::cell::Cell::new(0));
    let t = toggled.clone();
    more.on_toggle(move |_, _| t.set(t.get() + 1));
    let Some(closed) = lay_out(&more, 400.0, 400.0) else {
        return;
    };
    // Closed: just the header.
    assert!(closed.h < 60.0);
    assert!(closed.w >= 120.0);

    // A click on the header opens it.
    let p = Point::new(5.0, 5.0);
    let mut out = Vec::new();
    more.click(p, p, &mut out);
    for action in out {
        action();
    }
    assert!(more.is_expanded());
    assert_eq!(toggled.get(), 1);
    let open = lay_out(&more, 400.0, 400.0).unwrap();
    assert_eq!(open.h, closed.h + 80.0);
    assert_eq!(at(&content), (10.0, closed.h + 10.0));

    // Space closes it again.
    assert!(more.key(&Key::Text(" ".into())));
    assert!(!more.is_expanded());
    assert_eq!(toggled.get(), 2);
}

#[test]
fn card_stacks_header_body_and_footer() {
    let card = Card::new().padding(10.0).spacing(5.0).width(Sizing::Fixed(200.0)).shadow(false);
    let (a, b, footer, action) = (fixed(50.0, 20.0), fixed(60.0, 30.0), fixed(80.0, 15.0), fixed(16.0, 16.0));
    card.add(&a);
    card.add(&b);
    card.set_footer(&footer);
    card.set_action(&action);
    let Some(size) = lay_out(&card, 500.0, 500.0) else {
        return;
    };
    // No title: the header is just the 16px action, at the right.
    assert_eq!(at(&action), (200.0 - 10.0 - 16.0, 10.0));
    assert_eq!(at(&a), (10.0, 10.0 + 16.0 + 5.0));
    assert_eq!(at(&b).1, 31.0 + 20.0 + 5.0);
    // Footer below a 1px line with a gap on each side.
    assert_eq!(at(&footer).1, 56.0 + 30.0 + 5.0 + 1.0 + 5.0);
    assert_eq!(size, Size::new(200.0, 97.0 + 15.0 + 10.0));

    // A new footer replaces the old one.
    card.set_footer(&fixed(10.0, 10.0));
    assert_eq!(card.count(), 4);
}

#[test]
fn group_box_frames_its_child() {
    let child = fixed(100.0, 40.0);
    let group = GroupBox::new("Options", &child).padding(10.0);
    let Some(size) = lay_out(&group, 500.0, 500.0) else {
        return;
    };
    let r = child.rect();
    assert_eq!(r.x, 10.0);
    assert!(r.y > 10.0); // below the title
    assert_eq!(size.w, 120.0);
    assert_eq!(size.h, r.y + 40.0 + 5.0); // half the padding below
}

#[test]
fn center_and_aspect_ratio() {
    let child = fixed(40.0, 20.0);
    let center = Center::new(&child);
    if lay_out(&center, 200.0, 100.0).is_none() {
        return;
    }
    assert_eq!(at(&child), (80.0, 40.0));
    assert_eq!(center.rect().w, 200.0);

    let corner = fixed(10.0, 10.0);
    let top_right = Center::new(&corner).align(Align::End, Align::Start);
    lay_out(&top_right, 200.0, 100.0);
    assert_eq!(at(&corner), (190.0, 0.0));

    let video = fixed(10.0, 10.0);
    let frame = AspectRatio::new(16.0 / 9.0, &video);
    lay_out(&frame, 320.0, 1000.0);
    assert_eq!(size_of(&video), (320.0, 180.0));
    // Too short for the full width: the height limits it.
    lay_out(&frame, 320.0, 90.0);
    assert_eq!(size_of(&video), (160.0, 90.0));
}

#[test]
fn panel_padding_and_unlimited_room() {
    let panel = Panel::new().padding(8.0).border(true);
    let a = fixed(50.0, 30.0);
    panel.add_at(&a, 10.0, 0.0);
    let Some(text) = Text::load_default().ok() else {
        return;
    };
    let size = panel.layout(&text, Point::ZERO, Constraints::loose(Size::new(f32::INFINITY, f32::INFINITY)));
    assert_eq!(at(&a), (18.0, 8.0));
    assert_eq!(size, Size::new(18.0 + 50.0 + 8.0, 8.0 + 30.0 + 8.0));
}

#[test]
fn a_stack_stops_at_its_max_width() {
    let stack = Stack::vertical().width(Sizing::Fill).content_width(Sizing::Fill).padding(10.0).max_width(300.0);
    let child = fixed(50.0, 20.0);
    stack.add(&child);
    let Some(size) = lay_out(&stack, 900.0, 500.0) else {
        return;
    };
    assert_eq!((size.w, child.rect().w), (300.0, 280.0));
    // It still shrinks with less room.
    assert_eq!(lay_out(&stack, 200.0, 500.0).unwrap().w, 200.0);
    let fixed = Stack::vertical().width(Sizing::Fixed(500.0)).max_width(300.0);
    assert_eq!(lay_out(&fixed, 900.0, 500.0).unwrap().w, 300.0);
}

#[test]
fn an_alert_is_as_wide_as_asked() {
    let wide = |alert: Alert| lay_out(&alert, 600.0, 500.0).map(|s| s.w);
    let Some(fit) = wide(Alert::new("Short")) else {
        return;
    };
    assert!(fit < 200.0);
    assert_eq!(wide(Alert::new("Short").width(Sizing::Fill)), Some(600.0));
    assert_eq!(wide(Alert::new("Short").width(Sizing::Fixed(300.0))), Some(300.0));
}

/// The pixels of `widget`, drawn at 0,0 on black.
fn pixels(widget: &dyn Widget, w: u32, h: u32) -> Option<Vec<u32>> {
    let window = Window::new("test").decorations(Decorations::None);
    override_theme(|t| t.background = Color::rgb(0));
    window.add(widget);
    let mut out = crate::Offscreen::new(Text::load_default().ok()?);
    let drawn = out.render(Backend::Cpu, &window, w, h, 1.0, std::time::Instant::now()).unwrap();
    Some(drawn.iter().map(|p| p & 0xFFFFFF).collect())
}

#[test]
fn own_colors_and_corners_are_drawn() {
    const W: u32 = 60;
    let see = |widget: &dyn Widget, x: u32, y: u32| pixels(widget, W, 60).map(|p| p[(y * W + x) as usize]);
    let red = Color::rgb(0xFF0000);

    let stack = |r| Stack::vertical().width(Sizing::Fill).height(Sizing::Fill).background(red).radius(r);
    let Some(square) = see(&stack(0.0), 0, 0) else {
        return;
    };
    assert_eq!(square, 0xFF0000);
    assert_eq!(see(&stack(20.0), 0, 0), Some(0));

    let card = |r| {
        Card::new()
            .width(Sizing::Fill)
            .height(Sizing::Fill)
            .shadow(false)
            .background(Color::rgb(0xFF))
            .radius(r)
            .border_color(red)
    };
    assert_eq!(see(&card(0.0), 0, 0), Some(0xFF0000), "the border");
    assert_eq!(see(&card(0.0), 5, 5), Some(0xFF), "inside it");
    assert_eq!(see(&card(20.0), 0, 0), Some(0));

    let badge = Badge::new("Wide enough").color(red).background(Color::rgb(0xFF));
    assert_eq!(see(&badge, 10, 1), Some(0xFF));
}

#[test]
fn a_drawing_stays_in_its_rect() {
    let drawing = Drawing::new(20.0, 10.0, |canvas, area| {
        canvas.fill_rect(area.inset(-30.0), Color::rgb(0x00FF00));
    });
    let Some(p) = pixels(&drawing, 60, 60) else {
        return;
    };
    assert_eq!(drawing.rect(), Rect::new(Point::ZERO, Size::new(20.0, 10.0)));
    assert_eq!((p[0], p[9 * 60 + 19]), (0x00FF00, 0x00FF00));
    assert_eq!(p.iter().filter(|&&c| c != 0).count(), 200);
}
