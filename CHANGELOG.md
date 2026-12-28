# Changelog

## [Unreleased]

* Bump `cargo-rbmt` to v0.6.1

## [0.8.0] – 2026-12-22

* Bump `Bitcoin Core` to v32.1
* Bump `btcd` to v0.28.0
* Bump `Floresta` to v0.10.0
* Bump `Blockstream/electrs` to commit `251e99d`
* Bump `ElectrumX` to v2.0.1
* Bump `Frigate` to v1.6.2
* Bump `romanz/electrs` to v0.12.1
* Bump `libbitcoin-server` to commit `c97c472`
* Bump `serde_json` to v1.0.157
* Drop `bin.lab.vinteum.org` binary mirror
* Bump CI action dependencies and address Zizmor audit
* Bump tools and toolchains
* Bump `corepc-regtest-client` to v0.19
* Bump `bitreq` to v0.4.4

## [0.7.1] – 2026-10-25

* Replace `corepc-client` with `corepc-regtest-client` and bump it to v0.18
* Bump `bitreq` to v0.4.3

## [0.7.0] – 2026-09-17

* Add `LibbitcoinD` at commit `3620f1d`
* Add `FrigateD` at v1.5.3
* Rename `ElectrsD`/`electrs` to `RomanzElectrsD`/`romanz_electrs`
* Add `BlockstreamElectrsD` at commit `4b1a018`

## [0.6.0] – 2026-09-15

* Bump `romanz/electrs` to v0.12.0
* Add `BtcD`
* Add `MempoolElectrsD`
* Introduce `Cargo-maximum.lock`
* Add code coverage testing by way of `cargo-llvm-cov`
* Add `fixed_peers` to `NodeArgs`
* Relax dependency versions
* Replace repeated feature gates with `halfin_node` and `halfin_indexer` aliases
* Don't print Python version on `ElectrumxD` instantiation
* Exclude all features from `[package.metadata.rbmt.test]`, since
  `cargo-rbmt` already runs an `--all-features` test unconditionally
* Remove `bitcoind` and `utreexod` from the `default` feature
* Rewrite documentation following [ASD-STE100](https://asd-ste100.org)
* Refactor errors into `Error`, `NodeError`, and `IndexerError`
* Refactor module structure
* `FlorestaD` support
* Drop unused `which` dependency
* `ElectrumxD`: assert Python is available at runtime
* Fix naming inconsistencies
* Bump `bitcoin_hashes` to v1.1.0
* Add and apply `rustfmt.toml`
* Bump `cargo-rbmt` to v0.5.2
* Drop `sample_strategy = "all"` and manually select feature combinations
* Add the `Indexer` trait and let `ElectrsD` and `ElectrumxD` accept `&impl Node` backends
* Add typed, owned node and indexer configurations exposed through `get_config`
* Kill orphaned `electrumx.exe` processes on Windows

## [0.5.0] – 2026-07-01

* ElectrumX support
* Enable `txindex` on `BitcoinD` by default
* Use `ELECTRS_VERSION` from `electrsd/versions.rs` on the binary building script
* Move errors to `error.rs`
* Add and apply `rust-bitcoin` lints
* Condense RBMT metadata
* Add CI job to assert PR bisectability
* Use `[package.metadata.rbmt.tools]` for `cargo-audit` and `zizmor`
* Increase dependabot's cooldown to 60 days
* Bump `cargo-rbmt` to v0.4.1
* Bump `cargo-rbmt` to v0.4.0
* Bump `utreexod` to v0.6.0
* Add [`bin.lab.vinteum.org`](https://bin.lab.vinteum.org) binary download mirror
* Refactor `build.rs`
* Drop version suffix from feature names
* Lock modules behind the respective feature
* Lock `electrum-client` dependency behind `electrs_0_11_1` feature
* Add `BitcoinD::invalidate_blocks`
* Replace `ElectrsD` free-function wait helpers with `ElectrsD::wait_until_*`
  methods that have an optional `timeout` parameter.
* Make `ElectrsD` block waits verify both expected height and block hash using
  Electrum header notifications.
* Add `ElectrsD` reorg coverage to verify the indexer follows replacement chain tips.

[Unreleased]: https://github.com/luisschwab/halfin/compare/v0.8.0...HEAD

[0.7.1]: https://github.com/luisschwab/halfin/compare/v0.7.1...v0.8.0
[0.7.1]: https://github.com/luisschwab/halfin/compare/v0.7.0...v0.7.1
[0.7.0]: https://github.com/luisschwab/halfin/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/luisschwab/halfin/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/luisschwab/halfin/compare/v0.4.0...v0.5.0
