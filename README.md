# japanese-address-parser

[![Docs](https://docs.rs/japanese-address-parser/badge.svg)](https://docs.rs/japanese-address-parser)
[![Crates.io (latest)](https://img.shields.io/crates/v/japanese-address-parser)](https://crates.io/crates/japanese-address-parser)
![Rust Version](https://img.shields.io/badge/rust%20version-%3E%3D1.75.0-orange)
[![Unit test & Integration test](https://github.com/YuukiToriyama/japanese-address-parser/actions/workflows/run-test.yaml/badge.svg?branch=main)](https://github.com/YuukiToriyama/japanese-address-parser/actions/workflows/run-test.yaml)

A Rust library for parsing Japanese addresses.

## Usage

Add the following to your `Cargo.toml`.

```toml
[dependencies]
japanese-address-parser = "0.3"
```

### Async Version

```rust
use japanese_address_parser::parser::Parser;

#[tokio::main]
async fn main() {
    let parser: Parser = Default::default();
    let parse_result = parser.parse("東京都千代田区丸の内1-1-1").await;
    println!("{:?}", parse_result);
}
```

### Blocking Version

```rust
use japanese_address_parser::parser::Parser;

fn main() {
    let parser: Parser = Default::default();
    let parse_result = parser.parse_blocking("東京都千代田区丸の内1-1-1"); // `parse_blocking()` is available on `blocking` feature only
    println!("{:?}", parse_result);
}
```

### Local Geolonia v2 (native Rust)

Open the generated `api/` directory containing `ja.json` and `ja/<prefecture>/<municipality>.json`. The constructor reads the town and municipality lists once. Reuse the returned parser throughout a batch. All subsequent lookups use memory or local files.

```rust
use japanese_address_parser::parser::Parser;

fn main() -> std::io::Result<()> {
    let parser = Parser::from_v2_directory("/data/geolonia-v2/api")?;
    let parsed = parser.parse("東京都新宿区中井一丁目1番1号")?;
    println!("{} {}", parsed.address.town, parsed.address.rest);
    println!("{:?}", parsed.normalized.point);
    let town_only = parser.normalize("東京都新宿区中井一丁目1番1号", 3)?;
    assert_eq!(town_only.level, 3);
    Ok(())
}
```

Use Geolonia’s `run:01_make_prefecture_city` and `run:02_make_machi_aza` build steps for a town-level snapshot. For residential and parcel matching, build the full snapshot with `npm run run:all`, including the byte ranges and the `-住居表示.txt` and `-地番.txt` files. Keep each snapshot directory immutable for the lifetime of its parser. A requested detail file that is missing or truncated raises an I/O error. [Geolonia v2 build and data attribution](https://github.com/geolonia/japanese-addresses-v2#readme)

`parse_with_level(address, level)` and `normalize(address, level)` accept 1 (prefecture), 2 (municipality), 3 (town) or 8 (verified residential or parcel number). `parse(address)` defaults to 8. The legacy `address.town` and `address.rest` retain their split. The separate normalized result has `pref`, `city`, `town`, `addr`, `other`, `level`, `point`, and source `metadata`. A matched koaza may extend the normalized town. Unmatched fields are omitted from serialized output. The WGS84 point carries its own level, so a verified number can use a town or municipality position when the detailed record has no coordinates. A completely unmatched input returns level 0. [Upstream result format](https://github.com/geolonia/normalize-japanese-addresses#readme)

### Geolonia v2 over HTTPS (native Rust)

```rust
use japanese_address_parser::{parser::Parser, v2::DEFAULT_V2_URL};

fn main() -> std::io::Result<()> {
    let parser = Parser::from_v2_url(DEFAULT_V2_URL)?;
    for input in ["東京都新宿区中井一丁目1番1号", "東京都新宿区北町1-1"] {
        let n = parser.normalize(input, 8)?;
        println!("{input} {} {:?}", n.level, n.point);
    }
    Ok(())
}
```

Opening an HTTPS parser fetches `ja.json` once. Levels 1 and 2 use that index alone. At levels 3 and 8, the parser fetches and indexes each visited municipality’s town list on first use. For house or parcel lookups, it requests the town’s byte range and keeps recently used sections in memory, up to 1,024 sections and 32 MiB in total. Different numbers in the same section reuse the download. Concurrent workers sharing a parser also share these caches. Failed fetches return an I/O error and can be retried on the next call.

Reuse one parser per batch. Opening a new parser fetches the current upstream index and starts fresh caches. For a mirror, pass its `api` directory URL or the full `api/ja.json` URL. The HTTPS API is synchronous. In a Tokio application, construct and use it in `spawn_blocking`.

## Wasm support

[![npmjs](https://img.shields.io/npm/v/%40toriyama/japanese-address-parser)](https://www.npmjs.com/package/@toriyama/japanese-address-parser)

This crate is designed to be buildable for `wasm32-unknown-unknown` with `wasm-pack`.
Pre-compiled wasm module is available on npmjs.com

You can run this crate on your browser. For more details, see [wasm module's README](wasm/README.md).

## Python support(experimental)

[![PyPI - Version](https://img.shields.io/pypi/v/japanese-address-parser-py)](https://pypi.org/project/japanese-address-parser-py/)

This library can be called from the Python world. For more details, see [python module's README](python/README.md).

## MCP server(experimental)

[![Crates.io (latest)](https://img.shields.io/crates/v/japanese-address-parser-mcp)](https://crates.io/crates/japanese-address-parser-mcp)

This library provides an MCP (Model Context Protocol) server implementation that allows AI models and tools to integrate Japanese address parsing capabilities.  
The MCP server is available as a separate package: [`japanese-address-parser-mcp`](https://crates.io/crates/japanese-address-parser-mcp)  

## Road to v1

The goals of this library are as follows.

- Supports not only wasm but also multiple platforms and architectures.
- Enables more advanced normalization. For example, provides more detailed analysis than town level.
- Returns the location of the given address.
- Enables processing of town names that no longer exist due to municipal mergers.

## Documentation

For further information on architecture, integration, and parsing processes, see
the [documentation index](docs/README.md).

## Support

This software is maintained by [YuukiToriyama](https://github.com/yuukitoriyama).
If you have any questions, please create a new issue.

## Acknowledgements

This software was inspired
by [@geolonia/normalize-japanese-addresses](https://github.com/geolonia/normalize-japanese-addresses).  
In addition, the parsing process uses [Geolonia 住所データ](https://github.com/geolonia/japanese-addresses) which is
provided by [株式会社Geolonia](https://www.geolonia.com/company/).

## License

This crate is distributed under the terms of the MIT license.
