//! Replaces every use of a component by the widget it stands for.

use std::collections::HashMap;

use crate::error::{did_you_mean, Fault};
use crate::parse::{Component, File, Name, Node, Property, MAX_DEPTH, SLOT};
use crate::value::{count, Value, ValueKind};

/// The most widgets one file can make. Components in components multiply, so
/// a short file could otherwise ask for billions.
const MOST_NODES: usize = 100_000;

/// The same for the values put in place of parameters.
const MOST_VALUES: usize = 1_000_000;

pub(crate) struct Expander<'a> {
    components: HashMap<&'a str, &'a Component>,
    faults: Vec<Fault>,
    nodes: usize,
    values: usize,
    /// Whether a limit was passed: nothing is added any more.
    full: bool,
}

/// What one use of a component gives its body.
#[derive(Default)]
struct Use {
    parameters: HashMap<String, Value>,
    /// What stands for `$children`, with nothing left to replace.
    children: Vec<Node>,
    /// Put before the ids in the body: `email.` in a use with the id `email`.
    prefix: String,
    /// Whether this is a component's body: `$` means something.
    inside: bool,
}

/// The nodes of `file` without its components. `is_widget` tells which names
/// are taken by widgets.
pub(crate) fn expand(file: &File, is_widget: &dyn Fn(&str) -> bool) -> Result<Vec<Node>, Vec<Fault>> {
    let mut expander = Expander { components: HashMap::new(), faults: Vec::new(), nodes: 0, values: 0, full: false };
    for component in &file.components {
        let name = &component.name;
        if is_widget(&name.text) {
            expander.faults.push(Fault::new(name.span, format!("there is already a widget called {}", name.text)));
        } else if expander.components.insert(&name.text, component).is_some() {
            expander.faults.push(Fault::new(name.span, format!("there is already a component called {}", name.text)));
        }
    }
    let mut nodes = Vec::new();
    for node in &file.nodes {
        expander.node(node, &Use::default(), &mut Vec::new(), 0, &mut nodes);
    }
    // A component nobody uses is still checked for `$` names.
    for component in &file.components {
        expander.check_parameters(component, &component.body);
    }
    match expander.faults.is_empty() {
        true => Ok(nodes),
        false => {
            // Uses repeat what is wrong in a body.
            let mut faults = expander.faults;
            faults.sort_by_key(|f| (f.span.start, f.message.clone()));
            faults.dedup_by_key(|f| (f.span.start, f.message.clone()));
            Err(faults)
        }
    }
}

impl<'a> Expander<'a> {
    /// Add what `node` stands for to `out`. `inside` names the components it
    /// is in the body of.
    fn node(&mut self, node: &Node, given: &Use, inside: &mut Vec<&'a str>, depth: usize, out: &mut Vec<Node>) {
        if self.full {
            return;
        }
        let slot = node.name.text == SLOT;
        let children = if slot { &given.children[..] } else { &[] };
        // The nodes in a slot were counted where they stand, but not here.
        let deepest = depth + children.iter().map(height).max().unwrap_or(0);
        self.nodes += if slot { children.iter().map(size).sum() } else { 1 };
        if deepest > MAX_DEPTH {
            return self.stop(node, format!("more than {MAX_DEPTH} widgets inside each other"));
        }
        if self.nodes > MOST_NODES {
            return self.stop(node, format!("more than {MOST_NODES} widgets"));
        }
        if slot {
            if !given.inside {
                self.faults.push(Fault::new(node.name.span, "`$children` only means something in a component"));
            }
            return out.extend(children.iter().cloned());
        }
        let mut full = Node {
            name: node.name.clone(),
            ids: node
                .ids
                .iter()
                .map(|id| Name { text: format!("{}{}", given.prefix, id.text), span: id.span })
                .collect(),
            args: node.args.iter().map(|v| self.value(v, given)).collect(),
            properties: node
                .properties
                .iter()
                .map(|p| Property { name: p.name.clone(), value: p.value.as_ref().map(|v| self.value(v, given)) })
                .collect(),
            children: Vec::new(),
        };
        for child in &node.children {
            self.node(child, given, inside, depth + 1, &mut full.children);
        }
        match self.components.get(node.name.text.as_str()).copied() {
            Some(component) => self.component(component, full, given, inside, depth, out),
            None => out.push(full),
        }
    }

    fn stop(&mut self, node: &Node, why: String) {
        self.full = true;
        self.faults.push(Fault::new(node.name.span, why));
    }

    /// Add the body of `component` for `usage`, whose own values are final.
    fn component(
        &mut self,
        component: &'a Component,
        usage: Node,
        around: &Use,
        inside: &mut Vec<&'a str>,
        depth: usize,
        out: &mut Vec<Node>,
    ) {
        let name = &component.name.text;
        if inside.contains(&name.as_str()) {
            self.faults.push(Fault::new(usage.name.span, format!("{name} is used inside itself")));
            return;
        }
        let parameters = &component.parameters;
        let mut given = Use {
            prefix: match usage.ids.first() {
                Some(id) => format!("{}.", id.text),
                None => around.prefix.clone(),
            },
            inside: true,
            ..Use::default()
        };
        if let Some(extra) = usage.args.get(parameters.len()) {
            let takes = count(parameters.len(), "value");
            self.faults.push(Fault::new(extra.span, format!("{name} takes {takes}")));
        }
        for ((parameter, _), value) in parameters.iter().zip(&usage.args) {
            given.parameters.insert(parameter.text.clone(), value.clone());
        }
        // What is no parameter goes to the widget the component stands for.
        let mut passed = Vec::new();
        for property in usage.properties {
            if !parameters.iter().any(|(p, _)| p.text == property.name.text) {
                passed.push(property);
                continue;
            }
            let on = Value { kind: ValueKind::Bool(true), span: property.name.span };
            let value = property.value.unwrap_or(on);
            if given.parameters.insert(property.name.text.clone(), value).is_some() {
                self.faults.push(Fault::new(property.name.span, format!("`{}` is given twice", property.name.text)));
            }
        }
        for (parameter, default) in parameters {
            if given.parameters.contains_key(&parameter.text) {
                continue;
            }
            match default {
                Some(value) => drop(given.parameters.insert(parameter.text.clone(), value.clone())),
                None => {
                    self.faults.push(Fault::new(usage.name.span, format!("{name} needs `{}`", parameter.text)));
                    return;
                }
            }
        }
        if let Some(child) = usage.children.first().filter(|_| !has_slot(&component.body)) {
            self.faults.push(
                Fault::new(child.name.span, format!("{name} takes no widgets"))
                    .help("write `$children` in the component where they should go"),
            );
        }
        given.children = usage.children;

        let mut body = Vec::new();
        inside.push(name);
        self.node(&component.body, &given, inside, depth, &mut body);
        inside.pop();
        // One, or none after a fault.
        if let Some(root) = body.first_mut() {
            root.ids.extend(usage.ids);
            for property in passed {
                root.properties.retain(|p| p.name.text != property.name.text);
                root.properties.push(property);
            }
        }
        out.append(&mut body);
    }

    /// `value` with every parameter in it replaced.
    fn value(&mut self, value: &Value, given: &Use) -> Value {
        let kind = match &value.kind {
            ValueKind::Parameter(name) => {
                if let Some(known) = given.parameters.get(name) {
                    self.values += weight(known);
                    if self.values <= MOST_VALUES {
                        return known.clone();
                    }
                    if !self.full {
                        self.full = true;
                        self.faults.push(Fault::new(value.span, format!("more than {MOST_VALUES} values")));
                    }
                    return value.clone();
                }
                if !given.inside {
                    let fault = Fault::new(value.span, format!("`${name}` only means something in a component"));
                    self.faults.push(fault);
                }
                // Inside one, `check_parameters` reports it.
                return value.clone();
            }
            ValueKind::List(items) => ValueKind::List(items.iter().map(|v| self.value(v, given)).collect()),
            ValueKind::Call(name, items) => {
                ValueKind::Call(name.clone(), items.iter().map(|v| self.value(v, given)).collect())
            }
            other => other.clone(),
        };
        Value { kind, span: value.span }
    }

    /// Report every `$name` in the body that is no parameter.
    fn check_parameters(&mut self, component: &Component, node: &Node) {
        let mut values: Vec<&Value> =
            node.args.iter().chain(node.properties.iter().filter_map(|p| p.value.as_ref())).collect();
        while let Some(value) = values.pop() {
            match &value.kind {
                ValueKind::Parameter(name) if !component.parameters.iter().any(|(p, _)| p.text == *name) => {
                    let known = component.parameters.iter().map(|(p, _)| p.text.as_str());
                    self.faults.push(
                        Fault::new(value.span, format!("{} has no parameter `{name}`", component.name.text))
                            .maybe_help(did_you_mean(name, known)),
                    );
                }
                ValueKind::List(items) | ValueKind::Call(_, items) => values.extend(items),
                _ => {}
            }
        }
        node.children.iter().for_each(|child| self.check_parameters(component, child));
    }
}

fn has_slot(node: &Node) -> bool {
    node.name.text == SLOT || node.children.iter().any(has_slot)
}

/// How many levels of nodes are below this one.
fn height(node: &Node) -> usize {
    node.children.iter().map(|c| 1 + height(c)).max().unwrap_or(0)
}

/// How many values are in this one, itself included.
fn weight(value: &Value) -> usize {
    match &value.kind {
        ValueKind::List(items) | ValueKind::Call(_, items) => 1 + items.iter().map(weight).sum::<usize>(),
        _ => 1,
    }
}

fn size(node: &Node) -> usize {
    1 + node.children.iter().map(size).sum::<usize>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parse;

    fn run(source: &str) -> Result<Vec<Node>, Vec<String>> {
        let is_widget = |name: &str| name == "Stack" || name == "Label";
        expand(&parse(source).unwrap(), &is_widget).map_err(|f| f.into_iter().map(|f| f.message).collect())
    }

    #[test]
    fn fills_in_parameters_children_and_ids() {
        let nodes = run("component Field label hint=\"-\" {
                Stack { Label #name $label [$hint] $children }
            }
            component Two { Stack { Field \"a\" #first Field \"b\" #second grow=1 { Label } } }
            Two #both vertical")
        .unwrap();
        let ids = |n: &Node| n.ids.iter().map(|i| i.text.clone()).collect::<Vec<_>>();
        let two = &nodes[0];
        assert_eq!((two.name.text.as_str(), ids(two)), ("Stack", vec!["both".to_string()]));
        assert_eq!(two.properties[0].name.text, "vertical");
        let (first, second) = (&two.children[0], &two.children[1]);
        assert_eq!((ids(first), ids(second)), (vec!["both.first".into()], vec!["both.second".into()]));
        assert_eq!((first.children.len(), second.children.len()), (1, 2));
        assert_eq!(second.properties[0].name.text, "grow");
        let label = &second.children[0];
        assert_eq!(ids(label), ["both.second.name"]);
        assert_eq!(label.args[0].kind, ValueKind::Text("b".into()));
        assert!(matches!(&label.args[1].kind, ValueKind::List(l) if l[0].kind == ValueKind::Text("-".into())));
    }

    #[test]
    fn a_use_wins_over_the_body() {
        let nodes = run("component A { Label size=1 bold=true } A size=2").unwrap();
        let of: Vec<_> = nodes[0].properties.iter().map(|p| p.name.text.as_str()).collect();
        assert_eq!(of, ["bold", "size"]);
        assert_eq!(nodes[0].properties[1].value.as_ref().unwrap().kind, ValueKind::Number(2.0));
    }

    #[test]
    fn reports_wrong_uses() {
        for (source, message) in [
            ("component A { Label } component A { Label } A", "already a component"),
            ("component Label { Stack } Label", "already a widget"),
            ("component A x { Label $x } A", "A needs `x`"),
            ("component A x { Label $x } A 1 2", "takes 1 value"),
            ("component A x { Label $x } A 1 x=2", "given twice"),
            ("component A text { Label $txt } A 1", "no parameter `txt`"),
            ("component A text { Label $txt } Stack", "no parameter `txt`"),
            ("component A { Label } A { Label }", "takes no widgets"),
            ("Stack { Label $x }", "only means something in a component"),
            ("Stack { $children }", "only means something in a component"),
            ("component A { A } A", "inside itself"),
            ("component A { Stack { B } } component B { Stack { A } } B", "inside itself"),
        ] {
            let messages = run(source).expect_err(source);
            assert!(messages.iter().any(|m| m.contains(message)), "{source}: {messages:?}");
        }
    }

    /// Twenty short components that would make a million widgets, and more.
    #[test]
    fn stops_before_there_are_too_many() {
        let mut source = "component C0 { Label }".to_string();
        for i in 1..20 {
            source += &format!(" component C{i} {{ Stack {{ C{0} C{0} C{0} C{0} }} }}", i - 1);
        }
        assert!(run(&(source + " C19")).unwrap_err()[0].contains("more than 100000 widgets"));

        let mut source = "component D0 { Stack { $children } }".to_string();
        for i in 1..20 {
            source += &format!(" component D{i} {{ Stack {{ D{0} {{ $children $children }} }} }}", i - 1);
        }
        assert!(run(&(source + " D19 { Label }")).unwrap_err()[0].contains("more than 100000 widgets"));

        let deep = format!("component E0 {{ {}$children{} }}", "Stack {".repeat(50), "}".repeat(50));
        assert!(run(&(deep + " E0 { E0 { Label } }")).unwrap_err()[0].contains("inside each other"));

        let mut source = "component V0 x { Label $x }".to_string();
        for i in 1..40 {
            source += &format!(" component V{i} x {{ V{} [$x $x] }}", i - 1);
        }
        assert!(run(&(source + " V39 1")).unwrap_err()[0].contains("values"));
    }
}
