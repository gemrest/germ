//! Build individual Gemtext lines through the AST serialiser.

pub use crate::ast::HeadingLevel;
use crate::ast::Node;

/// Builds a heading line at the given level.
#[must_use]
pub fn heading(text: &(impl ToString + ?Sized), level: HeadingLevel) -> String {
  Node::Heading { level, text: text.to_string() }.to_gemtext()
}

/// Builds a single list item line.
#[must_use]
pub fn list_item(text: &(impl ToString + ?Sized)) -> String {
  list_items(&[text])
}

/// Builds consecutive list item lines separated by line feeds.
#[must_use]
pub fn list_items(items: &[&(impl ToString + ?Sized)]) -> String {
  Node::List(items.iter().map(|item| item.to_string()).collect()).to_gemtext()
}

/// Builds a link line with a URL and an optional label.
#[must_use]
pub fn link(url: &(impl ToString + ?Sized), label: Option<&str>) -> String {
  Node::Link { to: url.to_string(), text: label.map(str::to_owned) }
    .to_gemtext()
}

/// Builds a blockquote line.
#[must_use]
pub fn block_quote(text: &(impl ToString + ?Sized)) -> String {
  Node::Blockquote(text.to_string()).to_gemtext()
}

/// Builds a closed preformatted block with optional alt text.
#[must_use]
pub fn preformatted_text(
  text: &(impl ToString + ?Sized),
  alt_text: Option<&str>,
) -> String {
  Node::PreformattedText {
    alt_text: alt_text.map(str::to_owned),
    text:     text.to_string(),
  }
  .to_gemtext()
}
