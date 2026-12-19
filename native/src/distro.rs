//! The distro manifests: the data that makes an install distro-agnostic.
//!
//! A manifest is compiled in rather than downloaded. It is the one part of the
//! install that must be right before a single byte is fetched, and an embedded
//! file cannot be swapped under the installer between the check and the use.
//!
//! The JSON lives in `native/distros/` so a reviewer can read a manifest
//! without opening Rust. `cargo test --no-default-features` parses every one of
//! them, so a typo is a failing test rather than an install that dies on a
//! device.
//!
//! ## Checksums are not optional
//!
//! [`DistroManifest::published_sha256`] refuses a placeholder. A manifest may
//! carry one — Debian's rolling `latest` directory and ArchLinuxARM's image
//! publish different files each day, so a value invented here would be wrong
//! by the next build — but the installer then fails before the download.
//! Leaving the manifest out would be worse: the distro would silently fall
//! back to Ubuntu, which is the bug this file exists to prevent.

use std::fmt;
use std::sync::OnceLock;

use serde::Deserialize;

/// The one architecture chroot-ng and the shipped rootfs archives agree on.
pub const SUPPORTED_ARCH: &str = "aarch64";

/// How the rootfs archive is compressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum ArchiveKind {
    #[serde(rename = "tar.xz")]
    TarXz,
    #[serde(rename = "tar.gz")]
    TarGz,
}

/// The package manager the guest's provisioning script should use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackageManager {
    Apt,
    Pacman,
}

impl PackageManager {
    /// The spelling `setup.sh` reads from `DROSH_PACKAGE_MANAGER`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Apt => "apt",
            Self::Pacman => "pacman",
        }
    }
}

/// One distro's rootfs source and the facts provisioning needs.
///
/// Every field the installer uses is required: a manifest that omits the
/// package manager would otherwise be read as "no package manager", and the
/// guest would come up without the one tool the setup script cannot replace.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DistroManifest {
    pub id: String,
    pub display_name: String,
    /// Which AArch64 distribution this is; chroot-ng only runs arm64.
    pub arch: String,
    pub rootfs_url: String,
    /// A 64-hex SHA-256, or a `PLACEHOLDER: ...` explanation.
    pub sha256: String,
    pub archive: ArchiveKind,
    pub package_manager: PackageManager,
    pub shell: String,
    /// The archive's size in bytes, when the publisher states one.
    ///
    /// The setup screen shows this before a download, so it must be a measured
    /// value for the pinned archive and not an estimate. `None` means the size
    /// is not known and the screen says so; zero would read as a real empty
    /// download.
    #[serde(default)]
    pub download_bytes: Option<u64>,
    /// The extracted rootfs's file bytes, as measured from the archive.
    ///
    /// Unlike the download this is a property of a completed extraction, so it
    /// is `None` until someone has measured that distro's archive. Guessing it
    /// from the compressed size would be wrong by a factor of two or more, and
    /// a raw disk image is not a rootfs at all, so its size would be the wrong
    /// number to show.
    #[serde(default)]
    pub installed_bytes: Option<u64>,
    /// The package repository lines the guest's package manager needs.
    ///
    /// For apt this is `/etc/apt/sources.list`; for pacman it is
    /// `/etc/pacman.d/mirrorlist`. Empty means the rootfs ships its own and
    /// the setup script leaves them alone.
    pub repositories: Vec<String>,
}

impl DistroManifest {
    /// Parse and validate one manifest.
    pub fn from_json(text: &str) -> Result<Self, ManifestError> {
        let manifest: Self =
            serde_json::from_str(text).map_err(|error| ManifestError::Json(error.to_string()))?;
        manifest.validate()?;
        Ok(manifest)
    }

    fn validate(&self) -> Result<(), ManifestError> {
        if self.id.is_empty()
            || !self
                .id
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        {
            return Err(ManifestError::Invalid {
                field: "id",
                reason: "must be lowercase ASCII letters, digits or `-`".to_string(),
            });
        }
        if self.display_name.trim().is_empty() {
            return Err(ManifestError::Invalid {
                field: "displayName",
                reason: "must not be empty".to_string(),
            });
        }
        if !self.rootfs_url.starts_with("https://") {
            return Err(ManifestError::Invalid {
                field: "rootfsUrl",
                reason: "must be an https URL".to_string(),
            });
        }
        // chroot-ng runs AArch64 userlands only, and every shipped rootfs is
        // one. A manifest naming another architecture would install a guest
        // that cannot start, after a download measured in hundreds of MB.
        if self.arch != SUPPORTED_ARCH {
            return Err(ManifestError::Invalid {
                field: "arch",
                reason: format!("must be `{SUPPORTED_ARCH}`"),
            });
        }
        if !self.shell.starts_with('/') {
            return Err(ManifestError::Invalid {
                field: "shell",
                reason: "must be an absolute guest path".to_string(),
            });
        }
        for line in &self.repositories {
            if line.trim().is_empty() || line.trim_start().starts_with('#') {
                return Err(ManifestError::Invalid {
                    field: "repositories",
                    reason: "must be non-empty repository lines, not blanks or comments"
                        .to_string(),
                });
            }
        }
        if self.download_bytes == Some(0) {
            return Err(ManifestError::Invalid {
                field: "downloadBytes",
                reason: "must be a positive byte count or null, not zero".to_string(),
            });
        }
        if self.installed_bytes == Some(0) {
            return Err(ManifestError::Invalid {
                field: "installedBytes",
                reason: "must be a positive byte count or null, not zero".to_string(),
            });
        }

        let checksum = self.sha256.trim();
        let is_sha256 = checksum.len() == 64 && checksum.bytes().all(|byte| byte.is_ascii_hexdigit());
        if !is_sha256 && !checksum.starts_with("PLACEHOLDER:") {
            return Err(ManifestError::Invalid {
                field: "sha256",
                reason: "must be 64 hex digits or start with `PLACEHOLDER:`".to_string(),
            });
        }
        Ok(())
    }

    /// The checksum to verify against, or the reason this manifest cannot be
    /// installed yet.
    ///
    /// This is checked before the download, not after it: a placeholder must
    /// cost the user a clear error, not a two-hundred-megabyte transfer.
    pub fn published_sha256(&self) -> Result<&str, ManifestError> {
        let value = self.sha256.trim();
        let is_sha256 = value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit());
        if is_sha256 {
            Ok(value)
        } else {
            Err(ManifestError::PlaceholderChecksum {
                id: self.id.clone(),
                note: value.to_string(),
            })
        }
    }
}

/// Why a manifest could not be read.
#[derive(Debug)]
pub enum ManifestError {
    Json(String),
    Invalid {
        field: &'static str,
        reason: String,
    },
    PlaceholderChecksum {
        id: String,
        note: String,
    },
}

impl fmt::Display for ManifestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(message) => write!(formatter, "invalid manifest JSON: {message}"),
            Self::Invalid { field, reason } => {
                write!(formatter, "invalid manifest field `{field}`: {reason}")
            }
            Self::PlaceholderChecksum { id, note } => write!(
                formatter,
                "distro `{id}` has no published SHA-256 yet: {note}"
            ),
        }
    }
}

impl std::error::Error for ManifestError {}

// The source text is embedded so the manifests travel with the library. The
// array is deliberately small and explicit: adding a distro is a reviewed
// file, not a directory listing that differs between builds.
const SOURCES: &[(&str, &str)] = &[
    ("ubuntu.json", include_str!("../distros/ubuntu.json")),
    ("debian.json", include_str!("../distros/debian.json")),
    ("arch.json", include_str!("../distros/arch.json")),
];

static MANIFESTS: OnceLock<Vec<DistroManifest>> = OnceLock::new();

/// Every manifest that parsed successfully.
///
/// An embedded manifest that does not parse is a build bug, and the test suite
/// fails on it. At runtime the broken entry is logged and skipped so one bad
/// manifest cannot take the whole installer down; [`find`] then reports the
/// distro as unknown instead of guessing.
pub fn manifests() -> &'static [DistroManifest] {
    MANIFESTS.get_or_init(|| {
        SOURCES
            .iter()
            .filter_map(|(name, text)| match DistroManifest::from_json(text) {
                Ok(manifest) => Some(manifest),
                Err(error) => {
                    log::error!("drosh-native: manifest {name} is unusable: {error}");
                    None
                }
            })
            .collect()
    })
}

/// The manifest with [id], if one is shipped and parsed.
pub fn find(id: &str) -> Option<&'static DistroManifest> {
    manifests().iter().find(|manifest| manifest.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shipped_manifest_parses_and_has_a_unique_id() {
        let manifests = manifests();
        assert_eq!(manifests.len(), SOURCES.len());

        let mut ids = manifests.iter().map(|manifest| manifest.id.as_str()).collect::<Vec<_>>();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), manifests.len());
    }

    #[test]
    fn ubuntu_ships_a_real_sha256() {
        let ubuntu = find("ubuntu").expect("Ubuntu is the default distro");
        assert_eq!(ubuntu.package_manager, PackageManager::Apt);
        assert_eq!(ubuntu.archive, ArchiveKind::TarXz);
        assert!(ubuntu.published_sha256().is_ok());
    }

    #[test]
    fn an_installable_manifest_pins_a_dated_release() {
        // A rolling `release/` URL is republished at every point release, so
        // the recorded digest goes stale under it and the install fails its
        // own checksum after a several-hundred-megabyte download. An
        // installable manifest must pin a dated release directory instead.
        for manifest in manifests() {
            if manifest.published_sha256().is_err() {
                continue;
            }
            assert!(
                manifest.rootfs_url.contains("/release-"),
                "{}: {} does not pin a dated release",
                manifest.id,
                manifest.rootfs_url,
            );
        }
    }

    #[test]
    fn a_placeholder_checksum_is_refused_before_an_install() {
        let debian = find("debian").expect("Debian is shipped");
        assert!(matches!(
            debian.published_sha256(),
            Err(ManifestError::PlaceholderChecksum { .. })
        ));
    }

    #[test]
    fn a_manifest_without_a_checksum_is_invalid() {
        let text = r#"{
            "id": "test",
            "displayName": "Test",
            "arch": "aarch64",
            "rootfsUrl": "https://example.invalid/rootfs.tar.xz",
            "sha256": "not-a-checksum",
            "archive": "tar.xz",
            "packageManager": "apt",
            "shell": "/bin/sh",
            "repositories": []
        }"#;
        assert!(matches!(
            DistroManifest::from_json(text),
            Err(ManifestError::Invalid { field: "sha256", .. })
        ));
    }

    #[test]
    fn a_manifest_must_use_https() {
        let text = r#"{
            "id": "test",
            "displayName": "Test",
            "arch": "aarch64",
            "rootfsUrl": "http://example.invalid/rootfs.tar.xz",
            "sha256": "0000000000000000000000000000000000000000000000000000000000000000",
            "archive": "tar.xz",
            "packageManager": "apt",
            "shell": "/bin/sh",
            "repositories": []
        }"#;
        assert!(matches!(
            DistroManifest::from_json(text),
            Err(ManifestError::Invalid { field: "rootfsUrl", .. })
        ));
    }

    #[test]
    fn a_manifest_for_another_architecture_is_refused() {
        // chroot-ng only runs AArch64 userlands, so an armhf or x86_64 entry
        // is an install that downloads and then cannot start.
        let text = r#"{
            "id": "test",
            "displayName": "Test",
            "arch": "x86_64",
            "rootfsUrl": "https://example.invalid/rootfs.tar.xz",
            "sha256": "0000000000000000000000000000000000000000000000000000000000000000",
            "archive": "tar.xz",
            "packageManager": "apt",
            "shell": "/bin/sh",
            "repositories": []
        }"#;
        assert!(matches!(
            DistroManifest::from_json(text),
            Err(ManifestError::Invalid { field: "arch", .. })
        ));
    }

    #[test]
    fn a_blank_repository_line_is_refused() {
        let text = r#"{
            "id": "test",
            "displayName": "Test",
            "arch": "aarch64",
            "rootfsUrl": "https://example.invalid/rootfs.tar.xz",
            "sha256": "0000000000000000000000000000000000000000000000000000000000000000",
            "archive": "tar.xz",
            "packageManager": "apt",
            "shell": "/bin/sh",
            "repositories": ["  "]
        }"#;
        assert!(matches!(
            DistroManifest::from_json(text),
            Err(ManifestError::Invalid { field: "repositories", .. })
        ));
    }

    #[test]
    fn an_unknown_field_is_rejected_rather_than_ignored() {
        let text = r#"{
            "id": "test",
            "displayName": "Test",
            "arch": "aarch64",
            "rootfsUrl": "https://example.invalid/rootfs.tar.xz",
            "sha256": "0000000000000000000000000000000000000000000000000000000000000000",
            "archive": "tar.xz",
            "packageManager": "apt",
            "shell": "/bin/sh",
            "repositories": [],
            "surprise": true
        }"#;
        assert!(matches!(
            DistroManifest::from_json(text),
            Err(ManifestError::Json(_))
        ));
    }

    #[test]
    fn every_shipped_manifest_names_an_absolute_shell_and_a_package_manager() {
        for manifest in manifests() {
            assert!(manifest.shell.starts_with('/'), "{}: shell", manifest.id);
            assert_eq!(manifest.arch, SUPPORTED_ARCH, "{}: arch", manifest.id);
            match manifest.package_manager {
                PackageManager::Apt => assert!(
                    manifest.repositories.iter().all(|line| line.starts_with("deb ")),
                    "{}: apt repositories are `deb` lines",
                    manifest.id
                ),
                PackageManager::Pacman => assert!(
                    manifest.repositories.iter().all(|line| line.starts_with("Server =")),
                    "{}: pacman repositories are `Server =` lines",
                    manifest.id
                ),
            }
        }
    }

    #[test]
    fn the_arch_manifest_uses_pacman_and_gzip() {
        let arch = find("arch").expect("Arch Linux ARM is shipped");
        assert_eq!(arch.package_manager, PackageManager::Pacman);
        assert_eq!(arch.archive, ArchiveKind::TarGz);
    }

    #[test]
    fn every_shipped_manifest_states_a_real_download_size() {
        // The picker shows this number before a download. A manifest with no
        // size would make every card say "unknown" even though the publisher
        // states a Content-Length, which is the cheap half of the cost.
        for manifest in manifests() {
            let bytes = manifest
                .download_bytes
                .unwrap_or_else(|| panic!("{}: downloadBytes is missing", manifest.id));
            assert!(bytes > 0, "{}: downloadBytes is zero", manifest.id);
        }
    }

    #[test]
    fn an_unmeasured_installed_size_is_null_rather_than_zero() {
        // `None` is the honest answer until the archive has been extracted;
        // zero would render as a guest that occupies no space.
        for manifest in manifests() {
            if let Some(bytes) = manifest.installed_bytes {
                assert!(bytes > 0, "{}: installedBytes is zero", manifest.id);
            }
        }
    }

    #[test]
    fn a_zero_size_is_rejected() {
        let text = r#"{
            "id": "test",
            "displayName": "Test",
            "arch": "aarch64",
            "rootfsUrl": "https://example.invalid/rootfs.tar.xz",
            "sha256": "0000000000000000000000000000000000000000000000000000000000000000",
            "archive": "tar.xz",
            "packageManager": "apt",
            "shell": "/bin/sh",
            "repositories": [],
            "downloadBytes": 0
        }"#;
        assert!(matches!(
            DistroManifest::from_json(text),
            Err(ManifestError::Invalid { field: "downloadBytes", .. })
        ));
    }

    #[test]
    fn a_manifest_may_omit_both_sizes() {
        let text = r#"{
            "id": "test",
            "displayName": "Test",
            "arch": "aarch64",
            "rootfsUrl": "https://example.invalid/rootfs.tar.xz",
            "sha256": "0000000000000000000000000000000000000000000000000000000000000000",
            "archive": "tar.xz",
            "packageManager": "apt",
            "shell": "/bin/sh",
            "repositories": []
        }"#;
        let manifest = DistroManifest::from_json(text).expect("sizes are optional");
        assert_eq!(manifest.download_bytes, None);
        assert_eq!(manifest.installed_bytes, None);
    }
}
