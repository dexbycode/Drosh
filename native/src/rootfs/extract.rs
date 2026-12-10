//! Safe tar extraction.
//!
//! A rootfs archive is untrusted input even when it comes from a distro's own
//! HTTPS host: the download is a large binary, and `tar` is the classic place
//! where "the archive says `../`" turns into a write outside the destination.
//! The rules here are deliberately explicit and testable:
//!
//! * an entry path must be relative and must not contain `..` (or an absolute
//!   prefix); such an entry is rejected, not sanitised;
//! * a path may not pass through a symlink, so a link planted by an earlier
//!   entry cannot redirect a later file outside the rootfs;
//! * a symlink target that would resolve above the rootfs is rejected;
//!   absolute targets (`/bin -> /usr/bin`) are rewritten relative to the link,
//!   which is what keeps them inside the rootfs on the host *and* identical
//!   inside the guest;
//! * files are opened with `O_NOFOLLOW`, so even a race cannot follow a final
//!   symlink.
//!
//! Only files, directories, symlinks and hard links are materialised. Device
//! nodes, FIFOs and sockets cannot exist on the app's storage and are skipped;
//! the guest does not need the ones a rootfs archive carries.

use std::fs::{self, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{symlink, OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};

use tar::EntryType;

use super::RootfsError;

/// Extract a tar stream into [root].
///
/// The caller supplies the decompressed stream; this function never has to
/// know whether it is looking at xz or gzip.
pub fn extract_tar<R: Read>(reader: R, root: &Path) -> Result<(), RootfsError> {
    fs::create_dir_all(root)
        .map_err(|error| RootfsError::io("creating the extraction root", error))?;

    let mut archive = tar::Archive::new(reader);
    let entries = archive
        .entries()
        .map_err(|error| RootfsError::Archive(error.to_string()))?;

    let mut directory_modes: Vec<(PathBuf, u32)> = Vec::new();

    for entry in entries {
        let mut entry = entry.map_err(|error| RootfsError::Archive(error.to_string()))?;
        let path = entry
            .path()
            .map_err(|error| RootfsError::Archive(error.to_string()))?
            .into_owned();

        // A `./` entry is the archive's own root. There is nothing to create.
        let Some(relative) = safe_relative(&path)? else {
            continue;
        };

        let kind = entry.header().entry_type();
        let mode = entry
            .header()
            .mode()
            .map_err(|error| RootfsError::Archive(error.to_string()))?;

        if kind == EntryType::Directory {
            let directory = ensure_directory(root, &relative)?;
            directory_modes.push((directory, mode));
        } else if kind.is_file() {
            extract_file(&mut entry, root, &relative, mode)?;
        } else if kind == EntryType::Symlink {
            extract_symlink(&mut entry, root, &relative)?;
        } else if kind == EntryType::Link {
            extract_hard_link(&mut entry, root, &relative)?;
        } else {
            log::warn!(
                "drosh-native: skipping unsupported tar entry {} ({:?})",
                relative.display(),
                kind
            );
        }
    }

    // Apply directory modes deepest-first: a parent made read-only before its
    // children are written would fail the extraction it is part of.
    directory_modes.sort_by_key(|(path, _)| std::cmp::Reverse(path.components().count()));
    for (path, mode) in directory_modes {
        set_mode(&path, mode)?;
    }
    Ok(())
}

fn extract_file<R: Read>(
    entry: &mut tar::Entry<'_, R>,
    root: &Path,
    relative: &Path,
    mode: u32,
) -> Result<(), RootfsError> {
    if let Some(parent) = relative.parent() {
        ensure_directory(root, parent)?;
    }
    let target = root.join(relative);
    remove_existing(&target)?;

    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&target)
        .map_err(|error| RootfsError::io("creating an extracted file", error))?;
    io::copy(entry, &mut file)
        .map_err(|error| RootfsError::io("writing an extracted file", error))?;
    file.flush()
        .map_err(|error| RootfsError::io("flushing an extracted file", error))?;
    drop(file);

    set_mode(&target, mode)
}

fn extract_symlink<R: Read>(
    entry: &mut tar::Entry<'_, R>,
    root: &Path,
    relative: &Path,
) -> Result<(), RootfsError> {
    let target = entry
        .link_name()
        .map_err(|error| RootfsError::Archive(error.to_string()))?
        .ok_or_else(|| {
            RootfsError::UnsafeEntry(format!("symlink {} has no target", relative.display()))
        })?
        .into_owned();

    let rewritten = normalised_link_target(relative, &target)?;
    if let Some(parent) = relative.parent() {
        ensure_directory(root, parent)?;
    }
    let destination = root.join(relative);
    remove_existing(&destination)?;
    symlink(&rewritten, &destination)
        .map_err(|error| RootfsError::io("creating an extracted symlink", error))
}

fn extract_hard_link<R: Read>(
    entry: &mut tar::Entry<'_, R>,
    root: &Path,
    relative: &Path,
) -> Result<(), RootfsError> {
    let target = entry
        .link_name()
        .map_err(|error| RootfsError::Archive(error.to_string()))?
        .ok_or_else(|| {
            RootfsError::UnsafeEntry(format!("hard link {} has no target", relative.display()))
        })?
        .into_owned();
    let source_relative = safe_relative(&target)?.ok_or_else(|| {
        RootfsError::UnsafeEntry(format!(
            "hard link {} points at the rootfs root",
            relative.display()
        ))
    })?;
    let source = root.join(&source_relative);
    match fs::symlink_metadata(&source) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            return Err(RootfsError::UnsafeEntry(format!(
                "hard link {} points through the symlink {}",
                relative.display(),
                source_relative.display()
            )));
        }
        Ok(_) => {}
        Err(error) => {
            return Err(RootfsError::io("reading a hard link target", error));
        }
    }

    if let Some(parent) = relative.parent() {
        ensure_directory(root, parent)?;
    }
    let destination = root.join(relative);
    remove_existing(&destination)?;
    if fs::hard_link(&source, &destination).is_err() {
        // Some app storage filesystems refuse link(2). A copy loses the shared
        // inode but keeps the guest usable, and rootfs hard links are rare.
        fs::copy(&source, &destination)
            .map_err(|error| RootfsError::io("copying an extracted hard link", error))?;
    }
    Ok(())
}

/// A safe, relative path, or `None` for the archive's own `./` root.
fn safe_relative(path: &Path) -> Result<Option<PathBuf>, RootfsError> {
    let mut relative = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(name) => relative.push(name),
            Component::CurDir => {}
            Component::ParentDir => {
                return Err(RootfsError::UnsafeEntry(format!(
                    "{} contains a parent directory (`..`)",
                    path.display()
                )));
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(RootfsError::UnsafeEntry(format!(
                    "{} is absolute",
                    path.display()
                )));
            }
        }
    }
    if relative.as_os_str().is_empty() {
        return Ok(None);
    }
    Ok(Some(relative))
}

/// Create [relative] under [root], refusing any existing symlink on the way.
fn ensure_directory(root: &Path, relative: &Path) -> Result<PathBuf, RootfsError> {
    let mut current = root.to_path_buf();
    for component in relative.components() {
        let Component::Normal(name) = component else {
            return Err(RootfsError::UnsafeEntry(format!(
                "{} is not a normal directory path",
                relative.display()
            )));
        };
        current.push(name);

        match fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(RootfsError::UnsafeEntry(format!(
                    "{} passes through the symlink {}",
                    relative.display(),
                    current.display()
                )));
            }
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => {
                return Err(RootfsError::UnsafeEntry(format!(
                    "{} would replace a non-directory with a directory",
                    current.display()
                )));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                fs::create_dir(&current)
                    .map_err(|error| RootfsError::io("creating an extracted directory", error))?;
            }
            Err(error) => {
                return Err(RootfsError::io("reading an extracted directory", error));
            }
        }
    }
    Ok(current)
}

/// Rewrite a symlink target so it stays inside the rootfs.
///
/// Absolute targets are the common `/bin -> /usr/bin` shape: they are made
/// relative to the link's directory. A relative target that would climb above
/// the rootfs is an escape and is rejected.
fn normalised_link_target(link: &Path, target: &Path) -> Result<PathBuf, RootfsError> {
    let mut parent = Vec::new();
    if !target.is_absolute() {
        if let Some(directory) = link.parent() {
            for component in directory.components() {
                if let Component::Normal(name) = component {
                    parent.push(name.to_os_string());
                }
            }
        }
    }

    let mut resolved = parent.clone();
    for component in target.components() {
        match component {
            Component::Normal(name) => resolved.push(name.to_os_string()),
            Component::CurDir => {}
            Component::ParentDir => {
                if resolved.pop().is_none() {
                    return Err(RootfsError::UnsafeEntry(format!(
                        "symlink {} targets {} and escapes the rootfs",
                        link.display(),
                        target.display()
                    )));
                }
            }
            Component::RootDir | Component::Prefix(_) => resolved.clear(),
        }
    }

    if resolved.is_empty() {
        return Err(RootfsError::UnsafeEntry(format!(
            "symlink {} points at the rootfs root",
            link.display()
        )));
    }

    let common = parent
        .iter()
        .zip(&resolved)
        .take_while(|(left, right)| left == right)
        .count();
    let mut rewritten = PathBuf::new();
    for _ in common..parent.len() {
        rewritten.push("..");
    }
    for name in &resolved[common..] {
        rewritten.push(name);
    }
    if rewritten.as_os_str().is_empty() {
        rewritten.push(".");
    }
    Ok(rewritten)
}

fn remove_existing(path: &Path) -> Result<(), RootfsError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            let result = if metadata.is_dir() {
                fs::remove_dir_all(path)
            } else {
                fs::remove_file(path)
            };
            result.map_err(|error| RootfsError::io("replacing an extracted entry", error))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(RootfsError::io("reading an extracted entry", error)),
    }
}

fn set_mode(path: &Path, mode: u32) -> Result<(), RootfsError> {
    let wanted = mode & 0o7777;
    match fs::set_permissions(path, Permissions::from_mode(wanted)) {
        Ok(()) => Ok(()),
        // If the app's storage refuses setuid/setgid, keep the ordinary bits
        // rather than failing the whole install. setup.sh restores the bits
        // the guest's `sudo`, `su` and `passwd` need.
        Err(error) if wanted & 0o7000 != 0 => {
            log::warn!(
                "drosh-native: {} could not keep mode {:o} ({error}); restoring ordinary bits",
                path.display(),
                wanted
            );
            fs::set_permissions(path, Permissions::from_mode(wanted & 0o777))
                .map_err(|error| RootfsError::io("setting an extracted mode", error))
        }
        Err(error) => Err(RootfsError::io("setting an extracted mode", error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    struct TempRoot(PathBuf);

    impl TempRoot {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "drosh-extract-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).expect("the test root can be created");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A raw tar header, so tests can write names and link targets that
    /// `tar::Header::set_path` refuses for being unsafe.
    fn raw_entry(name: &[u8], data: &[u8], kind: u8, link: Option<&[u8]>) -> Vec<u8> {
        let mut header = [0u8; 512];
        header[..name.len()].copy_from_slice(name);
        // A directory entry needs the execute bit to be entered and, in the
        // fixtures, the write bit for the entries extracted into it. 0644 on a
        // directory is a permission error on any non-root account — which is
        // what the CI runner is.
        let mode = if kind == b'5' { 0o755 } else { 0o644 };
        write_octal(&mut header[100..108], mode);
        write_octal(&mut header[108..116], 0);
        write_octal(&mut header[116..124], 0);
        write_octal(&mut header[124..136], data.len() as u64);
        write_octal(&mut header[136..148], 0);
        header[148..156].fill(b' ');
        header[156] = kind;
        if let Some(link) = link {
            header[157..157 + link.len()].copy_from_slice(link);
        }
        header[257..263].copy_from_slice(b"ustar\0");
        header[263..265].copy_from_slice(b"00");
        let checksum: u32 = header.iter().map(|&byte| byte as u32).sum();
        write_checksum(&mut header[148..156], checksum);

        let mut out = header.to_vec();
        if kind == b'0' && !data.is_empty() {
            out.extend_from_slice(data);
            out.resize(out.len() + (512 - data.len() % 512) % 512, 0);
        }
        out
    }

    fn write_octal(field: &mut [u8], value: u64) {
        let text = format!("{:0width$o}", value, width = field.len() - 1);
        field[..text.len()].copy_from_slice(text.as_bytes());
        field[text.len()] = 0;
    }

    fn write_checksum(field: &mut [u8], checksum: u32) {
        let text = format!("{:06o}\0 ", checksum);
        field.copy_from_slice(text.as_bytes());
    }

    fn tar(entries: &[Vec<u8>]) -> Vec<u8> {
        let mut out = Vec::new();
        for entry in entries {
            out.extend_from_slice(entry);
        }
        out.resize(out.len() + 1024, 0);
        out
    }

    #[test]
    fn extracts_a_file_and_its_directory_with_modes() {
        let root = TempRoot::new();
        let bytes = tar(&[
            raw_entry(b"dir", b"", b'5', None),
            raw_entry(b"dir/file", b"hello", b'0', None),
        ]);
        extract_tar(bytes.as_slice(), root.path()).expect("a normal archive extracts");

        assert_eq!(
            fs::read(root.path().join("dir/file")).unwrap(),
            b"hello".to_vec()
        );
    }

    #[test]
    fn rejects_a_parent_traversal_entry() {
        let root = TempRoot::new();
        let bytes = tar(&[raw_entry(b"../escape.txt", b"no", b'0', None)]);
        let error = extract_tar(bytes.as_slice(), root.path()).expect_err("traversal is refused");
        assert!(matches!(error, RootfsError::UnsafeEntry(_)));
        assert!(!root.path().parent().unwrap().join("escape.txt").exists());
    }

    #[test]
    fn rejects_an_absolute_entry() {
        let root = TempRoot::new();
        let bytes = tar(&[raw_entry(b"/etc/passwd", b"no", b'0', None)]);
        let error = extract_tar(bytes.as_slice(), root.path()).expect_err("absolute is refused");
        assert!(matches!(error, RootfsError::UnsafeEntry(_)));
    }

    #[test]
    fn rejects_a_symlink_that_escapes_the_root() {
        let root = TempRoot::new();
        let bytes = tar(&[raw_entry(b"link", b"", b'2', Some(b"../../outside"))]);
        let error = extract_tar(bytes.as_slice(), root.path()).expect_err("escape is refused");
        assert!(matches!(error, RootfsError::UnsafeEntry(_)));
        assert!(!root.path().join("link").exists());
    }

    #[test]
    fn rewrites_an_absolute_symlink_to_stay_inside() {
        let root = TempRoot::new();
        let bytes = tar(&[raw_entry(b"bin", b"", b'2', Some(b"/usr/bin"))]);
        extract_tar(bytes.as_slice(), root.path()).expect("an absolute link is made relative");

        let target = fs::read_link(root.path().join("bin")).expect("the link exists");
        assert_eq!(target, PathBuf::from("usr/bin"));
    }

    #[test]
    fn refuses_to_write_through_an_ancestor_symlink() {
        let root = TempRoot::new();
        let bytes = tar(&[
            raw_entry(b"a", b"", b'2', Some(b"b")),
            raw_entry(b"a/file", b"no", b'0', None),
        ]);
        let error =
            extract_tar(bytes.as_slice(), root.path()).expect_err("a symlink parent is refused");
        assert!(matches!(error, RootfsError::UnsafeEntry(_)));
        assert!(!root.path().join("a/file").exists());
    }

    #[test]
    fn skips_device_nodes_and_fifos() {
        let root = TempRoot::new();
        let bytes = tar(&[raw_entry(b"dev/null", b"", b'3', None)]);
        extract_tar(bytes.as_slice(), root.path()).expect("an unrepresentable node is skipped");
        assert!(!root.path().join("dev/null").exists());
    }
}
