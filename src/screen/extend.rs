//! Selecting text at the prompt from the keyboard.

use alacritty_terminal::event::EventListener;

use super::Screen;
use super::input::gap;
use super::rows::Place;
use super::selection::Unit;

/// How far to move the end of a selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Character,
    Word,
    /// All the way to the start or end of the text.
    End,
}

impl<L: EventListener> Screen<L> {
    /// Selects more or less of the text at the prompt, starting from the cursor if nothing there is
    /// selected. Returns what to send for the cursor to follow, or `None` if there is no text to
    /// select.
    pub fn extend_input(&mut self, reach: Reach, forward: bool) -> Option<Vec<u8>> {
        let (start, end) = self.input()?;
        let selection = self
            .selection
            .filter(|it| it.anchor.block == self.live_id && it.head.block == self.live_id)
            .filter(|_| self.selected_input().is_some() || self.cursor_at_head);
        let from = match selection {
            Some(selection) => selection.head.place().clamp(start, end),
            None => self.cursor_place(),
        };

        let text = self.text_at(start, end);
        let index = text.partition_point(|(place, _)| *place < from);
        let index = moved(&text, index, reach, forward);
        let to = text.get(index).map_or(end, |(place, _)| *place);
        let keys = self.arrows(to);

        let block = self.live_id;
        let anchor = selection.map_or(gap(block, from), |selection| selection.anchor);
        self.select(Unit::Character, anchor);
        self.extend_selection(gap(block, to));
        self.cursor_at_head = true;
        Some(keys)
    }
}

fn moved(text: &[(Place, char)], from: usize, reach: Reach, forward: bool) -> usize {
    let in_word = |index: usize| text[index].1.is_alphanumeric() || text[index].1 == '_';
    let mut index = from;
    match (reach, forward) {
        (Reach::Character, true) => index = (index + 1).min(text.len()),
        (Reach::Character, false) => index = index.saturating_sub(1),
        (Reach::End, true) => index = text.len(),
        (Reach::End, false) => index = 0,
        // Over anything between words, and then the word.
        (Reach::Word, true) => {
            while index < text.len() && !in_word(index) {
                index += 1;
            }
            while index < text.len() && in_word(index) {
                index += 1;
            }
        }
        (Reach::Word, false) => {
            while index > 0 && !in_word(index - 1) {
                index -= 1;
            }
            while index > 0 && in_word(index - 1) {
                index -= 1;
            }
        }
    }
    index
}
