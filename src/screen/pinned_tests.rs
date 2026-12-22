use super::super::pinned::Pinned;
use super::*;

const VIEW: f32 = 150.0;

/// A pinned row with all of its padding.
const PINNED: f32 = ROW + 2.0 * BLOCK_PADDING;

/// Room for a pinned row.
fn shell() -> Shell {
    let mut shell = Shell::new();
    shell.screen.set_view(VIEW, ROW);
    shell
}

/// Puts this much of a block above the view.
fn scroll_into(shell: &mut Shell, index: usize, offset: f32) {
    shell.screen.scroll = Scroll::At {
        block: shell.screen.block(index).id,
        offset,
    };
}

fn pinned_at(shell: &mut Shell, index: usize, offset: f32) -> Option<Pinned> {
    scroll_into(shell, index, offset);
    shell.screen.pinned()
}

#[test]
fn a_command_stays_while_its_output_passes() {
    let mut shell = shell();
    shell.count(30);
    assert_eq!(pinned_at(&mut shell, 0, 0.0), None);
    let expected = Pinned {
        index: 0,
        rows: 0..1,
        top: 0.0,
        height: PINNED,
    };
    assert_eq!(pinned_at(&mut shell, 0, 100.0), Some(expected.clone()));
    // It is there without scrolling too, as soon as the command is done.
    shell.screen.scroll_to_bottom();
    assert_eq!(shell.screen.pinned(), Some(expected));
}

#[test]
fn it_appears_without_a_jump() {
    let mut shell = shell();
    shell.count(30);
    // At first it covers exactly what the command did, plus as much as has scrolled.
    let pinned = pinned_at(&mut shell, 0, 3.0).unwrap();
    assert_eq!(
        (pinned.top, pinned.height),
        (0.0, ROW + BLOCK_PADDING + 3.0)
    );
}

#[test]
fn the_next_block_pushes_it_out() {
    let mut shell = shell();
    shell.count(30);
    shell.count(30);
    // The first block is 31 rows and its padding.
    let height = 31.0 * ROW + OUTPUT_GAP + 2.0 * BLOCK_PADDING;
    let pinned = pinned_at(&mut shell, 0, height - PINNED).unwrap();
    assert_eq!(pinned.top, 0.0);
    let pinned = pinned_at(&mut shell, 0, height - 10.0).unwrap();
    assert_eq!((pinned.index, pinned.top), (0, 10.0 - PINNED));
    assert_eq!(pinned_at(&mut shell, 0, height), None);
    assert_eq!(pinned_at(&mut shell, 1, 0.0), None);
    assert_eq!(pinned_at(&mut shell, 1, 50.0).unwrap().index, 1);
}

#[test]
fn a_running_command_is_pinned_only_after_scrolling_up() {
    let mut shell = shell();
    shell.start("build");
    for row in 0..30 {
        shell.write(&format!("{row}\r\n"));
    }
    assert_eq!(shell.screen.pinned(), None);
    shell.screen.scroll_by(-50.0);
    assert_eq!(shell.screen.pinned().unwrap().rows, 0..1);
    shell.screen.scroll_to_bottom();
    assert_eq!(shell.screen.pinned(), None);
}

#[test]
fn a_program_that_cleared_the_screen_keeps_its_top_row() {
    let mut shell = shell();
    shell.count(30);
    shell.run("report", "\x1b[H\x1b[2Jtotals\r\n", 0);
    assert_eq!(shell.screen.pinned(), None);
    shell.screen.scroll_by(-5.0);
    assert!(shell.screen.pinned().is_some());
}

#[test]
fn prompts_of_several_lines_are_kept_without_leading_blanks() {
    let mut shell = shell();
    shell.screen.set_view(200.0, ROW);
    shell.write("\x1b]133;A\x07\r\n~/work\r\n$ ");
    shell.count(30);
    let index = shell.screen.count() - 2;
    // The blank line has to scroll away first.
    assert_eq!(pinned_at(&mut shell, index, 10.0), None);
    let pinned = pinned_at(&mut shell, index, 40.0).unwrap();
    assert_eq!((pinned.rows, pinned.height), (1..3, PINNED + ROW));
}

#[test]
fn a_long_command_is_cut_short() {
    let mut shell = shell();
    let output = "x\r\n".repeat(30);
    shell.run("a\r\nb\r\nc\r\nd\r\ne", &output, 0);
    assert_eq!(pinned_at(&mut shell, 0, 100.0).unwrap().rows, 0..1);
    shell.screen.set_view(200.0, ROW);
    assert_eq!(pinned_at(&mut shell, 0, 100.0).unwrap().rows, 0..3);
}

#[test]
fn nothing_is_pinned_where_there_is_no_command_or_no_room() {
    let mut unmarked = shell();
    unmarked.screen = Screen::new(&size(20, 6), VoidListener);
    unmarked.screen.set_view(VIEW, ROW);
    unmarked.write(&"line\r\n".repeat(30));
    unmarked.screen.scroll_by(-50.0);
    assert_eq!(unmarked.screen.pinned(), None);

    let mut shell = shell();
    shell.count(30);
    shell.screen.set_view(60.0, ROW);
    assert_eq!(pinned_at(&mut shell, 0, 100.0), None);
    shell.screen.set_view(VIEW, ROW);
    shell.write("\x1b[?1049h");
    assert_eq!(pinned_at(&mut shell, 0, 100.0), None);
}

#[test]
fn it_follows_the_command_when_rewrapped() {
    let mut shell = shell();
    shell.screen.set_view(200.0, ROW);
    shell.run("echo a long command line", &"x\r\n".repeat(30), 0);
    assert_eq!(pinned_at(&mut shell, 0, 100.0).unwrap().rows, 0..2);
    shell.screen.resize(size(40, 6));
    assert_eq!(pinned_at(&mut shell, 0, 100.0).unwrap().rows, 0..1);
}

#[test]
fn paging_skips_nothing_hidden_behind_it() {
    let mut shell = shell();
    shell.count(60);
    scroll_into(&mut shell, 0, 300.0);
    let before = shell.screen.top().offset;
    shell.screen.scroll_page(1.0);
    let after = shell.screen.top().offset;
    let covered = shell.screen.pinned().unwrap().height;
    // The first row in the clear was already in view.
    assert!(after + covered <= before + VIEW - ROW);
    shell.screen.scroll_page(-1.0);
    assert_eq!(shell.screen.top().offset, before);
}
