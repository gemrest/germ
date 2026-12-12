//! Make Gemini requests and get structured results.

use std::time::Duration;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_MAX_RESPONSE_BYTES: usize = 16 * 1024 * 1024;

mod error;
mod response;
mod status;
mod target;
mod trust;

/// Blocking Gemini requests on the calling thread.
#[cfg(feature = "blocking")]
pub mod blocking;

/// Asynchronous Gemini requests on the Tokio runtime.
#[cfg(feature = "request")]
pub mod non_blocking;

#[cfg(feature = "request")] pub use non_blocking::request;
pub use {
  error::{CertificateStoreError, Error},
  response::Response,
  status::{Status, StatusCategory},
  trust::{CertificateStore, default_root_certificates},
};
use {target::RequestTarget, trust::TrustPolicy};

/// Configures time and size limits for all requests and roots for CA trust.
#[derive(Clone, Debug)]
pub struct RequestOptions {
  /// Sets trusted certificate authorities for CA-verified requests.
  /// Defaults to Mozilla roots; TOFU requests ignore this field.
  pub root_certificates:  rustls::RootCertStore,
  /// Limit elapsed time for the request; defaults to 30 seconds.
  pub timeout:            Duration,
  /// Limit response bytes, including the header; defaults to 16 MiB.
  pub max_response_bytes: usize,
}

impl RequestOptions {
  const fn with_roots(root_certificates: rustls::RootCertStore) -> Self {
    Self {
      root_certificates,
      timeout: DEFAULT_TIMEOUT,
      max_response_bytes: DEFAULT_MAX_RESPONSE_BYTES,
    }
  }

  const fn read_limit_bytes(&self) -> u64 {
    self.max_response_bytes.saturating_add(1) as u64
  }

  fn parse_response(
    &self,
    response_bytes: Vec<u8>,
    cipher_suite: Option<rustls::SupportedCipherSuite>,
  ) -> Result<Response, Error> {
    if response_bytes.len() > self.max_response_bytes {
      return Err(Error::ResponseTooLarge {
        limit_bytes: self.max_response_bytes,
      });
    }

    Response::parse(response_bytes, cipher_suite)
  }
}

impl Default for RequestOptions {
  fn default() -> Self { Self::with_roots(default_root_certificates()) }
}
