<p align="center">
    <img src="asset/image/halfin.webp" width="40%" alt="A Bitcoin Node Runner (Hal Finney)">
</p>

# halfin

[![crates.io][crates-badge]](https://crates.io/crates/halfin)
[![docs.rs][docs-badge]](https://docs.rs/halfin)
[![rustc][rustc-badge]](https://blog.rust-lang.org/2025/02/20/Rust-1.85.0/)
[![license-mit-apache][license-badge]](https://github.com/luisschwab/halfin/blob/master/LICENSE-MIT)
[![test suite][rust-badge]](https://github.com/luisschwab/halfin/actions/workflows/rust.yml)
[![cross builds][cross-badge]](https://github.com/luisschwab/halfin/actions/workflows/cross.yml)
[![Coverage][coverage-badge]](https://codecov.io/gh/luisschwab/halfin)

[crates-badge]: https://img.shields.io/crates/v/halfin.svg
[docs-badge]: https://img.shields.io/badge/docs.rs-halfin-green
[rustc-badge]: https://img.shields.io/badge/rustc-1.85.0%2B-orange.svg?label=MSRV
[license-badge]: https://img.shields.io/badge/License-MIT%2FApache--2.0-red.svg
[rust-badge]: https://github.com/luisschwab/halfin/actions/workflows/rust.yml/badge.svg
[cross-badge]: https://github.com/luisschwab/halfin/actions/workflows/cross.yml/badge.svg
[coverage-badge]: https://img.shields.io/codecov/c/github/luisschwab/halfin/master?label=Coverage

> A runner for bitcoin nodes and indexers 🏃‍♂️

Use this crate to start Bitcoin nodes and indexers from Rust tests. It starts the
implementations in the table below and gives each process its own data directory.

## Supported Implementations

| Kind           | Implementation          | Version        | Feature Flag          | Notes                                 |
|----------------|-------------------------|----------------|-----------------------|---------------------------------------|
| Node           | [`Bitcoin Core`]        | `v32.1`        | `bitcoind`            |                                       |
| Node           | [`btcd`]                | `v0.28.0`      | `btcd`                |                                       |
| Node           | [`Floresta`]            | `v0.10.0`      | `florestad`           |                                       |
| Node           | [`utreexod`]            | `v0.6.0`       | `utreexod`            |                                       |
|                |                         |                |                       |                                       |
| Indexer        | [`Blockstream/electrs`] | `251e99d`      | `blockstream_electrs` | Unsupported on Windows                |
| Indexer        | [`ElectrumX`]           | `v2.0.1`       | `electrumx`           | Python 3.10 (3.11 on Windows ARM64)   |
| Indexer        | [`Frigate`]             | `v1.6.2`       | `frigate`             | Unsupported on Windows                |
| Indexer        | [`mempool/electrs`]     | `v3.3.0`       | `mempool_electrs`     | Unsupported on Windows                |
| Indexer        | [`romanz/electrs`]      | `v0.12.1`      | `romanz_electrs`      |                                       |
|                |                         |                |                       |                                       |
| Node/Indexer   | [`libbitcoin-server`]   | `c97c472`      | `libbitcoin`          | Unsupported on Windows / Mainnet-only |

[`Bitcoin Core`]: <https://github.com/bitcoin/bitcoin>
[`bitcoind`]: <https://github.com/bitcoin/bitcoin>
[`btcd`]: <https://github.com/btcsuite/btcd>
[`Floresta`]: <https://github.com/getfloresta/Floresta>
[`florestad`]: <https://github.com/getfloresta/Floresta>
[`utreexod`]: <https://github.com/utreexo/utreexod>
[`Blockstream/electrs`]: <https://github.com/Blockstream/electrs>
[`ElectrumX`]: <https://github.com/spesmilo/electrumx>
[`Frigate`]: <https://github.com/sparrowwallet/frigate>
[`mempool/electrs`]: <https://github.com/mempool/electrs>
[`romanz/electrs`]: <https://github.com/romanz/electrs>
[`libbitcoin-server`]: <https://github.com/libbitcoin/libbitcoin-server>

When you enable a feature, [`build.rs`](./build.rs) downloads the required
executable during compilation. It checks the archive against a SHA256 checksum.

## Minimum Supported Rust Version

Rust 1.85.0 is the minimum supported version. The crate supports all feature
combinations on this version.

## License

Licensed under either of

* Apache License, Version 2.0, ([LICENSE-APACHE](LICENSE-APACHE) or <https://www.apache.org/licenses/LICENSE-2.0>)
* MIT license ([LICENSE-MIT](LICENSE-MIT) or <https://opensource.org/licenses/MIT>)

at your option.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in the work by you, as defined in the Apache-2.0
license, shall be dual licensed as above, without any additional terms or
conditions.
