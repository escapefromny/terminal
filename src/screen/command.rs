//! Telling a command apart from the prompt in front of it.

use super::search::{self, Match};
use super::{Block, rows};

/// Commands pasted with more lines than this aren't worth looking through on every frame.
const MAX_ROWS: usize = 200;

impl Block<'_> {
    /// Where the command itself is, a piece for each of its lines.
    ///
    /// The shell says what it ran and where the output starts, but not where its prompt ended. So
    /// this looks for the command at the end of the lines before the output. If it was shown
    /// differently from how it ran, there is nothing to find.
    pub fn command_places(&self) -> Vec<Match> {
        let end = self.info.output_row.min(self.rows);
        let Some(command) = self.info.command.as_deref().map(str::trim_end) else {
            return Vec::new();
        };
        if end == 0 || end > MAX_ROWS || command.is_empty() {
            return Vec::new();
        }
        let parts: Vec<_> = command.split('\n').collect();
        let Some(first) = rows::lines_before(self.grid, end).checked_sub(parts.len()) else {
            return Vec::new();
        };
        let mut places = Vec::new();
        let mut index = 0_usize;
        search::each_line(self.grid, 0..end, |line| {
            let part = index.checked_sub(first).and_then(|it| parts.get(it));
            // Something can follow it at the far right of the row, where some prompts continue.
            let found = part.and_then(|part| line.find_before_blank(part.trim_end()));
            places.extend(found);
            index += 1;
        });
        places
    }
}
