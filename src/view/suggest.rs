//! The rest of an earlier command, shown faintly after what is typed.
//!
//! The shell knows nothing of it until it is accepted, and then gets it as if it was typed.

use std::time::{Duration, Instant};

use alacritty_terminal::vte::ansi::CursorShape;
use gpui::{
    Context, IntoElement, KeyDownEvent, Modifiers, MouseButton, ParentElement, Pixels, Point,
    Styled, div, prelude::*, px,
};
use unicode_width::UnicodeWidthChar;

use super::TerminalView;
use crate::element::GridLayout;
use crate::frame::{Frame, Span, TextStyle};
use crate::history;
use crate::keys;
use crate::screen::suggest::Typed;
use crate::settings::{self, AcceptKey};

/// How long the shell can take to show what was typed before we go by the screen again.
const PATIENCE: Duration = Duration::from_millis(250);

/// How many cells to leave for the key beside a suggestion.
const HINT_CELLS: usize = 6;

const BACKSPACE: u8 = 0x7f;

#[derive(Default)]
pub(super) struct Suggesting {
    /// The last line that was looked up, and the command that goes on from it.
    found: Option<(String, Option<String>)>,
    shown: Option<Shown>,
    /// A line to suggest nothing for, as it was turned down.
    dismissed: Option<String>,
    sent: Option<Sent>,
    /// Whether the shell makes suggestions of its own. Two would be one too many.
    shell_does: bool,
}

struct Shown {
    command: String,
    /// Where the key goes, from the top left of the view.
    hint: Option<Point<Pixels>>,
}

/// What was typed since the screen was last known to be up to date.
struct Sent {
    /// What the line will be, unless there is no telling.
    line: Option<String>,
    at: Instant,
}

impl TerminalView {
    /// Adds a suggestion to what is about to be drawn, if there is one to make.
    pub(super) fn suggest(
        &mut self,
        frame: &mut Frame,
        layout: GridLayout,
        focused: bool,
        cx: &mut Context<Self>,
    ) {
        self.suggesting.shown = None;
        let chosen = settings::current(cx);
        let wanted = focused && chosen.history && chosen.suggestions;
        if !wanted || self.recall.is_some() || !self.composing.is_empty() {
            return;
        }
        let Some(typed) = self.typed_to_cursor() else {
            return;
        };
        if let Some(sent) = &self.suggesting.sent
            && sent.line.as_ref() == Some(&typed.line)
        {
            self.suggesting.sent = None;
        }
        if typed.line.is_empty() || self.suggesting.dismissed.as_ref() == Some(&typed.line) {
            return;
        }
        self.suggesting.dismissed = None;
        let Some(command) = self.continuation(&typed.line, cx) else {
            return;
        };

        let background = frame.background;
        let Some(block) = frame.prompt.as_mut().or(frame.blocks.last_mut()) else {
            return;
        };
        let Some(cursor) = block.cursor.filter(|_| typed.room > 0) else {
            return;
        };
        let mut width = 0;
        for (offset, character, columns) in fit(&command[typed.line.len()..], typed.room) {
            width = offset + columns;
            if character == ' ' {
                continue;
            }
            let is_under_cursor = offset == 0 && cursor.shape == CursorShape::Block;
            block.spans.push(Span {
                line: cursor.line,
                column: cursor.column + offset,
                text: character.into(),
                style: TextStyle {
                    color: if is_under_cursor {
                        background
                    } else {
                        self.palette.muted
                    },
                    bold: false,
                    italic: false,
                    underline: None,
                    strikeout: false,
                },
            });
        }
        let has_room = chosen.suggestion_hint && width + 1 + HINT_CELLS <= typed.room;
        let hint = has_room.then(|| {
            let cell = layout.cells(block, cursor.line, cursor.column + width + 1, 1);
            cell.origin - layout.bounds.origin
        });
        self.suggesting.shown = Some(Shown { command, hint });
    }

    fn typed_to_cursor(&mut self) -> Option<Typed> {
        let screen = self.session.screen.lock();
        self.suggesting.shell_does |= screen.shell_suggests();
        if self.suggesting.shell_does {
            return None;
        }
        screen.typed_to_cursor()
    }

    /// The command that goes on from a line. It is looked up once, not each time that is drawn.
    fn continuation(&mut self, line: &str, cx: &mut Context<Self>) -> Option<String> {
        if let Some((known, command)) = &self.suggesting.found
            && known == line
        {
            return command.clone();
        }
        let command = history::continuing(line, cx);
        self.suggesting.found = Some((line.to_owned(), command.clone()));
        command
    }

    /// The line as it is, or will be once the shell has caught up.
    fn line(&mut self, cx: &mut Context<Self>) -> Option<String> {
        let now = cx.background_executor().now();
        match &self.suggesting.sent {
            Some(sent) if now.duration_since(sent.at) < PATIENCE => sent.line.clone(),
            _ => self.typed_to_cursor().map(|typed| typed.line),
        }
    }

    /// Works out what the line will be from what is about to be sent.
    pub(super) fn expect(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        let line = self.line(cx).and_then(|line| after_typing(line, bytes));
        self.suggesting.sent = Some(Sent {
            line,
            at: cx.background_executor().now(),
        });
    }

    /// Handles a key for the suggestion, returning whether it was one.
    pub(super) fn suggestion_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        if self.suggesting.shown.is_none() {
            return false;
        }
        let (key, modifiers) = (event.keystroke.key.as_str(), event.keystroke.modifiers);
        let plain = !modifiers.modified();
        let accept = settings::current(cx).accept_key;
        // So that Tab can still be the shell's. Otherwise nothing is in the way, and Escape has
        // uses in vi mode.
        if plain && key == "escape" && accept == AcceptKey::Tab {
            let found = self.suggesting.found.as_ref();
            self.suggesting.dismissed = found.map(|(line, _)| line.clone());
            self.suggesting.shown = None;
            cx.notify();
            return true;
        }
        let by_word = if cfg!(target_os = "macos") {
            Modifiers::alt()
        } else {
            Modifiers::control()
        };
        if plain && (key == accept.key() || key == "end") {
            self.accept_suggestion(false, cx)
        } else if key == "right" && modifiers == by_word {
            self.accept_suggestion(true, cx)
        } else {
            false
        }
    }

    /// Types the rest of the suggestion, or its next word. It may no longer go on from what has
    /// been typed.
    fn accept_suggestion(&mut self, only_a_word: bool, cx: &mut Context<Self>) -> bool {
        let Some(shown) = self.suggesting.shown.take() else {
            return false;
        };
        let line = self.line(cx);
        let rest = line.as_ref().and_then(|line| {
            let rest = shown.command.strip_prefix(line.as_str())?;
            let rest = if only_a_word { first_word(rest) } else { rest };
            (!rest.is_empty()).then(|| rest.to_owned())
        });
        let (Some(line), Some(rest)) = (line, rest) else {
            return false;
        };
        let keys = keys::replace_line("", &rest, self.mode());
        self.type_bytes(keys, cx);
        self.suggesting.sent = Some(Sent {
            line: Some(line + &rest),
            at: cx.background_executor().now(),
        });
        true
    }

    /// The key that accepts the suggestion, which can also be clicked.
    pub(super) fn render_suggestion_hint(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let at = self.suggesting.shown.as_ref()?.hint?;
        let height = self.layout?.cell.height;
        let muted = self.color(self.palette.muted);
        let text = self.color(self.palette.text);
        Some(
            div()
                .id("suggestion-hint")
                .debug_selector(|| "suggestion-hint".into())
                .occlude()
                .absolute()
                .left(at.x)
                .top(at.y)
                .h(height)
                .flex()
                .items_center()
                .px(px(6.0))
                .rounded_sm()
                .border_1()
                .border_color(self.palette.faint())
                .text_size(px(11.0))
                .text_color(muted)
                .cursor_pointer()
                .hover(move |style| style.text_color(text))
                .child(settings::current(cx).accept_key.label())
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .on_click(cx.listener(|view, _, _, cx| {
                    view.accept_suggestion(false, cx);
                })),
        )
    }
}

/// What a line becomes, if that is simple enough to tell.
fn after_typing(mut line: String, bytes: &[u8]) -> Option<String> {
    if bytes == [BACKSPACE] {
        line.pop();
        return Some(line);
    }
    let text = std::str::from_utf8(bytes).ok()?;
    (!text.contains(char::is_control)).then(|| line + text)
}

/// The next word, with the blanks before it.
fn first_word(text: &str) -> &str {
    let start = text.len() - text.trim_start().len();
    let word = text[start..].find(char::is_whitespace);
    word.map_or(text, |length| &text[..start + length])
}

/// Each character with the column it goes in and how many it takes, cut short to fit the room.
fn fit(text: &str, room: usize) -> Vec<(usize, char, usize)> {
    let mut column = 0;
    let mut placed = Vec::new();
    for character in text.chars() {
        // Accents by themselves have no cell to go in here. They are still typed.
        let columns = character.width().unwrap_or(0);
        if columns == 0 {
            continue;
        }
        placed.push((column, character, columns));
        column += columns;
    }
    if column <= room {
        return placed;
    }
    placed.retain(|(column, _, columns)| column + columns < room);
    if room > 0 {
        let end = placed
            .last()
            .map_or(0, |(column, _, columns)| column + columns);
        placed.push((end, '…', 1));
    }
    placed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_is_followed_while_it_is_plain() {
        let after = |line: &str, bytes: &[u8]| after_typing(line.into(), bytes);
        assert_eq!(after("l", b"s").as_deref(), Some("ls"));
        assert_eq!(after("", "é漢".as_bytes()).as_deref(), Some("é漢"));
        assert_eq!(after("né", b"\x7f").as_deref(), Some("n"));
        assert_eq!(after("", b"\x7f").as_deref(), Some(""));
        for keys in [&b"\x17"[..], b"\r", b"\x1b[D", b"\t", b"\xff"] {
            assert_eq!(after("ls", keys), None, "{keys:?}");
        }
    }

    #[test]
    fn a_word_comes_with_the_blanks_before_it() {
        assert_eq!(first_word("tus --short"), "tus");
        assert_eq!(first_word("  --short -b"), "  --short");
        assert_eq!(first_word(" -l"), " -l");
        assert_eq!(first_word(""), "");
    }

    #[test]
    fn it_is_cut_short_to_fit() {
        let shown = |text, room| {
            let placed = fit(text, room);
            let text: String = placed.iter().map(|(_, character, _)| character).collect();
            let width = placed
                .last()
                .map_or(0, |(column, _, columns)| column + columns);
            assert!(width <= room, "{text:?} in {room}");
            text
        };
        assert_eq!(shown("abc", 3), "abc");
        assert_eq!(shown("abcd", 3), "ab…");
        assert_eq!(shown("漢字", 4), "漢字");
        assert_eq!(shown("漢字", 3), "漢…");
        assert_eq!(shown("ab", 1), "…");
        assert_eq!(shown("ab", 0), "");
    }
}
