#![cfg(any(feature = "blocking", feature = "request"))]

#[cfg(feature = "blocking")] use germ::request::blocking;
#[cfg(feature = "request")] use germ::request::non_blocking;
use {
  germ::request::{
    CertificateStore, CertificateStoreError, Error, RequestOptions, Response,
  },
  rcgen::{CertificateParams, CertifiedKey, KeyPair},
  rustls::{
    CertificateError, ServerConfig, ServerConnection, StreamOwned,
    pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer},
  },
  std::{
    collections::HashMap,
    io::{self, Read, Write},
    net::TcpListener,
    sync::{Arc, mpsc},
    thread::{self, JoinHandle},
    time::Duration,
  },
  url::Url,
};

const HELLO_RESPONSE: &[u8] = b"20 text/gemini\r\nhello";

type ServerThread = JoinHandle<io::Result<Vec<u8>>>;
type TlsServer = (Url, CertificateDer<'static>, ServerThread);
type MemoryCertificates = HashMap<(String, u16), Vec<u8>>;

enum Reply {
  Send(&'static [u8]),
  WaitForDisconnect(mpsc::Sender<()>),
}

struct SaveRejectingCertificates;

impl CertificateStore for SaveRejectingCertificates {
  fn load(
    &mut self,
    _: &str,
    _: u16,
  ) -> Result<Option<Vec<u8>>, CertificateStoreError> {
    Ok(None)
  }

  fn save(
    &mut self,
    _: &str,
    _: u16,
    _: &[u8],
  ) -> Result<(), CertificateStoreError> {
    Err("Certificate store rejected save".into())
  }
}

#[derive(Clone, Copy)]
enum Client {
  #[cfg(feature = "blocking")]
  Blocking,
  #[cfg(feature = "request")]
  NonBlocking,
}

impl Client {
  fn request(self, url: &Url) -> Result<Response, Error> {
    match self {
      #[cfg(feature = "blocking")]
      Self::Blocking => blocking::request(url),
      #[cfg(feature = "request")]
      Self::NonBlocking => block_on(non_blocking::request(url)),
    }
  }

  fn request_with_roots(
    self,
    url: &Url,
    roots: &rustls::RootCertStore,
  ) -> Result<Response, Error> {
    match self {
      #[cfg(feature = "blocking")]
      Self::Blocking => blocking::request_with_roots(url, roots),
      #[cfg(feature = "request")]
      Self::NonBlocking =>
        block_on(non_blocking::request_with_roots(url, roots)),
    }
  }

  fn request_with_options(
    self,
    url: &Url,
    options: &RequestOptions,
  ) -> Result<Response, Error> {
    match self {
      #[cfg(feature = "blocking")]
      Self::Blocking => blocking::request_with_options(url, options),
      #[cfg(feature = "request")]
      Self::NonBlocking =>
        block_on(non_blocking::request_with_options(url, options)),
    }
  }

  fn request_with_tofu(
    self,
    url: &Url,
    store: &mut dyn CertificateStore,
  ) -> Result<Response, Error> {
    let options = RequestOptions::default();

    match self {
      #[cfg(feature = "blocking")]
      Self::Blocking => blocking::request_with_tofu(url, store, &options),
      #[cfg(feature = "request")]
      Self::NonBlocking =>
        block_on(non_blocking::request_with_tofu(url, store, &options)),
    }
  }
}

#[cfg(feature = "request")]
fn block_on<Output>(
  future: impl std::future::Future<Output = Output>,
) -> Output {
  tokio::runtime::Builder::new_current_thread()
    .enable_all()
    .build()
    .unwrap()
    .block_on(future)
}

macro_rules! test_scenarios_with_every_client {
  ($($scenario:ident),* $(,)?) => {
    #[cfg(feature = "blocking")]
    mod blocking_client {
      $(
        #[test]
        fn $scenario() { super::$scenario(super::Client::Blocking); }
      )*
    }

    #[cfg(feature = "request")]
    mod non_blocking_client {
      $(
        #[test]
        fn $scenario() { super::$scenario(super::Client::NonBlocking); }
      )*
    }
  };
}

test_scenarios_with_every_client!(
  tofu_remembers_first_certificate,
  tofu_accepts_ca_certificate_without_names,
  tofu_pins_certificates_regardless_of_validity_dates,
  tofu_replaces_expired_pin_after_tls_signature_verification,
  tofu_rejects_invalid_handshake_signatures,
  tofu_accepts_a_previously_pinned_certificate,
  tofu_rejects_changed_certificate_before_sending_url,
  tofu_rejects_store_failure_before_sending_url,
  tofu_pins_certificate_with_unrelated_hostname,
  request_rejects_untrusted_certificate_before_sending_url,
  request_accepts_explicitly_trusted_certificate,
  request_rejects_wrong_hostname,
  request_preserves_binary_content_at_the_size_limit,
  request_rejects_oversized_response,
  request_times_out_waiting_for_response,
  request_rejects_malformed_header,
);

const fn certificate_error(error: &Error) -> Option<&CertificateError> {
  match error {
    Error::Tls(rustls::Error::InvalidCertificate(reason)) => Some(reason),
    _ => None,
  }
}

fn assert_certificate_error(error: &Error, expected: CertificateError) {
  assert_eq!(
    certificate_error(error),
    Some(&expected),
    "Unexpected TLS error: {error:?}"
  );
}

fn assert_handshake_rejected(server: ServerThread) {
  let error = server.join().unwrap().unwrap_err();

  assert_ne!(error.kind(), io::ErrorKind::TimedOut);
}

fn assert_no_request_sent(server: ServerThread) {
  match server.join().unwrap() {
    Ok(bytes) => assert!(bytes.is_empty()),
    Err(error) => assert!(matches!(
      error.kind(),
      io::ErrorKind::UnexpectedEof | io::ErrorKind::ConnectionReset
    )),
  }
}

fn assert_tofu_pins_served_certificate(
  client: Client,
  (url, certificate, server): TlsServer,
  mut store: MemoryCertificates,
) {
  let response = client.request_with_tofu(&url, &mut store).unwrap();

  assert_eq!(response.content().as_deref(), Some("hello"));
  assert_eq!(store.get(&pin_key(&url)), Some(&certificate.to_vec()));
  assert!(server.join().unwrap().is_ok());
}

fn pin_key(url: &Url) -> (String, u16) {
  ("localhost".to_owned(), url.port().unwrap())
}

fn private_key(key_pair: &KeyPair) -> PrivateKeyDer<'static> {
  PrivatePkcs8KeyDer::from(key_pair.serialize_der()).into()
}

fn self_signed(parameters: CertificateParams) -> CertifiedKey<KeyPair> {
  let signing_key = KeyPair::generate().unwrap();
  let cert = parameters.self_signed(&signing_key).unwrap();

  CertifiedKey { cert, signing_key }
}

fn named_certificate(certificate_name: &str) -> CertifiedKey<KeyPair> {
  self_signed(
    CertificateParams::new(vec![certificate_name.to_owned()]).unwrap(),
  )
}

fn unnamed_ca_certificate() -> CertifiedKey<KeyPair> {
  let mut parameters = CertificateParams::default();

  parameters.distinguished_name = rcgen::DistinguishedName::new();
  parameters.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);

  self_signed(parameters)
}

fn dated_certificate(
  not_before_year: i32,
  not_after_year: i32,
) -> CertifiedKey<KeyPair> {
  let mut parameters =
    CertificateParams::new(vec!["elsewhere.test".to_owned()]).unwrap();

  parameters.not_before = rcgen::date_time_ymd(not_before_year, 1, 1);
  parameters.not_after = rcgen::date_time_ymd(not_after_year, 1, 1);
  parameters.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);

  self_signed(parameters)
}

fn spawn_tls_server(certificate_name: &str) -> TlsServer {
  spawn_certificate_server(named_certificate(certificate_name))
}

fn spawn_certificate_server(certificate: CertifiedKey<KeyPair>) -> TlsServer {
  spawn_responding_server(&certificate, Reply::Send(HELLO_RESPONSE))
}

#[allow(deprecated, reason = "Use the same ring backend as the client")]
fn server_provider() -> Arc<rustls::crypto::CryptoProvider> {
  Arc::new(rustls::crypto::ring::default_provider())
}

fn spawn_responding_server(
  certificate: &CertifiedKey<KeyPair>,
  reply: Reply,
) -> TlsServer {
  let configuration = ServerConfig::builder_with_provider(server_provider())
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(
      vec![certificate.cert.der().clone()],
      private_key(&certificate.signing_key),
    )
    .unwrap();

  spawn_configured_server(configuration, certificate.cert.der().clone(), reply)
}

fn spawn_configured_server(
  configuration: ServerConfig,
  certificate: CertificateDer<'static>,
  reply: Reply,
) -> TlsServer {
  let listener = TcpListener::bind("127.0.0.1:0").unwrap();
  let url = Url::parse(&format!(
    "gemini://localhost:{}/",
    listener.local_addr().unwrap().port()
  ))
  .unwrap();
  let server = thread::spawn(move || {
    let (stream, _) = listener.accept().unwrap();

    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();

    let connection = ServerConnection::new(Arc::new(configuration)).unwrap();
    let mut tls = StreamOwned::new(connection, stream);
    let mut request_buffer = [0; 1024];
    let bytes_read = tls.read(&mut request_buffer)?;

    if bytes_read > 0 {
      match reply {
        Reply::Send(bytes) => {
          tls.write_all(bytes)?;
          tls.conn.send_close_notify();
          tls.flush()?;
        }
        Reply::WaitForDisconnect(request_received) => {
          request_received.send(()).unwrap();
          tls.read_exact(&mut [0])?;
        }
      }
    }

    Ok(request_buffer[..bytes_read].to_vec())
  });

  (url, certificate, server)
}

fn options_with_certificate(
  certificate: &CertificateDer<'static>,
) -> RequestOptions {
  let mut options = RequestOptions {
    root_certificates: rustls::RootCertStore::empty(),
    ..Default::default()
  };

  options.root_certificates.add(certificate.clone()).unwrap();

  options
}

fn tofu_remembers_first_certificate(client: Client) {
  assert_tofu_pins_served_certificate(
    client,
    spawn_tls_server("localhost"),
    MemoryCertificates::default(),
  );
}

fn tofu_accepts_ca_certificate_without_names(client: Client) {
  assert_tofu_pins_served_certificate(
    client,
    spawn_certificate_server(unnamed_ca_certificate()),
    MemoryCertificates::default(),
  );
}

fn tofu_pins_certificates_regardless_of_validity_dates(client: Client) {
  for (not_before_year, not_after_year) in [(2018, 2019), (3000, 3001)] {
    assert_tofu_pins_served_certificate(
      client,
      spawn_certificate_server(dated_certificate(
        not_before_year,
        not_after_year,
      )),
      MemoryCertificates::default(),
    );
  }
}

fn tofu_replaces_expired_pin_after_tls_signature_verification(client: Client) {
  let (url, certificate, server) =
    spawn_certificate_server(unnamed_ca_certificate());
  let mut store = MemoryCertificates::default();

  store
    .insert(pin_key(&url), dated_certificate(2018, 2019).cert.der().to_vec());
  assert_tofu_pins_served_certificate(
    client,
    (url, certificate, server),
    store,
  );
}

fn tofu_rejects_invalid_handshake_signatures(client: Client) {
  for version in [&rustls::version::TLS12, &rustls::version::TLS13] {
    let certificate = unnamed_ca_certificate();
    let other_certificate = unnamed_ca_certificate();
    let mismatched_key = rustls::sign::CertifiedKey::new(
      vec![certificate.cert.der().clone()],
      rustls::crypto::ring::sign::any_supported_type(&private_key(
        &other_certificate.signing_key,
      ))
      .unwrap(),
    );
    let configuration = ServerConfig::builder_with_provider(server_provider())
      .with_protocol_versions(&[version])
      .unwrap()
      .with_no_client_auth()
      .with_cert_resolver(Arc::new(rustls::sign::SingleCertAndKey::from(
        mismatched_key,
      )));
    let (url, _, server) = spawn_configured_server(
      configuration,
      certificate.cert.der().clone(),
      Reply::Send(HELLO_RESPONSE),
    );
    let mut store = MemoryCertificates::default();
    let error = client.request_with_tofu(&url, &mut store).unwrap_err();

    assert_certificate_error(&error, CertificateError::BadSignature);
    assert!(store.is_empty());
    assert_handshake_rejected(server);
  }
}

fn tofu_accepts_a_previously_pinned_certificate(client: Client) {
  let (url, certificate, server) = spawn_tls_server("localhost");
  let mut store = MemoryCertificates::default();

  store.insert(pin_key(&url), certificate.to_vec());
  assert_tofu_pins_served_certificate(
    client,
    (url, certificate, server),
    store,
  );
}

fn tofu_rejects_changed_certificate_before_sending_url(client: Client) {
  let (url, certificate, server) = spawn_tls_server("localhost");
  let different_certificate =
    named_certificate("localhost").cert.der().to_vec();
  let mut store = MemoryCertificates::default();

  store.insert(pin_key(&url), different_certificate.clone());

  let error = client.request_with_tofu(&url, &mut store).unwrap_err();

  assert!(
    matches!(&error, Error::CertificateChanged { hostname, port }
      if hostname == "localhost" && Some(*port) == url.port()),
    "{error:?}"
  );
  assert_ne!(different_certificate, certificate.to_vec());
  assert_eq!(store.get(&pin_key(&url)), Some(&different_certificate));
  assert_no_request_sent(server);
}

fn tofu_rejects_store_failure_before_sending_url(client: Client) {
  let (url, _, server) = spawn_tls_server("localhost");
  let error =
    client.request_with_tofu(&url, &mut SaveRejectingCertificates).unwrap_err();

  assert!(matches!(error, Error::CertificateStore(_)), "{error:?}");
  assert!(
    std::error::Error::source(&error)
      .is_some_and(|source| source.to_string().contains("rejected save"))
  );
  assert_no_request_sent(server);
}

fn tofu_pins_certificate_with_unrelated_hostname(client: Client) {
  assert_tofu_pins_served_certificate(
    client,
    spawn_tls_server("elsewhere.test"),
    MemoryCertificates::default(),
  );
}

fn request_rejects_untrusted_certificate_before_sending_url(client: Client) {
  let (url, _, server) = spawn_tls_server("localhost");
  let error = client.request(&url).unwrap_err();

  assert_certificate_error(&error, CertificateError::UnknownIssuer);
  assert_handshake_rejected(server);
}

fn request_accepts_explicitly_trusted_certificate(client: Client) {
  let (mut url, certificate, server) = spawn_tls_server("localhost");
  let mut roots = rustls::RootCertStore::empty();

  url.set_fragment(Some("not-sent"));
  roots.add(certificate).unwrap();

  let response = client.request_with_roots(&url, &roots).unwrap();

  assert_eq!(response.content().as_deref(), Some("hello"));
  assert_eq!(
    server.join().unwrap().unwrap(),
    format!("gemini://localhost:{}/\r\n", url.port().unwrap()).as_bytes()
  );
}

fn request_rejects_wrong_hostname(client: Client) {
  let (url, certificate, server) = spawn_tls_server("elsewhere.test");
  let mut roots = rustls::RootCertStore::empty();

  roots.add(certificate).unwrap();

  let error = client.request_with_roots(&url, &roots).unwrap_err();

  assert!(
    matches!(
      certificate_error(&error),
      Some(CertificateError::NotValidForNameContext { .. })
    ),
    "Unexpected TLS error: {error:?}"
  );
  assert_handshake_rejected(server);
}

fn request_preserves_binary_content_at_the_size_limit(client: Client) {
  let bytes = b"20 application/octet-stream\r\n\0\xff\r\n";
  let (url, certificate, server) = spawn_responding_server(
    &named_certificate("localhost"),
    Reply::Send(bytes),
  );
  let mut options = options_with_certificate(&certificate);

  options.max_response_bytes = bytes.len();

  let response = client.request_with_options(&url, &options).unwrap();

  assert_eq!(response.size(), bytes.len());
  assert_eq!(response.meta(), "application/octet-stream");
  assert_eq!(response.content_bytes(), Some(b"\0\xff\r\n".as_slice()));
  assert_eq!(response.content().as_deref(), Some("\0�\r\n"));
  assert!(server.join().unwrap().is_ok());
}

fn request_rejects_oversized_response(client: Client) {
  let (url, certificate, server) = spawn_tls_server("localhost");
  let mut options = options_with_certificate(&certificate);

  options.max_response_bytes = HELLO_RESPONSE.len() - 1;

  let error = client.request_with_options(&url, &options).unwrap_err();

  assert!(
    matches!(error, Error::ResponseTooLarge { limit_bytes }
      if limit_bytes == HELLO_RESPONSE.len() - 1),
    "{error:?}"
  );
  assert!(server.join().is_ok());
}

fn request_times_out_waiting_for_response(client: Client) {
  let loopback = "127.0.0.1";
  let (received, request_received) = mpsc::channel();
  let (mut url, certificate, server) = spawn_responding_server(
    &named_certificate(loopback),
    Reply::WaitForDisconnect(received),
  );
  let mut options = options_with_certificate(&certificate);

  url.set_host(Some(loopback)).unwrap();

  options.timeout = Duration::from_millis(500);

  let error = client.request_with_options(&url, &options).unwrap_err();

  assert!(matches!(error, Error::Timeout), "{error:?}");
  assert_eq!(error.to_string(), "Gemini request timed out");
  request_received.recv_timeout(Duration::from_secs(1)).unwrap();
  assert!(server.join().is_ok());
}

fn request_rejects_malformed_header(client: Client) {
  let (url, certificate, server) = spawn_responding_server(
    &named_certificate("localhost"),
    Reply::Send(b"\xc3\xa9 text/gemini\r\nhello"),
  );
  let options = options_with_certificate(&certificate);
  let error = client.request_with_options(&url, &options).unwrap_err();

  assert!(matches!(error, Error::MalformedResponse(_)), "{error:?}");
  assert!(error.to_string().contains("two digits and a space"));
  assert!(server.join().is_ok());
}
