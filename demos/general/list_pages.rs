//! The examples under "Lists" and "Trees" in the menu.

use limitless_ui::prelude::*;

use super::Variant;

pub const LIST_PAGES: &[Variant] = &[
    ("Basic", lists_basic),
    ("Rich items", list_rich),
    ("Sections", list_sections),
    ("Checkboxes", list_checkboxes),
    ("Filter", list_filter),
    ("Reorder & rename", list_reorder),
    ("Context menu", list_context_menu),
];

pub const TREE_PAGES: &[Variant] = &[
    ("File tree", tree_files),
    ("Checkboxes", tree_checkboxes),
    ("Lazy loading", tree_lazy),
    ("Filter", tree_filter),
    ("Drag & drop", tree_drag),
];

// ---------------------------------------------------------------- Lists

fn lists_basic(panel: &Panel) -> &'static str {
    let row = Stack::horizontal();
    let items = (1..=1000).map(|i| format!("Item {i}"));
    row.add(
        &ListView::new(items)
            .selection_mode(SelectionMode::Multiple)
            .width(Sizing::Fixed(160.0))
            .height(Sizing::Fixed(240.0)),
    );
    let tree = TreeView::new().width(Sizing::Fixed(180.0)).height(Sizing::Fixed(240.0));
    tree.add(
        TreeItem::new("src")
            .expanded(true)
            .child(TreeItem::new("ui").children(["widget.rs", "theme.rs"]))
            .child("lib.rs"),
    );
    row.add(&tree);
    panel.add_at(&row, 16.0, 16.0);

    r#"// Ctrl+click toggles, Shift+click selects a range, Ctrl+A selects all.
// Type a few letters to jump to the next item starting with them.
let row = Stack::horizontal();
let items = (1..=1000).map(|i| format!("Item {i}"));
row.add(&ListView::new(items).selection_mode(SelectionMode::Multiple).width(Sizing::Fixed(160.0)).height(Sizing::Fixed(240.0)));
let tree = TreeView::new().width(Sizing::Fixed(180.0)).height(Sizing::Fixed(240.0));
tree.add(TreeItem::new("src").expanded(true).child(TreeItem::new("ui").children(["widget.rs", "theme.rs"])).child("lib.rs"));
row.add(&tree);
panel.add_at(&row, 16.0, 16.0);"#
}

fn list_rich(panel: &Panel) -> &'static str {
    let col = Stack::vertical();
    let status = Label::new("Double-click or press Enter to open");
    let list = ListView::new([
        ListItem::new("Inbox").icon(Icon::Bell).detail("3 unread messages").trailing("12:04"),
        ListItem::new("Calendar").icon(Icon::Calendar).detail("Stand-up in 20 minutes").trailing("09:40"),
        ListItem::new("Photos").icon(Icon::Image).detail("128 new since Monday").trailing("Yesterday"),
        ListItem::new("Reports").icon(Icon::Chart).detail("Q3 revenue summary").trailing("Mon"),
        ListItem::new("Archive").icon(Icon::Layers).detail("Read only").enabled(false),
    ])
    .width(Sizing::Fixed(340.0))
    .height(Sizing::Fixed(260.0));
    let s = status.clone();
    list.on_activate(move |list, i| s.set_text(format!("Opened {}", list.items()[i])));
    col.add(&list);
    col.add(&status);
    panel.add_at(&col, 16.0, 16.0);

    r#"// An icon, a second line and trailing text. Any detail line makes every
// row two lines tall. Disabled items can't be selected.
let list = ListView::new([
    ListItem::new("Inbox").icon(Icon::Bell).detail("3 unread messages").trailing("12:04"),
    ListItem::new("Calendar").icon(Icon::Calendar).detail("Stand-up in 20 minutes").trailing("09:40"),
    ListItem::new("Photos").icon(Icon::Image).detail("128 new since Monday").trailing("Yesterday"),
    ListItem::new("Reports").icon(Icon::Chart).detail("Q3 revenue summary").trailing("Mon"),
    ListItem::new("Archive").icon(Icon::Layers).detail("Read only").enabled(false),
])
.width(Sizing::Fixed(340.0))
.height(Sizing::Fixed(260.0));
let s = status.clone();
list.on_activate(move |list, i| s.set_text(format!("Opened {}", list.items()[i])));
col.add(&list);
col.add(&status);
panel.add_at(&col, 16.0, 16.0);"#
}

fn list_sections(panel: &Panel) -> &'static str {
    let list = ListView::new([
        ListItem::header("Fruit"),
        ListItem::new("Apple").trailing("52 kcal"),
        ListItem::new("Banana").trailing("89 kcal"),
        ListItem::new("Cherry").trailing("50 kcal"),
        ListItem::new("Durian").trailing("147 kcal").enabled(false),
        ListItem::header("Vegetables"),
        ListItem::new("Broccoli").trailing("34 kcal"),
        ListItem::new("Carrot").trailing("41 kcal"),
        ListItem::new("Spinach").trailing("23 kcal"),
        ListItem::header("Grains"),
        ListItem::new("Oats").trailing("389 kcal"),
        ListItem::new("Rice").trailing("130 kcal"),
    ])
    .selection_mode(SelectionMode::Multiple)
    .striped(true)
    .width(Sizing::Fixed(260.0))
    .height(Sizing::Fixed(300.0));
    panel.add_at(&list, 16.0, 16.0);

    r#"// Headers can't be selected; the arrow keys and Ctrl+A skip them, and
// disabled items. Type "c" to jump to Cherry, again for Carrot.
let list = ListView::new([
    ListItem::header("Fruit"),
    ListItem::new("Apple").trailing("52 kcal"),
    ListItem::new("Banana").trailing("89 kcal"),
    ListItem::new("Cherry").trailing("50 kcal"),
    ListItem::new("Durian").trailing("147 kcal").enabled(false),
    ListItem::header("Vegetables"),
    ListItem::new("Broccoli").trailing("34 kcal"),
    ListItem::new("Carrot").trailing("41 kcal"),
    ListItem::new("Spinach").trailing("23 kcal"),
    ListItem::header("Grains"),
    ListItem::new("Oats").trailing("389 kcal"),
    ListItem::new("Rice").trailing("130 kcal"),
])
.selection_mode(SelectionMode::Multiple)
.striped(true)
.width(Sizing::Fixed(260.0))
.height(Sizing::Fixed(300.0));
panel.add_at(&list, 16.0, 16.0);"#
}

fn list_checkboxes(panel: &Panel) -> &'static str {
    let col = Stack::vertical();
    let summary = Label::new("2 of 6 done");
    let list = ListView::new([
        ListItem::new("Write the README").checked(true),
        ListItem::new("Add unit tests").checked(true),
        ListItem::new("Fix the scrollbar drag"),
        ListItem::new("Profile the renderer"),
        ListItem::new("Ship 0.1"),
        ListItem::new("Celebrate"),
    ])
    .checkboxes(true)
    .selection_mode(SelectionMode::Multiple)
    .width(Sizing::Fixed(280.0))
    .height(Sizing::Fixed(220.0));
    let s = summary.clone();
    list.on_check(move |list, _, _| s.set_text(format!("{} of {} done", list.checked().len(), list.len())));
    let buttons = Stack::horizontal();
    let all = Button::new("Check all");
    let none = Button::new("Clear");
    let (l, s) = (list.clone(), summary.clone());
    all.on_click(move |_| {
        l.set_all_checked(true);
        s.set_text(format!("{} of {} done", l.checked().len(), l.len()));
    });
    let (l, s) = (list.clone(), summary.clone());
    none.on_click(move |_| {
        l.set_all_checked(false);
        s.set_text(format!("{} of {} done", l.checked().len(), l.len()));
    });
    buttons.add(&all);
    buttons.add(&none);
    col.add(&list);
    col.add(&summary);
    col.add(&buttons);
    panel.add_at(&col, 16.0, 16.0);

    r#"// Click a box, or select rows and press Space to flip them all.
let list = ListView::new([
    ListItem::new("Write the README").checked(true),
    ListItem::new("Add unit tests").checked(true),
    ListItem::new("Fix the scrollbar drag"),
    ListItem::new("Profile the renderer"),
    ListItem::new("Ship 0.1"),
    ListItem::new("Celebrate"),
])
.checkboxes(true)
.selection_mode(SelectionMode::Multiple)
.width(Sizing::Fixed(280.0))
.height(Sizing::Fixed(220.0));
let s = summary.clone();
list.on_check(move |list, _, _| s.set_text(format!("{} of {} done", list.checked().len(), list.len())));
let (l, s) = (list.clone(), summary.clone());
all.on_click(move |_| {
    l.set_all_checked(true);
    s.set_text(format!("{} of {} done", l.checked().len(), l.len()));
});
// ... "Clear" does the same with false."#
}

const COUNTRIES: [(&str, &str); 16] = [
    ("Argentina", "Buenos Aires"),
    ("Australia", "Canberra"),
    ("Brazil", "Brasília"),
    ("Canada", "Ottawa"),
    ("Egypt", "Cairo"),
    ("France", "Paris"),
    ("Germany", "Berlin"),
    ("India", "New Delhi"),
    ("Japan", "Tokyo"),
    ("Kenya", "Nairobi"),
    ("Mexico", "Mexico City"),
    ("Norway", "Oslo"),
    ("Peru", "Lima"),
    ("Serbia", "Belgrade"),
    ("Spain", "Madrid"),
    ("Vietnam", "Hanoi"),
];

fn list_filter(panel: &Panel) -> &'static str {
    let col = Stack::vertical();
    let search = TextBox::new().placeholder("Search countries or capitals").width(300.0);
    let list = ListView::new(COUNTRIES.iter().map(|(country, capital)| ListItem::new(*country).detail(*capital)))
        .empty_text("No matches")
        .width(Sizing::Fixed(300.0))
        .height(Sizing::Fixed(280.0));
    let l = list.clone();
    search.on_change(move |search| l.set_filter(search.text()));
    col.add(&search);
    col.add(&list);
    panel.add_at(&col, 16.0, 16.0);

    r#"// Matches in the text or the detail line are highlighted; the
// selection stays on items that are still shown.
let search = TextBox::new().placeholder("Search countries or capitals").width(300.0);
let list = ListView::new(COUNTRIES.iter().map(|(country, capital)| ListItem::new(*country).detail(*capital)))
    .empty_text("No matches")
    .width(Sizing::Fixed(300.0))
    .height(Sizing::Fixed(280.0));
let l = list.clone();
search.on_change(move |search| l.set_filter(search.text()));
col.add(&search);
col.add(&list);
panel.add_at(&col, 16.0, 16.0);"#
}

fn list_reorder(panel: &Panel) -> &'static str {
    let col = Stack::vertical();
    let status = Label::new("Drag a row, or Alt+Up/Down");
    let list = ListView::new(["Design", "Prototype", "Build", "Test", "Release", "Retrospective"])
        .reorderable(true)
        .editable(true)
        .width(Sizing::Fixed(260.0))
        .height(Sizing::Fixed(220.0));
    let s = status.clone();
    list.on_reorder(move |_, from, to| s.set_text(format!("Moved from {} to {}", from + 1, to + 1)));
    let s = status.clone();
    list.on_rename(move |_, _, name| {
        let ok = name.len() <= 20;
        s.set_text(if ok { format!("Renamed to {name}") } else { "Too long, kept the old name".to_string() });
        ok
    });
    col.add(&list);
    col.add(&status);
    panel.add_at(&col, 16.0, 16.0);

    r#"// Drag rows (or Alt+Up/Down) to reorder. Click the selected row again
// to rename it: Enter keeps the name, Escape cancels.
let list = ListView::new(["Design", "Prototype", "Build", "Test", "Release", "Retrospective"])
    .reorderable(true)
    .editable(true)
    .width(Sizing::Fixed(260.0))
    .height(Sizing::Fixed(220.0));
let s = status.clone();
list.on_reorder(move |_, from, to| s.set_text(format!("Moved from {} to {}", from + 1, to + 1)));
let s = status.clone();
list.on_rename(move |_, _, name| {
    let ok = name.len() <= 20;
    s.set_text(if ok { format!("Renamed to {name}") } else { "Too long, kept the old name".to_string() });
    ok
});"#
}

fn list_context_menu(panel: &Panel) -> &'static str {
    let list = ListView::new(["notes.txt", "budget.xlsx", "photo.png", "song.mp3"])
        .selection_mode(SelectionMode::Multiple)
        .empty_text("Nothing left")
        .width(Sizing::Fixed(240.0))
        .height(Sizing::Fixed(200.0));
    let (rename, duplicate, delete) = (list.clone(), list.clone(), list.clone());
    let menu = Menu::new()
        .item(MenuItem::new("Rename").on_click(move || {
            if let Some(i) = rename.current() {
                rename.rename(i);
            }
        }))
        .item(MenuItem::new("Duplicate").icon(Icon::Copy).on_click(move || {
            for i in duplicate.selected().into_iter().rev() {
                let copy = format!("{} (copy)", duplicate.items()[i]);
                duplicate.insert(i + 1, copy);
            }
        }))
        .separator()
        .item(MenuItem::new("Delete").icon(Icon::Close).on_click(move || {
            for i in delete.selected().into_iter().rev() {
                delete.remove(i);
            }
        }));
    let list = list.context_menu(&menu);
    panel.add_at(&list, 16.0, 16.0);

    r#"// Right-click selects the row under the pointer (keeping a multiple
// selection it is part of), then opens the menu.
let list = ListView::new(["notes.txt", "budget.xlsx", "photo.png", "song.mp3"])
    .selection_mode(SelectionMode::Multiple)
    .empty_text("Nothing left")
    .width(Sizing::Fixed(240.0))
    .height(Sizing::Fixed(200.0));
let (rename, duplicate, delete) = (list.clone(), list.clone(), list.clone());
let menu = Menu::new()
    .item(MenuItem::new("Rename").on_click(move || {
        if let Some(i) = rename.current() {
            rename.rename(i);
        }
    }))
    .item(MenuItem::new("Duplicate").icon(Icon::Copy).on_click(move || {
        for i in duplicate.selected().into_iter().rev() {
            let copy = format!("{} (copy)", duplicate.items()[i]);
            duplicate.insert(i + 1, copy);
        }
    }))
    .separator()
    .item(MenuItem::new("Delete").icon(Icon::Close).on_click(move || {
        for i in delete.selected().into_iter().rev() {
            delete.remove(i);
        }
    }));
let list = list.context_menu(&menu);
panel.add_at(&list, 16.0, 16.0);
// Or, for full control: list.on_context_menu(|list, item, window, at| ...)"#
}

// ---------------------------------------------------------------- Trees

/// A folder item: a folder icon that opens.
fn folder(name: &str) -> TreeItem {
    TreeItem::new(name).icon(Icon::Folder).open_icon(Icon::Folder)
}

fn file(name: &str) -> TreeItem {
    TreeItem::new(name).icon(Icon::File)
}

fn tree_files(panel: &Panel) -> &'static str {
    let row = Stack::horizontal();
    let tree = TreeView::new().guides(true).width(Sizing::Fixed(300.0)).height(Sizing::Fixed(320.0));
    tree.add(
        folder("limitless-ui")
            .expanded(true)
            .child(
                folder("src")
                    .expanded(true)
                    .child(
                        folder("ui")
                            .expanded(true)
                            .child(folder("widgets").children([
                                file("listview.rs"),
                                file("treeview.rs"),
                                file("rows.rs"),
                            ]))
                            .children([file("widget.rs"), file("theme.rs")]),
                    )
                    .child(file("lib.rs").trailing("2 KB")),
            )
            .child(folder("demos").child(file("main.rs")))
            .child(file("Cargo.toml").trailing("1 KB"))
            .child(file("README.md").trailing("9 KB")),
    );
    let buttons = Stack::vertical();
    let (expand, collapse, depth) = (Button::new("Expand all"), Button::new("Collapse all"), Button::new("Top level"));
    let t = tree.clone();
    expand.on_click(move |_| t.expand_all());
    let t = tree.clone();
    collapse.on_click(move |_| t.collapse_all());
    let t = tree.clone();
    depth.on_click(move |_| t.expand_to_depth(1));
    buttons.add(&expand);
    buttons.add(&collapse);
    buttons.add(&depth);
    row.add(&tree);
    row.add(&buttons);
    panel.add_at(&row, 16.0, 16.0);

    r#"// Icons per node, guide lines, trailing text. Press * to open
// everything under the selected node.
fn folder(name: &str) -> TreeItem {
    TreeItem::new(name).icon(Icon::Folder).open_icon(Icon::Folder)
}
fn file(name: &str) -> TreeItem {
    TreeItem::new(name).icon(Icon::File)
}

let tree = TreeView::new().guides(true).width(Sizing::Fixed(300.0)).height(Sizing::Fixed(320.0));
tree.add(
    folder("limitless-ui")
        .expanded(true)
        .child(
            folder("src")
                .expanded(true)
                .child(
                    folder("ui")
                        .expanded(true)
                        .child(folder("widgets").children([file("listview.rs"), file("treeview.rs"), file("rows.rs")]))
                        .children([file("widget.rs"), file("theme.rs")]),
                )
                .child(file("lib.rs").trailing("2 KB")),
        )
        .child(folder("demos").child(file("main.rs")))
        .child(file("Cargo.toml").trailing("1 KB"))
        .child(file("README.md").trailing("9 KB")),
);
let t = tree.clone();
expand.on_click(move |_| t.expand_all());
let t = tree.clone();
collapse.on_click(move |_| t.collapse_all());
let t = tree.clone();
depth.on_click(move |_| t.expand_to_depth(1));"#
}

fn tree_checkboxes(panel: &Panel) -> &'static str {
    let col = Stack::vertical();
    let summary = Label::new("");
    let tree = TreeView::new().checkboxes(true).guides(true).width(Sizing::Fixed(300.0)).height(Sizing::Fixed(300.0));
    tree.add(
        TreeItem::new("Toppings")
            .expanded(true)
            .child(TreeItem::new("Cheese").expanded(true).children([
                TreeItem::new("Mozzarella").checked(true),
                TreeItem::new("Parmesan"),
                TreeItem::new("Gorgonzola"),
            ]))
            .child(TreeItem::new("Vegetables").expanded(true).checked(true).children([
                "Mushrooms",
                "Peppers",
                "Olives",
            ]))
            .child(TreeItem::new("Meat").children(["Ham", "Salami"])),
    );
    let show = |tree: &TreeView, summary: &Label| {
        let picks: Vec<String> = tree.checked_leaves().iter().map(|&id| tree.text(id)).collect();
        summary.set_text(format!("Picked: {}", picks.join(", ")));
    };
    show(&tree, &summary);
    let s = summary.clone();
    tree.on_check(move |tree, _, _| show(tree, &s));
    col.add(&tree);
    col.add(&summary);
    panel.add_at(&col, 16.0, 16.0);

    r#"// Checking a node checks everything under it; a parent with only some
// children checked shows a dash (CheckState::Indeterminate).
let tree = TreeView::new().checkboxes(true).guides(true).width(Sizing::Fixed(300.0)).height(Sizing::Fixed(300.0));
tree.add(
    TreeItem::new("Toppings")
        .expanded(true)
        .child(TreeItem::new("Cheese").expanded(true).children([
            TreeItem::new("Mozzarella").checked(true),
            TreeItem::new("Parmesan"),
            TreeItem::new("Gorgonzola"),
        ]))
        .child(TreeItem::new("Vegetables").expanded(true).checked(true).children(["Mushrooms", "Peppers", "Olives"]))
        .child(TreeItem::new("Meat").children(["Ham", "Salami"])),
);
let show = |tree: &TreeView, summary: &Label| {
    let picks: Vec<String> = tree.checked_leaves().iter().map(|&id| tree.text(id)).collect();
    summary.set_text(format!("Picked: {}", picks.join(", ")));
};
show(&tree, &summary);
let s = summary.clone();
tree.on_check(move |tree, _, _| show(tree, &s));"#
}

fn tree_lazy(panel: &Panel) -> &'static str {
    let col = Stack::vertical();
    let status = Label::new("Open a node to load its children");
    let tree = TreeView::new().guides(true).width(Sizing::Fixed(300.0)).height(Sizing::Fixed(300.0));
    let s = status.clone();
    tree.on_load(move |tree, id| {
        // Fetch the children here (from disk, a server...). This one makes
        // up three, each of which can be opened again.
        let depth = tree.depth(id) + 1;
        for i in 1..=3 {
            tree.add_child(id, TreeItem::new(format!("Level {depth}, item {i}")).icon(Icon::Folder).lazy(true));
        }
        s.set_text(format!("Loaded the children of \"{}\"", tree.text(id)));
    });
    tree.add(TreeItem::new("Server").icon(Icon::Layers).lazy(true));
    col.add(&tree);
    col.add(&status);
    panel.add_at(&col, 16.0, 16.0);

    r#"// A lazy node shows a chevron; on_load adds its children the first
// time it opens.
let tree = TreeView::new().guides(true).width(Sizing::Fixed(300.0)).height(Sizing::Fixed(300.0));
let s = status.clone();
tree.on_load(move |tree, id| {
    let depth = tree.depth(id) + 1;
    for i in 1..=3 {
        tree.add_child(id, TreeItem::new(format!("Level {depth}, item {i}")).icon(Icon::Folder).lazy(true));
    }
    s.set_text(format!("Loaded the children of \"{}\"", tree.text(id)));
});
tree.add(TreeItem::new("Server").icon(Icon::Layers).lazy(true));"#
}

fn tree_filter(panel: &Panel) -> &'static str {
    let col = Stack::vertical();
    let search = TextBox::new().placeholder("Filter").width(300.0);
    let tree = TreeView::new().empty_text("No matches").width(Sizing::Fixed(300.0)).height(Sizing::Fixed(300.0));
    tree.add(TreeItem::new("Europe").children([
        TreeItem::new("Serbia").children(["Belgrade", "Novi Sad", "Niš"]),
        TreeItem::new("France").children(["Paris", "Lyon", "Marseille"]),
        TreeItem::new("Spain").children(["Madrid", "Barcelona", "Valencia"]),
    ]));
    tree.add(TreeItem::new("Asia").children([
        TreeItem::new("Japan").children(["Tokyo", "Osaka", "Kyoto"]),
        TreeItem::new("India").children(["New Delhi", "Mumbai", "Bangalore"]),
    ]));
    let t = tree.clone();
    search.on_change(move |search| t.set_filter(search.text()));
    col.add(&search);
    col.add(&tree);
    panel.add_at(&col, 16.0, 16.0);

    r#"// Matches show with every node above them, even closed ones; clear the
// filter to get the tree back as it was. Try "an" or "lyon".
let search = TextBox::new().placeholder("Filter").width(300.0);
let tree = TreeView::new().empty_text("No matches").width(Sizing::Fixed(300.0)).height(Sizing::Fixed(300.0));
tree.add(TreeItem::new("Europe").children([
    TreeItem::new("Serbia").children(["Belgrade", "Novi Sad", "Niš"]),
    TreeItem::new("France").children(["Paris", "Lyon", "Marseille"]),
    TreeItem::new("Spain").children(["Madrid", "Barcelona", "Valencia"]),
]));
tree.add(TreeItem::new("Asia").children([
    TreeItem::new("Japan").children(["Tokyo", "Osaka", "Kyoto"]),
    TreeItem::new("India").children(["New Delhi", "Mumbai", "Bangalore"]),
]));
let t = tree.clone();
search.on_change(move |search| t.set_filter(search.text()));"#
}

fn tree_drag(panel: &Panel) -> &'static str {
    let col = Stack::vertical();
    let status = Label::new("Drag nodes; drop on a folder to move it inside");
    let tree = TreeView::new()
        .draggable(true)
        .editable(true)
        .guides(true)
        .width(Sizing::Fixed(300.0))
        .height(Sizing::Fixed(300.0));
    tree.add(folder("Projects").expanded(true).children([
        folder("Website").expanded(true).children([file("index.html"), file("style.css")]),
        folder("App").children([file("main.rs"), file("Cargo.toml")]),
        file("ideas.md"),
    ]));
    tree.add(folder("Archive"));
    // Only folders take children.
    tree.can_drop(|tree, _, target, place| place != DropPosition::Inside || tree.text(target).find('.').is_none());
    let s = status.clone();
    tree.on_drop(move |tree, id, target, place| {
        s.set_text(format!("Moved {} {:?} {}", tree.text(id), place, tree.text(target)));
    });
    let (rename, new_folder, delete) = (tree.clone(), tree.clone(), tree.clone());
    let menu = Menu::new()
        .item(MenuItem::new("Rename").on_click(move || {
            if let Some(id) = rename.selected() {
                rename.rename(id);
            }
        }))
        .item(MenuItem::new("New folder").icon(Icon::Plus).on_click(move || {
            let parent = new_folder.selected().filter(|&id| new_folder.text(id).find('.').is_none());
            let id = match parent {
                Some(p) => new_folder.add_child(p, folder("New folder")),
                None => new_folder.add(folder("New folder")),
            };
            new_folder.select(id);
            new_folder.rename(id);
        }))
        .separator()
        .item(MenuItem::new("Delete").icon(Icon::Close).on_click(move || {
            if let Some(id) = delete.selected() {
                delete.remove(id);
            }
        }));
    let tree = tree.context_menu(&menu);
    col.add(&tree);
    col.add(&status);
    panel.add_at(&col, 16.0, 16.0);

    r#"// Drop on the top or bottom edge of a row to go before or after it, on
// the middle to go inside. can_drop decides what's allowed. Click the
// selected node again (or right-click > Rename) to rename it.
let tree = TreeView::new()
    .draggable(true)
    .editable(true)
    .guides(true)
    .width(Sizing::Fixed(300.0))
    .height(Sizing::Fixed(300.0));
tree.add(folder("Projects").expanded(true).children([
    folder("Website").expanded(true).children([file("index.html"), file("style.css")]),
    folder("App").children([file("main.rs"), file("Cargo.toml")]),
    file("ideas.md"),
]));
tree.add(folder("Archive"));
// Only folders take children.
tree.can_drop(|tree, _, target, place| place != DropPosition::Inside || tree.text(target).find('.').is_none());
let s = status.clone();
tree.on_drop(move |tree, id, target, place| {
    s.set_text(format!("Moved {} {:?} {}", tree.text(id), place, tree.text(target)));
});
let (rename, new_folder, delete) = (tree.clone(), tree.clone(), tree.clone());
let menu = Menu::new()
    .item(MenuItem::new("Rename").on_click(move || {
        if let Some(id) = rename.selected() {
            rename.rename(id);
        }
    }))
    .item(MenuItem::new("New folder").icon(Icon::Plus).on_click(move || {
        let parent = new_folder.selected().filter(|&id| new_folder.text(id).find('.').is_none());
        let id = match parent {
            Some(p) => new_folder.add_child(p, folder("New folder")),
            None => new_folder.add(folder("New folder")),
        };
        new_folder.select(id);
        new_folder.rename(id);
    }))
    .separator()
    .item(MenuItem::new("Delete").icon(Icon::Close).on_click(move || {
        if let Some(id) = delete.selected() {
            delete.remove(id);
        }
    }));
let tree = tree.context_menu(&menu);"#
}
