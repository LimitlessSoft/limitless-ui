//! Turns a parsed file into widgets, with the help of a `Registry`.

use std::any::Any;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use limitless_ui::prelude::*;

use crate::error::{did_you_mean, Fault, Span};
use crate::expand::expand;
use crate::parse::{File, Name, Node, Property};
use crate::registry::{ChildRule, Constructor, Object, PropertyDef, Registry, Role, WidgetDef, REQUIRED};
use crate::ui::Inner;
use crate::value::{count, FromValue, Type, Value, ValueKind};
use crate::widgets::WRITTEN;

/// What `FromValue` may need to know besides the value.
pub struct Scope {
    pub(crate) ui: Weak<Inner>,
    /// What the paths in the file start from.
    pub(crate) folder: PathBuf,
    /// The id of the widget being built.
    pub(crate) id: Option<Rc<str>>,
    /// Every handler the file names, and where.
    pub(crate) handlers: Vec<(String, Span)>,
    pub(crate) menus: HashMap<String, Menu>,
}

/// A widget with an id.
pub(crate) struct Entry {
    pub object: Object,
    /// Without its children.
    pub node: Node,
}

#[derive(Default)]
pub(crate) struct Built {
    pub root: Option<Object>,
    pub entries: HashMap<String, Entry>,
    /// The first of what is shown over the window.
    pub first: Option<Object>,
    pub handlers: Vec<(String, Span)>,
}

/// The part of hover text, which every widget takes.
pub(crate) const TOOLTIP: &str = "Tooltip";

struct Builder<'a> {
    registry: &'a Registry,
    components: Vec<&'a str>,
    scope: Scope,
    faults: Vec<Fault>,
    entries: HashMap<String, Entry>,
}

pub(crate) fn build(file: &File, registry: &Registry, scope: Scope) -> Result<Built, Vec<Fault>> {
    let mut nodes = expand(file, &|name| registry.find(name).is_some())?;
    let components = file.components.iter().map(|c| c.name.text.as_str()).collect();
    let mut builder = Builder { registry, components, scope, faults: Vec::new(), entries: HashMap::new() };
    // Menus first, for the widgets that name one; the root last.
    let order = |node: &Node| match registry.find(&node.name.text) {
        Some(def) if def.name == "Menu" => 0,
        Some(def) if def.role == Role::Overlay => 1,
        _ => 2,
    };
    nodes.sort_by_key(order);

    let (mut root, mut overlays) = (None, Vec::new());
    let mut has_root = false;
    if nodes.is_empty() {
        builder.faults.push(Fault::new(Span::default(), "there is no widget in this file"));
    }
    for node in nodes {
        let overlay = order(&node) < 2;
        if !overlay && std::mem::replace(&mut has_root, true) {
            builder.faults.push(
                Fault::new(node.name.span, "a file has one widget at the top")
                    .help("put several in a Stack or another container"),
            );
        }
        let start = node.name.span.start;
        let object = builder.node(node, None).map(|(object, _)| object);
        if overlay {
            overlays.push((start, object));
        } else {
            root = object;
        }
    }
    let first = overlays.into_iter().min_by_key(|(start, _)| *start).and_then(|(_, object)| object);
    match builder.faults.is_empty() {
        true => Ok(Built { root, first, entries: builder.entries, handlers: builder.scope.handlers }),
        false => Err(builder.faults),
    }
}

/// `a`, `an`: "a Button", "an Alert".
fn article(name: &str) -> String {
    let an = name.starts_with(['A', 'E', 'I', 'O']);
    format!("{} {name}", if an { "an" } else { "a" })
}

impl Builder<'_> {
    fn fault(&mut self, span: Span, message: impl Into<String>, help: Option<String>) {
        self.faults.push(Fault::new(span, message).maybe_help(help));
    }

    /// Build `node`, which is in a `parent` or at the top. Returns it with
    /// the properties that its parent has to set; nothing after a fault that
    /// leaves nothing to go on with.
    fn node(&mut self, node: Node, parent: Option<&WidgetDef>) -> Option<(Object, Vec<Property>)> {
        let registry = self.registry;
        let name = &node.name;
        let Some(def) = registry.find(&name.text) else {
            let known = registry.widgets.iter().map(|w| w.name).chain(self.components.iter().copied());
            let help = did_you_mean(&name.text, known);
            self.fault(name.span, format!("there is no widget called {}", name.text), help);
            return None;
        };
        self.check_place(def, name, parent);
        for (info, _) in parent.iter().flat_map(|p| &p.child_properties).filter(|(info, _)| info.default == REQUIRED) {
            if def.name != TOOLTIP && !node.properties.iter().any(|p| p.name.text == info.name) {
                let message =
                    format!("{} in {} needs `{}`", article(def.name), article(parent.unwrap().name), info.name);
                self.fault(name.span, message, Some(format!("write `{}=` and its {}", info.name, info.ty)));
            }
        }

        let constructor = self.constructor(def, &node);
        let tooltip = |c: &Node| c.name.text == TOOLTIP && def.name != TOOLTIP;
        let (tooltips, inside): (Vec<Node>, Vec<Node>) = node.children.iter().cloned().partition(tooltip);
        self.check_count(def, constructor, name, &inside);
        let mut children = Vec::new();
        let mut complete = true;
        for child in inside {
            match self.node(child, Some(def)) {
                Some(child) => children.push(child),
                None => complete = false,
            }
        }
        let tooltips: Vec<_> = tooltips.into_iter().filter_map(|t| self.node(t, Some(def))).collect();

        self.scope.id = node.ids.last().map(|id| id.text.as_str().into());
        let wraps = constructor.map_or(0, |c| c.wraps);
        let any = match constructor {
            Some(c) if complete || wraps == 0 => self.construct(def, c, &node, &children),
            _ => None,
        };
        // Without the widget, still look for mistakes in the properties.
        let (early, late, passed) = self.sort_properties(def, constructor, &node, parent);
        let mut any = any?;
        for (property, value) in early {
            self.set(property, &mut any, &value);
        }
        for (child, properties) in &children {
            if wraps == 0 {
                if let Some(add) = &def.add {
                    add(&mut any, child);
                }
            }
            for property in properties {
                self.set_child_property(def, &*any, child, property);
            }
        }
        for (property, value) in late {
            self.set(property, &mut any, &value);
        }

        let widget = def.to_widget.map(|f| f(&*any));
        let object = Object { any: any.into(), widget };
        if let Some(widget) = &object.widget {
            for (tooltip, _) in tooltips {
                if let Some(tooltip) = tooltip.get::<Tooltip>() {
                    tooltip.attach_to(&**widget);
                }
            }
        }
        self.set_common(def, &object, &node, &passed);
        self.remember(&object, node);
        Some((object, passed))
    }

    /// Whether a `def` may stand in a `parent`, or at the top.
    fn check_place(&mut self, def: &WidgetDef, name: &Name, parent: Option<&WidgetDef>) {
        let me = article(def.name);
        if def.name == TOOLTIP {
            if parent.is_none_or(|p| p.to_widget.is_none()) {
                self.fault(name.span, "a Tooltip goes in the widget it is for", None);
            }
            return;
        }
        let Some(parent) = parent else {
            if def.role == Role::Part {
                let help = self.takers(def);
                self.fault(name.span, format!("{me} can't stand alone"), help);
            }
            return;
        };
        match &parent.children {
            ChildRule::Parts(names) if names.contains(&def.name) => {}
            ChildRule::Parts(names) => {
                let message = format!("{me} can't be in {}", article(parent.name));
                self.fault(name.span, message, Some(format!("it takes {}", names.join(", "))));
            }
            _ if def.role == Role::Overlay => {
                let help = "it goes at the top of the file, beside the root widget; show it from Rust";
                self.fault(name.span, format!("{me} can't be in another widget"), Some(help.into()));
            }
            _ if def.role == Role::Part => {
                let help = self.takers(def);
                self.fault(name.span, format!("{me} can't be in {}", article(parent.name)), help);
            }
            _ => {}
        }
    }

    /// "it goes in a Menu".
    fn takers(&self, part: &WidgetDef) -> Option<String> {
        let takes = |w: &&WidgetDef| matches!(&w.children, ChildRule::Parts(names) if names.contains(&part.name));
        let names: Vec<String> = self.registry.widgets.iter().filter(takes).map(|w| article(w.name)).collect();
        (!names.is_empty()).then(|| format!("it goes in {}", names.join(" or ")))
    }

    /// The way of making it that `node` asks for by name, or the usual one.
    fn constructor<'d>(&mut self, def: &'d WidgetDef, node: &Node) -> Option<&'d Constructor> {
        let mut found: Option<&Constructor> = None;
        for property in node.properties.iter().filter(|p| p.value.is_none()) {
            let named = def.constructors.iter().find(|c| !c.name.is_empty() && c.name == property.name.text);
            let Some(named) = named else { continue };
            if let Some(first) = found {
                let message = format!("{} can't be both `{}` and `{}`", def.name, first.name, named.name);
                self.fault(property.name.span, message, None);
            }
            found = found.or(Some(named));
        }
        let found = found.or_else(|| def.constructors.iter().find(|c| c.name.is_empty()));
        if found.is_none() {
            let ways: Vec<String> = def.constructors.iter().map(|c| format!("`{} {}`", def.name, c.name)).collect();
            let help = (!ways.is_empty()).then(|| format!("write {}", ways.join(" or ")));
            self.fault(node.name.span, format!("which kind of {}?", def.name), help);
        }
        found
    }

    fn check_count(&mut self, def: &WidgetDef, constructor: Option<&Constructor>, name: &Name, inside: &[Node]) {
        let Some(constructor) = constructor else { return };
        let several = || Some("put several in a Stack or another container".to_string());
        if constructor.wraps > 0 {
            if inside.len() < constructor.wraps {
                let message = format!("{} needs {} in it", def.name, count(constructor.wraps, "widget"));
                self.fault(name.span, message, Some("put it between `{` and `}` after the properties".into()));
            } else if let Some(extra) = inside.get(constructor.wraps) {
                let message = format!("{} takes only {}", def.name, count(constructor.wraps, "widget"));
                self.fault(extra.name.span, message, several());
            }
            return;
        }
        match (&def.children, inside) {
            (ChildRule::Nothing, [first, ..]) => {
                self.fault(first.name.span, format!("{} takes no widgets", def.name), None);
            }
            (ChildRule::OneWidget, [_, second, ..]) => {
                self.fault(second.name.span, format!("{} takes only 1 widget", def.name), several());
            }
            _ => {}
        }
    }

    fn construct(
        &mut self,
        def: &WidgetDef,
        constructor: &Constructor,
        node: &Node,
        children: &[(Object, Vec<Property>)],
    ) -> Option<Box<dyn Any>> {
        let args = &constructor.args;
        if let Some(extra) = node.args.get(args.len()) {
            let takes = count(args.len(), "value");
            let message = format!("{} takes {takes} without a name", def.name);
            self.fault(extra.span, message, Some(usage(def, constructor)));
            return None;
        }
        if let Some((name, ty, _)) = args.iter().skip(node.args.len()).find(|(_, _, optional)| !optional) {
            let message = format!("{} needs its {name} ({ty})", def.name);
            self.fault(node.name.span, message, Some(usage(def, constructor)));
            return None;
        }
        let widgets: Vec<Box<dyn Widget>> =
            children.iter().filter_map(|(child, _)| child.widget.as_ref().map(|w| w.clone_box())).collect();
        if constructor.wraps > 0 && widgets.len() != constructor.wraps {
            return None;
        }
        match (constructor.new)(&node.args, &mut self.scope, &widgets) {
            Ok(any) => Some(any),
            Err(fault) => {
                self.faults.push(fault);
                None
            }
        }
    }

    /// Which properties to set before the children are in, which after, and
    /// which are for the parent. Faults for those that are none of these.
    #[allow(clippy::type_complexity)]
    fn sort_properties<'d>(
        &mut self,
        def: &'d WidgetDef,
        constructor: Option<&Constructor>,
        node: &Node,
        parent: Option<&WidgetDef>,
    ) -> (Vec<(&'d PropertyDef, Value)>, Vec<(&'d PropertyDef, Value)>, Vec<Property>) {
        let (mut early, mut late, mut passed) = (Vec::new(), Vec::new(), Vec::new());
        for (i, property) in node.properties.iter().enumerate() {
            let name = &property.name;
            let own = def.properties.iter().find(|p| p.info.name == name.text);
            let is_constructor = |c: &Constructor| !c.name.is_empty() && c.name == name.text;
            if own.is_none() && def.constructors.iter().any(is_constructor) {
                if let Some(value) = &property.value {
                    let help = format!("write just `{}`", name.text);
                    self.fault(value.span, format!("`{}` takes no value", name.text), Some(help));
                }
                continue;
            }
            let given = node.properties[..i].iter().any(|p| p.name.text == name.text);
            if given && !own.is_some_and(|p| p.repeats) {
                self.fault(name.span, format!("`{}` is given twice", name.text), None);
                continue;
            }
            let is = |n: &str| n == name.text;
            if let Some(own) = own {
                if let Some(value) = self.value_of(property, &own.info.ty) {
                    if own.late { &mut late } else { &mut early }.push((own, value));
                }
            } else if parent.is_some_and(|p| p.child_properties.iter().any(|(info, _)| is(info.name))) {
                passed.push(property.clone());
            } else if def.to_widget.is_none() || !self.registry.common.iter().any(|(info, _)| is(info.name)) {
                self.unknown_property(def, constructor, property, parent);
            }
        }
        (early, late, passed)
    }

    /// The value of `property`, or what its name alone means.
    fn value_of(&mut self, property: &Property, ty: &Type) -> Option<Value> {
        let name = &property.name;
        match (&property.value, ty) {
            (Some(value), Type::Nothing) => {
                let help = format!("write just `{}`", name.text);
                self.fault(value.span, format!("`{}` takes no value", name.text), Some(help));
                None
            }
            (Some(value), _) => Some(value.clone()),
            (None, Type::Nothing | Type::Bool) => Some(Value { kind: ValueKind::Bool(true), span: name.span }),
            (None, _) => {
                let help = format!("write `{}=` and a value", name.text);
                self.fault(name.span, format!("`{}` needs a value ({ty})", name.text), Some(help));
                None
            }
        }
    }

    fn unknown_property(
        &mut self,
        def: &WidgetDef,
        constructor: Option<&Constructor>,
        property: &Property,
        parent: Option<&WidgetDef>,
    ) {
        let name = &property.name.text;
        let span = property.name.span;
        let message = format!("{} has no property `{name}`", def.name);
        if let Some((_, why)) = def.rust_only.iter().find(|(n, _)| n == name) {
            let help = format!("give the widget an id and call `{name}` from Rust");
            let help = (*why != WRITTEN).then_some(help);
            return self.fault(span, format!("`{name}` is no property: it {why}"), help);
        }
        if let Some(c) = constructor.filter(|c| c.args.iter().any(|(arg, _, _)| arg == name)) {
            let message = format!("the {name} of {} goes without a name", article(def.name));
            return self.fault(span, message, Some(usage(def, c)));
        }
        let of_child = |w: &&WidgetDef| w.child_properties.iter().any(|(info, _)| info.name == name);
        if let Some(other) = self.registry.widgets.iter().find(of_child) {
            let help = format!("`{name}` is for what is in {}", article(other.name));
            return self.fault(span, message, Some(help));
        }
        let own = def.properties.iter().map(|p| p.info.name);
        let named = def.constructors.iter().map(|c| c.name).filter(|n| !n.is_empty());
        let parents = parent.into_iter().flat_map(|p| p.child_properties.iter().map(|(info, _)| info.name));
        let common = self.registry.common.iter().map(|(info, _)| info.name);
        self.fault(span, message, did_you_mean(name, own.chain(named).chain(parents).chain(common)));
    }

    fn set(&mut self, property: &PropertyDef, any: &mut Box<dyn Any>, value: &Value) {
        if let Err(fault) = (property.set)(any, value, &mut self.scope) {
            self.faults.push(fault);
        }
    }

    /// Set a property that `child` was given for its parent.
    fn set_child_property(&mut self, def: &WidgetDef, parent: &dyn Any, child: &Object, property: &Property) {
        let Some((info, set)) = def.child_properties.iter().find(|(info, _)| info.name == property.name.text) else {
            return;
        };
        let Some(value) = self.value_of(property, &info.ty) else { return };
        if let Err(fault) = set(parent, child, &value, &mut self.scope) {
            self.faults.push(fault);
        }
    }

    /// Set what every widget has, unless it or its parent has something else
    /// by that name.
    fn set_common(&mut self, def: &WidgetDef, object: &Object, node: &Node, passed: &[Property]) {
        let Some(widget) = &object.widget else { return };
        let registry = self.registry;
        for property in &node.properties {
            let name = &property.name.text;
            if def.properties.iter().any(|p| p.info.name == name) || passed.iter().any(|p| p.name.text == *name) {
                continue;
            }
            let Some((info, set)) = registry.common.iter().find(|(info, _)| info.name == name) else { continue };
            let Some(value) = self.value_of(property, &info.ty) else { continue };
            if let Err(fault) = set(&**widget, &value, &mut self.scope) {
                self.faults.push(fault);
            }
        }
    }

    fn remember(&mut self, object: &Object, node: Node) {
        for id in &node.ids {
            if let Some(menu) = object.get::<Menu>() {
                self.scope.menus.insert(id.text.clone(), menu);
            }
            let entry = Entry { object: object.clone(), node: Node { children: Vec::new(), ..node.clone() } };
            if self.entries.insert(id.text.clone(), entry).is_some() {
                // The ids in a component start with the id of its use.
                let help = "ids are unique; give each use of a component an id, for the ids in it to start with";
                self.fault(id.span, format!("there is already an id `{}`", id.text), Some(help.into()));
            }
        }
    }
}

/// "write `Slider <min> <max>`".
fn usage(def: &WidgetDef, constructor: &Constructor) -> String {
    let mut words = vec![def.name.to_string()];
    words.extend((!constructor.name.is_empty()).then(|| constructor.name.to_string()));
    words.extend(constructor.args.iter().map(|(name, ty, _)| {
        let ty = if let Type::Optional(ty) = ty { ty } else { ty };
        match ty {
            Type::Text | Type::File => format!("\"{name}\""),
            Type::List(_) => format!("[{name}]"),
            _ => format!("<{name}>"),
        }
    }));
    format!("write `{}`", words.join(" "))
}

/// The id of a menu at the top of the file.
impl FromValue for Menu {
    fn ty() -> Type {
        Type::Menu
    }

    fn from_value(value: &Value, scope: &mut Scope) -> Result<Self, Fault> {
        let ValueKind::Name(id) = &value.kind else {
            return Err(value.wrong::<Self>().help("write the id of a Menu at the top of the file, without the `#`"));
        };
        scope.menus.get(id).cloned().ok_or_else(|| {
            Fault::new(value.span, format!("there is no menu with the id `{id}`"))
                .help(format!("add `Menu #{id} {{ .. }}` at the top of the file"))
                .maybe_help(did_you_mean(id, scope.menus.keys().map(String::as_str)))
        })
    }
}
