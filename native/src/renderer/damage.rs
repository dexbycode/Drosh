//! Which rows changed since the last frame.
//!
//! A terminal repaints most of its cells most of the time, but only a few rows
//! actually change between two frames: a line of output, a cursor blink, a
//! selection drag. Uploading the whole grid for a blinking cursor is the single
//! largest avoidable cost in a terminal renderer, and Ghostty's answer is the
//! same as this one — the core says which rows changed and the renderer touches
//! only those.
//!
//! ## Why a bit per row
//!
//! One `u64` holds 64 rows, which is more than a phone screen has, so a full
//! screen usually costs a single word. A `Vec<bool>` would be a byte per row and
//! a `HashSet` would be an allocation per frame; neither is worth it for a set
//! that is nearly always either dense or empty.

/// The set of rows that changed since the last frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Damage {
    /// One bit per row, bit `row % 64` of word `row / 64`.
    words: Vec<u64>,
    /// The grid height the words describe.
    height: u32,
}

impl Damage {
    /// An empty set for a grid `height` rows tall.
    pub fn new(height: u32) -> Self {
        let words = vec![0; word_count(height)];
        Self { words, height }
    }

    /// The grid height this set describes.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Resize to a new grid height.
    ///
    /// Rows the grid no longer has are forgotten. Keeping them would let a
    /// shrunk grid report a row past its end, and the renderer would then index
    /// a cell buffer that is shorter than it expects — which is an out-of-bounds
    /// read in the one place where a wrong number is a wrong picture, not a
    /// crash.
    pub fn resize(&mut self, height: u32) {
        if height == self.height {
            return;
        }
        let words = word_count(height);
        self.words.resize(words, 0);
        self.height = height;
        // A bit past the last row can survive in the last word of a height that
        // is not a multiple of 64: the row is gone, the bit has to go with it.
        let tail = height % 64;
        if tail != 0 {
            if let Some(last) = self.words.last_mut() {
                *last &= (1u64 << tail) - 1;
            }
        }
    }

    /// Mark one row as changed. Rows outside the grid are ignored.
    pub fn mark(&mut self, row: u32) {
        if row >= self.height {
            return;
        }
        self.words[(row / 64) as usize] |= 1u64 << (row % 64);
    }

    /// Mark every row.
    pub fn mark_all(&mut self) {
        for word in &mut self.words {
            *word = u64::MAX;
        }
        let tail = self.height % 64;
        if tail != 0 {
            if let Some(last) = self.words.last_mut() {
                *last &= (1u64 << tail) - 1;
            }
        }
    }

    /// Forget every mark.
    pub fn clear(&mut self) {
        for word in &mut self.words {
            *word = 0;
        }
    }

    /// Whether `row` changed.
    pub fn is_set(&self, row: u32) -> bool {
        if row >= self.height {
            return false;
        }
        self.words[(row / 64) as usize] & (1u64 << (row % 64)) != 0
    }

    /// Whether nothing changed.
    pub fn is_empty(&self) -> bool {
        self.words.iter().all(|word| *word == 0)
    }

    /// How many rows changed.
    pub fn count(&self) -> usize {
        self.words.iter().map(|word| word.count_ones() as usize).sum()
    }

    /// The changed rows, ascending.
    pub fn rows(&self) -> impl Iterator<Item = u32> + '_ {
        self.words.iter().enumerate().flat_map(|(index, word)| {
            let base = (index as u32) * 64;
            let mut bits = *word;
            std::iter::from_fn(move || {
                if bits == 0 {
                    return None;
                }
                let offset = bits.trailing_zeros();
                bits &= bits - 1;
                Some(base + offset)
            })
        })
    }
}

/// How many `u64`s hold `height` rows.
fn word_count(height: u32) -> usize {
    height.div_ceil(64) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_marked_row_is_the_only_row_reported() {
        let mut damage = Damage::new(24);
        damage.mark(3);

        assert_eq!(damage.rows().collect::<Vec<_>>(), vec![3]);
        assert!(damage.is_set(3));
        assert!(!damage.is_set(4));
    }

    #[test]
    fn marking_the_same_row_twice_reports_it_once() {
        let mut damage = Damage::new(24);
        damage.mark(3);
        damage.mark(3);

        assert_eq!(damage.count(), 1);
    }

    #[test]
    fn a_row_outside_the_grid_is_ignored() {
        let mut damage = Damage::new(24);
        damage.mark(99);

        assert!(damage.is_empty());
        assert_eq!(damage.count(), 0);
    }

    #[test]
    fn marking_every_row_covers_exactly_the_grid() {
        let mut damage = Damage::new(100);
        damage.mark_all();

        assert_eq!(damage.count(), 100);
        assert!(!damage.is_set(100));
    }

    #[test]
    fn clearing_leaves_nothing_to_draw() {
        let mut damage = Damage::new(24);
        damage.mark_all();
        damage.clear();

        assert!(damage.is_empty());
    }

    #[test]
    fn a_shrunk_grid_forgets_the_rows_it_lost() {
        let mut damage = Damage::new(24);
        damage.mark(20);
        damage.resize(10);

        assert!(damage.is_empty());
        assert!(!damage.is_set(20));
        // And the same row can be marked again now that the grid is smaller
        // than it: the bit must not be left over from before.
        damage.mark(20);
        assert!(damage.is_empty());
    }

    #[test]
    fn rows_come_back_in_order_across_word_boundaries() {
        let mut damage = Damage::new(200);
        damage.mark(70);
        damage.mark(5);
        damage.mark(130);

        assert_eq!(damage.rows().collect::<Vec<_>>(), vec![5, 70, 130]);
    }
}
