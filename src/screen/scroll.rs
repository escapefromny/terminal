//! Where a stack of blocks is scrolled to.
//!
//! Positions count from a block rather than from the top of everything, so nothing jumps while
//! output arrives below, old blocks are dropped above, or blocks out of sight are re-wrapped.

use super::BlockId;

/// What the user asked to look at.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Scroll {
    /// Follow the newest output.
    #[default]
    Bottom,
    /// Keep this distance into a block at the top of the view.
    At { block: BlockId, offset: f32 },
}

/// The top of the view: a block's index, and how much of it is above the view.
#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
pub struct Position {
    pub index: usize,
    pub offset: f32,
}

/// The lowest the view can go. Usually that shows the end of the last block, but never anything
/// above `floor`, which is where the screen was last cleared.
pub fn bottom(
    count: usize,
    view: f32,
    floor: Position,
    height: &mut impl FnMut(usize) -> f32,
) -> Position {
    let mut remaining = view;
    for index in (floor.index..count).rev() {
        let full = height(index);
        let above = if index == floor.index {
            floor.offset
        } else {
            0.0
        };
        if full - above >= remaining {
            return Position {
                index,
                offset: full - remaining,
            };
        }
        remaining -= full - above;
    }
    floor
}

/// Moves down by `distance`, or up if it is negative, stopping at either end of the blocks.
pub fn moved(
    from: Position,
    distance: f32,
    count: usize,
    height: &mut impl FnMut(usize) -> f32,
) -> Position {
    let Position { mut index, offset } = from;
    let mut offset = offset + distance;
    while offset < 0.0 && index > 0 {
        index -= 1;
        offset += height(index);
    }
    while index + 1 < count {
        let full = height(index);
        if offset < full {
            break;
        }
        offset -= full;
        index += 1;
    }
    Position {
        index,
        offset: offset.max(0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEIGHTS: [f32; 4] = [100.0, 50.0, 200.0, 30.0];

    fn at(index: usize, offset: f32) -> Position {
        Position { index, offset }
    }

    fn lowest(view: f32, floor: Position) -> Position {
        bottom(HEIGHTS.len(), view, floor, &mut |index| HEIGHTS[index])
    }

    fn go(from: Position, distance: f32) -> Position {
        moved(from, distance, HEIGHTS.len(), &mut |index| HEIGHTS[index])
    }

    #[test]
    fn the_bottom_shows_the_end_of_the_last_block() {
        assert_eq!(lowest(30.0, at(0, 0.0)), at(3, 0.0));
        assert_eq!(lowest(100.0, at(0, 0.0)), at(2, 130.0));
        assert_eq!(lowest(300.0, at(0, 0.0)), at(0, 80.0));
    }

    #[test]
    fn blocks_that_fit_start_at_the_top() {
        assert_eq!(lowest(1000.0, at(0, 0.0)), at(0, 0.0));
        assert_eq!(bottom(0, 100.0, at(0, 0.0), &mut |_| 0.0), at(0, 0.0));
    }

    #[test]
    fn a_cleared_screen_hides_what_came_before() {
        assert_eq!(lowest(500.0, at(3, 0.0)), at(3, 0.0));
        assert_eq!(lowest(500.0, at(2, 150.0)), at(2, 150.0));
        // Once there is enough below it, following resumes.
        assert_eq!(lowest(100.0, at(2, 40.0)), at(2, 130.0));
    }

    #[test]
    fn moving_crosses_blocks() {
        assert_eq!(go(at(2, 10.0), -30.0), at(1, 30.0));
        assert_eq!(go(at(2, 10.0), -100.0), at(0, 60.0));
        assert_eq!(go(at(0, 60.0), 100.0), at(2, 10.0));
        assert_eq!(go(at(1, 0.0), 49.0), at(1, 49.0));
        assert_eq!(go(at(1, 0.0), 50.0), at(2, 0.0));
    }

    #[test]
    fn moving_stops_at_the_top() {
        assert_eq!(go(at(1, 0.0), -9999.0), at(0, 0.0));
    }
}
