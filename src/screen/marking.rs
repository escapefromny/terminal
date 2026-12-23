//! What the marks in a shell's output do to the blocks.

use std::path::Path;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};

use super::Screen;
use crate::git;
use crate::history::{self, Entry};
use crate::marks::Mark;

impl<L: EventListener> Screen<L> {
    /// Acts on something the program sent, once the emulator has processed it.
    pub fn mark(&mut self, mark: Mark) {
        if self.is_full_screen() {
            return;
        }
        match mark {
            Mark::Folder(folder) => self.folder = folder,
            Mark::PromptStart(mut whereabouts) => {
                self.marked = true;
                if !self.is_drawn_again() {
                    self.finish_block();
                }
                if !self.is_playing {
                    let folder = whereabouts.folder.take().or_else(|| self.folder.clone());
                    whereabouts.branch = whereabouts
                        .branch
                        .or_else(|| git::branch(Path::new(folder.as_ref()?)));
                    whereabouts.folder = folder;
                }
                self.at_prompt = true;
                self.input_start = None;
                self.live.whereabouts = whereabouts;
            }
            Mark::Note => {
                self.finish_block();
                self.live.note = true;
            }
            Mark::PromptEnd => {
                let grid = self.term.grid();
                let point = grid.cursor.point;
                let row = grid.history_size() + point.line.0 as usize;
                self.input_start = Some((row, point.column.0));
            }
            Mark::CommandStart { command } => {
                let command = command.or_else(|| self.command_on_screen());
                if let Some(command) = &command {
                    self.started.push(Entry {
                        command: command.clone(),
                        time: Some(history::now()),
                        folder: self.live.whereabouts.folder.clone(),
                    });
                }
                let grid = self.term.grid();
                self.live.command = command;
                self.live.output_row = grid.history_size() + grid.cursor.point.line.0 as usize;
                self.running = true;
                self.at_prompt = false;
            }
            Mark::CommandEnd { exit } => {
                if self.running {
                    self.live.exit = exit;
                    self.running = false;
                }
            }
            Mark::ScreenCleared => {
                // At a prompt, all that was pushed out of view is the prompt being redrawn.
                if self.marked && !self.running {
                    self.term.grid_mut().clear_history();
                    self.input_start = None;
                }
                self.cleared(self.term.grid().history_size());
            }
            Mark::HistoryCleared => {
                self.finished.clear();
                self.live.output_row = 0;
                self.input_start = None;
                self.cleared(0);
            }
        }
    }

    /// Whether a prompt that starts now takes the place of the one there is, as when a shell draws it
    /// again because something in it has changed.
    fn is_drawn_again(&self) -> bool {
        let grid = self.term.grid();
        let start = Point::new(Line(0), Column(0));
        self.at_prompt && grid.history_size() == 0 && grid.cursor.point == start
    }

    pub fn take_started(&mut self) -> Vec<Entry> {
        std::mem::take(&mut self.started)
    }
}
