//! Showing only some lines of a finished block's output.

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Grid;
use alacritty_terminal::term::cell::Cell;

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
    /// The rows to show, or `None` for all of them, as while the query is empty or invalid.
    shown: Option<Vec<usize>>,
    matches: Vec<Match>,
    /// How many lines it chose, not counting those around them.
    chosen: usize,
}

impl Filtered {
    pub(super) fn new(
        filter: Filter,
        grid: &Grid<Cell>,
        output_row: usize,
        block_rows: usize,
    ) -> Self {
        let mut filtered = Self {
            filter,
            shown: None,
            matches: Vec::new(),
            chosen: 0,
        };
        filtered.apply(grid, output_row, block_rows);
        filtered
    }

    /// Works out what to show, again if the block has been re-wrapped.
    pub(super) fn apply(&mut self, grid: &Grid<Cell>, output_row: usize, block_rows: usize) {
        self.matches.clear();
        self.chosen = 0;
        self.shown = None;
        let Some(regex) = self.filter.query.compile() else {
            return;
        };
        let output_row = output_row.min(block_rows);
        let mut lines = Vec::new();
        search::each_line(grid, output_row..block_rows, |line| {
            if !self.filter.invert {
                self.matches.extend(line.matches(&regex));
            }
            lines.push((
                line.rows.clone(),
                line.is_match(&regex) != self.filter.invert,
            ));
        });

        self.chosen = lines.iter().filter(|line| line.1).count();
        // The command always shows.
        let mut shown: Vec<usize> = (0..output_row).collect();
        let context = self.filter.context;
        let mut next = 0;
        for (index, _) in lines.iter().enumerate().filter(|(_, line)| line.1) {
            let end = (index + context + 1).min(lines.len());
            for (rows, _) in &lines[index.saturating_sub(context).max(next)..end.max(next)] {
                shown.extend(rows.clone());
            }
            next = next.max(end);
        }
        self.shown = Some(shown);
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
        filtered.shown.as_ref().map(|_| filtered.chosen)
    }

    /// Filters a block, or stops. One in progress can't be filtered.
    pub fn set_filter(&mut self, id: BlockId, filter: Option<Filter>) {
        let top = self.top();
        let index = self.index_of(id);
        // Rows are counted at the current width.
        self.height(index);
        let Some(block) = self.finished.get_mut(index).filter(|it| it.id == id) else {
            return;
        };
        block.filtered =
            filter.map(|it| Filtered::new(it, &block.grid, block.info.output_row, block.rows));
        self.selection = None;
        self.restart_find();
        // What was at the top of the view may be gone, so show the block from its command.
        if top.index == index && top.offset > 0.0 && self.scroll != Scroll::Bottom {
            self.scroll_to(Position { index, offset: 0.0 });
        }
    }
}
