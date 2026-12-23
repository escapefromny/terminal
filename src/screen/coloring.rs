//! Coloring what is typed at the prompt, for a shell that doesn't.

use alacritty_terminal::event::EventListener;
use alacritty_terminal::index::Column;
use alacritty_terminal::vte::ansi::{Color, NamedColor};

use super::search::Match;
use super::{BlockId, Screen, rows};
use crate::syntax::{self, Part};

impl<L: EventListener> Screen<L> {
    /// Works out the parts of the line for drawing it, unless that isn't wanted.
    pub fn color_input(&mut self, wanted: bool) {
        self.shell_colors |= self.input_has_colors();
        self.input_parts = if wanted && !self.shell_colors {
            self.find_parts()
        } else {
            Vec::new()
        };
    }

    /// The parts of what is typed in a block, which is only ever the one in progress.
    pub fn input_parts(&self, block: BlockId) -> &[(Match, Part)] {
        if block == self.live_id {
            &self.input_parts
        } else {
            &[]
        }
    }

    /// Whether the shell colors what is typed. The rows after the first can have prompts in them,
    /// which say nothing about that.
    fn input_has_colors(&self) -> bool {
        let Some((start, end)) = self.input() else {
            return false;
        };
        let end = end.min((start.0, usize::MAX));
        let cells = rows::row(self.term.grid(), start.0);
        let mut typed = self.text_at(start, end).into_iter();
        typed.any(|((_, column), character)| {
            let plain = Color::Named(NamedColor::Foreground);
            !character.is_whitespace() && cells[Column(column)].fg != plain
        })
    }

    fn find_parts(&self) -> Vec<(Match, Part)> {
        let Some((start, end)) = self.input() else {
            return Vec::new();
        };
        let (places, line): (Vec<_>, Vec<_>) = self.text_at(start, end).into_iter().unzip();
        let mut found: Vec<(Match, Part)> = Vec::new();
        for (place, part) in places.into_iter().zip(syntax::parts(&line)) {
            let Some(part) = part else {
                continue;
            };
            let after = (place.0, place.1 + 1);
            match found.last_mut() {
                Some((last, same)) if last.end == place && *same == part => last.end = after,
                _ => found.push((
                    Match {
                        start: place,
                        end: after,
                    },
                    part,
                )),
            }
        }
        found
    }
}
