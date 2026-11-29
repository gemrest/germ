use std::{error, fmt, io};

/// The error a [`CertificateStore`](super::CertificateStore) returns when it
/// cannot load or save a certificate.
pub type CertificateStoreError = Box<dyn error::Error + Send + Sync>;

/// An error from making a Gemini request.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
  /// The URL cannot be sent as a Gemini request.
  InvalidUrl(String),
  /// Connecting, reading, or writing failed.
  Io(io::Error),
  /// The request did not finish within the configured timeout.
  Timeout,
  /// TLS setup or the handshake failed, including certificate validation.
  Tls(rustls::Error),
  /// The server presented no certificate.
  MissingCertificate,
  /// The server's certificate differs from its unexpired pinned certificate.
  CertificateChanged {
    /// The hostname the certificate was pinned for.
    hostname: String,
    /// The port the certificate was pinned for.
    port:     u16,
  },
  /// The certificate store failed to load or save a certificate.
  CertificateStore(CertificateStoreError),
  /// The response is larger than the configured limit.
  ResponseTooLarge {
    /// The configured limit, including the header.
    limit_bytes: usize,
  },
  /// The response header does not follow the Gemini protocol.
  MalformedResponse(String),
}

impl fmt::Display for Error {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::InvalidUrl(reason) | Self::MalformedResponse(reason) =>
        formatter.write_str(reason),
      Self::Io(error) => error.fmt(formatter),
      Self::Timeout => formatter.write_str("Gemini request timed out"),
      Self::Tls(error) => error.fmt(formatter),
      Self::MissingCertificate =>
        formatter.write_str("Gemini server did not provide a certificate"),
      Self::CertificateChanged { hostname, port } => write!(
        formatter,
        "Gemini server certificate changed for {hostname}:{port}"
      ),
      Self::CertificateStore(error) =>
        write!(formatter, "Gemini certificate store failed: {error}"),
      Self::ResponseTooLarge { limit_bytes } =>
        write!(formatter, "Gemini response exceeds {limit_bytes} bytes"),
    }
  }
}

impl error::Error for Error {
  fn source(&self) -> Option<&(dyn error::Error + 'static)> {
    match self {
      Self::Io(error) => Some(error),
      Self::Tls(error) => Some(error),
      Self::CertificateStore(error) => Some(error.as_ref()),
      _ => None,
    }
  }
}

impl From<io::Error> for Error {
  // TLS failures and the blocking client's deadline surface as I/O errors, so
  // this recovers the specific error a caller can match on. Other timeouts
  // come from the operating system and stay I/O errors.
  fn from(error: io::Error) -> Self {
    #[cfg(feature = "blocking")]
    let Err(error) = error.downcast::<super::blocking::DeadlineElapsed>()
    else {
      return Self::Timeout;
    };

    match error.downcast::<rustls::Error>() {
      Ok(tls_error) => Self::Tls(tls_error),
      Err(error) => Self::Io(error),
    }
  }
}

impl From<rustls::Error> for Error {
  fn from(error: rustls::Error) -> Self { Self::Tls(error) }
}
