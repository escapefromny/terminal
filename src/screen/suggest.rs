//! What there is to know about the prompt before suggesting how to go on.

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::{Dimensions, GridCell};
use alacritty_terminal::index::Column;

use super::{Screen, rows};

/// A line with the cursor right after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Typed {
    /// With any spaces at its end.
    pub line: String,
    /// How many cells there are from the cursor to the edge, or to what the shell shows there.
    pub room: usize,
}

impl<L: EventListener> Screen<L> {
    /// What is typed, if the cursor is at its end and nothing is selected.
    pub fn typed_to_cursor(&self) -> Option<Typed> {
        let (start, _) = self.input()?;
        let cursor = self.cursor();
        let is_at_end = self.written_end(cursor) <= cursor;
        if !is_at_end || !self.is_one_line() || self.has_selected_input() {
            return None;
        }
        let grid = self.term.grid();
        let line = rows::text(grid, start, cursor);
        let cells = rows::row(grid, cursor.0);
        let taken = (cursor.1..grid.columns()).find(|&column| !cells[Column(column)].is_empty());
        let end = taken.map_or(grid.columns(), |column| column.saturating_sub(1));
        Some(Typed {
            line,
            room: end.saturating_sub(cursor.1),
        })
    }

    /// Whether the shell shows a suggestion of its own.
    pub fn shell_suggests(&self) -> bool {
        let cursor = self.cursor();
        self.input().is_some() && self.is_suggestion(cursor, self.written_end(cursor))
    }
}
