//! The view is 92 high. A prompt on one row takes 42 of that, which leaves 50 for the rest.

use super::*;
use crate::screen::dock::Extent;

const VIEW: f32 = 6.0 * ROW + 2.0 * BLOCK_PADDING;

fn pinned_shell() -> Shell {
    let mut shell = Shell::new();
    shell.screen.pin_prompt(true);
    shell
}

fn at(index: usize, offset: f32) -> Position {
    Position { index, offset }
}

#[test]
fn a_new_shell_has_its_prompt_at_the_bottom() {
    let mut shell = pinned_shell();
    assert_eq!(shell.screen.dock_top(), Some(50.0));
    assert_eq!(shell.screen.top(), at(0, 0.0));
    assert_eq!(shell.screen.gap_above(at(0, 0.0)), 50.0);
    assert_eq!(shell.screen.extent(), None);
    shell.screen.scroll_by(-10.0);
    assert!(shell.screen.is_at_bottom());
}

#[test]
fn blocks_stack_up_from_the_prompt() {
    let mut shell = pinned_shell();
    shell.run("a", "", 0);
    let top = shell.screen.top();
    assert_eq!((top, shell.screen.gap_above(top)), (at(0, 0.0), 8.0));
    shell.run("b", "", 0);
    let top = shell.screen.top();
    assert_eq!((top, shell.screen.gap_above(top)), (at(0, 34.0), 0.0));
}

#[test]
fn everything_else_scrolls_while_the_prompt_stays() {
    let mut shell = pinned_shell();
    // Ten rows and the command, with 8 between them, are 150 high.
    shell.count(10);
    assert_eq!(shell.screen.top(), at(0, 100.0));
    shell.screen.scroll_by(-30.0);
    assert_eq!(shell.screen.top(), at(0, 70.0));
    assert!(!shell.screen.is_at_bottom());
    assert_eq!(shell.screen.dock_top(), Some(50.0));
    let extent = Extent {
        above: 70.0,
        most: 100.0,
        room: 50.0,
    };
    assert_eq!(shell.screen.extent(), Some(extent));

    shell.write("typing");
    assert_eq!(shell.screen.top(), at(0, 70.0));
    shell.screen.scroll_to_distance(12.0);
    assert_eq!(shell.screen.top(), at(0, 12.0));
    shell.screen.scroll_to_distance(1e6);
    assert!(shell.screen.is_at_bottom());
}

#[test]
fn a_running_command_scrolls_with_the_rest() {
    let mut shell = pinned_shell();
    shell.run("a", "", 0);
    shell.start("b");
    assert_eq!(shell.screen.dock_top(), None);
    let top = shell.screen.top();
    assert_eq!(shell.screen.gap_above(top), 0.0);
    assert_eq!(top, at(0, 10.0));
    // Its end isn't a prompt yet, so nothing moves until that comes.
    shell.write("\x1b]133;D;0\x07");
    assert_eq!(shell.screen.dock_top(), None);
    shell.write(PROMPT);
    assert_eq!(shell.screen.dock_top(), Some(50.0));
}

#[test]
fn a_prompt_with_a_menu_takes_what_it_needs() {
    let mut shell = pinned_shell();
    shell.count(10);
    shell.write("x\r\nmenu\r\nmenu");
    assert_eq!(shell.screen.dock_top(), Some(30.0));
    assert_eq!(shell.screen.top(), at(0, 120.0));
    shell.write("\r\n1\r\n2\r\n3\r\n4");
    assert_eq!(shell.screen.room(), 0.0);
}

#[test]
fn what_was_cleared_scrolls_back_in_from_the_prompt() {
    let mut shell = pinned_shell();
    shell.run("a", "", 0);
    shell.write("\x1b[H\x1b[2J$ ");
    let top = shell.screen.top();
    assert_eq!((top, shell.screen.gap_above(top)), (at(1, 0.0), 50.0));

    shell.screen.scroll_by(-20.0);
    let top = shell.screen.top();
    assert_eq!((top, shell.screen.gap_above(top)), (at(0, 22.0), 30.0));
    assert_eq!(shell.screen.pinned(), None);
    shell.screen.scroll_by(20.0);
    assert!(shell.screen.is_at_bottom());
}

#[test]
fn a_shell_without_marks_is_left_as_it_is() {
    let mut screen = Screen::new(&size(20, 6), VoidListener);
    screen.set_view(VIEW, ROW);
    screen.pin_prompt(true);
    Feed::default().write(&mut screen, b"$ ");
    assert_eq!(screen.dock_top(), None);
    assert_eq!(screen.gap_above(Position::default()), 0.0);
}

#[test]
fn a_full_screen_program_has_the_view_to_itself() {
    let mut shell = pinned_shell();
    shell.count(10);
    shell.write("\x1b[?1049h");
    assert_eq!(shell.screen.dock_top(), None);
    assert_eq!(shell.screen.extent(), None);
}
