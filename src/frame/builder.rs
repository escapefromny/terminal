//! Groups neighboring cells that look alike.

use alacritty_terminal::term::cell::{Cell, Flags};

use super::{Fill, Span, TextStyle};
use crate::palette::Rgb;

pub(super) struct Builder {
    background: Rgb,
    fills: Vec<Fill>,
    spans: Vec<Span>,
    /// The ASCII span being extended. ASCII means its length in bytes is its width in cells.
    open: Option<Span>,
}

impl Builder {
    pub(super) fn new(background: Rgb) -> Self {
        Self {
            background,
            fills: Vec::new(),
            spans: Vec::new(),
            open: None,
        }
    }

    pub(super) fn fill(&mut self, line: usize, column: usize, color: Rgb) {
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

    pub(super) fn text(&mut self, line: usize, column: usize, cell: &Cell, style: TextStyle) {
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

    pub(super) fn finish(mut self) -> (Vec<Fill>, Vec<Span>) {
        self.flush();
        (self.fills, self.spans)
    }
}
