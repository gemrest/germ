use super::{HeadingLevel, Node};

/// A parsed Gemtext document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ast {
  inner:                    Vec<Node>,
  append_final_line_ending: bool,
  line_ending:              &'static str,
  unclosed_preformatted:    bool,
}

impl Ast {
  /// Parses Gemtext, grouping consecutive list items and preformatted lines.
  #[must_use]
  pub fn from_string(value: impl AsRef<str>) -> Self {
    let source = value.as_ref();
    let mut lines = source.lines().peekable();
    let mut document = Self::from_nodes(Vec::new());
    let first_line = source.split_once('\n').map(|(line, _)| line);

    if first_line.is_some_and(|line| line.ends_with('\r')) {
      document.line_ending = "\r\n";
    }

    document.append_final_line_ending = source.ends_with('\n');

    while let Some(line) = lines.next() {
      if let Some(item) = line.strip_prefix("* ") {
        if let Some(Node::List(items)) = document.inner.last_mut() {
          items.push(item.to_owned());
        } else {
          document.inner.push(Node::List(vec![item.to_owned()]));
        }
      } else if let Some(alt_text) = line.strip_prefix("```") {
        let mut text = String::new();

        while let Some(content) = lines.next_if(|line| !line.starts_with("```"))
        {
          text.push_str(content);

          if lines.peek().is_some() || document.append_final_line_ending {
            text.push_str(document.line_ending);
          }
        }

        document.unclosed_preformatted = lines.next().is_none();

        if document.unclosed_preformatted && !text.is_empty() {
          document.append_final_line_ending = false;
        }

        document.inner.push(Node::PreformattedText {
          alt_text: (!alt_text.is_empty()).then(|| alt_text.to_owned()),
          text,
        });
      } else {
        document.inner.push(parse_line(line));
      }
    }

    document
  }

  /// Builds a document from nodes, using LF between lines.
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

      let unclosed =
        self.unclosed_preformatted && index + 1 == self.inner.len();

      node.push_gemtext(&mut gemtext, self.line_ending, unclosed);
    }

    if self.append_final_line_ending {
      gemtext.push_str(self.line_ending);
    }

    gemtext
  }

  /// Returns the nodes in document order.
  #[must_use]
  pub fn inner(&self) -> &[Node] { &self.inner }
}

fn after_optional_whitespace(text: &str) -> &str {
  text.strip_prefix(char::is_whitespace).unwrap_or(text)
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
  let link = link_content.trim_start();
  let (target, label) =
    link.split_once(char::is_whitespace).unwrap_or((link, ""));
  let label = label.trim_start();

  Node::Link {
    to:   target.to_owned(),
    text: (!label.is_empty()).then(|| label.to_owned()),
  }
}
