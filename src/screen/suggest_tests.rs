use super::*;

/// A shell twenty columns wide, with text typed after "$ ".
fn typed(text: &str) -> Shell {
    let mut shell = Shell::new();
    shell.write("\x1b]133;B\x07");
    shell.write(text);
    shell
}

fn found(shell: &Shell) -> Option<(String, usize)> {
    let typed = shell.screen.typed_to_cursor()?;
    Some((typed.line, typed.room))
}

#[test]
fn it_is_what_comes_before_the_cursor() {
    assert_eq!(found(&typed("ls")), Some(("ls".into(), 16)));
    assert_eq!(found(&typed("ls ")), Some(("ls ".into(), 15)));
    assert_eq!(found(&typed("")), Some((String::new(), 18)));
    // Over two rows, which are the same line.
    let long = "a".repeat(20);
    assert_eq!(found(&typed(&long)), Some((long, 18)));
    // The cursor is at the edge, waiting to wrap.
    let full = "a".repeat(18);
    assert_eq!(found(&typed(&full)), Some((full, 0)));
}

#[test]
fn there_is_nothing_to_add_in_the_middle() {
    let mut shell = typed("hello\x1b[2D");
    assert_eq!(found(&shell), None);
    shell.write("\x1b[2C");
    assert!(found(&shell).is_some());
    shell.screen.select_input();
    assert_eq!(found(&shell), None);
}

#[test]
fn it_stays_clear_of_text_at_the_edge() {
    // "12:00" ends at the last column.
    let shell = typed("ls\x1b7\x1b[16G12:00\x1b8");
    assert_eq!(found(&shell), Some(("ls".into(), 10)));
    assert!(!shell.screen.shell_suggests());
}

#[test]
fn a_shell_can_have_its_own() {
    let shell = typed("ls\x1b[90m -l\x1b[0m\x1b[3D");
    assert!(shell.screen.shell_suggests());
    assert_eq!(found(&shell), None);
    assert!(!typed("ls").screen.shell_suggests());
}
