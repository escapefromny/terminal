use alacritty_terminal::event::VoidListener;

use super::scroll::Position;
use super::selection::{Spot, Unit};
use super::viewing::Step;
use super::*;
use crate::feed::Feed;
use crate::session::GridSize;

#[path = "coloring_tests.rs"]
mod coloring;
#[path = "dock_tests.rs"]
mod dock;
#[path = "filter_tests.rs"]
mod filter;
#[path = "find_tests.rs"]
mod find;
#[path = "input_tests.rs"]
mod input;
#[path = "live_filter_tests.rs"]
mod live_filter;
#[path = "pinned_tests.rs"]
mod pinned;
#[path = "recording_tests.rs"]
mod recording;
#[path = "suggest_tests.rs"]
mod suggest;

const PROMPT: &str = "\x1b]133;A\x07$ ";
const ROW: f32 = 10.0;

struct Shell {
    screen: Screen<VoidListener>,
    feed: Feed,
}

fn size(columns: usize, lines: usize) -> GridSize {
    GridSize {
        columns,
        lines,
        cell_width: 8,
        cell_height: 16,
    }
}

impl Shell {
    /// Twenty columns by six rows, at a prompt.
    fn new() -> Self {
        let mut screen = Screen::new(&size(20, 6), VoidListener);
        screen.set_view(6.0 * ROW + 2.0 * BLOCK_PADDING, ROW);
        let mut shell = Self {
            screen,
            feed: Feed::default(),
        };
        shell.write(PROMPT);
        shell
    }

    fn write(&mut self, output: &str) {
        self.feed.write(&mut self.screen, output.as_bytes());
    }

    /// Types a command at the prompt without finishing it.
    fn start(&mut self, command: &str) {
        self.write(command);
        self.write("\r\n");
        self.write(&format!("\x1b]133;C;cmdline_url={command}\x07"));
    }

    fn run(&mut self, command: &str, output: &str, exit: i32) {
        self.start(command);
        self.write(output);
        self.write(&format!("\x1b]133;D;{exit}\x07{PROMPT}"));
    }

    /// Runs a command that prints this many numbered rows.
    fn count(&mut self, rows: usize) {
        let output: String = (1..=rows).map(|row| format!("{row}\r\n")).collect();
        self.run("seq", &output, 0);
    }

    fn shown(&self, index: usize) -> String {
        let block = self.screen.block(index);
        rows::text(block.grid, (0, 0), (block.rows - 1, usize::MAX))
    }

    fn all(&self) -> Vec<String> {
        (0..self.screen.count()).map(|it| self.shown(it)).collect()
    }

    fn drag(&mut self, unit: Unit, from: (usize, usize, usize), to: (usize, usize, usize)) {
        let spot = |(index, row, column): (usize, usize, usize)| Spot {
            block: self.screen.block(index).id,
            row,
            column,
            right_half: false,
        };
        let (from, to) = (spot(from), spot(to));
        self.screen.select(unit, from);
        self.screen.extend_selection(to);
    }
}

#[test]
fn each_command_gets_a_block() {
    let mut shell = Shell::new();
    shell.run("ls", "one two\r\nthree\r\n", 0);
    shell.run("false", "", 1);
    assert_eq!(shell.all(), ["$ ls\none two\nthree", "$ false", "$"]);

    let first = shell.screen.block(0);
    assert_eq!(first.info.command.as_deref(), Some("ls"));
    assert_eq!(first.output(), "one two\nthree");
    assert_eq!(first.text(), "ls\none two\nthree");
    assert!(!first.info.failed());

    let second = shell.screen.block(1);
    assert_eq!(second.output(), "");
    assert_eq!(second.text(), "false");
    assert!(second.info.failed());
}

#[test]
fn only_real_failures_count() {
    for (exit, failed) in [
        (None, false),
        (Some(0), false),
        (Some(1), true),
        (Some(127), true),
        (Some(130), false),
        (Some(141), false),
    ] {
        let info = BlockInfo {
            exit,
            ..BlockInfo::default()
        };
        assert_eq!(info.failed(), failed, "{exit:?}");
    }
}

#[test]
fn output_before_the_first_prompt_is_a_block_of_its_own() {
    let mut screen = Screen::new(&size(20, 6), VoidListener);
    let mut feed = Feed::default();
    feed.write(&mut screen, b"Last login: Monday\r\n\x1b]133;A\x07$ ");
    assert_eq!(screen.count(), 2);
    assert_eq!(screen.block(0).text(), "Last login: Monday");
}

#[test]
fn without_marks_everything_is_one_block() {
    let mut screen = Screen::new(&size(20, 3), VoidListener);
    let mut feed = Feed::default();
    feed.write(&mut screen, b"$ a\r\n1\r\n2\r\n3\r\n$ ");
    assert_eq!(screen.count(), 1);
    assert_eq!(screen.block(0).rows, 5);
}

#[test]
fn an_empty_command_keeps_its_prompt() {
    let mut shell = Shell::new();
    shell.write(&format!("\r\n{PROMPT}"));
    assert_eq!(shell.all(), ["$", "$"]);
    assert_eq!(shell.screen.block(0).info.command, None);
}

#[test]
fn long_output_is_kept_beyond_the_screen() {
    let mut shell = Shell::new();
    shell.count(50);
    let block = shell.screen.block(0);
    assert_eq!(block.rows, 51);
    assert!(block.output().starts_with("1\n2\n") && block.output().ends_with("\n50"));
}

#[test]
fn modes_and_colors_outlive_a_block() {
    let mut shell = Shell::new();
    shell.run("setup", "\x1b[?2004h\x1b]4;1;#102030\x07\x1b[5 q", 0);
    assert!(shell.screen.term.mode().contains(TermMode::BRACKETED_PASTE));
    assert!(shell.screen.term.colors()[1].is_some());
}

#[test]
fn a_full_screen_program_leaves_no_trace_in_its_block() {
    let mut shell = Shell::new();
    shell.start("vim");
    shell.write("\x1b[?1049h\x1b[2J\x1b[Hediting\x1b]133;A\x07");
    assert!(shell.screen.is_full_screen());
    assert_eq!(shell.screen.count(), 1, "marks inside it are ignored");
    assert_eq!(shell.screen.block(0).rows, 6);
    shell.write(&format!("\x1b[?1049l\x1b]133;D;0\x07{PROMPT}"));
    assert_eq!(shell.all(), ["$ vim", "$"]);
}

#[test]
fn clear_removes_earlier_blocks() {
    let mut shell = Shell::new();
    shell.count(3);
    shell.count(3);
    shell.run("clear", "\x1b[3J\x1b[H\x1b[2J", 0);
    let live = shell.screen.count() - 1;
    // The clear itself is just out of view above the new prompt.
    assert_eq!(live, 1);
    let top = Position {
        index: live,
        offset: 0.0,
    };
    assert_eq!(shell.screen.top(), top);
}

#[test]
fn clearing_at_the_prompt_keeps_history_out_of_view() {
    let mut shell = Shell::new();
    shell.count(3);
    // What zsh does for ctrl-L.
    shell.write("\x1b[H\x1b[2J$ ");
    assert_eq!(shell.all(), ["$ seq\n1\n2\n3", "$"]);
    let top = Position {
        index: 1,
        offset: 0.0,
    };
    assert_eq!(shell.screen.top(), top);
    shell.screen.scroll_by(-10.0);
    assert_eq!(shell.screen.top().index, 0);
}

#[test]
fn rewrapping_keeps_text_and_where_output_starts() {
    let mut shell = Shell::new();
    let long = "abcdefghijklmnopqrstuvwxyz";
    shell.run(
        "echo a fairly long command",
        &format!("{long}\r\nend\r\n"),
        0,
    );
    let expected = format!("{long}\nend");
    for columns in [7, 40, 20, 9] {
        shell.screen.resize(size(columns, 6));
        shell.screen.height(0);
        let block = shell.screen.block(0);
        assert_eq!(block.grid.columns(), columns);
        assert_eq!(block.output(), expected, "{columns} columns");
    }
}

#[test]
fn the_newest_output_is_followed_until_scrolled_away() {
    let mut shell = Shell::new();
    shell.count(20);
    shell.screen.scroll_by(-100.0);
    let top = shell.screen.top();
    let position = (shell.screen.block(top.index).id, top.offset);
    shell.count(20);
    let top = shell.screen.top();
    assert_eq!((shell.screen.block(top.index).id, top.offset), position);

    shell.screen.scroll_by(99_999.0);
    let bottom = shell.screen.top();
    shell.count(20);
    assert!(shell.screen.top() > bottom);
}

#[test]
fn old_blocks_are_dropped() {
    let mut shell = Shell::new();
    for _ in 0..30 {
        shell.count(1000);
    }
    let rows: usize = shell.screen.finished.iter().map(|block| block.rows).sum();
    assert!(rows <= MAX_FINISHED_ROWS && rows > MAX_FINISHED_ROWS - 2000);
    assert!(shell.screen.block_by_id(0).is_none());
    // Looking at one that is gone shows the oldest there is.
    shell.screen.scroll = Scroll::At {
        block: 0,
        offset: 50.0,
    };
    assert_eq!(shell.screen.top(), Position::default());
}

#[test]
fn selecting_text_within_and_across_blocks() {
    let mut shell = Shell::new();
    shell.run("ls", "one two\r\n", 0);
    shell.run("ls", "three\r\n", 0);

    shell.drag(Unit::Character, (0, 1, 4), (0, 1, 7));
    assert_eq!(shell.screen.selected_text().as_deref(), Some("two"));
    // Backwards is the same.
    shell.drag(Unit::Character, (0, 1, 7), (0, 1, 4));
    assert_eq!(shell.screen.selected_text().as_deref(), Some("two"));

    shell.drag(Unit::Character, (0, 1, 4), (1, 1, 2));
    assert_eq!(
        shell.screen.selected_text().as_deref(),
        Some("two\n$ ls\nth")
    );
    shell.drag(Unit::Character, (0, 1, 4), (0, 1, 4));
    assert_eq!(shell.screen.selected(), None);
}

#[test]
fn double_and_triple_clicks() {
    let mut shell = Shell::new();
    shell.run(
        "ls",
        "one two(three)\r\nabcdefghijklmnopqrstuvwxyz end\r\n",
        0,
    );
    let mut pick = |unit, row, column| {
        shell.drag(unit, (0, row, column), (0, row, column));
        shell.screen.selected_text().unwrap()
    };
    assert_eq!(pick(Unit::Word, 1, 5), "two");
    assert_eq!(pick(Unit::Word, 1, 7), "(");
    // Both follow text that wrapped, from either row.
    assert_eq!(pick(Unit::Word, 2, 3), "abcdefghijklmnopqrstuvwxyz");
    assert_eq!(pick(Unit::Word, 3, 2), "abcdefghijklmnopqrstuvwxyz");
    assert_eq!(pick(Unit::Line, 3, 2), "abcdefghijklmnopqrstuvwxyz end");
}

#[test]
fn copied_tabs_and_wide_characters_are_whole() {
    let mut shell = Shell::new();
    shell.run("ls", "a\tb\r\n漢字 e\u{301}\r\n", 0);
    assert_eq!(shell.screen.block(0).output(), "a\tb\n漢字 e\u{301}");
}

#[test]
fn a_selection_survives_its_block_finishing() {
    let mut shell = Shell::new();
    shell.start("ls");
    shell.write("hello\r\n");
    shell.drag(Unit::Word, (0, 1, 1), (0, 1, 1));
    shell.write(&format!("more\r\n\x1b]133;D;0\x07{PROMPT}"));
    assert_eq!(shell.screen.selected_text().as_deref(), Some("hello"));
}

#[test]
fn stepping_through_blocks_brings_them_into_view() {
    let mut shell = Shell::new();
    for _ in 0..4 {
        shell.count(3);
    }
    let selected = |shell: &Shell| shell.screen.selected_block().map(|block| block.id);
    shell.screen.step_block(Step::Newer);
    assert_eq!(selected(&shell), None);

    for expected in [3, 2, 1, 0, 0] {
        shell.screen.step_block(Step::Older);
        assert_eq!(selected(&shell), Some(expected));
        let top = shell.screen.top();
        let start = Position {
            index: expected as usize,
            offset: 0.0,
        };
        assert!(top <= start, "block {expected} starts above {top:?}");
    }
    shell.screen.step_block(Step::Newer);
    assert_eq!(selected(&shell), Some(1));
    for _ in 0..3 {
        shell.screen.step_block(Step::Newer);
    }
    assert_eq!(selected(&shell), None);
    assert_eq!(shell.screen.scroll, Scroll::Bottom);
}

#[test]
fn a_block_in_progress_cannot_be_selected() {
    let mut shell = Shell::new();
    shell.count(1);
    shell.screen.toggle_block(1);
    assert!(shell.screen.selected_block().is_none());
    shell.screen.toggle_block(0);
    assert!(shell.screen.selected_block().is_some());
    shell.screen.toggle_block(0);
    assert!(shell.screen.selected_block().is_none());
}

#[test]
fn a_command_longer_than_history_still_copies() {
    let mut shell = Shell::new();
    shell.count(HISTORY + 500);
    let output = shell.screen.block(0).output();
    assert!(output.ends_with(&format!("\n{}", HISTORY + 500)));
    assert!(!output.contains('$'));
}

#[test]
fn a_block_remembers_where_it_ran() {
    let mut shell = Shell::new();
    shell.write("\x1b]133;A;cwd=/a;branch=main\x07$ ");
    shell.start("git switch other");
    shell.write("\x1b]133;D;0\x07\x1b]133;A;cwd=/a;branch=other\x07$ ");
    let branch = |index: usize| shell.screen.block(index).info.whereabouts.branch.clone();
    let last = shell.screen.count() - 1;
    assert_eq!(branch(last - 1).as_deref(), Some("main"));
    assert_eq!(branch(last).as_deref(), Some("other"));
}

#[test]
fn clearing_blocks_keeps_what_is_in_progress() {
    let mut shell = Shell::new();
    shell.count(30);
    shell.screen.toggle_block(0);
    shell.start("build");
    shell.write("working\r\n");
    shell.screen.clear_blocks();
    assert_eq!(shell.all(), ["$ build\nworking\n"]);
    assert_eq!(shell.screen.top(), Position::default());
    assert!(shell.screen.selected_block().is_none());
    // The command still becomes a whole block.
    shell.write(&format!("done\r\n\x1b]133;D;0\x07{PROMPT}"));
    assert_eq!(shell.screen.block(0).output(), "working\ndone");
}

#[test]
fn a_command_is_running_until_it_ends() {
    let mut shell = Shell::new();
    assert_eq!(shell.screen.running_command(), None);
    shell.start("make");
    assert_eq!(shell.screen.running_command(), Some("make"));
    // As it is while it has the whole screen.
    shell.write("\x1b[?1049h");
    assert_eq!(shell.screen.running_command(), Some("make"));
    shell.write("\x1b[?1049l\x1b]133;D;0\x07");
    assert_eq!(shell.screen.running_command(), None);
    // One too long to be sent along is still running.
    shell.write("\x1b]133;A\x07$ \x1b]133;C\x07");
    assert_eq!(shell.screen.running_command(), Some("A command"));
}

/// The text the newest block takes for its command, a piece at a time.
fn command_in(screen: &Screen<VoidListener>) -> Vec<String> {
    let block = screen.block(screen.count() - 1);
    let places = block.command_places().into_iter();
    places
        .map(|place| rows::text(block.grid, place.start, place.end))
        .collect()
}

#[test]
fn the_command_is_told_apart_from_its_prompt() {
    for (shown, command, expected) in [
        ("$ ls", "ls", &["ls"][..]),
        // The same text in the prompt isn't it.
        ("ls ls$ ls", "ls", &["ls"]),
        // Nor is a part of the prompt on the right.
        ("$ ls        ls main", "ls", &["ls"]),
        ("~/dir\r\n$ make all", "make all", &["make all"]),
        // Wrapped at twenty columns.
        (
            "$ echo 0123456789 abcdef",
            "echo 0123456789 abcdef",
            &["echo 0123456789 abcdef"],
        ),
        (
            "$ for a in b\r\nfor> do c; done",
            "for a in b\ndo c; done\n",
            &["for a in b", "do c; done"],
        ),
        // Shown some other way than it ran.
        ("$ !!", "make", &[]),
        ("$ ", "", &[]),
    ] {
        let mut shell = Shell::new();
        let encoded = command.replace('\n', "%0A").replace(';', "%3B");
        shell.write(&format!(
            "\x1b]133;A\x07{shown}\r\n\x1b]133;C;cmdline_url={encoded}\x07out"
        ));
        assert_eq!(command_in(&shell.screen), expected, "{shown:?}");
    }
}

#[test]
fn a_prompt_has_no_command_yet() {
    let mut shell = Shell::new();
    shell.write("ls");
    assert!(command_in(&shell.screen).is_empty());
}
