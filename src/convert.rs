//! Convert Gemtext to HTML or Markdown.

use crate::ast::Ast;

pub mod html;
mod markdown;

#[cfg(feature = "macros")] mod macros;

fn safe_link_target(target: &str) -> bool {
  if target.is_empty()
    || target.chars().any(|character| {
      character.is_whitespace() || character.is_control() || character == '\\'
    })
  {
    return false;
  }

  match target.find([':', '/', '?', '#']) {
    Some(index) if target.as_bytes()[index] == b':' => matches!(
      target[..index].to_ascii_lowercase().as_str(),
      "gemini" | "gopher" | "http" | "https" | "mailto" | "ftp"
    ),
    _ => true,
  }
}

/// The available Gemtext conversion targets.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Target {
  /// Converts Gemtext to HTML. Links outside the Gemini, Gopher, HTTP, HTTPS,
  /// mailto, and FTP schemes are rendered as text.
  HTML,
  /// Converts Gemtext to Markdown with the same link scheme policy as HTML.
  Markdown,
}

/// Converts a Gemtext AST into another markup format.
///
/// ```
/// use germ::{
///   ast::Ast,
///   convert::{Target, from_ast},
/// };
///
/// let document = Ast::from_string("=> / Home");
///
/// assert_eq!(from_ast(&document, &Target::Markdown), "[Home](/)\n");
/// ```
#[must_use]
pub fn from_ast(source: &Ast, target: &Target) -> String {
  match target {
    Target::Markdown => markdown::convert(source.inner()),
    Target::HTML => html::from_ast(source, &mut ()),
  }
}

/// Converts raw Gemtext into another markup format.
///
/// ```
/// use germ::convert::{Target, from_string};
///
/// assert_eq!(
///   from_string("# Fish & Chips", &Target::HTML),
///   "<h1>Fish &amp; Chips</h1>"
/// );
/// ```
#[must_use]
pub fn from_string(source: impl AsRef<str>, target: &Target) -> String {
  from_ast(&Ast::from_string(source), target)
}
