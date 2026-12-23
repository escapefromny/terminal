//! Everything a session has shown: a block per finished command, then the emulator.
//!
//! The emulator only ever holds the block in progress. When the shell starts a new prompt, the
//! emulator's grid is lifted out whole and becomes a finished block, and it carries on with an
//! empty one, keeping its modes and colors. Without marks from the shell there is only ever the
//! block in progress, which is an ordinary terminal.

use std::collections::VecDeque;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::{Dimensions, Grid};
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::Cell;
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi::CursorStyle;

use crate::history::{self, Entry};
use crate::marks::{Mark, Whereabouts};

mod command;
pub mod dock;
pub mod extend;
pub mod filter;
pub mod find;
mod input;
pub mod pinned;
mod recording;
pub mod rows;
pub mod scroll;
pub mod search;
pub mod selection;
pub mod spacing;
pub mod viewing;

use filter::Filtered;
use find::Find;
use scroll::Scroll;
use selection::Selection;
use spacing::Spacing;
pub use spacing::{BLOCK_PADDING, OUTPUT_GAP};

/// How many rows to keep for one block beyond a screenful.
const HISTORY: usize = 10_000;

/// How far past that it can grow before it is cut back. Cutting renumbers every row, so it happens
/// once in a while rather than for every line.
const SLACK: usize = 2_000;

/// Most rows kept in finished blocks. The oldest blocks go first.
const MAX_FINISHED_ROWS: usize = 20_000;

/// Identifies a block for as long as it exists. Later blocks have higher numbers.
pub type BlockId = u64;

/// What the shell said about a block.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BlockInfo {
    pub command: Option<String>,
    /// The first row after the prompt and command.
    pub output_row: usize,
    pub exit: Option<i32>,
    /// Where the shell was at the prompt.
    pub whereabouts: Whereabouts,
    /// Whether this is a note of ours rather than from the shell.
    pub note: bool,
}

impl BlockInfo {
    /// Interrupting a command, or closing the pipe it writes to, isn't a failure worth flagging.
    pub fn failed(&self) -> bool {
        const INTERRUPTED: i32 = 128 + 2;
        const PIPE_CLOSED: i32 = 128 + 13;
        self.exit
            .is_some_and(|exit| !matches!(exit, 0 | INTERRUPTED | PIPE_CLOSED))
    }
}

struct Finished {
    id: BlockId,
    grid: Grid<Cell>,
    rows: usize,
    info: BlockInfo,
    filtered: Option<Filtered>,
}

impl Finished {
    fn rewrap(&mut self, columns: usize) {
        let before_output = rows::lines_before(&self.grid, self.info.output_row);
        let lines = self.grid.screen_lines();
        self.grid.resize(true, lines, columns);
        self.rows = rows::used(&self.grid);
        self.info.output_row = rows::row_after_lines(&self.grid, before_output);
        if let Some(filtered) = self.filtered.take() {
            self.filtered = Some(Filtered::new(filtered.into_filter(), self.filter_rows()));
        }
    }

    fn filter_rows(&self) -> filter::Rows<'_> {
        filter::Rows {
            grid: &self.grid,
            output_row: self.info.output_row,
            count: self.rows,
            cursor: None,
        }
    }
}

/// A block, finished or not.
#[derive(Clone, Copy)]
pub struct Block<'a> {
    pub id: BlockId,
    pub grid: &'a Grid<Cell>,
    pub rows: usize,
    pub info: &'a BlockInfo,
    /// What a filter has hidden.
    pub filtered: Option<&'a Filtered>,
    /// Whether a program has the whole screen, with rows that aren't the block's own.
    full_screen: bool,
}

impl Block<'_> {
    pub fn spacing(&self) -> Spacing {
        let rows = self.shown_rows();
        let command_rows = if self.full_screen {
            0
        } else {
            self.shown_at(self.info.output_row).min(rows)
        };
        Spacing { rows, command_rows }
    }
}

pub struct Screen<L> {
    pub term: Term<L>,
    finished: VecDeque<Finished>,
    live: BlockInfo,
    live_filter: Option<Filtered>,
    live_id: BlockId,
    /// Whether the shell marks its prompts, and if so whether a command is running.
    marked: bool,
    running: bool,
    /// Whether the shell is waiting for a command.
    at_prompt: bool,
    /// Where what is typed at the prompt begins, if the shell says.
    input_start: Option<rows::Place>,
    /// Commands that have started, for the history to take.
    started: Vec<Entry>,
    /// Whether to keep the prompt at the bottom of the view.
    pins_prompt: bool,
    /// Where the screen was last cleared. Following the output never shows anything above it.
    cleared_at: (BlockId, usize),
    scroll: Scroll,
    selection: Option<Selection>,
    /// Whether the cursor was sent to the end of the selection that moves. The screen can be a
    /// moment behind.
    cursor_at_head: bool,
    selected_block: Option<BlockId>,
    find: Option<Find>,
    full_screen: bool,
    /// The height of the view and of a row, as of the last frame.
    view: f32,
    row_height: f32,
}

fn config(cursor: CursorStyle) -> Config {
    Config {
        scrolling_history: HISTORY + SLACK,
        default_cursor_style: cursor,
        ..Config::default()
    }
}

impl<L: EventListener> Screen<L> {
    pub fn new(size: &impl Dimensions, listener: L) -> Self {
        Self {
            term: Term::new(config(CursorStyle::default()), size, listener),
            finished: VecDeque::new(),
            live: BlockInfo::default(),
            live_filter: None,
            live_id: 0,
            marked: false,
            running: false,
            at_prompt: false,
            input_start: None,
            started: Vec::new(),
            pins_prompt: false,
            cleared_at: (0, 0),
            scroll: Scroll::Bottom,
            selection: None,
            cursor_at_head: false,
            selected_block: None,
            find: None,
            full_screen: false,
            view: 0.0,
            row_height: 1.0,
        }
    }

    /// The cursor to have where a program hasn't asked for another.
    pub fn set_cursor(&mut self, cursor: CursorStyle) {
        self.term.set_options(config(cursor));
    }

    pub fn is_full_screen(&self) -> bool {
        self.term.mode().contains(TermMode::ALT_SCREEN)
    }

    /// How many blocks there are, counting the one in progress.
    pub fn count(&self) -> usize {
        self.finished.len() + 1
    }

    pub fn block(&self, index: usize) -> Block<'_> {
        match self.finished.get(index) {
            Some(block) => Block {
                id: block.id,
                grid: &block.grid,
                rows: block.rows,
                info: &block.info,
                filtered: block.filtered.as_ref(),
                full_screen: false,
            },
            None => Block {
                id: self.live_id,
                grid: self.term.grid(),
                rows: self.live_rows(),
                info: &self.live,
                // A full-screen program has a screen of its own.
                filtered: self.live_filter.as_ref().filter(|_| !self.is_full_screen()),
                full_screen: self.is_full_screen(),
            },
        }
    }

    /// The index of a block, or of the one after it if it is gone.
    fn index_of(&self, id: BlockId) -> usize {
        self.finished.partition_point(|block| block.id < id)
    }

    pub fn block_by_id(&self, id: BlockId) -> Option<Block<'_>> {
        Some(self.block(self.index_of(id))).filter(|block| block.id == id)
    }

    fn live_rows(&self) -> usize {
        let grid = self.term.grid();
        if self.is_full_screen() {
            return grid.total_lines();
        }
        let cursor = grid.history_size() + grid.cursor.point.line.0 as usize;
        rows::used(grid).max(cursor + 1)
    }

    /// Acts on something the program sent, once the emulator has processed it.
    pub fn mark(&mut self, mark: Mark) {
        if self.is_full_screen() {
            return;
        }
        match mark {
            Mark::PromptStart(whereabouts) => {
                self.marked = true;
                self.finish_block();
                self.at_prompt = true;
                self.input_start = None;
                self.live.whereabouts = whereabouts;
            }
            Mark::Note => {
                self.finish_block();
                self.live.note = true;
            }
            Mark::PromptEnd => {
                let grid = self.term.grid();
                let point = grid.cursor.point;
                let row = grid.history_size() + point.line.0 as usize;
                self.input_start = Some((row, point.column.0));
            }
            Mark::CommandStart { command } => {
                if let Some(command) = &command {
                    self.started.push(Entry {
                        command: command.clone(),
                        time: Some(history::now()),
                        folder: self.live.whereabouts.folder.clone(),
                    });
                }
                let grid = self.term.grid();
                self.live.command = command;
                self.live.output_row = grid.history_size() + grid.cursor.point.line.0 as usize;
                self.running = true;
                self.at_prompt = false;
            }
            Mark::CommandEnd { exit } => {
                if self.running {
                    self.live.exit = exit;
                    self.running = false;
                }
            }
            Mark::ScreenCleared => {
                // At a prompt, all that was pushed out of view is the prompt being redrawn.
                if self.marked && !self.running {
                    self.term.grid_mut().clear_history();
                    self.input_start = None;
                }
                self.cleared(self.term.grid().history_size());
            }
            Mark::HistoryCleared => {
                self.finished.clear();
                self.live.output_row = 0;
                self.input_start = None;
                self.cleared(0);
            }
        }
    }

    pub fn take_started(&mut self) -> Vec<Entry> {
        std::mem::take(&mut self.started)
    }

    /// The command that is running, if the shell says there is one.
    pub fn running_command(&self) -> Option<&str> {
        let command = self.live.command.as_deref();
        self.running.then(|| command.unwrap_or("A command"))
    }

    /// Forgets every finished block. What is in progress stays.
    pub fn clear_blocks(&mut self) {
        self.finished.clear();
        self.cleared(0);
        self.find_is_stale();
    }

    fn cleared(&mut self, row: usize) {
        self.restart_filter();
        self.cleared_at = (self.live_id, row);
        self.scroll = Scroll::Bottom;
        self.selection = None;
        self.selected_block = None;
    }

    /// Notices what output did that affects more than the emulator.
    pub fn output_written(&mut self) {
        let full_screen = self.is_full_screen();
        let renumbered = !full_screen && self.term.grid().history_size() >= HISTORY + SLACK;
        if renumbered {
            let grid = self.term.grid_mut();
            grid.update_history(HISTORY);
            grid.update_history(HISTORY + SLACK);
            self.live.output_row = 0;
            if self.cleared_at.0 == self.live_id {
                self.cleared_at.1 = self.cleared_at.1.saturating_sub(SLACK);
            }
            self.restart_filter();
        }
        if let Some(filtered) = &mut self.live_filter {
            filtered.is_stale();
        }
        let touched = self
            .selected()
            .is_some_and(|selected| selected.touches(self.live_id));
        if full_screen != self.full_screen || (renumbered && touched) {
            self.selection = None;
        }
        self.full_screen = full_screen;
        self.find_is_stale();
    }

    /// Turns the block in progress into a finished one and starts another.
    fn finish_block(&mut self) {
        let rows = rows::used(self.term.grid());
        let info = std::mem::take(&mut self.live);
        let filtered = self.live_filter.take();
        self.running = false;

        let (lines, columns) = (self.term.screen_lines(), self.term.columns());
        let mut next = Grid::new(lines, columns, HISTORY + SLACK);
        next.cursor = self.term.grid().cursor.clone();
        next.cursor.point = Point::new(Line(0), Column(0));
        next.cursor.input_needs_wrap = false;
        let mut grid = std::mem::replace(self.term.grid_mut(), next);
        if rows == 0 {
            // Nothing was shown, as before the first prompt.
            if self.cleared_at.0 == self.live_id {
                self.cleared_at.1 = 0;
            }
            return;
        }

        // Drop the unused rows below the text.
        let kept = rows.saturating_sub(grid.history_size()).max(1);
        grid.cursor.point = Point::new(Line(kept as i32 - 1), Column(0));
        grid.resize(false, kept, columns);
        grid.truncate();

        let id = self.live_id;
        let mut block = Finished {
            id,
            grid,
            rows,
            info,
            filtered: None,
        };
        block.filtered = filtered.map(|it| Filtered::new(it.into_filter(), block.filter_rows()));
        self.finished.push_back(block);
        self.live_id += 1;
        if self.cleared_at.0 == id && self.cleared_at.1 >= rows {
            self.cleared_at = (self.live_id, 0);
        }

        let mut total: usize = self.finished.iter().map(|block| block.rows).sum();
        while total > MAX_FINISHED_ROWS && self.finished.len() > 1 {
            total -= self.finished.pop_front().map_or(0, |block| block.rows);
        }
    }

    /// Finished blocks are re-wrapped only when they are next looked at.
    pub fn resize(&mut self, size: impl Dimensions) {
        let rewraps = size.columns() != self.term.columns();
        let before_output = rows::lines_before(self.term.grid(), self.live.output_row);
        self.term.resize(size);
        if rewraps {
            self.selection = None;
            self.live.output_row = rows::row_after_lines(self.term.grid(), before_output);
            // The shell draws its prompt again, and says so then.
            self.input_start = None;
        }
        self.restart_filter();
    }
}

#[cfg(test)]
#[path = "screen/tests.rs"]
mod tests;
