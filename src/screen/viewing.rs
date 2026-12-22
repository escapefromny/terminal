//! Scrolling through blocks and picking whole ones.

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;

use super::scroll::{self, Position, Scroll};
use super::{Block, BlockId, Screen};

/// Which way to step from the selected block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Older,
    Newer,
}

impl<L: EventListener> Screen<L> {
    /// Call with the current sizes before anything that depends on what is in view.
    pub fn set_view(&mut self, view: f32, row_height: f32) {
        self.view = view;
        self.row_height = row_height.max(1.0);
    }

    /// The height of a block, re-wrapping it first if the width has changed since it was seen.
    pub fn height(&mut self, index: usize) -> f32 {
        let columns = self.term.columns();
        if let Some(block) = self.finished.get_mut(index)
            && block.grid.columns() != columns
        {
            block.rewrap(columns);
        }
        self.block(index).spacing().height(self.row_height)
    }

    pub(super) fn lowest(&mut self) -> Position {
        let (id, row) = self.cleared_at;
        let index = self.index_of(id);
        let stacks = index < self.stacked();
        let offset = if row > 0 && stacks && self.block(index).id == id {
            let block = self.block(index);
            let row = block.shown_at(row);
            block.spacing().top_of(row, self.row_height)
        } else {
            0.0
        };
        let floor = Position { index, offset };
        let room = self.room();
        scroll::bottom(self.stacked(), room, floor, &mut |index| self.height(index))
    }

    /// What is at the top of the view.
    pub fn top(&mut self) -> Position {
        let lowest = self.lowest();
        let Scroll::At { block, offset } = self.scroll else {
            return lowest;
        };
        let index = self.index_of(block);
        let exists = self.block(index).id == block;
        let wanted = if !exists {
            Position { index, offset: 0.0 }
        } else if offset < self.height(index) {
            Position { index, offset }
        } else {
            // It ends where the next one starts.
            Position {
                index: index + 1,
                offset: 0.0,
            }
        };
        if wanted < lowest {
            wanted
        } else {
            self.scroll = Scroll::Bottom;
            lowest
        }
    }

    pub(super) fn scroll_to(&mut self, position: Position) {
        self.scroll = Scroll::At {
            block: self.block(position.index).id,
            offset: position.offset,
        };
        // Settles back to following the output if that is where this leads.
        self.top();
    }

    pub(super) fn position_after(&mut self, position: Position, distance: f32) -> Position {
        scroll::moved(position, distance, self.stacked(), &mut |index| {
            self.height(index)
        })
    }

    /// Scrolls down, or up if `distance` is negative.
    pub fn scroll_by(&mut self, distance: f32) {
        let top = self.top();
        let position = self.position_after(top, distance);
        self.scroll_to(position);
    }

    pub fn scroll_page(&mut self, pages: f32) {
        // Keep a couple of rows from the last page for context, in the clear below a pinned command.
        let index = self.top().index;
        let covered = self.pinned_height(index);
        let page = (self.room() - covered - 2.0 * self.row_height).max(self.row_height);
        self.scroll_by(pages * page);
    }

    pub fn scroll_to_top(&mut self) {
        self.scroll_to(Position::default());
    }

    pub fn scroll_to_bottom(&mut self) {
        self.scroll = Scroll::Bottom;
    }

    pub fn selected_block(&self) -> Option<Block<'_>> {
        self.block_by_id(self.selected_block?)
    }

    pub fn is_live(&self, id: BlockId) -> bool {
        id == self.live_id
    }

    /// Selects a block, or lets go of any if this one is still in progress.
    pub fn select_block(&mut self, id: BlockId) {
        self.selected_block = (id != self.live_id).then_some(id);
        self.selection = None;
    }

    /// Selects a finished block, or nothing if it is already selected or still in progress.
    pub fn toggle_block(&mut self, id: BlockId) {
        let selectable = id != self.live_id && self.selected_block != Some(id);
        self.selected_block = selectable.then_some(id);
        self.selection = None;
    }

    /// Clears any selection, returning whether there was one.
    pub fn deselect(&mut self) -> bool {
        let text = self.selection.take().is_some();
        self.selected_block.take().is_some() || text
    }

    /// Selects the block next to the selected one and brings it into view. Without one, starts
    /// from the newest; stepping past the newest returns to the prompt.
    pub fn step_block(&mut self, step: Step) {
        let count = self.finished.len();
        let current = self.selected_block().map(|block| self.index_of(block.id));
        let next = match (step, current) {
            (Step::Older, None) => count.checked_sub(1),
            (Step::Older, Some(index)) => Some(index.saturating_sub(1)),
            (Step::Newer, None) => None,
            (Step::Newer, Some(index)) => Some(index + 1).filter(|&index| index < count),
        };
        self.selection = None;
        self.selected_block = next.map(|index| self.block(index).id);
        match next {
            Some(index) => self.reveal(index),
            None => self.scroll_to_bottom(),
        }
    }

    fn reveal(&mut self, index: usize) {
        let start = Position { index, offset: 0.0 };
        let height = self.height(index);
        let (top, room) = (self.top(), self.room());
        if start < top || height > room {
            self.scroll_to(start);
            return;
        }
        let end = Position {
            index,
            offset: height,
        };
        let lowest_showing_it = self.position_after(end, -room);
        if top < lowest_showing_it {
            self.scroll_to(lowest_showing_it);
        }
    }
}

impl Block<'_> {
    /// What the command printed, less anything filtered out.
    pub fn output(&self) -> String {
        if self.info.output_row >= self.rows {
            return String::new();
        }
        let end = (self.rows - 1, self.grid.columns());
        self.text_between((self.info.output_row, 0), end)
    }

    /// The command and what it printed, without the prompt. A block that isn't a command is
    /// copied as it looks.
    pub fn text(&self) -> String {
        let Some(command) = &self.info.command else {
            let end = (self.rows.saturating_sub(1), self.grid.columns());
            return self.text_between((0, 0), end);
        };
        let output = self.output();
        if output.is_empty() {
            command.clone()
        } else {
            format!("{command}\n{output}")
        }
    }
}
