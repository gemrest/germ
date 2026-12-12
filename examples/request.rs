use {
  germ::request::{RequestOptions, non_blocking},
  std::collections::HashMap,
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
  let url = url::Url::parse("gemini://fuwn.net/")?;
  let mut certificates = HashMap::new();
  let response = non_blocking::request_with_tofu(
    &url,
    &mut certificates,
    &RequestOptions::default(),
  )
  .await?;

  println!("{:?} {:?}", response.status(), response.meta());

  Ok(())
}
