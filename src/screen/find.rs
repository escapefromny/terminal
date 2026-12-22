//! Finding text in one block or all of them, and stepping through what was found.

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use regex::Regex;

use super::rows::Place;
use super::scroll::Position;
use super::search::{self, Match, Query};
use super::{BlockId, Screen};

/// Enough to be useful. An expression that matches every character would find millions.
pub const MAX_MATCHES: usize = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Down,
    Up,
}

/// How far through the matches the current one is, counting from one. Zero if there is none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub current: usize,
    pub total: usize,
}

pub(super) struct Find {
    scope: Option<BlockId>,
    regex: Option<Regex>,
    matches: Vec<(BlockId, Match)>,
    current: Option<(BlockId, Place)>,
    /// Blocks before this one have been searched and can't change.
    settled: BlockId,
    columns: usize,
    /// Whether anything has changed since the last search.
    stale: bool,
}

impl Find {
    fn index(&self) -> Option<usize> {
        let current = self.current?;
        self.matches
            .binary_search_by_key(&current, |(block, found)| (*block, found.start))
            .ok()
    }
}

impl<L: EventListener> Screen<L> {
    /// Looks for text in one block, or in all of them, and shows the first match from the top of
    /// the view on.
    pub fn find(&mut self, query: &Query, scope: Option<BlockId>) {
        self.find = Some(Find {
            scope,
            regex: query.compile(),
            matches: Vec::new(),
            current: None,
            settled: 0,
            columns: 0,
            stale: true,
        });
        self.update_find();

        let top = self.top();
        let position = self.position_after(top, self.pinned_height(top.index));
        let block = self.block(position.index);
        let row = block.spacing().row_at(position.offset, self.row_height);
        let from = (block.id, (block.row_at(row.unwrap_or(0)), 0));
        if let Some(find) = &mut self.find {
            let below = find
                .matches
                .iter()
                .find(|(block, found)| (*block, found.start) >= from);
            find.current = below
                .or(find.matches.last())
                .map(|(block, found)| (*block, found.start));
        }
        self.reveal_current();
    }

    pub fn stop_finding(&mut self) {
        self.find = None;
    }

    pub fn find_progress(&self) -> Progress {
        self.find.as_ref().map_or(Progress::default(), |find| {
            let current = find.index().map_or(0, |index| index + 1);
            Progress {
                current,
                total: find.matches.len(),
            }
        })
    }

    /// Goes to the next match in a direction, continuing from the other end after the last.
    pub fn step_find(&mut self, direction: Direction) {
        self.update_find();
        let Some(find) = self.find.as_mut().filter(|find| !find.matches.is_empty()) else {
            return;
        };
        let count = find.matches.len();
        let next = match (find.index(), direction) {
            (Some(index), Direction::Down) => (index + 1) % count,
            (Some(index), Direction::Up) => (index + count - 1) % count,
            (None, Direction::Down) => 0,
            (None, Direction::Up) => count - 1,
        };
        let (block, found) = find.matches[next];
        find.current = Some((block, found.start));
        self.reveal_current();
    }

    /// What was found in a block, and which of it is current.
    pub fn found_in(&self, id: BlockId) -> impl Iterator<Item = (Match, bool)> {
        let find = self.find.as_ref().filter(|_| !self.is_full_screen());
        let matches = find.map_or(&[][..], |find| {
            let start = find.matches.partition_point(|(block, _)| *block < id);
            let end = find.matches.partition_point(|(block, _)| *block <= id);
            &find.matches[start..end]
        });
        let current = find.and_then(|find| find.current);
        matches
            .iter()
            .map(move |(block, found)| (*found, current == Some((*block, found.start))))
    }

    /// Notes that there may be more to find in the block in progress.
    pub(super) fn find_is_stale(&mut self) {
        if let Some(find) = &mut self.find {
            find.stale = true;
        }
    }

    /// Searches everything again, as after rows have moved.
    pub(super) fn restart_find(&mut self) {
        if let Some(find) = &mut self.find {
            find.settled = 0;
            find.stale = true;
        }
    }

    /// Brings the matches up to date with what has been printed since.
    pub(crate) fn update_find(&mut self) {
        let columns = self.term.columns();
        if self.is_full_screen() {
            return;
        }
        let Some(mut find) = self
            .find
            .take_if(|find| find.stale || find.columns != columns)
        else {
            return;
        };
        if find.columns != columns {
            find.columns = columns;
            find.settled = 0;
        }
        find.stale = false;

        let first = self.block(0).id;
        let settled = find.settled;
        find.matches
            .retain(|(block, _)| (first..settled).contains(block));
        if let Some(regex) = &find.regex {
            for index in self.index_of(settled)..self.count() {
                if find.matches.len() >= MAX_MATCHES {
                    break;
                }
                let id = self.block(index).id;
                if find.scope.is_some_and(|scope| scope != id) {
                    continue;
                }
                // Rows are counted at the current width.
                self.height(index);
                let block = self.block(index);
                search::each_line(block.grid, 0..block.rows, |line| {
                    if block.is_shown(line.rows.start) {
                        let room = MAX_MATCHES - find.matches.len();
                        let found = line.matches(regex).take(room);
                        find.matches.extend(found.map(|found| (id, found)));
                    }
                });
            }
        }
        find.settled = self.live_id;
        self.find = Some(find);
    }

    fn reveal_current(&mut self) {
        let Some((id, (row, _))) = self.find.as_ref().and_then(|find| find.current) else {
            return;
        };
        let index = self.index_of(id);
        let block = self.block(index);
        if block.id != id {
            return;
        }
        let row = block.shown_at(row);
        let offset = block.spacing().top_of(row, self.row_height);
        let wanted = Position { index, offset };
        let top = self.top();
        // Clear of the pinned command and the bar with the query in it.
        let covered = self.pinned_height(index) + 2.0 * self.row_height;
        let highest = self.position_after(top, covered);
        let room = self.room();
        let lowest = self.position_after(top, room - 2.0 * self.row_height);
        let at_start = top == Position::default() && wanted <= lowest;
        if !at_start && !(highest <= wanted && wanted <= lowest) {
            let position = self.position_after(wanted, -room / 3.0);
            self.scroll_to(position);
        }
    }
}
