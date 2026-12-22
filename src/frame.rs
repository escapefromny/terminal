//! Reduces what is in view to the few rectangles and pieces of text needed to draw it.
//!
//! This is separate from painting so the terminal is locked only briefly, and so what ends up on
//! screen can be tested without a window.

use std::ops::Range;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::Column;
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor};

use crate::palette::{Palette, Rgb};
use crate::screen::search::Match;
use crate::screen::selection::Selected;
use crate::screen::{BLOCK_PADDING, Block, BlockId, Screen, rows};

mod builder;
mod pinned;

use builder::Builder;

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
    pub rows: usize,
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
}

/// How to show a screen.
#[derive(Clone, Copy, Debug)]
pub struct Viewing<'a> {
    pub palette: &'a Palette,
    /// An unfocused terminal gets a hollow cursor.
    pub focused: bool,
    pub height: f32,
    pub row_height: f32,
}

impl Frame {
    pub fn capture<L: EventListener>(screen: &mut Screen<L>, viewing: Viewing) -> Self {
        screen.set_view(viewing.height, viewing.row_height);
        screen.update_find();
        let (first, mut top) = if screen.is_full_screen() {
            // A full-screen program gets the whole view to itself.
            (screen.count() - 1, 0.0)
        } else {
            let position = screen.top();
            (position.index, -position.offset)
        };

        let mut blocks = Vec::new();
        for index in first..screen.count() {
            if top >= viewing.height {
                break;
            }
            let height = screen.height(index);
            let is_live = index + 1 == screen.count();
            let cursor = is_live.then(|| cursor(screen, viewing)).flatten();
            let block = screen.block(index);
            let row_at = |y: f32| ((y - top - BLOCK_PADDING) / viewing.row_height).max(0.0);
            let visible = row_at(0.0) as usize
                ..(row_at(viewing.height).ceil() as usize).min(block.shown_rows());

            let capture = Capture::new(screen, viewing, cursor);
            let highlights = highlights(screen, block, visible.clone());
            let (fills, spans) = capture.block(block, visible, &highlights);
            blocks.push(BlockFrame {
                id: block.id,
                top,
                height,
                first_row: 0,
                rows: block.shown_rows(),
                fills,
                spans,
                cursor,
                failed: block.info.failed(),
                selected: capture.selected_block == Some(block.id),
                divided: index > 0 && !screen.is_full_screen(),
                filtered: block.filtered.is_some(),
            });
            top += height;
        }

        let background = Color::Named(NamedColor::Background);
        Self {
            background: viewing.palette.resolve(background, screen.term.colors()),
            blocks,
            pinned: pinned::capture(screen, viewing),
        }
    }
}

/// What stands out in some of a block's rows. Later ones win.
fn highlights<L: EventListener>(
    screen: &Screen<L>,
    block: Block,
    visible: Range<usize>,
) -> Vec<(Match, Highlight)> {
    if visible.is_empty() {
        return Vec::new();
    }
    let (first, last) = (block.row_at(visible.start), block.row_at(visible.end - 1));
    let filter = block.filter_matches().iter();
    let filter = filter.map(|found| (*found, Highlight::Filter));
    let found = screen.found_in(block.id).map(|(found, current)| {
        let highlight = if current {
            Highlight::Current
        } else {
            Highlight::Found
        };
        (found, highlight)
    });
    filter
        .chain(found)
        .filter(|(found, _)| found.start.0 <= last && found.end.0 >= first)
        .collect()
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
        shape: if viewing.focused {
            content.cursor.shape
        } else {
            CursorShape::HollowBlock
        },
        color: viewing
            .palette
            .resolve(Color::Named(NamedColor::Cursor), content.colors),
    })
}

/// Why some text stands out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Highlight {
    Filter,
    Found,
    Current,
}

struct Capture<'a> {
    palette: &'a Palette,
    /// Colors the program has redefined.
    overrides: &'a Colors,
    selected: Option<Selected>,
    selected_block: Option<BlockId>,
    cursor: Option<Cursor>,
}

impl<'a> Capture<'a> {
    fn new<L: EventListener>(
        screen: &'a Screen<L>,
        viewing: Viewing<'a>,
        cursor: Option<Cursor>,
    ) -> Self {
        Self {
            palette: viewing.palette,
            overrides: screen.term.colors(),
            selected: screen.selected(),
            selected_block: screen.selected_block().map(|block| block.id),
            cursor,
        }
    }

    /// Draws some of a block's rows, counted as they are shown.
    fn block(
        &self,
        block: Block,
        visible: Range<usize>,
        highlights: &[(Match, Highlight)],
    ) -> (Vec<Fill>, Vec<Span>) {
        let columns = block.grid.columns();
        let background = self.resolve(Color::Named(NamedColor::Background));
        let mut builder = Builder::new(background);
        for line in visible {
            let index = block.row_at(line);
            let row = rows::row(block.grid, index);
            let selected = self
                .selected
                .map_or(0..0, |selected| selected.columns(block.id, index, columns));
            let marked: Vec<_> = highlights
                .iter()
                .map(|(found, highlight)| (found.columns(index, columns), *highlight))
                .filter(|(columns, _)| !columns.is_empty())
                .collect();
            let cursor = self
                .cursor
                .filter(|cursor| cursor.line == line && cursor.shape == CursorShape::Block)
                .map_or(0..0, |cursor| cursor.column..cursor.column + cursor.columns);

            for column in 0..columns {
                let cell = &row[Column(column)];
                let (mut style, mut fill) = self.style(cell);
                let highlight = marked.iter().rev().find(|(it, _)| it.contains(&column));
                match highlight.map(|(_, highlight)| highlight) {
                    Some(Highlight::Filter) => {
                        style.color = self.palette.ansi[3];
                        style.bold = true;
                    }
                    Some(Highlight::Found) => {
                        (style.color, fill) = (background, self.palette.ansi[3]);
                    }
                    Some(Highlight::Current) => {
                        (style.color, fill) = (background, self.palette.ansi[9]);
                    }
                    None => {}
                }
                if selected.contains(&column) {
                    fill = self.palette.selection;
                }
                if cursor.contains(&column) {
                    style.color = background;
                }
                builder.fill(line, column, fill);
                builder.text(line, column, cell, style);
            }
        }
        builder.finish()
    }

    fn resolve(&self, color: Color) -> Rgb {
        self.palette.resolve(color, self.overrides)
    }

    fn style(&self, cell: &Cell) -> (TextStyle, Rgb) {
        let (mut fg, mut bg) = (self.resolve(cell.fg), self.resolve(cell.bg));
        if cell.flags.contains(Flags::DIM) {
            fg = fg.dimmed();
        }
        if cell.flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
        }
        let underline = if cell.flags.contains(Flags::UNDERCURL) {
            Some(Underline::Curly)
        } else if cell.flags.intersects(Flags::ALL_UNDERLINES) {
            Some(Underline::Straight)
        } else {
            None
        };
        let style = TextStyle {
            color: fg,
            bold: cell.flags.contains(Flags::BOLD),
            italic: cell.flags.contains(Flags::ITALIC),
            underline: underline.map(|kind| {
                let color = cell.underline_color();
                (kind, color.map_or(fg, |color| self.resolve(color)))
            }),
            strikeout: cell.flags.contains(Flags::STRIKEOUT),
        };
        (style, bg)
    }
}

#[cfg(test)]
#[path = "frame_tests.rs"]
mod tests;
