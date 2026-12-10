//! The rootfs installer: download, verify, extract, then swap into place.
//!
//! The whole install happens in a staging directory beside the destination.
//! Only a verified archive is extracted, only a tree containing the manifest's
//! shell is kept, and the destination is replaced only after that check. A
//! failure removes the partial archive and the staging tree, so the guest is
//! either the old rootfs or a complete new one — never half of a distro.
//!
//! This module is engine-independent on purpose: `cargo test
//! --no-default-features` runs it on the build machine, where there is no
//! Android engine library to link.

pub mod download;
pub mod extract;
pub mod sha256;

use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufReader};
use std::path::Path;

use crate::distro::{ArchiveKind, DistroManifest, ManifestError};

/// Progress phases shared with Kotlin's `RootfsProgressSink`.
pub const PHASE_DOWNLOADING: i32 = 0;
pub const PHASE_VERIFYING: i32 = 1;
pub const PHASE_EXTRACTING: i32 = 2;

/// What the installer is doing. Download samples carry the byte counter; the
/// other phases are one-shot transitions the UI logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RootfsEvent {
    Downloading {
        downloaded: u64,
        total: u64,
        bytes_per_second: u64,
    },
    Verifying,
    Extracting,
}

impl RootfsEvent {
    pub fn phase(self) -> i32 {
        match self {
            Self::Downloading { .. } => PHASE_DOWNLOADING,
            Self::Verifying => PHASE_VERIFYING,
            Self::Extracting => PHASE_EXTRACTING,
        }
    }
}

/// Why an install did not complete.
#[derive(Debug)]
pub enum RootfsError {
    Manifest(ManifestError),
    Io { context: String, source: io::Error },
    Http(String),
    ChecksumMismatch { expected: String, actual: String },
    UnsafeEntry(String),
    Archive(String),
    MissingShell(String),
    UnknownDistro(String),
    Cancelled,
}

impl RootfsError {
    pub fn io(context: impl Into<String>, source: io::Error) -> Self {
        Self::Io {
            context: context.into(),
            source,
        }
    }
}

impl fmt::Display for RootfsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Manifest(error) => write!(formatter, "{error}"),
            Self::Io { context, source } => write!(formatter, "{context}: {source}"),
            Self::Http(message) => write!(formatter, "rootfs download failed: {message}"),
            Self::ChecksumMismatch { expected, actual } => write!(
                formatter,
                "rootfs SHA-256 mismatch: expected {expected}, got {actual}"
            ),
            Self::UnsafeEntry(message) => write!(formatter, "refusing an unsafe archive entry: {message}"),
            Self::Archive(message) => write!(formatter, "rootfs archive is malformed: {message}"),
            Self::MissingShell(path) => {
                write!(formatter, "the extracted rootfs has no {path}")
            }
            Self::UnknownDistro(id) => {
                write!(formatter, "no rootfs manifest is shipped for distro `{id}`")
            }
            Self::Cancelled => write!(formatter, "rootfs install cancelled"),
        }
    }
}

impl std::error::Error for RootfsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Manifest(error) => Some(error),
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl From<ManifestError> for RootfsError {
    fn from(error: ManifestError) -> Self {
        Self::Manifest(error)
    }
}

/// Install [manifest] into [destination], reporting progress through [report].
///
/// The callback returns `false` to cancel. On any error the staging tree and
/// the partial archive are removed; the previous [destination] is left alone
/// until a complete tree is ready to replace it.
pub fn install_rootfs<F>(
    manifest: &DistroManifest,
    destination: &Path,
    mut report: F,
) -> Result<(), RootfsError>
where
    F: FnMut(RootfsEvent) -> bool,
{
    // Refuse a placeholder before the transfer, not after it.
    let expected = manifest.published_sha256()?.to_ascii_lowercase();

    if !destination.is_absolute() {
        return Err(RootfsError::Io {
            context: "rootfs destination must be an absolute path".to_string(),
            source: io::Error::new(io::ErrorKind::InvalidInput, destination.display().to_string()),
        });
    }
    let parent = destination.parent().ok_or_else(|| RootfsError::Io {
        context: "rootfs destination has no parent".to_string(),
        source: io::Error::new(io::ErrorKind::InvalidInput, destination.display().to_string()),
    })?;
    fs::create_dir_all(parent)
        .map_err(|error| RootfsError::io("creating the rootfs parent", error))?;

    let work = parent.join("tmp");
    fs::create_dir_all(&work)
        .map_err(|error| RootfsError::io("creating the rootfs work directory", error))?;
    let archive = work.join(format!("{}-rootfs.part", manifest.id));
    let staging = work.join(format!("{}.staging", manifest.id));

    // A previous process may have died here. Nothing in these paths is a
    // verified rootfs, so replacing them is always safe.
    let _ = fs::remove_file(&archive);
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging)
        .map_err(|error| RootfsError::io("creating the rootfs staging directory", error))?;

    let result = stage(manifest, &archive, &staging, &expected, &mut report);

    match result {
        Ok(()) => {
            if destination.exists() {
                fs::remove_dir_all(destination)
                    .map_err(|error| RootfsError::io("removing the previous rootfs", error))?;
            }
            if let Err(error) = fs::rename(&staging, destination) {
                let _ = fs::remove_dir_all(&staging);
                let _ = fs::remove_file(&archive);
                return Err(RootfsError::io("moving the rootfs into place", error));
            }
            let _ = fs::remove_file(&archive);
            Ok(())
        }
        Err(error) => {
            let _ = fs::remove_file(&archive);
            let _ = fs::remove_dir_all(&staging);
            Err(error)
        }
    }
}

fn stage<F>(
    manifest: &DistroManifest,
    archive: &Path,
    staging: &Path,
    expected: &str,
    report: &mut F,
) -> Result<(), RootfsError>
where
    F: FnMut(RootfsEvent) -> bool,
{
    download::download(manifest, archive, report)?;

    if !report(RootfsEvent::Verifying) {
        return Err(RootfsError::Cancelled);
    }
    verify_archive(archive, expected)?;

    if !report(RootfsEvent::Extracting) {
        return Err(RootfsError::Cancelled);
    }
    extract_archive(manifest.archive, archive, staging)?;
    require_shell(manifest, staging)
}

/// Refuse a tree that does not contain the manifest's shell.
///
/// The shell is the one file every install must produce: without it the
/// bootstrap's own `bash -s` cannot run, and the destination swap would
/// replace a working guest with a tree nothing can enter.
fn require_shell(manifest: &DistroManifest, root: &Path) -> Result<(), RootfsError> {
    let shell = manifest.shell.trim_start_matches('/');
    if root.join(shell).is_file() {
        Ok(())
    } else {
        Err(RootfsError::MissingShell(manifest.shell.clone()))
    }
}

/// Check [archive] against [expected], case-insensitively.
///
/// `pub` for the same reason as [`extract_archive`]: the rule is tested
/// directly, without a download in front of it.
pub fn verify_archive(archive: &Path, expected: &str) -> Result<(), RootfsError> {
    let actual = sha256::sha256_file(archive)
        .map_err(|error| RootfsError::io("reading the downloaded rootfs", error))?;
    if actual.eq_ignore_ascii_case(expected) {
        Ok(())
    } else {
        Err(RootfsError::ChecksumMismatch {
            expected: expected.to_string(),
            actual,
        })
    }
}

/// Decompress [archive] and extract it into [staging].
///
/// `pub` so the extraction rules can be exercised from a test with a real
/// archive, rather than only through a download.
pub fn extract_archive(kind: ArchiveKind, archive: &Path, staging: &Path) -> Result<(), RootfsError> {
    let file = File::open(archive)
        .map_err(|error| RootfsError::io("opening the downloaded rootfs", error))?;
    let reader = BufReader::new(file);
    match kind {
        ArchiveKind::TarXz => {
            let xz = lzma_rust2::XzReader::new(reader, false);
            extract::extract_tar(xz, staging)
        }
        ArchiveKind::TarGz => {
            let gz = flate2::read::GzDecoder::new(reader);
            extract::extract_tar(gz, staging)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    struct Temp(PathBuf);

    impl Temp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "drosh-install-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).expect("the test directory can be created");
            Self(path)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_checksum_mismatch_is_refused() {
        let temp = Temp::new();
        let archive = temp.0.join("rootfs.part");
        fs::write(&archive, b"not the archive").unwrap();
        let expected = "00".repeat(32);

        let error = verify_archive(&archive, &expected).expect_err("the digest must differ");
        assert!(matches!(error, RootfsError::ChecksumMismatch { .. }));
        assert!(error.to_string().contains("SHA-256 mismatch"));
    }

    #[test]
    fn a_matching_checksum_is_accepted_case_insensitively() {
        let temp = Temp::new();
        let archive = temp.0.join("rootfs.part");
        fs::write(&archive, b"abc").unwrap();
        let expected = "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD";

        verify_archive(&archive, expected).expect("hex case does not change the digest");
    }

    #[test]
    fn a_placeholder_manifest_refuses_before_creating_a_destination() {
        let temp = Temp::new();
        let manifest = crate::distro::find("debian").expect("Debian is shipped");
        let destination = temp.0.join("rootfs");

        let error = install_rootfs(manifest, &destination, |_| true).unwrap_err();
        assert!(matches!(error, RootfsError::Manifest(ManifestError::PlaceholderChecksum { .. })));
        assert!(!destination.exists());
        assert!(!temp.0.join("tmp").exists());
    }

    #[test]
    fn a_relative_destination_is_refused() {
        let manifest = crate::distro::find("ubuntu").expect("Ubuntu is shipped");
        let error = install_rootfs(manifest, Path::new("rootfs"), |_| true).unwrap_err();
        assert!(matches!(error, RootfsError::Io { .. }));
    }

    /// A manifest for the given archive, with a real digest.
    fn manifest(kind: ArchiveKind) -> DistroManifest {
        let (archive, shell) = match kind {
            ArchiveKind::TarXz => ("tar.xz", "/bin/bash"),
            ArchiveKind::TarGz => ("tar.gz", "/bin/sh"),
        };
        DistroManifest::from_json(&format!(
            r#"{{
                "id": "test",
                "displayName": "Test",
                "arch": "aarch64",
                "rootfsUrl": "https://example.invalid/rootfs.{archive}",
                "sha256": "{}",
                "archive": "{archive}",
                "packageManager": "apt",
                "shell": "{shell}",
                "repositories": []
            }}"#,
            "00".repeat(32)
        ))
        .expect("the test manifest is valid")
    }

    /// One tar entry: `name` holding `data`, or a directory when it ends `/`.
    fn entry(name: &str, data: &[u8]) -> tar::Header {
        let mut header = tar::Header::new_gnu();
        // `set_path` writes the name into the header the builder then writes;
        // `set_entry_type`/`set_size` alone leave a header with no name.
        header.set_path(name).unwrap();
        if name.ends_with('/') {
            header.set_entry_type(tar::EntryType::Directory);
            header.set_size(0);
        } else {
            header.set_entry_type(tar::EntryType::Regular);
            header.set_size(data.len() as u64);
        }
        header.set_mode(0o755);
        header.set_cksum();
        header
    }

    fn write_archive(path: &Path, kind: ArchiveKind, files: &[(&str, &[u8])]) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        let mut raw = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut raw);
            for (name, data) in files {
                let header = entry(name, data);
                if name.ends_with('/') {
                    builder.append(&header, std::io::empty()).unwrap();
                } else {
                    builder.append(&header, *data).unwrap();
                }
            }
            builder.finish().unwrap();
        }
        let file = File::create(path).unwrap();
        match kind {
            ArchiveKind::TarGz => {
                let mut encoder = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
                std::io::copy(&mut raw.as_slice(), &mut encoder).unwrap();
                encoder.finish().unwrap();
            }
            ArchiveKind::TarXz => {
                // The xz encoder is not a dependency of this crate (the device
                // only decodes), so an xz case writes the plain tar under the
                // xz name and the decoder is expected to reject it. What is
                // asserted is the extraction rules, not the codec.
                let _ = file;
                fs::write(path, &raw).unwrap();
            }
        }
    }

    #[test]
    fn a_gzip_archive_extracts_into_the_staging_tree() {
        let temp = Temp::new();
        let archive = temp.0.join("rootfs.tar.gz");
        let staging = temp.0.join("staging");
        write_archive(
            &archive,
            ArchiveKind::TarGz,
            &[("bin/", b""), ("bin/sh", b"#!/bin/sh\n"), ("etc/passwd", b"root:x:0:0\n")],
        );

        extract_archive(ArchiveKind::TarGz, &archive, &staging).expect("a normal archive extracts");
        assert_eq!(fs::read(staging.join("bin/sh")).unwrap(), b"#!/bin/sh\n");
        assert!(staging.join("etc/passwd").is_file());
    }

    #[test]
    fn a_tree_without_the_manifest_shell_is_refused() {
        let temp = Temp::new();
        let staging = temp.0.join("staging");
        fs::create_dir_all(staging.join("usr/bin")).unwrap();

        let error = require_shell(&manifest(ArchiveKind::TarGz), &staging).unwrap_err();
        assert!(matches!(error, RootfsError::MissingShell(ref shell) if shell == "/bin/sh"));
    }

    #[test]
    fn a_tree_with_the_manifest_shell_is_accepted() {
        let temp = Temp::new();
        let staging = temp.0.join("staging");
        fs::create_dir_all(staging.join("bin")).unwrap();
        fs::write(staging.join("bin/sh"), b"").unwrap();

        require_shell(&manifest(ArchiveKind::TarGz), &staging).expect("the shell is there");
    }
}

