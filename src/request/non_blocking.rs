use {
  crate::request::{
    Error, RequestOptions, RequestTarget, Response, TrustPolicy,
    trust::CertificateStore,
  },
  std::sync::Arc,
  tokio::io::{AsyncReadExt, AsyncWriteExt},
};

/// Requests a Gemini URL using the default certificate authorities.
///
/// For self-signed capsules, see [`request_with_roots`] and
/// [`request_with_tofu`].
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

/// Requests a Gemini URL with trust on first use.
///
/// The [`CertificateStore`] checks or records the certificate before the URL
/// is sent. The timeout and size limit apply. The configured roots are ignored.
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
    let request_line =
      target.verified_request_line(&mut trust, tls.get_ref().1)?;

    tls.write_all(request_line).await?;

    let mut response_bytes = Vec::new();

    tls
      .take(options.read_limit_bytes())
      .read_to_end(&mut response_bytes)
      .await?;

    options.parse_response(response_bytes, cipher_suite)
  })
  .await
  .map_err(|_| Error::Timeout)?
}
