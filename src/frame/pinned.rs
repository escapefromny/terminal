//! Capturing the command held at the top of the view.

use alacritty_terminal::event::EventListener;

use super::{BlockFrame, Capture, Viewing, highlights};
use crate::screen::Screen;
use crate::screen::spacing::Spacing;

pub(super) fn capture<L: EventListener>(
    screen: &mut Screen<L>,
    viewing: Viewing,
) -> Option<BlockFrame> {
    let pinned = screen.pinned()?;
    let block = screen.block(pinned.index);
    let capture = Capture::new(screen, viewing, None);
    let first_row = pinned.rows.start;
    let spacing = Spacing {
        rows: pinned.rows.len(),
        command_rows: 0,
    };
    let highlights = highlights(screen, block, pinned.rows.clone());
    let (mut fills, mut spans) = capture.block(block, pinned.rows, &highlights);
    for fill in &mut fills {
        fill.line -= first_row;
    }
    for span in &mut spans {
        span.line -= first_row;
    }
    Some(BlockFrame {
        id: block.id,
        top: pinned.top,
        height: pinned.height,
        first_row,
        spacing,
        fills,
        spans,
        cursor: None,
        failed: block.info.failed(),
        selected: capture.selected_block == Some(block.id),
        divided: false,
        filtered: block.filtered.is_some(),
    })
}
