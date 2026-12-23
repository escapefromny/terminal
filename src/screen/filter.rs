//! Showing only some lines of a block's output.

use std::ops::Range;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::{Dimensions, Grid};
use alacritty_terminal::term::cell::Cell;
use regex::Regex;

use super::scroll::{Position, Scroll};
use super::search::{self, Match, Query};
use super::{Block, BlockId, Screen, rows};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    pub query: Query,
    /// Show the lines that don't match instead.
    pub invert: bool,
    /// How many lines to show on either side of each one.
    pub context: usize,
}

/// A filter and what it leaves of a block.
#[derive(Debug)]
pub struct Filtered {
    filter: Filter,
    /// `None` while the query is empty or invalid.
    regex: Option<Regex>,
    /// The output's lines and whether the filter chose them.
    lines: Vec<(Range<usize>, bool)>,
    /// Rows before this one have been looked at and can't change.
    settled: usize,
    matches: Vec<Match>,
    /// The rows to show, or `None` for all of them.
    shown: Option<Vec<usize>>,
    stale: bool,
}

/// The rows of a block, as a filter sees them.
#[derive(Clone, Copy)]
pub(super) struct Rows<'a> {
    pub grid: &'a Grid<Cell>,
    pub output_row: usize,
    pub count: usize,
    /// Where the cursor is, if a program is still using it.
    pub cursor: Option<usize>,
}

impl Filtered {
    pub(super) fn new(filter: Filter, rows: Rows) -> Self {
        let mut filtered = Self {
            regex: filter.query.compile(),
            filter,
            lines: Vec::new(),
            settled: 0,
            matches: Vec::new(),
            shown: None,
            stale: true,
        };
        filtered.update(rows);
        filtered
    }

    pub(super) fn into_filter(self) -> Filter {
        self.filter
    }

    /// Notes that there is new output.
    pub(super) fn is_stale(&mut self) {
        self.stale = true;
    }

    /// Forgets everything, as after rows have moved.
    pub(super) fn restart(&mut self) {
        self.lines.clear();
        self.matches.clear();
        self.settled = 0;
        self.shown = None;
        self.stale = true;
    }

    /// Works out what to show. Only looks at what may have changed since last time: the lines that
    /// are still on the program's screen, and new ones.
    pub(super) fn update(&mut self, rows: Rows) {
        let Some(regex) = self.regex.as_ref().filter(|_| self.stale) else {
            return;
        };
        self.stale = false;
        let output_row = rows.output_row.min(rows.count);
        let from = self.settled.max(output_row);
        let kept = self.lines.partition_point(|(line, _)| line.start < from);
        self.lines.truncate(kept);
        let kept = self.matches.partition_point(|found| found.start.0 < from);
        self.matches.truncate(kept);
        search::each_line(rows.grid, from..rows.count, |line| {
            if !self.filter.invert {
                self.matches.extend(line.matches(regex));
            }
            let chosen = line.is_match(regex) != self.filter.invert;
            self.lines.push((line.rows.clone(), chosen));
        });
        // Programs can only write below the history. A line can be partly in it.
        let history = rows.grid.history_size();
        let changing = self.lines.partition_point(|(line, _)| line.end <= history);
        self.settled = self
            .lines
            .get(changing)
            .map_or(rows.count, |(line, _)| line.start);

        // The command always shows.
        let mut shown: Vec<usize> = (0..output_row).collect();
        let context = self.filter.context;
        let mut next = 0;
        for (index, (line, chosen)) in self.lines.iter().enumerate() {
            // So does the line a program is writing, which may be a question.
            let current = rows.cursor.is_some_and(|row| line.contains(&row));
            let around = match (chosen, current) {
                (true, _) => context,
                (false, true) => 0,
                (false, false) => continue,
            };
            let end = (index + around + 1).min(self.lines.len());
            for (rows, _) in &self.lines[index.saturating_sub(around).max(next)..end.max(next)] {
                shown.extend(rows.clone());
            }
            next = next.max(end);
        }
        self.shown = Some(shown);
    }

    /// How many lines it chose, not counting those around them.
    fn chosen(&self) -> usize {
        self.lines.iter().filter(|line| line.1).count()
    }
}

impl Block<'_> {
    fn shown(&self) -> Option<&[usize]> {
        self.filtered?.shown.as_deref()
    }

    /// Where the filter found what it was looking for.
    pub fn filter_matches(&self) -> &[Match] {
        self.filtered.map_or(&[], |it| &it.matches)
    }

    /// How many rows are left to show.
    pub fn shown_rows(&self) -> usize {
        self.shown().map_or(self.rows, <[usize]>::len)
    }

    /// The row in the grid of a row as shown.
    pub fn row_at(&self, shown: usize) -> usize {
        match self.shown() {
            Some(rows) => rows.get(shown).or(rows.last()).copied().unwrap_or(0),
            None => shown,
        }
    }

    /// Where a row in the grid is shown, or would be if it weren't hidden.
    pub fn shown_at(&self, row: usize) -> usize {
        self.shown()
            .map_or(row, |rows| rows.partition_point(|&it| it < row))
    }

    pub fn is_shown(&self, row: usize) -> bool {
        self.shown()
            .is_none_or(|rows| rows.binary_search(&row).is_ok())
    }

    /// The text between two places, without hidden rows.
    pub fn text_between(&self, from: rows::Place, to: rows::Place) -> String {
        let Some(shown) = self.shown() else {
            return rows::text(self.grid, from, to);
        };
        let first = shown.partition_point(|&row| row < from.0);
        let last = shown.partition_point(|&row| row <= to.0);
        let runs = shown[first..last].chunk_by(|a, b| a + 1 == *b);
        let runs = runs.map(|run| {
            let (start, end) = (run[0], run[run.len() - 1]);
            let from = if start == from.0 { from } else { (start, 0) };
            let to = if end == to.0 { to } else { (end, usize::MAX) };
            rows::text(self.grid, from, to)
        });
        runs.collect::<Vec<_>>().join("\n")
    }
}

impl<L: EventListener> Screen<L> {
    /// The filter on a block, if it has one.
    pub fn filter(&self, id: BlockId) -> Option<&Filter> {
        Some(&self.block_by_id(id)?.filtered?.filter)
    }

    /// How many lines a block's filter chose, or `None` while it isn't looking for anything.
    pub fn filter_count(&self, id: BlockId) -> Option<usize> {
        let filtered = self.block_by_id(id)?.filtered?;
        filtered.shown.as_ref().map(|_| filtered.chosen())
    }

    /// Whether a block can be filtered: a finished one, or a command that is running. A prompt or
    /// a full-screen program can't.
    pub fn can_filter(&self, id: BlockId) -> bool {
        if self.is_live(id) {
            return !self.is_full_screen() && (self.running || self.live_filter.is_some());
        }
        self.block_by_id(id).is_some_and(|block| !block.info.note)
    }

    /// Filters a block, or stops.
    pub fn set_filter(&mut self, id: BlockId, filter: Option<Filter>) {
        if filter.is_some() && !self.can_filter(id) {
            return;
        }
        let top = self.top();
        let index = self.index_of(id);
        // Rows are counted at the current width.
        self.height(index);
        if self.is_live(id) {
            self.live_filter = filter.map(|it| Filtered::new(it, self.live_filter_rows()));
        } else if let Some(block) = self.finished.get_mut(index).filter(|it| it.id == id) {
            block.filtered = filter.map(|it| Filtered::new(it, block.filter_rows()));
        } else {
            return;
        }
        self.selection = None;
        self.restart_find();
        // What was at the top of the view may be gone, so show the block from its command.
        if top.index == index && top.offset > 0.0 && self.scroll != Scroll::Bottom {
            self.scroll_to(Position { index, offset: 0.0 });
        }
    }

    fn live_filter_rows(&self) -> Rows<'_> {
        let grid = self.term.grid();
        Rows {
            grid,
            output_row: self.live.output_row,
            count: self.live_rows(),
            cursor: Some(grid.history_size() + grid.cursor.point.line.0 as usize),
        }
    }

    /// Brings the filter on a running command up to date with what it has printed since.
    pub(crate) fn update_filter(&mut self) {
        if self.is_full_screen() {
            return;
        }
        if let Some(mut filtered) = self.live_filter.take() {
            filtered.update(self.live_filter_rows());
            self.live_filter = Some(filtered);
        }
    }

    /// Filters a running command again from the start, because its rows have moved.
    pub(super) fn restart_filter(&mut self) {
        if let Some(filtered) = &mut self.live_filter {
            filtered.restart();
            self.update_filter();
        }
    }
}
