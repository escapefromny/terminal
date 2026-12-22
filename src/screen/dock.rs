//! Keeping the prompt at the bottom of the view while everything else scrolls above it.

use alacritty_terminal::event::EventListener;

use super::Screen;
use super::scroll::{Position, Scroll};

/// How far the blocks can scroll and where they are, in the same units as heights.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extent {
    /// How much is above the view.
    pub above: f32,
    /// How much is above it when it is at the bottom.
    pub most: f32,
    /// How much of the view scrolls.
    pub room: f32,
}

impl<L: EventListener> Screen<L> {
    /// Whether to keep the prompt at the bottom of the view.
    pub fn pin_prompt(&mut self, pins: bool) {
        self.pins_prompt = pins;
    }

    /// Whether the last block is a prompt that is held at the bottom. A command that is running
    /// scrolls like the rest. So does all that a shell without our marks shows.
    pub fn is_docked(&self) -> bool {
        self.pins_prompt && self.at_prompt && !self.is_full_screen()
    }

    /// How many blocks scroll, from the first.
    pub(super) fn stacked(&self) -> usize {
        self.count() - usize::from(self.is_docked())
    }

    /// Where a prompt at the bottom starts, or `None` if there isn't one. It takes all the space it
    /// needs, since the shell sizes its menus for the whole view.
    pub fn dock_top(&mut self) -> Option<f32> {
        let live = self.count() - 1;
        self.is_docked().then(|| self.view - self.height(live))
    }

    /// The height of the part that scrolls.
    pub fn room(&mut self) -> f32 {
        self.dock_top().map_or(self.view, |top| top.max(0.0))
    }

    /// The space above blocks that don't fill the view, when they are stacked on a prompt.
    pub fn gap_above(&mut self, top: Position) -> f32 {
        if !(self.pins_prompt && self.marked) || self.is_full_screen() {
            return 0.0;
        }
        let mut left = self.room() + top.offset;
        for index in top.index..self.stacked() {
            left -= self.height(index);
            if left <= 0.0 {
                return 0.0;
            }
        }
        left
    }

    pub fn is_at_bottom(&self) -> bool {
        self.scroll == Scroll::Bottom
    }

    /// `None` if there is nowhere to scroll to.
    pub fn extent(&mut self) -> Option<Extent> {
        if self.is_full_screen() {
            return None;
        }
        let (top, lowest) = (self.top(), self.lowest());
        // Blocks that haven't been seen since the width changed count as they were. Re-wrapping
        // them all to be exact would take too long to do while resizing.
        let mut heights = 0.0;
        let mut above = 0.0;
        for index in 0..=lowest.index {
            if index == top.index {
                above = heights + top.offset;
            }
            if index < lowest.index {
                heights += self.block(index).spacing().height(self.row_height);
            }
        }
        let most = heights + lowest.offset;
        (most >= 1.0).then(|| Extent {
            above,
            most,
            room: self.room(),
        })
    }

    /// Scrolls to where this much is above the view.
    pub fn scroll_to_distance(&mut self, above: f32) {
        let position = self.position_after(Position::default(), above.max(0.0));
        self.scroll_to(position);
    }
}
