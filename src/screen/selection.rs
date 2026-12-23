//! Text selected with the mouse, which may run across blocks.

use std::ops::Range;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;

use super::rows::{self, Place};
use super::{BlockId, Screen};

/// What each end of a selection snaps to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Character,
    Word,
    Line,
}

/// A cell under the pointer, and whether the pointer is over its right half.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Spot {
    pub block: BlockId,
    pub row: usize,
    pub column: usize,
    pub right_half: bool,
}

impl Spot {
    /// The gap between cells that this is closest to.
    pub(super) fn place(self) -> Place {
        (self.row, self.column + usize::from(self.right_half))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub unit: Unit,
    pub anchor: Spot,
    pub head: Spot,
}

/// Selected text, from its first cell up to but not including its last place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selected {
    start: (BlockId, Place),
    end: (BlockId, Place),
}

impl Selected {
    pub fn touches(&self, block: BlockId) -> bool {
        (self.start.0..=self.end.0).contains(&block)
    }

    /// The part in a block, if it is all in that one.
    pub(super) fn within(&self, block: BlockId) -> Option<(Place, Place)> {
        let is_whole = self.start.0 == block && self.end.0 == block;
        is_whole.then_some((self.start.1, self.end.1))
    }

    /// Which columns of a row are selected.
    pub fn columns(&self, block: BlockId, row: usize, columns: usize) -> Range<usize> {
        let here = (block, row);
        let start = (self.start.0, self.start.1.0);
        let end = (self.end.0, self.end.1.0);
        if here < start || here > end {
            return 0..0;
        }
        let from = if here == start { self.start.1.1 } else { 0 };
        let to = if here == end { self.end.1.1 } else { columns };
        from..to.min(columns)
    }
}

impl<L: EventListener> Screen<L> {
    pub fn select(&mut self, unit: Unit, at: Spot) {
        self.selection = Some(Selection {
            unit,
            anchor: at,
            head: at,
        });
        self.cursor_at_head = false;
        self.selected_block = None;
    }

    pub fn extend_selection(&mut self, to: Spot) {
        if let Some(selection) = &mut self.selection {
            selection.head = to;
            self.cursor_at_head = false;
        }
    }

    /// What is selected, or `None` for a click that selected nothing.
    pub fn selected(&self) -> Option<Selected> {
        let Selection { unit, anchor, head } = self.selection?;
        let (first, last) = (anchor.min(head), anchor.max(head));
        let expand = |spot: Spot| {
            let block = self.block_by_id(spot.block)?;
            if block.rows == 0 {
                return None;
            }
            // Blocks can have been re-wrapped or cut short since the pointer was there.
            let row = spot.row.min(block.rows - 1);
            let column = spot.column.min(block.grid.columns() - 1);
            Some(match unit {
                Unit::Character => {
                    let gap = (row, column + usize::from(spot.right_half));
                    (gap, gap)
                }
                Unit::Word => rows::word(block.grid, (row, column), block.rows),
                Unit::Line => rows::whole_line(block.grid, row, block.rows),
            })
        };
        let selected = Selected {
            start: (first.block, expand(first)?.0),
            end: (last.block, expand(last)?.1),
        };
        (selected.start < selected.end).then_some(selected)
    }

    pub fn selected_text(&self) -> Option<String> {
        let selected = self.selected()?;
        let mut parts = Vec::new();
        for id in selected.start.0..=selected.end.0 {
            let Some(block) = self.block_by_id(id) else {
                continue;
            };
            let from = if id == selected.start.0 {
                selected.start.1
            } else {
                (0, 0)
            };
            let to = if id == selected.end.0 {
                selected.end.1
            } else {
                (block.rows.saturating_sub(1), block.grid.columns())
            };
            parts.push(block.text_between(from, to));
        }
        Some(parts.join("\n")).filter(|text| !text.is_empty())
    }
}
