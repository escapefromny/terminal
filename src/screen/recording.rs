//! Writes blocks down as the output that would make them again, and plays that back.
//!
//! What comes back goes through the same emulator as a shell's output does, so it wraps to the width
//! there is now and takes the colors of the theme there is now.

use std::fmt::Write;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Grid;
use alacritty_terminal::index::Column;
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::vte::ansi::{Color, NamedColor};

use super::{Block, Screen, rows};
use crate::feed::Feed;
use crate::marks::percent_encode;

impl<L: EventListener> Screen<L> {
    /// The newest blocks, down to a number of rows, and what a running command has printed so far.
    pub fn record(&self, most: usize) -> String {
        let is_running = !self.at_prompt && !self.is_full_screen() && self.live.command.is_some();
        let count = self.finished.len() + usize::from(is_running);
        let mut left = most;
        let mut blocks = Vec::new();
        for index in (0..count).rev() {
            if left == 0 {
                break;
            }
            let block = self.block(index);
            blocks.push(record(&block, left));
            left = left.saturating_sub(block.rows);
        }
        blocks.reverse();
        blocks.concat()
    }

    /// Makes the blocks of a recording, followed by a line that sets them apart from new ones. Only
    /// for a screen that has shown nothing yet.
    pub fn play(&mut self, recording: &str, note: &str) {
        self.is_playing = true;
        let mut feed = Feed::default();
        feed.write(self, recording.as_bytes());
        self.finish_block();
        // Nothing new since the last time says so already.
        if self.finished.back().is_some_and(|block| !block.info.note) {
            feed.write(self, format!("{NOTE}{note}").as_bytes());
            self.finish_block();
        }
        // The shell starts out with a style of its own.
        feed.write(self, b"\x1b[0m");
        // None of it happened now.
        self.is_playing = false;
        self.started.clear();
        self.at_prompt = false;
        self.input_start = None;
    }
}

const NOTE: &str = "\x1b]7133;note\x07\x1b[2m";

fn record(block: &Block, most: usize) -> String {
    let info = block.info;
    let mut text = String::new();
    if info.note {
        text.push_str("\x1b]7133;note\x07");
    } else {
        let encode = |text: &Option<String>| percent_encode(text.as_deref().unwrap_or_default());
        let (folder, branch) = (&info.whereabouts.folder, &info.whereabouts.branch);
        let (folder, branch) = (encode(folder), encode(branch));
        _ = write!(text, "\x1b]133;A;cwd={folder};branch={branch}\x07");
    }

    // The command always stays, and then as much of the end of its output as there is room for.
    let command_rows = info.output_row.min(block.rows);
    write_rows(&mut text, block.grid, 0, command_rows);
    if let Some(command) = &info.command {
        let command = percent_encode(command);
        _ = write!(text, "\x1b]133;C;cmdline_url={command}\x07");
    }
    let room = most.saturating_sub(command_rows).max(1);
    let first = block.rows.saturating_sub(room).max(command_rows);
    write_rows(&mut text, block.grid, first, block.rows);
    if let Some(exit) = info.exit {
        _ = write!(text, "\x1b]133;D;{exit}\x07");
    }
    text
}

fn write_rows(text: &mut String, grid: &Grid<Cell>, from: usize, to: usize) {
    let mut style = Style::default();
    for index in from..to {
        let cells = rows::row(grid, index);
        let continues = rows::wraps(grid, index);
        let mut tab_until = 0;
        for column in 0..rows::length(grid, index) {
            let cell = &cells[Column(column)];
            let spacers = Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER;
            if cell.flags.intersects(spacers) || (column < tab_until && cell.c == ' ') {
                continue;
            }
            if cell.c == '\t' {
                tab_until = rows::after_tab(column);
            }
            let next = Style::of(cell);
            if next != style {
                next.write(text);
                style = next;
            }
            text.push(cell.c);
            text.extend(cell.zerowidth().into_iter().flatten());
        }
        if !continues {
            // A background would otherwise fill the start of the next line.
            if style != Style::default() {
                style = Style::default();
                style.write(text);
            }
            text.push_str("\r\n");
        }
    }
}

/// How a cell is drawn, as far as it can be written down.
#[derive(Clone, Copy, PartialEq)]
struct Style {
    foreground: Color,
    background: Color,
    flags: Flags,
}

/// What each flag is in the sequence that sets it.
const CODES: [(Flags, &str); 11] = [
    (Flags::BOLD, "1"),
    (Flags::DIM, "2"),
    (Flags::ITALIC, "3"),
    (Flags::UNDERLINE, "4"),
    (Flags::DOUBLE_UNDERLINE, "4:2"),
    (Flags::UNDERCURL, "4:3"),
    (Flags::DOTTED_UNDERLINE, "4:4"),
    (Flags::DASHED_UNDERLINE, "4:5"),
    (Flags::INVERSE, "7"),
    (Flags::HIDDEN, "8"),
    (Flags::STRIKEOUT, "9"),
];

impl Default for Style {
    fn default() -> Self {
        Self::of(&Cell::default())
    }
}

impl Style {
    fn of(cell: &Cell) -> Self {
        let written = CODES
            .iter()
            .fold(Flags::empty(), |all, (flag, _)| all | *flag);
        Self {
            foreground: cell.fg,
            background: cell.bg,
            flags: cell.flags & written,
        }
    }

    fn write(self, text: &mut String) {
        text.push_str("\x1b[0");
        for (flag, code) in CODES {
            if self.flags.contains(flag) {
                _ = write!(text, ";{code}");
            }
        }
        write_color(text, self.foreground, 30);
        write_color(text, self.background, 40);
        text.push('m');
    }
}

/// `base` is 30 for text and 40 for what is behind it.
fn write_color(text: &mut String, color: Color, base: usize) {
    _ = match color {
        Color::Named(name) => match name as usize {
            index @ 0..8 => write!(text, ";{}", base + index),
            index @ 8..16 => write!(text, ";{}", base + 60 + index - 8),
            // The defaults, which the sequence starts with.
            _ => Ok(()),
        },
        Color::Indexed(index) => write!(text, ";{};5;{index}", base + 8),
        Color::Spec(color) => {
            let (r, g, b) = (color.r, color.g, color.b);
            write!(text, ";{};2;{r};{g};{b}", base + 8)
        }
    };
}

/// So that the names line up with their numbers.
const _: () = assert!(NamedColor::BrightWhite as usize == 15);
