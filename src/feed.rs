//! Takes a program's output to the screen.

use std::time::Instant;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::vte::ansi::Processor;

use crate::marks::Scanner;
use crate::screen::Screen;

#[derive(Default)]
pub struct Feed {
    parser: Processor,
    scanner: Scanner,
}

impl Feed {
    /// Gives output to the emulator, stopping at each mark so the screen is as the mark left it.
    pub fn write<L: EventListener>(&mut self, screen: &mut Screen<L>, mut output: &[u8]) {
        while let Some((end, mark)) = self.scanner.next(output) {
            self.parser.advance(&mut screen.term, &output[..end]);
            if self.held_back() > 0 {
                self.parser.stop_sync(&mut screen.term);
            }
            screen.mark(mark);
            output = &output[end..];
        }
        self.parser.advance(&mut screen.term, output);
        screen.output_written();
    }

    /// How many bytes are waiting for a program to finish a synchronized update.
    pub fn held_back(&self) -> usize {
        self.parser.sync_bytes_count()
    }

    /// When to stop waiting for it.
    pub fn deadline(&self) -> Option<Instant> {
        self.parser.sync_timeout().sync_timeout()
    }

    pub fn stop_waiting<L: EventListener>(&mut self, screen: &mut Screen<L>) {
        self.parser.stop_sync(&mut screen.term);
        screen.output_written();
    }
}
