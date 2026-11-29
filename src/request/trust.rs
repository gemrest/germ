use {
  super::{CertificateStoreError, Error as RequestError},
  rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, Error,
    RootCertStore, SignatureScheme,
    client::danger::{
      HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier,
    },
    crypto::{CryptoProvider, WebPkiSupportedAlgorithms, ring},
    pki_types::{CertificateDer, ServerName, UnixTime},
  },
  std::{collections::HashMap, hash::BuildHasher, sync::Arc, time::SystemTime},
  x509_cert::der::Decode,
};

/// Stores exact server certificates by hostname and port across requests.
///
/// Implementations should persist updates before returning from `save` and
/// coordinate concurrent writers to avoid silently replacing a changed pin.
/// Store methods run synchronously, including during async requests.
pub trait CertificateStore: Send {
  /// Loads the previously trusted DER certificate, if any.
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot read the certificate.
  fn load(
    &mut self,
    hostname: &str,
    port: u16,
  ) -> Result<Option<Vec<u8>>, CertificateStoreError>;

  /// Saves the DER certificate as the trusted certificate for this server.
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot persist the certificate.
  fn save(
    &mut self,
    hostname: &str,
    port: u16,
    certificate: &[u8],
  ) -> Result<(), CertificateStoreError>;
}

/// Keeps certificates in memory, so pins last only as long as the map.
impl<HashBuilder: BuildHasher + Send> CertificateStore
  for HashMap<(String, u16), Vec<u8>, HashBuilder>
{
  fn load(
    &mut self,
    hostname: &str,
    port: u16,
  ) -> Result<Option<Vec<u8>>, CertificateStoreError> {
    Ok(self.get(&(hostname.to_owned(), port)).cloned())
  }

  fn save(
    &mut self,
    hostname: &str,
    port: u16,
    certificate: &[u8],
  ) -> Result<(), CertificateStoreError> {
    self.insert((hostname.to_owned(), port), certificate.to_vec());

    Ok(())
  }
}

#[derive(Debug)]
struct TrustOnFirstUseVerifier {
  signature_algorithms: WebPkiSupportedAlgorithms,
}

impl TrustOnFirstUseVerifier {
  fn new() -> Self {
    Self {
      signature_algorithms: crypto_provider().signature_verification_algorithms,
    }
  }
}

impl ServerCertVerifier for TrustOnFirstUseVerifier {
  fn verify_server_cert(
    &self,
    end_entity: &CertificateDer<'_>,
    _intermediates: &[CertificateDer<'_>],
    _server_name: &ServerName<'_>,
    _ocsp_response: &[u8],
    _now: UnixTime,
  ) -> Result<ServerCertVerified, Error> {
    x509_cert::Certificate::from_der(end_entity)
      .map_err(|_| Error::InvalidCertificate(CertificateError::BadEncoding))?;

    // TOFU pins the exact certificate before sending the URL. Its expiry
    // controls pin replacement; the signature methods verify the handshake.
    Ok(ServerCertVerified::assertion())
  }

  fn verify_tls12_signature(
    &self,
    message: &[u8],
    certificate: &CertificateDer<'_>,
    signature: &DigitallySignedStruct,
  ) -> Result<HandshakeSignatureValid, Error> {
    rustls::crypto::verify_tls12_signature(
      message,
      certificate,
      signature,
      &self.signature_algorithms,
    )
  }

  fn verify_tls13_signature(
    &self,
    message: &[u8],
    certificate: &CertificateDer<'_>,
    signature: &DigitallySignedStruct,
  ) -> Result<HandshakeSignatureValid, Error> {
    rustls::crypto::verify_tls13_signature(
      message,
      certificate,
      signature,
      &self.signature_algorithms,
    )
  }

  fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
    self.signature_algorithms.supported_schemes()
  }
}

// Select the provider explicitly so dependents enabling another rustls
// provider cannot make the process-wide default ambiguous.
fn crypto_provider() -> CryptoProvider { ring::default_provider() }

/// Decides which server certificates a request accepts.
pub enum TrustPolicy<'a> {
  /// Accept certificates that chain to these certificate authorities.
  CertificateAuthorities(&'a RootCertStore),
  /// Accept the certificate pinned in this store, pinning it on first use.
  TrustOnFirstUse(&'a mut dyn CertificateStore),
}

impl TrustPolicy<'_> {
  pub fn client_config(&self) -> Result<ClientConfig, Error> {
    let builder =
      ClientConfig::builder_with_provider(Arc::new(crypto_provider()))
        .with_safe_default_protocol_versions()?;

    Ok(match self {
      Self::CertificateAuthorities(roots) =>
        builder.with_root_certificates((*roots).clone()).with_no_client_auth(),
      Self::TrustOnFirstUse(_) => builder
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(
          TrustOnFirstUseVerifier::new(),
        ))
        .with_no_client_auth(),
    })
  }

  /// Checks the certificate presented after the handshake and before the
  /// request URL is sent.
  pub fn check_certificate(
    &mut self,
    hostname: &str,
    port: u16,
    certificate: Option<&CertificateDer<'_>>,
  ) -> Result<(), RequestError> {
    match self {
      Self::CertificateAuthorities(_) => Ok(()),
      Self::TrustOnFirstUse(store) =>
        check_tofu(&mut **store, hostname, port, certificate),
    }
  }
}

fn check_tofu(
  store: &mut dyn CertificateStore,
  hostname: &str,
  port: u16,
  certificate: Option<&CertificateDer<'_>>,
) -> Result<(), RequestError> {
  let certificate = certificate.ok_or(RequestError::MissingCertificate)?;
  let previous =
    store.load(hostname, port).map_err(RequestError::CertificateStore)?;

  match previous {
    Some(previous) if previous == certificate.as_ref() => Ok(()),
    Some(previous) if !previous_certificate_expired(&previous) =>
      Err(RequestError::CertificateChanged {
        hostname: hostname.to_owned(),
        port,
      }),
    _ => store
      .save(hostname, port, certificate)
      .map_err(RequestError::CertificateStore),
  }
}

fn previous_certificate_expired(certificate: &[u8]) -> bool {
  let Ok(certificate) = x509_cert::Certificate::from_der(certificate) else {
    return false;
  };
  let expires_at = SystemTime::UNIX_EPOCH
    + certificate.tbs_certificate().validity().not_after.to_unix_duration();

  expires_at < SystemTime::now()
}

/// Return the Mozilla CA roots used by the default request functions.
///
/// Callers can add a certificate to this store before passing it to
/// `request_with_roots` to trust a selected self-signed Gemini capsule.
#[must_use]
pub fn default_root_certificates() -> RootCertStore {
  RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() }
}

#[cfg(test)]
mod tests {
  use {
    super::{TrustOnFirstUseVerifier, check_tofu},
    rustls::{
      CertificateError, Error,
      client::danger::ServerCertVerifier,
      pki_types::{CertificateDer, ServerName, UnixTime},
    },
    std::collections::HashMap,
  };

  fn verify_certificate(
    parameters: &rcgen::CertificateParams,
  ) -> Result<(), Error> {
    let key_pair = rcgen::KeyPair::generate().unwrap();
    let certificate = parameters.self_signed(&key_pair).unwrap();

    TrustOnFirstUseVerifier::new().verify_server_cert(
      certificate.der(),
      &[],
      &ServerName::try_from("localhost").unwrap(),
      &[],
      UnixTime::now(),
    )?;

    Ok(())
  }

  #[test]
  fn accepts_certificate_with_unrelated_common_name() {
    let mut parameters = rcgen::CertificateParams::default();

    parameters
      .distinguished_name
      .push(rcgen::DnType::CommonName, "elsewhere.test");

    verify_certificate(&parameters).unwrap();
  }

  #[test]
  fn rejects_malformed_certificate() {
    let error = TrustOnFirstUseVerifier::new()
      .verify_server_cert(
        &CertificateDer::from(vec![1, 2, 3]),
        &[],
        &ServerName::try_from("localhost").unwrap(),
        &[],
        UnixTime::now(),
      )
      .unwrap_err();

    assert_eq!(error, Error::InvalidCertificate(CertificateError::BadEncoding));
  }

  #[test]
  fn pins_are_scoped_to_hostname_and_port() {
    let certificate = CertificateDer::from(vec![1, 2, 3]);
    let other_certificate = CertificateDer::from(vec![4, 5, 6]);
    let mut store = HashMap::new();

    check_tofu(&mut store, "one.test", 1965, Some(&certificate)).unwrap();
    check_tofu(&mut store, "one.test", 1965, Some(&certificate)).unwrap();
    check_tofu(&mut store, "one.test", 1966, Some(&other_certificate)).unwrap();
    check_tofu(&mut store, "two.test", 1965, Some(&other_certificate)).unwrap();
    assert_eq!(store.len(), 3);
    assert!(
      check_tofu(&mut store, "one.test", 1965, Some(&other_certificate))
        .is_err()
    );
  }

  #[test]
  fn replaces_an_expired_certificate() {
    let mut parameters = rcgen::CertificateParams::default();

    parameters.distinguished_name.push(rcgen::DnType::CommonName, "localhost");

    parameters.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    parameters.not_before = rcgen::date_time_ymd(2018, 1, 1);
    parameters.not_after = rcgen::date_time_ymd(2019, 1, 1);

    let key_pair = rcgen::KeyPair::generate().unwrap();
    let expired_certificate =
      parameters.self_signed(&key_pair).unwrap().der().to_vec();
    let replacement = CertificateDer::from(vec![7, 8, 9]);
    let mut store = HashMap::new();

    store.insert(("localhost".to_owned(), 1965), expired_certificate);
    check_tofu(&mut store, "localhost", 1965, Some(&replacement)).unwrap();
    assert_eq!(
      store.get(&("localhost".to_owned(), 1965)),
      Some(&replacement.to_vec())
    );
  }
}
