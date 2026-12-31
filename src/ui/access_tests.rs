use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::*;
use crate::prelude::*;
use crate::ui::widgets::*;

/// Widgets above each other.
macro_rules! vstack {
    ($($widget:expr),* $(,)?) => {{
        let stack = Stack::vertical();
        $(stack.add($widget);)*
        stack
    }};
}

/// `widget` alone in a window, and what is told about it.
struct Fixture {
    window: Window,
    text: Text,
}

impl Fixture {
    /// `None` where there are no fonts to lay anything out with.
    fn new(widget: &dyn Widget) -> Option<Self> {
        let text = Text::load_default().ok()?;
        let window = Window::new("Test");
        window.add(widget);
        Some(Fixture { window, text })
    }

    fn tree(&self) -> AccessTree {
        let tree = AccessTree::of(&self.window, &self.text, Size::new(800.0, 600.0));
        check(&tree);
        tree
    }

    /// Do `action` with the node called `name`.
    fn act(&self, name: &str, action: AccessAction) -> bool {
        let tree = self.tree();
        let id = tree.find(name).unwrap_or_else(|| panic!("no {name:?} in\n{tree}")).id;
        tree.perform(id, &action)
    }

    /// Do `action` with the first `role`.
    fn act_on(&self, role: AccessRole, action: AccessAction) -> bool {
        let tree = self.tree();
        let id = tree.all(role).first().unwrap_or_else(|| panic!("no {role:?} in\n{tree}")).id;
        tree.perform(id, &action)
    }

    fn node(&self, name: &str) -> AccessNode {
        let tree = self.tree();
        tree.find(name).unwrap_or_else(|| panic!("no {name:?} in\n{tree}")).node.clone()
    }

    fn first(&self, role: AccessRole) -> AccessNode {
        let tree = self.tree();
        tree.all(role).first().unwrap_or_else(|| panic!("no {role:?} in\n{tree}")).node.clone()
    }

    fn names(&self, role: AccessRole) -> Vec<String> {
        self.tree().all(role).iter().map(|i| i.node.name.clone().unwrap_or_default()).collect()
    }
}

/// What must hold of every tree.
fn check(tree: &AccessTree) {
    let mut seen = std::collections::HashSet::new();
    for item in tree.items() {
        assert!(seen.insert(item.id), "two nodes with one number in\n{tree}");
        for child in &item.children {
            assert_eq!(tree.get(*child).unwrap().parent, Some(item.id));
        }
    }
    assert!(tree.get(tree.focus().id).is_some());
}

/// A handler's count of calls.
fn counter() -> (Rc<Cell<u32>>, impl Fn()) {
    let n = Rc::new(Cell::new(0));
    let m = n.clone();
    (n, move || m.set(m.get() + 1))
}

#[test]
fn names_come_from_the_app_then_the_widget_then_the_tooltip() {
    let icon = || Button::from_icon(Icon::Search);
    let (named, tipped) = (icon().accessible_name("Search the shop"), icon());
    Tooltip::attach(&tipped, "Find");
    let both = Button::new("Save").accessible_description("Writes it to disk");
    Tooltip::attach(&both, "Ctrl+S");
    let plain = Button::new("Open");
    Tooltip::attach(&plain, "Opens a file");
    let Some(f) = Fixture::new(&vstack![&named, &tipped, &both, &plain]) else { return };
    assert_eq!(f.names(AccessRole::Button), ["Search the shop", "Find", "Save", "Open"]);
    assert_eq!(f.node("Save").description.as_deref(), Some("Writes it to disk"));
    assert_eq!(f.node("Open").description.as_deref(), Some("Opens a file"));
    assert_eq!(f.node("Find").description, None);
    named.set_accessible_name("Look");
    assert!(f.tree().find("Look").is_some());
    // An empty name is no name.
    named.set_accessible_name("");
    assert_eq!(f.names(AccessRole::Button)[0], "");
}

#[test]
fn layout_widgets_pass_their_children_through_unless_named() {
    let row = vstack![&Button::new("One")];
    let Some(f) = Fixture::new(&vstack![&row, &Label::new("Two")]) else { return };
    let tree = f.tree();
    let top: Vec<_> = tree.children(tree.root()).map(|i| i.node.name.clone().unwrap()).collect();
    assert_eq!(top, ["One", "Two"]);
    row.set_accessible_name("Tools");
    let tree = f.tree();
    let tools = tree.find("Tools").unwrap();
    assert_eq!(tools.node.role, AccessRole::Group);
    assert_eq!(tree.children(tools).count(), 1);
}

#[test]
fn numbers_stay_the_same_and_hidden_widgets_are_left_out() {
    let (a, b) = (Button::new("A"), Button::new("B"));
    let stack = vstack![&a, &b];
    let Some(f) = Fixture::new(&stack) else { return };
    let (first, second) = (f.tree(), f.tree());
    let ids = |t: &AccessTree| t.items().iter().map(|i| i.id).collect::<Vec<_>>();
    assert_eq!(ids(&first), ids(&second));
    let b_id = first.find("B").unwrap().id;
    a.set_visible(false);
    b.set_text("C");
    let tree = f.tree();
    assert!(tree.find("A").is_none());
    assert_eq!(tree.find("C").unwrap().id, b_id);
    // What is gone can't be used.
    assert!(!first.perform(first.find("A").unwrap().id, &AccessAction::Click));
}

#[test]
fn buttons_click_and_toggle() {
    let (n, hit) = counter();
    let b = Button::new("Go");
    b.on_click(move |_| hit());
    let toggle = Button::new("Bold").toggle(true);
    let Some(f) = Fixture::new(&vstack![&b, &toggle]) else { return };
    assert!(f.act("Go", AccessAction::Click));
    assert_eq!(n.get(), 1);
    assert_eq!(f.node("Go").checked, None);
    assert_eq!(f.node("Bold").checked, Some(CheckState::Unchecked));
    f.act("Bold", AccessAction::Click);
    assert_eq!(f.node("Bold").checked, Some(CheckState::Checked));
    b.set_enabled(false);
    assert!(f.node("Go").disabled);
    assert!(!f.act("Go", AccessAction::Click));
    assert_eq!(n.get(), 1);
}

#[test]
fn checks_switches_and_radios() {
    let check = CheckBox::new("Agree").description("To all of it");
    let switch = Switch::new("Wi-Fi");
    let radio = RadioGroup::vertical(["Red", "Green", "Blue"]);
    radio.set_option_enabled(1, false);
    let group = CheckGroup::vertical(["X", "Y"]).select_all("All");
    let Some(f) = Fixture::new(&vstack![&check, &switch, &radio, &group]) else { return };
    f.act("Agree", AccessAction::Click);
    assert!(check.is_checked());
    assert_eq!(f.node("Agree").description.as_deref(), Some("To all of it"));
    f.act("Wi-Fi", AccessAction::Click);
    assert!(switch.is_on());
    assert_eq!(f.node("Wi-Fi").role, AccessRole::Switch);

    f.act("Blue", AccessAction::Click);
    assert_eq!(radio.selected_index(), Some(2));
    let blue = f.node("Blue");
    assert_eq!((blue.checked, blue.position), (Some(CheckState::Checked), Some((2, 3))));
    assert!(f.node("Green").disabled);

    f.act("Y", AccessAction::Click);
    assert_eq!(group.checked_indices(), [1]);
    assert_eq!(f.node("All").checked, Some(CheckState::Indeterminate));
    f.act("All", AccessAction::Click);
    assert_eq!(group.checked_indices(), [0, 1]);
    // The keyboard is on the row last used.
    assert_eq!(f.tree().focus().node.name.as_deref(), Some("All"));
}

#[test]
fn text_fields_tell_their_text_and_take_edits() {
    let field = TextBox::new().placeholder("Your name");
    let area = TextArea::new();
    area.set_text("one\ntwo");
    let Some(f) = Fixture::new(&vstack![&field, &area]) else { return };
    let node = f.first(AccessRole::TextField);
    assert_eq!(node.placeholder.as_deref(), Some("Your name"));
    assert!(f.act_on(AccessRole::TextField, AccessAction::SetText("Ada".into())));
    assert_eq!(field.text(), "Ada");
    f.act_on(AccessRole::TextField, AccessAction::Select { anchor: 0, caret: 2 });
    let text = f.first(AccessRole::TextField).text.unwrap();
    assert_eq!((text.text.as_str(), text.anchor, text.caret), ("Ada", 0, 2));
    f.act_on(AccessRole::TextField, AccessAction::InsertText("I".into()));
    assert_eq!(field.text(), "Ia");

    let text = f.first(AccessRole::TextArea).text.unwrap();
    assert_eq!(text.rows.iter().map(|r| r.0.clone()).collect::<Vec<_>>(), [0..4, 4..7]);
    f.act_on(AccessRole::TextArea, AccessAction::Focus);
    assert_eq!(f.tree().focus().node.role, AccessRole::TextArea);
    area.set_read_only(true);
    assert!(f.first(AccessRole::TextArea).read_only);
    assert!(!f.act_on(AccessRole::TextArea, AccessAction::SetText("x".into())));
    assert_eq!(area.text(), "one\ntwo");
}

/// Lines read from right to left stand at the right of the field.
#[cfg(feature = "shaping")]
#[test]
fn rows_are_where_they_are_drawn_in_both_directions() {
    let area = TextArea::new().width(300.0);
    area.set_text("\u{5e9}\u{5dc}\u{5d5}\u{5dd}\nabc");
    let Some(f) = Fixture::new(&area) else { return };
    let text = f.first(AccessRole::TextArea).text.unwrap();
    let (hebrew, latin) = (text.rows[0].1, text.rows[1].1);
    assert!(latin.x < area.rect().x + 30.0, "{latin:?}");
    assert!(hebrew.x > area.rect().x + 150.0 && hebrew.w > 10.0, "{hebrew:?}");
    assert!(hebrew.x + hebrew.w <= area.rect().x + 300.0, "{hebrew:?}");
}

#[test]
fn long_texts_tell_the_part_around_the_caret() {
    let area = TextArea::new();
    area.set_text(vec!["line"; 5_000].join("\n"));
    let Some(f) = Fixture::new(&area) else { return };
    let text = f.first(AccessRole::TextArea).text.unwrap();
    assert!(text.rows.len() <= 1_000, "{}", text.rows.len());
    assert_eq!(text.rows.last().unwrap().0.end, text.text.len());
}

#[test]
fn passwords_never_get_out() {
    let field = TextBox::new().password(true);
    field.set_text("s3cret");
    let Some(f) = Fixture::new(&field) else { return };
    let look = || {
        let tree = f.tree();
        let node = f.first(AccessRole::PasswordField);
        assert_eq!(node.text.unwrap().text, "••••••");
        assert!(!format!("{tree}{:?}", tree.items()).contains("s3cret"));
    };
    look();
    // Not even while it can be seen.
    field.set_revealed(true);
    look();
    // Positions are in the dots, three bytes each.
    f.act_on(AccessRole::PasswordField, AccessAction::Select { anchor: 3, caret: 6 });
    f.act_on(AccessRole::PasswordField, AccessAction::InsertText("E".into()));
    assert_eq!(field.text(), "sEcret");
}

#[test]
fn numbers_step_and_take_values() {
    let number = NumberBox::new().range(0.0, 10.0).value(5.0).suffix("kg");
    let slider = Slider::new(0.0, 100.0).step(5.0).accessible_name("Volume");
    let range = RangeSlider::new(0.0, 10.0).step(1.0);
    let rating = Rating::new();
    let Some(f) = Fixture::new(&vstack![&number, &slider, &range, &rating]) else { return };
    let spin = f.first(AccessRole::SpinButton);
    assert_eq!(spin.range.map(|r| (r.now, r.min, r.max)), Some((5.0, 0.0, 10.0)));
    assert_eq!(spin.value.as_deref(), Some("5 kg"));
    f.act_on(AccessRole::SpinButton, AccessAction::Increment);
    assert_eq!(number.get(), 6.0);
    f.act_on(AccessRole::SpinButton, AccessAction::SetText("3".into()));
    assert_eq!(number.get(), 3.0);

    f.act("Volume", AccessAction::Increment);
    f.act("Volume", AccessAction::Increment);
    assert_eq!(slider.get(), 10.0);
    f.act("Volume", AccessAction::SetNumber(42.0));
    assert_eq!(slider.get(), 40.0);

    f.act("From", AccessAction::SetNumber(3.0));
    f.act("To", AccessAction::Decrement);
    assert_eq!(range.get(), (3.0, 9.0));
    f.act("To", AccessAction::Focus);
    assert_eq!(f.tree().focus().node.name.as_deref(), Some("To"));

    let stars = f.tree();
    let stars = stars.all(AccessRole::Slider).last().unwrap().id;
    f.tree().perform(stars, &AccessAction::SetNumber(4.0));
    assert_eq!(rating.get(), 4.0);
}

#[test]
fn combo_boxes_open_and_pick() {
    let combo = ComboBox::new((0..100).map(|i| format!("Item {i}"))).placeholder("Pick one");
    let Some(f) = Fixture::new(&combo) else { return };
    let node = f.first(AccessRole::ComboBox);
    assert_eq!((node.expanded, node.value), (Some(false), None));
    f.act_on(AccessRole::ComboBox, AccessAction::Expand);
    let tree = f.tree();
    assert!(combo.is_open());
    let rows = tree.all(AccessRole::ListItem);
    // Only those in view, with how many there are.
    assert!((3..30).contains(&rows.len()), "{tree}");
    assert_eq!(rows[1].node.position, Some((1, 100)));
    assert_eq!(tree.focus().node.role, AccessRole::ListItem);
    f.act("Item 2", AccessAction::Click);
    assert!(!combo.is_open());
    assert_eq!(combo.selected_text().as_deref(), Some("Item 2"));
    f.act_on(AccessRole::ComboBox, AccessAction::SetText("Item 50".into()));
    assert_eq!(f.first(AccessRole::ComboBox).value.as_deref(), Some("Item 50"));
    // Clicking the open field closes it.
    f.act_on(AccessRole::ComboBox, AccessAction::Click);
    f.act_on(AccessRole::ComboBox, AccessAction::Click);
    assert!(!combo.is_open());
}

#[test]
fn autocomplete_lists_what_matches() {
    let auto = AutoComplete::new(["Paris", "Prague", "Rome"]);
    let Some(f) = Fixture::new(&auto) else { return };
    f.act_on(AccessRole::EditableComboBox, AccessAction::Focus);
    assert!(f.act_on(AccessRole::EditableComboBox, AccessAction::InsertText("p".into())));
    f.act_on(AccessRole::EditableComboBox, AccessAction::Expand);
    assert_eq!(f.names(AccessRole::ListItem), ["Paris", "Prague"]);
    f.act("Prague", AccessAction::Click);
    assert_eq!(auto.text(), "Prague");
}

#[test]
fn dates_times_and_colors() {
    let date = DatePicker::new();
    date.set_date(Date::new(2024, 5, 17).unwrap());
    let time = TimePicker::new();
    let color = ColorPicker::new().color(Color::rgb(0x3366CC));
    let Some(f) = Fixture::new(&vstack![&date, &time, &color]) else { return };
    assert!(f.first(AccessRole::DateField).value.is_some());
    f.act_on(AccessRole::DateField, AccessAction::Expand);
    let day = f.node("Friday, 17 May 2024");
    assert_eq!((day.role, day.selected), (AccessRole::Cell, Some(true)));
    assert_eq!(f.first(AccessRole::Table).name.as_deref(), Some("May 2024"));
    f.act("Next", AccessAction::Click);
    f.act("Monday, 3 June 2024", AccessAction::Click);
    assert_eq!(date.date(), Date::new(2024, 6, 3));

    f.act_on(AccessRole::TimeField, AccessAction::SetText("14:30".into()));
    assert_eq!(time.get_time(), Time::parse("14:30"));
    f.act("Minute", AccessAction::SetNumber(45.0));
    assert_eq!(time.get_time(), Time::parse("14:45"));

    f.act_on(AccessRole::ColorField, AccessAction::SetText("#FF0000".into()));
    assert_eq!(color.get(), Color::rgb(0xFF0000));
    f.act_on(AccessRole::ColorField, AccessAction::Expand);
    f.act("Hue", AccessAction::SetNumber(120.0));
    assert_eq!(color.get(), Color::rgb(0x00FF00));
    f.act("Brightness", AccessAction::SetNumber(0.0));
    assert_eq!(color.get(), Color::rgb(0x000000));
}

#[test]
fn a_calendar_alone() {
    let calendar = Calendar::new();
    calendar.show_month(2024, 5);
    let Some(f) = Fixture::new(&calendar) else { return };
    f.act("Friday, 17 May 2024", AccessAction::Click);
    assert_eq!(calendar.selected_date(), Date::new(2024, 5, 17));
    assert_eq!(f.node("Friday, 17 May 2024").selected, Some(true));
    // The title goes to the months.
    let tree = f.tree();
    let title =
        tree.items().iter().find(|i| i.node.role == AccessRole::Button && i.node.name.as_deref() == Some("May 2024"));
    tree.perform(title.unwrap().id, &AccessAction::Click);
    assert!(f.tree().find("August").is_some());
}

#[test]
fn long_lists_tell_the_rows_in_view() {
    let list = ListView::new((0..1_000_000).map(|i| format!("Row {i}"))).height(Sizing::Fixed(200.0));
    let Some(f) = Fixture::new(&list) else { return };
    let tree = f.tree();
    let rows = tree.all(AccessRole::ListItem);
    assert!(rows.len() < 20, "{}", rows.len());
    assert_eq!(rows[3].node.position, Some((3, 1_000_000)));
    let id = rows[3].id;
    f.act("Row 3", AccessAction::Click);
    assert_eq!(list.selected(), [3]);
    assert_eq!(f.tree().get(id).unwrap().node.selected, Some(true));
    assert_eq!(f.tree().focus().id, id);
    // The first one below the view is there to go to.
    let last = f.names(AccessRole::ListItem).pop().unwrap();
    f.act(&last, AccessAction::Focus);
    assert!(f.names(AccessRole::ListItem).pop().unwrap() != last);
    f.act_on(AccessRole::List, AccessAction::Scroll(Axis::Vertical, 100_000.0));
    assert!(f.tree().find("Row 3").is_none());
    list.scroll_to(3);
    assert_eq!(f.tree().find("Row 3").unwrap().id, id);
}

#[test]
fn checkable_lists_and_headers() {
    let list = ListView::new([ListItem::header("Fruit"), ListItem::new("Apple"), ListItem::new("Pear").enabled(false)])
        .checkboxes(true);
    let Some(f) = Fixture::new(&list) else { return };
    assert_eq!(f.node("Fruit").role, AccessRole::Heading);
    assert!(f.node("Pear").disabled);
    f.act("Apple", AccessAction::Click);
    assert!(list.is_checked(1));
    assert_eq!(f.node("Apple").checked, Some(CheckState::Checked));
}

#[test]
fn trees_open_and_select() {
    let tree = TreeView::new();
    let src = tree.add("src");
    let main = tree.add_child(src, "main.rs");
    let Some(f) = Fixture::new(&tree) else { return };
    assert_eq!(f.node("src").expanded, Some(false));
    f.act("src", AccessAction::Expand);
    let node = f.node("main.rs");
    assert_eq!((node.level, node.expanded, node.position), (Some(2), None, Some((1, 2))));
    f.act("main.rs", AccessAction::Click);
    assert_eq!(tree.selected(), Some(main));
    assert_eq!(f.tree().focus().node.name.as_deref(), Some("main.rs"));
    f.act("src", AccessAction::Collapse);
    assert!(f.tree().find("main.rs").is_none());
}

#[test]
fn tables_tell_cells_sorting_and_edits() {
    let table = Table::new(["Name", "Age"]).editable(true).rows([["Ann", "34"], ["Bob", "9"]]);
    let Some(f) = Fixture::new(&table) else { return };
    let node = f.first(AccessRole::Table);
    assert_eq!(node.table_size, Some((3, 2)));
    assert_eq!(f.names(AccessRole::ColumnHeader), ["Name", "Age"]);
    let bob = f.node("Bob");
    assert_eq!((bob.role, bob.cell), (AccessRole::Cell, Some((2, 0))));
    let id = f.tree().find("Bob").unwrap().id;
    f.act("Age", AccessAction::Click);
    assert_eq!(f.node("Age").sort, Some(SortOrder::Ascending));
    // Bob comes first now, and is still himself.
    assert_eq!(f.node("Bob").cell, Some((1, 0)));
    assert_eq!(f.tree().find("Bob").unwrap().id, id);
    f.act("Bob", AccessAction::Click);
    assert_eq!(table.selected_rows(), [1]);
    assert_eq!(f.tree().focus().node.role, AccessRole::Row);
    f.act("34", AccessAction::SetText("35".into()));
    assert_eq!(table.cell(0, 1).as_deref(), Some("35"));
    table.edit_cell(0, 0);
    assert_eq!(f.tree().focus().node.text.as_ref().unwrap().text, "Ann");
}

#[test]
fn table_groups_filters_and_footers() {
    let table = Table::new(["Name", "Team"]).rows([["Ann", "red"], ["Bob", "blue"], ["Cid", "red"]]);
    table.set_filter_row(true);
    table.set_group_by(Some(1));
    table.set_column_aggregate(0, Some(Aggregate::Count));
    let Some(f) = Fixture::new(&table) else { return };
    assert_eq!(f.node("red (2)").expanded, Some(true));
    f.act("red (2)", AccessAction::Collapse);
    assert!(f.tree().find("Ann").is_none());
    assert!(f.tree().find("Totals").is_some());
    f.act("Filter Name", AccessAction::SetText("bo".into()));
    assert_eq!(table.display_order(), [1]);
    f.act("Filter Name", AccessAction::Click);
    assert_eq!(f.tree().focus().node.name.as_deref(), Some("Filter Name"));
}

#[test]
fn table_cells_can_be_the_unit() {
    let table = Table::new(["A", "B"]).selection_unit(SelectionUnit::Cell).rows([["1", "2"], ["3", "4"]]);
    let Some(f) = Fixture::new(&table) else { return };
    f.act("4", AccessAction::Focus);
    assert_eq!(table.current_cell(), Some((1, 1)));
    assert_eq!(f.tree().focus().node.name.as_deref(), Some("4"));
    assert_eq!(f.node("4").selected, Some(true));
}

#[test]
fn tabs_show_one_page() {
    let tabs = TabPanel::new().closable(true);
    tabs.add_tab("General", &Label::new("First page"));
    tabs.add_tab("Network", &Label::new("Second page"));
    let Some(f) = Fixture::new(&tabs) else { return };
    assert!(f.tree().find("Second page").is_none());
    f.act("Network", AccessAction::Click);
    assert_eq!(tabs.selected_index(), Some(1));
    let node = f.node("Network");
    assert_eq!((node.role, node.selected, node.position), (AccessRole::Tab, Some(true), Some((1, 2))));
    assert_eq!(f.first(AccessRole::TabPanel).name.as_deref(), Some("Network"));
    assert!(f.tree().find("First page").is_none() && f.tree().find("Second page").is_some());
    f.act("Close Network", AccessAction::Click);
    assert_eq!(tabs.tab_count(), 1);
}

#[test]
fn accordions_and_expanders_hide_what_is_closed() {
    let accordion = Accordion::new();
    accordion.add_section("One", &Label::new("inside one"));
    accordion.add_section("Two", &Label::new("inside two"));
    let expander = Expander::new("More", &Label::new("the rest"));
    let Some(f) = Fixture::new(&vstack![&accordion, &expander]) else { return };
    let open = f.node("Two").expanded.unwrap();
    f.act("Two", if open { AccessAction::Collapse } else { AccessAction::Expand });
    assert_eq!(f.node("Two").expanded, Some(!open));
    assert_eq!(f.tree().find("inside two").is_some(), !open);

    assert!(f.tree().find("the rest").is_none());
    f.act("More", AccessAction::Expand);
    assert!(expander.is_expanded());
    assert!(f.tree().find("the rest").is_some());
}

#[test]
fn dialogs_hide_what_is_behind_them() {
    let behind = Button::new("Behind");
    let Some(f) = Fixture::new(&behind) else { return };
    let dialog = Dialog::confirm("Quit?", "Unsaved changes will be lost.");
    let answer = Rc::new(Cell::new(None));
    let a = answer.clone();
    dialog.on_result(move |_, result| a.set(result));
    dialog.show(&f.window);
    let tree = f.tree();
    assert!(tree.find("Behind").is_none(), "{tree}");
    let node = f.node("Quit?");
    assert!(node.modal);
    assert_eq!(node.role, AccessRole::AlertDialog);
    assert_eq!(node.description.as_deref(), Some("Unsaved changes will be lost."));
    let ok = f.names(AccessRole::Button);
    f.act(&ok[1], AccessAction::Click);
    assert_eq!(answer.get(), Some(1));
    assert!(f.tree().find("Behind").is_some());
}

#[test]
fn drawers_and_popovers() {
    let button = Button::new("Options");
    let Some(f) = Fixture::new(&button) else { return };
    let popover = Popover::new(&Label::new("Inside")).title("Settings");
    popover.open(&button);
    assert_eq!(f.node("Settings").role, AccessRole::Dialog);
    // It blocks nothing.
    assert!(!f.node("Settings").modal);
    assert!(f.tree().find("Options").is_some() && f.tree().find("Inside").is_some());
    popover.close();
    let drawer = Drawer::new("Cart").content(&Label::new("Empty"));
    drawer.show(&f.window);
    assert!(f.node("Cart").modal);
    assert!(f.tree().find("Options").is_none());
    f.act("Close", AccessAction::Click);
    assert!(!drawer.is_open());
}

#[test]
fn menus_and_menu_bars() {
    let (n, hit) = counter();
    let bar = MenuBar::new().menu(
        "&File",
        Menu::new()
            .item(MenuItem::new("&New").shortcut("Ctrl+N").on_click(hit))
            .separator()
            .item(MenuItem::new("Wrap").checked(true))
            .item(MenuItem::new("Recent").submenu(Menu::new().item(MenuItem::new("a.txt")))),
    );
    let Some(f) = Fixture::new(&bar) else { return };
    assert_eq!(f.node("File").expanded, Some(false));
    f.act("File", AccessAction::Click);
    assert_eq!(f.node("File").expanded, Some(true));
    let new = f.node("New");
    assert_eq!((new.shortcut.as_deref(), new.position), (Some("Ctrl+N"), Some((0, 3))));
    assert_eq!(f.tree().focus().node.name.as_deref(), Some("New"));
    assert_eq!(f.node("Wrap").checked, Some(CheckState::Checked));
    f.act("Recent", AccessAction::Expand);
    assert!(f.tree().find("a.txt").is_some());
    f.act("Recent", AccessAction::Collapse);
    assert!(f.tree().find("a.txt").is_none());
    f.act("New", AccessAction::Click);
    assert_eq!(n.get(), 1);
    assert!(f.tree().find("New").is_none());
}

#[test]
fn context_menus_open_without_a_mouse() {
    let list = ListView::new(["a", "b"]);
    let menu = Menu::new().item(MenuItem::new("Copy"));
    menu.attach(&list);
    let Some(f) = Fixture::new(&list) else { return };
    assert!(f.first(AccessRole::List).has_menu);
    f.act_on(AccessRole::List, AccessAction::ShowMenu);
    assert!(menu.is_open() && f.tree().find("Copy").is_some());
}

#[test]
fn toasts_are_live_and_can_be_used() {
    let Some(f) = Fixture::new(&Label::new("x")) else { return };
    let (n, hit) = counter();
    Toast::new("File deleted").kind(ToastKind::Error).action("Undo", hit).closable(true).show(&f.window);
    let node = f.node("File deleted");
    assert_eq!((node.role, node.live), (AccessRole::Alert, Some(AccessLive::Assertive)));
    f.act("Undo", AccessAction::Click);
    assert_eq!(n.get(), 1);
    assert!(f.tree().find("File deleted").is_none());
    Toast::new("Saved").closable(true).show(&f.window);
    assert_eq!(f.node("Saved").live, Some(AccessLive::Polite));
    f.act("Dismiss", AccessAction::Click);
    assert!(f.tree().find("Saved").is_none());
}

#[test]
fn scrolling_and_dividers() {
    let far = Button::new("Far down");
    let view = ScrollView::new(&vstack![&Label::new("Top"), &Separator::horizontal().margin(2_000.0), &far])
        .height(Sizing::Fixed(200.0));
    let splitter = Splitter::horizontal(&Label::new("left"), &Label::new("right"));
    let Some(f) = Fixture::new(&vstack![&view, &splitter]) else { return };
    assert!(f.first(AccessRole::ScrollArea).scroll_y.is_some_and(|y| y.at == 0.0 && y.max > 1_000.0));
    f.act_on(AccessRole::ScrollArea, AccessAction::Scroll(Axis::Vertical, 50.0));
    assert_eq!(view.offset().y, 50.0);
    f.act("Far down", AccessAction::ScrollIntoView);
    f.tree();
    assert!(view.offset().y > 1_000.0);
    let before = splitter.first_pane_size();
    f.act_on(AccessRole::Splitter, AccessAction::Increment);
    f.tree();
    assert!(splitter.first_pane_size() > before);
}

#[test]
fn pictures_need_a_name() {
    let picture = || Image::from_rgba(2, 2, vec![255; 16]);
    let (n, hit) = counter();
    let clicked = picture().accessible_name("Open the map");
    clicked.on_click(move |_| hit());
    let drawing = Drawing::new(20.0, 20.0, |_, _| {});
    let all = vstack![&picture(), &picture().accessible_name("A cat"), &clicked, &drawing];
    let Some(f) = Fixture::new(&all) else { return };
    assert_eq!(f.names(AccessRole::Image), ["A cat"]);
    f.act("Open the map", AccessAction::Click);
    assert_eq!(n.get(), 1);
    drawing.set_accessible_name("A map");
    assert_eq!(f.names(AccessRole::Image), ["A cat", "A map"]);
}

#[test]
fn charts_are_summed_up() {
    let chart = Chart::new().labels(["Jan", "Feb", "Mar"]).series(Series::line("Sales", vec![3.0, 9.0, 6.0]));
    let pie = PieChart::new().slice("Rent", 3.0).slice("Food", 1.0);
    let radar = RadarChart::new().axes(["Speed", "Power", "Grip"]).series(Series::line("Car", vec![1.0, 2.0, 3.0]));
    let scatter = ScatterChart::new().series(ScatterSeries::new("Cities", vec![(1.0, 2.0), (3.0, 4.0)]));
    let heat = Heatmap::new().values(vec![vec![1.0, 2.0], vec![3.0, 4.0]]);
    let spark = Sparkline::new(vec![1.0, 5.0, 2.0]);
    let all = vstack![&chart, &pie, &radar, &scatter, &heat, &spark];
    let Some(f) = Fixture::new(&all) else { return };
    let about = |name: &str| f.node(name).description.unwrap();
    assert_eq!(about("Line chart"), "3 points, Jan to Mar; Sales: 3 values, 3 to 9, last 6");
    assert_eq!(about("Pie chart"), "Rent 3 (75%); Food 1 (25%)");
    assert!(about("Radar chart").starts_with("Car: Speed 1"), "{}", about("Radar chart"));
    assert_eq!(about("Scatter chart"), "Cities: 2 points, x 1 to 3, y 2 to 4");
    assert_eq!(about("Heatmap"), "Row 1: 2 values, 1 to 2, last 2; Row 2: 2 values, 3 to 4, last 4");
    assert_eq!(about("Sparkline"), "Trend: 3 values, 1 to 5, last 2");
}

#[test]
fn charts_made_of_rows() {
    let picked = Rc::new(RefCell::new(Vec::new()));
    let bars = BarList::new().item("a", 1.0).item("b", 3.0);
    let p = picked.clone();
    bars.on_click(move |_, name, _| p.borrow_mut().push(name.to_string()));
    let funnel = FunnelChart::new().stage("Visits", 100.0).stage("Orders", 5.0);
    let segments = BarSegment::new().segment("Used", 3.0).segment("Free", 1.0);
    let p = picked.clone();
    segments.on_click(move |_, _, name| p.borrow_mut().push(name.to_string()));
    let Some(f) = Fixture::new(&vstack![&bars, &funnel, &segments]) else { return };
    // Largest first, as drawn.
    assert_eq!(f.names(AccessRole::ListItem)[..2], ["b", "a"]);
    assert_eq!(f.node("Orders").value.as_deref(), Some("5  5%"));
    assert_eq!(f.node("Used").value.as_deref(), Some("75%"));
    f.act("a", AccessAction::Click);
    f.act("Free", AccessAction::Click);
    assert_eq!(*picked.borrow(), ["a", "Free"]);
}

#[test]
fn progress_and_meters() {
    let bar = ProgressBar::new().value(0.4);
    let ring = ProgressRing::new();
    ring.set_indeterminate(true);
    let gauge = Gauge::new(0.0, 200.0).value(50.0).label("Speed");
    let loader = Loader::new().label("Fetching");
    let Some(f) = Fixture::new(&vstack![&bar, &ring, &gauge, &loader]) else { return };
    let tree = f.tree();
    let all = tree.all(AccessRole::ProgressBar);
    assert_eq!(all[0].node.range.unwrap().now.round(), 40.0);
    assert_eq!(all[0].node.value.as_deref(), Some("40%"));
    assert!(all[1].node.busy && all[1].node.range.is_none());
    assert_eq!(f.node("Speed").role, AccessRole::Meter);
    assert_eq!(f.node("Speed").range.unwrap().max, 200.0);
    assert!(f.node("Fetching").busy);
}

#[test]
fn texts_links_and_small_things() {
    let (n, hit) = counter();
    let link = Label::link("Docs");
    link.on_click(move |_| hit());
    let avatars = AvatarGroup::new().max(2);
    ["A B", "C D", "E F"].iter().for_each(|name| avatars.add(&Avatar::new(*name)));
    let all = vstack![
        &Label::new("Hello"),
        &link,
        &Kbd::new("Ctrl+S"),
        &Badge::new("New"),
        &Badge::new("rust").removable(true),
        &Badge::new("dark").selectable(true),
        &Avatar::new("Ada Lovelace").status(AvatarStatus::Online),
        &avatars,
        &Stat::new("Revenue", "$12k").delta(-2.5),
        &Separator::horizontal(),
        &Separator::horizontal().label("or"),
        &Skeleton::rect(80.0, 20.0),
        &NavItem::new("Home").selected(true),
        &EmptyState::new("No files").description("Drop some here").action("Upload", |_| {}),
    ];
    let Some(f) = Fixture::new(&all) else { return };
    assert_eq!(f.node("Hello").role, AccessRole::Label);
    f.act("Docs", AccessAction::Click);
    assert_eq!(n.get(), 1);
    assert_eq!(f.node("Docs").description.as_deref(), Some("Visited"));
    assert_eq!(f.node("Ctrl + S").role, AccessRole::Keyboard);
    assert_eq!(f.node("New").role, AccessRole::Label);
    f.act("Remove rust", AccessAction::Click);
    assert!(f.tree().find("rust").is_none());
    f.act("dark", AccessAction::Click);
    assert_eq!(f.node("dark").checked, Some(CheckState::Checked));
    assert_eq!(f.node("Ada Lovelace").description.as_deref(), Some("Online"));
    assert!(f.tree().find("1 more").is_some());
    assert!(f.tree().find("Revenue, $12k, down 2.5%").is_some());
    assert!(f.tree().find("or").is_some());
    assert_eq!(f.node("Home").selected, Some(true));
    assert_eq!(f.node("No files").description.as_deref(), Some("Drop some here"));
    assert_eq!(f.node("Upload").role, AccessRole::Button);
}

#[test]
fn groups_of_buttons_and_cards() {
    let group = ButtonGroup::new(["Day", "Week"]);
    let split = SplitButton::new("Send").menu(Menu::new().item(MenuItem::new("Later")));
    let crumbs = Breadcrumbs::new(&["Home", "Docs", "File"]);
    let card = Card::new().title("Plan");
    card.add(&Label::new("Pro"));
    let boxed = GroupBox::new("Address", &Label::new("Street"));
    let Some(f) = Fixture::new(&vstack![&group, &split, &crumbs, &card, &boxed]) else { return };
    f.act("Week", AccessAction::Click);
    assert_eq!(group.selected_index(), Some(1));
    assert_eq!(f.node("Week").role, AccessRole::RadioButton);
    f.act("More", AccessAction::Expand);
    assert!(f.tree().find("Later").is_some());
    f.act("More", AccessAction::Collapse);
    assert!(f.tree().find("Later").is_none());
    f.act("Docs", AccessAction::Click);
    assert_eq!(crumbs.items(), ["Home", "Docs"]);
    let tree = f.tree();
    for (outer, inner) in [("Plan", "Pro"), ("Address", "Street")] {
        let group = tree.find(outer).unwrap();
        assert_eq!(tree.children(group).next().unwrap().node.name.as_deref(), Some(inner));
    }
}

#[test]
fn alerts_and_code() {
    let alert = Alert::new("Disk full").kind(AlertKind::Error).title("Can't save").closable(true);
    let code = CodeBlock::new("let a = 1;\nlet b = 2;").copy_button(true);
    let Some(f) = Fixture::new(&vstack![&alert, &code]) else { return };
    let node = f.node("Can't save");
    assert_eq!((node.role, node.description.as_deref()), (AccessRole::Alert, Some("Disk full")));
    let tree = f.tree();
    let node = &tree.all(AccessRole::Code)[0].node;
    assert_eq!(node.text.as_ref().unwrap().text, "let a = 1;\nlet b = 2;");
    f.act("Copy", AccessAction::Click);
    assert!(f.tree().find("Copied").is_some());
    f.act("Close", AccessAction::Click);
    assert!(f.tree().find("Can't save").is_none());
}

/// A widget from outside: one that says nothing, and one that does.
#[test]
fn custom_widgets() {
    #[derive(Clone)]
    struct Dial(Rc<(WidgetBase, Cell<f64>, bool)>);
    impl Widget for Dial {
        fn base(&self) -> &WidgetBase {
            &self.0 .0
        }
        fn layout(&self, _: &Text, origin: Point, constraints: Constraints) -> Size {
            let size = constraints.constrain(Size::new(40.0, 40.0));
            self.0 .0.set_rect(Rect::new(origin, size));
            size
        }
        fn paint(&self, _: &mut Canvas, _: &Input) {}
        fn access_node(&self) -> Option<AccessNode> {
            self.0 .2.then(|| AccessNode::new(AccessRole::Slider).range(self.0 .1.get(), 0.0, 10.0).adjustable())
        }
        fn access_action(&self, _: Option<u64>, action: &AccessAction) -> bool {
            let AccessAction::SetNumber(v) = action else { return false };
            self.0 .1.set(*v);
            true
        }
    }
    let dial = |tells| Dial(Rc::new((WidgetBase::default(), Cell::new(2.0), tells)));
    let (quiet, loud) = (dial(false), dial(true).accessible_name("Heat"));
    let Some(f) = Fixture::new(&vstack![&quiet, &loud]) else { return };
    assert_eq!(f.tree().items().len(), 2);
    f.act("Heat", AccessAction::SetNumber(7.0));
    assert_eq!(loud.0 .1.get(), 7.0);
}
