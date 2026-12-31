//! What an app does with a file: widgets by id, handlers, errors, reload.

mod common;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use common::{folder, use_test_font};
use limitless_dsl::{render_png, Arg, Error, Registry, Ui};
use limitless_ui::prelude::*;
use limitless_ui::Offscreen;

/// The message of a wrong file.
fn wrong(source: &str) -> String {
    match Ui::parse(source) {
        Ok(_) => panic!("this is fine: {source}"),
        Err(error) => error.to_string(),
    }
}

/// `ui` in a window that was laid out.
struct Shown {
    window: Window,
    screen: Offscreen,
    now: Instant,
}

impl Shown {
    fn new(ui: &Ui) -> Self {
        use_test_font();
        let window = Window::new("Test").decorations(Decorations::System);
        window.add(&ui.root());
        let mut shown = Shown { window, screen: Offscreen::new(Text::load_default().unwrap()), now: Instant::now() };
        shown.frame();
        shown
    }

    /// Let half a second pass and draw.
    fn frame(&mut self) -> Vec<u32> {
        self.now += Duration::from_millis(500);
        self.screen.advance(self.now);
        self.screen.render(Backend::Cpu, &self.window, 400, 300, 1.0, self.now).unwrap()
    }
}

fn click(ui: &Ui, widget: &dyn Widget) {
    let rect = widget.rect();
    let at = Point::new(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
    let mut actions = Vec::new();
    ui.root().click(at, at, &mut actions);
    actions.into_iter().for_each(|action| action());
}

const FORM: &str = "Stack vertical padding=10 {
    TextBox #name placeholder=\"Your name\"
    CheckBox \"Remember me\" #remember on_change=changed
    Button \"Sign in\" #go variant=Primary on_click=sign_in
}";

#[test]
fn gives_the_real_widgets() {
    let ui = Ui::parse(FORM).unwrap();
    ui.get::<TextBox>("name").unwrap().set_text("Ada");
    assert_eq!(ui.get::<TextBox>("name").unwrap().text(), "Ada");
    assert_eq!(ui.ids(), ["go", "name", "remember"]);

    let error = ui.get::<TextBox>("nam").err().unwrap().to_string();
    assert!(error.contains("nothing has the id `nam`") && error.contains("`name`"), "{error}");
    let error = ui.get::<TextBox>("remember").err().unwrap().to_string();
    assert!(error.contains("`remember` is a CheckBox, not a TextBox") && error.contains("line 3:5"), "{error}");
}

#[test]
fn runs_handlers() {
    let ui = Ui::parse(FORM).unwrap();
    let missing: Vec<_> = ui.missing_handlers().iter().map(|p| (p.line, p.message.clone())).collect();
    assert_eq!(missing.len(), 2);
    assert!(missing[0].0 == 3 && missing[0].1.contains("`changed`"), "{missing:?}");

    let log = Rc::new(RefCell::new(Vec::new()));
    let l = log.clone();
    ui.on("sign_in", move |ui| {
        l.borrow_mut().push(format!("hello {}", ui.get::<TextBox>("name")?.text()));
        // Calls `changed`.
        ui.get::<CheckBox>("remember")?.set_checked(true);
        ui.get::<CheckBox>("nobody")?;
        unreachable!("`?` leaves");
        #[allow(unreachable_code)]
        Ok(())
    });
    let l = log.clone();
    ui.on_event("changed", move |ui, event| {
        assert_eq!(event.id(), Some("remember"));
        assert!(event.widget::<CheckBox>().unwrap().is_checked());
        assert!(event.widget::<Button>().is_none());
        l.borrow_mut().push(format!("checked {:?}", event.bool(0)));
        // Would run this handler inside itself.
        ui.get::<CheckBox>("remember").unwrap().set_checked(false);
    });
    assert!(ui.missing_handlers().is_empty());

    let _shown = Shown::new(&ui);
    ui.get::<TextBox>("name").unwrap().set_text("Ada");
    click(&ui, &ui.get::<Button>("go").unwrap());
    assert_eq!(*log.borrow(), ["hello Ada", "checked Some(true)"]);
}

#[test]
fn a_misspelled_handler_is_explained() {
    let ui = Ui::parse(FORM).unwrap();
    ui.on("sing_in", |_| {});
    let problem = ui.missing_handlers().into_iter().find(|p| p.line == 4).unwrap().to_string();
    assert!(problem.contains("`sign_in`") && problem.contains("`sing_in`"), "{problem}");
}

#[test]
fn the_window_keeps_the_handlers() {
    let clicked = Rc::new(Cell::new(false));
    let ui = Ui::parse(FORM).unwrap();
    let c = clicked.clone();
    ui.on("sign_in", move |_| c.set(true));
    let (root, button) = (ui.root(), ui.get::<Button>("go").unwrap());
    let shown = Shown::new(&ui);
    drop(ui);
    let mut actions = Vec::new();
    let at = Point::new(button.rect().x + 5.0, button.rect().y + 5.0);
    root.click(at, at, &mut actions);
    drop(root);
    actions.into_iter().for_each(|a| a());
    assert!(clicked.get());

    // And nothing keeps itself alive.
    let weak = Rc::downgrade(&clicked);
    drop((clicked, shown, button));
    assert!(weak.upgrade().is_none());
}

#[test]
fn errors_say_where_and_what() {
    let error = wrong("Stack vertical {\n    Buton \"Go\"\n}");
    assert!(error.contains("there is no widget called Buton") && error.contains("line 2:5"), "{error}");
    assert!(error.contains("    Buton \"Go\"") && error.contains("^^^^^") && error.contains("Button"), "{error}");
    for (source, message, help) in [
        ("", "there is no widget in this file", ""),
        ("Label \"a\" Label \"b\"", "one widget at the top", "Stack"),
        ("Stack { }", "which kind of Stack?", "`Stack vertical` or `Stack horizontal`"),
        ("Stack vertical horizontal", "can't be both", ""),
        ("Stack vertical=true", "`vertical` takes no value", "write just `vertical`"),
        ("Button \"a\" varient=Primary", "Button has no property `varient`", "variant"),
        ("Button \"a\" variant=Primry", "expected ButtonVariant", "Primary"),
        ("Button \"a\" variant=\"Primary\"", "expected ButtonVariant", "without quotes"),
        ("Button \"a\" variant", "`variant` needs a value", ""),
        ("Button \"a\" \"b\"", "takes 1 value without a name", "write `Button \"text\"`"),
        ("Button text=\"a\"", "the text of a Button goes without a name", "write `Button \"text\"`"),
        ("Button \"a\" on_click=\"go\"", "expected handler", "`go`"),
        ("Button \"a\" enabled=true enabled=false", "`enabled` is given twice", ""),
        ("Button \"a\" { Label \"b\" }", "Button takes no widgets", ""),
        ("Button \"a\" grow=1", "Button has no property `grow`", "in a Stack"),
        ("Slider 1", "Slider needs its max", "write `Slider <min> <max>`"),
        ("Slider 1 \"b\"", "expected number", ""),
        ("Center", "Center needs 1 widget in it", ""),
        ("Center { Label \"a\" Label \"b\" }", "Center takes only 1 widget", "Stack"),
        ("Splitter horizontal { Label \"a\" }", "needs 2 widgets", ""),
        ("MenuItem \"a\"", "a MenuItem can't stand alone", "it goes in a Menu"),
        ("Stack vertical { MenuItem \"a\" }", "a MenuItem can't be in a Stack", "it goes in a Menu"),
        ("Menu { Button \"a\" }", "a Button can't be in a Menu", "it takes MenuItem"),
        ("Stack vertical { Dialog \"a\" }", "a Dialog can't be in another widget", "top of the file"),
        ("MenuBar { Menu { MenuItem \"a\" } }", "needs `menu`", "`menu=`"),
        ("Button \"a\" context_menu=m", "there is no menu with the id `m`", ""),
        ("Slider 0 1 format=x", "takes a function", "from Rust"),
        ("TreeItem \"a\" children=1", "", "it goes in a TreeView"),
        ("Label \"a\" color=#12", "", ""),
        ("Stack vertical { Label #a Label #a }", "there is already an id `a`", "component"),
        ("Image \"missing.png\"", "can't show this picture", ""),
        ("Calendar selected=\"2026-02-30\"", "there is no such date", ""),
        ("Label \"a\" size=1000000000", "too large", ""),
        ("Table [\"a\"] column_width=[0]", "", ""),
    ] {
        let error = wrong(source);
        assert!(error.contains(message) && error.contains(help), "{source}\n{error}");
    }
}

#[test]
fn reports_every_mistake_at_once() {
    let error = Ui::parse("Stack vertical { Labl Button \"a\" size=Big Slider 0 }").unwrap_err();
    assert_eq!(error.problems.len(), 3, "{error}");
    assert!(error.problems.windows(2).all(|p| p[0].column < p[1].column));
}

#[test]
fn menus_tooltips_and_overlays_work() {
    let ui = Ui::parse(
        "Button \"a\" #button context_menu=more { Tooltip \"hover\" title=\"t\" }
        Menu #more { MenuItem \"One\" #one Separator MenuItem \"Two\" { Menu { MenuItem \"Three\" } } }
        Dialog confirm \"Sure?\" \"Really?\" #sure
        Drawer \"Settings\" #settings on_close=closed { Label \"inside\" #inside }",
    )
    .unwrap();
    ui.get::<Menu>("more").unwrap();
    ui.get::<MenuItem>("one").unwrap();
    let closed = Rc::new(Cell::new(false));
    let c = closed.clone();
    ui.on_event("closed", move |_, event| c.set(event.id() == Some("settings")));
    let mut shown = Shown::new(&ui);
    let before = shown.frame();
    let dialog = ui.get::<Dialog>("sure").unwrap();
    dialog.show(&shown.window);
    shown.frame();
    assert!(shown.frame() != before);
    dialog.close();
    let drawer = ui.get::<Drawer>("settings").unwrap();
    drawer.show(&shown.window);
    shown.frame();
    assert!(ui.get::<Label>("inside").unwrap().rect().w > 0.0);
    drawer.close();
    shown.frame();
    assert!(closed.get());
}

#[test]
fn screen_readers_get_the_names() {
    use_test_font();
    let ui = Ui::parse(
        "Stack vertical {
            Button with_icon=Trash accessible_name=\"Delete\" accessible_description=\"Can't be undone\"
            Slider 0 100 accessible_name=\"Volume\"
        }",
    )
    .unwrap();
    let window = Window::new("Test");
    window.add(&ui.root());
    let tree = AccessTree::of(&window, &Text::load_default().unwrap(), Size::new(300.0, 200.0));
    let button = tree.find("Delete").expect("the button");
    assert_eq!(button.node.role, AccessRole::Button);
    assert_eq!(button.node.description.as_deref(), Some("Can't be undone"));
    assert_eq!(tree.find("Volume").expect("the slider").node.role, AccessRole::Slider);
}

/// Set the time of `path` to one that no earlier write had.
fn write(path: &std::path::Path, source: &str) {
    thread_local!(static WRITES: Cell<u64> = const { Cell::new(0) });
    std::fs::write(path, source).unwrap();
    let n = WRITES.with(|w| w.replace(w.get() + 1));
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_modified(std::time::SystemTime::now() + Duration::from_secs(n)).unwrap();
}

#[test]
fn reloads_when_the_file_changes() {
    let path = folder("reload").join("form.lui");
    write(&path, FORM);
    let ui = Ui::load(&path).unwrap();
    let clicks = Rc::new(Cell::new(0));
    let changes = Rc::new(Cell::new(0));
    let loads = Rc::new(Cell::new(0));
    let (c, n, l) = (clicks.clone(), changes.clone(), loads.clone());
    ui.on("sign_in", move |_| c.set(c.get() + 1));
    ui.on("changed", move |_| n.set(n.get() + 1));
    ui.on_load(move |_| l.set(l.get() + 1));
    let mut shown = Shown::new(&ui);
    ui.watch();
    ui.get::<TextBox>("name").unwrap().set_text("Ada");
    ui.get::<TextBox>("name").unwrap().focus();
    ui.get::<CheckBox>("remember").unwrap().set_checked(true);
    assert_eq!((changes.get(), loads.get()), (1, 1));

    // Nothing changed: the same widgets.
    let button = ui.get::<Button>("go").unwrap();
    shown.frame();
    button.set_text("Mine");
    assert_eq!(ui.get::<Button>("go").unwrap().text(), "Mine");

    // Another order, a new text and a new widget.
    write(
        &path,
        "Stack vertical { Button \"Enter\" #go on_click=sign_in Label \"New\" #new
            CheckBox \"Remember me\" #remember on_change=changed TextBox #name }",
    );
    shown.frame();
    assert_eq!(ui.get::<Button>("go").unwrap().text(), "Enter");
    assert_eq!(ui.get::<TextBox>("name").unwrap().text(), "Ada");
    assert!(ui.get::<TextBox>("name").unwrap().has_focus());
    assert!(ui.get::<CheckBox>("remember").unwrap().is_checked());
    assert_eq!((changes.get(), loads.get()), (1, 2), "keeping the state is no event");
    shown.frame();
    click(&ui, &ui.get::<Button>("go").unwrap());
    assert_eq!(clicks.get(), 1);

    // A mistake leaves everything as it is, and shows.
    let before = shown.frame();
    write(&path, "Stack vertical {\n    Label \"New\" siz=3\n}");
    shown.frame();
    let error = ui.error().expect("an error").to_string();
    assert!(error.contains("form.lui") && error.contains(":2:17"), "{error}");
    assert_eq!(ui.get::<Button>("go").unwrap().text(), "Enter");
    shown.frame();
    assert!(shown.frame() != before, "a toast shows it");

    // The file is gone for a moment while an editor saves it.
    std::fs::remove_file(&path).unwrap();
    shown.frame();
    write(&path, "Stack vertical { TextBox #name text=\"Eve\" CheckBox \"Remember me\" #remember }");
    shown.frame();
    assert!(ui.error().is_none());
    assert_eq!(ui.get::<TextBox>("name").unwrap().text(), "Eve", "the file changed this");
    assert!(ui.get::<Button>("go").is_err());
}

#[test]
fn a_reload_keeps_state_of_every_kind() {
    let source = "Stack vertical {
        TextArea #area
        Switch \"a\" #switch
        Slider 0 10 #slider
        ComboBox [\"a\" \"b\" \"c\"] #combo
        ComboBox [\"a\" \"b\" \"c\"] #multi multi=true
        RadioGroup vertical [\"a\" \"b\"] #radio
        CheckGroup vertical [\"a\" \"b\"] #checks
        ListView [\"a\" \"b\"] #list
        TabPanel #tabs { Label \"1\" tab=\"One\" Label \"2\" tab=\"Two\" }
        Accordion #sections { Label \"1\" section=\"One\" Label \"2\" section=\"Two\" }
        TreeView #tree { TreeItem \"a\" { TreeItem \"b\" } }
        Table [\"x\"] #table rows=[[1] [2]]
        DatePicker #date
        NumberBox #number
        TextBox password=true #secret
    }";
    let ui = Ui::parse(source).unwrap();
    ui.get::<TextArea>("area").unwrap().set_text("a\nb");
    ui.get::<Switch>("switch").unwrap().set_on(true);
    ui.get::<Slider>("slider").unwrap().set_value(7.0);
    ui.get::<ComboBox>("combo").unwrap().set_selected(Some(2));
    ui.get::<ComboBox>("multi").unwrap().set_selected_indices([0, 2]);
    ui.get::<RadioGroup>("radio").unwrap().set_selected(1);
    ui.get::<CheckGroup>("checks").unwrap().set_checked(1, true);
    ui.get::<ListView>("list").unwrap().set_selected([1]);
    ui.get::<TabPanel>("tabs").unwrap().select_index(1);
    let sections = ui.get::<Accordion>("sections").unwrap();
    sections.children().for_each(|c| sections.set_open(c, sections.title(c) == "Two"));
    let tree = ui.get::<TreeView>("tree").unwrap();
    tree.set_expanded(tree.find("a").unwrap(), true);
    ui.get::<Table>("table").unwrap().set_selected_rows([1]);
    ui.get::<DatePicker>("date").unwrap().set_date("2026-02-28".parse().unwrap());
    ui.get::<NumberBox>("number").unwrap().set_value(5.0);
    ui.get::<TextBox>("secret").unwrap().set_text("hunter2");

    ui.replace_source(&source.replace("Slider 0 10", "Slider 0 5")).unwrap();
    assert_eq!(ui.get::<TextArea>("area").unwrap().text(), "a\nb");
    assert!(ui.get::<Switch>("switch").unwrap().is_on());
    assert_eq!(ui.get::<Slider>("slider").unwrap().get(), 5.0, "the most it can be now");
    assert_eq!(ui.get::<ComboBox>("combo").unwrap().selected_index(), Some(2));
    assert_eq!(ui.get::<ComboBox>("multi").unwrap().selected_indices(), [0, 2]);
    assert_eq!(ui.get::<RadioGroup>("radio").unwrap().selected_index(), Some(1));
    assert!(ui.get::<CheckGroup>("checks").unwrap().is_checked(1));
    assert_eq!(ui.get::<ListView>("list").unwrap().selected(), [1]);
    assert_eq!(ui.get::<TabPanel>("tabs").unwrap().selected_index(), Some(1));
    let new = ui.get::<Accordion>("sections").unwrap();
    new.children().for_each(|c| assert_eq!(new.is_open(c), new.title(c) == "Two"));
    let new = ui.get::<TreeView>("tree").unwrap();
    assert!(new.is_expanded(new.find("a").unwrap()));
    assert_eq!(ui.get::<Table>("table").unwrap().selected_rows(), [1]);
    assert_eq!(ui.get::<DatePicker>("date").unwrap().date(), "2026-02-28".parse().ok());
    assert_eq!(ui.get::<NumberBox>("number").unwrap().get(), 5.0);
    assert_eq!(ui.get::<TextBox>("secret").unwrap().text(), "", "passwords are not copied");
}

#[test]
fn apps_add_widgets_and_properties() {
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Mood {
        Happy,
        Sad,
    }
    limitless_dsl::lui_enum!(Mood { Happy, Sad });

    let mut registry = Registry::new();
    registry
        .widget::<Label>("Greeting", "Says hello.")
        .new("name", |(name,): (String,)| Label::new(format!("Hello {name}")))
        .prop("mood", "Happy", "How it is said.", |label, mood: Mood| {
            label.set_text(label.text() + if mood == Mood::Happy { "!" } else { "..." });
            label
        });
    registry.extend::<Button>("Button").on("on_twice", "Passes: twice.", |button, h| {
        button.on_click(move |b| h.run(b, [Arg::from(2.0), Arg::other(Mood::Sad)]));
    });
    let ui = Ui::parse_with(
        registry,
        "Stack vertical { Greeting \"Ada\" mood=Sad #hi bold=true? Button \"a\" on_twice=twice #b }"
            .replace(" bold=true?", "")
            .as_str(),
    )
    .unwrap();
    assert_eq!(ui.get::<Label>("hi").unwrap().text(), "Hello Ada...");
    let got = Rc::new(RefCell::new(None));
    let g = got.clone();
    ui.on_event("twice", move |_, e| *g.borrow_mut() = Some((e.number(0), e.get::<Mood>(1), e.text(0).is_some())));
    let _shown = Shown::new(&ui);
    click(&ui, &ui.get::<Button>("b").unwrap());
    assert_eq!(*got.borrow(), Some((Some(2.0), Some(Mood::Sad), false)));

    assert!(wrong("Greeting \"Ada\"").contains("no widget called Greeting"), "the standard ones are as they were");
}

#[test]
fn components_give_each_use_its_own_ids() {
    let ui = Ui::parse(
        "component Field label { Stack vertical { Label $label  TextBox #box $children } }
        Stack vertical {
            Field \"Name\" #name { Label \"needed\" #hint }
            Field label=\"Mail\" #mail
        }",
    )
    .unwrap();
    assert_eq!(ui.ids(), ["hint", "mail", "mail.box", "name", "name.box"]);
    ui.get::<TextBox>("mail.box").unwrap().set_text("a@b");
    assert_eq!(ui.get::<TextBox>("name.box").unwrap().text(), "");
}

#[test]
fn draws_a_picture() {
    use_test_font();
    let size = |png: &[u8]| {
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let reader = png::Decoder::new(std::io::Cursor::new(png)).read_info().unwrap();
        (reader.info().width, reader.info().height)
    };
    let before = theme::current().background;
    let dark = render_png(FORM, 300, 200, None).unwrap();
    assert_eq!(size(&dark), (300, 200));
    assert_eq!(dark, render_png(FORM, 300, 200, None).unwrap());
    let other = Theme { background: Color::rgb(0xFFFFFF), ..Theme::default() };
    assert!(render_png(FORM, 300, 200, Some(other)).unwrap() != dark);
    assert!(theme::current().background == before, "the theme is put back");

    // What opens over the window is shown too.
    let empty = render_png("Label \"\"", 300, 200, None).unwrap();
    for source in ["Dialog info \"a\" \"b\"", "Drawer \"a\"", "Toast \"a\"", "Menu { MenuItem \"a\" }"] {
        assert!(render_png(source, 300, 200, None).unwrap() != empty, "{source}");
    }

    let error = |r: Result<Vec<u8>, Error>| r.unwrap_err().to_string();
    assert!(error(render_png("Labl", 10, 10, None)).contains("line 1:1"));
    assert!(error(render_png(FORM, 0, 10, None)).contains("1 to 8192"));
    let ui = Ui::parse(FORM).unwrap();
    ui.render_png(20, 20, None).unwrap();
    let _shown = Shown::new(&ui);
    assert!(error(ui.render_png(20, 20, None)).contains("in a window already"));
}

#[test]
fn the_examples_in_the_readme_work() {
    let readme = std::fs::read_to_string(common::repository().join("packages/dsl/README.md")).unwrap();
    let blocks = readme.split("```text\n").skip(1).map(|b| b.split("```").next().unwrap());
    let files: Vec<_> = blocks.filter(|b| b.starts_with("//") || b.starts_with("component ")).collect();
    assert_eq!(files.len(), 2);
    files.iter().for_each(|file| drop(Ui::parse(file).unwrap()));
}

/// Files with something missing, doubled or swapped: an error or a picture,
/// but no panic.
#[test]
fn survives_broken_files() {
    use_test_font();
    let source = include_str!("../examples/login.lui");
    let words: Vec<&str> = source.split_inclusive(char::is_whitespace).collect();
    let mut seed = 1u64;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n
    };
    let (mut fine, mut broken) = (0, 0);
    for _ in 0..1000 {
        let mut words = words.clone();
        for _ in 0..=next(2) {
            let (a, b) = (next(words.len()), next(words.len()));
            match next(3) {
                0 => drop(words.remove(a)),
                1 => words.insert(a, words[b]),
                _ => words.swap(a, b),
            }
        }
        match render_png(&words.concat(), 200, 150, None) {
            Ok(_) => fine += 1,
            Err(error) => {
                broken += 1;
                assert!(error.problems.iter().all(|p| p.line > 0 && !p.message.is_empty()), "{error}");
            }
        }
    }
    assert!(fine > 100 && broken > 100, "{fine} fine, {broken} broken");
}
