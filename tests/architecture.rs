//! Guards module boundaries that the compiler cannot enforce on its own.

const TRANSPORT_SOURCES: [(&str, &str); 2] = [
  ("blocking", include_str!("../src/request/blocking.rs")),
  ("non_blocking", include_str!("../src/request/non_blocking.rs")),
];

// Each pattern belongs to the shared request module, so a transport using it
// directly has started a second implementation of that rule.
const SHARED_REQUEST_RULES: [&str; 5] = [
  "Response::parse",
  "max_response_bytes",
  ".domain()",
  "ClientConfig::builder",
  "DEFAULT_GEMINI_PORT",
];

#[test]
fn transports_delegate_shared_request_rules() {
  for (transport, source) in TRANSPORT_SOURCES {
    for rule in SHARED_REQUEST_RULES {
      assert!(
        !source.contains(rule),
        "The {transport} transport uses `{rule}` directly; use the shared \
         request module instead."
      );
    }
  }
}
