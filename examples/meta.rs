fn main() {
  let meta = germ::meta::Meta::from_string(
    r#"text/gemini; charset=utf-8; title="two; parts""#,
  );

  println!("{}", meta.mime());
  println!("{}", meta.parameters()["title"]);
}
