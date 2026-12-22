//! Reading a grid by row, counting from the first line of its history.

use alacritty_terminal::grid::{Dimensions, Grid, GridCell, Row};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::SEMANTIC_ESCAPE_CHARS;
use alacritty_terminal::term::cell::{Cell, Flags};

const TAB_WIDTH: usize = 8;

/// A cell, or the gap before one, by row and column.
pub type Place = (usize, usize);

/// The column a tab moves to.
pub(super) fn after_tab(column: usize) -> usize {
    (column / TAB_WIDTH + 1) * TAB_WIDTH
}

pub fn line(grid: &Grid<Cell>, row: usize) -> Line {
    Line(row as i32 - grid.history_size() as i32)
}

pub fn row(grid: &Grid<Cell>, row: usize) -> &Row<Cell> {
    &grid[line(grid, row)]
}

/// How many rows there are up to the last one with anything in it.
pub fn used(grid: &Grid<Cell>) -> usize {
    (0..grid.total_lines())
        .rev()
        .find(|&index| !row(grid, index).is_clear())
        .map_or(0, |index| index + 1)
}

/// How many columns of a row are in use, up to the last one with anything in it.
pub fn length(grid: &Grid<Cell>, index: usize) -> usize {
    let cells = row(grid, index);
    let last = (0..grid.columns()).rfind(|&column| !cells[Column(column)].is_empty());
    last.map_or(0, |column| column + 1)
}

/// Whether a row's text continues on the next.
pub fn wraps(grid: &Grid<Cell>, index: usize) -> bool {
    row(grid, index)[grid.last_column()]
        .flags
        .contains(Flags::WRAPLINE)
}

/// How many lines, as the program wrote them, end before a row. Unlike the row, this survives
/// re-wrapping.
pub fn lines_before(grid: &Grid<Cell>, index: usize) -> usize {
    let index = index.min(grid.total_lines());
    (0..index).filter(|&row| !wraps(grid, row)).count()
}

/// The first row with `count` lines before it.
pub fn row_after_lines(grid: &Grid<Cell>, count: usize) -> usize {
    let mut remaining = count;
    let mut index = 0;
    while remaining > 0 && index < grid.total_lines() {
        if !wraps(grid, index) {
            remaining -= 1;
        }
        index += 1;
    }
    index
}

/// The text from one place up to another, as it was before wrapping.
pub fn text(grid: &Grid<Cell>, from: Place, to: Place) -> String {
    let mut text = String::new();
    let last = to.0.min(grid.total_lines().saturating_sub(1));
    for index in from.0..=last {
        let start = if index == from.0 { from.1 } else { 0 };
        let end = if index == to.0 { to.1 } else { usize::MAX }.min(grid.columns());
        let line_start = text.len();
        let mut tab_until = 0;

        let cells = row(grid, index);
        for column in start..end {
            let cell = &cells[Column(column)];
            if cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                || (column < tab_until && cell.c == ' ')
            {
                continue;
            }
            // A tab is stored once, followed by the blanks it moved over.
            if cell.c == '\t' {
                tab_until = after_tab(column);
            }
            text.push(cell.c);
            text.extend(cell.zerowidth().into_iter().flatten());
        }

        if !wraps(grid, index) {
            let kept = text[line_start..].trim_end_matches(' ').len();
            // Blanks chosen in the middle of a row are kept.
            if end == grid.columns() {
                text.truncate(line_start + kept);
            }
            if index < last {
                text.push('\n');
            }
        }
    }
    text
}

fn separates_words(cell: &Cell) -> bool {
    SEMANTIC_ESCAPE_CHARS.contains(cell.c)
}

/// The word at a cell, following it across wrapped rows. A separator is a word by itself.
pub fn word(grid: &Grid<Cell>, at: Place, rows: usize) -> (Place, Place) {
    let cell = |(row_index, column): Place| &row(grid, row_index)[Column(column)];
    let last_column = grid.columns() - 1;
    let after = |(row, column): Place| (row, column + 1);
    if separates_words(cell(at)) {
        return (at, after(at));
    }

    let mut start = at;
    loop {
        let previous = match start {
            (_, column @ 1..) => (start.0, column - 1),
            (row @ 1.., 0) if wraps(grid, row - 1) => (row - 1, last_column),
            _ => break,
        };
        if separates_words(cell(previous)) {
            break;
        }
        start = previous;
    }
    let mut end = at;
    loop {
        let next = if end.1 < last_column {
            (end.0, end.1 + 1)
        } else if end.0 + 1 < rows && wraps(grid, end.0) {
            (end.0 + 1, 0)
        } else {
            break;
        };
        if separates_words(cell(next)) {
            break;
        }
        end = next;
    }
    (start, after(end))
}

/// The whole line a row belongs to, however many rows it wraps over.
pub fn whole_line(grid: &Grid<Cell>, at: usize, rows: usize) -> (Place, Place) {
    let mut first = at;
    while first > 0 && wraps(grid, first - 1) {
        first -= 1;
    }
    let mut last = at;
    while last + 1 < rows && wraps(grid, last) {
        last += 1;
    }
    ((first, 0), (last, grid.columns()))
}
