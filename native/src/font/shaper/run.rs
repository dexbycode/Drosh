//! Splitting a row of cells into shaping runs.
//!
//! Ported from `android/terminal/.../font/RunSplitter.kt` and `Emoji.kt`, which
//! follow Ghostty's `src/font/shaper/run.zig` (`RunIterator.next`).
//!
//! ## Why runs and not the whole row
//!
//! Shaping a whole row at once would let a ligature join two cells that the grid
//! has to keep separate, and it would let a style change in the middle of the
//! row be drawn with the style of one end. A run is the maximal span of a row
//! that can be shaped together: one style, one presentation, and no break the
//! terminal has asked for.
//!
//! ## The rules, in the order Ghostty applies them
//!
//! 1. Trim the empty cells on the right.
//! 2. Skip invisible cells.
//! 3. Break when the style changes — except the background colour, which is
//!    painted per cell anyway.
//! 4. Break the `f`+`l`/`i` and `s`+`t` ligatures on purpose: a terminal's grid
//!    is one cell per codepoint, and a ligature that joins two of them draws a
//!    glyph in two cells' worth of space.
//! 5. Break when the presentation changes — text versus emoji.
//! 6. Break at the cursor.
//!
//! The rules that need the engine's grapheme table (ZWJ sequences, combining
//! marks) are not applied here: the frame carries one codepoint per cell, and a
//! grapheme that spans cells is handled by the atlas as a single mask.

/// A span of one row that is shaped together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    /// Where the run starts, in cells.
    pub start: u32,
    /// Where the run ends, exclusive, in cells.
    pub end: u32,
    /// The codepoints, in order.
    pub codepoints: Vec<u32>,
}

impl Run {
    /// How many cells the run covers.
    pub fn length(&self) -> u32 {
        self.end - self.start
    }

    /// The run as text, for the shaper.
    pub fn text(&self) -> String {
        self.codepoints.iter().filter_map(|cp| char::from_u32(*cp)).collect()
    }

    /// Whether the run is worth sending through the shaper: at least two cells
    /// with an adjacent operator pair.
    pub fn is_shapable(&self) -> bool {
        super::policy::can_shape(&self.codepoints)
    }
}

/// Split `codepoints` into runs.
///
/// `codepoints` are the row's cells, left to right; zero is an empty cell.
/// `styles` is the style id of each cell, or `None` when every cell shares one
/// style; the id is whatever the caller uses to mean "same style". `cursor` is
/// the column the cursor sits on, or a negative number when there is none.
pub fn split(codepoints: &[u32], styles: Option<&[u32]>, cursor: i32) -> Vec<Run> {
    if codepoints.is_empty() {
        return Vec::new();
    }

    // Trim the empty cells on the right.
    let mut max = codepoints.len();
    while max > 0 && codepoints[max - 1] == 0 {
        max -= 1;
    }
    if max == 0 {
        return Vec::new();
    }

    let mut runs = Vec::new();
    let mut i = 0;
    while i < max {
        // Skip invisible cells.
        while i < max && is_invisible(codepoints[i]) {
            i += 1;
        }
        if i >= max {
            break;
        }

        let start = i;
        let style = styles.and_then(|styles| styles.get(i).copied());
        let presentation = presentation_of(codepoints[i]);
        let mut acc: Vec<u32> = Vec::new();

        while i < max {
            if is_invisible(codepoints[i]) {
                break;
            }
            if is_spacer(codepoints[i]) {
                i += 1;
                continue;
            }

            // The cursor breaks the run around it.
            if cursor >= 0 && i as i32 == cursor {
                break;
            }
            if cursor >= 0 && i as i32 == cursor + 1 && (start as i32) < cursor {
                break;
            }

            // Style change.
            if let Some(styles) = styles {
                if styles.get(i).copied() != style {
                    break;
                }
            }

            // Presentation change: text versus emoji.
            if presentation_of(codepoints[i]) != presentation {
                break;
            }

            // The bad-ligature guard: a terminal's grid is one cell per
            // codepoint, and these two pairs would join them.
            if i > start && is_bad_ligature(codepoints[i - 1], codepoints[i]) {
                break;
            }

            acc.push(if codepoints[i] == 0 { u32::from(b' ') } else { codepoints[i] });
            i += 1;
        }

        if acc.is_empty() {
            // The inner loop broke on its first cell — a cursor sitting exactly
            // on the run's first column, or a cell that cannot start a run.
            // Without this step the outer loop would never advance, and a
            // terminal that hangs is worse than one that draws a cell alone.
            i += 1;
            continue;
        }
        runs.push(Run { start: start as u32, end: i as u32, codepoints: acc });
    }
    runs
}

/// Whether a codepoint is invisible and carries no glyph in its own cell.
fn is_invisible(codepoint: u32) -> bool {
    codepoint == 0 || codepoint == u32::from(b' ')
}

/// Whether a codepoint is a wide-character spacer.
fn is_spacer(codepoint: u32) -> bool {
    // The engine's width-zero cells are the real spacers; this placeholder is
    // kept so the rule reads the same as the Kotlin it came from.
    codepoint == 0xE000
}

/// The presentation a codepoint is drawn with: 1 for colour, 0 for text.
fn presentation_of(codepoint: u32) -> u8 {
    u8::from(is_emoji(codepoint))
}

/// The two pairs Ghostty breaks on purpose.
fn is_bad_ligature(previous: u32, current: u32) -> bool {
    let f = u32::from(b'f');
    let s = u32::from(b's');
    if previous == f && (current == u32::from(b'l') || current == u32::from(b'i')) {
        return true;
    }
    previous == s && current == u32::from(b't')
}

/// The ranges an emoji is the *expected* drawing in, inclusive and sorted.
///
/// A table, not a font query: the emoji font has a glyph for `→` too, and
/// drawing it in colour would be wrong. The blocks below are the emoji blocks
/// proper and the symbols Unicode defaults to emoji presentation.
const EMOJI_RANGES: &[(u32, u32)] = &[
    (0x2194, 0x2199),
    (0x21A9, 0x21AA),
    (0x231A, 0x231B),
    (0x23E9, 0x23F3),
    (0x23F8, 0x23FA),
    (0x25AA, 0x25AB),
    (0x25B6, 0x25B6),
    (0x25C0, 0x25C0),
    (0x25FB, 0x25FE),
    (0x2600, 0x27BF),
    (0x2934, 0x2935),
    (0x2B05, 0x2B07),
    (0x2B1B, 0x2B1C),
    (0x2B50, 0x2B50),
    (0x2B55, 0x2B55),
    (0x3030, 0x3030),
    (0x303D, 0x303D),
    (0x3297, 0x3297),
    (0x3299, 0x3299),
    (0x1F000, 0x1F02F),
    (0x1F0A0, 0x1F0FF),
    (0x1F10D, 0x1F10F),
    (0x1F12F, 0x1F12F),
    (0x1F16C, 0x1F171),
    (0x1F17E, 0x1F17F),
    (0x1F18E, 0x1F18E),
    (0x1F191, 0x1F19A),
    (0x1F1AD, 0x1F1E5),
    (0x1F201, 0x1F20F),
    (0x1F21A, 0x1F21A),
    (0x1F22F, 0x1F22F),
    (0x1F232, 0x1F23A),
    (0x1F23C, 0x1F23F),
    (0x1F249, 0x1F3FA),
    (0x1F400, 0x1F53D),
    (0x1F546, 0x1F64F),
    (0x1F680, 0x1F6FF),
    (0x1F774, 0x1F77F),
    (0x1F7D5, 0x1F7FF),
    (0x1F80C, 0x1F80F),
    (0x1F848, 0x1F84F),
    (0x1F85A, 0x1F85F),
    (0x1F888, 0x1F88F),
    (0x1F8AE, 0x1F8FF),
    (0x1F90C, 0x1F93A),
    (0x1F93C, 0x1F945),
    (0x1F947, 0x1FAFF),
    (0x1FC00, 0x1FFFD),
];

/// Whether `codepoint` should be drawn from the colour atlas.
///
/// Cheap enough to ask once per cell: the ranges are sorted and the search is a
/// binary one, so the cost is a handful of comparisons.
pub fn is_emoji(codepoint: u32) -> bool {
    let mut low = 0;
    let mut high = EMOJI_RANGES.len();
    while low < high {
        let middle = (low + high) / 2;
        let (start, end) = EMOJI_RANGES[middle];
        if codepoint < start {
            high = middle;
        } else if codepoint > end {
            low = middle + 1;
        } else {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(text: &str) -> Vec<u32> {
        text.chars().map(u32::from).collect()
    }

    #[test]
    fn a_row_without_blanks_is_one_run() {
        let runs = split(&cells("ab-cd"), None, -1);

        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].start, 0);
        assert_eq!(runs[0].end, 5);
        assert_eq!(runs[0].text(), "ab-cd");
    }

    #[test]
    fn a_blank_splits_the_row_into_two_runs() {
        // A space has no glyph, so it cannot be part of a run. This is why a
        // command with its argument is two runs, not one.
        let runs = split(&cells("ls -la"), None, -1);

        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].text(), "ls");
        assert_eq!(runs[1].text(), "-la");
    }

    #[test]
    fn empty_cells_on_the_right_are_trimmed() {
        let runs = split(&cells("ls  "), None, -1);

        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].end, 2);
    }

    #[test]
    fn a_row_of_only_empty_cells_has_no_runs() {
        assert!(split(&[0, 0, 0], None, -1).is_empty());
        assert!(split(&[], None, -1).is_empty());
    }

    #[test]
    fn an_invisible_cell_is_skipped_and_starts_no_run() {
        // "a b": the space belongs to no run, and the two words are separate.
        let runs = split(&cells("a b"), None, -1);

        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].text(), "a");
        assert_eq!(runs[1].text(), "b");
        assert_eq!(runs[1].start, 2);
    }

    #[test]
    fn a_style_change_breaks_the_run() {
        let codepoints = cells("abcd");
        let styles = [0u32, 0, 1, 1];
        let runs = split(&codepoints, Some(&styles), -1);

        assert_eq!(runs.len(), 2);
        assert_eq!((runs[0].start, runs[0].end), (0, 2));
        assert_eq!((runs[1].start, runs[1].end), (2, 4));
    }

    #[test]
    fn the_cursor_breaks_the_run_around_it() {
        let codepoints = cells("abcd");
        let runs = split(&codepoints, None, 2);

        // The cell under the cursor is drawn by the cursor pass, so the text
        // around it is two runs, neither containing column 2.
        assert_eq!(runs.len(), 2);
        assert_eq!((runs[0].start, runs[0].end), (0, 2));
        assert_eq!((runs[1].start, runs[1].end), (3, 4));
    }

    #[test]
    fn a_cursor_on_the_first_column_still_makes_progress() {
        // Without the progress step this is an infinite loop: the inner loop
        // breaks before it consumes a cell, and the outer one repeats.
        let runs = split(&cells("abc"), None, 0);

        assert_eq!(runs.len(), 1);
        assert_eq!((runs[0].start, runs[0].end), (1, 3));
    }

    #[test]
    fn the_fl_and_st_ligatures_are_broken_on_purpose() {
        let runs = split(&cells("fl"), None, -1);
        assert_eq!(runs.len(), 2, "f and l must not join into one glyph");

        let runs = split(&cells("st"), None, -1);
        assert_eq!(runs.len(), 2, "s and t must not join into one glyph");
    }

    #[test]
    fn a_presentation_change_breaks_the_run() {
        let codepoints = [u32::from(b'a'), 0x1F600, u32::from(b'b')];
        let runs = split(&codepoints, None, -1);

        assert_eq!(runs.len(), 3);
        assert_eq!(runs[1].codepoints, vec![0x1F600]);
    }

    #[test]
    fn the_ranges_are_sorted_and_answer_by_block() {
        // A binary search over an unsorted table finds some blocks and misses
        // others, which is a colour emoji drawn in one colour on one phone.
        for pair in EMOJI_RANGES.windows(2) {
            assert!(pair[0].1 < pair[1].0, "{:?} overlaps {:?}", pair[0], pair[1]);
        }
        assert!(is_emoji(0x1F600), "a grinning face is an emoji");
        assert!(is_emoji(0x2600), "the sun is an emoji");
        assert!(!is_emoji(u32::from(b'a')));
        assert!(!is_emoji(0x2192), "a plain arrow is text");
    }
}
