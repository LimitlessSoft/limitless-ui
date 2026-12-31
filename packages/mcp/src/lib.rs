//! What the `limitless-ui-mcp` server is made of. See the package's README
//! for how to use it.

pub mod docs;
pub mod server;

/// Compiles the guide's examples.
#[cfg(doctest)]
#[doc = include_str!("../docs/guide.md")]
struct Guide;
