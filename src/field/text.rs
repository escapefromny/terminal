//! Editing one line of text. Positions are in bytes and always between whole characters.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    WordLeft,
    WordRight,
    Start,
    End,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditText {
    text: String,
    /// Where a selection began, and where its moving end, the cursor, is.
    anchor: usize,
    cursor: usize,
}

impl EditText {
    /// Starts with everything selected, ready to be typed over.
    pub fn new(text: String) -> Self {
        let cursor = text.len();
        Self {
            text,
            anchor: 0,
            cursor,
        }
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn is_reversed(&self) -> bool {
        self.cursor < self.anchor
    }

    pub fn selected(&self) -> Range<usize> {
        self.anchor.min(self.cursor)..self.anchor.max(self.cursor)
    }

    pub fn selected_text(&self) -> &str {
        &self.text[self.selected()]
    }

    pub fn select(&mut self, range: Range<usize>) {
        self.anchor = self.whole(range.start);
        self.cursor = self.whole(range.end);
    }

    pub fn select_all(&mut self) {
        self.select(0..self.text.len());
    }

    /// Puts the cursor somewhere, dragging the selection along if `extend` is set.
    pub fn move_to(&mut self, position: usize, extend: bool) {
        self.cursor = self.whole(position);
        if !extend {
            self.anchor = self.cursor;
        }
    }

    pub fn go(&mut self, motion: Motion, extend: bool) {
        let selected = self.selected();
        let position = match motion {
            // Without extending it, a selection collapses to the end it is moved toward.
            Motion::Left if !extend && !selected.is_empty() => selected.start,
            Motion::Right if !extend && !selected.is_empty() => selected.end,
            _ => self.reach(motion),
        };
        self.move_to(position, extend);
    }

    /// Deletes what is selected, or else up to where a motion leads.
    pub fn delete(&mut self, motion: Motion) {
        if self.selected().is_empty() {
            self.cursor = self.reach(motion);
        }
        self.insert("");
    }

    /// Replaces what is selected.
    pub fn insert(&mut self, new: &str) {
        self.replace(self.selected(), new);
    }

    pub fn replace(&mut self, range: Range<usize>, new: &str) {
        // There is only one line.
        let new = new.replace(['\n', '\r'], " ");
        let start = self.whole(range.start);
        let end = self.whole(range.end).max(start);
        self.text.replace_range(start..end, &new);
        self.move_to(start + new.len(), false);
    }

    fn reach(&self, motion: Motion) -> usize {
        let (before, after) = self.text.split_at(self.cursor);
        match motion {
            Motion::Left => before
                .grapheme_indices(true)
                .next_back()
                .map_or(0, |(index, _)| index),
            Motion::Right => after
                .graphemes(true)
                .next()
                .map_or(self.cursor, |it| self.cursor + it.len()),
            Motion::WordLeft => before
                .unicode_word_indices()
                .next_back()
                .map_or(0, |(index, _)| index),
            Motion::WordRight => after
                .unicode_word_indices()
                .next()
                .map_or(self.text.len(), |(index, word)| {
                    self.cursor + index + word.len()
                }),
            Motion::Start => 0,
            Motion::End => self.text.len(),
        }
    }

    /// The nearest position at or before this one that isn't inside a character.
    fn whole(&self, position: usize) -> usize {
        self.text.floor_char_boundary(position)
    }

    /// The platform counts in UTF-16.
    pub fn to_utf16(&self, range: Range<usize>) -> Range<usize> {
        let count = |end: usize| self.text[..self.whole(end)].encode_utf16().count();
        count(range.start)..count(range.end)
    }

    pub fn bytes_at(&self, range: Range<usize>) -> Range<usize> {
        let find = |wanted: usize| {
            let mut count = 0;
            for (index, character) in self.text.char_indices() {
                if count >= wanted {
                    return index;
                }
                count += character.len_utf16();
            }
            self.text.len()
        };
        find(range.start)..find(range.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str, position: usize) -> EditText {
        let mut edit = EditText::new(text.into());
        edit.move_to(position, false);
        edit
    }

    #[test]
    fn typing_replaces_what_is_selected() {
        let mut edit = EditText::new("old".into());
        edit.insert("new");
        edit.insert("er");
        assert_eq!((edit.as_str(), edit.cursor()), ("newer", 5));
        edit.select(3..5);
        edit.insert("\nline");
        assert_eq!(edit.as_str(), "new line");
    }

    #[test]
    fn moving_by_character_word_and_line() {
        for (from, motion, to) in [
            (5, Motion::Left, 4),
            (0, Motion::Left, 0),
            (0, Motion::Right, 1),
            (12, Motion::Right, 12),
            (12, Motion::WordLeft, 8),
            (8, Motion::WordLeft, 4),
            (4, Motion::WordRight, 7),
            (7, Motion::WordRight, 12),
            (12, Motion::WordRight, 12),
            (6, Motion::Start, 0),
            (6, Motion::End, 12),
        ] {
            let mut edit = at("one two more", from);
            edit.go(motion, false);
            assert_eq!(edit.cursor(), to, "{motion:?} from {from}");
            assert!(edit.selected().is_empty());
        }
    }

    #[test]
    fn characters_are_never_split() {
        let text = "ae\u{301}👩‍👧b";
        let mut edit = at(text, 1);
        edit.go(Motion::Right, false);
        assert_eq!(edit.cursor(), 4);
        edit.go(Motion::Right, true);
        assert_eq!(edit.selected_text(), "👩‍👧");
        edit.delete(Motion::Left);
        assert_eq!(edit.as_str(), "ae\u{301}b");
        edit.move_to(3, false);
        assert!(edit.as_str().is_char_boundary(edit.cursor()));
    }

    #[test]
    fn selecting_extends_and_collapses() {
        let mut edit = at("abcdef", 3);
        edit.go(Motion::Left, true);
        edit.go(Motion::Left, true);
        assert_eq!((edit.selected(), edit.is_reversed()), (1..3, true));
        let mut right = edit.clone();
        right.go(Motion::Right, false);
        assert_eq!(right.cursor(), 3);
        edit.go(Motion::Left, false);
        assert_eq!((edit.cursor(), edit.selected().len()), (1, 0));
    }

    #[test]
    fn deleting() {
        for (motion, left) in [
            (Motion::Left, "one tw more"),
            (Motion::Right, "one twomore"),
            (Motion::WordLeft, "one  more"),
            (Motion::Start, " more"),
            (Motion::End, "one two"),
        ] {
            let mut edit = at("one two more", 7);
            edit.delete(motion);
            assert_eq!(edit.as_str(), left, "{motion:?}");
        }
        let mut edit = at("abc", 0);
        edit.delete(Motion::Left);
        assert_eq!(edit.as_str(), "abc");
        edit.select_all();
        edit.delete(Motion::Right);
        assert_eq!(edit.as_str(), "");
    }

    #[test]
    fn utf16_positions() {
        let edit = at("é👧x", 0);
        assert_eq!(edit.to_utf16(2..6), 1..3);
        assert_eq!(edit.bytes_at(1..3), 2..6);
        assert_eq!(edit.bytes_at(3..99), 6..7);
    }
}
