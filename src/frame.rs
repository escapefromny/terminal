//! Reduces what is in view to the few rectangles and pieces of text needed to draw it.
//!
//! This is separate from painting so the terminal is locked only briefly, and so what ends up on
//! screen can be tested without a window.

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor};

use crate::palette::{Palette, Rgb};
use crate::screen::spacing::Spacing;
use crate::screen::{BlockId, Screen};

mod builder;
mod capture;
mod pinned;

use capture::{Capture, highlights};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Underline {
    Straight,
    Curly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextStyle {
    pub color: Rgb,
    pub bold: bool,
    pub italic: bool,
    pub underline: Option<(Underline, Rgb)>,
    pub strikeout: bool,
}

impl TextStyle {
    /// Whether the style draws something even where there is no text.
    fn marks_blanks(&self) -> bool {
        self.underline.is_some() || self.strikeout
    }
}

/// Text to draw starting at a cell. Lines count from the top of what is drawn. ASCII is grouped;
/// anything else gets a span per character, so a glyph from a fallback font can never push its
/// neighbors off the grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub line: usize,
    pub column: usize,
    pub text: String,
    pub style: TextStyle,
}

/// A run of cells whose background isn't the default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fill {
    pub line: usize,
    pub column: usize,
    pub columns: usize,
    pub color: Rgb,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub line: usize,
    pub column: usize,
    pub columns: usize,
    pub shape: CursorShape,
    pub color: Rgb,
}

/// The part of a block that is in view.
#[derive(Clone, Debug, PartialEq)]
pub struct BlockFrame {
    pub id: BlockId,
    /// From the top of the view, and negative if the block starts above it.
    pub top: f32,
    pub height: f32,
    /// The row its lines count from, which is the first except in a pinned command.
    pub first_row: usize,
    pub spacing: Spacing,
    pub fills: Vec<Fill>,
    pub spans: Vec<Span>,
    pub cursor: Option<Cursor>,
    pub failed: bool,
    pub selected: bool,
    /// Whether to separate it from a block above.
    pub divided: bool,
    /// Whether a filter may be hiding some of it.
    pub filtered: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub background: Rgb,
    pub blocks: Vec<BlockFrame>,
    /// The command whose output is at the top of the view, to draw over it.
    pub pinned: Option<BlockFrame>,
    /// The prompt, if it is kept at the bottom while the blocks scroll.
    pub prompt: Option<BlockFrame>,
}

/// How to show a screen.
#[derive(Clone, Copy, Debug)]
pub struct Viewing<'a> {
    pub palette: &'a Palette,
    /// An unfocused terminal gets a hollow cursor.
    pub focused: bool,
    /// Whether a blinking cursor is in the half of its turn that shows.
    pub cursor_shows: bool,
    pub height: f32,
    pub row_height: f32,
    /// Whether to keep the prompt at the bottom.
    pub pins_prompt: bool,
    /// Whether to color what is typed at the prompt.
    pub colors_input: bool,
}

impl Frame {
    pub fn capture<L: EventListener>(screen: &mut Screen<L>, viewing: Viewing) -> Self {
        screen.set_view(viewing.height, viewing.row_height);
        screen.pin_prompt(viewing.pins_prompt);
        screen.update_filter();
        screen.update_find();
        screen.color_input(viewing.colors_input);
        // Where the part that scrolls ends, and the prompt that doesn't starts.
        let dock_top = screen.dock_top();
        let room = screen.room();
        let live = screen.count() - 1;
        let (blocks, mut top) = if screen.is_full_screen() {
            // A full-screen program gets the whole view to itself.
            (live..live + 1, 0.0)
        } else {
            let position = screen.top();
            let end = if dock_top.is_some() { live } else { live + 1 };
            let gap = screen.gap_above(position);
            (position.index..end, gap - position.offset)
        };

        let mut shown = Vec::new();
        for index in blocks {
            if top >= room {
                break;
            }
            let height = screen.height(index);
            shown.push(capture_block(screen, viewing, index, top, room));
            top += height;
        }

        let background = Color::Named(NamedColor::Background);
        Self {
            background: viewing.palette.resolve(background, screen.term.colors()),
            blocks: shown,
            pinned: pinned::capture(screen, viewing),
            prompt: dock_top.map(|top| BlockFrame {
                // It is set apart even from nothing.
                divided: true,
                ..capture_block(screen, viewing, live, top, viewing.height)
            }),
        }
    }
}

/// Captures what shows of a block that starts at `top`, down to `end`.
fn capture_block<L: EventListener>(
    screen: &mut Screen<L>,
    viewing: Viewing,
    index: usize,
    top: f32,
    end: f32,
) -> BlockFrame {
    let height = screen.height(index);
    let is_live = index + 1 == screen.count();
    let cursor = is_live.then(|| cursor(screen, viewing)).flatten();
    let block = screen.block(index);
    let cursor = cursor
        .filter(|cursor| block.is_shown(cursor.line))
        .map(|cursor| Cursor {
            line: block.shown_at(cursor.line),
            ..cursor
        });
    let spacing = block.spacing();
    let visible = spacing.rows_between(-top, end - top, viewing.row_height);

    let capture = Capture::new(screen, viewing, cursor);
    let highlights = highlights(screen, block, visible.clone());
    let (fills, spans) = capture.block(block, visible, &highlights);
    BlockFrame {
        id: block.id,
        top,
        height,
        first_row: 0,
        spacing,
        fills,
        spans,
        cursor,
        failed: block.info.failed(),
        selected: capture.selected_block == Some(block.id),
        divided: index > 0 && !screen.is_full_screen(),
        filtered: block.filtered.is_some(),
    }
}

fn cursor<L: EventListener>(screen: &Screen<L>, viewing: Viewing) -> Option<Cursor> {
    let content = screen.term.renderable_content();
    if content.cursor.shape == CursorShape::Hidden {
        return None;
    }
    let grid = screen.term.grid();
    let point = content.cursor.point;
    let wide = grid[point].flags.contains(Flags::WIDE_CHAR);
    Some(Cursor {
        line: grid.history_size() + point.line.0 as usize,
        column: point.column.0,
        columns: if wide { 2 } else { 1 },
        shape: match (viewing.focused, viewing.cursor_shows) {
            (false, _) => CursorShape::HollowBlock,
            (true, true) => content.cursor.shape,
            // It is still somewhere, which an input method needs to know.
            (true, false) => CursorShape::Hidden,
        },
        color: viewing
            .palette
            .resolve(Color::Named(NamedColor::Cursor), content.colors),
    })
}

#[cfg(test)]
#[path = "frame_tests.rs"]
mod tests;
