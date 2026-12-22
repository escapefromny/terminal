//! Where the rows of a block go.

use std::ops::Range;

/// Space above and below a block's text.
pub const BLOCK_PADDING: f32 = 16.0;

/// Space between a command and what it printed.
pub const OUTPUT_GAP: f32 = 8.0;

/// The rows of a block from its top, with its output set a little apart from its command.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spacing {
    pub rows: usize,
    /// How many of them are the prompt and command. Zero if there is nothing to set apart, as in a
    /// full-screen program.
    pub command_rows: usize,
}

impl Spacing {
    fn gap(self) -> f32 {
        let has_both = self.command_rows > 0 && self.command_rows < self.rows;
        if has_both { OUTPUT_GAP } else { 0.0 }
    }

    pub fn height(self, row_height: f32) -> f32 {
        self.rows as f32 * row_height + self.gap() + 2.0 * BLOCK_PADDING
    }

    pub fn top_of(self, row: usize, row_height: f32) -> f32 {
        let gap = if row >= self.command_rows {
            self.gap()
        } else {
            0.0
        };
        BLOCK_PADDING + row as f32 * row_height + gap
    }

    /// The row at a distance from the top, or `None` above the first. Continues past the last, as
    /// if there were more. The gap counts as part of the row after it.
    pub fn row_at(self, distance: f32, row_height: f32) -> Option<usize> {
        let distance = distance - BLOCK_PADDING;
        if distance < 0.0 {
            return None;
        }
        let row = (distance / row_height) as usize;
        if self.gap() == 0.0 || row < self.command_rows {
            return Some(row);
        }
        let row = ((distance - OUTPUT_GAP).max(0.0) / row_height) as usize;
        Some(row.max(self.command_rows))
    }

    /// The rows with any part of them between two distances from the top.
    pub fn rows_between(self, from: f32, to: f32, row_height: f32) -> Range<usize> {
        let first = self.row_at(from, row_height).unwrap_or(0);
        let last = self.row_at(to, row_height);
        let end = last.map_or(0, |row| {
            row + usize::from(self.top_of(row, row_height) < to)
        });
        first..end.min(self.rows).max(first)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROW: f32 = 10.0;
    const TOP: f32 = BLOCK_PADDING;

    fn spacing(rows: usize, command_rows: usize) -> Spacing {
        Spacing { rows, command_rows }
    }

    #[test]
    fn output_is_set_apart() {
        let both = spacing(5, 2);
        assert_eq!(both.top_of(1, ROW), TOP + 10.0);
        assert_eq!(both.top_of(2, ROW), TOP + 20.0 + OUTPUT_GAP);
        assert_eq!(both.height(ROW), 50.0 + OUTPUT_GAP + 2.0 * BLOCK_PADDING);
        // The space below the last row is the same as above the first.
        let end = both.top_of(4, ROW) + ROW;
        assert_eq!(both.height(ROW) - end, BLOCK_PADDING);
    }

    #[test]
    fn there_is_no_gap_with_nothing_on_one_side_of_it() {
        for one in [spacing(2, 2), spacing(3, 0), spacing(0, 0)] {
            assert_eq!(one.height(ROW), one.rows as f32 * ROW + 2.0 * BLOCK_PADDING);
            assert_eq!(one.top_of(2, ROW), TOP + 20.0);
        }
    }

    #[test]
    fn every_position_belongs_to_a_row() {
        for spacing in [spacing(5, 2), spacing(5, 0), spacing(5, 5)] {
            assert_eq!(spacing.row_at(TOP - 0.1, ROW), None);
            for row in 0..5 {
                let top = spacing.top_of(row, ROW);
                assert_eq!(spacing.row_at(top, ROW), Some(row));
                assert_eq!(spacing.row_at(top + ROW - 0.1, ROW), Some(row));
            }
            assert_eq!(spacing.row_at(spacing.top_of(7, ROW), ROW), Some(7));
        }
    }

    #[test]
    fn rows_in_view() {
        let both = spacing(5, 2);
        assert_eq!(both.rows_between(0.0, 1000.0, ROW), 0..5);
        assert_eq!(both.rows_between(0.0, TOP, ROW), 0..0);
        assert_eq!(both.rows_between(0.0, TOP + 10.0, ROW), 0..1);
        assert_eq!(both.rows_between(TOP + 5.0, TOP + 10.1, ROW), 0..2);
        // Only the gap is in view after the command.
        assert_eq!(both.rows_between(TOP + 15.0, TOP + 25.0, ROW), 1..2);
        assert!(both.rows_between(1000.0, 1100.0, ROW).is_empty());
    }

    #[test]
    fn the_gap_belongs_to_the_output() {
        let gap = TOP + 20.0;
        assert_eq!(spacing(5, 2).row_at(gap, ROW), Some(2));
        assert_eq!(spacing(5, 2).row_at(gap + OUTPUT_GAP - 0.1, ROW), Some(2));
    }
}
