//! What can be written in a file: every widget with its properties, how each
//! is built, and what to tell people and tools about it. One table for all of
//! that, so the documentation can't differ from what works.

use std::any::{type_name, Any};
use std::collections::HashMap;
use std::marker::PhantomData;
use std::rc::Rc;

use limitless_ui::prelude::*;

use crate::build::Scope;
use crate::error::{Fault, Span};
use crate::event::Handler;
use crate::value::{FromValue, Type, Value};

/// A built widget, or a part of one (such as a `MenuItem`).
#[derive(Clone)]
pub struct Object {
    pub(crate) any: Rc<dyn Any>,
    pub(crate) widget: Option<Rc<dyn Widget>>,
}

impl Object {
    /// The widget itself, if it is a `T`.
    pub fn get<T: Clone + 'static>(&self) -> Option<T> {
        self.any.downcast_ref::<T>().cloned()
    }
}

/// Where something can stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Role {
    /// In a container, or as the root.
    Widget,
    /// At the top of the file, next to the root: shown when Rust says so.
    Overlay,
    /// Only in the widgets that take it, e.g. a `MenuItem` in a `Menu`.
    Part,
}

/// What can stand between a widget's `{` and `}`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ChildRule {
    Nothing,
    /// Any number of widgets.
    Widgets,
    /// One widget, or none.
    OneWidget,
    /// Any number of these.
    Parts(&'static [&'static str]),
}

/// The default of a child property that must be given.
pub(crate) const REQUIRED: &str = "required";

type New = Rc<dyn Fn(&[Value], &mut Scope, &[Box<dyn Widget>]) -> Result<Box<dyn Any>, Fault>>;
type Set = Rc<dyn Fn(&mut Box<dyn Any>, &Value, &mut Scope) -> Result<(), Fault>>;
type SetChild = Rc<dyn Fn(&dyn Any, &Object, &Value, &mut Scope) -> Result<(), Fault>>;
type SetCommon = Rc<dyn Fn(&dyn Widget, &Value, &mut Scope) -> Result<(), Fault>>;
type Add = Rc<dyn Fn(&mut Box<dyn Any>, &Object)>;
type ToWidget = fn(&dyn Any) -> Rc<dyn Widget>;
type Keep = Rc<dyn Fn(&dyn Any, &dyn Any)>;

#[derive(Clone)]
pub(crate) struct Constructor {
    /// Empty for the one used when none is named.
    pub name: &'static str,
    pub doc: &'static str,
    pub args: Vec<(&'static str, Type, bool)>,
    /// How many widgets it is made from.
    pub wraps: usize,
    pub new: New,
}

#[derive(Clone)]
pub(crate) struct Info {
    pub name: &'static str,
    pub default: &'static str,
    pub doc: &'static str,
    pub ty: Type,
}

#[derive(Clone)]
pub(crate) struct PropertyDef {
    pub info: Info,
    /// Can be given any number of times.
    pub repeats: bool,
    /// Set after the others and the children, so it is not undone by them.
    pub late: bool,
    pub set: Set,
    /// Copies what the user changed to the widget that replaces this one.
    pub keep: Option<Keep>,
    /// Other properties that say something about the same state.
    pub with: &'static [&'static str],
}

#[derive(Clone)]
pub(crate) struct WidgetDef {
    pub name: &'static str,
    pub doc: &'static str,
    pub role: Role,
    pub constructors: Vec<Constructor>,
    pub properties: Vec<PropertyDef>,
    pub children: ChildRule,
    pub add: Option<Add>,
    pub child_properties: Vec<(Info, SetChild)>,
    pub rust_only: Vec<(&'static str, &'static str)>,
    /// Like `PropertyDef::keep`, for what no property says.
    pub keep: Option<Keep>,
    pub to_widget: Option<ToWidget>,
}

/// The widgets and properties a file can use. `Registry::new` has all of
/// limitless-ui's; add your own with `widget` and `extend`:
///
/// ```
/// use limitless_dsl::{Registry, Ui};
/// use limitless_ui::prelude::*;
///
/// let mut registry = Registry::new();
/// registry
///     .widget::<Stat>("Price", "A price in euros.")
///     .new("title amount", |(title, amount): (String, f64)| Stat::new(title, format!("{amount:.2} €")))
///     .prop("change", "", "The change in percent.", Stat::delta);
/// let ui = Ui::parse_with(registry, r#"Price "Coffee" 2.5 change=4"#)?;
/// # Ok::<(), limitless_dsl::Error>(())
/// ```
#[derive(Clone)]
pub struct Registry {
    pub(crate) widgets: Vec<WidgetDef>,
    index: HashMap<&'static str, usize>,
    pub(crate) common: Vec<(Info, SetCommon)>,
}

impl Default for Registry {
    fn default() -> Self {
        Registry::new()
    }
}

impl Registry {
    /// With every widget of limitless-ui.
    pub fn new() -> Self {
        let mut registry = Registry::empty();
        crate::widgets::add_all(&mut registry);
        registry
    }

    /// With nothing in it.
    pub fn empty() -> Self {
        Registry { widgets: Vec::new(), index: HashMap::new(), common: Vec::new() }
    }

    /// Add a widget called `name` (with a capital), or replace the one that
    /// has that name. Say how it is made and what can be set with the
    /// returned `Def`.
    pub fn widget<T: Widget + Clone + 'static>(&mut self, name: &'static str, doc: &'static str) -> Def<'_, T> {
        self.define(name, doc, Role::Widget, Some(as_widget::<T>))
    }

    /// The same for something shown over the window, such as a `Dialog`: it
    /// stands at the top of the file, and Rust gets and shows it.
    pub fn overlay<T: Clone + 'static>(&mut self, name: &'static str, doc: &'static str) -> Def<'_, T> {
        self.define(name, doc, Role::Overlay, None)
    }

    /// The same for something that only goes into certain widgets, such as a
    /// `MenuItem` (see `Def::parts`).
    pub fn part<T: Clone + 'static>(&mut self, name: &'static str, doc: &'static str) -> Def<'_, T> {
        self.define(name, doc, Role::Part, None)
    }

    /// Add properties to the widget called `name`.
    ///
    /// Panics if there is none, or it is not a `T`.
    pub fn extend<T: Clone + 'static>(&mut self, name: &str) -> Def<'_, T> {
        let index = *self.index.get(name).unwrap_or_else(|| panic!("no widget is called `{name}`"));
        Def { def: &mut self.widgets[index], it: PhantomData }
    }

    /// Add a property that every widget has.
    pub fn common<V: FromValue + 'static>(
        &mut self,
        name: &'static str,
        default: &'static str,
        doc: &'static str,
        f: impl Fn(&dyn Widget, V) + 'static,
    ) {
        let set: SetCommon = Rc::new(move |widget, value, scope| {
            f(widget, V::from_value(value, scope)?);
            Ok(())
        });
        self.common.push((Info { name, default, doc, ty: V::ty() }, set));
    }

    fn define<T: Clone + 'static>(
        &mut self,
        name: &'static str,
        doc: &'static str,
        role: Role,
        to_widget: Option<ToWidget>,
    ) -> Def<'_, T> {
        debug_assert!(name.starts_with(char::is_uppercase), "`{name}` must start with a capital");
        let def = WidgetDef {
            name,
            doc,
            role,
            constructors: Vec::new(),
            properties: Vec::new(),
            children: ChildRule::Nothing,
            add: None,
            child_properties: Vec::new(),
            rust_only: Vec::new(),
            keep: None,
            to_widget,
        };
        let index = *self.index.entry(name).or_insert(self.widgets.len());
        match index < self.widgets.len() {
            true => self.widgets[index] = def,
            false => self.widgets.push(def),
        }
        Def { def: &mut self.widgets[index], it: PhantomData }
    }

    pub(crate) fn find(&self, name: &str) -> Option<&WidgetDef> {
        self.index.get(name).map(|i| &self.widgets[*i])
    }
}

fn as_widget<T: Widget + Clone + 'static>(any: &dyn Any) -> Rc<dyn Widget> {
    Rc::new(the::<T>(any).clone())
}

/// `any` as what its `Def` was made for.
fn the<T: 'static>(any: &dyn Any) -> &T {
    any.downcast_ref::<T>().unwrap_or_else(|| panic!("registered as another type than {}", type_name::<T>()))
}

/// Says how one widget is made and what can be set on it. See `Registry`.
pub struct Def<'a, T> {
    def: &'a mut WidgetDef,
    it: PhantomData<T>,
}

impl<T: Clone + 'static> Def<'_, T> {
    /// How it is made: `f` gets the values written without a name, in order.
    /// `args` names them, with spaces between; an `Option` can be left out.
    // Reads as what it stands for: the widget's own `new`.
    #[allow(clippy::new_ret_no_self, clippy::wrong_self_convention)]
    pub fn new<P: Params + 'static>(self, args: &'static str, f: impl Fn(P) -> T + 'static) -> Self {
        self.named("", "", args, f)
    }

    /// Another way it is made, asked for by a name after the widget's:
    /// `Stack vertical`.
    pub fn named<P: Params + 'static>(
        self,
        name: &'static str,
        doc: &'static str,
        args: &'static str,
        f: impl Fn(P) -> T + 'static,
    ) -> Self {
        self.wrap(name, doc, args, 0, move |values, _| f(values))
    }

    /// A way it is made that needs the widgets in it, `count` of them.
    pub fn wrap<P: Params + 'static>(
        self,
        name: &'static str,
        doc: &'static str,
        args: &'static str,
        count: usize,
        f: impl Fn(P, &[Box<dyn Widget>]) -> T + 'static,
    ) -> Self {
        self.fallible(name, doc, args, count, move |values, _, inside| Ok(f(values, inside)))
    }

    /// The same, when making it can fail (e.g. a file that is not there).
    pub(crate) fn fallible<P: Params + 'static>(
        self,
        name: &'static str,
        doc: &'static str,
        args: &'static str,
        count: usize,
        f: impl Fn(P, &[Value], &[Box<dyn Widget>]) -> Result<T, Fault> + 'static,
    ) -> Self {
        let args: Vec<_> = args.split_whitespace().zip(P::types()).map(|(name, (ty, opt))| (name, ty, opt)).collect();
        debug_assert_eq!(args.len(), P::types().len(), "every value of {} needs a name", self.def.name);
        let new: New = Rc::new(move |values, scope, inside| {
            Ok(Box::new(f(P::from_values(values, scope)?, values, inside)?) as Box<dyn Any>)
        });
        self.def.constructors.retain(|c| c.name != name);
        self.def.constructors.push(Constructor { name, doc, args, wraps: count, new });
        self
    }

    /// A property: a builder method, or any function that takes the widget
    /// and a value and gives the widget back. `default` is what holds without
    /// it, as it would be written (or in words; empty if there is nothing to
    /// say).
    pub fn prop<V: FromValue + 'static>(
        self,
        name: &'static str,
        default: &'static str,
        doc: &'static str,
        f: impl Fn(T, V) -> T + 'static,
    ) -> Self {
        self.add_property(name, default, doc, V::ty(), move |widget, value, scope| {
            Ok(f(widget, V::from_value(value, scope)?))
        })
    }

    /// A property that is set after the children are in and the other
    /// properties are set, in whatever order they are written.
    pub fn late<V: FromValue + 'static>(
        self,
        name: &'static str,
        default: &'static str,
        doc: &'static str,
        f: impl Fn(T, V) -> T + 'static,
    ) -> Self {
        let mut this = self.prop(name, default, doc, f);
        this.last().late = true;
        this
    }

    /// A property that can be given many times, each adding something.
    pub fn repeat<V: FromValue + 'static>(
        self,
        name: &'static str,
        doc: &'static str,
        f: impl Fn(T, V) -> T + 'static,
    ) -> Self {
        let mut this = self.prop(name, "", doc, f);
        this.last().repeats = true;
        this
    }

    /// A property without a value: its name alone.
    pub fn flag(self, name: &'static str, doc: &'static str, f: impl Fn(T) -> T + 'static) -> Self {
        self.add_property(name, "", doc, Type::Nothing, move |widget, _, _| Ok(f(widget)))
    }

    /// Something that happens: its value is the name of a handler given to
    /// `Ui::on`. `f` connects it.
    pub fn on(self, name: &'static str, doc: &'static str, f: impl Fn(&T, Handler) + 'static) -> Self {
        self.prop(name, "", doc, move |widget, handler: Handler| {
            f(&widget, handler);
            widget
        })
    }

    /// The property added last is something the user changes. When the file is
    /// loaded again, `f` copies it from the old widget (first) to the new one.
    pub fn keep(mut self, f: impl Fn(&T, &T) + 'static) -> Self {
        self.last().keep = Some(Rc::new(move |old, new| f(the(old), the(new))));
        self
    }

    /// The same, for a state that the properties `with` say something about
    /// too: a change to one of them in the file also wins over the user's.
    pub fn keep_with(self, with: &'static [&'static str], f: impl Fn(&T, &T) + 'static) -> Self {
        let mut this = self.keep(f);
        this.last().with = with;
        this
    }

    /// The same for something that is no property, such as how far a view is
    /// scrolled.
    pub fn keep_also(self, f: impl Fn(&T, &T) + 'static) -> Self {
        self.def.keep = Some(Rc::new(move |old, new| f(the(old), the(new))));
        self
    }

    /// It takes any number of widgets; `add` puts one in.
    pub fn children(self, add: impl Fn(&T, &dyn Widget) + 'static) -> Self {
        self.set_children(ChildRule::Widgets, move |parent, child| {
            if let Some(widget) = &child.widget {
                add(&parent, &**widget);
            }
            parent
        })
    }

    /// It takes one widget, or none; `set` puts it in.
    pub fn one_child(self, set: impl Fn(&T, &dyn Widget) + 'static) -> Self {
        let this = self.children(set);
        this.def.children = ChildRule::OneWidget;
        this
    }

    /// It takes any number of what is registered under `names`; `add` puts
    /// one in.
    pub fn parts(self, names: &'static [&'static str], add: impl Fn(T, &Object) -> T + 'static) -> Self {
        self.set_children(ChildRule::Parts(names), add)
    }

    /// A property its children get, e.g. the `dock` of what is in a
    /// `DockPanel`. `f` gets this widget, the child and the value.
    pub fn child<V: FromValue + 'static>(
        self,
        name: &'static str,
        default: &'static str,
        doc: &'static str,
        f: impl Fn(&T, &dyn Widget, V) + 'static,
    ) -> Self {
        self.child_part(name, default, doc, move |parent, child, value| {
            if let Some(widget) = &child.widget {
                f(parent, &**widget, value);
            }
        })
    }

    /// The same for children that are parts. If `default` is `REQUIRED`, it
    /// is a mistake to leave it out.
    pub(crate) fn child_part<V: FromValue + 'static>(
        self,
        name: &'static str,
        default: &'static str,
        doc: &'static str,
        f: impl Fn(&T, &Object, V) + 'static,
    ) -> Self {
        let set: SetChild = Rc::new(move |parent, child, value, scope| {
            f(the(parent), child, V::from_value(value, scope)?);
            Ok(())
        });
        self.def.child_properties.push((Info { name, default, doc, ty: V::ty() }, set));
        self
    }

    /// Say why the builder method `name` can't be used in a file.
    pub fn rust_only(self, name: &'static str, why: &'static str) -> Self {
        self.def.rust_only.push((name, why));
        self
    }

    fn last(&mut self) -> &mut PropertyDef {
        self.def.properties.last_mut().expect("follows a property")
    }

    fn add_property(
        self,
        name: &'static str,
        default: &'static str,
        doc: &'static str,
        ty: Type,
        f: impl Fn(T, &Value, &mut Scope) -> Result<T, Fault> + 'static,
    ) -> Self {
        let set: Set = Rc::new(move |any, value, scope| {
            // Builder methods take the widget and give it back.
            *any = Box::new(f(the::<T>(&**any).clone(), value, scope)?);
            Ok(())
        });
        self.def.properties.retain(|p| p.info.name != name);
        let info = Info { name, default, doc, ty };
        self.def.properties.push(PropertyDef { info, repeats: false, late: false, set, keep: None, with: &[] });
        self
    }

    fn set_children(self, rule: ChildRule, add: impl Fn(T, &Object) -> T + 'static) -> Self {
        self.def.children = rule;
        self.def.add = Some(Rc::new(move |any, child| *any = Box::new(add(the::<T>(&**any).clone(), child))));
        self
    }
}

/// The values a widget is made from: a tuple of up to four things.
pub trait Params: Sized {
    /// The type of each, and whether it can be left out.
    fn types() -> Vec<(Type, bool)>;
    /// `values` has at most as many as `types`, and all that are needed.
    fn from_values(values: &[Value], scope: &mut Scope) -> Result<Self, Fault>;
}

macro_rules! params {
    ($(($($t:ident $i:tt),*))*) => {$(
        impl<$($t: FromValue),*> Params for ($($t,)*) {
            fn types() -> Vec<(Type, bool)> {
                vec![$(($t::ty(), $t::left_out().is_some())),*]
            }

            #[allow(unused_variables)]
            fn from_values(values: &[Value], scope: &mut Scope) -> Result<Self, Fault> {
                Ok(($(match values.get($i) {
                    Some(value) => $t::from_value(value, scope)?,
                    None => $t::left_out().ok_or_else(|| Fault::new(Span::default(), "a value is missing"))?,
                },)*))
            }
        }
    )*};
}
params!(() (A 0) (A 0, B 1) (A 0, B 1, C 2) (A 0, B 1, C 2, D 3));
