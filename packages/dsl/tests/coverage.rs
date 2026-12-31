//! Everything a file can use works, and everything limitless-ui has can be
//! used in a file or is known not to be.

mod common;

use std::collections::BTreeSet;
use std::panic::{catch_unwind, AssertUnwindSafe};

use common::{all_uses, file, made, repository, use_test_font};
use limitless_dsl::{render_png, schema, Role, Type, Ui};

/// What the prelude has from `ui::widgets` that a file can't use, and why.
const NOT_COVERED: &[(&str, &str)] = &[
    ("Drawing", "is a function that draws"),
    ("CellStyle", "is what the function of `cell_style` returns"),
    ("TableSource", "gives a table rows from Rust"),
    ("Candle", "is written as [open, high, low, close]"),
    ("NavColors", "is written as a list of colors"),
    ("Date", "is written as a text"),
    ("Time", "is written as a text"),
    ("ParseDateError", "is an error"),
    ("ChartHit", "comes with an event"),
    ("ScatterHit", "comes with an event"),
    ("DropPosition", "comes with an event"),
    ("SplitPane", "is for methods of Splitter"),
    ("TreeId", "is for methods of TreeView"),
    ("SwitchSide", "is written as an icon or a text"),
    ("CalendarView", "is for methods of Calendar"),
    ("TableLayout", "is for methods of Table"),
    ("CheckState", "is covered by `with_state`"),
];

fn read(path: &str) -> String {
    let path = repository().join(path);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn every_widget_of_the_prelude_is_covered() {
    let schema = schema();
    let enums = schema.enums();
    let lib = read("src/lib.rs");
    let mut names = BTreeSet::new();
    for part in lib.split("pub use crate::ui::widgets::").skip(1) {
        let list = part.split(';').next().unwrap();
        names.extend(list.split(|c: char| !c.is_alphanumeric()).filter(|n| !n.is_empty()).map(str::to_string));
    }
    assert!(names.len() > 100, "only found {names:?}");
    let covered = |name: &str| schema.widget(name).is_some() || enums.contains_key(name);
    let missing: Vec<_> =
        names.iter().filter(|n| !covered(n) && !NOT_COVERED.iter().any(|(known, _)| known == n)).collect();
    assert!(missing.is_empty(), "register these in src/widgets/, or say in NOT_COVERED why not: {missing:?}");
    let stale: Vec<_> = NOT_COVERED.iter().filter(|(n, _)| !names.contains(*n)).collect();
    assert!(stale.is_empty(), "no longer in the prelude: {stale:?}");
}

/// The names of the builder methods and events in the source of `widget`.
fn methods(source: &str, widget: &str) -> Vec<String> {
    let mut found = Vec::new();
    for part in source.split(&format!("\nimpl {widget} {{\n")).skip(1) {
        let block = part.split("\n}\n").next().unwrap();
        for (i, _) in block.match_indices("\n    pub fn ").chain(block.starts_with("    pub fn ").then_some((0, ""))) {
            let hidden = block[..i].ends_with("#[doc(hidden)]");
            let signature = block[i..].trim_start().trim_start_matches("pub fn ").split('{').next().unwrap();
            let name = signature.split(['(', '<']).next().unwrap();
            let args = signature.split_once('(').unwrap().1.trim_start();
            let builds = (args.starts_with("self") || args.starts_with("mut self")) && signature.contains("-> Self");
            let event = name.starts_with("on_") && args.starts_with("&self");
            if (builds || event) && !hidden {
                found.push(name.to_string());
            }
        }
    }
    found
}

#[test]
fn every_builder_method_is_covered() {
    let schema = schema();
    let mut sources = String::new();
    for entry in std::fs::read_dir(repository().join("src/ui/widgets")).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            sources += &std::fs::read_to_string(path).unwrap();
        }
    }
    let mut missing = Vec::new();
    let mut count = 0;
    for widget in &schema.widgets {
        for method in methods(&sources, widget.name) {
            count += 1;
            let known = widget.properties.iter().map(|p| p.name).chain(widget.rust_only.iter().map(|(n, _)| *n));
            if !known.chain(widget.constructors.iter().map(|c| c.name)).any(|name| name == method) {
                missing.push(format!("{}::{method}", widget.name));
            }
        }
    }
    assert!(count > 500, "only found {count} methods");
    assert!(missing.is_empty(), "register these in src/widgets/, or say with `rust_only` why not: {missing:#?}");
}

#[test]
fn every_icon_is_covered() {
    let source = read("src/ui/icons.rs");
    let variants = source.split("pub enum Icon {").nth(1).unwrap().split("\n}").next().unwrap();
    let schema = schema();
    let known = schema.enums()["Icon"];
    let is_name = |line: &&str| line.starts_with(char::is_uppercase);
    let missing: Vec<_> = variants
        .lines()
        .map(|l| l.trim().trim_end_matches(','))
        .filter(is_name)
        .filter(|name| !known.contains(name))
        .collect();
    assert!(missing.is_empty(), "add these to `Icon` in src/value.rs: {missing:?}");
}

#[test]
fn everything_is_documented_and_unambiguous() {
    let schema = schema();
    for widget in &schema.widgets {
        assert!(!widget.doc.is_empty() && !widget.constructors.is_empty(), "{}", widget.name);
        let mut names = BTreeSet::new();
        let constructors = widget.constructors.iter().map(|c| c.name);
        let properties = widget.properties.iter().map(|p| p.name);
        let rust_only = widget.rust_only.iter().map(|(name, _)| *name);
        for name in constructors.chain(properties).chain(rust_only) {
            assert!(names.insert(name), "{} has two things called {name}", widget.name);
        }
        for property in widget.properties.iter().chain(&widget.child_properties) {
            let (name, doc) = (property.name, property.doc);
            assert!(doc.ends_with('.') || doc.ends_with(')'), "{} {name}: {doc:?}", widget.name);
            assert!(!doc.contains("::"), "Rust in the documentation of {} {name}: {doc:?}", widget.name);
        }
    }
    // A property for the parent must not be taken by a widget in it.
    for parent in &schema.widgets {
        for property in &parent.child_properties {
            for widget in &schema.widgets {
                let clash = widget.properties.iter().any(|p| p.name == property.name);
                assert!(!clash, "{} and what is in {} both have `{}`", widget.name, parent.name, property.name);
            }
            assert!(!schema.common.iter().any(|p| p.name == property.name), "{}", property.name);
        }
    }
}

/// Every way to make every widget and every property, with usual and odd
/// values: each builds and draws.
#[test]
fn everything_builds_and_draws() {
    use_test_font();
    let schema = schema();
    let uses = all_uses(&schema);
    assert!(uses.len() > 2000, "only {} uses", uses.len());
    let mut wrong = Vec::new();
    for (what, source) in uses {
        match catch_unwind(AssertUnwindSafe(|| render_png(&source, 240, 160, None))) {
            Ok(Ok(_)) => {}
            Ok(Err(error)) if ["is too large", "is more than"].iter().any(|m| error.to_string().contains(m)) => {}
            Ok(Err(error)) => wrong.push(format!("{what}\n{error}")),
            Err(_) => wrong.push(format!("{what} panics\n{source}")),
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// Leaving a property out draws the same as writing its default.
#[test]
fn defaults_are_what_the_schema_says() {
    use_test_font();
    let schema = schema();
    let mut wrong = Vec::new();
    let mut checked = 0;
    for widget in &schema.widgets {
        // The others may differ: a `Dialog confirm` has two buttons.
        for how in &widget.constructors[..1] {
            let without = file(&schema, widget, &made(&schema, widget, how, ""));
            let without = render_png(&without, 400, 300, None).unwrap();
            for property in &widget.properties {
                let with = made(&schema, widget, how, &format!("{}={}", property.name, property.default));
                let source = file(&schema, widget, &with);
                let is_value = !property.default.is_empty() && property.ty != Type::Nothing;
                // The picture of a Loader is another one each time.
                if !is_value || widget.name == "Loader" || Ui::parse(&source).is_err() {
                    if property.ty == Type::Bool && property.default.is_empty() {
                        wrong.push(format!("{} {} has no default", widget.name, property.name));
                    }
                    continue;
                }
                checked += 1;
                if render_png(&source, 400, 300, None).unwrap() != without {
                    wrong.push(format!("{} {}: {}={}", widget.name, how.name, property.name, property.default));
                }
            }
        }
    }
    assert!(checked > 200, "only {checked} checked");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn the_json_says_the_same() {
    let schema = schema();
    let json = schema.to_json();
    let (mut depth, mut in_text, mut escaped) = (0, false, false);
    for c in json.chars() {
        match c {
            _ if escaped => escaped = false,
            '\\' if in_text => escaped = true,
            '"' => in_text = !in_text,
            '{' | '[' if !in_text => depth += 1,
            '}' | ']' if !in_text => depth -= 1,
            c => assert!(c >= ' ', "a bare control character"),
        }
        assert!(depth >= 0);
    }
    assert!(depth == 0 && !in_text);
    assert!(!json.contains(",]") && !json.contains(",}") && !json.contains("]["), "a comma is wrong");
    for widget in schema.widgets.iter().filter(|w| w.role == Role::Widget) {
        assert!(json.contains(&format!("{{\"name\":\"{}\",\"doc\":", widget.name)));
    }
    assert!(json.contains("\"name\":\"variant\",\"type\":\"ButtonVariant\""));
    assert!(json.contains("\"ButtonVariant\":[\""));
}
