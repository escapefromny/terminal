//! Reduces the emulator's grid to the few rectangles and pieces of text needed to draw it.
//!
//! This is separate from painting so the terminal is locked only briefly, and so what ends up on
//! screen can be tested without a window.

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::Term;
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::vte::ansi::CursorShape;

use crate::palette::{Palette, Rgb};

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

/// Text to draw starting at a cell. ASCII is grouped; anything else gets a span per character, so
/// a glyph from a fallback font can never push its neighbors off the grid.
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub background: Rgb,
    pub fills: Vec<Fill>,
    pub spans: Vec<Span>,
    pub cursor: Option<Cursor>,
}

impl Frame {
    /// Captures what `term` shows now. An unfocused terminal gets a hollow cursor.
    pub fn capture<L: EventListener>(term: &Term<L>, palette: &Palette, focused: bool) -> Self {
        let content = term.renderable_content();
        let lines = term.screen_lines() as i32;
        let offset = content.display_offset as i32;
        let resolve = |color| palette.resolve(color, content.colors);
        let background = resolve(alacritty_terminal::vte::ansi::Color::Named(
            alacritty_terminal::vte::ansi::NamedColor::Background,
        ));

        let cursor_line = content.cursor.point.line.0 + offset;
        let cursor_visible =
            content.cursor.shape != CursorShape::Hidden && (0..lines).contains(&cursor_line);
        let cursor = cursor_visible.then(|| {
            let wide = term.grid()[content.cursor.point]
                .flags
                .contains(Flags::WIDE_CHAR);
            Cursor {
                line: cursor_line as usize,
                column: content.cursor.point.column.0,
                columns: if wide { 2 } else { 1 },
                shape: if focused {
                    content.cursor.shape
                } else {
                    CursorShape::HollowBlock
                },
                color: resolve(alacritty_terminal::vte::ansi::Color::Named(
                    alacritty_terminal::vte::ansi::NamedColor::Cursor,
                )),
            }
        });
        let block_cursor = cursor.filter(|cursor| cursor.shape == CursorShape::Block);

        let mut builder = Builder::new(background);
        for cell in content.display_iter {
            let line = (cell.point.line.0 + offset) as usize;
            let column = cell.point.column.0;

            let mut fg = resolve(cell.fg);
            let mut bg = resolve(cell.bg);
            if cell.flags.contains(Flags::DIM) {
                fg = fg.dimmed();
            }
            if cell.flags.contains(Flags::INVERSE) {
                std::mem::swap(&mut fg, &mut bg);
            }
            if content
                .selection
                .is_some_and(|selection| selection.contains(cell.point))
            {
                bg = palette.selection;
            }
            if block_cursor.is_some_and(|cursor| {
                cursor.line == line
                    && (cursor.column..cursor.column + cursor.columns).contains(&column)
            }) {
                fg = background;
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
                underline: underline.map(|kind| (kind, cell.underline_color().map_or(fg, resolve))),
                strikeout: cell.flags.contains(Flags::STRIKEOUT),
            };
            builder.fill(line, column, bg);
            builder.text(line, column, cell.cell, style);
        }

        let (fills, spans) = builder.finish();
        Self {
            background,
            fills,
            spans,
            cursor,
        }
    }
}

struct Builder {
    background: Rgb,
    fills: Vec<Fill>,
    spans: Vec<Span>,
    /// The ASCII span being extended. ASCII means its length in bytes is its width in cells.
    open: Option<Span>,
}

impl Builder {
    fn new(background: Rgb) -> Self {
        Self {
            background,
            fills: Vec::new(),
            spans: Vec::new(),
            open: None,
        }
    }

    fn fill(&mut self, line: usize, column: usize, color: Rgb) {
        if color == self.background {
            return;
        }
        if let Some(last) = self.fills.last_mut()
            && last.line == line
            && last.column + last.columns == column
            && last.color == color
        {
            last.columns += 1;
            return;
        }
        self.fills.push(Fill {
            line,
            column,
            columns: 1,
            color,
        });
    }

    fn text(&mut self, line: usize, column: usize, cell: &Cell, style: TextStyle) {
        if cell
            .flags
            .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
        {
            return;
        }
        // The grid stores a literal tab in the first cell a tab covers.
        let hidden = cell.flags.contains(Flags::HIDDEN) || cell.c.is_control();
        let character = if hidden { ' ' } else { cell.c };
        let combining = cell.zerowidth().filter(|_| !hidden);

        if character.is_ascii() && combining.is_none() {
            if let Some(open) = &mut self.open
                && open.line == line
                && open.column + open.text.len() == column
                && open.style == style
            {
                open.text.push(character);
                return;
            }
            self.flush();
            if character != ' ' || style.marks_blanks() {
                self.open = Some(Span {
                    line,
                    column,
                    text: character.into(),
                    style,
                });
            }
            return;
        }

        self.flush();
        let mut text = String::from(character);
        text.extend(combining.into_iter().flatten());
        self.spans.push(Span {
            line,
            column,
            text,
            style,
        });
    }

    fn flush(&mut self) {
        if let Some(mut span) = self.open.take() {
            if !span.style.marks_blanks() {
                span.text.truncate(span.text.trim_end().len());
            }
            self.spans.push(span);
        }
    }

    fn finish(mut self) -> (Vec<Fill>, Vec<Span>) {
        self.flush();
        (self.fills, self.spans)
    }
}

#[cfg(test)]
#[path = "frame_tests.rs"]
mod tests;
