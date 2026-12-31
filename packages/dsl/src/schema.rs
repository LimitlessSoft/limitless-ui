//! What can be written in a file, as data: for documentation, editors and AI
//! tools.

use std::collections::BTreeMap;

use crate::registry::{ChildRule, Constructor, Info, Registry, Role, WidgetDef};
use crate::value::Type;

/// Everything a file can use. See `schema`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Schema {
    pub widgets: Vec<WidgetInfo>,
    /// What every widget has besides its own properties.
    pub common: Vec<PropertyInfo>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct WidgetInfo {
    pub name: &'static str,
    pub doc: &'static str,
    pub role: Role,
    pub constructors: Vec<ConstructorInfo>,
    pub properties: Vec<PropertyInfo>,
    /// What can stand in its braces. A constructor may ask for something else
    /// (`ConstructorInfo::children`). A `Tooltip` can stand in every widget.
    pub children: ChildRule,
    /// Properties for the widgets in it, e.g. `dock` for what is in a
    /// `DockPanel`.
    pub child_properties: Vec<PropertyInfo>,
    /// Builder methods that only Rust can call, and why.
    pub rust_only: Vec<(&'static str, &'static str)>,
}

/// A way to make a widget: `Label "text"`, or with a name `Label link "text"`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ConstructorInfo {
    /// What to write after the widget's name; empty if nothing.
    pub name: &'static str,
    pub doc: &'static str,
    /// The values it takes, in order, without their names.
    pub values: Vec<ArgInfo>,
    /// How many widgets must stand in its braces, if it is made from those.
    pub children: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ArgInfo {
    /// Only for documentation.
    pub name: &'static str,
    pub ty: Type,
    pub optional: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PropertyInfo {
    pub name: &'static str,
    pub ty: Type,
    /// What holds without it, as written or in words; empty if there is
    /// nothing to say, `required` if it can't be left out.
    pub default: &'static str,
    pub doc: &'static str,
    /// Whether it can be given more than once.
    pub repeats: bool,
}

/// Everything a file can use without widgets of the app's own.
pub fn schema() -> Schema {
    Registry::new().schema()
}

impl PropertyInfo {
    fn new(info: &Info, repeats: bool) -> Self {
        PropertyInfo { name: info.name, ty: info.ty.clone(), default: info.default, doc: info.doc, repeats }
    }
}

impl WidgetInfo {
    fn new(def: &WidgetDef) -> Self {
        let constructor = |c: &Constructor| ConstructorInfo {
            name: c.name,
            doc: c.doc,
            values: c
                .args
                .iter()
                .map(|(name, ty, optional)| ArgInfo { name, ty: ty.clone(), optional: *optional })
                .collect(),
            children: c.wraps,
        };
        WidgetInfo {
            name: def.name,
            doc: def.doc,
            role: def.role,
            constructors: def.constructors.iter().map(constructor).collect(),
            properties: def.properties.iter().map(|p| PropertyInfo::new(&p.info, p.repeats)).collect(),
            children: def.children.clone(),
            child_properties: def.child_properties.iter().map(|(info, _)| PropertyInfo::new(info, false)).collect(),
            rust_only: def.rust_only.clone(),
        }
    }
}

impl Registry {
    /// Everything a file can use with this registry.
    pub fn schema(&self) -> Schema {
        Schema {
            widgets: self.widgets.iter().map(WidgetInfo::new).collect(),
            common: self.common.iter().map(|(info, _)| PropertyInfo::new(info, false)).collect(),
        }
    }
}

impl Schema {
    pub fn widget(&self, name: &str) -> Option<&WidgetInfo> {
        self.widgets.iter().find(|w| w.name == name)
    }

    /// Every type with a fixed set of names, such as `ButtonVariant`, and
    /// those names.
    pub fn enums(&self) -> BTreeMap<&'static str, &'static [&'static str]> {
        let mut enums = BTreeMap::new();
        let mut add = |ty: &Type| {
            ty.visit(&mut |ty| {
                if let Type::Enum { name, values } = ty {
                    enums.insert(*name, *values);
                }
            })
        };
        for widget in &self.widgets {
            widget.constructors.iter().flat_map(|c| &c.values).for_each(|v| add(&v.ty));
            widget.properties.iter().chain(&widget.child_properties).for_each(|p| add(&p.ty));
        }
        self.common.iter().for_each(|p| add(&p.ty));
        enums
    }

    /// The same as JSON. Types are written as in the documentation; the names
    /// an enum takes are under `enums`.
    pub fn to_json(&self) -> String {
        let mut json = Json::default();
        json.open('{');
        json.key("widgets");
        json.open('[');
        self.widgets.iter().for_each(|w| w.write(&mut json));
        json.close(']');
        json.key("common_properties");
        properties(&mut json, &self.common);
        json.key("enums");
        json.open('{');
        for (name, values) in self.enums() {
            json.key(name);
            json.texts(values);
        }
        json.close('}');
        json.close('}');
        json.out
    }
}

impl WidgetInfo {
    fn write(&self, json: &mut Json) {
        json.open('{');
        json.field("name", self.name);
        json.field("doc", self.doc);
        json.field(
            "role",
            match self.role {
                Role::Widget => "widget",
                Role::Overlay => "overlay",
                Role::Part => "part",
            },
        );
        json.key("constructors");
        json.open('[');
        for c in &self.constructors {
            json.open('{');
            json.field("name", c.name);
            json.field("doc", c.doc);
            json.key("values");
            json.open('[');
            for value in &c.values {
                json.open('{');
                json.field("name", value.name);
                json.field("type", &value.ty.to_string());
                json.raw("optional", value.optional);
                json.close('}');
            }
            json.close(']');
            json.raw("children", c.children);
            json.close('}');
        }
        json.close(']');
        json.key("properties");
        properties(json, &self.properties);
        json.key("children");
        match &self.children {
            ChildRule::Nothing => json.text("nothing"),
            ChildRule::Widgets => json.text("widgets"),
            ChildRule::OneWidget => json.text("one widget"),
            ChildRule::Parts(names) => json.texts(names),
        }
        json.key("child_properties");
        properties(json, &self.child_properties);
        json.key("rust_only");
        json.open('{');
        self.rust_only.iter().for_each(|(name, why)| json.field(name, why));
        json.close('}');
        json.close('}');
    }
}

fn properties(json: &mut Json, properties: &[PropertyInfo]) {
    json.open('[');
    for p in properties {
        json.open('{');
        json.field("name", p.name);
        json.field("type", &p.ty.to_string());
        json.field("default", p.default);
        json.field("doc", p.doc);
        json.raw("repeats", p.repeats);
        json.close('}');
    }
    json.close(']');
}

/// Writes JSON, putting the commas in.
#[derive(Default)]
struct Json {
    out: String,
}

impl Json {
    fn comma(&mut self) {
        if !self.out.is_empty() && !self.out.ends_with(['{', '[', ':']) {
            self.out.push(',');
        }
    }

    fn open(&mut self, bracket: char) {
        self.comma();
        self.out.push(bracket);
    }

    fn close(&mut self, bracket: char) {
        self.out.push(bracket);
    }

    fn text(&mut self, text: &str) {
        self.comma();
        self.out.push('"');
        for c in text.chars() {
            match c {
                '"' => self.out.push_str("\\\""),
                '\\' => self.out.push_str("\\\\"),
                '\n' => self.out.push_str("\\n"),
                c if c < ' ' => self.out.push_str(&format!("\\u{:04x}", c as u32)),
                c => self.out.push(c),
            }
        }
        self.out.push('"');
    }

    fn texts(&mut self, texts: &[&str]) {
        self.open('[');
        texts.iter().for_each(|t| self.text(t));
        self.close(']');
    }

    fn key(&mut self, key: &str) {
        self.text(key);
        self.out.push(':');
    }

    fn field(&mut self, key: &str, value: &str) {
        self.key(key);
        self.text(value);
    }

    /// A number or `true`/`false`.
    fn raw(&mut self, key: &str, value: impl std::fmt::Display) {
        self.key(key);
        self.out.push_str(&value.to_string());
    }
}
