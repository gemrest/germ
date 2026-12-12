//! Parse and format Gemini response metadata.

use std::{borrow::Cow, collections::HashMap, fmt::Display};

const MIME_SPECIAL_CHARACTERS: &[u8] = b"()<>@,;:\\\"/[]?=";

fn is_mime_token(value: &str) -> bool {
  !value.is_empty()
    && value.bytes().all(|byte| {
      byte.is_ascii_graphic() && !MIME_SPECIAL_CHARACTERS.contains(&byte)
    })
}

fn parse_parameter(parameter: &str, parameters: &mut HashMap<String, String>) {
  let Some((name, value)) = parameter.trim().split_once('=') else {
    return;
  };
  let name = name.trim();
  let value = value.trim();

  if !is_mime_token(name) {
    return;
  }

  let value = if let Some(quoted) = value.strip_prefix('"') {
    let Some(quoted) = quoted.strip_suffix('"') else {
      return;
    };
    let mut unescaped = String::with_capacity(quoted.len());
    let mut characters = quoted.chars();

    while let Some(character) = characters.next() {
      if character == '\\' {
        let Some(escaped) = characters.next() else {
          return;
        };

        unescaped.push(escaped);
      } else if character == '"' {
        return;
      } else {
        unescaped.push(character);
      }
    }

    unescaped
  } else {
    value.to_owned()
  };

  parameters.insert(name.to_owned(), value);
}

/// A MIME type and its parameters from a successful Gemini response.
///
/// ```
/// use germ::meta::Meta;
///
/// let meta = Meta::from_string(r#"text/gemini; title="one; two""#);
///
/// assert_eq!(meta.mime(), "text/gemini");
/// assert_eq!(meta.parameters()["title"], "one; two");
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Meta {
  mime:       String,
  parameters: HashMap<String, String>,
}

impl Display for Meta {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    write!(f, "{}", self.mime)?;

    let mut sorted_parameters: Vec<_> = self.parameters.iter().collect();

    sorted_parameters.sort_unstable();

    for (key, value) in sorted_parameters {
      write!(f, "; {key}=")?;

      if is_mime_token(value) {
        write!(f, "{value}")?;
      } else {
        write!(f, "\"")?;

        for character in value.chars() {
          if matches!(character, '"' | '\\') {
            write!(f, "\\")?;
          }

          write!(f, "{character}")?;
        }

        write!(f, "\"")?;
      }
    }

    Ok(())
  }
}

impl Meta {
  /// Creates an empty `Meta`.
  #[must_use]
  pub fn new() -> Self { Self::default() }

  /// Parses a MIME type and its semicolon-separated parameters. Whitespace
  /// around the MIME type is removed.
  #[must_use]
  pub fn from_string<'a>(meta: impl Into<Cow<'a, str>>) -> Self {
    let meta = meta.into();
    let (mime, parameters_source) = meta.split_once(';').unwrap_or((&meta, ""));
    let mime = mime.trim().to_owned();
    let mut parameters = HashMap::new();
    let mut parameter_start = 0;
    let mut quoted = false;
    let mut escaped = false;

    for (index, character) in parameters_source.char_indices() {
      if escaped {
        escaped = false;

        continue;
      }

      match character {
        '\\' if quoted => escaped = true,
        '"' => quoted = !quoted,
        ';' if !quoted => {
          parse_parameter(
            &parameters_source[parameter_start..index],
            &mut parameters,
          );

          parameter_start = index + 1;
        }
        _ => {}
      }
    }

    if !quoted {
      parse_parameter(&parameters_source[parameter_start..], &mut parameters);
    }

    Self { mime, parameters }
  }

  /// Returns the MIME type.
  #[must_use]
  pub fn mime(&self) -> &str { &self.mime }

  /// Returns mutable access to the MIME type.
  pub const fn mime_mut(&mut self) -> &mut String { &mut self.mime }

  /// Returns the parameters.
  #[must_use]
  pub const fn parameters(&self) -> &HashMap<String, String> {
    &self.parameters
  }

  /// Returns mutable access to the parameters.
  pub const fn parameters_mut(&mut self) -> &mut HashMap<String, String> {
    &mut self.parameters
  }
}
