use {
  super::{Error, trust::CertificateAccepted},
  rustls::pki_types::ServerName,
};

const MAX_REQUEST_URL_BYTES: usize = 1024;
const DEFAULT_GEMINI_PORT: u16 = 1965;

pub struct RequestTarget<'url> {
  request_line:    String,
  pub hostname:    &'url str,
  pub server_name: ServerName<'static>,
  pub port:        u16,
}

impl<'url> RequestTarget<'url> {
  pub fn parse(url: &'url url::Url) -> Result<Self, Error> {
    let request_line = build_request_line(url)?;
    let hostname =
      url.domain().ok_or_else(|| invalid_url("Gemini URL has no domain"))?;
    let server_name = ServerName::try_from(hostname.to_owned())
      .map_err(|_| invalid_url("Gemini URL host is not a valid DNS name"))?;

    Ok(Self {
      request_line,
      hostname,
      server_name,
      port: url.port().unwrap_or(DEFAULT_GEMINI_PORT),
    })
  }

  pub fn request_line(&self, _accepted: CertificateAccepted) -> &[u8] {
    self.request_line.as_bytes()
  }
}

fn invalid_url(reason: impl Into<String>) -> Error {
  Error::InvalidUrl(reason.into())
}

fn build_request_line(url: &url::Url) -> Result<String, Error> {
  if url.scheme() == "gemini"
    && (!url.username().is_empty() || url.password().is_some())
  {
    return Err(invalid_url("Gemini URLs cannot contain user information"));
  }

  let mut request_url = url.clone();

  request_url.set_fragment(None);

  let url_bytes = request_url.as_str().as_bytes();

  if url_bytes.len() > MAX_REQUEST_URL_BYTES {
    return Err(invalid_url(format!(
      "Gemini URL exceeds {MAX_REQUEST_URL_BYTES} bytes"
    )));
  }

  if url_bytes.contains(&b'\r') || url_bytes.contains(&b'\n') {
    return Err(invalid_url("Gemini URL contains a line break"));
  }

  Ok(format!("{request_url}\r\n"))
}

#[cfg(test)]
mod tests {
  use {
    super::{MAX_REQUEST_URL_BYTES, build_request_line},
    url::Url,
  };

  #[test]
  fn request_line_omits_fragment() {
    let url = Url::parse("gemini://example.com/path?query#fragment").unwrap();

    assert_eq!(
      build_request_line(&url).unwrap(),
      "gemini://example.com/path?query\r\n"
    );
  }

  #[test]
  fn request_line_enforces_url_byte_limit() {
    let prefix = "gemini://example.com/";
    let accepted = Url::parse(&format!(
      "{prefix}{}",
      "a".repeat(MAX_REQUEST_URL_BYTES - prefix.len())
    ))
    .unwrap();
    let rejected = Url::parse(&format!(
      "{prefix}{}",
      "a".repeat(MAX_REQUEST_URL_BYTES + 1 - prefix.len())
    ))
    .unwrap();

    assert_eq!(
      build_request_line(&accepted).unwrap().len(),
      MAX_REQUEST_URL_BYTES + b"\r\n".len()
    );
    assert!(build_request_line(&rejected).is_err());
  }

  #[test]
  fn request_line_counts_encoded_unicode_bytes() {
    let prefix = "gemini://example.com/";
    let encoded_character_bytes = "%C3%A9".len();
    let accepted = Url::parse(&format!(
      "{prefix}{}é",
      "a"
        .repeat(MAX_REQUEST_URL_BYTES - prefix.len() - encoded_character_bytes)
    ))
    .unwrap();
    let rejected = Url::parse(&format!(
      "{prefix}{}é",
      "a".repeat(
        MAX_REQUEST_URL_BYTES + 1 - prefix.len() - encoded_character_bytes
      )
    ))
    .unwrap();

    assert_eq!(
      build_request_line(&accepted).unwrap().len(),
      MAX_REQUEST_URL_BYTES + b"\r\n".len()
    );
    assert!(build_request_line(&rejected).is_err());
  }

  #[test]
  fn request_line_rejects_user_information() {
    let url = Url::parse("gemini://user:secret@example.com/").unwrap();

    assert!(build_request_line(&url).is_err());
  }
}
