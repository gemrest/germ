use {
  crate::request::{
    Error, RequestOptions, RequestTarget, Response, TrustPolicy,
    trust::CertificateStore,
  },
  std::sync::Arc,
  tokio::io::{AsyncReadExt, AsyncWriteExt},
};

/// Make a request to a Gemini server.
///
/// The `url` **should** be prefixed with a scheme (e.g. "gemini://").
///
/// # Example
///
/// ```rust,no_run
/// #[tokio::main]
/// async fn main() -> anyhow::Result<()> {
///   let url = url::Url::parse("gemini://fuwn.me")?;
///   let response = germ::request::request(&url).await?;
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
pub async fn request(url: &url::Url) -> Result<Response, Error> {
  request_with_options(url, &RequestOptions::default()).await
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
pub async fn request_with_roots(
  url: &url::Url,
  roots: &rustls::RootCertStore,
) -> Result<Response, Error> {
  let options = RequestOptions::with_roots(roots.clone());

  request_with_options(url, &options).await
}

/// Make a request with the supplied certificate, time, and size limits.
///
/// The timeout covers connection, TLS, sending, and receiving. The response
/// limit includes the header and rejects an oversized response.
///
/// # Errors
///
/// Returns an error for an invalid URL, failed connection or TLS validation,
/// elapsed timeout, oversized response, or malformed response header.
pub async fn request_with_options(
  url: &url::Url,
  options: &RequestOptions,
) -> Result<Response, Error> {
  request_with_trust(
    url,
    options,
    TrustPolicy::CertificateAuthorities(&options.root_certificates),
  )
  .await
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
pub async fn request_with_tofu(
  url: &url::Url,
  store: &mut dyn CertificateStore,
  options: &RequestOptions,
) -> Result<Response, Error> {
  request_with_trust(url, options, TrustPolicy::TrustOnFirstUse(store)).await
}

async fn request_with_trust(
  url: &url::Url,
  options: &RequestOptions,
  mut trust: TrustPolicy<'_>,
) -> Result<Response, Error> {
  let target = RequestTarget::parse(url)?;
  let config = trust.client_config()?;

  tokio::time::timeout(options.timeout, async {
    let stream =
      tokio::net::TcpStream::connect((target.hostname, target.port)).await?;
    let connector = tokio_rustls::TlsConnector::from(Arc::new(config));
    let mut tls = connector.connect(target.server_name.clone(), stream).await?;
    let cipher_suite = tls.get_ref().1.negotiated_cipher_suite();

    let accepted = trust.check_certificate(
      target.hostname,
      target.port,
      tls.get_ref().1.peer_certificates().and_then(|chain| chain.first()),
    )?;

    tls.write_all(target.request_line(accepted)).await?;

    let mut response_bytes = Vec::new();

    tls
      .take(options.read_limit_bytes())
      .read_to_end(&mut response_bytes)
      .await?;

    options.parse_response(&response_bytes, cipher_suite)
  })
  .await
  .map_err(|_| Error::Timeout)?
}
