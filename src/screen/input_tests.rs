//! The view is twenty columns wide.

use super::*;

const ENDS: &str = "\x1b]133;B\x07";
const LEFT: &str = "\x1b[D";
const RIGHT: &str = "\x1b[C";
const BACK: &str = "\x7f";

/// A shell whose prompt says where it ends, with text typed at it.
fn typed(text: &str) -> Shell {
    let mut shell = Shell::new();
    shell.write(ENDS);
    shell.write(text);
    shell
}

fn spot(row: usize, column: usize) -> Spot {
    Spot {
        block: 0,
        row,
        column,
        right_half: false,
    }
}

fn click(shell: &Shell, row: usize, column: usize) -> Option<String> {
    let keys = shell.screen.move_cursor(spot(row, column))?;
    Some(String::from_utf8(keys).unwrap())
}

fn select(shell: &mut Shell, from: (usize, usize), to: (usize, usize)) {
    shell.screen.select(Unit::Character, spot(from.0, from.1));
    shell.screen.extend_selection(spot(to.0, to.1));
}

fn erase(shell: &mut Shell) -> Option<String> {
    let keys = shell.screen.erase_selected()?;
    Some(String::from_utf8(keys).unwrap())
}

#[test]
fn a_click_moves_the_cursor_there() {
    // "$ hello" has its cursor after the last letter, at column 7.
    let mut shell = typed("hello");
    assert_eq!(click(&shell, 0, 4), Some(LEFT.repeat(3)));
    assert_eq!(click(&shell, 0, 7), Some(String::new()));
    // Past either end is as far as it goes.
    assert_eq!(click(&shell, 0, 19), Some(String::new()));
    assert_eq!(click(&shell, 0, 0), Some(LEFT.repeat(5)));
    shell.write("\x1b[4D");
    assert_eq!(click(&shell, 0, 5), Some(RIGHT.repeat(2)));
    let half = Spot {
        right_half: true,
        ..spot(0, 5)
    };
    let keys = shell.screen.move_cursor(half).unwrap();
    assert_eq!(keys, RIGHT.repeat(3).as_bytes());
}

#[test]
fn arrows_are_sent_the_way_the_shell_asked() {
    let shell = typed("ab\x1b[?1h");
    assert_eq!(click(&shell, 0, 3).as_deref(), Some("\x1bOD"));
}

#[test]
fn wide_characters_are_one_step() {
    let shell = typed("漢字x");
    assert_eq!(click(&shell, 0, 2), Some(LEFT.repeat(3)));
    assert_eq!(click(&shell, 0, 4), Some(LEFT.repeat(2)));
}

#[test]
fn text_that_wraps_is_one_line() {
    // Eighteen fit on the first row.
    let shell = typed("abcdefghijklmnopqrstuvwxyz");
    assert_eq!(click(&shell, 1, 0), Some(LEFT.repeat(8)));
    assert_eq!(click(&shell, 0, 2), Some(LEFT.repeat(26)));
    let full = typed("abcdefghijklmnopqr");
    assert_eq!(click(&full, 0, 19), Some(LEFT.into()));
}

#[test]
fn the_end_of_a_line_counts() {
    let shell = typed("one\r\ntwo");
    assert_eq!(click(&shell, 1, 0), Some(LEFT.repeat(3)));
    assert_eq!(click(&shell, 0, 15), Some(LEFT.repeat(4)));
    assert_eq!(click(&shell, 0, 2), Some(LEFT.repeat(7)));
}

#[test]
fn menus_and_right_prompts_are_not_text() {
    let mut shell = typed("ls");
    shell.write("\r\nmenu\x1b[A\r\x1b[4C");
    assert_eq!(click(&shell, 1, 2), None);
    assert_eq!(click(&shell, 0, 19), Some(String::new()));

    let mut shell = typed("ls");
    shell.write("\x1b[1;14H12:30:\x1b[1;4H");
    assert_eq!(click(&shell, 0, 15), Some(RIGHT.into()));
    shell.screen.select_input();
    assert_eq!(shell.screen.selected_text().as_deref(), Some("ls"));
}

#[test]
fn selected_text_is_erased_from_its_end() {
    let mut shell = typed("one two three");
    // Columns 6 to 9 are "two".
    select(&mut shell, (0, 6), (0, 9));
    let expected = LEFT.repeat(6) + &BACK.repeat(3);
    assert_eq!(erase(&mut shell), Some(expected));
    assert_eq!(shell.screen.selected(), None);
    assert_eq!(erase(&mut shell), None);
}

#[test]
fn only_the_typed_part_of_a_selection_is_erased() {
    let mut shell = typed("ab");
    select(&mut shell, (0, 0), (0, 19));
    assert_eq!(erase(&mut shell), Some(BACK.repeat(2)));
    // The prompt alone isn't ours to change.
    select(&mut shell, (0, 0), (0, 2));
    assert_eq!(erase(&mut shell), None);
    assert!(shell.screen.selected().is_some());
}

#[test]
fn arrows_go_to_an_end_of_the_selection() {
    for (to_end, expected) in [(false, LEFT.repeat(4)), (true, LEFT.into())] {
        let mut shell = typed("abcdef");
        select(&mut shell, (0, 4), (0, 7));
        let keys = shell.screen.collapse_selected(to_end).unwrap();
        assert_eq!(String::from_utf8(keys).unwrap(), expected);
    }
}

#[test]
fn everything_typed_can_be_selected() {
    let mut shell = typed("abcdefghijklmnopqrstuvwxyz");
    assert!(shell.screen.select_input());
    let text = shell.screen.selected_text();
    assert_eq!(text.as_deref(), Some("abcdefghijklmnopqrstuvwxyz"));
    assert_eq!(erase(&mut shell), Some(BACK.repeat(26)));
    assert!(!typed("").screen.select_input());
}

#[test]
fn nothing_happens_away_from_a_prompt() {
    // One that doesn't say where it ends.
    let mut shell = Shell::new();
    shell.write("hello");
    assert_eq!(click(&shell, 0, 3), None);

    let mut shell = typed("");
    shell.start("cat");
    shell.write("hello");
    assert_eq!(click(&shell, 1, 3), None);
    select(&mut shell, (1, 0), (1, 3));
    assert_eq!(erase(&mut shell), None);
    assert!(!shell.screen.select_input());

    // The next prompt has to say so again.
    shell.write(&format!("\r\n\x1b]133;D;0\x07{PROMPT}ls"));
    assert_eq!(
        shell.screen.move_cursor(Spot {
            block: 1,
            ..spot(0, 2)
        }),
        None
    );
}

#[test]
fn what_is_typed_can_be_read() {
    let shell = typed("abcdefghijklmnopqrstuvwxyz");
    let text = shell.screen.typed();
    assert_eq!(text.as_deref(), Some("abcdefghijklmnopqrstuvwxyz"));
    assert!(shell.screen.is_one_line(), "it only wraps");
    assert_eq!(typed("").screen.typed().as_deref(), Some(""));
    assert_eq!(Shell::new().screen.typed(), None);

    let mut shell = typed("one\r\ntwo\x1b[3D");
    assert_eq!(shell.screen.typed().as_deref(), Some("one\ntwo"));
    assert!(!shell.screen.is_one_line());
    assert_eq!(
        shell.screen.move_to_end().unwrap(),
        RIGHT.repeat(3).as_bytes()
    );
    // Nor from its first line, or the second would be left behind.
    shell.write("\x1b[A\x1b[3C");
    assert!(!shell.screen.is_one_line());
}

#[test]
fn commands_are_noted_as_they_start() {
    let mut shell = pinned_to("/work");
    shell.start("make");
    let started = shell.screen.take_started();
    assert_eq!(started.len(), 1);
    assert_eq!(started[0].command, "make");
    assert_eq!(started[0].folder.as_deref(), Some("/work"));
    assert!(shell.screen.take_started().is_empty());
}

fn pinned_to(folder: &str) -> Shell {
    let mut shell = Shell::new();
    shell.write(&format!("\x1b]133;A;cwd={folder}\x07$ "));
    shell
}
