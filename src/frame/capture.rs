//! Works out how each cell of some rows looks.

use std::ops::Range;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::Column;
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor};

use super::builder::Builder;
use super::{Cursor, Fill, Span, TextStyle, Underline, Viewing};
use crate::palette::{Palette, Rgb};
use crate::screen::search::Match;
use crate::screen::selection::Selected;
use crate::screen::{Block, BlockId, Screen, rows};
use crate::syntax::Part;

/// What stands out in some of a block's rows. Later ones win.
pub(super) fn highlights<L: EventListener>(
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
    let command = block.command_places().into_iter();
    let command = command.map(|place| (place, Highlight::Command));
    let input = screen.input_parts(block.id).iter();
    let input = input.map(|(place, part)| (*place, Highlight::Input(*part)));
    input
        .chain(command)
        .chain(filter)
        .chain(found)
        .filter(|(found, _)| found.start.0 <= last && found.end.0 >= first)
        .collect()
}

/// Why some text stands out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Highlight {
    /// Being typed at the prompt.
    Input(Part),
    /// Typed by the user rather than drawn by the prompt.
    Command,
    Filter,
    Found,
    Current,
}

pub(super) struct Capture<'a> {
    palette: &'a Palette,
    /// Colors the program has redefined.
    overrides: &'a Colors,
    selected: Option<Selected>,
    pub(super) selected_block: Option<BlockId>,
    cursor: Option<Cursor>,
}

impl<'a> Capture<'a> {
    pub(super) fn new<L: EventListener>(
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
    pub(super) fn block(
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
                    // Some shells invert what has just been pasted.
                    Some(Highlight::Input(part)) if !cell.flags.contains(Flags::INVERSE) => {
                        style.color = self.input_color(*part, fill);
                    }
                    Some(Highlight::Input(_)) => {}
                    Some(Highlight::Command) => style.bold = true,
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

    fn input_color(&self, part: Part, behind: Rgb) -> Rgb {
        let color = match part {
            Part::Command => 2,
            Part::Flag => 3,
            Part::Argument => 6,
        };
        self.palette.readable(self.palette.ansi[color], behind)
    }

    fn resolve(&self, color: Color) -> Rgb {
        self.palette.resolve(color, self.overrides)
    }

    fn style(&self, cell: &Cell) -> (TextStyle, Rgb) {
        let (mut fg, mut bg) = (self.resolve(cell.fg), self.resolve(cell.bg));
        if cell.flags.contains(Flags::DIM) {
            fg = fg.dimmed();
        }
        let mut source = cell.fg;
        if cell.flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
            source = cell.bg;
        }
        if belongs_to_theme(source) && !is_shape(cell.c) {
            fg = self.palette.readable(fg, bg);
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

/// Whether a color is one the theme decides, so that a program can't have counted on how it looks.
fn belongs_to_theme(color: Color) -> bool {
    match color {
        Color::Named(_) => true,
        Color::Indexed(index) => index < 16,
        Color::Spec(_) => false,
    }
}

/// Lines, blocks and the arrows of prompts, which have to match a color beside them.
fn is_shape(character: char) -> bool {
    matches!(character, ' ' | '\u{2500}'..='\u{259f}' | '\u{e0b0}'..='\u{e0d7}')
}
