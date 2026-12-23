//! Blocks from real shells, with startup files like people have.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use alacritty_terminal::term::TermMode;
use terminal::palette::Palette;
use terminal::screen::rows;
use terminal::screen::selection::{Spot, Unit};
use terminal::session::{GridSize, Session, SessionEvent, SessionOptions};

mod bash;
mod fish;
mod zsh;

const TIMEOUT: Duration = Duration::from_secs(10);

struct Shell {
    session: Session,
    _events: async_channel::Receiver<SessionEvent>,
    home: PathBuf,
    /// What every prompt ends with.
    sign: char,
}

impl Shell {
    /// Starts a shell with a home folder holding these files, and waits for its prompt. `$HOME` in
    /// the environment is that folder.
    fn start(
        name: &str,
        command: (String, Vec<String>),
        files: &[(&str, &str)],
        env: &[(&str, &str)],
        sign: char,
    ) -> Self {
        let home = std::env::temp_dir().join(format!("terminal-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        write_files(&home, files);
        let env = [("HOME", "$HOME")].iter().chain(env);
        let env: HashMap<_, _> = env
            .map(|(name, value)| {
                let value = value.replace("$HOME", &home.display().to_string());
                (name.to_string(), value)
            })
            .collect();
        let options = SessionOptions {
            command: Some(command),
            working_directory: Some("/".into()),
            env,
            before: None,
        };
        let size = GridSize {
            columns: 60,
            lines: 12,
            cell_width: 8,
            cell_height: 16,
        };
        let palette = Arc::new(Palette::solarized_dark());
        let (session, events) = Session::spawn(options, size, palette).unwrap();
        let mut shell = Self {
            session,
            _events: events,
            home,
            sign,
        };
        shell.wait("prompt", Self::is_at_prompt);
        shell
    }

    fn is_at_prompt(&self) -> bool {
        self.last().ends_with(self.sign)
    }

    fn blocks(&self) -> Vec<(Option<String>, String, Option<i32>)> {
        let screen = self.session.screen.lock();
        (0..screen.count() - 1)
            .map(|index| {
                let block = screen.block(index);
                (block.info.command.clone(), block.output(), block.info.exit)
            })
            .collect()
    }

    /// The text of the block in progress.
    fn last(&self) -> String {
        let screen = self.session.screen.lock();
        let block = screen.block(screen.count() - 1);
        let text = rows::text(block.grid, (0, 0), (block.rows - 1, usize::MAX));
        text.trim_end().to_owned()
    }

    #[track_caller]
    fn wait(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + TIMEOUT;
        while !done(self) {
            let (blocks, last) = (self.blocks(), self.last());
            assert!(
                Instant::now() < deadline,
                "no {what}; blocks: {blocks:#?}\nlast: {last:?}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn write(&self, keys: impl Into<Vec<u8>>) {
        self.session.write(keys.into());
    }

    /// Runs a command and returns what its block printed and how it exited.
    #[track_caller]
    fn run(&mut self, command: &str) -> (String, Option<i32>) {
        let before = self.blocks().len();
        self.write(format!("{command}\r"));
        self.wait(command, |shell| {
            shell.blocks().len() > before && shell.is_at_prompt()
        });
        let (recorded, output, exit) = self.blocks().pop().unwrap();
        assert_eq!(recorded.as_deref(), Some(command));
        (output, exit)
    }

    /// Types at the prompt and waits for it to show.
    #[track_caller]
    fn type_at(&mut self, keys: impl Into<Vec<u8>>, shown: &str) {
        self.write(keys);
        self.wait(shown, |shell| shell.last().ends_with(shown));
    }

    /// The place of some text in the block in progress.
    fn find(&self, text: &str) -> Spot {
        let screen = self.session.screen.lock();
        let block = screen.block(screen.count() - 1);
        let row = |row| rows::text(block.grid, (row, 0), (row, usize::MAX));
        let (row, column) = (0..block.rows)
            .find_map(|index| Some((index, row(index).find(text)?)))
            .unwrap();
        Spot {
            block: block.id,
            row,
            column,
            right_half: false,
        }
    }

    /// Checks that the text at the prompt can be clicked in, and changed in part and as a whole.
    #[track_caller]
    fn check_editing(&mut self) {
        let before = self.blocks().len();
        let line = |text: &str| format!("{} {text}", self.sign);
        let lines = ["this is a", "this Xis a", "this was", ""].map(|part| match part {
            "" => line("echo new"),
            part => line(&format!("echo {part} test")),
        });
        self.type_at("echo this is a test", &lines[0]);
        let at = self.find("is a");
        let keys = self.session.screen.lock().move_cursor(at);
        let keys = keys.expect("the prompt says where it ends");
        self.type_at([&keys[..], b"X"].concat(), &lines[1]);

        let (from, to) = (self.find("Xis"), self.find(" test"));
        let erase = {
            let mut screen = self.session.screen.lock();
            screen.select(Unit::Character, from);
            screen.extend_selection(to);
            screen.erase_selected().unwrap()
        };
        self.type_at([&erase[..], b"was"].concat(), &lines[2]);

        let erase = {
            let mut screen = self.session.screen.lock();
            assert!(screen.select_input());
            screen.erase_selected().unwrap()
        };
        self.type_at([&erase[..], b"echo new"].concat(), &lines[3]);
        self.write("\r");
        self.wait("output", |shell| shell.blocks().len() == before + 1);
        assert_eq!(self.blocks()[before].1, "new");
    }

    /// Checks that prompts say where they are and which branch that is on.
    #[track_caller]
    fn check_whereabouts(&mut self) {
        let home = self.home.canonicalize().unwrap();
        let files = [
            ("repo/.git/HEAD", "ref: refs/heads/me/fix\n"),
            ("repo/a b;c/é/file", ""),
            ("plain/file", ""),
        ];
        write_files(&home, &files);
        for (folder, branch) in [
            ("repo", Some("me/fix")),
            ("repo/a b;c/é", Some("me/fix")),
            ("plain", None),
        ] {
            let folder = home.join(folder).display().to_string();
            assert_eq!(self.run(&format!("cd '{folder}'")).1, Some(0));
            let screen = self.session.screen.lock();
            let whereabouts = &screen.block(screen.count() - 1).info.whereabouts;
            assert_eq!(whereabouts.folder.as_ref(), Some(&folder));
            assert_eq!(whereabouts.branch.as_deref(), branch, "{folder}");
        }
    }

    /// The commands that have started since the last time.
    fn started(&self) -> Vec<String> {
        let started = self.session.screen.lock().take_started().into_iter();
        started.map(|entry| entry.command).collect()
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

fn write_files(home: &Path, files: &[(&str, &str)]) {
    for (file, text) in files {
        let file = home.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
}
