//! What stands after a `=`, and turning it into what a Rust method takes.

use std::fmt;
use std::time::Duration;

use limitless_ui::prelude::*;

use crate::build::Scope;
use crate::error::{did_you_mean, Fault, Span};

/// A value in the source.
#[derive(Clone, Debug)]
pub struct Value {
    pub kind: ValueKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ValueKind {
    /// `"text"`.
    Text(String),
    /// `12.5`. Always finite.
    Number(f64),
    Bool(bool),
    /// `#RRGGBB`.
    Color(Color),
    /// `Primary`, or the name of a handler or menu.
    Name(String),
    /// `Fixed(40)`.
    Call(String, Vec<Value>),
    /// `[1, 2]`.
    List(Vec<Value>),
    /// `$label`. Replaced before anything is built.
    Parameter(String),
}

/// The same value, wherever it stands.
impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
    }
}

impl Value {
    /// What this is, for messages.
    fn show(&self) -> String {
        match &self.kind {
            ValueKind::Text(t) if t.chars().count() <= 24 => format!("the text {t:?}"),
            ValueKind::Text(_) => "a text".into(),
            ValueKind::Number(n) => format!("the number {n}"),
            ValueKind::Bool(b) => format!("`{b}`"),
            ValueKind::Color(_) => "a color".into(),
            ValueKind::Name(n) => format!("`{n}`"),
            ValueKind::Call(n, _) => format!("`{n}(..)`"),
            ValueKind::List(_) => "a list".into(),
            ValueKind::Parameter(p) => format!("`${p}`"),
        }
    }

    /// The message for when this can't be turned into a `T`.
    pub fn wrong<T: FromValue>(&self) -> Fault {
        self.wrong_for(&T::ty())
    }

    pub(crate) fn wrong_for(&self, ty: &Type) -> Fault {
        let names = ty.names();
        let help = match &self.kind {
            ValueKind::Name(n) | ValueKind::Call(n, _) if !names.is_empty() => did_you_mean(n, names.iter().copied()),
            ValueKind::Text(t) if names.contains(&t.as_str()) => Some(format!("write `{t}` without quotes")),
            ValueKind::Name(n) if matches!(ty, Type::Text) => Some(format!("text goes in quotes: `\"{n}\"`")),
            ValueKind::Text(t) if matches!(ty, Type::Color) => Some(format!("colors have no quotes: `#{}`", hex(t))),
            _ => None,
        };
        let known = ty.enum_values().map(|values| format!("one of: {}", values.join(", ")));
        Fault::new(self.span, format!("expected {ty}, found {}", self.show())).maybe_help(known).maybe_help(help)
    }

    /// The items of a list that must have `n` of them.
    fn tuple<T: FromValue>(&self, n: usize) -> Result<&[Value], Fault> {
        match &self.kind {
            ValueKind::List(items) if items.len() == n => Ok(items),
            ValueKind::List(items) => {
                Err(Fault::new(self.span, format!("expected {}, found {} values", T::ty(), items.len())))
            }
            _ => Err(self.wrong::<T>()),
        }
    }

    /// The values in `Name(..)`, which must have `n` of them.
    fn arguments<'a>(&'a self, name: &str, values: &'a [Value], n: usize) -> Result<&'a [Value], Fault> {
        if values.len() == n {
            return Ok(values);
        }
        Err(Fault::new(self.span, format!("`{name}` takes {}, not {}", count(n, "value"), values.len())))
    }

    /// The number, if it is a whole one from 0 to `max`.
    fn whole<T: FromValue>(&self, max: u32) -> Result<u32, Fault> {
        match self.kind {
            ValueKind::Number(n) if n.fract() != 0.0 || n < 0.0 => {
                Err(Fault::new(self.span, format!("expected a whole number, found {n}")))
            }
            ValueKind::Number(n) if n > f64::from(max) => Err(Fault::new(self.span, format!("{n} is more than {max}"))),
            ValueKind::Number(n) => Ok(n as u32),
            _ => Err(self.wrong::<T>()),
        }
    }
}

fn hex(text: &str) -> &str {
    text.trim_start_matches('#')
}

pub(crate) fn count(n: usize, what: &str) -> String {
    match n {
        0 => format!("no {what}"),
        1 => format!("1 {what}"),
        n => format!("{n} {what}s"),
    }
}

/// What a property takes.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Type {
    /// Nothing: the property's name stands alone (`digits_only`).
    Nothing,
    /// `true` or `false`. The name alone means `true`.
    Bool,
    /// Logical pixels, degrees or a share, as the property says.
    Number,
    /// A whole number, not negative.
    Integer,
    Text,
    /// `#RRGGBB`, `#RRGGBBAA`, `#RGB` or `#RGBA`.
    Color,
    /// Text like `"2026-12-31"`.
    Date,
    /// Text like `"14:30"`.
    Time,
    /// A number of seconds.
    Seconds,
    /// Text: the path of a file, from the folder the `.lui` file is in.
    File,
    /// The name of a handler given to `Ui::on`.
    Handler,
    /// The id of a `Menu` in the same file, without the `#`.
    Menu,
    /// One of these names. `Fixed(number)` stands for a name with values.
    Enum {
        name: &'static str,
        values: &'static [&'static str],
    },
    /// `[a, b, ..]`, any number of the same type.
    List(Box<Type>),
    /// `[a, b]`, one of each.
    Tuple(Vec<Type>),
    /// This, or `None`.
    Optional(Box<Type>),
    OneOf(Vec<Type>),
}

impl Type {
    fn enum_values(&self) -> Option<&'static [&'static str]> {
        match self {
            Type::Enum { values, .. } => Some(values),
            Type::Optional(ty) => ty.enum_values(),
            Type::OneOf(types) => types.iter().find_map(Type::enum_values),
            _ => None,
        }
    }

    /// The names it takes, without the values in brackets.
    fn names(&self) -> Vec<&'static str> {
        let values = self.enum_values().unwrap_or_default();
        values.iter().map(|v| v.split('(').next().unwrap_or(v)).collect()
    }

    /// Run `f` on this and every type in it.
    pub fn visit(&self, f: &mut dyn FnMut(&Type)) {
        f(self);
        match self {
            Type::List(ty) | Type::Optional(ty) => ty.visit(f),
            Type::Tuple(types) | Type::OneOf(types) => types.iter().for_each(|ty| ty.visit(f)),
            _ => {}
        }
    }
}

/// `number`, `ButtonVariant`, `[text, number]`, `list of text`...
impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let join = |types: &[Type], between: &str| types.iter().map(Type::to_string).collect::<Vec<_>>().join(between);
        match self {
            Type::Nothing => write!(f, "nothing"),
            Type::Bool => write!(f, "true or false"),
            Type::Number => write!(f, "number"),
            Type::Integer => write!(f, "whole number"),
            Type::Text => write!(f, "text"),
            Type::Color => write!(f, "color"),
            Type::Date => write!(f, "date"),
            Type::Time => write!(f, "time"),
            Type::Seconds => write!(f, "seconds"),
            Type::File => write!(f, "file"),
            Type::Handler => write!(f, "handler"),
            Type::Menu => write!(f, "menu id"),
            Type::Enum { name, .. } => write!(f, "{name}"),
            Type::List(ty) => write!(f, "list of {ty}"),
            Type::Tuple(types) => write!(f, "[{}]", join(types, ", ")),
            Type::Optional(ty) => write!(f, "{ty} or None"),
            Type::OneOf(types) => write!(f, "{}", join(types, " or ")),
        }
    }
}

/// Something a property can take. Implement it for a type of your own to use
/// it in `Def::prop`; for an enum, `lui_enum!` does.
pub trait FromValue: Sized {
    fn ty() -> Type;
    fn from_value(value: &Value, scope: &mut Scope) -> Result<Self, Fault>;

    /// What stands for this among a widget's values without a name when it is
    /// left out. `None`: it can't be.
    fn left_out() -> Option<Self> {
        None
    }
}

/// Makes an enum usable as a property's value, by the names of its variants:
///
/// ```
/// #[derive(Clone, Copy)]
/// enum Mood {
///     Happy,
///     Sad,
/// }
/// limitless_dsl::lui_enum!(Mood { Happy, Sad });
/// ```
#[macro_export]
macro_rules! lui_enum {
    ($ty:ident { $($name:ident),* $(,)? }) => {
        $crate::lui_enum!(@open $ty { $($name),* });
        // Fails to compile when a variant is missing above.
        const _: fn($ty) = |v| match v { $($ty::$name => (),)* };
    };
    // For enums that say they may grow.
    (@open $ty:ident { $($name:ident),* $(,)? }) => {
        impl $crate::FromValue for $ty {
            fn ty() -> $crate::Type {
                $crate::Type::Enum { name: stringify!($ty), values: &[$(stringify!($name)),*] }
            }

            fn from_value(value: &$crate::Value, _: &mut $crate::Scope) -> Result<Self, $crate::Fault> {
                match &value.kind {
                    $($crate::ValueKind::Name(n) if n == stringify!($name) => Ok($ty::$name),)*
                    _ => Err(value.wrong::<Self>()),
                }
            }
        }
    };
}

impl FromValue for bool {
    fn ty() -> Type {
        Type::Bool
    }

    fn from_value(value: &Value, _: &mut Scope) -> Result<Self, Fault> {
        match value.kind {
            ValueKind::Bool(b) => Ok(b),
            _ => Err(value.wrong::<Self>()),
        }
    }
}

/// Any number: for data. Sizes are `f32`.
impl FromValue for f64 {
    fn ty() -> Type {
        Type::Number
    }

    fn from_value(value: &Value, _: &mut Scope) -> Result<Self, Fault> {
        match value.kind {
            ValueKind::Number(n) => Ok(n),
            _ => Err(value.wrong::<Self>()),
        }
    }
}

/// The largest size, and the most of anything, that can be asked for.
/// Beyond it widgets would only run out of numbers or memory.
const MOST: u32 = 1_000_000;

impl FromValue for f32 {
    fn ty() -> Type {
        Type::Number
    }

    fn from_value(value: &Value, scope: &mut Scope) -> Result<Self, Fault> {
        let n = f64::from_value(value, scope)?;
        if n.abs() > f64::from(MOST) {
            return Err(Fault::new(value.span, format!("{n} is too large (at most {MOST})")));
        }
        Ok(n as f32)
    }
}

macro_rules! whole {
    ($($ty:ty: $max:expr),*) => {$(
        impl FromValue for $ty {
            fn ty() -> Type {
                Type::Integer
            }

            fn from_value(value: &Value, _: &mut Scope) -> Result<Self, Fault> {
                value.whole::<Self>($max).map(|n| n as $ty)
            }
        }
    )*};
}
whole!(usize: MOST, u32: MOST, u8: 255);

/// A small number of things that are all drawn, such as stars or months.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Few(pub u32);

impl From<Few> for u32 {
    fn from(few: Few) -> u32 {
        few.0
    }
}

impl From<Few> for usize {
    fn from(few: Few) -> usize {
        few.0 as usize
    }
}

impl FromValue for Few {
    fn ty() -> Type {
        Type::Integer
    }

    fn from_value(value: &Value, _: &mut Scope) -> Result<Self, Fault> {
        value.whole::<Self>(100).map(Few)
    }
}

/// The size of something drawn in one piece, such as a letter: a larger one
/// than `MOST` may not fit in memory.
#[derive(Clone, Copy, Debug)]
pub(crate) struct UpTo<const MOST: u32>(pub f32);

impl<const MOST: u32> FromValue for UpTo<MOST> {
    fn ty() -> Type {
        Type::Number
    }

    fn from_value(value: &Value, scope: &mut Scope) -> Result<Self, Fault> {
        match f32::from_value(value, scope)? {
            n if n > MOST as f32 => Err(Fault::new(value.span, format!("{n} is too large (at most {MOST})"))),
            n => Ok(UpTo(n)),
        }
    }
}

impl FromValue for String {
    fn ty() -> Type {
        Type::Text
    }

    fn from_value(value: &Value, _: &mut Scope) -> Result<Self, Fault> {
        match &value.kind {
            ValueKind::Text(t) => Ok(t.clone()),
            _ => Err(value.wrong::<Self>()),
        }
    }
}

/// A table cell: text, or a number or `true`/`false` written as text.
pub(crate) struct Cell(pub String);

impl From<Cell> for String {
    fn from(cell: Cell) -> String {
        cell.0
    }
}

impl FromValue for Cell {
    fn ty() -> Type {
        Type::OneOf(vec![Type::Text, Type::Number, Type::Bool])
    }

    fn from_value(value: &Value, _: &mut Scope) -> Result<Self, Fault> {
        match &value.kind {
            ValueKind::Text(t) => Ok(Cell(t.clone())),
            ValueKind::Number(n) => Ok(Cell(n.to_string())),
            ValueKind::Bool(b) => Ok(Cell(b.to_string())),
            _ => Err(value.wrong::<Self>()),
        }
    }
}

impl FromValue for Color {
    fn ty() -> Type {
        Type::Color
    }

    fn from_value(value: &Value, _: &mut Scope) -> Result<Self, Fault> {
        match value.kind {
            ValueKind::Color(c) => Ok(c),
            _ => Err(value.wrong::<Self>()),
        }
    }
}

impl FromValue for Date {
    fn ty() -> Type {
        Type::Date
    }

    fn from_value(value: &Value, _: &mut Scope) -> Result<Self, Fault> {
        let ValueKind::Text(text) = &value.kind else { return Err(value.wrong::<Self>()) };
        text.parse().map_err(|_| Fault::new(value.span, "there is no such date").help("write it like \"2026-12-31\""))
    }
}

impl FromValue for Time {
    fn ty() -> Type {
        Type::Time
    }

    fn from_value(value: &Value, _: &mut Scope) -> Result<Self, Fault> {
        let ValueKind::Text(text) = &value.kind else { return Err(value.wrong::<Self>()) };
        Time::parse(text).ok_or_else(|| Fault::new(value.span, "there is no such time").help("write it like \"14:30\""))
    }
}

impl FromValue for Duration {
    fn ty() -> Type {
        Type::Seconds
    }

    fn from_value(value: &Value, _: &mut Scope) -> Result<Self, Fault> {
        match value.kind {
            ValueKind::Number(n) if (0.0..=f64::from(MOST)).contains(&n) => Ok(Duration::from_secs_f64(n)),
            ValueKind::Number(n) => Err(Fault::new(value.span, format!("{n} seconds is not from 0 to {MOST}"))),
            _ => Err(value.wrong::<Self>()),
        }
    }
}

/// `None`, or the value.
impl<T: FromValue> FromValue for Option<T> {
    fn ty() -> Type {
        Type::Optional(Box::new(T::ty()))
    }

    fn from_value(value: &Value, scope: &mut Scope) -> Result<Self, Fault> {
        match &value.kind {
            ValueKind::Name(n) if n == "None" => Ok(None),
            _ => T::from_value(value, scope).map(Some),
        }
    }

    fn left_out() -> Option<Self> {
        Some(None)
    }
}

impl<T: FromValue> FromValue for Vec<T> {
    fn ty() -> Type {
        Type::List(Box::new(T::ty()))
    }

    fn from_value(value: &Value, scope: &mut Scope) -> Result<Self, Fault> {
        match &value.kind {
            ValueKind::List(items) => items.iter().map(|item| T::from_value(item, scope)).collect(),
            _ => Err(value.wrong::<Self>()),
        }
    }
}

macro_rules! tuples {
    ($(($n:literal: $($t:ident $i:tt),*))*) => {$(
        impl<$($t: FromValue),*> FromValue for ($($t,)*) {
            fn ty() -> Type {
                Type::Tuple(vec![$($t::ty()),*])
            }

            fn from_value(value: &Value, scope: &mut Scope) -> Result<Self, Fault> {
                let items = value.tuple::<Self>($n)?;
                Ok(($($t::from_value(&items[$i], scope)?,)*))
            }
        }
    )*};
}
tuples!((2: A 0, B 1) (3: A 0, B 1, C 2) (4: A 0, B 1, C 2, D 3));

/// `Fit`, `Fill`, or a number of pixels (also as `Fixed(240)`).
impl FromValue for Sizing {
    fn ty() -> Type {
        Type::OneOf(vec![Type::Enum { name: "Sizing", values: &["Fit", "Fill", "Fixed(number)"] }, Type::Number])
    }

    fn from_value(value: &Value, scope: &mut Scope) -> Result<Self, Fault> {
        match &value.kind {
            ValueKind::Number(_) => f32::from_value(value, scope).map(Sizing::Fixed),
            ValueKind::Name(n) if n == "Fit" => Ok(Sizing::Fit),
            ValueKind::Name(n) if n == "Fill" => Ok(Sizing::Fill),
            ValueKind::Call(n, values) if n == "Fixed" => {
                f32::from_value(&value.arguments(n, values, 1)?[0], scope).map(Sizing::Fixed)
            }
            _ => Err(value.wrong::<Self>()),
        }
    }
}

/// The color that may stand after the `n` numbers in `Name(1, 2, #FF8800)`,
/// and the numbers.
fn numbers_and_color(
    value: &Value,
    name: &str,
    values: &[Value],
    n: usize,
    scope: &mut Scope,
) -> Result<(Vec<f32>, Option<Color>), Fault> {
    let (numbers, color) = match values.split_last() {
        Some((last, rest)) if values.len() == n + 1 => (rest, Some(Color::from_value(last, scope)?)),
        _ => (value.arguments(name, values, n)?, None),
    };
    Ok((numbers.iter().map(|v| f32::from_value(v, scope)).collect::<Result<_, _>>()?, color))
}

/// `true`, a width, or a line with more to it. `Sides` has the widths of the
/// left, top, right and bottom.
impl FromValue for Border {
    fn ty() -> Type {
        let values =
            &["Solid(number, color)", "Dashed(number, color)", "Sides(number, number, number, number, color)"];
        Type::OneOf(vec![Type::Bool, Type::Number, Type::Enum { name: "Border", values }])
    }

    fn from_value(value: &Value, scope: &mut Scope) -> Result<Self, Fault> {
        let (border, color) = match &value.kind {
            ValueKind::Bool(on) => return Ok(Border::from(*on)),
            ValueKind::Number(_) => return f32::from_value(value, scope).map(Border::all),
            ValueKind::Call(n, values) if n == "Solid" || n == "Dashed" => {
                let (width, color) = numbers_and_color(value, n, values, 1, scope)?;
                let border = Border::all(width[0]);
                (if n == "Dashed" { border.dashed() } else { border }, color)
            }
            ValueKind::Call(n, values) if n == "Sides" => {
                let (w, color) = numbers_and_color(value, n, values, 4, scope)?;
                (Border::NONE.left(w[0]).top(w[1]).right(w[2]).bottom(w[3]), color)
            }
            _ => return Err(value.wrong::<Self>()),
        };
        Ok(Border { color, ..border })
    }
}

/// One of the theme's two, or `Custom` with how far it is to the right and
/// down, its blur and its color.
impl FromValue for BoxShadow {
    fn ty() -> Type {
        let values = &["None", "Raised", "Floating", "Custom(number, number, number, color)"];
        Type::OneOf(vec![Type::Bool, Type::Enum { name: "BoxShadow", values }])
    }

    fn from_value(value: &Value, scope: &mut Scope) -> Result<Self, Fault> {
        match &value.kind {
            ValueKind::Bool(on) => Ok(BoxShadow::from(*on)),
            ValueKind::Name(n) if n == "None" => Ok(BoxShadow::None),
            ValueKind::Name(n) if n == "Raised" => Ok(BoxShadow::Raised),
            ValueKind::Name(n) if n == "Floating" => Ok(BoxShadow::Floating),
            ValueKind::Call(n, values) if n == "Custom" => {
                let v = value.arguments(n, values, 4)?;
                let mut number = |i: usize| f32::from_value(&v[i], scope);
                let (x, y, blur) = (number(0)?, number(1)?, number(2)?);
                Ok(Shadow::new(y, blur, Color::from_value(&v[3], scope)?).offset(x, y).into())
            }
            _ => Err(value.wrong::<Self>()),
        }
    }
}

impl FromValue for GridTrack {
    fn ty() -> Type {
        Type::Enum { name: "GridTrack", values: &["Auto", "Fixed(number)", "Weight(number)"] }
    }

    fn from_value(value: &Value, scope: &mut Scope) -> Result<Self, Fault> {
        match &value.kind {
            ValueKind::Name(n) if n == "Auto" => Ok(GridTrack::Auto),
            ValueKind::Call(n, values) if n == "Fixed" || n == "Weight" => {
                let number = f32::from_value(&value.arguments(n, values, 1)?[0], scope)?;
                Ok(if n == "Fixed" { GridTrack::Fixed(number) } else { GridTrack::Weight(number) })
            }
            _ => Err(value.wrong::<Self>()),
        }
    }
}

impl FromValue for DialogSize {
    fn ty() -> Type {
        let values = &["Auto", "Small", "Medium", "Large", "Full", "Width(number)"];
        Type::Enum { name: "DialogSize", values }
    }

    fn from_value(value: &Value, scope: &mut Scope) -> Result<Self, Fault> {
        match &value.kind {
            ValueKind::Name(n) => match n.as_str() {
                "Auto" => Ok(DialogSize::Auto),
                "Small" => Ok(DialogSize::Small),
                "Medium" => Ok(DialogSize::Medium),
                "Large" => Ok(DialogSize::Large),
                "Full" => Ok(DialogSize::Full),
                _ => Err(value.wrong::<Self>()),
            },
            ValueKind::Call(n, values) if n == "Width" => {
                f32::from_value(&value.arguments(n, values, 1)?[0], scope).map(DialogSize::Width)
            }
            _ => Err(value.wrong::<Self>()),
        }
    }
}

/// By the name of the function that makes it: `rust` for `Syntax::rust()`.
impl FromValue for Syntax {
    fn ty() -> Type {
        let values = &["rust", "c", "csharp", "javascript", "python", "go", "sql", "json", "toml", "shell"];
        Type::Enum { name: "Syntax", values }
    }

    fn from_value(value: &Value, _: &mut Scope) -> Result<Self, Fault> {
        let ValueKind::Name(name) = &value.kind else { return Err(value.wrong::<Self>()) };
        Ok(match name.as_str() {
            "rust" => Syntax::rust(),
            "c" => Syntax::c(),
            "csharp" => Syntax::csharp(),
            "javascript" => Syntax::javascript(),
            "python" => Syntax::python(),
            "go" => Syntax::go(),
            "sql" => Syntax::sql(),
            "json" => Syntax::json(),
            "toml" => Syntax::toml(),
            "shell" => Syntax::shell(),
            _ => return Err(value.wrong::<Self>()),
        })
    }
}

/// By the name of the function that makes it: `german` for `Locale::german()`.
impl FromValue for Locale {
    fn ty() -> Type {
        Type::Enum { name: "Locale", values: &["english", "german", "french", "spanish"] }
    }

    fn from_value(value: &Value, _: &mut Scope) -> Result<Self, Fault> {
        match &value.kind {
            ValueKind::Name(n) if n == "english" => Ok(Locale::english()),
            ValueKind::Name(n) if n == "german" => Ok(Locale::german()),
            ValueKind::Name(n) if n == "french" => Ok(Locale::french()),
            ValueKind::Name(n) if n == "spanish" => Ok(Locale::spanish()),
            _ => Err(value.wrong::<Self>()),
        }
    }
}

/// By the name of the function that makes it: `last_days(7)`.
impl FromValue for DatePreset {
    fn ty() -> Type {
        let values = &[
            "today",
            "yesterday",
            "tomorrow",
            "last_days(whole number)",
            "next_days(whole number)",
            "this_week(Weekday)",
            "this_month",
            "last_month",
            "this_year",
            "year_to_date",
        ];
        Type::Enum { name: "DatePreset", values }
    }

    fn from_value(value: &Value, scope: &mut Scope) -> Result<Self, Fault> {
        match &value.kind {
            ValueKind::Name(name) => Ok(match name.as_str() {
                "today" => DatePreset::today(),
                "yesterday" => DatePreset::yesterday(),
                "tomorrow" => DatePreset::tomorrow(),
                "this_month" => DatePreset::this_month(),
                "last_month" => DatePreset::last_month(),
                "this_year" => DatePreset::this_year(),
                "year_to_date" => DatePreset::year_to_date(),
                _ => return Err(value.wrong::<Self>()),
            }),
            ValueKind::Call(name, values) => {
                let one = |scope: &mut Scope| u32::from_value(&value.arguments(name, values, 1)?[0], scope);
                match name.as_str() {
                    "last_days" => one(scope).map(DatePreset::last_days),
                    "next_days" => one(scope).map(DatePreset::next_days),
                    "this_week" => {
                        Weekday::from_value(&value.arguments(name, values, 1)?[0], scope).map(DatePreset::this_week)
                    }
                    _ => Err(value.wrong::<Self>()),
                }
            }
            _ => Err(value.wrong::<Self>()),
        }
    }
}

/// By the name of the function that makes it: `currency("$", 2)`.
impl FromValue for CellFormat {
    fn ty() -> Type {
        let values = &[
            "Plain",
            "Bytes",
            "number(whole number)",
            "currency(text, whole number)",
            "percent(whole number)",
            "date(text)",
            "affix(text, text)",
        ];
        Type::Enum { name: "CellFormat", values }
    }

    fn from_value(value: &Value, scope: &mut Scope) -> Result<Self, Fault> {
        let (name, values) = match &value.kind {
            ValueKind::Name(n) if n == "Plain" => return Ok(CellFormat::Plain),
            ValueKind::Name(n) if n == "Bytes" => return Ok(CellFormat::Bytes),
            ValueKind::Call(name, values) => (name, values),
            _ => return Err(value.wrong::<Self>()),
        };
        let take = |n| value.arguments(name, values, n);
        let decimals = |v: &Value, scope: &mut Scope| Few::from_value(v, scope).map(|d| d.0.min(20) as usize);
        Ok(match name.as_str() {
            "number" => CellFormat::number(decimals(&take(1)?[0], scope)?),
            "percent" => CellFormat::percent(decimals(&take(1)?[0], scope)?),
            "date" => CellFormat::date(String::from_value(&take(1)?[0], scope)?),
            "currency" => {
                let v = take(2)?;
                CellFormat::currency(String::from_value(&v[0], scope)?, decimals(&v[1], scope)?)
            }
            "affix" => {
                let v = take(2)?;
                CellFormat::affix(String::from_value(&v[0], scope)?, String::from_value(&v[1], scope)?)
            }
            _ => return Err(value.wrong::<Self>()),
        })
    }
}

impl FromValue for Condition {
    fn ty() -> Type {
        let values = &[
            "Above(number)",
            "Below(number)",
            "Between(number, number)",
            "Equals(text)",
            "Contains(text)",
            "Blank",
            "NotBlank",
            "OneOf(list of text)",
        ];
        Type::Enum { name: "Condition", values }
    }

    fn from_value(value: &Value, scope: &mut Scope) -> Result<Self, Fault> {
        let (name, values) = match &value.kind {
            ValueKind::Name(n) if n == "Blank" => return Ok(Condition::Blank),
            ValueKind::Name(n) if n == "NotBlank" => return Ok(Condition::NotBlank),
            ValueKind::Call(name, values) => (name, values),
            _ => return Err(value.wrong::<Self>()),
        };
        let take = |n| value.arguments(name, values, n);
        Ok(match name.as_str() {
            "Above" => Condition::Above(f64::from_value(&take(1)?[0], scope)?),
            "Below" => Condition::Below(f64::from_value(&take(1)?[0], scope)?),
            "Between" => {
                let v = take(2)?;
                Condition::Between(f64::from_value(&v[0], scope)?, f64::from_value(&v[1], scope)?)
            }
            "Equals" => Condition::Equals(String::from_value(&take(1)?[0], scope)?),
            "Contains" => Condition::Contains(String::from_value(&take(1)?[0], scope)?),
            "OneOf" => Condition::OneOf(Vec::from_value(&take(1)?[0], scope)?),
            _ => return Err(value.wrong::<Self>()),
        })
    }
}

/// `When` needs a `CellStyle`, which is made in Rust.
impl FromValue for FormatRule {
    fn ty() -> Type {
        Type::Enum { name: "FormatRule", values: &["ColorScale(color, color)", "DataBar(color)"] }
    }

    fn from_value(value: &Value, scope: &mut Scope) -> Result<Self, Fault> {
        match &value.kind {
            ValueKind::Call(n, values) if n == "ColorScale" => {
                let v = value.arguments(n, values, 2)?;
                Ok(FormatRule::ColorScale(Color::from_value(&v[0], scope)?, Color::from_value(&v[1], scope)?))
            }
            ValueKind::Call(n, values) if n == "DataBar" => {
                Ok(FormatRule::DataBar(Color::from_value(&value.arguments(n, values, 1)?[0], scope)?))
            }
            _ => Err(value.wrong::<Self>()),
        }
    }
}

/// An icon or a text.
impl FromValue for SwitchSide {
    fn ty() -> Type {
        Type::OneOf(vec![Icon::ty(), Type::Text])
    }

    fn from_value(value: &Value, scope: &mut Scope) -> Result<Self, Fault> {
        match &value.kind {
            ValueKind::Text(t) => Ok(SwitchSide::Text(t.clone())),
            ValueKind::Name(_) => Icon::from_value(value, scope).map(SwitchSide::Icon),
            _ => Err(value.wrong::<Self>()),
        }
    }
}

lui_enum!(AlertKind { Info, Success, Warning, Error });
lui_enum!(AlertStyle { Subtle, Filled, Outline, Accent });
lui_enum!(Align { Start, Center, End });
lui_enum!(AvatarShape { Circle, Rounded, Square });
lui_enum!(AvatarStatus { None, Online, Away, Busy, Offline });
lui_enum!(Axis { Horizontal, Vertical });
lui_enum!(BadgeKind { Neutral, Accent, Success, Warning, Error });
lui_enum!(BadgeSize { Small, Medium, Large });
lui_enum!(ButtonVariant { Default, Primary, Secondary, Outline, Ghost, Danger, Link });
lui_enum!(CalendarView { Days, Months, Years });
lui_enum!(CellKind { Text, Check, Progress, Icon, Badge, Sparkline, Rating });
lui_enum!(CheckState { Unchecked, Checked, Indeterminate });
lui_enum!(ColumnType { Text, Number, Date, Bool });
lui_enum!(ControlSize { Small, Medium, Large });
lui_enum!(DialogKind { Plain, Info, Success, Warning, Error, Question });
lui_enum!(Dock { Top, Bottom, Left, Right, Fill });
lui_enum!(DrawerSide { Left, Right, Top, Bottom });
lui_enum!(GridLines { None, Horizontal, Vertical, Both });
lui_enum!(GroupMode { Single, Multiple, Actions });
lui_enum!(IconPosition { Left, Right, Top, Bottom });
lui_enum!(ImageFit { None, Contain, Cover, Fill, ScaleDown });
lui_enum!(Justify { Start, Center, End, SpaceBetween, SpaceAround, SpaceEvenly });
lui_enum!(LoaderKind { Spinner, Dots, Bars, Pulse, Spokes, Bounce, Orbit });
lui_enum!(Marker { Auto, None, Circle, Square, Diamond, Triangle });
lui_enum!(MatchMode { Prefix, Contains, Fuzzy });
lui_enum!(Placement { Pointer, Top, Bottom, Left, Right, Auto });
lui_enum!(ProgressKind { Accent, Neutral, Success, Warning, Error });
lui_enum!(ProgressLabel { None, Outside, Inside });
lui_enum!(ScrollBars { Auto, Always, Hidden });
lui_enum!(SelectionMode { Single, Multiple });
lui_enum!(SelectionUnit { Row, Cell });
lui_enum!(SeparatorStyle { Solid, Dashed, Dotted });
lui_enum!(SortOrder { Ascending, Descending });
lui_enum!(SparkKind { Line, Area, Bars, WinLoss });
lui_enum!(StackMode { Normal, Percent });
lui_enum!(TabPosition { Top, Bottom, Left, Right });
lui_enum!(TabStyle { Boxed, Underline, Pill });
lui_enum!(ThumbLabel { Never, Active, Always });
lui_enum!(ToastKind { Info, Success, Warning, Error, Loading });
lui_enum!(ToastPosition { TopLeft, TopCenter, TopRight, BottomLeft, BottomCenter, BottomRight });
lui_enum!(Weekday { Monday, Tuesday, Wednesday, Thursday, Friday, Saturday, Sunday });
lui_enum!(Aggregate { Sum, Average, Min, Max, Count, Distinct });
// `tests/coverage.rs` checks that none is missing.
lui_enum!(@open Icon {
    ChevronRight, ChevronLeft, ChevronDown, Sun, Moon, Menu, Info, CornerSquare, CornerSmall, CornerMedium,
    CornerLarge, GapNone, GapSmall, GapMedium, GapLarge, Check, Text, Image, Tabs, Rows, Scroll, Separator, Button,
    Toggle, Radio, Hash, Calendar, Code, List, Tooltip, Dialog, Bell, Chart, Window, Plus, Frame, Layout, Input,
    Layers, Table, Star, Heart, Warning, Error, Close, Loader, LineChart, AreaChart, BarList, BarSegment, PieChart,
    DonutChart, RadarChart, ScatterChart, Sparkline, Copy, Search, Eye, EyeOff, Folder, File,
});
