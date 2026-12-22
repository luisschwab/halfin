# Build the Floresta archives

Run the example from the repository root on an Apple Silicon Mac.

```sh
cargo run --example compile-floresta
```

The example checks out the upstream tag pinned in `src/node/florestad/versions.rs`
and builds `florestad` with its default features and upstream `Cargo.lock`.

| Target | Build command | Archive |
|--------|---------------|---------|
| macOS ARM64 | `cargo build` | `florestad-darwin-arm64.tar.gz` |
| Linux x86_64 | `cross build` | `florestad-linux-amd64.tar.gz` |
| Linux ARM64 | `cross build` | `florestad-linux-arm64.tar.gz` |
| Windows x86_64 | `cargo xwin build` | `florestad-windows-amd64.zip` |

## Prerequisites

Install the Xcode Command Line Tools and Rust via rustup. Use Homebrew and
Cargo to install the remaining build tools.

```sh
brew install boost cmake llvm lld ninja nasm
export PATH="$(brew --prefix llvm)/bin:$(brew --prefix lld)/bin:$PATH"
cargo install --locked cross cargo-xwin
```

Start Docker Desktop with Linux AMD64 emulation enabled. The Linux targets use
`Cross.toml` to install Boost and configure the C++ kernel build. The Windows
target uses the MSVC SDK managed by `cargo-xwin` and the included CMake toolchain.
It links the C and C++ runtimes statically so the executable runs without the
Visual C++ Redistributable.

## Outputs

The source checkout and Cargo build cache live under `contrib/bins/compile_floresta/tmp/`.
The four archives and `florestad-<version>-SHA256SUMS` are written to
`contrib/bins/compile_floresta/dist/florestad-<version>/`. Rerun the command
to resume after a failed target. To rebuild every archive, pass `-- --force`.

When publishing, copy the manifest to `sha256/node/florestad/` and upload the
matching archives to `node/florestad/florestad-<version>/` on `bin.luisschwab.net`.
