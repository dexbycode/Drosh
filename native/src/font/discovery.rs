//! Finding the faces the system ships.
//!
//! Inspired by: github.com/ghostty-org/ghostty — `src/font/discovery.zig`,
//! whose fontconfig and CoreText backends answer "give me a face for this
//! codepoint". Adapted for Drosh — dev.drosh.
//!
//! Changes: there is no query and no fontconfig. Android has one fixed font
//! directory and one naming scheme, so discovery is a directory listing against
//! a known list. That removes a C dependency from the NDK build and gives the
//! same answer on every device.
//!
//! ## Why a fixed list
//!
//! A directory listing alone would offer every face the system has, and the
//! order it offered them in would decide which one draws a Han character. The
//! list is ordered instead: the CJK face first, then the symbols, then the
//! emoji face. A face that is not there is skipped, so the list can name fonts
//! that only some Android versions ship.
//!
//! ## Why index zero
//!
//! Android's CJK font is a collection of four faces — Japanese, Korean,
//! Simplified and Traditional Chinese — and index zero is the Japanese one. All
//! four cover the ideographs a terminal sees; the difference is which shapes
//! the language expects. Picking by script is the next step after this one, and
//! it needs the codepoint, which is the renderer's question, not discovery's.

use std::path::{Path, PathBuf};

/// Where Android keeps its fonts.
pub const SYSTEM_FONT_DIR: &str = "/system/fonts";

/// The faces to offer as fallbacks, in the order they are tried.
///
/// Ordered by how much text they cover: one CJK face answers most of what a
/// Latin terminal is missing, and the emoji face goes last because a codepoint
/// an earlier face covers should be drawn by it — an emoji face draws a heart as
/// a colour picture, and a font that has the plain heart should win.
const KNOWN: &[&str] = &[
    // Han: 16 MiB of collection, and the reason this list is lazy.
    "NotoSansCJK-Regular.ttc",
    "NotoSansCJK-VF.otf.ttc",
    "NotoSansCJKjp-Regular.otf",
    // Scripts Android ships beside the Latin face.
    "NotoSansArabic-Regular.ttf",
    "NotoSansDevanagari-Regular.ttf",
    "NotoSansThai-Regular.ttf",
    "NotoSansHebrew-Regular.ttf",
    // Symbols and arrows: box drawing, technical, geometric.
    "NotoSansSymbols-Regular-Subsetted.ttf",
    "NotoSansSymbols-Regular.ttf",
    "NotoSansSymbols2-Regular.ttf",
    // Emoji last: a colour picture only when nothing else has the codepoint.
    "NotoColorEmoji.ttf",
];

/// One file that exists, and the face inside it to offer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    /// The file.
    pub path: PathBuf,
    /// The index of the face inside it. Zero for a plain font file.
    pub index: u32,
}

/// The faces under [dir] that are on the list, in the list's order.
///
/// A missing directory is not an error: the host test run and a device without
/// that directory both get an empty list, and the terminal draws with its own
/// face alone.
pub fn candidates(dir: &Path) -> Vec<Candidate> {
    let mut found = Vec::new();
    for name in KNOWN {
        let path = dir.join(name);
        if !path.is_file() {
            continue;
        }
        found.push(Candidate { path, index: 0 });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory of empty files: discovery only asks whether a file is there,
    /// and the bytes are read when a face is first needed.
    fn directory_with(names: &[&str]) -> PathBuf {
        let mut dir = std::env::temp_dir();
        // One directory per listing: the tests run in parallel in one process,
        // and a shared directory would let one test see the other's files.
        dir.push(format!(
            "drosh-discovery-{}-{}",
            std::process::id(),
            names.join("-")
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a temp directory");
        for name in names {
            std::fs::write(dir.join(name), b"").expect("an empty font file");
        }
        dir
    }

    #[test]
    fn discovery_keeps_the_names_it_knows_and_skips_the_rest() {
        let dir = directory_with(&["NotoColorEmoji.ttf", "Unrelated.ttf"]);

        let found = candidates(&dir);

        assert_eq!(found.len(), 1, "an unknown face is not a fallback");
        assert!(found[0].path.ends_with("NotoColorEmoji.ttf"));
        assert_eq!(found[0].index, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn discovery_offers_the_faces_in_the_list_order() {
        // Emoji is last on the list, so it is last here too, even though it
        // sorts first alphabetically.
        let dir = directory_with(&["NotoColorEmoji.ttf", "NotoSansSymbols2-Regular.ttf"]);

        let found = candidates(&dir);

        let names: Vec<String> = found
            .iter()
            .map(|face| {
                face.path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(
            names,
            [
                "NotoSansSymbols2-Regular.ttf".to_string(),
                "NotoColorEmoji.ttf".to_string()
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_directory_is_no_faces_rather_than_a_failure() {
        let missing = std::env::temp_dir().join("drosh-discovery-no-such-directory");
        assert!(candidates(&missing).is_empty());
    }
}
