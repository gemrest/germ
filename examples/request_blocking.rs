use {
  germ::request::{RequestOptions, blocking},
  std::collections::HashMap,
};

fn main() -> anyhow::Result<()> {
  let url = url::Url::parse("gemini://fuwn.net/")?;
  let mut certificates = HashMap::new();
  let response = blocking::request_with_tofu(
    &url,
    &mut certificates,
    &RequestOptions::default(),
  )?;

  println!("{:?} {:?}", response.status(), response.meta());

  Ok(())
}
