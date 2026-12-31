//! What the server knows about the library: its public API and the demo's
//! examples, generated from the source (see `tests/generated.rs`).

use serde::{Deserialize, Serialize};

/// Something `use limitless_ui::prelude::*` brings in.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Item {
    pub name: String,
    /// `struct`, `enum`, `trait`, `type` or `fn`.
    pub kind: String,
    pub doc: String,
    /// Its declaration, without what is private.
    pub decl: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub methods: Vec<Method>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Method {
    pub sig: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub doc: String,
}

/// One of the demo's examples.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Example {
    pub page: String,
    /// Empty when the page has only one.
    pub variant: String,
    pub code: String,
}
