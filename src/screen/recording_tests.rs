use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::Column;
use alacritty_terminal::term::cell::Flags;

use super::*;
use crate::feed::Feed;

/// Everything about a screen's finished blocks that shows.
fn blocks(screen: &Screen<VoidListener>) -> Vec<String> {
    let blocks = (0..screen.finished.len()).map(|index| screen.block(index));
    blocks
        .map(|block| {
            let cells = (0..block.rows).map(|index| {
                let cells = &rows::row(block.grid, index)[..];
                let cells = cells.iter().map(|cell| {
                    let marks = cell.zerowidth().unwrap_or_default();
                    format!(
                        "{}{marks:?}{:?}{:?}{:?}",
                        cell.c, cell.fg, cell.bg, cell.flags
                    )
                });
                cells.collect::<String>()
            });
            format!("{:?} {:?}", block.info, cells.collect::<Vec<_>>())
        })
        .collect()
}

fn played(recording: &str, columns: usize) -> Screen<VoidListener> {
    let mut screen = Screen::new(&size(columns, 6), VoidListener);
    screen.set_view(6.0 * ROW, ROW);
    screen.play(recording, "Before");
    screen
}

#[test]
fn blocks_come_back_as_they_were() {
    let mut shell = Shell::new();
    shell.run("plain", "one\r\n\r\n  two  x\r\n", 0);
    shell.run("false; echo é漢", "e\u{301}漢字\tafter a tab\r\n", 3);
    let colors = "\x1b[1;31mred \x1b[0;4:3;48;5;200mcurly\x1b[0m \x1b[7;38;2;1;2;3mspec\x1b[0m\r\n\
                  \x1b[2;3;9;92mfaint\x1b[0m \x1b[100mgray\x1b[0m\r\n";
    shell.run("colors", colors, 0);
    // Wraps, with a wide character that doesn't fit at the end of the row.
    shell.run("wrap", "abcdefghijklmnopqrs漢 and on and on\r\n", 0);
    shell.run("nothing", "", 0);

    let mut again = played(&shell.screen.record(1000), 20);
    let note = again.finished.pop_back().unwrap();
    assert!(note.info.note);
    assert_eq!(rows::text(&note.grid, (0, 0), (0, usize::MAX)), "Before");
    assert_eq!(blocks(&again), blocks(&shell.screen));
    assert!(again.block(1).info.failed());
}

#[test]
fn they_wrap_to_the_new_width() {
    let mut shell = Shell::new();
    let line = "abcdefghijklmnopqrstuvwxyz0123456789";
    shell.run("wrap", &format!("{line}\r\n"), 0);
    let recording = shell.screen.record(1000);
    let wide = played(&recording, 60);
    assert_eq!(wide.block(0).rows, 2);
    assert_eq!(wide.block(0).output(), line);
}

#[test]
fn a_shell_goes_on_from_there() {
    let mut shell = Shell::new();
    shell.run("old", "output\r\n", 0);
    let mut screen = played(&shell.screen.record(1000), 20);
    assert!(screen.take_started().is_empty(), "nothing was run");
    assert!(!screen.at_prompt && screen.running_command().is_none());

    let mut again = Shell {
        screen,
        feed: Feed::default(),
    };
    again.write(PROMPT);
    again.run("new", "", 0);
    let commands: Vec<_> = (0..again.screen.count())
        .map(|index| again.screen.block(index).info.command.clone())
        .collect();
    let expected = [Some("old"), None, Some("new"), None];
    assert_eq!(commands, expected.map(|command| command.map(str::to_owned)));
}

#[test]
fn a_second_time_adds_a_line_only_after_something_new() {
    let mut shell = Shell::new();
    shell.run("old", "", 0);
    let once = played(&shell.screen.record(1000), 20);
    let twice = played(&once.record(1000), 20);
    assert_eq!(twice.finished.len(), 2);
    assert_eq!(blocks(&twice), blocks(&once));
    // And a shell where nothing was run leaves nothing to set apart.
    assert_eq!(played("", 20).finished.len(), 0);
}

#[test]
fn only_the_newest_rows_are_kept() {
    let mut shell = Shell::new();
    shell.run("first", "x\r\n", 0);
    shell.count(50);
    shell.run("last", "y\r\n", 0);
    // Two for the last block, and eight that are left for the one before.
    let screen = played(&shell.screen.record(10), 20);
    assert_eq!(screen.finished.len(), 3);
    let block = screen.block(0);
    assert_eq!(block.info.command.as_deref(), Some("seq"));
    assert_eq!(block.output(), "44\n45\n46\n47\n48\n49\n50");
    assert_eq!(screen.block(1).output(), "y");
}

#[test]
fn a_running_command_is_kept_so_far() {
    let mut shell = Shell::new();
    shell.start("make");
    shell.write("half done");
    let screen = played(&shell.screen.record(1000), 20);
    let block = screen.block(0);
    assert_eq!(block.output(), "half done");
    assert_eq!((block.info.exit, block.info.failed()), (None, false));

    // But not what is typed at a prompt, or a program's own screen.
    let mut shell = Shell::new();
    shell.write("typing");
    assert_eq!(shell.screen.record(1000), "");
    shell.start("vim");
    shell.write("\x1b[?1049h~");
    assert_eq!(shell.screen.record(1000), "");
}

#[test]
fn it_has_nothing_in_it_that_a_program_could_have_meant_for_later() {
    let mut shell = Shell::new();
    shell.run("odd\x1b]52;c;x\x07", "\x1b]0;title\x07text\r\n", 0);
    let recording = shell.screen.record(1000);
    assert!(!recording.contains("]52") && !recording.contains("title"));
    assert_eq!(played(&recording, 20).columns(), 20);
}

impl<L> Screen<L> {
    fn columns(&self) -> usize {
        self.term.columns()
    }
}

#[test]
fn what_comes_after_the_note_is_not_dim_like_it() {
    let mut shell = Shell::new();
    shell.count(2);
    let mut screen = played(&shell.screen.record(1000), 20);
    let mut feed = Feed::default();
    feed.write(&mut screen, b"new");
    let live = screen.block(screen.count() - 1);
    assert_eq!(rows::row(live.grid, 0)[Column(0)].flags, Flags::empty());
}

#[test]
fn where_things_ran_is_not_looked_up_again() {
    let root = std::env::temp_dir().join(format!("terminal-played-{}", std::process::id()));
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join(".git/HEAD"), "ref: refs/heads/now\n").unwrap();
    let mut shell = Shell::new();
    // The way fish says it, which then holds for every prompt until it says otherwise.
    shell.write(&format!("\x1b]7;file://{}\x07", root.display()));
    shell.run("one", "", 0);
    shell.run("two", "", 0);
    let whereabouts = |screen: &Screen<VoidListener>, index| {
        let whereabouts = screen.block(index).info.whereabouts.clone();
        (whereabouts.folder.map(Into::into), whereabouts.branch)
    };
    let expected = (Some(root.clone()), Some("now".to_owned()));
    let live = shell.screen.count() - 1;
    assert_eq!(whereabouts(&shell.screen, live - 1), expected);
    assert_eq!(whereabouts(&shell.screen, live), expected);

    let recording = shell.screen.record(1000).replace("branch=now", "branch=");
    let played = played(&recording, 60);
    assert_eq!(whereabouts(&played, live - 1), (Some(root.clone()), None));
    std::fs::remove_dir_all(&root).unwrap();
}
