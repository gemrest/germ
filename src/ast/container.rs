use super::{HeadingLevel, Node};

/// A parsed Gemtext document.
///
/// # Example
///
/// ```rust
/// let _ = germ::ast::Ast::from_string(r#"=> gemini://gem.rest/ GemRest"#);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ast {
  inner:                    Vec<Node>,
  append_final_line_ending: bool,
  line_ending:              &'static str,
  unclosed_preformatted:    bool,
}

impl Ast {
  /// Parses Gemtext into an AST.
  ///
  /// # Example
  ///
  /// ```rust
  /// let _ = germ::ast::Ast::from_string(r#"=> gemini://gem.rest/ GemRest"#);
  /// ```
  #[must_use]
  pub fn from_string(value: impl AsRef<str>) -> Self {
    let source = value.as_ref();
    let mut line_ending = None;
    let mut nodes = Vec::new();
    let mut list_items = Vec::new();
    let mut open_preformatted = None;

    for line_with_ending in source.split_inclusive('\n') {
      let line = if let Some(line) = line_with_ending.strip_suffix("\r\n") {
        line_ending.get_or_insert("\r\n");

        line
      } else if let Some(line) = line_with_ending.strip_suffix('\n') {
        line_ending.get_or_insert("\n");

        line
      } else {
        line_with_ending
      };

      if let Some(Node::PreformattedText { text, .. }) = &mut open_preformatted
      {
        if line.starts_with("```") {
          nodes.extend(open_preformatted.take());
        } else {
          text.push_str(line);

          if line_with_ending.ends_with('\n') {
            text.push_str(line_ending.unwrap_or("\n"));
          }
        }

        continue;
      }

      if let Some(alt_text) = line.strip_prefix("```") {
        flush_list(&mut nodes, &mut list_items);

        open_preformatted = Some(Node::PreformattedText {
          alt_text: (!alt_text.is_empty()).then(|| alt_text.to_owned()),
          text:     String::new(),
        });

        continue;
      }

      if let Some(item) = line.strip_prefix("* ") {
        list_items.push(item.to_owned());

        continue;
      }

      flush_list(&mut nodes, &mut list_items);
      nodes.push(parse_line(line));
    }

    flush_list(&mut nodes, &mut list_items);

    let unclosed_preformatted = open_preformatted.is_some();
    let unclosed_preformatted_has_text = matches!(
      &open_preformatted,
      Some(Node::PreformattedText { text, .. }) if !text.is_empty()
    );

    nodes.extend(open_preformatted);

    Self {
      inner: nodes,
      append_final_line_ending: source.ends_with('\n')
        && !unclosed_preformatted_has_text,
      line_ending: line_ending.unwrap_or("\n"),
      unclosed_preformatted,
    }
  }

  /// Builds an AST from a [`Vec`] of [`Node`]s.
  ///
  /// # Example
  ///
  /// ```rust
  /// // This assertion converts the Gemtext "=> / Home" to an AST tree of one
  /// // node, then converts the AST tree back to Gemtext, and compares it against
  /// // the original Gemtext.
  /// assert_eq!(
  ///   germ::ast::Ast::from_nodes(
  ///     germ::ast::Ast::from_string("=> / Home").inner().to_vec()
  ///   )
  ///   .to_gemtext(),
  ///   "=> / Home"
  /// );
  /// ```
  #[must_use]
  pub const fn from_nodes(nodes: Vec<Node>) -> Self {
    Self {
      inner:                    nodes,
      append_final_line_ending: false,
      line_ending:              "\n",
      unclosed_preformatted:    false,
    }
  }

  /// Serialises parsed nodes as Gemtext. A consistent line ending style and
  /// final line ending are retained, but mixed line endings and optional
  /// spaces after line markers can be normalised.
  #[must_use]
  pub fn to_gemtext(&self) -> String {
    let mut gemtext = String::new();

    for (index, node) in self.inner.iter().enumerate() {
      if index > 0 {
        gemtext.push_str(self.line_ending);
      }

      match node {
        Node::Text(text) => gemtext.push_str(text),

        Node::Link { to, text } => {
          push_marked_line(&mut gemtext, "=>", to);

          if let Some(text) = text {
            gemtext.push(' ');
            gemtext.push_str(text);
          }
        }

        Node::Heading { level, text } =>
          push_marked_line(&mut gemtext, level.marker(), text),

        Node::List(items) => {
          for (item_index, item) in items.iter().enumerate() {
            if item_index > 0 {
              gemtext.push_str(self.line_ending);
            }

            gemtext.push_str("* ");
            gemtext.push_str(item);
          }
        }

        Node::Blockquote(text) => push_marked_line(&mut gemtext, ">", text),

        Node::PreformattedText { alt_text, text } => {
          let is_unclosed_last =
            index + 1 == self.inner.len() && self.unclosed_preformatted;

          gemtext.push_str("```");

          if let Some(alt_text) = alt_text {
            gemtext.push_str(alt_text);
          }

          if is_unclosed_last {
            if !text.is_empty() {
              gemtext.push_str(self.line_ending);
              gemtext.push_str(text);
            }
          } else {
            gemtext.push_str(self.line_ending);
            gemtext.push_str(text);

            if !text.is_empty() && !text.ends_with('\n') {
              gemtext.push_str(self.line_ending);
            }

            gemtext.push_str("```");
          }
        }

        Node::Whitespace => {}
      }
    }

    if self.append_final_line_ending {
      gemtext.push_str(self.line_ending);
    }

    gemtext
  }

  /// Returns the parsed nodes.
  ///
  /// # Example
  ///
  /// ```rust
  /// let _ =
  ///   germ::ast::Ast::from_string(r#"=> gemini://gem.rest/ GemRest"#).inner();
  /// ```
  #[must_use]
  pub fn inner(&self) -> &[Node] { &self.inner }
}

fn push_marked_line(gemtext: &mut String, marker: &str, text: &str) {
  gemtext.push_str(marker);

  if !text.is_empty() {
    gemtext.push(' ');
    gemtext.push_str(text);
  }
}

fn flush_list(nodes: &mut Vec<Node>, items: &mut Vec<String>) {
  if !items.is_empty() {
    nodes.push(Node::List(std::mem::take(items)));
  }
}

fn after_optional_whitespace(text: &str) -> &str {
  match text.chars().next() {
    Some(character) if character.is_whitespace() =>
      &text[character.len_utf8()..],
    _ => text,
  }
}

fn parse_line(line: &str) -> Node {
  if let Some(link_content) = line.strip_prefix("=>") {
    return parse_link(link_content);
  }

  let heading_level =
    match line.bytes().take_while(|byte| *byte == b'#').count() {
      1 => Some(HeadingLevel::One),
      2 => Some(HeadingLevel::Two),
      3 => Some(HeadingLevel::Three),
      _ => None,
    };

  if let Some(level) = heading_level {
    return Node::Heading {
      level,
      text: after_optional_whitespace(&line[level.marker().len()..]).to_owned(),
    };
  }

  if let Some(quote) = line.strip_prefix('>') {
    return Node::Blockquote(after_optional_whitespace(quote).to_owned());
  }

  if line.is_empty() { Node::Whitespace } else { Node::Text(line.to_owned()) }
}

fn parse_link(link_content: &str) -> Node {
  let target_and_label = link_content.trim_start_matches(char::is_whitespace);
  let target_end = target_and_label
    .find(char::is_whitespace)
    .unwrap_or(target_and_label.len());
  let target = &target_and_label[..target_end];
  let label =
    target_and_label[target_end..].trim_start_matches(char::is_whitespace);

  Node::Link {
    to:   target.to_owned(),
    text: (!label.is_empty()).then(|| label.to_owned()),
  }
}
