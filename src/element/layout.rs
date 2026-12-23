//! Where cells go on screen.

use gpui::{Bounds, Pixels, Point, Size, point, px};

use crate::frame::BlockFrame;
use crate::view::PADDING;

/// Where the terminal was last painted, for turning mouse positions into cells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridLayout {
    pub bounds: Bounds<Pixels>,
    pub cell: Size<Pixels>,
    /// How many of the screen's pixels there are to one of ours.
    pub scale: f32,
}

impl GridLayout {
    /// The bounds of some cells in a block, for painting shapes.
    ///
    /// Cells are rarely a whole number of pixels wide. An edge partway through a pixel is blended
    /// with what is behind it, which shows as a line between two shapes that should touch. So
    /// edges go to whole pixels, and cells that are neighbors share theirs.
    pub(crate) fn cells(
        &self,
        block: &BlockFrame,
        line: usize,
        column: usize,
        columns: usize,
    ) -> Bounds<Pixels> {
        let start = self.text_origin(block, line, column);
        let end = self.text_origin(block, line, column + columns);
        let left = self.snap(start.x);
        Bounds::from_corners(
            point(left, start.y),
            point(self.snap(end.x), start.y + self.cell.height),
        )
    }

    /// Where the text of a cell starts. This isn't moved to a whole pixel across, or letters would
    /// be spaced unevenly.
    pub(super) fn text_origin(
        &self,
        block: &BlockFrame,
        line: usize,
        column: usize,
    ) -> Point<Pixels> {
        let top = block.top + block.spacing.top_of(line, self.cell.height.into());
        point(
            self.bounds.left() + PADDING + self.cell.width * column as f32,
            self.snap(self.bounds.top() + px(top)),
        )
    }

    fn snap(&self, position: Pixels) -> Pixels {
        (position * self.scale).round() / self.scale
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::spacing::Spacing;
    use gpui::size;

    fn block(top: f32) -> BlockFrame {
        BlockFrame {
            id: 0,
            top,
            height: 100.0,
            first_row: 0,
            spacing: Spacing {
                rows: 3,
                command_rows: 1,
            },
            fills: Vec::new(),
            spans: Vec::new(),
            cursor: None,
            failed: false,
            selected: false,
            divided: false,
            filtered: false,
        }
    }

    #[test]
    fn neighbors_meet_on_whole_pixels() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let layout = GridLayout {
                bounds: Bounds::new(point(px(40.0), px(78.0)), size(px(800.0), px(600.0))),
                cell: size(px(7.826), px(16.0)),
                scale,
            };
            let whole = |position: Pixels| {
                let position = f32::from(position) * scale;
                (position - position.round()).abs() < 0.001
            };
            // As it is after scrolling with a trackpad.
            let block = block(-3.3);
            for column in 0..90 {
                let cell = layout.cells(&block, 1, column, 1);
                let next = layout.cells(&block, 1, column + 1, 1);
                assert_eq!(cell.right(), next.left());
                assert!(
                    whole(cell.left()) && whole(cell.top()),
                    "{cell:?} at {scale}"
                );
                // Wherever a run of cells starts, it ends where a single one would.
                assert_eq!(layout.cells(&block, 1, 0, column + 1).right(), cell.right());
                // The text stays within half a pixel of its cell.
                let text = layout.text_origin(&block, 1, column);
                assert!(f32::from((text.x - cell.left()).abs()) <= 0.501 / scale);
                assert_eq!(text.y, cell.top());
            }
        }
    }
}
