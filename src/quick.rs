//! Build individual Gemtext lines.

/// The level of a Gemtext heading line.
pub enum HeadingLevel {
  /// A `#` heading.
  One,
  /// A `##` heading.
  Two,
  /// A `###` heading.
  Three,
}

/// Builds a heading line at the given level.
#[must_use]
pub fn heading(
  text: &(impl ToString + ?Sized),
  level: &HeadingLevel,
) -> String {
  format!(
    "{} {}",
    match level {
      HeadingLevel::One => "#",
      HeadingLevel::Two => "##",
      HeadingLevel::Three => "###",
    },
    text.to_string()
  )
}

/// Builds a single list item line.
#[must_use]
pub fn list_item(text: &(impl ToString + ?Sized)) -> String {
  format!("* {}", text.to_string())
}

/// Builds consecutive list item lines separated by line feeds.
#[must_use]
pub fn list_items(items: &[&(impl ToString + ?Sized)]) -> String {
  items.iter().map(|item| list_item(*item)).collect::<Vec<_>>().join("\n")
}

/// Builds a link line with a URL and an optional label.
#[must_use]
pub fn link(url: &(impl ToString + ?Sized), label: Option<&str>) -> String {
  let url = url.to_string();

  label.map_or_else(|| format!("=> {url}"), |label| format!("=> {url} {label}"))
}

/// Builds a blockquote line.
#[must_use]
pub fn block_quote(text: &(impl ToString + ?Sized)) -> String {
  format!("> {}", text.to_string())
}

/// Builds a closed preformatted block with optional alt text.
#[must_use]
pub fn preformatted_text(
  text: &(impl ToString + ?Sized),
  alt_text: Option<&str>,
) -> String {
  format!("```{}\n{}\n```", alt_text.unwrap_or(""), text.to_string())
}
