//! What a handler is called with.

use std::any::Any;
use std::rc::{Rc, Weak};

use limitless_ui::prelude::{Color, ColorPicker, Date, Time};

use crate::build::Scope;
use crate::error::Fault;
use crate::ui::{Inner, Ui};
use crate::value::{FromValue, Type, Value, ValueKind};

/// Something that comes with an event, such as the row that was clicked.
#[derive(Clone)]
#[non_exhaustive]
pub enum Arg {
    Nothing,
    Bool(bool),
    Number(f64),
    Text(String),
    /// Anything else, e.g. a `TreeId`. Get it with `Event::get`.
    Other(Rc<dyn Any>),
}

impl Arg {
    pub fn other(value: impl Any) -> Self {
        Arg::Other(Rc::new(value))
    }
}

macro_rules! arg_from {
    ($($ty:ty: $v:ident => $arg:expr),* $(,)?) => {$(
        impl From<$ty> for Arg {
            fn from($v: $ty) -> Arg {
                $arg
            }
        }
    )*};
}
arg_from!(
    bool: v => Arg::Bool(v),
    f32: v => Arg::Number(v.into()),
    f64: v => Arg::Number(v),
    i32: v => Arg::Number(v.into()),
    u32: v => Arg::Number(v.into()),
    usize: v => Arg::Number(v as f64),
    &str: v => Arg::Text(v.to_string()),
    String: v => Arg::Text(v),
    Date: v => Arg::Text(v.to_string()),
    Time: v => Arg::Text(v.to_string()),
    Color: v => Arg::Text(ColorPicker::hex(v, v.a != 255)),
);

impl<T: Into<Arg>> From<Option<T>> for Arg {
    fn from(v: Option<T>) -> Arg {
        v.map_or(Arg::Nothing, Into::into)
    }
}

/// What happened: which widget it was, and what comes with it. See
/// `Ui::on_event`.
pub struct Event {
    pub(crate) id: Option<Rc<str>>,
    pub(crate) sender: Option<Box<dyn Any>>,
    pub(crate) args: Vec<Arg>,
}

impl Event {
    /// The id of the widget, if it has one.
    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    /// The widget itself, if it is a `T`. `None` for what is no widget, such
    /// as a `MenuItem`.
    pub fn widget<T: Clone + 'static>(&self) -> Option<T> {
        self.sender.as_ref()?.downcast_ref::<T>().cloned()
    }

    /// What comes with the event, in the order the property's documentation
    /// names it.
    pub fn args(&self) -> &[Arg] {
        &self.args
    }

    pub fn bool(&self, i: usize) -> Option<bool> {
        match self.args.get(i)? {
            Arg::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn number(&self, i: usize) -> Option<f64> {
        match self.args.get(i)? {
            Arg::Number(n) => Some(*n),
            _ => None,
        }
    }

    /// A number that counts something: a row, a tab.
    pub fn index(&self, i: usize) -> Option<usize> {
        self.number(i).map(|n| n as usize)
    }

    pub fn text(&self, i: usize) -> Option<&str> {
        match self.args.get(i)? {
            Arg::Text(t) => Some(t),
            _ => None,
        }
    }

    /// Something with a type of its own, e.g. a `TreeId`.
    pub fn get<T: Clone + 'static>(&self, i: usize) -> Option<T> {
        match self.args.get(i)? {
            Arg::Other(v) => v.downcast_ref::<T>().cloned(),
            _ => None,
        }
    }
}

/// Runs what the app gave `Ui::on` for one name. What an `on_click=save`
/// becomes; see `Def::on`.
#[derive(Clone)]
pub struct Handler {
    name: Rc<str>,
    id: Option<Rc<str>>,
    // Not a `Ui`: the widgets that hold this are held by it.
    ui: Weak<Inner>,
}

impl Handler {
    /// Tell the app, with the widget it happened to and what comes with it.
    pub fn run<T: Clone + 'static>(&self, sender: &T, args: impl IntoIterator<Item = Arg>) {
        self.send(Some(Box::new(sender.clone())), args.into_iter().collect());
    }

    /// The same without a widget.
    pub fn run_alone(&self, args: impl IntoIterator<Item = Arg>) {
        self.send(None, args.into_iter().collect());
    }

    fn send(&self, sender: Option<Box<dyn Any>>, args: Vec<Arg>) {
        if let Some(ui) = self.ui.upgrade() {
            Ui(ui).call(&self.name, &Event { id: self.id.clone(), sender, args });
        }
    }
}

impl FromValue for Handler {
    fn ty() -> Type {
        Type::Handler
    }

    fn from_value(value: &Value, scope: &mut Scope) -> Result<Self, Fault> {
        match &value.kind {
            ValueKind::Name(name) => {
                scope.handlers.push((name.clone(), value.span));
                Ok(Handler { name: name.as_str().into(), id: scope.id.clone(), ui: scope.ui.clone() })
            }
            ValueKind::Text(name) => {
                Err(value.wrong::<Self>().help(format!("write its name without quotes: `{}`", name.escape_debug())))
            }
            _ => Err(value.wrong::<Self>().help("write the name given to `Ui::on`")),
        }
    }
}
