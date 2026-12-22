// SPDX-License-Identifier: MIT OR Apache-2.0

//! Build the four `florestad` release archives from the tag used by halfin.

use std::env;
use std::error::Error;
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;

use bitcoin_hashes::sha256;
use tempfile::NamedTempFile;
use xshell::Shell;
use xshell::cmd;

include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/node/florestad/versions.rs"
));

/// Upstream release source.
const REPO: &str = "https://github.com/getfloresta/Floresta.git";

/// Rust target triples and the corresponding archive names expected by halfin.
const TARGETS: &[(&str, &str)] = &[
    ("aarch64-apple-darwin", "florestad-darwin-arm64.tar.gz"),
    ("x86_64-unknown-linux-gnu", "florestad-linux-amd64.tar.gz"),
    ("aarch64-unknown-linux-gnu", "florestad-linux-arm64.tar.gz"),
    ("x86_64-pc-windows-msvc", "florestad-windows-amd64.zip"),
];

fn main() -> Result<(), Box<dyn Error>> {
    let mut force = false;
    for arg in env::args().skip(1) {
        match arg.as_str() {
            "--force" => force = true,
            "-h" | "--help" => {
                println!("Usage: cargo run --example compile-floresta -- [--force]");
                return Ok(());
            }
            _ => return Err(format!("unknown argument: {arg}").into()),
        }
    }

    let sh = Shell::new()?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("contrib/bins/compile_floresta");
    let version_dir = format!("florestad-{FLORESTAD_VERSION}");
    let dist = root.join("dist").join(&version_dir);
    let sums_path = dist.join(format!("{version_dir}-SHA256SUMS"));
    fs::create_dir_all(&dist)?;
    if TARGETS
        .iter()
        .any(|(_, name)| force || !dist.join(name).is_file())
    {
        if !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            return Err("run the four-target builder on an Apple Silicon Mac".into());
        }
        let source = checkout(&sh, &root.join("tmp"))?;
        let work = tempfile::tempdir_in(&dist)?;
        for &(triple, name) in TARGETS {
            let archive = dist.join(name);
            if !force && archive.is_file() {
                println!("Reusing {name}");
                continue;
            }
            println!("Building {name}");
            let bin = build_binary(&sh, &root, &source, triple)?;
            let staged = work.path().join(name);
            if bin.extension() == Some(OsStr::new("exe")) {
                cmd!(sh, "zip -qj {staged} {bin}").run()?;
            } else {
                let release = bin.parent().expect("binary has a release directory");
                cmd!(sh, "tar -czf {staged} -C {release} florestad")
                    .env("COPYFILE_DISABLE", "1")
                    .run()?;
            }
            check_archive(&sh, &staged)?;
            if sums_path.exists() {
                fs::remove_file(&sums_path)?;
            }
            fs::rename(staged, archive)?;
        }
    }

    let mut sums = NamedTempFile::new_in(&dist)?;
    for &(_, name) in TARGETS {
        let archive = dist.join(name);
        check_archive(&sh, &archive)?;
        writeln!(sums, "{}  {name}", sha256::Hash::hash(&fs::read(archive)?))?;
    }
    sums.persist(&sums_path)?;
    println!("Archives and checksums: {}", dist.display());
    Ok(())
}

/// Clone the pinned tag once, and check the source before reusing it.
fn checkout(sh: &Shell, work: &Path) -> Result<PathBuf, Box<dyn Error>> {
    let tag = format!("v{FLORESTAD_VERSION}");
    // cross uses the checkout directory name in a Docker image reference.
    let release = work.join(&tag);
    let source = release.join("floresta");
    if !source.exists() {
        fs::create_dir_all(&release)?;
        let temp = tempfile::tempdir_in(&release)?;
        let dest = temp.path().join("source");
        cmd!(sh, "git clone --depth 1 --branch {tag} {REPO} {dest}").run_echo()?;
        fs::rename(dest, &source)?;
    }
    let sh = sh.with_current_dir(&source);
    let revision = format!("refs/tags/{tag}^{{commit}}");
    if cmd!(sh, "git remote get-url origin").read()? != REPO
        || cmd!(sh, "git rev-parse HEAD").read()? != cmd!(sh, "git rev-parse {revision}").read()?
        || !cmd!(sh, "git status --porcelain").read()?.is_empty()
    {
        return Err(format!("expected a clean {tag} checkout in {}", source.display()).into());
    }
    Ok(source)
}

/// Compile the daemon with the upstream lockfile and verify the resulting target.
fn build_binary(
    sh: &Shell,
    root: &Path,
    source: &Path,
    triple: &str,
) -> Result<PathBuf, Box<dyn Error>> {
    let sh = sh.with_current_dir(source);
    // Linux build scripts run inside cross's Linux container; keep them separate
    // from the macOS host executables that Cargo and cargo-xwin produce.
    let (build, target_dir, format, arch) = match triple {
        "aarch64-apple-darwin" => (cmd!(sh, "cargo build"), "target", "Mach-O", "arm64"),
        "x86_64-pc-windows-msvc" => {
            cmd!(sh, "rustup target add {triple}").run_echo()?;
            let build = cmd!(sh, "cargo xwin build --cross-compiler clang-cl")
                .env(
                    "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS",
                    "-Ctarget-feature=+crt-static",
                )
                .env("CMAKE_TOOLCHAIN_FILE", root.join("windows-toolchain.cmake"));
            (build, "target", "PE32+", "x86-64")
        }
        "x86_64-unknown-linux-gnu" | "aarch64-unknown-linux-gnu" => {
            let build = cmd!(sh, "cross build")
                .env("CROSS_CONFIG", root.join("Cross.toml"))
                .env("DOCKER_DEFAULT_PLATFORM", "linux/amd64");
            let arch = if triple.starts_with("aarch64") {
                "aarch64"
            } else {
                "x86-64"
            };
            (build, "target/cross", "ELF", arch)
        }
        _ => return Err(format!("unsupported target: {triple}").into()),
    };
    build
        .args([
            "--locked",
            "--release",
            "--bin",
            "florestad",
            "--target",
            triple,
            "--target-dir",
            target_dir,
        ])
        .run_echo()?;
    let exe = if triple.ends_with("msvc") {
        "florestad.exe"
    } else {
        "florestad"
    };
    let bin = source
        .join(target_dir)
        .join(triple)
        .join("release")
        .join(exe);
    let info = cmd!(sh, "file -b {bin}").read()?;
    if !info.contains(format) || !info.contains(arch) {
        return Err(format!("expected {format} {arch} for {triple}, got {info}").into());
    }
    if triple == "aarch64-apple-darwin"
        && cmd!(sh, "{bin} --version").read()? != format!("florestad v{FLORESTAD_VERSION}")
    {
        return Err(format!("unexpected florestad version for {triple}").into());
    }
    Ok(bin)
}

/// Verify the layout consumed by halfin before publishing archive checksums.
fn check_archive(sh: &Shell, archive: &Path) -> Result<(), Box<dyn Error>> {
    let (entries, expected) = if archive.extension() == Some(OsStr::new("zip")) {
        cmd!(sh, "unzip -tqq {archive}").run()?;
        (cmd!(sh, "unzip -Z1 {archive}").read()?, "florestad.exe")
    } else {
        (cmd!(sh, "tar -tzf {archive}").read()?, "florestad")
    };
    if entries != expected {
        return Err(format!("unexpected contents in {}: {entries}", archive.display()).into());
    }
    Ok(())
}
