//! Keeping a command in sight while its output scrolls past.

use std::ops::Range;

use alacritty_terminal::event::EventListener;

use super::scroll::{Position, Scroll};
use super::{BLOCK_PADDING, Screen, rows};

/// Most rows of a long command to keep in sight.
const MAX_ROWS: usize = 3;

/// A block's prompt and command, held at the top of the view.
#[derive(Clone, Debug, PartialEq)]
pub struct Pinned {
    pub index: usize,
    pub rows: Range<usize>,
    /// From the top of the view. Negative while the block's end pushes it out.
    pub top: f32,
    pub height: f32,
}

impl<L: EventListener> Screen<L> {
    /// The prompt and command to hold at the top of the view, once they have scrolled off it.
    pub fn pinned(&mut self) -> Option<Pinned> {
        if self.is_full_screen() {
            return None;
        }
        let position = self.top();
        // What is left of a block above an empty view is too little to need its command.
        if position.index >= self.stacked() || self.gap_above(position) > 0.0 {
            return None;
        }
        let Position { index, offset } = position;
        // A running program, or one that cleared the screen, laid out what is in view itself. Don't
        // cover any of it unless the user has gone looking further up.
        // What a filter leaves was laid out by us, and has to say what it was filtered from.
        let block = self.block(index);
        let (id, filtered) = (block.id, block.filtered.is_some());
        let laid_out = id == self.live_id || (self.cleared_at.0 == id && self.cleared_at.1 > 0);
        if laid_out && !filtered && self.scroll == Scroll::Bottom {
            return None;
        }

        let below = self.height(index) - offset;
        let rows = self.command_rows(index)?;
        let past = offset - rows.start as f32 * self.row_height;
        if past <= 0.0 || below <= 0.0 {
            return None;
        }
        // The space below the command grows in, so nothing jumps when it is first pinned.
        let height = BLOCK_PADDING + rows.len() as f32 * self.row_height + past.min(BLOCK_PADDING);
        Some(Pinned {
            index,
            rows,
            top: (below - height).min(0.0),
            height,
        })
    }

    /// How much of the view a block's command takes up once pinned.
    pub(super) fn pinned_height(&self, index: usize) -> f32 {
        self.command_rows(index).map_or(0.0, |rows| {
            rows.len() as f32 * self.row_height + 2.0 * BLOCK_PADDING
        })
    }

    /// The rows of a block worth pinning: its prompt and command, without the blank line many
    /// prompts start with. A small view has room for fewer, or none.
    fn command_rows(&self, index: usize) -> Option<Range<usize>> {
        let block = self.block(index);
        let end = block.info.output_row.min(block.rows);
        let start = (0..end).find(|&row| !rows::row(block.grid, row).is_clear())?;
        let room = (self.view / 3.0 - 2.0 * BLOCK_PADDING) / self.row_height;
        let shown = (room as usize).min(MAX_ROWS);
        (shown > 0).then(|| start..end.min(start + shown))
    }
}
