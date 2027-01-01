//! What a file can use: `cargo run -p limitless-dsl --example schema -- Button`
//! for one widget, without a name for the list of them, or `json` for
//! everything as JSON.

use limitless_dsl::{schema, PropertyInfo};

fn main() {
    let schema = schema();
    let name = std::env::args().nth(1).unwrap_or_default();
    if name == "json" {
        return println!("{}", schema.to_json());
    }
    let Some(widget) = schema.widget(&name) else {
        schema.widgets.iter().for_each(|w| println!("{:<14} {}", w.name, w.doc));
        return;
    };
    println!("{}\n", widget.doc);
    for how in &widget.constructors {
        let values: String = how.values.iter().map(|v| format!(" <{}: {}>", v.name, v.ty)).collect();
        let name = if how.name.is_empty() { String::new() } else { format!(" {}", how.name) };
        println!("{}{name}{values}  {}", widget.name, how.doc);
    }
    println!("\nProperties:");
    widget.properties.iter().for_each(print);
    if !widget.child_properties.is_empty() {
        println!("\nProperties for what is in it:");
        widget.child_properties.iter().for_each(print);
    }
}

fn print(property: &PropertyInfo) {
    let default = if property.default.is_empty() { String::new() } else { format!(" [{}]", property.default) };
    println!("  {}: {}{default}\n      {}", property.name, property.ty, property.doc);
}
