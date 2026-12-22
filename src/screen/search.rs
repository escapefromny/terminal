//! Looking for text in a grid, by lines as the program wrote them rather than as they wrapped.

use std::ops::Range;

use alacritty_terminal::grid::{Dimensions, Grid};
use alacritty_terminal::index::Column;
use alacritty_terminal::term::cell::{Cell, Flags};
use regex::{Regex, RegexBuilder};

use super::rows::{self, Place};

/// What to look for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    pub text: String,
    pub is_regex: bool,
    pub match_case: bool,
}

impl Query {
    /// `None` if there is nothing to look for, or if it isn't a valid expression.
    pub fn compile(&self) -> Option<Regex> {
        if self.text.is_empty() {
            return None;
        }
        let pattern = if self.is_regex {
            self.text.clone()
        } else {
            regex::escape(&self.text)
        };
        RegexBuilder::new(&pattern)
            .case_insensitive(!self.match_case)
            .build()
            .ok()
    }

    pub fn is_invalid(&self) -> bool {
        !self.text.is_empty() && self.compile().is_none()
    }
}

/// Text that was found, from its first cell up to but not including its last place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Match {
    pub start: Place,
    pub end: Place,
}

impl Match {
    /// Which columns of a row it covers.
    pub fn columns(&self, row: usize, columns: usize) -> Range<usize> {
        if row < self.start.0 || row > self.end.0 {
            return 0..0;
        }
        let from = if row == self.start.0 { self.start.1 } else { 0 };
        let to = if row == self.end.0 {
            self.end.1
        } else {
            columns
        };
        from..to.min(columns)
    }
}

/// A line of text and where each of its characters came from.
#[derive(Default)]
pub(super) struct Line {
    pub rows: Range<usize>,
    text: String,
    /// The first byte of each character, its cell, and how many cells it takes.
    characters: Vec<(usize, Place, usize)>,
}

impl Line {
    pub fn is_match(&self, regex: &Regex) -> bool {
        regex.is_match(&self.text)
    }

    pub fn matches(&self, regex: &Regex) -> impl Iterator<Item = Match> {
        regex
            .find_iter(&self.text)
            // An expression can match nothing at all, everywhere.
            .filter(|found| !found.is_empty())
            .map(|found| self.place(found.range()))
    }

    /// Finds text that ends the line, or is followed by a wide space.
    pub fn find_before_blank(&self, wanted: &str) -> Option<Match> {
        let mut found = self
            .text
            .match_indices(wanted)
            .filter(|it| !it.1.is_empty());
        let (start, _) = found.find(|(start, _)| {
            let rest = &self.text[start + wanted.len()..];
            rest.is_empty() || rest.starts_with("  ")
        })?;
        Some(self.place(start..start + wanted.len()))
    }

    /// Where some of the text came from, given its bytes. There must be some.
    fn place(&self, bytes: Range<usize>) -> Match {
        let character = |byte: usize| {
            let after = self.characters.partition_point(|it| it.0 <= byte);
            self.characters[after - 1]
        };
        let (_, start, _) = character(bytes.start);
        let (_, (row, column), width) = character(bytes.end - 1);
        Match {
            start,
            end: (row, column + width),
        }
    }

    fn read(&mut self, grid: &Grid<Cell>, first: usize, end: usize) {
        self.text.clear();
        self.characters.clear();
        let mut index = first;
        loop {
            self.read_row(grid, index);
            index += 1;
            if index >= end || !rows::wraps(grid, index - 1) {
                break;
            }
        }
        self.rows = first..index;
        let kept = self.text.trim_end_matches(' ').len();
        self.text.truncate(kept);
        self.characters.retain(|character| character.0 < kept);
    }

    fn read_row(&mut self, grid: &Grid<Cell>, index: usize) {
        let cells = rows::row(grid, index);
        let mut tab_until = 0;
        for column in 0..grid.columns() {
            let cell = &cells[Column(column)];
            if cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                || (column < tab_until && cell.c == ' ')
            {
                continue;
            }
            if cell.c == '\t' {
                tab_until = rows::after_tab(column);
            }
            let width = if cell.flags.contains(Flags::WIDE_CHAR) {
                2
            } else {
                1
            };
            self.characters
                .push((self.text.len(), (index, column), width));
            self.text.push(cell.c);
            self.text.extend(cell.zerowidth().into_iter().flatten());
        }
    }
}

/// Visits each line in some rows, which must begin at the start of one.
pub(super) fn each_line(grid: &Grid<Cell>, rows: Range<usize>, mut visit: impl FnMut(&Line)) {
    let mut line = Line::default();
    let mut next = rows.start;
    while next < rows.end {
        line.read(grid, next, rows.end);
        next = line.rows.end;
        visit(&line);
    }
}
