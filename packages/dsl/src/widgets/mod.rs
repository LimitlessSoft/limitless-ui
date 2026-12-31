//! The table of limitless-ui's widgets: how each is made, and every builder
//! method that takes plain values. Names and documentation follow the Rust
//! ones; a test compares them.

mod charts;
mod data;
mod display;
mod input;
mod layout;
mod overlays;

use std::path::PathBuf;

use limitless_ui::prelude::*;

use crate::build::Scope;
use crate::error::Fault;
use crate::event::{Arg, Handler};
use crate::registry::{Object, Registry, REQUIRED};
use crate::value::{Cell, Few, FromValue, Type, UpTo, Value, ValueKind};

pub(crate) fn add_all(r: &mut Registry) {
    layout::add(r);
    display::add(r);
    input::add(r);
    data::add(r);
    charts::add(r);
    overlays::add(r);

    r.common("visible", "true", "Hidden widgets take no room.", |w, v: bool| w.set_visible(v));
    r.common(
        "tooltip",
        "",
        "Text that shows while the pointer rests on it. For more than text, put a Tooltip in it.",
        {
            |w, v: String| {
                if !v.is_empty() {
                    Tooltip::attach(w, v);
                }
            }
        },
    );
    r.common(
        "accessible_name",
        "its text, else its tooltip",
        "What screen readers call it. For what has only an icon, and for fields.",
        |w, v: String| w.set_accessible_name(&v),
    );
    r.common("accessible_description", "", "What screen readers say after the name.", |w, v: String| {
        w.set_accessible_description(&v)
    });
    r.common("badge", "", "A small badge at its corner: a number (hidden at 0) or a text.", |w, v: Badge| v.attach(w));
    r.common("context_menu", "", "The menu that opens on a right-click.", |w, v: Menu| v.attach(w));
}

/// Why a builder method is no property: its values are parts of the widget.
pub(crate) const WRITTEN: &str = "is written between the braces of the widget";

/// A number that is not a size but data, so it may be large.
#[derive(Clone, Copy)]
struct Data(f32);

impl FromValue for Data {
    fn ty() -> Type {
        Type::Number
    }

    fn from_value(value: &Value, scope: &mut Scope) -> Result<Self, Fault> {
        let n = f64::from_value(value, scope)? as f32;
        match n.is_finite() {
            true => Ok(Data(n)),
            false => Err(Fault::new(value.span, "the number is too large")),
        }
    }
}

fn numbers(values: Vec<Data>) -> Vec<f32> {
    values.into_iter().map(|v| v.0).collect()
}

/// Charts leave a gap where a number is NaN.
fn gaps(values: Vec<Option<Data>>) -> Vec<f32> {
    values.into_iter().map(|v| v.map_or(f32::NAN, |v| v.0)).collect()
}

/// The path of a file, from the folder of the `.lui` file.
struct FilePath(PathBuf);

impl FromValue for FilePath {
    fn ty() -> Type {
        Type::File
    }

    fn from_value(value: &Value, scope: &mut Scope) -> Result<Self, Fault> {
        match &value.kind {
            ValueKind::Text(path) => Ok(FilePath(scope.folder.join(path))),
            _ => Err(value.wrong::<Self>()),
        }
    }
}

/// The picture in a file.
impl FromValue for Bitmap {
    fn ty() -> Type {
        Type::File
    }

    fn from_value(value: &Value, scope: &mut Scope) -> Result<Self, Fault> {
        let FilePath(path) = FilePath::from_value(value, scope)?;
        Bitmap::load(&path).map_err(|e| Fault::new(value.span, format!("can't show this picture: {e}")))
    }
}

/// A number, or a text.
impl FromValue for Badge {
    fn ty() -> Type {
        Type::OneOf(vec![Type::Integer, Type::Text])
    }

    fn from_value(value: &Value, scope: &mut Scope) -> Result<Self, Fault> {
        match &value.kind {
            ValueKind::Number(_) => u32::from_value(value, scope).map(Badge::count),
            ValueKind::Text(text) => Ok(Badge::new(text)),
            _ => Err(value.wrong::<Self>()),
        }
    }
}

fn add_to_menu(menu: Menu, child: &Object) -> Menu {
    if let Some(item) = child.get::<MenuItem>() {
        menu.add_item(item);
    } else if let Some(header) = child.get::<Label>() {
        menu.add_header(header.text());
    } else {
        menu.add_separator();
    }
    menu
}

/// Which sections are open, by their titles.
fn keep_sections(old: &Accordion, new: &Accordion) {
    let mut before = Vec::new();
    old.children().for_each(|child| before.push((old.title(child), old.is_open(child))));
    new.children().for_each(|child| {
        if let Some((_, open)) = before.iter().find(|(title, _)| *title == new.title(child)) {
            new.set_open(child, *open);
        }
    });
}

fn keep_checks(old: &ListView, new: &ListView) {
    if old.items() == new.items() {
        (0..new.len()).for_each(|i| new.set_checked(i, old.is_checked(i)));
    }
}

fn keep_check_group(old: &CheckGroup, new: &CheckGroup) {
    (0..old.len().min(new.len())).for_each(|i| new.set_checked(i, old.is_checked(i)));
}

fn picks_one(picker: &DatePicker) -> bool {
    !picker.calendar().picks_range() && !picker.calendar().picks_multiple()
}

fn keep_dates(old: &DatePicker, new: &DatePicker) {
    if old.calendar().picks_multiple() && new.calendar().picks_multiple() {
        new.set_dates(old.dates());
    }
}

fn keep_picked(old: &ComboBox, new: &ComboBox) {
    match old.selected_indices() {
        several if several.len() > 1 => new.set_selected_indices(several),
        _ => new.set_selected(old.selected_index()),
    }
}

/// Which nodes are open, checked and selected, for those that are still
/// there under the same parents.
fn keep_nodes(old: &TreeView, old_ids: Vec<TreeId>, new: &TreeView, new_ids: Vec<TreeId>) {
    for id in new_ids {
        let text = new.text(id);
        let Some(&before) = old_ids.iter().find(|&&b| old.text(b) == text) else { continue };
        let children = new.children(id);
        if children.is_empty() {
            new.set_checked(id, old.is_checked(before));
        } else {
            // One without children may be `lazy`: opening it would load them.
            new.set_expanded(id, old.is_expanded(before));
            keep_nodes(old, old.children(before), new, children);
        }
        if old.selected() == Some(before) && new.visible_ids().contains(&id) {
            new.select(id);
        }
    }
}
