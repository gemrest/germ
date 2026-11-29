/// A Gemtext AST node.
///
/// Each Gemtext line is a `Node`, and some lines can even be grouped together,
/// such as the `Node::List` `Node`!
///
/// # Gemtext Resources
///
/// - [Gemtext Documentation](https://geminiprotocol.net/docs/gemtext.gmi)
/// - [Gemtext Cheatsheet](https://geminiprotocol.net/docs/cheatsheet.gmi)
/// - [Gemtext Specification](https://geminiprotocol.net/docs/gemtext-specification.gmi)
#[derive(Debug, PartialEq, Clone, Eq)]
pub enum Node {
  /// A text line
  ///
  /// # Example
  ///
  /// ```gemini
  /// This is a text line
  /// ```
  Text(String),
  /// A link line
  ///
  /// # Examples
  ///
  /// ```gemini
  /// => /this-is-the-to This is the text
  ///
  /// => gemini://to.somewhere.link
  /// ```
  Link {
    /// The location that a link line is pointing to
    to:   String,
    /// The text a link line *may* have
    text: Option<String>,
  },
  /// A heading line
  ///
  /// # Examples
  ///
  /// ```gemini
  /// # This is a heading
  ///
  /// ## This is a sub-heading
  ///
  /// ### This is a sub-sub-heading
  /// ```
  Heading {
    /// The level of a heading
    level: HeadingLevel,
    /// The text of a heading
    text:  String,
  },
  /// A collection of sequential list item lines
  ///
  /// # Examples
  ///
  /// ```gemini
  /// * These are
  /// * sequential list
  /// * items.
  /// ```
  List(Vec<String>),
  /// A blockquote line
  ///
  /// # Examples
  ///
  /// ```gemini
  /// > This is a blockquote line
  ///
  /// > This is also a blockquote line
  /// ```
  Blockquote(String),
  /// A preformatted block
  ///
  /// # Examples
  ///
  /// Try to ignore the leading backslash in-front of the triple backticks,
  /// they are there to not confuse the Markdown engine.
  ///
  /// ```gemini
  /// \```This is the alt-text
  /// This is the preformatted block
  ///
  /// This is the rest of the preformatted block
  /// \```
  /// ```
  PreformattedText {
    /// The alt-text on a preformatted block's opening line, if any
    alt_text: Option<String>,
    /// The lines between a preformatted block's opening and closing lines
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
  /// Convert a single [`Node`] of any node type to a Gemtext [`String`]
  #[must_use]
  pub fn to_gemtext(&self) -> String {
    super::Ast::from_nodes(vec![self.to_owned()]).to_gemtext()
  }
}
