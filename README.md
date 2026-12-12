# Germ

[![crates.io](https://img.shields.io/crates/v/germ.svg)](https://crates.io/crates/germ)
[![docs.rs](https://docs.rs/germ/badge.svg)](https://docs.rs/germ)
[![github.com](https://github.com/gemrest/germ/actions/workflows/check.yaml/badge.svg?branch=main)](https://github.com/gemrest/germ/actions/workflows/check.yaml)

Germ is a Gemini client and Gemtext parser for Rust. It can write Gemtext
or render it as HTML or Markdown.

## Usage

```toml
[dependencies]
germ = "0.7.2"
```

```rust
use germ::convert::{from_string, Target};

fn main() {
    let html = from_string("# Fish & Chips", &Target::HTML);

    assert_eq!(html, "<h1>Fish &amp; Chips</h1>");
}
```

### Features

To parse and write Gemtext without extra dependencies, enable only `ast`.

```toml
[dependencies]
germ = { version = "0.7.2", default-features = false, features = ["ast"] }
```

| Feature    | Description                         |
| ---------- | ----------------------------------- |
| `default`  | `ast`, `convert`, `meta`, `request` |
| `ast`      | Parse and generate Gemtext          |
| `blocking` | Blocking Gemini requests            |
| `convert`  | HTML and Markdown rendering         |
| `request`  | Asynchronous Gemini requests        |
| `meta`     | Parse and format response metadata  |
| `macros`   | Gemtext and conversion macros       |
| `quick`    | Build individual Gemtext lines      |

`convert` and `quick` enable `ast`. `macros` enables `convert` and `ast`.

### Examples

The [HTML example](examples/html.rs) runs offline with `cargo run --example html`.
Use `just example <name>` for any [example](examples/).

Germ checks server certificates against trusted certificate authorities by default.

The [async](examples/request.rs) and [blocking](examples/request_blocking.rs)
examples use `request_with_tofu` for a self-signed certificate. They trust
the first certificate on each run. To detect changes across runs, use a
persistent `CertificateStore`.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in this crate by you, as defined in the Apache-2.0 license, shall
be dual licensed as above, without any additional terms or conditions.
