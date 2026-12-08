use std::cell::RefCell;
use std::rc::Rc;

use limitless_ui::prelude::*;

/// A page of the power window samples: its menu title, icon, and a
/// function that builds it.
pub type Page = (&'static str, Icon, fn() -> Box<dyn Widget>);

pub const DASHBOARD: Page = ("Dashboard", Icon::Star, dashboard_page);
pub const FILES: Page = ("Files", Icon::List, files_page);
/// Just the file tree: Files as a narrow tool panel.
pub const FILE_TREE: Page = ("Files", Icon::List, file_tree_page);
pub const SETTINGS: Page = ("Settings", Icon::Toggle, settings_page);
pub const ANALYTICS: Page = ("Analytics", Icon::Chart, analytics_page);
pub const SCHEDULE: Page = ("Schedule", Icon::Calendar, schedule_page);
pub const TERMINAL: Page = ("Terminal", Icon::Code, terminal_page);
pub const PROBLEMS: Page = ("Problems", Icon::Warning, problems_page);

/// A button for `page` to add as a tool (`add_left_tool` and friends).
pub fn tool_button((name, icon, _): Page) -> Button {
    Button::new(name).with_icon(icon)
}

/// The pages a power window sample shows, in the part of the window the
/// menus leave. Menu buttons from `button` switch between them; the one
/// showing stays on.
#[derive(Clone)]
pub struct Workspace {
    title: Label,
    host: DockPanel,
    buttons: Rc<RefCell<Vec<Button>>>,
}

impl Workspace {
    /// Adds itself to `window`, filling what the menus leave.
    pub fn new(window: &PowerWindow) -> Self {
        let area = DockPanel::new();
        let title = Label::new("");
        let host = DockPanel::new().padding(0.0);
        area.add_docked(&title, Dock::Top);
        area.add(&host);
        window.add(&area);
        Workspace { title, host, buttons: Default::default() }
    }

    /// A menu button that shows `page`.
    pub fn button(&self, (name, icon, build): Page) -> Button {
        let button = Button::new(name).with_icon(icon).toggle(true);
        let workspace = self.clone();
        button.on_click(move |b| workspace.show(b, name, build));
        self.buttons.borrow_mut().push(button.clone());
        button
    }

    fn show(&self, button: &Button, name: &str, build: fn() -> Box<dyn Widget>) {
        for other in self.buttons.borrow().iter() {
            other.set_on(false);
        }
        button.set_on(true);
        self.title.set_text(name);
        self.host.clear();
        self.host.add(build().as_ref());
    }

    /// Show `page`, as if its button was clicked.
    pub fn open(&self, (name, _, build): Page) {
        let button = self.buttons.borrow().iter().find(|b| b.text() == name).cloned();
        if let Some(button) = button {
            self.show(&button, name, build);
        }
    }
}

fn dashboard_page() -> Box<dyn Widget> {
    let page = DockPanel::new().padding(0.0);
    page.add_docked(
        &Alert::new("All 206 tests passed in 0.27s.")
            .kind(AlertKind::Success)
            .title("Build #412"),
        Dock::Top,
    );
    let stats = Flow::new();
    for (name, value, kind) in [
        ("Open issues", 12, BadgeKind::Warning),
        ("Pull requests", 3, BadgeKind::Accent),
        ("Failing checks", 0, BadgeKind::Success),
    ] {
        let label = Button::new(name);
        Badge::count(value).kind(kind).attach(&label);
        stats.add(&label);
    }
    page.add_docked(&stats, Dock::Top);
    page.add(
        &Chart::new()
            .width(Sizing::Fill)
            .height(Sizing::Fill)
            .labels(["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"])
            .series(Series::area("Commits", [34.0, 41.0, 38.0, 52.0, 61.0, 58.0, 70.0, 66.0, 74.0, 81.0, 77.0, 90.0]))
            .series(Series::line("Releases", [2.0, 3.0, 2.0, 4.0, 5.0, 4.0, 6.0, 5.0, 6.0, 7.0, 6.0, 8.0])),
    );
    Box::new(page)
}

fn file_tree() -> TreeView {
    let tree = TreeView::new().width(Sizing::Fill).height(Sizing::Fill);
    tree.add(
        TreeItem::new("limitless-ui")
            .expanded(true)
            .child(
                TreeItem::new("src").expanded(true).child(
                    TreeItem::new("ui").children(["window.rs", "theme.rs", "power_window.rs"]),
                ).child("lib.rs"),
            )
            .child(TreeItem::new("demos").child("general"))
            .children(["Cargo.toml", "README.md"]),
    );
    tree
}

fn file_tree_page() -> Box<dyn Widget> {
    Box::new(file_tree())
}

fn files_page() -> Box<dyn Widget> {
    let page = DockPanel::new().padding(0.0);
    let tree = file_tree();
    page.add_docked(&tree, Dock::Left);
    page.set_size(&tree, 220.0);
    page.add(
        &Table::new(["Name", "Kind", "Size", "Modified"])
            .rows([
                ["window.rs", "Rust", "27 KB", "Today"],
                ["theme.rs", "Rust", "8 KB", "Today"],
                ["power_window.rs", "Rust", "9 KB", "Today"],
                ["accordion.rs", "Rust", "48 KB", "Today"],
                ["Cargo.toml", "TOML", "1 KB", "Last week"],
                ["README.md", "Markdown", "6 KB", "Last week"],
            ])
            .column_width(0, 160.0)
            .width(Sizing::Fill)
            .height(Sizing::Fill),
    );
    Box::new(page)
}

fn settings_page() -> Box<dyn Widget> {
    let list = Stack::vertical();
    list.add(&Label::new("Editor"));
    list.add(&ComboBox::new(["Spaces: 4", "Spaces: 2", "Tabs"]).selected(0));
    list.add(&Switch::new("Format on save").on(true));
    list.add(&Switch::new("Show minimap"));
    let size = Label::new("Font size: 14");
    let slider = Slider::new(10.0, 24.0).step(1.0).value(14.0);
    let s = size.clone();
    slider.on_change(move |_, v| s.set_text(format!("Font size: {v}")));
    list.add(&size);
    list.add(&slider);
    list.add(&Separator::horizontal());
    list.add(&Label::new("Updates"));
    list.add(&RadioGroup::vertical(["Stable", "Beta", "Nightly"]).selected(0));
    list.add(&CheckBox::new("Send anonymous usage reports"));
    Box::new(ScrollView::new(&list))
}

fn analytics_page() -> Box<dyn Widget> {
    Box::new(
        Chart::new()
            .width(Sizing::Fill)
            .height(Sizing::Fill)
            .labels(["Q1", "Q2", "Q3", "Q4"])
            .series(Series::bars("2025", [120.0, 135.0, 128.0, 160.0]))
            .series(Series::bars("2026", [140.0, 150.0, 171.0, 185.0])),
    )
}

fn schedule_page() -> Box<dyn Widget> {
    let list = Stack::vertical();
    let picked = Label::new("Pick a day to see its meetings.");
    let calendar = Calendar::new().selected(Date::today());
    let p = picked.clone();
    calendar.on_change(move |_, date| {
        let meetings = ["Stand-up 9:30", "Design review 14:00", "Release sync 16:00"];
        let n = date.day() as usize % 4;
        let text = if n == 0 { "Nothing planned".to_string() } else { meetings[..n.min(3)].join(", ") };
        p.set_text(format!("{date}: {text}"));
    });
    list.add(&calendar);
    list.add(&picked);
    Box::new(list)
}

fn terminal_page() -> Box<dyn Widget> {
    let log = TextArea::new();
    log.set_text(
        "$ cargo test --workspace\n   Compiling limitless-ui v0.1.0\n    Finished test profile in 4.21s\n     Running unittests src/lib.rs\n\ntest result: ok. 206 passed; 0 failed\n\n$ ",
    );
    Box::new(log)
}

fn problems_page() -> Box<dyn Widget> {
    Box::new(
        ListView::new([
            "warning: unused variable `size` (src/ui/scale.rs:41)",
            "warning: field `peak` is never read (src/platform/runtime.rs:58)",
            "note: consider using `is_none_or` (src/ui/widgets/accordion.rs:1012)",
        ])
        .width(Sizing::Fill)
        .height(Sizing::Fill),
    )
}
