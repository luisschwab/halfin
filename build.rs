// SPDX-License-Identifier: MIT OR Apache-2.0

//! Get the program files for the enabled backends.
//!
//! This build script obtains required archives and verifies their checksums.
//! It extracts the required program files and caches them in the build directory.
//! It gives each file path to Cargo in a compile-time environment variable.

#[cfg(any(
    feature = "bitcoind",
    feature = "btcd",
    feature = "florestad",
    feature = "libbitcoin",
    feature = "utreexod",
    feature = "blockstream_electrs",
    feature = "electrumx",
    feature = "frigate",
    feature = "mempool_electrs",
    feature = "romanz_electrs"
))]
/// Shared binary download and extraction helpers.
mod binary {
    use std::collections::hash_map::RandomState;
    use std::env;
    use std::ffi::OsStr;
    use std::fs;
    use std::fs::File;
    use std::hash::BuildHasher;
    use std::io;
    use std::io::BufRead;
    use std::io::BufReader;
    use std::path::Path;
    pub(crate) use std::path::PathBuf;
    use std::process::Command;
    use std::process::Stdio;
    use std::str::FromStr;
    use std::time::Duration;

    use bitcoin_hashes::sha256;
    use bitreq::Method;
    use bitreq::Request;
    use bitreq::Url;
    use flate2::read::GzDecoder;
    use tar::Archive;

    /// Download timeout for each request, in seconds.
    const BIN_DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(180);

    /// Base URLs for binary archive downloads.
    const BIN_DOWNLOAD_MIRRORS: &[&str] = &["https://bin.luisschwab.net"];

    /// Return the root directory used to cache extracted binaries.
    fn download_directory() -> PathBuf {
        if let Ok(path) = env::var("HALFIN_BIN_DIR") {
            PathBuf::from(path)
        } else {
            PathBuf::from(env::var("OUT_DIR").unwrap()).join("bin")
        }
    }

    /// Mark extracted Unix executables as runnable.
    #[cfg(unix)]
    fn set_executable(file: &File) {
        use std::os::unix::fs::PermissionsExt;

        let mut perms = file.metadata().unwrap().permissions();
        perms.set_mode(0o755);
        file.set_permissions(perms).unwrap();
    }

    /// Build metadata to download, verify, cache, and supply a binary.
    pub(crate) struct Binary {
        /// Name of the executable inside the downloaded archive.
        pub(crate) name: &'static str,

        /// Human-readable implementation name displayed in build warnings.
        pub(crate) implementation: &'static str,

        /// Version displayed in build warnings and used in destination paths.
        pub(crate) version: &'static str,

        /// Compile-time environment variable that contains the extracted binary path.
        pub(crate) env_var: &'static str,

        /// Prefix for the versioned directory that stores this binary.
        pub(crate) destination_dir_prefix: &'static str,

        /// Bundled `SHA256SUMS` file for the binary archives.
        pub(crate) checksum_file: PathBuf,

        /// Category and implementation directory for this binary on the mirror.
        pub(crate) remote_dir: &'static str,

        /// Version-specific remote directory for this binary on the mirror.
        pub(crate) remote_version_dir: PathBuf,

        /// Platform-specific archive selected by the binary module.
        pub(crate) archive_filename: PathBuf,

        /// Enables ad hoc signing for extracted macOS `AArch64` binaries.
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        pub(crate) codesign_on_macos_aarch64: bool,
    }

    impl Binary {
        /// Return the versioned directory name used for this binary.
        fn destination_dir_name(&self) -> String {
            format!("{}-{}", self.destination_dir_prefix, self.version)
        }

        /// Return the non-Windows path for the `HALFIN_*_PATH` variable.
        fn destination_path(&self, download_directory: &Path) -> PathBuf {
            download_directory
                .join(self.destination_dir_name())
                .join(self.name)
        }

        /// Return the executable path to check for an existing cached binary.
        fn existing_path(&self, download_directory: &Path) -> PathBuf {
            let path = self.destination_path(download_directory);

            if cfg!(windows) {
                path.with_extension("exe")
            } else {
                path
            }
        }

        /// Return the archive URL for the selected platform and mirror.
        fn download_url(&self, base_url: &str, archive_filename: &str) -> Url {
            Url::parse(&format!(
                "{}/{}/{}/{}",
                base_url,
                self.remote_dir,
                self.remote_version_dir.display(),
                archive_filename
            ))
            .unwrap()
        }

        /// Randomly select a mirror from [`BIN_DOWNLOAD_MIRRORS`].
        fn random_download_base_url_index(&self) -> usize {
            RandomState::new().hash_one((
                self.name,
                self.version,
                self.remote_dir,
                &self.remote_version_dir,
                &self.archive_filename,
            )) as usize
                % BIN_DOWNLOAD_MIRRORS.len()
        }

        /// Download, verify, and extract this binary.
        ///
        /// Extract the binary to `<OUT_DIR>/bin/<destination-dir-prefix>-<VERSION>/<name>`.
        /// If `HALFIN_BIN_DIR` is set, extract it below that directory instead.
        ///
        /// Do not download the binary if the expected archive is already in the cache.
        pub(crate) fn download_and_install(self) {
            println!("cargo:rerun-if-changed={}", self.checksum_file.display());

            let download_directory = download_directory();
            fs::create_dir_all(&download_directory)
                .map_err(|e| {
                    format!(
                        "Cannot create `{}` download directory at={}: {:?}",
                        self.name,
                        download_directory.display(),
                        e
                    )
                })
                .unwrap();

            let destination_path = self.destination_path(&download_directory);

            // Emit the binary path as an environment variable so runtime helpers can pick it up.
            println!(
                "cargo:rustc-env={}={}",
                self.env_var,
                destination_path.display()
            );

            let expected_hash = self.expected_sha256();

            let existing_path = self.existing_path(&download_directory);
            if existing_path.exists() {
                if self.cached_archive_hash_matches(&download_directory, expected_hash) {
                    println!(
                        "cargo:warning=Found cached `{}` @ v{} at `{}`, skipping download...",
                        self.implementation,
                        self.version,
                        existing_path.display(),
                    );
                    return;
                }

                println!(
                    "cargo:warning=Cached `{}` @ v{} at `{}` is stale, re-downloading...",
                    self.implementation,
                    self.version,
                    existing_path.display(),
                );
            }

            let archive_bytes = self.download_archive();
            self.install_archive(&archive_bytes, &download_directory, expected_hash);
        }

        /// Install an archive containing an entire application and its runtime.
        #[cfg(feature = "frigate")]
        pub(crate) fn download_bundle_and_install(self) {
            println!("cargo:rerun-if-changed={}", self.checksum_file.display());
            let root = download_directory();
            fs::create_dir_all(&root).unwrap();
            let launcher = self.destination_path(&root);
            println!("cargo:rustc-env={}={}", self.env_var, launcher.display());
            let hash = self.expected_sha256();
            if launcher.is_file() && self.cached_archive_hash_matches(&root, hash) {
                println!(
                    "cargo:warning=Found cached `{}` @ v{} at `{}`, skipping download...",
                    self.implementation,
                    self.version,
                    launcher.display()
                );
                return;
            }
            let bytes = self.download_archive();
            self.verify_archive_hash(&bytes, hash);
            let destination = self.destination_directory(&root);
            if destination.exists() {
                fs::remove_dir_all(&destination).unwrap();
            }
            fs::create_dir_all(&destination).unwrap();
            let mut archive = Archive::new(GzDecoder::new(bytes.as_slice()));
            for entry in archive.entries().unwrap() {
                let mut entry = entry.unwrap();
                entry
                    .unpack_in(&destination)
                    .expect("Failed to extract Frigate bundle");
            }
            assert!(
                launcher.is_file(),
                "Frigate launcher missing at {}",
                launcher.display()
            );
            fs::write(self.archive_hash_marker_path(&root), format!("{hash}\n")).unwrap();
        }

        /// Return the directory that stores this binary and its cache metadata.
        fn destination_directory(&self, download_directory: &Path) -> PathBuf {
            download_directory.join(self.destination_dir_name())
        }

        /// Return the sidecar file that contains the archive hash of the extracted binary.
        fn archive_hash_marker_path(&self, download_directory: &Path) -> PathBuf {
            self.destination_directory(download_directory)
                .join(".archive.sha256")
        }

        /// Return whether the archive hash of the cached binary is the expected hash.
        fn cached_archive_hash_matches(
            &self,
            download_directory: &Path,
            expected_hash: sha256::Hash,
        ) -> bool {
            let marker_path = self.archive_hash_marker_path(download_directory);
            fs::read_to_string(&marker_path)
                .is_ok_and(|hash| hash.trim() == expected_hash.to_string())
        }

        /// Get the expected SHA256 hash for the binary archive.
        ///
        /// Panics if the file name is not in the checksum file.
        #[allow(clippy::lines_filter_map_ok)]
        fn expected_sha256(&self) -> sha256::Hash {
            let file = File::open(&self.checksum_file)
                .map_err(|e| {
                    format!(
                        "Cannot open `{}` SHA256SUMS file={}: {:?}",
                        self.name,
                        self.checksum_file.display(),
                        e
                    )
                })
                .unwrap();

            let archive_filename = self.archive_filename.to_string_lossy();
            for line in BufReader::new(file).lines().flatten() {
                let tokens: Vec<_> = line.split("  ").collect();
                if tokens.len() == 2 && archive_filename == tokens[1] {
                    return sha256::Hash::from_str(tokens[0]).unwrap();
                }
            }

            panic!(
                "Failed to find SHA256SUM for {} archive={} at path={}",
                self.name,
                self.archive_filename.display(),
                self.checksum_file.display()
            );
        }

        /// Download the binary archive and return its raw bytes.
        fn download_archive(&self) -> Vec<u8> {
            let mut last_error = None;
            let start = self.random_download_base_url_index();
            let archive_filename = self.archive_filename.to_string_lossy();

            for offset in 0..BIN_DOWNLOAD_MIRRORS.len() {
                let base_url = BIN_DOWNLOAD_MIRRORS[(start + offset) % BIN_DOWNLOAD_MIRRORS.len()];
                let download_url: Url = self.download_url(base_url, &archive_filename);

                println!(
                    "cargo:warning=Downloading `{}` @ v{} from `{}`",
                    self.implementation, self.version, download_url,
                );

                let response = Request::new(Method::Get, download_url.as_str())
                    .with_timeout(BIN_DOWNLOAD_TIMEOUT)
                    .send();

                match response {
                    Ok(response) if response.status_code == 200 => {
                        return response.as_bytes().to_vec();
                    }
                    Ok(response) => {
                        last_error = Some(format!(
                            "Failed to GET `{}`: {} {}",
                            download_url.as_str(),
                            response.status_code,
                            response.reason_phrase
                        ));
                    }
                    Err(err) => {
                        last_error = Some(format!("Failed to GET `{}`: {:?}", download_url, err));
                    }
                }
            }

            panic!(
                "Failed to download `{}` from all mirrors={:?}: {}",
                self.name,
                BIN_DOWNLOAD_MIRRORS,
                last_error.unwrap_or_else(|| "unknown error".to_string())
            );
        }

        /// Verify downloaded archive bytes against the expected SHA256 hash.
        fn verify_archive_hash(&self, archive_bytes: &[u8], expected_hash: sha256::Hash) {
            let downloaded_hash = sha256::Hash::hash(archive_bytes);
            assert_eq!(
                downloaded_hash, expected_hash,
                "Downloaded {} archive hash does not match expected hash: downloaded={} != expected={}",
                self.name, downloaded_hash, expected_hash
            );
        }

        /// Verify and extract archive bytes into the cache directory.
        fn install_archive(
            &self,
            archive_bytes: &[u8],
            download_directory: &Path,
            expected_hash: sha256::Hash,
        ) {
            self.verify_archive_hash(archive_bytes, expected_hash);
            self.extract_archive(archive_bytes, download_directory);

            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            if self.codesign_on_macos_aarch64 {
                let destination_path = self.destination_path(download_directory);
                self.codesign_on_macos_aarch64(&destination_path);
            }

            let marker_path = self.archive_hash_marker_path(download_directory);
            fs::write(&marker_path, format!("{expected_hash}\n"))
                .map_err(|e| {
                    format!(
                        "Cannot write `{}` archive hash marker at={}: {}",
                        self.name,
                        marker_path.display(),
                        e
                    )
                })
                .unwrap();
        }

        /// Extract the selected archive format into the binary destination directory.
        fn extract_archive(&self, archive_bytes: &[u8], download_directory: &Path) {
            let destination_directory = self.destination_directory(download_directory);
            if destination_directory.exists() {
                fs::remove_dir_all(&destination_directory)
                    .map_err(|e| {
                        format!(
                            "Cannot remove stale destination directory={}: {}",
                            destination_directory.display(),
                            e
                        )
                    })
                    .unwrap();
            }
            fs::create_dir_all(&destination_directory)
                .map_err(|e| {
                    format!(
                        "Cannot create destination directory={}: {}",
                        destination_directory.display(),
                        e
                    )
                })
                .unwrap();

            let archive_filename = self.archive_filename.to_string_lossy();
            if archive_filename.ends_with(".tar.gz") {
                self.extract_tar_gz(archive_bytes, &destination_directory);
            } else if archive_filename.ends_with(".zip") {
                self.extract_zip(archive_bytes, &destination_directory);
            } else {
                panic!(
                    "Unsupported archive format: {}",
                    self.archive_filename.display()
                );
            }
        }

        /// Extract a Unix-style executable from a `.tar.gz` archive.
        fn extract_tar_gz(&self, archive_bytes: &[u8], destination_directory: &Path) {
            let gz_decoder = GzDecoder::new(archive_bytes);
            let mut archive = Archive::new(gz_decoder);

            for mut entry in archive.entries().unwrap().flatten() {
                if entry
                    .path()
                    .is_ok_and(|path| path.file_name() == Some(OsStr::new(self.name)))
                {
                    let destination_path = destination_directory.join(self.name);
                    let mut output_file = self.create_binary_file(&destination_path);
                    io::copy(&mut entry, &mut output_file).unwrap();
                    #[cfg(unix)]
                    set_executable(&output_file);
                    return;
                }
            }

            panic!("Failed to find `{}` in downloaded archive", self.name);
        }

        /// Extract a Windows executable using a ZIP-capable system `tar`.
        fn extract_zip(&self, archive_bytes: &[u8], destination_directory: &Path) {
            let archive_path = destination_directory.join(".download.zip");
            fs::write(&archive_path, archive_bytes).unwrap();

            let result = self.extract_zip_file(&archive_path, destination_directory);
            fs::remove_file(&archive_path).expect("Failed to remove temporary ZIP archive");

            result.unwrap();
        }

        /// Find the executable in a ZIP file and stream it into the flattened cache path.
        fn extract_zip_file(
            &self,
            archive_path: &Path,
            destination_directory: &Path,
        ) -> io::Result<()> {
            let listing = Command::new("tar")
                .arg("-tf")
                .arg(archive_path)
                .output()
                .map_err(|e| {
                    io::Error::other(format!(
                        "Failed to run tar; ensure a ZIP-capable tar is in PATH: {e}"
                    ))
                })?;
            if !listing.status.success() {
                return Err(io::Error::other(format!(
                    "tar failed to list {}: {}",
                    archive_path.display(),
                    String::from_utf8_lossy(&listing.stderr)
                )));
            }
            let members = String::from_utf8(listing.stdout).map_err(io::Error::other)?;
            let executable_name = format!("{}.exe", self.name);
            let mut matches = members.lines().filter(|member| {
                !member.ends_with('/')
                    && Path::new(member).file_name() == Some(OsStr::new(&executable_name))
            });
            let member = matches.next().ok_or_else(|| {
                io::Error::other(format!(
                    "Failed to find `{executable_name}` in downloaded archive"
                ))
            })?;
            if matches.next().is_some() {
                return Err(io::Error::other(format!(
                    "Multiple `{executable_name}` entries in downloaded archive"
                )));
            }
            let destination_path = destination_directory.join(&executable_name);
            let output_file = File::create(&destination_path)?;
            let extraction = Command::new("tar")
                .arg("-xOf")
                .arg(archive_path)
                .arg("--")
                .arg(member)
                .stdout(Stdio::from(output_file))
                .output()
                .map_err(|e| {
                    io::Error::other(format!(
                        "Failed to run tar; ensure a ZIP-capable tar is in PATH: {e}"
                    ))
                })?;
            if !extraction.status.success() {
                fs::remove_file(&destination_path)?;
                return Err(io::Error::other(format!(
                    "tar failed to extract `{member}` from {}: {}",
                    archive_path.display(),
                    String::from_utf8_lossy(&extraction.stderr)
                )));
            }
            Ok(())
        }

        /// Create the destination executable file.
        fn create_binary_file(&self, destination_path: &Path) -> File {
            File::create(destination_path)
                .map_err(|e| {
                    format!(
                        "Cannot create `{}` at destination={}: {}",
                        self.name,
                        destination_path.display(),
                        e
                    )
                })
                .unwrap()
        }

        /// Sign macOS aarch64 binaries ad hoc if they are not already accepted by `codesign -v`.
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        fn codesign_on_macos_aarch64(&self, destination_path: &Path) {
            let signing_status = Command::new("codesign")
                .arg("-v")
                .arg(destination_path)
                .status()
                .map_err(|e| format!("Failed to run `codesign -v` on `{}`: {}", self.name, e))
                .unwrap();

            if !signing_status.success() {
                Command::new("codesign")
                    .arg("-s")
                    .arg("-")
                    .arg(destination_path)
                    .status()
                    .map_err(|e| format!("Failed to run `codesign -s` on `{}`: {}", self.name, e))
                    .unwrap();
            }
        }
    }
}

/// Emit Cargo instructions for a custom configuration alias.
///
/// Register `name` as an accepted `cfg` name. Enable the name when `enabled` is `true`.
fn emit_cfg_alias(name: &str, enabled: bool) {
    println!("cargo::rustc-check-cfg=cfg({name})");

    if enabled {
        println!("cargo::rustc-cfg={name}");
    }
}

fn main() {
    use std::env;

    // Emit `halfin_node` if any `Node` feature is enabled
    let node_enabled = cfg!(any(
        feature = "bitcoind",
        feature = "btcd",
        feature = "florestad",
        feature = "libbitcoin",
        feature = "utreexod"
    ));
    emit_cfg_alias("halfin_node", node_enabled);

    // Emit `halfin_indexer` if any `Indexer` feature is enabled
    let indexer_enabled = cfg!(any(
        feature = "blockstream_electrs",
        feature = "electrumx",
        feature = "frigate",
        feature = "libbitcoin",
        feature = "mempool_electrs",
        feature = "romanz_electrs"
    ));
    emit_cfg_alias("halfin_indexer", indexer_enabled);

    // Skip downloading binaries when generating documentation.
    if env::var("DOCS_RS").is_err() {
        #[cfg(feature = "bitcoind")]
        bitcoind::download();

        #[cfg(feature = "btcd")]
        btcd::download();

        #[cfg(feature = "florestad")]
        florestad::download();

        #[cfg(feature = "libbitcoin")]
        libbitcoin::download();

        #[cfg(feature = "utreexod")]
        utreexod::download();

        #[cfg(feature = "blockstream_electrs")]
        blockstream_electrs::download();

        #[cfg(feature = "electrumx")]
        electrumx::download();

        #[cfg(feature = "frigate")]
        frigate::download();

        #[cfg(feature = "mempool_electrs")]
        mempool_electrs::download();

        #[cfg(feature = "romanz_electrs")]
        romanz_electrs::download();
    }
}

/// Select the libbitcoin-server binary for the enabled version feature.
#[cfg(feature = "libbitcoin")]
mod libbitcoin {
    use std::env;

    use super::binary::Binary;
    use super::binary::PathBuf;

    include!("src/node/libbitcoind/versions.rs");

    /// Return the archive for the Cargo target.
    fn archive_filename() -> &'static str {
        let os = env::var("CARGO_CFG_TARGET_OS").unwrap();
        let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap();
        match (os.as_str(), arch.as_str()) {
            ("macos", "aarch64") => "libbitcoin-darwin-arm64.tar.gz",
            ("macos", "x86_64") => "libbitcoin-darwin-amd64.tar.gz",
            ("linux", "aarch64") => "libbitcoin-linux-arm64.tar.gz",
            ("linux", "x86_64") => "libbitcoin-linux-amd64.tar.gz",
            _ => panic!("unsupported libbitcoin target: {os}/{arch}"),
        }
    }

    /// Download, verify, and extract the archive for this target.
    pub(crate) fn download() {
        if env::var("CARGO_CFG_TARGET_OS").expect("Cargo did not set CARGO_CFG_TARGET_OS")
            == "windows"
        {
            return;
        }

        Binary {
            name: "bs",
            implementation: "libbitcoin-server",
            version: LIBBITCOIN_VERSION,
            env_var: "HALFIN_LIBBITCOIN_PATH",
            destination_dir_prefix: "libbitcoin",
            checksum_file: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("sha256/node/libbitcoin")
                .join(format!("libbitcoin-{LIBBITCOIN_VERSION}-SHA256SUMS")),
            remote_dir: "node/libbitcoin",
            remote_version_dir: PathBuf::from(format!("libbitcoin-{LIBBITCOIN_VERSION}")),
            archive_filename: PathBuf::from(archive_filename()),
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            codesign_on_macos_aarch64: true,
        }
        .download_and_install();
    }
}

/// Select the `Blockstream/electrs` binary for the enabled version feature.
#[cfg(feature = "blockstream_electrs")]
mod blockstream_electrs {
    use std::env;

    use super::binary::Binary;
    use super::binary::PathBuf;

    include!("src/indexer/blockstream_electrsd/versions.rs");

    /// Compile-time environment variable containing the extracted `Blockstream/electrs` path.
    const HALFIN_BLOCKSTREAM_ELECTRS_PATH: &str = "HALFIN_BLOCKSTREAM_ELECTRS_PATH";

    /// Return the platform-specific archive file name for this `Blockstream/electrs` version.
    ///
    /// Panics if the current operating system and architecture are not supported.
    fn get_download_filename() -> String {
        let os = env::var("CARGO_CFG_TARGET_OS").expect("Cargo did not set CARGO_CFG_TARGET_OS");
        let arch =
            env::var("CARGO_CFG_TARGET_ARCH").expect("Cargo did not set CARGO_CFG_TARGET_ARCH");
        match (os.as_str(), arch.as_str()) {
            ("macos", "aarch64") => "blockstream-electrs-darwin-arm64.tar.gz",
            ("macos", "x86_64") => "blockstream-electrs-darwin-amd64.tar.gz",
            ("linux", "x86_64") => "blockstream-electrs-linux-amd64.tar.gz",
            ("linux", "aarch64") => "blockstream-electrs-linux-arm64.tar.gz",
            _ => panic!("No download file for {os}+{arch}"),
        }
        .to_string()
    }

    /// Download, verify, and extract the `Blockstream/electrs` binary.
    /// Use `<OUT_DIR>/bin/blockstream-electrs-<VERSION>/electrs` as the default destination.
    /// If `HALFIN_BIN_DIR` is set, use that directory as the root.
    ///
    /// Do not download the binary if it is already in the build cache.
    pub(crate) fn download() {
        if target_is_windows() {
            return;
        }

        Binary {
            name: "electrs",
            implementation: "Blockstream/electrs",
            version: BLOCKSTREAM_ELECTRS_VERSION,
            env_var: HALFIN_BLOCKSTREAM_ELECTRS_PATH,
            destination_dir_prefix: "blockstream-electrs",
            checksum_file: PathBuf::from(format!(
                "sha256/indexer/blockstream_electrs/blockstream-electrs-{}-SHA256SUMS",
                BLOCKSTREAM_ELECTRS_VERSION
            )),
            remote_dir: "indexer/blockstream_electrs",
            remote_version_dir: PathBuf::from(format!(
                "blockstream-electrs-{}",
                BLOCKSTREAM_ELECTRS_VERSION
            )),
            archive_filename: PathBuf::from(get_download_filename()),
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            codesign_on_macos_aarch64: false,
        }
        .download_and_install();
    }

    /// Return whether Cargo is compiling `halfin` for an unsupported Windows target.
    fn target_is_windows() -> bool {
        env::var("CARGO_CFG_TARGET_OS").expect("Cargo did not set CARGO_CFG_TARGET_OS for build.rs")
            == "windows"
    }
}

/// Select the Frigate bundle for the enabled feature.
#[cfg(feature = "frigate")]
mod frigate {
    use std::env;

    use super::binary::Binary;
    use super::binary::PathBuf;

    include!("src/indexer/frigated/versions.rs");

    /// Download and unpack the application image for the requested target.
    pub(crate) fn download() {
        let os = env::var("CARGO_CFG_TARGET_OS").unwrap();
        let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap();
        let (archive, launcher) = match (os.as_str(), arch.as_str()) {
            ("macos", "aarch64") => (
                "frigate-darwin-arm64.tar.gz",
                "Frigate.app/Contents/MacOS/Frigate",
            ),
            ("macos", "x86_64") => (
                "frigate-darwin-amd64.tar.gz",
                "Frigate.app/Contents/MacOS/Frigate",
            ),
            ("linux", "aarch64") => ("frigate-linux-arm64.tar.gz", "frigate/bin/frigate"),
            ("linux", "x86_64") => ("frigate-linux-amd64.tar.gz", "frigate/bin/frigate"),
            ("windows", _) => return,
            _ => panic!("No Frigate bundle for {os}+{arch}"),
        };
        Binary {
            name: launcher,
            implementation: "Frigate",
            version: FRIGATE_VERSION,
            env_var: "HALFIN_FRIGATE_PATH",
            destination_dir_prefix: "frigate",
            checksum_file: PathBuf::from(format!(
                "sha256/indexer/frigate/frigate-{FRIGATE_VERSION}-SHA256SUMS"
            )),
            remote_dir: "indexer/frigate",
            remote_version_dir: PathBuf::from(format!("frigate-{FRIGATE_VERSION}")),
            archive_filename: PathBuf::from(archive),
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            codesign_on_macos_aarch64: false,
        }
        .download_bundle_and_install();
    }
}

/// Select the `mempool/electrs` binary for the enabled version feature.
#[cfg(feature = "mempool_electrs")]
mod mempool_electrs {
    use std::env;

    use super::binary::Binary;
    use super::binary::PathBuf;

    include!("src/indexer/mempool_electrsd/versions.rs");

    /// Compile-time environment variable containing the extracted `mempool/electrs` path.
    const HALFIN_MEMPOOL_ELECTRS_PATH: &str = "HALFIN_MEMPOOL_ELECTRS_PATH";

    /// Return the platform-specific archive file name for this `mempool/electrs` version.
    ///
    /// Panics if the current operating system and architecture are not supported.
    fn get_download_filename() -> String {
        if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            return "mempool-electrs-darwin-arm64.tar.gz".to_string();
        }
        if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
            return "mempool-electrs-darwin-amd64.tar.gz".to_string();
        }
        if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return "mempool-electrs-linux-amd64.tar.gz".to_string();
        }
        if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
            return "mempool-electrs-linux-arm64.tar.gz".to_string();
        }
        panic!("No download file for this OS+Architecture combination");
    }

    /// Download, verify, and extract the `mempool/electrs` binary.
    /// Use `<OUT_DIR>/bin/mempool-electrs-<VERSION>/electrs` as the default destination.
    /// If `HALFIN_BIN_DIR` is set, use that directory as the root.
    ///
    /// Do not download the binary if it is already in the build cache.
    pub(crate) fn download() {
        if target_is_windows() {
            return;
        }

        Binary {
            name: "electrs",
            implementation: "mempool/electrs",
            version: MEMPOOL_ELECTRS_VERSION,
            env_var: HALFIN_MEMPOOL_ELECTRS_PATH,
            destination_dir_prefix: "mempool-electrs",
            checksum_file: PathBuf::from(format!(
                "sha256/indexer/mempool_electrs/mempool-electrs-{}-SHA256SUMS",
                MEMPOOL_ELECTRS_VERSION
            )),
            remote_dir: "indexer/mempool_electrs",
            remote_version_dir: PathBuf::from(format!(
                "mempool-electrs-{}",
                MEMPOOL_ELECTRS_VERSION
            )),
            archive_filename: PathBuf::from(get_download_filename()),
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            codesign_on_macos_aarch64: false,
        }
        .download_and_install();
    }

    /// Return whether Cargo is compiling `halfin` for an unsupported Windows target.
    fn target_is_windows() -> bool {
        env::var("CARGO_CFG_TARGET_OS").expect("Cargo did not set CARGO_CFG_TARGET_OS for build.rs")
            == "windows"
    }
}

/// Download and verify the `bitcoind` binary for the enabled version feature.
#[cfg(feature = "bitcoind")]
mod bitcoind {
    use super::binary::Binary;
    use super::binary::PathBuf;

    include!("src/node/bitcoind/versions.rs");

    /// Compile-time environment variable containing the extracted `bitcoind` path.
    const HALFIN_BITCOIND_PATH: &str = "HALFIN_BITCOIND_PATH";

    /// Return the platform-specific tarball file name for this `bitcoind` version.
    ///
    /// Panics if the current operating system and architecture are not supported.
    fn get_download_filename() -> String {
        if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            return format!("bitcoin-{}-arm64-apple-darwin.tar.gz", BITCOIND_VERSION);
        }
        if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
            return format!("bitcoin-{}-x86_64-apple-darwin.tar.gz", BITCOIND_VERSION);
        }
        if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return format!("bitcoin-{}-x86_64-linux-gnu.tar.gz", BITCOIND_VERSION);
        }
        if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
            return format!("bitcoin-{}-aarch64-linux-gnu.tar.gz", BITCOIND_VERSION);
        }
        if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            return format!("bitcoin-{}-win64.zip", BITCOIND_VERSION);
        }
        panic!("No download file for this OS+Architecture combination");
    }

    /// Download, verify, and extract the `bitcoind` binary.
    /// Use `<OUT_DIR>/bin/bitcoin-<VERSION>/bitcoind` as the default destination.
    /// If `HALFIN_BIN_DIR` is set, use that directory as the root.
    ///
    /// Do not download the binary if it is already in the build cache.
    pub(crate) fn download() {
        Binary {
            name: "bitcoind",
            implementation: "bitcoind",
            version: BITCOIND_VERSION,
            env_var: HALFIN_BITCOIND_PATH,
            destination_dir_prefix: "bitcoin",
            checksum_file: PathBuf::from(format!(
                "sha256/node/bitcoind/bitcoin-core-{}-SHA256SUMS",
                BITCOIND_VERSION
            )),
            remote_dir: "node/bitcoind",
            remote_version_dir: PathBuf::from(format!("bitcoin-core-{}", BITCOIND_VERSION)),
            archive_filename: PathBuf::from(get_download_filename()),
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            codesign_on_macos_aarch64: true,
        }
        .download_and_install();
    }
}

/// Download and verify the `btcd` binary.
#[cfg(feature = "btcd")]
mod btcd {
    use super::binary::Binary;
    use super::binary::PathBuf;

    include!("src/node/btcd/versions.rs");

    /// Compile-time environment variable containing the extracted `btcd` path.
    const HALFIN_BTCD_PATH: &str = "HALFIN_BTCD_PATH";

    /// Return the platform-specific archive file name for this `btcd` version.
    ///
    /// Panics if the current operating system and architecture are not supported.
    fn get_download_filename() -> String {
        if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            return format!("btcd-darwin-arm64-v{BTCD_VERSION}.tar.gz");
        }
        if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
            return format!("btcd-darwin-amd64-v{BTCD_VERSION}.tar.gz");
        }
        if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return format!("btcd-linux-amd64-v{BTCD_VERSION}.tar.gz");
        }
        if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
            return format!("btcd-linux-arm64-v{BTCD_VERSION}.tar.gz");
        }
        if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            return format!("btcd-windows-amd64-v{BTCD_VERSION}.zip");
        }
        panic!("No download file for this OS+Architecture combination");
    }

    /// Download, verify, and extract the `btcd` binary.
    /// Use `<OUT_DIR>/bin/btcd-<VERSION>/btcd` as the default destination.
    /// If `HALFIN_BIN_DIR` is set, use that directory as the root.
    ///
    /// Do not download the binary if it is already in the build cache.
    pub(crate) fn download() {
        Binary {
            name: "btcd",
            implementation: "btcd",
            version: BTCD_VERSION,
            env_var: HALFIN_BTCD_PATH,
            destination_dir_prefix: "btcd",
            checksum_file: PathBuf::from(format!(
                "sha256/node/btcd/btcd-{BTCD_VERSION}-SHA256SUMS"
            )),
            remote_dir: "node/btcd",
            remote_version_dir: PathBuf::from(format!("btcd-{BTCD_VERSION}")),
            archive_filename: PathBuf::from(get_download_filename()),
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            codesign_on_macos_aarch64: true,
        }
        .download_and_install();
    }
}

/// Download and verify the `florestad` binary for the enabled version feature.
#[cfg(feature = "florestad")]
mod florestad {
    use super::binary::Binary;
    use super::binary::PathBuf;

    include!("src/node/florestad/versions.rs");

    /// Compile-time environment variable containing the extracted `florestad` path.
    const HALFIN_FLORESTAD_PATH: &str = "HALFIN_FLORESTAD_PATH";

    /// Return the platform-specific archive file name for this `florestad` version.
    ///
    /// Panics if the current operating system and architecture are not supported.
    fn get_download_filename() -> String {
        if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            return "florestad-darwin-arm64.tar.gz".to_string();
        }
        if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return "florestad-linux-amd64.tar.gz".to_string();
        }
        if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
            return "florestad-linux-arm64.tar.gz".to_string();
        }
        if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            return "florestad-windows-amd64.zip".to_string();
        }
        panic!("No download file for this OS+Architecture combination");
    }

    /// Download, verify, and extract the `florestad` binary.
    /// Use `<OUT_DIR>/bin/florestad-<VERSION>/florestad` as the default destination.
    /// If `HALFIN_BIN_DIR` is set, use that directory as the root.
    ///
    /// Do not download the binary if it is already in the build cache.
    pub(crate) fn download() {
        Binary {
            name: "florestad",
            implementation: "florestad",
            version: FLORESTAD_VERSION,
            env_var: HALFIN_FLORESTAD_PATH,
            destination_dir_prefix: "florestad",
            checksum_file: PathBuf::from(format!(
                "sha256/node/florestad/florestad-{}-SHA256SUMS",
                FLORESTAD_VERSION
            )),
            remote_dir: "node/florestad",
            remote_version_dir: PathBuf::from(format!("florestad-{}", FLORESTAD_VERSION)),
            archive_filename: PathBuf::from(get_download_filename()),
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            codesign_on_macos_aarch64: true,
        }
        .download_and_install();
    }
}

/// Download and verify the `utreexod` binary for the enabled version feature.
#[cfg(feature = "utreexod")]
mod utreexod {
    use super::binary::Binary;
    use super::binary::PathBuf;

    include!("src/node/utreexod/versions.rs");

    /// Compile-time environment variable containing the extracted `utreexod` path.
    const HALFIN_UTREEXOD_PATH: &str = "HALFIN_UTREEXOD_PATH";

    /// Return the platform-specific tarball file name for this `utreexod` version.
    ///
    /// Panics if the current operating system and architecture are not supported.
    fn get_download_filename() -> String {
        if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            return "utreexod-darwin-arm64.tar.gz".to_string();
        }
        if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
            return "utreexod-darwin-amd64.tar.gz".to_string();
        }
        if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return "utreexod-linux-amd64.tar.gz".to_string();
        }
        if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
            return "utreexod-linux-arm64.tar.gz".to_string();
        }
        if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            return "utreexod-windows-amd64.zip".to_string();
        }
        panic!("No download file for this OS+Architecture combination");
    }

    /// Download, verify, and extract the `utreexod` binary.
    /// Use `<OUT_DIR>/bin/utreexod-<VERSION>/utreexod` as the default destination.
    /// If `HALFIN_BIN_DIR` is set, use that directory as the root.
    ///
    /// Do not download the binary if it is already in the build cache.
    pub(crate) fn download() {
        Binary {
            name: "utreexod",
            implementation: "utreexod",
            version: UTREEXOD_VERSION,
            env_var: HALFIN_UTREEXOD_PATH,
            destination_dir_prefix: "utreexod",
            checksum_file: PathBuf::from(format!(
                "sha256/node/utreexod/utreexod-{}-SHA256SUMS",
                UTREEXOD_VERSION
            )),
            remote_dir: "node/utreexod",
            remote_version_dir: PathBuf::from(format!("utreexod-{}", UTREEXOD_VERSION)),
            archive_filename: PathBuf::from(get_download_filename()),
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            codesign_on_macos_aarch64: true,
        }
        .download_and_install();
    }
}

/// Read and verify the `romanz/electrs` binary for the enabled version feature.
#[cfg(feature = "romanz_electrs")]
mod romanz_electrs {
    use super::binary::Binary;
    use super::binary::PathBuf;

    include!("src/indexer/romanz_electrsd/versions.rs");

    /// Compile-time environment variable containing the extracted `romanz/electrs` path.
    const HALFIN_ROMANZ_ELECTRS_PATH: &str = "HALFIN_ROMANZ_ELECTRS_PATH";

    /// Return the platform-specific archive file name for this `romanz/electrs` version.
    ///
    /// Panics if the current operating system and architecture are not supported.
    fn get_download_filename() -> String {
        if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            return "electrs-darwin-arm64.tar.gz".to_string();
        }
        if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
            return "electrs-darwin-amd64.tar.gz".to_string();
        }
        if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return "electrs-linux-amd64.tar.gz".to_string();
        }
        if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
            return "electrs-linux-arm64.tar.gz".to_string();
        }
        if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            return "electrs-windows-amd64.zip".to_string();
        }
        if cfg!(all(target_os = "windows", target_arch = "aarch64")) {
            return "electrs-windows-arm64.zip".to_string();
        }
        panic!("No download file for this OS+Architecture combination");
    }

    /// Read, verify, and extract the `romanz/electrs` binary.
    /// Use `<OUT_DIR>/bin/electrs-<VERSION>/electrs` as the default destination.
    /// If `HALFIN_BIN_DIR` is set, use that directory as the root.
    ///
    /// Do not extract the binary if it is already in the build cache.
    pub(crate) fn download() {
        Binary {
            name: "electrs",
            implementation: "romanz/electrs",
            version: ROMANZ_ELECTRS_VERSION,
            env_var: HALFIN_ROMANZ_ELECTRS_PATH,
            destination_dir_prefix: "electrs",
            checksum_file: PathBuf::from(format!(
                "sha256/indexer/romanz_electrs/electrs-{}-SHA256SUMS",
                ROMANZ_ELECTRS_VERSION
            )),
            remote_dir: "indexer/romanz_electrs",
            remote_version_dir: PathBuf::from(format!("electrs-{}", ROMANZ_ELECTRS_VERSION)),
            archive_filename: PathBuf::from(get_download_filename()),
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            codesign_on_macos_aarch64: false,
        }
        .download_and_install();
    }
}

/// Download and verify the `ElectrumX` launcher for the enabled version feature.
#[cfg(feature = "electrumx")]
mod electrumx {
    use super::binary::Binary;
    use super::binary::PathBuf;

    include!("src/indexer/electrumxd/versions.rs");

    /// Compile-time environment variable containing the extracted `ElectrumX` launcher path.
    const HALFIN_ELECTRUMX_PATH: &str = "HALFIN_ELECTRUMX_PATH";

    /// Return the platform-specific archive file name for this `ElectrumX` version.
    ///
    /// Panics if the current operating system and architecture are not supported.
    fn get_download_filename() -> String {
        if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            return "electrumx-darwin-arm64.tar.gz".to_string();
        }
        if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
            return "electrumx-darwin-amd64.tar.gz".to_string();
        }
        if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return "electrumx-linux-amd64.tar.gz".to_string();
        }
        if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
            return "electrumx-linux-arm64.tar.gz".to_string();
        }
        if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            return "electrumx-windows-amd64.zip".to_string();
        }
        if cfg!(all(target_os = "windows", target_arch = "aarch64")) {
            return "electrumx-windows-arm64.zip".to_string();
        }
        panic!("No download file for this OS+Architecture combination");
    }

    /// Download, verify, and extract the `ElectrumX` launcher.
    /// Use `<OUT_DIR>/bin/electrumx-<VERSION>/electrumx` as the default destination.
    /// If `HALFIN_BIN_DIR` is set, use that directory as the root.
    ///
    /// Do not download the launcher if it is already in the build cache.
    pub(crate) fn download() {
        Binary {
            name: "electrumx",
            implementation: "electrumx",
            version: ELECTRUMX_VERSION,
            env_var: HALFIN_ELECTRUMX_PATH,
            destination_dir_prefix: "electrumx",
            checksum_file: PathBuf::from(format!(
                "sha256/indexer/electrumx/electrumx-{}-SHA256SUMS",
                ELECTRUMX_VERSION
            )),
            remote_dir: "indexer/electrumx",
            remote_version_dir: PathBuf::from(format!("electrumx-{}", ELECTRUMX_VERSION)),
            archive_filename: PathBuf::from(get_download_filename()),
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            codesign_on_macos_aarch64: false,
        }
        .download_and_install();
    }
}
