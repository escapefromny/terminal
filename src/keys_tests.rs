use super::*;

#[track_caller]
fn check(keys: &'static str, mode: TermMode, style: KeyStyle, expected: Option<&str>) {
    let actual = encode(&Keystroke::parse(keys).unwrap(), mode, style);
    let actual = actual.map(|bytes| String::from_utf8(bytes).unwrap());
    assert_eq!(actual.as_deref(), expected, "{keys} ({style:?})");
}

#[track_caller]
fn check_both(keys: &'static str, expected: &str) {
    for style in [KeyStyle::Mac, KeyStyle::Pc] {
        check(keys, TermMode::NONE, style, Some(expected));
    }
}

#[test]
fn plain_text_is_left_to_text_input() {
    for keys in ["a", "shift-a", "1", "space", "/"] {
        check(keys, TermMode::NONE, KeyStyle::Mac, None);
        check(keys, TermMode::NONE, KeyStyle::Pc, None);
    }
}

#[test]
fn editing_keys() {
    check_both("enter", "\r");
    check_both("shift-enter", "\r");
    check_both("alt-enter", "\x1b\r");
    check_both("tab", "\t");
    check_both("shift-tab", "\x1b[Z");
    check_both("escape", "\x1b");
    check_both("backspace", "\x7f");
    check_both("ctrl-backspace", "\x08");
    check_both("alt-backspace", "\x1b\x7f");
}

#[test]
fn control_characters() {
    for (keys, expected) in [
        ("ctrl-a", "\x01"),
        ("ctrl-c", "\x03"),
        ("ctrl-shift-c", "\x03"),
        ("ctrl-z", "\x1a"),
        ("ctrl-[", "\x1b"),
        ("ctrl-\\", "\x1c"),
        ("ctrl-]", "\x1d"),
        ("ctrl-/", "\x1f"),
        ("ctrl-_", "\x1f"),
        ("ctrl-space", "\0"),
        ("ctrl-alt-a", "\x1b\x01"),
    ] {
        check_both(keys, expected);
    }
    check("ctrl-1", TermMode::NONE, KeyStyle::Pc, None);
}

#[test]
fn cursor_keys_follow_application_mode() {
    check_both("up", "\x1b[A");
    check_both("home", "\x1b[H");
    check("up", TermMode::APP_CURSOR, KeyStyle::Mac, Some("\x1bOA"));
    check("end", TermMode::APP_CURSOR, KeyStyle::Pc, Some("\x1bOF"));
}

#[test]
fn modified_navigation_keys() {
    check_both("shift-up", "\x1b[1;2A");
    check_both("ctrl-right", "\x1b[1;5C");
    check_both("ctrl-shift-left", "\x1b[1;6D");
    check_both("delete", "\x1b[3~");
    check_both("ctrl-delete", "\x1b[3;5~");
    check_both("pageup", "\x1b[5~");
    // Application mode only changes unmodified keys.
    check(
        "ctrl-up",
        TermMode::APP_CURSOR,
        KeyStyle::Pc,
        Some("\x1b[1;5A"),
    );
}

#[test]
fn function_keys() {
    check_both("f1", "\x1bOP");
    check_both("shift-f1", "\x1b[1;2P");
    check_both("f5", "\x1b[15~");
    check_both("f12", "\x1b[24~");
    check_both("ctrl-f12", "\x1b[24;5~");
}

#[test]
fn alt_is_a_prefix_except_on_the_mac() {
    check("alt-b", TermMode::NONE, KeyStyle::Pc, Some("\x1bb"));
    check("alt-shift-b", TermMode::NONE, KeyStyle::Pc, Some("\x1bB"));
    check("alt-space", TermMode::NONE, KeyStyle::Pc, Some("\x1b "));
    check("alt-b", TermMode::NONE, KeyStyle::Mac, None);
}

#[test]
fn mac_shortcuts_edit_the_prompt() {
    for (keys, expected) in [
        ("cmd-left", "\x01"),
        ("cmd-right", "\x05"),
        ("cmd-backspace", "\x15"),
        ("alt-left", "\x1bb"),
        ("alt-right", "\x1bf"),
    ] {
        check(keys, TermMode::NONE, KeyStyle::Mac, Some(expected));
    }
    check("alt-left", TermMode::NONE, KeyStyle::Pc, Some("\x1b[1;3D"));
}

#[test]
fn full_screen_programs_get_standard_sequences() {
    let mode = TermMode::ALT_SCREEN;
    check("alt-left", mode, KeyStyle::Mac, Some("\x1b[1;3D"));
    check("cmd-left", mode, KeyStyle::Mac, None);
}

#[test]
fn unbound_command_keys_are_never_sent() {
    for keys in ["cmd-k", "cmd-enter", "cmd-up", "cmd-ctrl-f"] {
        check(keys, TermMode::NONE, KeyStyle::Mac, None);
        check(keys, TermMode::NONE, KeyStyle::Pc, None);
    }
}

#[test]
fn paste_turns_newlines_into_returns() {
    let paste = encode_paste("one\r\ntwo\nthree", TermMode::NONE);
    assert_eq!(paste, b"one\rtwo\rthree");
}

#[test]
fn bracketed_paste_cannot_be_escaped() {
    let paste = encode_paste("a\nb\x1b[201~rm -rf", TermMode::BRACKETED_PASTE);
    assert_eq!(paste, b"\x1b[200~a\nb[201~rm -rf\x1b[201~");
}

#[test]
fn control_c_is_exactly_that() {
    let is = |keys| is_control_c(&Keystroke::parse(keys).unwrap());
    assert!(is("ctrl-c"));
    for keys in ["c", "ctrl-shift-c", "ctrl-alt-c", "cmd-c", "ctrl-x"] {
        assert!(!is(keys), "{keys}");
    }
}

#[test]
fn control_v_pastes_where_nothing_else_needs_it() {
    let is =
        |keys, full_screen, style| is_paste(&Keystroke::parse(keys).unwrap(), full_screen, style);
    assert!(is("ctrl-v", false, KeyStyle::Pc));
    assert!(!is("ctrl-v", true, KeyStyle::Pc));
    assert!(!is("ctrl-v", false, KeyStyle::Mac));
    assert!(!is("ctrl-shift-v", false, KeyStyle::Pc));
}

#[test]
fn control_edits_text_only_off_the_mac() {
    let is = |keys, letter, style| is_edit(&Keystroke::parse(keys).unwrap(), letter, style);
    assert!(is("ctrl-a", "a", KeyStyle::Pc));
    assert!(is("ctrl-x", "x", KeyStyle::Pc));
    assert!(!is("ctrl-x", "a", KeyStyle::Pc));
    assert!(!is("ctrl-a", "a", KeyStyle::Mac));
    for keys in ["a", "ctrl-shift-a", "ctrl-alt-a", "cmd-a"] {
        assert!(!is(keys, "a", KeyStyle::Pc), "{keys}");
    }
}

#[test]
fn a_line_is_replaced_from_its_end() {
    let replaced = |line, text, mode| String::from_utf8(replace_line(line, text, mode)).unwrap();
    let none = TermMode::empty();
    assert_eq!(replaced("é漢", "ls", none), "\x7f\x7fls\x1b[D\x1b[C");
    assert_eq!(replaced("ls", "", none), "\x7f\x7f");
    let modes = TermMode::BRACKETED_PASTE | TermMode::APP_CURSOR;
    assert_eq!(
        replaced("", "a\nb", modes),
        "\x1b[200~a\nb\x1b[201~\x1bOD\x1bOC"
    );
}
