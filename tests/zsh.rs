//! Blocks from a real zsh, with startup files like people have.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use alacritty_terminal::term::TermMode;
use terminal::palette::Palette;
use terminal::screen::selection::{Spot, Unit};
use terminal::session::{GridSize, Session, SessionEvent, SessionOptions};

const TIMEOUT: Duration = Duration::from_secs(10);

struct Zsh {
    session: Session,
    _events: async_channel::Receiver<SessionEvent>,
    home: PathBuf,
}

impl Zsh {
    /// Starts zsh with a home folder holding these files, and waits for its prompt.
    fn start(name: &str, files: &[(&str, &str)]) -> Self {
        Self::start_with(name, files, HashMap::new())
    }

    fn start_with(name: &str, files: &[(&str, &str)], env: HashMap<String, String>) -> Self {
        let home = std::env::temp_dir().join(format!("terminal-{name}-{}", std::process::id()));
        for (file, text) in files {
            let file = home.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        let mut all = HashMap::from([("HOME".to_owned(), home.display().to_string())]);
        // The tests may themselves run inside something that sets this.
        all.insert("ZDOTDIR".to_owned(), home.display().to_string());
        all.extend(
            env.into_iter()
                .map(|(name, value)| (name, value.replace("$HOME", &home.display().to_string()))),
        );
        let options = SessionOptions {
            command: Some(("/bin/zsh".into(), vec!["-il".into()])),
            working_directory: Some("/".into()),
            env: all,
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
        let mut zsh = Self {
            session,
            _events: events,
            home,
        };
        zsh.wait("prompt", |zsh| zsh.last().ends_with('%'));
        zsh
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
        terminal::screen::rows::text(block.grid, (0, 0), (block.rows - 1, usize::MAX))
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

    /// Runs a command and returns what its block printed and how it exited.
    #[track_caller]
    fn run(&mut self, command: &str) -> (String, Option<i32>) {
        let before = self.blocks().len();
        self.session.write(format!("{command}\r").into_bytes());
        self.wait(command, |zsh| {
            zsh.blocks().len() > before && zsh.last().ends_with('%')
        });
        let (recorded, output, exit) = self.blocks().pop().unwrap();
        assert_eq!(recorded.as_deref(), Some(command));
        (output, exit)
    }
}

impl Drop for Zsh {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

const PLAIN: &[(&str, &str)] = &[(".zshrc", "PS1='%1~ %% '\n")];

#[test]
fn commands_become_blocks() {
    let mut zsh = Zsh::start("plain", PLAIN);
    assert_eq!(zsh.run("echo hello"), ("hello".into(), Some(0)));
    assert_eq!(zsh.run("(exit 3)"), (String::new(), Some(3)));
    assert_eq!(zsh.run("seq 40").0.lines().count(), 40);
}

#[test]
fn awkward_commands_arrive_intact() {
    let mut zsh = Zsh::start("awkward", PLAIN);
    for (command, output) in [
        (
            "echo 'a;b%20c' \"q\" \\\\ $((1+1)) é漢",
            "a;b%20c q \\ 2 é漢",
        ),
        ("printf '%s\\n' '[x]' '{y}' '~' '*'", "[x]\n{y}\n~\n*"),
    ] {
        assert_eq!(zsh.run(command), (output.into(), Some(0)));
    }
}

#[test]
fn output_without_a_final_newline_stays_in_its_block() {
    let mut zsh = Zsh::start("newline", PLAIN);
    let (output, _) = zsh.run("printf partial");
    assert_eq!(output, "partial");
    assert!(zsh.last().starts_with('/'), "{:?}", zsh.last());
}

#[test]
fn the_users_startup_files_all_run() {
    let files = [
        (".zshenv", "seen=env\n"),
        (".zprofile", "seen+=,profile\n"),
        (".zshrc", "seen+=,rc\nPS1='%% '\n"),
        (".zlogin", "seen+=,login\n"),
    ];
    let mut zsh = Zsh::start("files", &files);
    assert_eq!(zsh.run("echo $seen").0, "env,profile,rc,login");
    assert_eq!(zsh.run("echo ${TERMINAL_ZDOTDIR-unset}").0, "unset");
    let home = zsh.home.display().to_string();
    assert_eq!(zsh.run("echo $ZDOTDIR").0.replace('\n', ""), home);
}

#[test]
fn startup_files_can_live_elsewhere() {
    let files = [
        (".zshenv", "ZDOTDIR=$HOME/config\n"),
        ("config/.zshrc", "PS1='moved %% '\n"),
    ];
    let mut zsh = Zsh::start("elsewhere", &files);
    assert!(zsh.last().contains("moved"));
    assert_eq!(zsh.run("echo hi").0, "hi");
}

#[test]
fn other_hooks_keep_working() {
    let rc = r#"
        autoload -Uz add-zsh-hook
        early() { last=$? }
        add-zsh-hook precmd early
        show() { print "hook $last" }
        add-zsh-hook precmd show
        before() { print "before $1" }
        add-zsh-hook preexec before
        PS1='%% '
    "#;
    let mut zsh = Zsh::start("hooks", &[(".zshrc", rc)]);
    // Hooks still see the command's own exit code, and print into the blocks they belong to.
    assert_eq!(zsh.run("(exit 4)"), ("before (exit 4)".into(), Some(4)));
    assert!(zsh.last().starts_with("hook 4\n"), "{:?}", zsh.last());
}

#[test]
fn an_abandoned_command_is_not_a_failure() {
    let mut zsh = Zsh::start("abandoned", PLAIN);
    let before = zsh.blocks().len();
    zsh.session.write(b"never run\x03".to_vec());
    zsh.wait("a new prompt", |zsh| zsh.blocks().len() > before);
    let (command, _, exit) = zsh.blocks().pop().unwrap();
    assert_eq!((command, exit), (None, None));
}

#[test]
fn clearing() {
    let mut zsh = Zsh::start("clear", PLAIN);
    zsh.run("echo one");
    zsh.run("echo two");
    let kept = zsh.blocks().len();
    zsh.session.write(b"\x0c".to_vec());
    zsh.session.write(b"echo three\r".to_vec());
    zsh.wait("three", |zsh| zsh.blocks().len() > kept);
    assert_eq!(zsh.blocks().len(), kept + 1, "ctrl-L keeps earlier blocks");

    zsh.session.write(b"clear\r".to_vec());
    zsh.wait("clear", |zsh| {
        !zsh.blocks().iter().any(|block| block.1 == "three") && zsh.last().ends_with('%')
    });
}

#[test]
fn full_screen_programs_come_and_go() {
    let mut zsh = Zsh::start("fullscreen", PLAIN);
    let mut text = String::new();
    for line in 0..100 {
        text.push_str(&format!("line {line}\n"));
    }
    std::fs::write(zsh.home.join("long.txt"), text).unwrap();
    let before = zsh.blocks().len();
    zsh.session.write(b"less +G ~/long.txt\r".to_vec());
    zsh.wait("less", |zsh| {
        zsh.session.screen.lock().is_full_screen() && zsh.last().contains("line 99")
    });
    zsh.session.write(b"q".to_vec());
    zsh.wait("less to end", |zsh| zsh.blocks().len() > before);
    let (command, output, exit) = zsh.blocks().pop().unwrap();
    assert_eq!(command.as_deref(), Some("less +G ~/long.txt"));
    assert_eq!((output.as_str(), exit), ("", Some(0)));
}

#[test]
fn modes_set_by_zsh_are_there_at_every_prompt() {
    let mut zsh = Zsh::start("modes", PLAIN);
    zsh.run("true");
    zsh.wait("bracketed paste", |zsh| {
        let screen = zsh.session.screen.lock();
        screen.term.mode().contains(TermMode::BRACKETED_PASTE)
    });
}

#[test]
fn a_shell_inside_the_shell_is_one_block() {
    let mut zsh = Zsh::start("nested", PLAIN);
    let before = zsh.blocks().len();
    zsh.session.write(b"zsh -f\r".to_vec());
    zsh.wait("inner prompt", |zsh| zsh.last().matches('%').count() == 2);
    zsh.session.write(b"echo inner\r".to_vec());
    zsh.wait("inner", |zsh| zsh.last().contains("\ninner"));
    assert_eq!(zsh.blocks().len(), before);
    zsh.session.write(b"exit\r".to_vec());
    zsh.wait("the outer prompt", |zsh| zsh.blocks().len() > before);
    assert!(zsh.blocks().pop().unwrap().1.contains("inner"));
}

#[test]
fn prompts_say_where_they_are() {
    let mut zsh = Zsh::start(
        "whereabouts",
        &[
            (".zshrc", "PS1='%% '\n"),
            ("repo/.git/HEAD", "ref: refs/heads/me/fix-%41\n"),
            ("repo/a b;c/file", ""),
            ("repo/.git/worktrees/tree/HEAD", "ref: refs/heads/tree\n"),
            ("tree/.git", "gitdir: ../repo/.git/worktrees/tree\n"),
            ("detached/.git/HEAD", "0123456789abcdef\n"),
            ("reftable/.git/HEAD", "ref: refs/heads/.invalid\n"),
            ("plain/file", ""),
        ],
    );
    let home = zsh.home.canonicalize().unwrap().display().to_string();
    for (folder, branch) in [
        ("repo", Some("me/fix-%41")),
        ("repo/a b;c", Some("me/fix-%41")),
        ("tree", Some("tree")),
        ("detached", None),
        ("reftable", None),
        ("plain", None),
    ] {
        assert_eq!(zsh.run(&format!("cd -P '{home}/{folder}'")).1, Some(0));
        let screen = zsh.session.screen.lock();
        let whereabouts = &screen.block(screen.count() - 1).info.whereabouts;
        assert_eq!(whereabouts.folder, Some(format!("{home}/{folder}")));
        assert_eq!(whereabouts.branch.as_deref(), branch, "{folder}");
    }
}

/// Types at the prompt and waits for it to show.
#[track_caller]
fn type_at(zsh: &mut Zsh, keys: &[u8], shown: &str) {
    zsh.session.write(keys.to_vec());
    zsh.wait(shown, |zsh| zsh.last().ends_with(shown));
}

/// The place of some text in the block in progress.
fn find(zsh: &Zsh, text: &str) -> Spot {
    let screen = zsh.session.screen.lock();
    let block = screen.block(screen.count() - 1);
    let row = |row| terminal::screen::rows::text(block.grid, (row, 0), (row, usize::MAX));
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

#[test]
fn the_line_can_be_edited_with_the_mouse() {
    // One that builds its prompt again each time, after our hook.
    let theme = "build() { PS1='%1~ %% ' }\nautoload -Uz add-zsh-hook\nadd-zsh-hook precmd build\n";
    for (name, zshrc) in [("mouse", PLAIN[0].1), ("mouse-theme", theme)] {
        let mut zsh = Zsh::start(name, &[(".zshrc", zshrc)]);
        // The first prompt is drawn before our hook has gone last.
        zsh.run("true");
        type_at(&mut zsh, b"echo this is a test", "% echo this is a test");

        let at = find(&zsh, "is a");
        let keys = zsh.session.screen.lock().move_cursor(at);
        assert!(keys.is_some(), "{name}: the prompt says where it ends");
        type_at(
            &mut zsh,
            &[&keys.unwrap()[..], b"X"].concat(),
            "% echo this Xis a test",
        );

        let (from, to) = (find(&zsh, "Xis"), find(&zsh, " test"));
        let erase = {
            let mut screen = zsh.session.screen.lock();
            screen.select(Unit::Character, from);
            screen.extend_selection(to);
            screen.erase_selected().unwrap()
        };
        type_at(
            &mut zsh,
            &[&erase[..], b"was"].concat(),
            "% echo this was test",
        );

        let erase = {
            let mut screen = zsh.session.screen.lock();
            assert!(screen.select_input());
            screen.erase_selected().unwrap()
        };
        type_at(&mut zsh, &[&erase[..], b"echo new"].concat(), "% echo new");
        zsh.session.write(b"\r".to_vec());
        zsh.wait("output", |zsh| zsh.blocks().len() == 2);
        assert_eq!(zsh.blocks()[1].1, "new");
    }
}

#[test]
fn a_line_that_wraps_can_be_edited_too() {
    let mut zsh = Zsh::start("mouse-wrap", PLAIN);
    let long = format!("echo {} end", "word ".repeat(20).trim());
    type_at(&mut zsh, long.as_bytes(), &long);
    let at = find(&zsh, "echo");
    let keys = zsh.session.screen.lock().move_cursor(at);
    type_at(
        &mut zsh,
        &[&keys.unwrap()[..], b"X"].concat(),
        &format!("X{long}"),
    );
}

#[test]
fn a_line_can_be_replaced_without_a_trace() {
    use alacritty_terminal::term::cell::Flags;

    let mut zsh = Zsh::start("replace", PLAIN);
    type_at(&mut zsh, "echo é漢".as_bytes(), "echo é漢");
    let replace = |zsh: &mut Zsh, line: &str, text: &str| {
        let mode = *zsh.session.screen.lock().term.mode();
        let keys = terminal::keys::replace_line(line, text, mode);
        zsh.session.write(keys);
    };
    let two_lines = "for i in 1 2\ndo echo $i; done";
    replace(&mut zsh, "echo é漢", two_lines);
    replace(&mut zsh, two_lines, "echo 'hi!  there'");
    zsh.wait("the new line", |zsh| {
        zsh.last().ends_with("% echo 'hi!  there'")
    });
    zsh.wait("no highlight", |zsh| {
        let screen = zsh.session.screen.lock();
        let grid = screen.block(screen.count() - 1).grid;
        let mut cells = grid.display_iter();
        !cells.any(|cell| cell.flags.contains(Flags::INVERSE))
    });
    let typed = zsh.session.screen.lock().typed();
    assert_eq!(typed.as_deref(), Some("echo 'hi!  there'"));
}

#[test]
fn commands_are_noted_with_their_folder() {
    let mut zsh = Zsh::start("noted", PLAIN);
    zsh.run("cd /usr");
    zsh.session.write(b" secret=1\r".to_vec());
    zsh.wait("the second", |zsh| zsh.blocks().len() == 2);
    zsh.run("true");
    let started = zsh.session.screen.lock().take_started();
    let noted: Vec<_> = started
        .iter()
        .map(|entry| (entry.command.as_str(), entry.folder.as_deref().unwrap()))
        .collect();
    // The history leaves out the one with a space, which has to still be there for that.
    assert_eq!(
        noted,
        [("cd /usr", "/"), (" secret=1", "/usr"), ("true", "/usr")]
    );
}
