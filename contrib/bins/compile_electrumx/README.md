# ElectrumX binary builder

Use this Cargo example to build `ElectrumX` launchers for `halfin`.

The builder is a Cargo example. It uses `xshell` from `dev-dependencies`.

## Build prerequisites

Install `uv`, `cross`, `cargo-xwin`, `zig`, and `cmake` before you run the builder.
Start Docker to build the Linux wheels.
The builder creates a CPython 3.10 virtual environment in `tmp/build-venv`.
It builds the ElectrumX wheel from the pinned GitHub tag, builds or reuses a
native `plyvel` wheel for each target, and downloads the remaining dependency wheels.

Install `uv` if it is missing:

```sh
cargo install --git https://github.com/astral-sh/uv uv
```

## Runtime prerequisites

Install the matching Python interpreter with `venv` support. On first use, the
launcher extracts its bundled wheels, installs them in a private virtual
environment, and starts `electrumx_server`. The native `plyvel` wheel includes
LevelDB on all six targets.

- macOS and Linux use `python3.10` by default.
- Windows x86_64 uses `py -3.10` by default.
- Windows ARM64 uses `py -3.11` by default.

If the default command is not on `PATH`, set `PYTHON=/path/to/python`.

## Usage

From the repository root, run:

```sh
just compile-bins compile-electrumx
```

The builder uses existing archives on later runs. To rebuild all targets, run:

```sh
cargo run --example compile-electrumx -- --force
```

The builder uses the `spesmilo/electrumx` release tag from
`src/indexer/electrumxd/versions.rs` (currently `2.0.1`). It
clones or updates the source tree under:

```text
contrib/bins/compile_electrumx/tmp/electrumx
```

It writes archives and checksums under:

```text
contrib/bins/compile_electrumx/dist/electrumx-2.0.1/
```

Output files:

```text
electrumx-darwin-amd64.tar.gz
electrumx-darwin-arm64.tar.gz
electrumx-linux-amd64.tar.gz
electrumx-linux-arm64.tar.gz
electrumx-windows-amd64.zip
electrumx-windows-arm64.zip
electrumx-2.0.1-SHA256SUMS
```

Unix archives contain exactly one file:

```text
electrumx
```

Windows archives contain exactly one file:

```text
electrumx.exe
```

Upload the archives to `indexer/electrumx/electrumx-2.0.1/` on `bin.luisschwab.net`.
Copy the checksum file to `sha256/indexer/electrumx/` in this repository.

## Notes

ElectrumX is a Python project. Each archive contains a Rust launcher with
Python wheels. The builder keeps source files and build files in `tmp/`.
It uses Cargo for macOS, `cross` for Linux, and `cargo-xwin` for Windows.
It checks each archive and writes a `SHA256SUMS` file.

The upstream project declares Unix support. This builder also makes Windows
launchers. Windows ARM64 uses CPython 3.11 because the standalone CPython
provider does not publish CPython 3.10 for that target.
