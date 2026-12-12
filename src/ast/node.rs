/// A Gemtext line, a run of list items, or a preformatted block.
#[derive(Debug, PartialEq, Clone, Eq)]
pub enum Node {
  /// A plain text line.
  Text(String),
  /// A link, such as `=> / Home`.
  Link {
    /// An absolute or relative URL.
    to:   String,
    /// The optional label following the URL.
    text: Option<String>,
  },
  /// A heading beginning with one to three hashes.
  Heading {
    /// The number of leading hashes.
    level: HeadingLevel,
    /// The heading without its marker.
    text:  String,
  },
  /// Consecutive `* ` lines without their markers.
  List(Vec<String>),
  /// A quote without its leading `>` marker.
  Blockquote(String),
  /// A block delimited by lines beginning with three backticks.
  PreformattedText {
    /// The text after the opening backticks, if present.
    alt_text: Option<String>,
    /// The literal content, including line endings.
    text:     String,
  },
  /// An empty line.
  Whitespace,
}

/// The level of a Gemtext heading line.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum HeadingLevel {
  /// A `#` heading.
  One,
  /// A `##` heading.
  Two,
  /// A `###` heading.
  Three,
}

impl HeadingLevel {
  pub(super) const fn marker(self) -> &'static str {
    match self {
      Self::One => "#",
      Self::Two => "##",
      Self::Three => "###",
    }
  }
}

impl Node {
  /// Serialises this node as Gemtext, using LF between lines.
  #[must_use]
  pub fn to_gemtext(&self) -> String {
    let mut gemtext = String::new();

    self.push_gemtext(&mut gemtext, "\n", false);

    gemtext
  }

  pub(super) fn push_gemtext(
    &self,
    gemtext: &mut String,
    line_ending: &str,
    unclosed: bool,
  ) {
    match self {
      Self::Text(text) => gemtext.push_str(text),

      Self::Link { to, text } => {
        push_marked_line(gemtext, "=>", to);

        if let Some(text) = text {
          gemtext.push(' ');
          gemtext.push_str(text);
        }
      }

      Self::Heading { level, text } =>
        push_marked_line(gemtext, level.marker(), text),

      Self::List(items) =>
        for (item_index, item) in items.iter().enumerate() {
          if item_index > 0 {
            gemtext.push_str(line_ending);
          }

          gemtext.push_str("* ");
          gemtext.push_str(item);
        },

      Self::Blockquote(text) => push_marked_line(gemtext, ">", text),

      Self::PreformattedText { alt_text, text } => {
        gemtext.push_str("```");
        gemtext.push_str(alt_text.as_deref().unwrap_or_default());

        if !unclosed || !text.is_empty() {
          gemtext.push_str(line_ending);
          gemtext.push_str(text);
        }

        if !unclosed {
          if !text.is_empty() && !text.ends_with('\n') {
            gemtext.push_str(line_ending);
          }

          gemtext.push_str("```");
        }
      }

      Self::Whitespace => {}
    }
  }
}

fn push_marked_line(gemtext: &mut String, marker: &str, text: &str) {
  gemtext.push_str(marker);

  if !text.is_empty() {
    gemtext.push(' ');
    gemtext.push_str(text);
  }
}
