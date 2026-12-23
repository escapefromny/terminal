//! The view is twenty columns wide.

use super::*;
use crate::syntax::Part;

type Colored = ((usize, usize), (usize, usize), Part);

fn typed(text: &str) -> Shell {
    let mut shell = Shell::new();
    shell.write("\x1b]133;B\x07");
    shell.write(text);
    shell
}

fn colored(shell: &mut Shell) -> Vec<Colored> {
    shell.screen.color_input(true);
    let parts = shell.screen.input_parts(shell.screen.live_id).iter();
    parts
        .map(|(found, part)| (found.start, found.end, *part))
        .collect()
}

#[test]
fn each_part_is_where_it_was_typed() {
    let expected = [
        ((0, 2), (0, 4), Part::Command),
        ((0, 5), (0, 7), Part::Flag),
        ((0, 8), (0, 9), Part::Argument),
    ];
    assert_eq!(colored(&mut typed("ls -l a")), expected);
    assert_eq!(colored(&mut typed("")), []);
}

#[test]
fn a_part_can_go_on_in_the_next_row() {
    let command = "c".repeat(20);
    let expected = [
        ((0, 2), (0, 20), Part::Command),
        ((1, 0), (1, 2), Part::Command),
    ];
    assert_eq!(colored(&mut typed(&command)), expected);
}

#[test]
fn it_is_left_to_a_shell_that_does_it() {
    let mut shell = typed("ls");
    assert_eq!(colored(&mut shell).len(), 1);
    shell.write("\x1b[2D\x1b[32mls\x1b[0m");
    assert_eq!(colored(&mut shell), []);
    // Even while there is something it has no color for.
    shell.write("\x1b[2Dls");
    assert_eq!(colored(&mut shell), []);
}

#[test]
fn a_suggestion_of_the_shells_is_not_a_color() {
    let mut shell = typed("ls\x1b[90m -l\x1b[0m\x1b[3D");
    assert_eq!(colored(&mut shell), [((0, 2), (0, 4), Part::Command)]);
}

#[test]
fn only_what_is_being_typed_has_colors() {
    let mut shell = typed("ls");
    shell.screen.color_input(false);
    assert_eq!(shell.screen.input_parts(0), []);
    assert_eq!(colored(&mut shell).len(), 1);
    shell.write("\r\n\x1b]133;C;cmdline_url=ls\x07out");
    assert_eq!(colored(&mut shell), []);
}
