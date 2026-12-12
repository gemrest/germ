use {
  super::{Error, TrustPolicy},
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

  pub fn verified_request_line(
    &self,
    trust: &mut TrustPolicy<'_>,
    connection: &rustls::ClientConnection,
  ) -> Result<&[u8], Error> {
    let certificate =
      connection.peer_certificates().and_then(|chain| chain.first());

    trust.check_certificate(self.hostname, self.port, certificate)?;

    Ok(self.request_line.as_bytes())
  }
}

fn invalid_url(reason: impl Into<String>) -> Error {
  Error::InvalidUrl(reason.into())
}

fn build_request_line(url: &url::Url) -> Result<String, Error> {
  if !url.username().is_empty() || url.password().is_some() {
    return Err(invalid_url("Gemini URLs cannot contain user information"));
  }

  let request_url = &url[..url::Position::AfterQuery];

  if request_url.len() > MAX_REQUEST_URL_BYTES {
    return Err(invalid_url(format!(
      "Gemini URL exceeds {MAX_REQUEST_URL_BYTES} bytes"
    )));
  }

  if request_url.contains(['\r', '\n']) {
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
  fn request_line_limits_encoded_url_bytes() {
    let prefix = "gemini://example.com/";

    for (suffix, encoded) in [("", ""), ("é", "%C3%A9")] {
      let padding =
        "a".repeat(MAX_REQUEST_URL_BYTES - prefix.len() - encoded.len());
      let accepted = Url::parse(&format!("{prefix}{padding}{suffix}")).unwrap();
      let rejected =
        Url::parse(&format!("{prefix}{padding}{suffix}a")).unwrap();

      assert_eq!(
        build_request_line(&accepted).unwrap().len(),
        MAX_REQUEST_URL_BYTES + b"\r\n".len()
      );
      assert!(build_request_line(&rejected).is_err());
    }
  }

  #[test]
  fn request_line_rejects_user_information() {
    for source in [
      "gemini://user@example.com/",
      "gemini://:placeholder@example.com/",
      "https://user@example.com/",
    ] {
      let url = Url::parse(source).unwrap();

      assert!(build_request_line(&url).is_err(), "{source}");
    }
  }
}
