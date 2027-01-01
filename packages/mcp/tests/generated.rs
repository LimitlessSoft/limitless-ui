//! `data/` (the API and the examples, as the server hands them out) and the
//! repository's `llms-full.txt` are made from the library's source. This fails
//! when they are out of date. To write them again:
//!
//! ```sh
//! UPDATE_AI_DOCS=1 cargo test -p limitless-ui-mcp --test generated
//! ```

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;
use std::path::{Path, PathBuf};

use limitless_ui_mcp::docs::{Example, Item, Library, Method};

/// At run time, as CI runs the tests elsewhere than it built them.
fn package() -> PathBuf {
    std::env::var_os("CARGO_MANIFEST_DIR").expect("run by cargo").into()
}

fn root() -> PathBuf {
    package().join("../..")
}

fn read(path: impl AsRef<Path>) -> String {
    let path = path.as_ref();
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display())).replace("\r\n", "\n")
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The names `use limitless_ui::prelude::*` brings in.
fn prelude() -> BTreeSet<String> {
    let lib = read(root().join("src/lib.rs"));
    let body = &lib[lib.find("pub mod prelude {").expect("the prelude") + 17..];
    let mut names = BTreeSet::new();
    for item in body[..body.find("\n}").unwrap()].split(';') {
        let Some(path) = item.trim().strip_prefix("pub use crate::") else { continue };
        let (module, list) = match path.split_once('{') {
            Some((module, list)) => (module, list.trim_end_matches(['}', '\n', ' '])),
            None => ("", path.rsplit("::").next().unwrap()),
        };
        for name in list.split(',').map(str::trim).filter(|n| !n.is_empty()) {
            // `self`: the module by its own name.
            let own = module.trim_end_matches("::").rsplit("::").next().unwrap();
            names.insert(if name == "self" { own } else { name }.to_string());
        }
    }
    names
}

/// The source without its unit tests.
fn without_tests(source: &str) -> &str {
    source.find("#[cfg(test)]\nmod ").map_or(source, |at| &source[..at])
}

/// `line` and those after it until `end` finds the end in what it has so far.
fn until(line: &str, rest: &mut std::iter::Peekable<std::str::Lines>, end: impl Fn(&str) -> bool) -> String {
    let mut all = line.to_string();
    while !end(&all) {
        let Some(next) = rest.next() else { break };
        all.push('\n');
        all.push_str(next);
    }
    all
}

/// A function's signature on one line, without its body.
fn signature(source: &str) -> String {
    let head = source.split(" {\n").next().unwrap().trim_end_matches(" {").trim_end_matches(';');
    let head = head.split(" { ").next().unwrap();
    let joined = head.split('\n').map(str::trim).collect::<Vec<_>>().join(" ");
    joined.replace("( ", "(").replace(", )", ")").trim().to_string()
}

/// The identifier `s` starts with.
fn ident(s: &str) -> &str {
    s.split(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap()
}

/// Everything public in `source`, added to what other files have of it.
fn extract(source: &str, module: &str, wanted: &BTreeSet<String>, items: &mut BTreeMap<String, Item>) {
    let mut lines = without_tests(source).lines().peekable();
    let mut doc = String::new();
    // The type whose `impl` block this is in.
    let mut of: Option<String> = None;
    while let Some(line) = lines.next() {
        let text = line.trim_start();
        let indent = line.len() - text.len();
        if let Some(d) = text.strip_prefix("///") {
            doc.push_str(d.strip_prefix(' ').unwrap_or(d));
            doc.push('\n');
            continue;
        }
        if text.starts_with("#[") {
            until(text, &mut lines, |s| s.matches('[').count() <= s.matches(']').count());
            if text.contains("doc(hidden)") {
                doc = "(hidden)".into();
            }
            continue;
        }
        let doc = std::mem::take(&mut doc);
        let hidden = doc.starts_with("(hidden)");
        let doc = doc.trim_end().to_string();
        if indent == 0 && text == "}" {
            of = None;
        } else if let (0, Some(name)) = (indent, text.strip_prefix("impl Widget for ")) {
            items.entry(ident(name).to_string()).or_default().widget = true;
        } else if indent == 0 && text.starts_with("impl") && !text.contains(" for ") {
            let mut name = text.trim_start_matches("impl");
            if name.starts_with('<') {
                name = name.split_once("> ").map_or(name, |(_, n)| n);
            }
            of = Some(ident(name.trim_start()).to_string());
        } else if indent == 4 && text.starts_with("pub fn ") && !hidden {
            let Some(name) = of.as_ref().filter(|n| wanted.contains(*n)) else { continue };
            let sig = signature(&until(text, &mut lines, |s| s.contains('{') || s.ends_with(';')));
            let item = items.entry(name.clone()).or_default();
            item.methods.push(Method { sig, doc });
        } else if let (0, Some(rest)) = (indent, text.strip_prefix("pub ")) {
            let Some((kind, rest)) = rest.split_once(' ') else { continue };
            let name = ident(rest).to_string();
            let is_module_fn = kind == "fn" && wanted.contains(module);
            if !(wanted.contains(&name) || is_module_fn) {
                continue;
            }
            if hidden {
                items.insert(name.clone(), Item { name, kind: "hidden".into(), ..Item::default() });
                continue;
            }
            if kind == "fn" {
                let decl = signature(&until(text, &mut lines, |s| s.contains('{')));
                let name = if wanted.contains(&name) { name } else { format!("{module}::{name}") };
                items.insert(name.clone(), Item { name, kind: "fn".into(), doc, decl, ..Item::default() });
            } else if ["struct", "enum", "trait", "type"].contains(&kind) {
                let ends = |s: &str| {
                    if s.contains('{') {
                        s.ends_with("\n}") || (s.ends_with("{}") && !s.contains('\n'))
                    } else {
                        s.ends_with(';')
                    }
                };
                let whole = until(text, &mut lines, ends);
                let item = items.entry(name.clone()).or_default();
                (item.name, item.kind, item.doc) = (name, kind.into(), doc);
                item.decl = declaration(kind, &whole);
            }
        }
    }
}

/// What to show of a type's declaration: not a struct's private fields, nor
/// the bodies of a trait's methods (`{ .. }`: it has one).
fn declaration(kind: &str, whole: &str) -> String {
    match kind {
        "struct" if !whole.contains("\n    pub ") => signature(whole.split('(').next().unwrap()),
        "struct" => {
            let mut out = String::new();
            let mut doc = String::new();
            for line in whole.lines() {
                let text = line.trim_start();
                if text.starts_with("///") || text.starts_with("#[") {
                    let _ = writeln!(doc, "{line}");
                } else if !line.starts_with("    ") || text.starts_with("pub ") && !text.starts_with("pub(") {
                    let _ = writeln!(out, "{}{line}", std::mem::take(&mut doc));
                } else {
                    doc.clear();
                }
            }
            out.trim_end().to_string()
        }
        "trait" => {
            // A body starts with ` {` at the end of a line indented by four
            // and ends with a `}` there.
            let (mut out, mut in_body) = (String::new(), false);
            for (i, line) in whole.lines().enumerate() {
                if in_body {
                    in_body = line != "    }";
                } else if let (true, Some(head)) = (i > 0, line.strip_suffix(" {")) {
                    let _ = writeln!(out, "{head} {{ .. }}");
                    in_body = true;
                } else {
                    let _ =
                        writeln!(out, "{}", line.strip_suffix(" {}").map_or(line.into(), |l| format!("{l} {{ .. }}")));
                }
            }
            out.trim_end().to_string()
        }
        _ => whole.to_string(),
    }
}

fn api() -> Vec<Item> {
    let wanted = prelude();
    let mut files = Vec::new();
    rust_files(&root().join("src"), &mut files);
    let mut items = BTreeMap::new();
    for path in files {
        let module = path.file_stem().unwrap().to_str().unwrap().to_string();
        extract(&read(&path), &module, &wanted, &mut items);
    }
    items.retain(|_, item| !item.kind.is_empty());
    for name in wanted {
        let own = format!("{name}::");
        assert!(
            items.keys().any(|k| *k == name || k.starts_with(&own)),
            "{name} is in the prelude, but not found in the source"
        );
    }
    items.retain(|_, item| item.kind != "hidden");
    items.into_values().collect()
}

/// The string literals in a list like `[("Name", icon, VARIANTS), ..]`, each
/// with the last identifier of its entry.
fn entries(list: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for entry in list.split("(\"").skip(1) {
        let Some((name, rest)) = entry.split_once('"') else { continue };
        let last = rest.split(')').next().unwrap().trim_end_matches([',', ' ', '\n']);
        out.push((name.to_string(), last.rsplit([',', ':', ' ']).next().unwrap().trim().to_string()));
    }
    out
}

/// Reads the string literal `s` starts with, if it does: its text, and its
/// length in the source.
fn literal(s: &str) -> Option<(String, usize)> {
    let hashes = s.strip_prefix('r').map(|r| r.len() - r.trim_start_matches('#').len());
    if let Some(n) = hashes.filter(|n| s[1 + n..].starts_with('"')) {
        let (start, close) = (n + 2, format!("\"{}", "#".repeat(n)));
        let len = s[start..].find(&close)?;
        return Some((s[start..start + len].to_string(), start + len + close.len()));
    }
    let mut chars = s.strip_prefix('"')?.char_indices().peekable();
    let mut out = String::new();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Some((out, i + 2)),
            '\\' => match chars.next()?.1 {
                'n' => out.push('\n'),
                '\n' => while chars.next_if(|(_, c)| c.is_whitespace()).is_some() {},
                other => out.push(other),
            },
            _ => out.push(c),
        }
    }
    None
}

/// The text of the string a demo's function returns, given what follows its
/// opening brace: the literals of its last expression, which may be a
/// `concat!` (with files, which are left out).
fn returned(body: &str) -> Option<String> {
    let (mut at, mut depth, mut found) = (0, 0i32, Vec::new());
    while at < body.len() {
        let rest = &body[at..];
        let word = body[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
        if rest.starts_with("//") {
            at += rest.find('\n')?;
        } else if let Some((text, len)) = literal(rest).filter(|_| !word || rest.starts_with('"')) {
            if !body[..at].ends_with("include_str!(") {
                found.push(text);
            }
            at += len;
        } else if let Some(len) = char_literal(rest) {
            at += len;
        } else {
            let c = rest.chars().next()?;
            depth += i32::from(c == '{') - i32::from(c == '}');
            if depth < 0 {
                return (!found.is_empty()).then(|| found.concat().trim().to_string());
            }
            // Before the last expression.
            if depth == 0 && (c == ';' || c == '}') {
                found.clear();
            }
            at += c.len_utf8();
        }
    }
    None
}

/// The length of the character literal `s` starts with (not a lifetime).
fn char_literal(s: &str) -> Option<usize> {
    let mut chars = s.strip_prefix('\'')?.chars();
    let first = chars.next()?;
    if first == '\\' {
        return s[3..].find('\'').map(|i| i + 4);
    }
    (chars.next()? == '\'').then(|| first.len_utf8() + 2)
}

fn examples() -> Vec<Example> {
    let dir = root().join("demos/general");
    let mut files = Vec::new();
    rust_files(&dir, &mut files);
    // Each file's lists of variants, and what each function returns.
    let mut lists: HashMap<String, Vec<(String, String)>> = HashMap::new();
    let mut code: HashMap<String, String> = HashMap::new();
    let mut pages: Vec<(String, String)> = Vec::new();
    for path in &files {
        let source = read(path);
        for part in source.replace("=\n    &[", "= &[").split("const ").skip(1) {
            let Some((name, rest)) = part.split_once(": &[") else { continue };
            let Some((_, list)) = rest.split_once("= &[") else { continue };
            if name.chars().all(|c| c.is_ascii_uppercase() || c == '_') {
                lists.insert(name.into(), entries(&list[..list.find("];").unwrap_or(list.len())]));
            }
        }
        let head = "(panel: &Panel) -> &'static str {\n";
        for (at, _) in source.match_indices(head) {
            let name = source[..at].rsplit(' ').next().unwrap();
            let rest = &source[at + head.len()..];
            code.insert(name.into(), returned(rest).unwrap_or_else(|| panic!("{name} returns no code")));
        }
    }
    // The menu, in order: pages by themselves, or lists of them.
    let main = read(dir.join("main.rs"));
    let menu = &main[main.find("fn examples()").unwrap()..main.find("type NamedTheme").unwrap()];
    for line in menu.lines() {
        let named = ["layout_pages::LAYOUT_PAGES", "CHART_PAGES"].iter().find(|n| line.contains(**n));
        if let Some(named) = named {
            pages.extend(lists[named.rsplit("::").next().unwrap()].clone());
        } else if let Some((name, function)) = line.contains("&[(\"\", ").then(|| {
            let names = entries(line);
            (names[0].0.clone(), names[1].1.clone())
        }) {
            lists.insert(function.clone(), vec![(String::new(), function.clone())]);
            pages.push((name, function));
        } else if line.starts_with("        ") {
            pages.extend(entries(line).into_iter().filter(|(_, list)| lists.contains_key(list)));
        }
    }
    let mut out = Vec::new();
    for (page, list) in pages {
        let variants = lists.get(&list).unwrap_or_else(|| panic!("{page}: no list {list}"));
        for (variant, function) in variants {
            let code = code.get(function).unwrap_or_else(|| panic!("no code for {page} / {variant} ({function})"));
            out.push(Example { page: page.clone(), variant: variant.clone(), code: code.clone() });
        }
    }
    out
}

/// Compare `path` with `new`, or write it when asked to.
fn check(path: &Path, new: &str) {
    if std::env::var_os("UPDATE_AI_DOCS").is_some() {
        std::fs::write(path, new).unwrap();
        return;
    }
    let same = std::fs::read_to_string(path).is_ok_and(|old| old.replace("\r\n", "\n") == new);
    assert!(
        same,
        "{} is out of date. Run: UPDATE_AI_DOCS=1 cargo test -p limitless-ui-mcp --test generated",
        path.display()
    );
}

/// One entry per line, so changes show up as small diffs.
fn json<T: serde::Serialize>(all: &[T]) -> String {
    let lines: Vec<String> = all.iter().map(|x| serde_json::to_string(x).unwrap()).collect();
    format!("[\n{}\n]\n", lines.join(",\n"))
}

#[test]
fn the_committed_files_match_the_source() {
    // Not in the published package, which has no library source next to it.
    if !root().join("demos/general").exists() {
        return;
    }
    let (api, examples) = (api(), examples());
    let button = api.iter().find(|i| i.name == "Button").unwrap();
    assert!(button.methods.iter().any(|m| m.sig.starts_with("pub fn on_click(")), "{button:?}");
    assert!(examples.len() > 200, "only {} examples", examples.len());

    let data = package().join("data");
    check(&data.join("api.json"), &json(&api));
    check(&data.join("examples.json"), &json(&examples));
    let library = Library { api, examples, ..Library::default() };
    check(&root().join("llms-full.txt"), &library.full());
}
