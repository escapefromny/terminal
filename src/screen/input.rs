//! Editing the line at the prompt with the mouse.
//!
//! The shell owns that line. We only know where it starts, from the shell's marks, and what it looks
//! like. So the cursor is moved with the arrow keys the user could have pressed, and text is removed
//! with backspaces, which every shell understands whatever else its keys do.

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::Column;
use alacritty_terminal::term::TermMode;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb};

use super::rows::{self, Place};
use super::selection::{Spot, Unit};
use super::{BlockId, Screen};

const BACKSPACE: u8 = 0x7f;

/// A blank this wide sets text at the right edge apart from what was typed.
const APART: usize = 2;

impl<L: EventListener> Screen<L> {
    /// The text at the prompt, from its first cell up to but not including its last place. `None`
    /// if there is no prompt, or the shell doesn't say where it ends.
    pub(super) fn input(&self) -> Option<(Place, Place)> {
        if !self.at_prompt || self.is_full_screen() || self.live_filter.is_some() {
            return None;
        }
        let start = self.input_start?;
        let cursor = self.cursor();
        if cursor < start {
            return None;
        }
        let end = self.written_end(cursor);
        if self.is_suggestion(cursor, end) {
            return Some((start, cursor));
        }
        // Spaces at the end look like nothing, but the cursor can be past them.
        Some((start, end.max(cursor)))
    }

    /// Where what is on the cursor's line ends, apart from text at the right edge.
    pub(super) fn written_end(&self, cursor: Place) -> Place {
        // Rows below the cursor's line are menus, not text.
        let grid = self.term.grid();
        let mut last = cursor.0;
        while last + 1 < grid.total_lines() && rows::wraps(grid, last) {
            last += 1;
        }
        let mut end = rows::length(grid, last);
        let starts_here = self.input_start.is_some_and(|start| start.0 == last);
        if starts_here {
            end = end.min(self.before_right_prompt(cursor));
        }
        (last, end)
    }

    /// Where the cursor is, or will be once the shell has caught up.
    pub(super) fn cursor_place(&self) -> Place {
        let head = self.selection.filter(|_| self.cursor_at_head);
        head.map_or_else(|| self.cursor(), |selection| selection.head.place())
    }

    pub(super) fn cursor(&self) -> Place {
        let grid = self.term.grid();
        let point = grid.cursor.point;
        // Past the last column it waits to wrap, and counts as after the character there.
        let column = point.column.0 + usize::from(grid.cursor.input_needs_wrap);
        (grid.history_size() + point.line.0 as usize, column)
    }

    /// Where the text after the cursor ends, if the shell shows something at the right edge.
    fn before_right_prompt(&self, cursor: Place) -> usize {
        let grid = self.term.grid();
        let (columns, end) = (grid.columns(), rows::length(grid, cursor.0));
        if end + APART < columns {
            return end;
        }
        let cells = rows::row(grid, cursor.0);
        let mut blank = 0;
        for column in cursor.1..end {
            blank = if cells[Column(column)].c == ' ' {
                blank + 1
            } else if blank >= APART {
                return column - blank;
            } else {
                0
            };
        }
        end
    }

    /// Whether all there is past the cursor is what the shell suggests to add. fish does that, as
    /// does a popular addition to zsh. Moving into it would accept it. The only way to tell is that
    /// it is fainter than what was typed.
    pub(super) fn is_suggestion(&self, cursor: Place, end: Place) -> bool {
        let grid = self.term.grid();
        let faint = |(row, column): Place| {
            let cell = &rows::row(grid, row)[Column(column)];
            cell.flags.contains(Flags::DIM) || is_faint(cell.fg)
        };
        let is_blank = |(row, column): Place| rows::row(grid, row)[Column(column)].c == ' ';
        let after = self.text_at(cursor, end).into_iter();
        let mut after = after
            .map(|(place, _)| place)
            .filter(|it| it.1 < grid.columns());
        let mut after = after.by_ref().filter(|place| !is_blank(*place)).peekable();
        let typed = cursor.1.checked_sub(1).map(|column| (cursor.0, column));
        let typed_is_faint = typed.is_some_and(|place| !is_blank(place) && faint(place));
        after.peek().is_some() && !typed_is_faint && after.all(faint)
    }

    /// The command that has just been entered, for a shell that can't say. Longer ones have the
    /// shell's own prompts between their lines.
    pub(super) fn command_on_screen(&self) -> Option<String> {
        let start = self.input_start.filter(|_| self.at_prompt)?;
        let last = self.cursor().0.checked_sub(1)?;
        let grid = self.term.grid();
        let is_one_line = start.0 <= last && (start.0..last).all(|row| rows::wraps(grid, row));
        let text = is_one_line.then(|| rows::text(grid, start, (last, usize::MAX)))?;
        (!text.trim().is_empty()).then_some(text)
    }

    /// Each character between two places, and where it is.
    pub(super) fn text_at(&self, start: Place, end: Place) -> Vec<(Place, char)> {
        let grid = self.term.grid();
        let mut text = Vec::new();
        for index in start.0..=end.0 {
            let continues = rows::wraps(grid, index);
            let first = if index == start.0 { start.1 } else { 0 };
            let last = if index == end.0 {
                end.1.min(grid.columns())
            } else if continues {
                grid.columns()
            } else {
                rows::length(grid, index)
            };
            let cells = rows::row(grid, index);
            for column in first..last {
                let cell = &cells[Column(column)];
                let spacers = Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER;
                if !cell.flags.intersects(spacers) {
                    text.push(((index, column), cell.c));
                }
            }
            if index < end.0 && !continues {
                text.push(((index, last), '\n'));
            }
        }
        text
    }

    /// The arrow keys that take the cursor somewhere in the text.
    pub(super) fn arrows(&self, to: Place) -> Vec<u8> {
        let from = self.cursor_place();
        let (count, direction) = if to < from {
            (self.text_at(to, from).len(), b'D')
        } else {
            (self.text_at(from, to).len(), b'C')
        };
        let application = self.term.mode().contains(TermMode::APP_CURSOR);
        let introducer = if application { b'O' } else { b'[' };
        [0x1b, introducer, direction].repeat(count)
    }

    /// What to send to put the cursor at a spot, if that is on a row with text typed at the prompt.
    pub fn move_cursor(&self, spot: Spot) -> Option<Vec<u8>> {
        let (start, end) = self.input()?;
        if spot.block != self.live_id || !(start.0..=end.0).contains(&spot.row) {
            return None;
        }
        let place = spot.place();
        let row_end = if spot.row == end.0 {
            end.1
        } else {
            self.row_end(spot.row)
        };
        let place = (place.0, place.1.min(row_end)).clamp(start, end);
        Some(self.arrows(place))
    }

    fn row_end(&self, row: usize) -> usize {
        let grid = self.term.grid();
        if rows::wraps(grid, row) {
            grid.columns()
        } else {
            rows::length(grid, row)
        }
    }

    /// The text at the prompt, or `None` if there is no telling.
    pub fn typed(&self) -> Option<String> {
        let (start, end) = self.input()?;
        Some(rows::text(self.term.grid(), start, end))
    }

    /// Whether the text at the prompt is a single line, however many rows that takes, with nothing
    /// below it. Up and Down have other uses in longer text and in menus.
    pub fn is_one_line(&self) -> bool {
        let grid = self.term.grid();
        self.input().is_some_and(|(start, end)| {
            let wraps = (start.0..end.0).all(|row| rows::wraps(grid, row));
            wraps && rows::used(grid) <= end.0 + 1
        })
    }

    /// What to send to put the cursor at the end of the text at the prompt.
    pub fn move_to_end(&self) -> Option<Vec<u8>> {
        Some(self.arrows(self.input()?.1))
    }

    /// The part of the text that is selected.
    pub(super) fn selected_input(&self) -> Option<(Place, Place)> {
        let (start, end) = self.input()?;
        let (from, to) = self.selected()?.within(self.live_id)?;
        let (from, to) = (from.max(start), to.min(end));
        (from < to).then_some((from, to))
    }

    /// Whether any text at the prompt is selected.
    pub fn has_selected_input(&self) -> bool {
        self.selected_input().is_some()
    }

    /// What to send to remove the selected text, if it is text at the prompt. That lets go of it.
    pub fn erase_selected(&mut self) -> Option<Vec<u8>> {
        let (from, to) = self.selected_input()?;
        let mut keys = self.arrows(to);
        let length = keys.len() + self.text_at(from, to).len();
        keys.resize(length, BACKSPACE);
        self.selection = None;
        Some(keys)
    }

    /// What to send to put the cursor at one end of the selected text, letting go of it.
    pub fn collapse_selected(&mut self, to_end: bool) -> Option<Vec<u8>> {
        let (from, to) = self.selected_input()?;
        let keys = self.arrows(if to_end { to } else { from });
        self.selection = None;
        Some(keys)
    }

    /// Selects all the text at the prompt, returning whether there is any.
    pub fn select_input(&mut self) -> bool {
        let Some((start, end)) = self.input().filter(|(start, end)| start < end) else {
            return false;
        };
        let block = self.live_id;
        self.select(Unit::Character, gap(block, start));
        self.extend_selection(gap(block, end));
        true
    }

    /// Whether a spot is on text typed at the prompt.
    pub fn is_input(&self, spot: Spot) -> bool {
        let place = (spot.row, spot.column);
        spot.block == self.live_id
            && self
                .input()
                .is_some_and(|(start, end)| (start..end).contains(&place))
    }
}

/// Whether a color is one that things are written in to be out of the way: a gray that isn't bright.
fn is_faint(color: Color) -> bool {
    match color {
        Color::Named(name) => matches!(name, NamedColor::BrightBlack | NamedColor::DimForeground),
        Color::Indexed(index) => index == 8 || (235..=248).contains(&index),
        Color::Spec(Rgb { r, g, b }) => {
            let (most, least) = (r.max(g).max(b), r.min(g).min(b));
            most <= 0xb4 && most - least <= 0x44
        }
    }
}

/// The spot between a cell and the one before it.
pub(super) fn gap(block: BlockId, (row, column): Place) -> Spot {
    Spot {
        block,
        row,
        column: column.saturating_sub(1),
        right_half: column > 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions_are_known_by_their_color() {
        let color = |hex: u32| {
            let [_, r, g, b] = hex.to_be_bytes();
            Color::Spec(Rgb { r, g, b })
        };
        // What fish, zsh-autosuggestions and some popular themes use.
        for faint in [
            Color::Named(NamedColor::BrightBlack),
            Color::Indexed(8),
            Color::Indexed(244),
            color(0x555555),
            color(0x6c7086),
            color(0x6272a4),
            color(0x7c6f64),
        ] {
            assert!(is_faint(faint), "{faint:?}");
        }
        for plain in [
            Color::Named(NamedColor::Foreground),
            Color::Named(NamedColor::Cyan),
            Color::Indexed(2),
            color(0xf8f8f2),
            color(0x00afff),
            color(0xff5555),
        ] {
            assert!(!is_faint(plain), "{plain:?}");
        }
    }
}
