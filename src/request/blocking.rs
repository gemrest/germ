use {
  crate::request::{
    Error, RequestOptions, RequestTarget, Response, TrustPolicy,
    trust::CertificateStore,
  },
  std::{
    io::{self, Read, Write},
    net::{TcpStream, ToSocketAddrs},
    sync::Arc,
    time::{Duration, Instant},
  },
};

// Tokio caps timer deadlines at about 30 years instead of failing, so the
// blocking client does the same for a timeout too large to represent.
const LONGEST_TIMEOUT: Duration = Duration::from_secs(60 * 60 * 24 * 365 * 30);

// Recompute the timeout before each TLS read and write so partial I/O shares
// one request deadline.
struct DeadlineStream {
  stream:   TcpStream,
  deadline: Instant,
}

impl Read for DeadlineStream {
  fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
    let remaining_duration = remaining_time(self.deadline)?;

    self.stream.set_read_timeout(Some(remaining_duration))?;

    self.stream.read(buffer).map_err(normalize_timeout)
  }
}

impl Write for DeadlineStream {
  fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
    let remaining_duration = remaining_time(self.deadline)?;

    self.stream.set_write_timeout(Some(remaining_duration))?;

    self.stream.write(buffer).map_err(normalize_timeout)
  }

  fn flush(&mut self) -> io::Result<()> { self.stream.flush() }
}

fn remaining_time(deadline: Instant) -> io::Result<Duration> {
  deadline
    .checked_duration_since(Instant::now())
    .filter(|duration| !duration.is_zero())
    .ok_or_else(|| io::ErrorKind::TimedOut.into())
}

// A socket timeout reports `WouldBlock` on some platforms and `TimedOut` on
// others.
fn normalize_timeout(error: io::Error) -> io::Error {
  if error.kind() == io::ErrorKind::WouldBlock {
    io::ErrorKind::TimedOut.into()
  } else {
    error
  }
}

/// Make a request to a Gemini server. The `url` **should** be prefixed with a
/// scheme (e.g. "gemini://").
///
/// # Example
///
/// ```rust,no_run
/// fn main() -> anyhow::Result<()> {
///   let url = url::Url::parse("gemini://fuwn.me")?;
///   let response = germ::request::blocking::request(&url)?;
///
///   println!("{response:?}");
///
///   Ok(())
/// }
/// ```
///
/// # Errors
///
/// Returns an error for an invalid URL, failed connection or TLS validation,
/// elapsed timeout, oversized response, or malformed response header.
pub fn request(url: &url::Url) -> Result<Response, Error> {
  request_with_options(url, &RequestOptions::default())
}

/// Make a request using the supplied trusted certificate authorities.
///
/// The supplied roots replace the default Mozilla roots. To keep those roots,
/// start with `default_root_certificates()` before adding a capsule's DER
/// certificate with `RootCertStore::add`. Added certificates become trust
/// anchors, not exact fingerprint pins. The server name and certificate
/// validity period are still checked. Default time and size limits apply.
///
/// # Errors
///
/// Returns an error for an invalid URL, failed connection or TLS validation,
/// elapsed timeout, oversized response, or malformed response header.
pub fn request_with_roots(
  url: &url::Url,
  roots: &rustls::RootCertStore,
) -> Result<Response, Error> {
  let options = RequestOptions::with_roots(roots.clone());

  request_with_options(url, &options)
}

/// Make a request with the supplied certificate, time, and size limits.
///
/// The timeout covers connection, TLS, sending, and receiving. Hostname lookup
/// uses the system resolver and may outlast the timeout before returning.
/// The response limit includes the header and rejects an oversized response.
///
/// # Errors
///
/// Returns an error for an invalid URL, failed connection or TLS validation,
/// elapsed timeout, oversized response, or malformed response header.
pub fn request_with_options(
  url: &url::Url,
  options: &RequestOptions,
) -> Result<Response, Error> {
  request_with_trust(
    url,
    options,
    TrustPolicy::CertificateAuthorities(&options.root_certificates),
  )
}

/// Makes a request using a caller-owned trust-on-first-use certificate store.
///
/// The first certificate is saved after TLS signature verification and before
/// the request URL is sent.
/// Later requests require the same certificate. An expired certificate may be
/// replaced; an unexpected change before expiry returns an error. The store
/// must persist the certificate for this policy to work across process runs.
/// TOFU uses the timeout and response size limits in `options` and ignores
/// `options.root_certificates`.
/// TOFU accepts well-formed certificates regardless of their names, validity
/// dates, or CA flags, and verifies TLS handshake signatures. A stored
/// certificate's expiry date determines when its pin may be replaced.
///
/// # Errors
///
/// Returns an error for TLS or pin validation, store failure, timeout,
/// oversized response, or malformed response.
pub fn request_with_tofu(
  url: &url::Url,
  store: &mut dyn CertificateStore,
  options: &RequestOptions,
) -> Result<Response, Error> {
  request_with_trust(url, options, TrustPolicy::TrustOnFirstUse(store))
}

fn request_with_trust(
  url: &url::Url,
  options: &RequestOptions,
  trust: TrustPolicy<'_>,
) -> Result<Response, Error> {
  let deadline = Instant::now() + options.timeout.min(LONGEST_TIMEOUT);

  // The operating system can also time out a connection, so only a timeout
  // after the deadline is the request's own.
  request_before_deadline(url, options, trust, deadline).map_err(|error| {
    match error {
      Error::Io(error)
        if error.kind() == io::ErrorKind::TimedOut
          && remaining_time(deadline).is_err() =>
        Error::Timeout,
      error => error,
    }
  })
}

fn request_before_deadline(
  url: &url::Url,
  options: &RequestOptions,
  mut trust: TrustPolicy<'_>,
  deadline: Instant,
) -> Result<Response, Error> {
  let target = RequestTarget::parse(url)?;
  let config = trust.client_config()?;
  let mut connection_error =
    io::Error::new(io::ErrorKind::AddrNotAvailable, "No server address found");
  let mut connected_stream = None;

  for address in (target.hostname, target.port).to_socket_addrs()? {
    match TcpStream::connect_timeout(&address, remaining_time(deadline)?) {
      Ok(stream) => {
        connected_stream = Some(stream);

        break;
      }
      Err(error) => connection_error = error,
    }
  }

  let mut stream = DeadlineStream {
    stream: connected_stream.ok_or(connection_error)?,
    deadline,
  };
  let mut connection = rustls::ClientConnection::new(
    Arc::new(config),
    target.server_name.clone(),
  )?;

  connection.complete_io(&mut stream)?;

  let accepted = trust.check_certificate(
    target.hostname,
    target.port,
    connection.peer_certificates().and_then(|chain| chain.first()),
  )?;
  let mut tls = rustls::Stream::new(&mut connection, &mut stream);

  tls.write_all(target.request_line(accepted))?;

  let mut response_bytes = Vec::new();

  Read::take(&mut tls, options.read_limit_bytes())
    .read_to_end(&mut response_bytes)?;

  options.parse_response(&response_bytes, tls.conn.negotiated_cipher_suite())
}
