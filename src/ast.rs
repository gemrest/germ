//! Parse Gemtext into a document and write it back.
//!
//! ```
//! use germ::ast::{Ast, Node};
//!
//! let document = Ast::from_string("* one\n* two\n");
//!
//! assert_eq!(document.inner(), &[Node::List(vec!["one".into(), "two".into()])]);
//! assert_eq!(document.to_gemtext(), "* one\n* two\n");
//! ```

mod container;
mod node;

#[cfg(feature = "macros")] mod macros;

pub use {
  container::Ast,
  node::{HeadingLevel, Node},
};
