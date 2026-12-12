use {
  crate::request::{Error, Status},
  rustls::SupportedCipherSuite,
  std::ops::Range,
};

const MAX_META_BYTES: usize = 1024;

/// A Gemini response header, body, and connection details.
#[derive(Debug, Clone, PartialEq)]
pub struct Response {
  status: Status,
  meta:   String,
  bytes:  Vec<u8>,
  body:   Range<usize>,
  suite:  Option<SupportedCipherSuite>,
}

impl Response {
  pub(crate) fn parse(
    response_bytes: Vec<u8>,
    cipher_suite: Option<SupportedCipherSuite>,
  ) -> Result<Self, Error> {
    let delimiter = b"\r\n";
    let header_end = response_bytes
      .windows(delimiter.len())
      .position(|window| window == delimiter)
      .ok_or_else(|| malformed("Gemini response header has no CRLF"))?;
    let header_bytes = &response_bytes[..header_end];

    let (tens, ones, meta_bytes) = match header_bytes {
      [tens @ b'0'..=b'9', ones @ b'0'..=b'9', b' ', meta_bytes @ ..] =>
        (tens, ones, meta_bytes),
      // The Gemini specification lets failure and client certificate statuses
      // omit both the space and the message.
      [tens @ b'4'..=b'6', ones @ b'0'..=b'9'] => (tens, ones, &[][..]),
      _ =>
        return Err(malformed(
          "Gemini response header must begin with two digits and a space",
        )),
    };

    if meta_bytes.len() > MAX_META_BYTES {
      return Err(malformed(format!(
        "Gemini response meta exceeds {MAX_META_BYTES} bytes"
      )));
    }

    if meta_bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
      return Err(malformed(
        "Gemini response meta begins with a byte order mark",
      ));
    }

    if meta_bytes.contains(&b'\r') || meta_bytes.contains(&b'\n') {
      return Err(malformed("Gemini response meta contains a line break"));
    }

    let meta = std::str::from_utf8(meta_bytes)
      .map_err(|_| malformed("Gemini response meta is not valid UTF-8"))?
      .to_owned();
    let status_code = i32::from(tens - b'0') * 10 + i32::from(ones - b'0');
    let body = header_end + delimiter.len()..response_bytes.len();

    Ok(Self {
      status: Status::from(status_code),
      meta,
      bytes: response_bytes,
      body,
      suite: cipher_suite,
    })
  }

  /// Returns the status from the response header.
  #[must_use]
  pub const fn status(&self) -> Status { self.status }

  /// Returns the header text after the status code, exactly as received.
  #[must_use]
  pub fn meta(&self) -> &str { &self.meta }

  /// Return the body as text, replacing invalid UTF-8 sequences.
  ///
  /// To inspect the original bytes, use
  /// [`Response::content_bytes`].
  #[must_use]
  pub fn content(&self) -> Option<String> {
    self
      .content_bytes()
      .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
  }

  /// Returns the body bytes, or `None` when the response has no body.
  #[must_use]
  pub fn content_bytes(&self) -> Option<&[u8]> {
    let body = &self.bytes[self.body.clone()];

    (!body.is_empty()).then_some(body)
  }

  /// Returns the total response size in bytes, including the header.
  #[must_use]
  pub const fn size(&self) -> usize { self.body.end }

  /// Returns the negotiated TLS cipher suite, when known.
  #[must_use]
  pub const fn suite(&self) -> Option<SupportedCipherSuite> { self.suite }
}

fn malformed(reason: impl Into<String>) -> Error {
  Error::MalformedResponse(reason.into())
}

#[cfg(test)]
mod tests {
  use {
    super::{MAX_META_BYTES, Response},
    crate::request::{Status, StatusCategory},
  };

  #[test]
  fn parses_header_and_body_without_changing_meta() {
    let response =
      Response::parse(b"20  text/gemini\r\nhello".to_vec(), None).unwrap();

    assert_eq!(response.meta(), " text/gemini");
    assert_eq!(response.content_bytes(), Some(b"hello".as_slice()));
    assert_eq!(response.size(), 22);
  }

  #[test]
  fn rejects_malformed_headers() {
    for header in [
      b"\xc3\xa9 text/gemini\r\n".as_slice(),
      b"2x text/gemini\r\n",
      b"20text/gemini\r\n",
      b"20 text/gemini",
      b"20 bad\nmeta\r\n",
      b"20 \xff\r\n",
      b"20 \xef\xbb\xbfmeta\r\n",
      b"10\r\n",
      b"20\r\n",
      b"30\r\n",
      b"70\r\n",
      b"00\r\n",
      b"4\r\n",
    ] {
      assert!(Response::parse(header.to_vec(), None).is_err(), "{header:?}");
    }
  }

  #[test]
  fn accepts_failure_headers_without_meta() {
    for (header, status) in [
      (b"40\r\n".as_slice(), Status::TemporaryFailure),
      (b"51\r\n", Status::NotFound),
      (b"62\r\n", Status::CertificateNotValid),
    ] {
      let response = Response::parse(header.to_vec(), None).unwrap();

      assert_eq!(response.status(), status);
      assert_eq!(response.meta(), "");
      assert_eq!(response.content_bytes(), None);
    }
  }

  #[test]
  fn enforces_meta_byte_limit() {
    let accepted = format!("20 {}\r\n", "a".repeat(MAX_META_BYTES));
    let rejected = format!("20 {}\r\n", "a".repeat(MAX_META_BYTES + 1));

    assert!(Response::parse(accepted.into_bytes(), None).is_ok());
    assert!(Response::parse(rejected.into_bytes(), None).is_err());
  }

  #[test]
  fn retains_unknown_response_status() {
    let response =
      Response::parse(b"29 text/gemini\r\nbody".to_vec(), None).unwrap();

    assert_eq!(response.status(), Status::Unknown(29));
    assert_eq!(response.status().category(), Some(StatusCategory::Success));
    assert_eq!(response.content_bytes(), Some(b"body".as_slice()));
  }
}
