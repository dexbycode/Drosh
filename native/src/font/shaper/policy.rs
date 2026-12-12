//! Which adjacent cells may be shaped as one run.
//!
//! Ported from `android/terminal/.../font/LigaturePolicy.kt`. Ghostty's rule is
//! the same one, in `src/font/shaper/run.zig`.
//!
//! A terminal is a grid of cells, so shaping has to stop somewhere: a ligature
//! that joins two cells is drawn as one glyph across both, and that is exactly
//! what the font's `calt` table is for. Shaping the whole row would also join
//! unrelated words through kerning and would make the cost proportional to the
//! row on every frame.
//!
//! The policy is deliberately narrow: a run must have at least two printable
//! cells and must contain a pair from the programming-ligature alphabet. That
//! leaves prose, plain words and paths on the per-cell path, where a monospace
//! font belongs, and sends `!=`, `=>`, `->`, `::`, `&&` and friends through the
//! shaper.

/// The longest run shaped in one mask; a longer one falls back to cells.
pub const MAX_CELLS: usize = 32;

/// Characters that participate in programming ligatures.
///
/// The set is intentionally the operators, not every punctuation mark: `;`, `,`
/// and quotes never ligate in the programming fonts this app ships, and
/// including them would make far more rows take the shaped path.
const TRIGGERS: &[u8] = b"=<>!|&+-*/%^~.:?";

/// Whether one codepoint is part of the operator alphabet.
pub fn is_trigger(codepoint: u32) -> bool {
    (0x21..=0x7e).contains(&codepoint) && TRIGGERS.contains(&(codepoint as u8))
}

/// Whether `codepoints` is worth sending through the shaper.
///
/// A candidate is two to [`MAX_CELLS`] printable characters with at least one
/// adjacent trigger pair. The function is pure so the renderer can ask it once
/// per row without allocating anything.
pub fn can_shape(codepoints: &[u32]) -> bool {
    if codepoints.len() < 2 || codepoints.len() > MAX_CELLS {
        return false;
    }
    codepoints
        .windows(2)
        .any(|pair| is_trigger(pair[0]) && is_trigger(pair[1]))
}

/// How many cells the run that starts at `from` covers.
///
/// `joinable` is asked about the run's own column in the row — the caller's
/// cells are addressed from the row's first column, not from the run — and
/// returns false at the first cell that breaks it: a blank, a wide cell, a style
/// or colour change, the cursor, or the end of the row.
///
/// The scan lives here rather than in the renderer so that "start where the run
/// starts" is the signature, not something a caller can get wrong by subtracting
/// the wrong base. A run read from the row's first cell instead of from the cell
/// that triggered it redraws the row's opening text — a prompt, typically — at
/// the column where the user is typing.
pub fn run_length(from: u32, limit: u32, mut joinable: impl FnMut(u32) -> bool) -> u32 {
    let mut at = from;
    while at < limit && joinable(at) {
        at += 1;
    }
    at - from
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(text: &str) -> Vec<u32> {
        text.chars().map(u32::from).collect()
    }

    #[test]
    fn a_pair_of_operators_is_worth_shaping() {
        assert!(can_shape(&cells("->")));
        assert!(can_shape(&cells("a != b")));
        assert!(can_shape(&cells("&&")));
    }

    #[test]
    fn a_plain_word_is_not() {
        assert!(!can_shape(&cells("hello")));
        assert!(!can_shape(&cells("ls -la")));
        assert!(!can_shape(&cells("/usr/bin")));
    }

    #[test]
    fn one_cell_is_never_a_run() {
        assert!(!can_shape(&cells("=")));
        assert!(!can_shape(&[]));
    }

    #[test]
    fn a_run_longer_than_the_cap_falls_back_to_cells() {
        let long: Vec<u32> = vec![u32::from(b'='); MAX_CELLS + 1];
        assert!(!can_shape(&long));
    }

    #[test]
    fn only_operators_are_triggers() {
        assert!(is_trigger(u32::from(b'=')));
        assert!(!is_trigger(u32::from(b';')));
        assert!(!is_trigger(u32::from(b'a')));
        // Outside ASCII is never a trigger, whatever byte it would truncate to.
        assert!(!is_trigger(0x2212));
    }

    #[test]
    fn a_run_stops_at_the_first_cell_that_breaks_it() {
        let length = run_length(2, 10, |column| column < 5);

        assert_eq!(length, 3);
    }
}
