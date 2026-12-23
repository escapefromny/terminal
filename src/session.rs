//! One shell: its emulator state, its PTY thread, and the events the UI needs to act on.

use std::borrow::Cow;
use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::tty::{self, Options, Shell};
use alacritty_terminal::vte::ansi::{CursorStyle, Rgb};

use crate::palette::Palette;
use crate::pty_loop::{self, PtySender};
use crate::screen::Screen;
use crate::shell_integration;

/// The size of a terminal, in cells and in pixels per cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridSize {
    pub columns: usize,
    pub lines: usize,
    pub cell_width: u16,
    pub cell_height: u16,
}

impl GridSize {
    /// Fits a grid into an area. alacritty can't represent less than two columns by one line.
    pub fn fit(width: f32, height: f32, cell_width: f32, cell_height: f32) -> Self {
        Self {
            columns: ((width / cell_width).floor() as usize).clamp(2, u16::MAX as usize),
            lines: ((height / cell_height).floor() as usize).clamp(1, u16::MAX as usize),
            cell_width: cell_width.round() as u16,
            cell_height: cell_height.round() as u16,
        }
    }
}

impl Dimensions for GridSize {
    fn total_lines(&self) -> usize {
        self.lines
    }

    fn screen_lines(&self) -> usize {
        self.lines
    }

    fn columns(&self) -> usize {
        self.columns
    }
}

impl From<GridSize> for WindowSize {
    fn from(size: GridSize) -> Self {
        Self {
            num_lines: size.lines as u16,
            num_cols: size.columns as u16,
            cell_width: size.cell_width,
            cell_height: size.cell_height,
        }
    }
}

/// Something a session needs the UI to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionEvent {
    /// The grid changed. Sent once until [`Session::begin_frame`] is called.
    Changed,
    /// The title changed; `None` goes back to the default.
    Title(Option<String>),
    /// A program copied text with OSC 52.
    Copy(String),
    Bell,
    /// The shell is gone. Always the last event.
    Exited,
}

/// Receives the emulator's events on whichever thread raised them. Replies to the program go
/// straight back to the PTY; the rest goes to the UI.
#[derive(Clone)]
pub struct Listener {
    pty: PtySender,
    events: async_channel::Sender<SessionEvent>,
    change_pending: Arc<AtomicBool>,
    palette: Arc<FairMutex<Arc<Palette>>>,
    size: Arc<FairMutex<GridSize>>,
}

impl Listener {
    fn emit(&self, event: SessionEvent) {
        // This only fails once the UI side has been dropped, when nobody is left to tell.
        let _ = self.events.try_send(event);
    }

    fn reply(&self, text: String) {
        self.pty.input(text.into_bytes());
    }
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        match event {
            Event::Wakeup => {
                if !self.change_pending.swap(true, Ordering::AcqRel) {
                    self.emit(SessionEvent::Changed);
                }
            }
            Event::Title(title) => self.emit(SessionEvent::Title(Some(title))),
            Event::ResetTitle => self.emit(SessionEvent::Title(None)),
            Event::ClipboardStore(_, text) => self.emit(SessionEvent::Copy(text)),
            Event::Bell => self.emit(SessionEvent::Bell),
            Event::Exit => self.emit(SessionEvent::Exited),
            Event::PtyWrite(text) => self.reply(text),
            Event::ColorRequest(index, format) => {
                let color = self.palette.lock().indexed(index);
                self.reply(format(Rgb {
                    r: color.r,
                    g: color.g,
                    b: color.b,
                }));
            }
            Event::TextAreaSizeRequest(format) => {
                let size = *self.size.lock();
                self.reply(format(size.into()));
            }
            // OSC 52 reads stay off (alacritty's default): any program, including one at the far
            // end of an ssh connection, could otherwise read the clipboard.
            Event::ClipboardLoad(..)
            | Event::MouseCursorDirty
            | Event::CursorBlinkingChange
            | Event::ChildExit(_) => {}
        }
    }
}

/// Held while starting a shell. macOS can't create a pipe that is already close-on-exec, so a shell
/// started at the same moment as another can inherit the pipe that reports whether the other one
/// started, and that start then blocks until this shell exits.
static SPAWNING: Mutex<()> = Mutex::new(());

/// How to start a session.
#[derive(Clone, Debug, Default)]
pub struct SessionOptions {
    /// Program and arguments. `None` starts the user's login shell.
    pub command: Option<(String, Vec<String>)>,
    pub working_directory: Option<PathBuf>,
    /// Added to the environment this process has.
    pub env: HashMap<String, String>,
    /// What a terminal showed before, as [`Screen::record`] writes it, and what to say after it.
    pub before: Option<(String, String)>,
}

/// The screen of a running session.
pub type SessionScreen = Screen<Listener>;

pub struct Session {
    pub screen: Arc<FairMutex<SessionScreen>>,
    pty: PtySender,
    change_pending: Arc<AtomicBool>,
    size: Arc<FairMutex<GridSize>>,
    palette: Arc<FairMutex<Arc<Palette>>>,
}

impl Session {
    /// Starts the shell. Events arrive on the returned channel until [`SessionEvent::Exited`].
    pub fn spawn(
        options: SessionOptions,
        size: GridSize,
        palette: Arc<Palette>,
    ) -> io::Result<(Self, async_channel::Receiver<SessionEvent>)> {
        let variable =
            |name: &str| (options.env.get(name).cloned()).or_else(|| std::env::var(name).ok());
        let shell = match &options.command {
            Some((program, _)) => Some(program.clone()),
            None => variable("SHELL"),
        };
        let mut env = environment(variable("LANG").is_some());
        let zdotdir = variable("ZDOTDIR");
        if let Some(folder) = &options.working_directory {
            // How the shell knows which symlinks led there. It checks this before believing it.
            env.insert("PWD".into(), folder.display().to_string());
        }
        env.extend(options.env);
        env.extend(shell_integration::environment(
            shell.as_deref(),
            zdotdir.as_deref(),
        ));
        let before = options.before;
        let options = Options {
            shell: options
                .command
                .or_else(|| shell_integration::command(shell.as_deref()))
                .map(|(program, args)| Shell::new(program, args)),
            working_directory: options.working_directory,
            drain_on_exit: true,
            env,
        };
        let pty = {
            let _guard = SPAWNING.lock().unwrap_or_else(PoisonError::into_inner);
            tty::new(&options, size.into(), 0)?
        };

        let (sender, receiver) = pty_loop::channel()?;
        let (events, events_rx) = async_channel::unbounded();
        let change_pending = Arc::new(AtomicBool::new(false));
        let palette = Arc::new(FairMutex::new(palette));
        let size_cell = Arc::new(FairMutex::new(size));
        let listener = Listener {
            pty: sender.clone(),
            events,
            change_pending: change_pending.clone(),
            palette: palette.clone(),
            size: size_cell.clone(),
        };
        let mut screen = Screen::new(&size, listener.clone());
        if let Some((recording, note)) = &before {
            screen.play(recording, note);
        }
        let screen = Arc::new(FairMutex::new(screen));
        pty_loop::spawn(receiver, pty, screen.clone(), listener)?;

        Ok((
            Self {
                screen,
                pty: sender,
                change_pending,
                size: size_cell,
                palette,
            },
            events_rx,
        ))
    }

    /// Changes the colors that programs asking for them are told.
    pub fn set_palette(&self, palette: Arc<Palette>) {
        *self.palette.lock() = palette;
    }

    pub fn set_cursor(&self, cursor: CursorStyle) {
        self.screen.lock().set_cursor(cursor);
    }

    /// Call before reading the grid for a frame, so that any later change is announced again.
    pub fn begin_frame(&self) {
        self.change_pending.store(false, Ordering::Release);
    }

    pub fn write(&self, bytes: impl Into<Cow<'static, [u8]>>) {
        self.pty.input(bytes);
    }

    pub fn size(&self) -> GridSize {
        *self.size.lock()
    }

    pub fn resize(&self, size: GridSize) {
        {
            let mut current = self.size.lock();
            if *current == size {
                return;
            }
            *current = size;
        }
        self.screen.lock().resize(size);
        self.pty.resize(size.into());
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // The PTY thread hangs up the shell and reaps it, so closing a tab never blocks the UI.
        self.pty.shutdown();
    }
}

fn environment(has_lang: bool) -> HashMap<String, String> {
    let mut env = HashMap::from([
        // alacritty's own terminfo entry is rarely installed on machines you ssh into.
        ("TERM".to_owned(), "xterm-256color".to_owned()),
        ("COLORTERM".to_owned(), "truecolor".to_owned()),
        // Without these, a shell started from another terminal thinks it is still in that one.
        ("TERM_PROGRAM".to_owned(), env!("CARGO_PKG_NAME").to_owned()),
        (
            "TERM_PROGRAM_VERSION".to_owned(),
            env!("CARGO_PKG_VERSION").to_owned(),
        ),
    ]);
    // Apps launched from Finder get no locale, and zsh then prints prompt glyphs as escapes.
    if !has_lang {
        env.insert("LANG".to_owned(), "en_US.UTF-8".to_owned());
    }
    env
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_fits_whole_cells_only() {
        let size = GridSize::fit(805.0, 399.0, 8.0, 16.0);
        assert_eq!((size.columns, size.lines), (100, 24));
        assert_eq!((size.cell_width, size.cell_height), (8, 16));
    }

    #[test]
    fn grid_never_collapses() {
        for (width, height) in [(0.0, 0.0), (-50.0, -50.0), (1.0, 1.0)] {
            let size = GridSize::fit(width, height, 8.0, 16.0);
            assert_eq!((size.columns, size.lines), (2, 1));
        }
    }

    #[test]
    fn environment_identifies_this_terminal() {
        let env = environment(true);
        assert_eq!(env["TERM"], "xterm-256color");
        assert_eq!(env["COLORTERM"], "truecolor");
        assert_eq!(env["TERM_PROGRAM"], "terminal");
        assert!(!env.contains_key("LANG"));
    }

    #[test]
    fn environment_supplies_a_missing_locale() {
        assert_eq!(environment(false)["LANG"], "en_US.UTF-8");
    }
}
