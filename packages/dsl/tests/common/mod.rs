//! Writes files that use one thing of the schema at a time.
// Not every test file uses all of it.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use limitless_dsl::{ChildRule, ConstructorInfo, Role, Schema, Type, WidgetInfo};

/// The root of the repository. At run time, as CI runs the tests elsewhere
/// than it built them.
pub fn repository() -> PathBuf {
    let package = std::env::var("CARGO_MANIFEST_DIR").expect("run by cargo");
    Path::new(&package).join("../..")
}

/// Draw with the font of the repository.
pub fn use_test_font() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| std::env::set_var("LIMITLESS_UI_FONT", repository().join("tests/fonts/DejaVuSans.ttf")));
}

/// A folder of its own for the test called `name`.
pub fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("limitless-dsl-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// The path of a picture.
pub fn picture() -> &'static str {
    static PATH: OnceLock<String> = OnceLock::new();
    PATH.get_or_init(|| {
        let path = folder("picture").join("picture.ppm");
        std::fs::write(&path, [b"P6 2 2 255\n".as_slice(), &[200; 12]].concat()).unwrap();
        path.display().to_string()
    })
}

/// Values of this type: a usual one first, then odd ones.
pub fn samples(ty: &Type) -> Vec<String> {
    let texts = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    match ty {
        Type::Nothing => Vec::new(),
        Type::Bool => texts(&["true", "false"]),
        Type::Number => texts(&["1", "0", "-1", "0.3", "1000000"]),
        Type::Integer => texts(&["1", "0", "100", "255"]),
        Type::Text => texts(&["\"text\"", "\"\"", "\"%Q\\n\\t\u{00e9}\u{05d0}\u{1f600}\""]),
        Type::Color => texts(&["#FF8800", "#12345678"]),
        Type::Date => texts(&["\"2026-02-28\"", "\"0001-01-01\"", "\"9999-12-31\""]),
        Type::Time => texts(&["\"14:30\"", "\"00:00\"", "\"23:59:59\""]),
        Type::Seconds => texts(&["1", "0", "1000000"]),
        Type::File => vec![format!("{:?}", picture())],
        Type::Handler => texts(&["handler"]),
        Type::Menu => texts(&["menu"]),
        Type::Enum { values, .. } => values.iter().flat_map(|v| calls(v)).collect(),
        Type::List(ty) => {
            let items = samples(ty);
            vec![format!("[{0}, {0}]", items[0]), "[]".into(), format!("[{}]", items.join(" "))]
        }
        Type::Tuple(types) => {
            let items: Vec<_> = types.iter().map(samples).collect();
            // Each value in turn, beside the usual ones of the others.
            let mut lists = Vec::new();
            for (at, values) in items.iter().enumerate() {
                for value in values {
                    let list: Vec<&str> = items
                        .iter()
                        .enumerate()
                        .map(|(i, s)| if i == at { value } else { &s[0] })
                        .map(|s| s.as_str())
                        .collect();
                    lists.push(format!("[{}]", list.join(", ")));
                }
            }
            lists
        }
        Type::Optional(ty) => [samples(ty), texts(&["None"])].concat(),
        Type::OneOf(types) => types.iter().flat_map(samples).collect(),
        other => panic!("no samples for {other}"),
    }
}

/// `Fixed(number)` with numbers.
fn calls(value: &str) -> Vec<String> {
    let Some((name, args)) = value.split_once('(') else { return vec![value.to_string()] };
    let arg = |s: &str| args.trim_end_matches(')').split(", ").map(|_| s.to_string()).collect::<Vec<_>>().join(", ");
    match args.trim_end_matches(')') {
        "number" | "whole number" => ["1", "0", "7", "1000000"].iter().map(|n| format!("{name}({n})")).collect(),
        "Weekday" => vec![format!("{name}(Sunday)")],
        "text, whole number" => vec![format!("{name}(\"$\", 2)")],
        "number, color" => vec![format!("{name}(2)"), format!("{name}(0, #FF0000)")],
        "number, number, number, color" => vec![format!("{name}(1, 2, 8, #00000080)")],
        "number, number, number, number, color" => {
            vec![format!("{name}(4, 1, 0, 1)"), format!("{name}(0, 0, 0, 3, #FF0000)")]
        }
        "color" => vec![format!("{name}(#FF0000)")],
        "color, color" => vec![format!("{name}(#FF0000, #00FF00)")],
        "text, text" | "text, .." => vec![format!("{name}(\"a\", \"b\")")],
        "list of text" => vec![format!("{name}([\"a\", \"b\"])")],
        "text" => vec![format!("{name}({})", arg("\"1\""))],
        _ => vec![format!("{name}({})", arg("1"))],
    }
}

/// `widget` made in this way, with `rest` after its values.
pub fn made(schema: &Schema, widget: &WidgetInfo, how: &ConstructorInfo, rest: &str) -> String {
    let mut words = vec![widget.name.to_string(), how.name.to_string()];
    words.extend(how.values.iter().map(|v| samples(&v.ty)[0].clone()));
    words.push(rest.to_string());
    if !rest.contains('{') {
        if how.children > 0 {
            words.push(format!("{{ {} }}", "Label \"inside\" ".repeat(how.children)));
        } else if let Some(child) = child(schema, widget, "") {
            words.push(format!("{{ {child} }}"));
        }
    }
    words.join(" ")
}

/// Something that can stand in `widget`, with `rest` after its values.
pub fn child(schema: &Schema, widget: &WidgetInfo, rest: &str) -> Option<String> {
    let required: Vec<String> = widget
        .child_properties
        .iter()
        .filter(|p| p.default == "required" && !rest.starts_with(p.name))
        .map(|p| format!("{}={}", p.name, samples(&p.ty)[0]))
        .collect();
    let rest = format!("{rest} {}", required.join(" "));
    match &widget.children {
        ChildRule::Nothing => None,
        ChildRule::Parts(names) => {
            // A menu in an item in a menu in an item...
            let part = schema.widget(names[0]).unwrap();
            let how = &part.constructors[0];
            let values: Vec<_> = how.values.iter().map(|v| samples(&v.ty)[0].clone()).collect();
            Some(format!("{} {} {} {rest}", part.name, how.name, values.join(" ")))
        }
        _ => Some(format!("Label \"inside\" {rest}")),
    }
}

/// A whole file with `use_of`, which uses `widget`, and the menu that a
/// property may ask for.
pub fn file(schema: &Schema, widget: &WidgetInfo, use_of: &str) -> String {
    let menu = "Menu #menu { MenuItem \"item\" }";
    match widget.role {
        Role::Part if widget.name == "Tooltip" => format!("{menu} Label \"text\" {{ {use_of} }}"),
        Role::Part => {
            let takes = |w: &&WidgetInfo| {
                w.name != widget.name && matches!(&w.children, ChildRule::Parts(n) if n.contains(&widget.name))
            };
            let parent = schema.widgets.iter().find(takes).expect("a widget that takes it");
            let inside = made(schema, parent, &parent.constructors[0], &format!("{{ {use_of} }}"));
            file(schema, parent, &inside)
        }
        // The first is the one shown.
        Role::Overlay => format!("{use_of} {menu}"),
        _ => format!("{menu} {use_of}"),
    }
}

/// Something to show in `widget`, for the other properties to work on.
fn data(widget: &str, except: &str) -> String {
    let data: &[&str] = match widget {
        "Table" => &["rows=[[1, \"b\"], [-2.5, \"\"], [\"c\"], [4, \"b\", 5]]"],
        "Heatmap" => &["rows=[\"a\", \"b\"]", "columns=[\"x\", \"y\"]", "values=[[1, -2], [3]]"],
        "PieChart" => &["slice=[\"a\", 1]", "slice=[\"b\", 2]"],
        "FunnelChart" => &["stage=[\"a\", 1]", "stage=[\"b\", 2]"],
        "BarList" => &["item=[\"a\", 1]", "item=[\"b\", 2]"],
        "BarSegment" => &["segment=[\"a\", 1]", "segment=[\"b\", 2]"],
        "TextArea" => &["text=\"fn a() {\\n\\tb\\n}\""],
        "TextBox" | "AutoComplete" => &["text=\"some text\""],
        _ => &[],
    };
    let is_except = |d: &&&str| d.split('=').next() == Some(except);
    data.iter().filter(|d| !is_except(d)).map(|d| format!(" {d}")).collect()
}

/// Everything a file can say about one widget: what it is, and the file.
pub fn all_uses(schema: &Schema) -> Vec<(String, String)> {
    let mut uses = Vec::new();
    for widget in &schema.widgets {
        for how in &widget.constructors {
            uses.push((format!("{} {}", widget.name, how.name), file(schema, widget, &made(schema, widget, how, ""))));
        }
        let how = &widget.constructors[0];
        let has = |name: &str| widget.properties.iter().any(|p| p.name == name);
        let common = schema.common.iter().filter(|p| widget.role == Role::Widget && !has(p.name));
        for property in widget.properties.iter().chain(common) {
            let written: Vec<String> = match samples(&property.ty) {
                none if none.is_empty() => vec![property.name.to_string()],
                values => values.iter().map(|v| format!("{}={v}", property.name)).collect(),
            };
            for mut rest in written {
                rest += &data(widget.name, property.name);
                let source = file(schema, widget, &made(schema, widget, how, &rest));
                uses.push((format!("{} {rest}", widget.name), source));
            }
        }
        for property in &widget.child_properties {
            for value in samples(&property.ty) {
                let rest = format!("{}={value}", property.name);
                let child = child(schema, widget, &rest).unwrap();
                let source = file(schema, widget, &made(schema, widget, how, &format!("{{ {child} }}")));
                uses.push((format!("{} {{ {rest} }}", widget.name), source));
            }
        }
    }
    uses
}
