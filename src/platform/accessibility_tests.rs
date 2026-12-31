use accesskit::{Action, TreeId};
use accesskit_consumer::{common_filter, FilterResult, NodeRef, Tree, TreeChangeHandler};

use super::*;
use crate::base::geometry::Size;
use crate::prelude::*;
use crate::ui::widgets::*;

/// What a platform adapter has, kept up to date the way `Access` does.
struct Tool {
    window: Window,
    text: Text,
    sent: HashMap<u64, Node>,
    theirs: Tree,
}

struct Quiet;

impl TreeChangeHandler for Quiet {
    fn node_added(&mut self, _: &NodeRef) {}
    fn node_updated(&mut self, _: &NodeRef, _: &NodeRef) {}
    fn focus_moved(&mut self, _: Option<&NodeRef>, _: Option<&NodeRef>) {}
    fn node_removed(&mut self, _: &NodeRef) {}
}

impl Tool {
    fn new(widgets: &[&dyn Widget]) -> Option<Self> {
        let text = Text::load_default().ok()?;
        let window = Window::new("Test");
        let stack = Stack::vertical();
        widgets.iter().for_each(|w| stack.add(*w));
        window.add(&stack);
        let tree = AccessTree::of(&window, &text, Size::new(800.0, 2_000.0));
        let sent = to_nodes(&tree, 2.0);
        // Panics on anything it would refuse.
        let theirs = Tree::new(to_update(&tree, &sent, &HashMap::new(), true), true);
        Some(Tool { window, text, sent, theirs })
    }

    /// Build again. Returns how many nodes had to be sent.
    fn update(&mut self) -> usize {
        let tree = AccessTree::of(&self.window, &self.text, Size::new(800.0, 2_000.0));
        let nodes = to_nodes(&tree, 2.0);
        let update = to_update(&tree, &nodes, &self.sent, false);
        let n = update.nodes.len();
        self.theirs.update_and_process_changes(update, &mut Quiet);
        self.sent = nodes;
        n
    }

    /// Ask for `action` on `target` as a platform adapter would.
    fn ask(&mut self, target: u64, action: Action, data: Option<ActionData>) {
        let tree = AccessTree::of(&self.window, &self.text, Size::new(800.0, 2_000.0));
        let request = ActionRequest { action, target_tree: TreeId::ROOT, target_node: NodeId(target), data };
        to_request(&tree, request).expect("nothing to do").perform();
        self.update();
    }

    fn id(&self, role: Role) -> u64 {
        *self.sent.iter().find(|(_, node)| node.role() == role).unwrap_or_else(|| panic!("no {role:?}")).0
    }

    /// What they make of the first `role`.
    fn with<R>(&self, role: Role, f: impl FnOnce(NodeRef) -> R) -> R {
        fn find<'a>(node: NodeRef<'a>, role: Role) -> Option<NodeRef<'a>> {
            if node.role() == role && common_filter(&node) == FilterResult::Include {
                return Some(node);
            }
            let children: Vec<_> = node.children().collect();
            children.into_iter().find_map(|child| find(child, role))
        }
        f(find(self.theirs.state().root(), role).unwrap_or_else(|| panic!("no {role:?}")))
    }
}

#[test]
fn only_changes_are_sent() {
    let (a, b) = (Button::new("A"), CheckBox::new("B"));
    let Some(mut tool) = Tool::new(&[&a, &b]) else { return };
    assert_eq!(tool.update(), 0);
    b.set_checked(true);
    assert_eq!(tool.update(), 1);
    assert_eq!(tool.with(Role::CheckBox, |n| n.toggled()), Some(Toggled::True));
    // Gone: only what held it is sent.
    a.set_visible(false);
    b.set_checked(false);
    tool.update();
    assert!(!tool.sent.values().any(|n| n.role() == Role::Button));
}

#[test]
fn text_is_told_by_letter_word_and_row() {
    let field = TextBox::new();
    field.set_text("h\u{e9}llo big world");
    let Some(mut tool) = Tool::new(&[&field]) else { return };
    field.set_selection(3..7);
    tool.update();
    tool.with(Role::TextInput, |node| {
        assert!(node.supports_text_ranges());
        assert_eq!(node.value().as_deref(), Some("h\u{e9}llo big world"));
        assert_eq!(node.text_selection().unwrap().text(), "llo ");
        let mut word = node.document_range().start().to_degenerate_range();
        word.set_end(word.start().forward_to_word_start());
        assert_eq!(word.text(), "h\u{e9}llo ");
    });
}

#[test]
fn long_and_many_lines() {
    let area = TextArea::new();
    let long = "x".repeat(700);
    area.set_text(format!("{long}\n\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467} e\u{301}\n"));
    let Some(mut tool) = Tool::new(&[&area]) else { return };
    let whole = area.text();
    assert_eq!(tool.with(Role::MultilineTextInput, |node| node.document_range().text()), whole);
    // From the start of the second line over the family: one letter.
    let id = tool.id(Role::MultilineTextInput);
    let row = tool.with(Role::MultilineTextInput, |node| node.data().children()[3]);
    let at = |character_index| TextPosition { node: row, character_index };
    let selection = TextSelection { anchor: at(0), focus: at(1) };
    tool.ask(id, Action::SetTextSelection, Some(ActionData::SetTextSelection(selection)));
    assert_eq!(area.selected_text(), "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}");
    // The empty last line can be stood on.
    area.set_selection(whole.len()..whole.len());
    tool.update();
    let last = tool.with(Role::MultilineTextInput, |node| *node.data().children().last().unwrap());
    let focus = tool.with(Role::MultilineTextInput, |node| node.data().text_selection().unwrap().focus);
    assert_eq!(focus, TextPosition { node: last, character_index: 0 });
}

#[test]
fn passwords_stay_here() {
    let field = TextBox::new().password(true);
    field.set_text("s3cret");
    field.set_revealed(true);
    let Some(mut tool) = Tool::new(&[&field]) else { return };
    assert!(!format!("{:?}", tool.sent).contains("s3cret"));
    assert_eq!(tool.with(Role::PasswordInput, |n| n.value()).as_deref(), Some("\u{2022}".repeat(6).as_str()));
    let id = tool.id(Role::PasswordInput);
    tool.ask(id, Action::SetValue, Some(ActionData::Value("other one".into())));
    assert_eq!(field.text(), "other one");
    assert!(!format!("{:?}", tool.sent).contains("other"));
}

#[test]
fn numbers_lists_and_labels() {
    let slider = Slider::new(0.0, 10.0).step(1.0).accessible_name("Size");
    let list = ListView::new((0..1_000).map(|i| format!("Row {i}"))).height(Sizing::Fixed(200.0));
    let label = Label::new("Hello");
    let Some(mut tool) = Tool::new(&[&slider, &list, &label]) else { return };
    let id = tool.id(Role::Slider);
    tool.ask(id, Action::SetValue, Some(ActionData::NumericValue(4.0)));
    assert_eq!(slider.get(), 4.0);
    assert_eq!(tool.with(Role::Slider, |n| (n.label(), n.numeric_value())), (Some("Size".into()), Some(4.0)));
    assert_eq!(tool.with(Role::ListBox, |n| n.size_of_set()), Some(1_000));
    let option = tool.with(Role::ListBoxOption, |n| (n.position_in_set(), n.is_selected()));
    assert_eq!(option, (Some(0), Some(false)));
    assert_eq!(tool.with(Role::Label, |n| n.value()).as_deref(), Some("Hello"));
    let id = tool.id(Role::ListBox);
    tool.ask(id, Action::ScrollDown, None);
    assert!(tool.with(Role::ListBox, |n| n.data().scroll_y()).unwrap() > 100.0);
}

#[test]
fn a_bit_of_everything_is_accepted() {
    let table =
        Table::new(["Name", "Age"]).editable(true).height(Sizing::Fixed(200.0)).rows([["Ann", "34"], ["Bob", "9"]]);
    table.set_filter_row(true);
    let tree = TreeView::new().height(Sizing::Fixed(100.0));
    let src = tree.add("src");
    tree.add_child(src, "main.rs");
    tree.expand_all();
    let combo = ComboBox::new(["One", "Two"]);
    let menus = MenuBar::new().menu("File", Menu::new().item(MenuItem::new("New")));
    let date = DatePicker::new();
    let code = CodeBlock::new("a\nb");
    let number = NumberBox::new();
    let color = ColorPicker::new();
    let time = TimePicker::new();
    let all: [&dyn Widget; 9] = [&table, &tree, &combo, &menus, &date, &code, &number, &color, &time];
    let Some(mut tool) = Tool::new(&all) else { return };
    // Whole again when a tool comes back.
    assert_eq!(tool.with(Role::TreeItem, |n| n.data().level()), Some(0));
    for (role, action) in [
        (Role::ComboBox, Action::Expand),
        (Role::ComboBox, Action::Collapse),
        (Role::DateInput, Action::Expand),
        (Role::DateInput, Action::Collapse),
        (Role::ColorWell, Action::Expand),
        (Role::ColorWell, Action::Collapse),
        (Role::MenuItem, Action::Click),
    ] {
        let id = tool.id(role);
        tool.ask(id, action, None);
    }
    table.edit_cell(1, 0);
    tool.update();
    Dialog::confirm("Sure?", "Really?").show(&tool.window);
    tool.update();
    assert!(tool.with(Role::AlertDialog, |n| n.is_modal()));
}
