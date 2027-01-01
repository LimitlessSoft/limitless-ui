//! What the server knows about the library: its public API and the demo's
//! examples, generated from the source (see `tests/generated.rs`), and what
//! `.lui` files can hold.

use std::fmt::Write;

use limitless_dsl::{ArgInfo, ChildRule, PropertyInfo, Role, Schema, WidgetInfo};
use serde::{Deserialize, Serialize};

/// How to build with the library, for AI tools and people.
pub const GUIDE: &str = include_str!("../docs/guide.md");

/// Descriptions longer than this give only the first sentence on each method.
const LONG: usize = 24_000;

/// Something `use limitless_ui::prelude::*` brings in.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Item {
    pub name: String,
    /// `struct`, `enum`, `trait`, `type` or `fn`.
    pub kind: String,
    /// It can be added to a container.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub widget: bool,
    pub doc: String,
    /// Its declaration, without what is private.
    pub decl: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub methods: Vec<Method>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Method {
    pub sig: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub doc: String,
}

impl Method {
    fn name(&self) -> &str {
        let rest = self.sig.trim_start_matches("pub fn ");
        rest.split(['(', '<']).next().unwrap_or(rest)
    }
}

/// One of the demo's examples.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Example {
    pub page: String,
    /// Empty when the page has only one.
    pub variant: String,
    pub code: String,
}

impl Example {
    fn title(&self) -> String {
        match self.variant.as_str() {
            "" => self.page.clone(),
            variant => format!("{} / {variant}", self.page),
        }
    }
}

/// Up to the end of the first sentence, on one line.
fn first_sentence(doc: &str) -> String {
    let paragraph = doc.split("\n\n").next().unwrap_or("").replace('\n', " ");
    let end = paragraph.match_indices(". ").map(|(i, _)| i).find(|&i| !paragraph[..i].ends_with("e.g"));
    end.map_or(paragraph.clone(), |i| paragraph[..=i].to_string())
}

/// `text` as documentation comments, indented by `indent`.
fn comments(out: &mut String, text: &str, indent: &str) {
    for line in text.lines() {
        let _ = writeln!(out, "{}", format!("{indent}/// {line}").trim_end());
    }
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// Whether `text` uses `name` as a word of its own.
fn mentions(text: &str, name: &str) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(name).any(|(i, _)| !text[..i].ends_with(word) && !text[i + name.len()..].starts_with(word))
}

pub struct Library {
    pub api: Vec<Item>,
    pub examples: Vec<Example>,
    pub schema: Schema,
}

impl Default for Library {
    fn default() -> Self {
        let parsed = "generated, and read back in a test";
        Library {
            api: serde_json::from_str(include_str!("../data/api.json")).expect(parsed),
            examples: serde_json::from_str(include_str!("../data/examples.json")).expect(parsed),
            schema: limitless_dsl::schema(),
        }
    }
}

impl Library {
    /// Every widget and everything else public, a line each.
    pub fn overview(&self) -> String {
        let mut out = String::from("# Widgets\n\n`.lui`: can also be used in .lui files.\n\n");
        for item in self.api.iter().filter(|i| i.widget) {
            let lui = if self.schema.widget(&item.name).is_some() { " (.lui)" } else { "" };
            let _ = writeln!(out, "- {}{lui}: {}", item.name, first_sentence(&item.doc));
        }
        out.push_str("\n# Types and functions\n\n");
        for item in self.api.iter().filter(|i| !i.widget) {
            let _ = writeln!(out, "- {} ({}): {}", item.name, item.kind, first_sentence(&item.doc));
        }
        out
    }

    /// All there is to know about `name`; or, with `method`, about its
    /// methods with that in their name.
    pub fn describe(&self, name: &str, method: Option<&str>) -> Result<String, String> {
        let item = self.api.iter().find(|i| same(&i.name, name));
        let widget = self.schema.widgets.iter().find(|w| same(w.name, name));
        if item.is_none() && widget.is_none() {
            return Err(self.unknown(name));
        }
        if let Some(method) = method.filter(|m| !m.is_empty()) {
            let method = method.to_lowercase();
            let mut out = String::new();
            for m in item.iter().flat_map(|i| &i.methods).filter(|m| m.name().contains(&method)) {
                comments(&mut out, &m.doc, "");
                let _ = writeln!(out, "{}\n", m.sig);
            }
            if out.is_empty() {
                return Err(format!("{name} has no method like \"{method}\". Leave out `method` to see all it has."));
            }
            return Ok(out);
        }
        let mut out = String::new();
        if let Some(item) = item {
            let full = item.markdown(true);
            if full.len() > LONG {
                out.push_str(&item.markdown(false));
                out.push_str("\nShortened: ask again with `method` for everything about one of them.\n");
            } else {
                out.push_str(&full);
            }
            let used: Vec<String> =
                self.examples.iter().filter(|e| mentions(&e.code, &item.name)).map(Example::title).take(20).collect();
            if !used.is_empty() {
                let _ = writeln!(out, "\n## Examples that use it\n\n{}", used.join("\n"));
            }
        }
        if let Some(widget) = widget {
            out.push_str(&self.in_lui(widget));
        }
        Ok(out)
    }

    /// How `widget` is written in a `.lui` file.
    fn in_lui(&self, widget: &WidgetInfo) -> String {
        let mut out = format!("\n## In .lui files\n\n{}\n\n", widget.doc);
        for c in &widget.constructors {
            let mut line = widget.name.to_string();
            if !c.name.is_empty() {
                let _ = write!(line, " {}", c.name);
            }
            for ArgInfo { name, ty, optional, .. } in &c.values {
                let _ = write!(line, " <{name}: {ty}{}>", if *optional { ", optional" } else { "" });
            }
            let _ = writeln!(out, "- `{line}`{}{}", if c.doc.is_empty() { "" } else { ": " }, c.doc);
        }
        let children = match &widget.children {
            ChildRule::Nothing => "nothing".to_string(),
            ChildRule::Widgets => "widgets".to_string(),
            ChildRule::OneWidget => "one widget".to_string(),
            ChildRule::Parts(names) => names.join(", "),
            _ => "see the documentation".to_string(),
        };
        let _ = writeln!(out, "\nIn its braces: {children}.");
        if widget.role == Role::Overlay {
            out.push_str("Stands at the top of the file, next to the root widget. Rust shows it.\n");
        }
        properties(&mut out, "Properties", &widget.properties);
        properties(&mut out, "Properties of the widgets in it", &widget.child_properties);
        properties(&mut out, "Properties every widget has", &self.schema.common);
        let enums = self.schema.enums();
        let all = || widget.properties.iter().chain(&widget.child_properties).chain(&self.schema.common);
        let types: Vec<String> = all()
            .map(|p| &p.ty)
            .chain(widget.constructors.iter().flat_map(|c| c.values.iter().map(|v| &v.ty)))
            .map(ToString::to_string)
            .collect();
        let used: Vec<_> = enums.iter().filter(|(name, _)| types.iter().any(|t| mentions(t, name))).collect();
        if !used.is_empty() {
            out.push_str("\nValues:\n\n");
            for (name, values) in used {
                let _ = writeln!(out, "- {name}: {}", values.join(", "));
            }
        }
        if !widget.rust_only.is_empty() {
            let names: Vec<&str> = widget.rust_only.iter().map(|(name, _)| *name).collect();
            let _ = writeln!(out, "\nOnly from Rust: {}.", names.join(", "));
        }
        out
    }

    /// The code of the examples on `page` (or named `page / variant`); with
    /// no page, what there is.
    pub fn example(&self, page: Option<&str>, variant: Option<&str>) -> Result<String, String> {
        let Some(page) = page.filter(|p| !p.is_empty()) else {
            let mut out = String::from("Ask for one of these pages, or a page and a variant:\n\n");
            let mut last = "";
            for e in &self.examples {
                if e.page != last {
                    let _ = write!(out, "{}- {}", if last.is_empty() { "" } else { "\n" }, e.page);
                    last = &e.page;
                }
                if !e.variant.is_empty() {
                    let _ = write!(out, "{} {}", if out.ends_with(&e.page) { ":" } else { "," }, e.variant);
                }
            }
            return Ok(out);
        };
        let (page, variant) = match page.split_once(" / ") {
            Some((page, own)) => (page, variant.or(Some(own))),
            None => (page, variant),
        };
        let fits = |e: &&Example| same(&e.page, page) && variant.is_none_or(|v| v.is_empty() || same(&e.variant, v));
        let mut out = String::new();
        for e in self.examples.iter().filter(fits) {
            let _ = writeln!(out, "## {}\n\n```rust\n{}\n```\n", e.title(), e.code);
        }
        if out.is_empty() {
            return Err(format!("There is no example \"{page}\"{}. Leave out both to see what there is.", {
                variant.map(|v| format!(" with a variant \"{v}\"")).unwrap_or_default()
            }));
        }
        out.push_str("`panel` is the `Panel` the example is shown in: use your own container there.\n");
        Ok(out)
    }

    /// What has every word of `query` in it, the best first.
    pub fn search(&self, query: &str) -> String {
        let words: Vec<String> = query.to_lowercase().split_whitespace().map(str::to_string).collect();
        if words.is_empty() {
            return "Nothing to search for.".into();
        }
        let mut found: Vec<(usize, String)> = Vec::new();
        // Words in the name count most.
        let mut consider = |name: &str, rest: &str, weight: usize, line: &dyn Fn() -> String| {
            let (name, rest) = (name.to_lowercase(), rest.to_lowercase());
            let mut score = 0;
            for word in &words {
                score += match () {
                    _ if name == *word => 20 * weight,
                    _ if name.contains(word) => 8,
                    _ if rest.contains(word) => 1,
                    _ => return,
                };
            }
            found.push((score, line()));
        };
        for item in &self.api {
            // Things come before methods called the same.
            consider(&item.name, &item.doc, 2, &|| {
                format!("{} ({}): {}", item.name, item.kind, first_sentence(&item.doc))
            });
            if item.kind == "enum" {
                consider("", &format!("{} {}", item.name, item.decl), 1, &|| {
                    format!("{} (enum): its values", item.name)
                });
            }
            for m in &item.methods {
                // The type's name too, as in "table sort".
                consider(m.name(), &format!("{} {}", item.name, m.doc), 1, &|| {
                    format!("{}: {}  -- {}", item.name, m.sig, first_sentence(&m.doc))
                });
            }
        }
        for e in &self.examples {
            consider(&e.title(), &e.code, 1, &|| format!("example: {}", e.title()));
        }
        if found.is_empty() {
            return format!("Nothing has all of \"{query}\". Try fewer or other words, or `list_widgets`.");
        }
        found.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        found.dedup_by(|a, b| a.1 == b.1);
        let more = found.len().saturating_sub(40);
        let mut out: String = found.into_iter().take(40).map(|(_, line)| line + "\n").collect();
        if more > 0 {
            let _ = writeln!(out, "... and {more} more");
        }
        out
    }

    fn unknown(&self, name: &str) -> String {
        let lower = name.to_lowercase();
        let close: Vec<&str> = self
            .api
            .iter()
            .map(|i| i.name.as_str())
            .filter(|n| {
                let n = n.to_lowercase();
                n.contains(&lower) || lower.contains(&n)
            })
            .collect();
        match close[..] {
            [] => format!("There is no `{name}`. Try `search`, or `list_widgets`."),
            _ => format!("There is no `{name}`. There is: {}.", close.join(", ")),
        }
    }

    /// Everything in one text, for tools that read files instead of asking.
    pub fn full(&self) -> String {
        let mut out = String::from(GUIDE);
        let _ = writeln!(out, "\n---\n\n{}", limitless_dsl::FORMAT);
        out.push_str("\n---\n\n# The Rust API\n\nEverything in `limitless_ui::prelude`.\n\n");
        for item in &self.api {
            out.push_str(&item.markdown(true));
            out.push('\n');
        }
        out
    }
}

impl Item {
    fn markdown(&self, full: bool) -> String {
        let mut out = format!("## {}\n\n{}\n\n```rust\n{}\n", self.name, self.doc, self.decl);
        if !self.methods.is_empty() {
            let _ = writeln!(out, "\nimpl {} {{", self.name);
            for m in &self.methods {
                comments(&mut out, &if full { m.doc.clone() } else { first_sentence(&m.doc) }, "    ");
                let _ = writeln!(out, "    {};", m.sig);
            }
            out.push_str("}\n");
        }
        out.push_str("```\n");
        out
    }
}

fn properties(out: &mut String, title: &str, properties: &[PropertyInfo]) {
    if properties.is_empty() {
        return;
    }
    let _ = writeln!(out, "\n{title}:\n");
    for p in properties {
        let default = if p.default.is_empty() { String::new() } else { format!(", default {}", p.default) };
        let repeats = if p.repeats { ", can repeat" } else { "" };
        let _ = writeln!(out, "- {} ({}{default}{repeats}): {}", p.name, p.ty, p.doc);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_widgets_in_rust_and_lui() {
        let library = Library::default();
        let button = library.describe("button", None).unwrap();
        assert!(button.contains("pub fn on_click("), "{button}");
        assert!(button.contains("## In .lui files") && button.contains("ButtonVariant: Default, Primary"), "{button}");
        // The longest: shortened, with the rest on request.
        let table = library.describe("Table", None).unwrap();
        assert!(table.contains("Shortened"), "{} long", table.len());
        let one = library.describe("Table", Some("column_width")).unwrap();
        assert!(one.contains("pub fn column_width(self"), "{one}");
        assert!(library.describe("Table", Some("zzz")).is_err());
        assert!(library.describe("Buton", None).unwrap_err().contains("search"));
        assert!(library.describe("Combo", None).unwrap_err().contains("ComboBox"));
        // What isn't a widget.
        assert!(library.describe("Sizing", None).unwrap().contains("Fixed(f32)"));
    }

    #[test]
    fn finds_by_name_first_and_lists_examples() {
        let library = Library::default();
        assert!(library.search("tooltip").starts_with("Tooltip (struct)"), "{}", library.search("tooltip"));
        assert!(library.search("table sort").contains("Table: pub fn"));
        assert!(library.search("qqqq").contains("Nothing"));
        let all = library.example(None, None).unwrap();
        assert!(all.contains("- Buttons: Click, Toggle"), "{all}");
        let one = library.example(Some("Buttons"), Some("Click")).unwrap();
        assert_eq!(one, library.example(Some("buttons / click"), None).unwrap());
        assert_eq!(one.matches("```rust").count(), 1);
        assert!(library.example(Some("Buttons"), None).unwrap().matches("```rust").count() > 3);
        assert!(library.example(Some("Nope"), None).is_err());
    }

    #[test]
    fn the_guide_names_this_version() {
        let (major, minor) = (env!("CARGO_PKG_VERSION_MAJOR"), env!("CARGO_PKG_VERSION_MINOR"));
        assert!(GUIDE.contains(&format!("limitless-ui = \"{major}.{minor}\"")), "change it in docs/guide.md");
    }

    #[test]
    fn the_first_sentence() {
        assert_eq!(first_sentence("A field, e.g. for\nnames. More.\n\nEven more."), "A field, e.g. for names.");
        assert_eq!(first_sentence("One line"), "One line");
    }
}
