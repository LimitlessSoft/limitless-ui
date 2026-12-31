//! Interfaces for limitless-ui, written in a small text format instead of
//! Rust: loaded while the app runs, and again whenever the file changes.
//!
//! ```text
//! // ui/login.lui
//! Stack vertical spacing=8 padding=24 {
//!     Label "Sign in" heading=2
//!     TextBox #name placeholder="Your name"
//!     Button "Sign in" variant=Primary on_click=sign_in
//! }
//! ```
//!
//! ```no_run
//! use limitless_dsl::Ui;
//! use limitless_ui::prelude::*;
//!
//! fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     let ui = Ui::load("ui/login.lui")?;
//!     ui.on("sign_in", |ui| {
//!         println!("Hello {}", ui.get::<TextBox>("name")?.text());
//!         Ok(())
//!     });
//!     ui.watch(); // hot reload
//!
//!     let window = Window::new("Sign in");
//!     window.add(&ui.root());
//!     run(window, &[])
//! }
//! ```
//!
//! Widgets, properties and values are called what they are in Rust:
//! `variant=Primary` is `.variant(ButtonVariant::Primary)`. The whole format
//! is in the package's README; `schema` lists everything it knows.

mod build;
mod error;
mod event;
mod expand;
mod parse;
mod picture;
mod registry;
mod schema;
mod ui;
mod value;
mod widgets;

/// The whole format, as documented in the package's README (Markdown).
pub const FORMAT: &str = include_str!("../README.md");

pub use build::Scope;
pub use error::{Error, Fault, Problem, Span};
pub use event::{Arg, Event, Handler};
pub use picture::render_png;
pub use registry::{ChildRule, Def, Object, Params, Registry, Role};
pub use schema::{schema, ArgInfo, ConstructorInfo, PropertyInfo, Schema, WidgetInfo};
pub use ui::{Outcome, Root, Ui};
pub use value::{FromValue, Type, Value, ValueKind};

/// The examples in the README.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
