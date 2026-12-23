//! Suggesting how a line goes on.

use super::history_list::{open_with_history, wait_for_line};
use super::settings_tab::click;
use super::*;
use terminal::settings::AcceptKey;
use terminal::workspace::OpenSettings;

const HINT: &str = "suggestion-hint";

fn is_shown(cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds(HINT).is_some()
}

fn change(cx: &mut VisualTestContext, change: impl FnOnce(&mut settings::Settings)) {
    cx.update(|window, cx| {
        settings::change(cx, change);
        window.refresh();
    });
    cx.run_until_parked();
}

#[gpui::test]
fn tab_accepts_the_newest_that_goes_on(cx: &mut TestAppContext) {
    let (workspace, _file, cx) = open_with_history("tab", &["ls -a", "ls -l", "pwd"], cx);
    assert!(!is_shown(cx), "there is nothing to go on from");
    cx.simulate_input("ls");
    wait_for_line(&workspace, "ls", cx);
    assert!(is_shown(cx));
    cx.simulate_keystrokes("tab");
    wait_for_line(&workspace, "ls -l", cx);
    assert!(!is_shown(cx));
}

#[gpui::test]
fn enter_runs_only_what_was_typed(cx: &mut TestAppContext) {
    let (workspace, _file, cx) = open_with_history("enter-typed", &["ls -l"], cx);
    cx.simulate_input("ls");
    wait_for_line(&workspace, "ls", cx);
    assert!(is_shown(cx));
    cx.simulate_keystrokes("enter");
    wait_for_blocks(&workspace, 2, cx);
    let output = active(&workspace, cx)
        .read_with(cx, |view, _| view.session().screen.lock().block(0).output());
    assert_eq!(output, "ran ls");
}

#[gpui::test]
fn it_goes_on_from_what_the_shell_has_yet_to_show(cx: &mut TestAppContext) {
    let (workspace, _file, cx) = open_with_history("fast", &["git status"], cx);
    cx.simulate_input("g");
    wait_for_line(&workspace, "g", cx);
    // Without a wait, so the screen still says "g".
    cx.simulate_input("it s");
    cx.simulate_keystrokes("tab");
    wait_for_line(&workspace, "git status", cx);
}

#[gpui::test]
fn it_is_dropped_when_the_line_no_longer_fits(cx: &mut TestAppContext) {
    let (workspace, _file, cx) = open_with_history("other", &["git status"], cx);
    cx.simulate_input("g");
    wait_for_line(&workspace, "g", cx);
    // Tab is then the shell's, and this one shows what it is sent.
    cx.simulate_input("o");
    cx.simulate_keystrokes("tab");
    cx.simulate_input("!");
    wait("the line", cx, |cx| screen(&workspace, cx).contains('!'));
    assert!(!screen(&workspace, cx).contains("status"));
    assert!(!is_shown(cx));
}

#[gpui::test]
fn a_word_can_be_taken_at_a_time(cx: &mut TestAppContext) {
    let (workspace, _file, cx) = open_with_history("word", &["git commit -m x"], cx);
    let word = if cfg!(target_os = "macos") {
        "alt-right"
    } else {
        "ctrl-right"
    };
    cx.simulate_input("gi");
    wait_for_line(&workspace, "gi", cx);
    cx.simulate_keystrokes(word);
    wait_for_line(&workspace, "git", cx);
    cx.simulate_keystrokes(word);
    wait_for_line(&workspace, "git commit", cx);
    cx.simulate_keystrokes("end");
    wait_for_line(&workspace, "git commit -m x", cx);
}

#[gpui::test]
fn escape_turns_it_down_until_more_is_typed(cx: &mut TestAppContext) {
    let (workspace, _file, cx) = open_with_history("escape", &["ls -l"], cx);
    cx.simulate_input("l");
    wait_for_line(&workspace, "l", cx);
    cx.simulate_keystrokes("escape");
    assert!(!is_shown(cx));
    cx.simulate_keystrokes("tab");
    cx.simulate_input("s");
    wait("the line", cx, |cx| screen(&workspace, cx).contains('s'));
    assert!(!screen(&workspace, cx).contains("-l"));
}

#[gpui::test]
fn escape_clears_it_whichever_key_accepts(cx: &mut TestAppContext) {
    let (workspace, _file, cx) = open_with_history("clear", &["ls -l"], cx);
    for key in AcceptKey::ALL {
        change(cx, |settings| settings.accept_key = key);
        cx.simulate_input("l");
        wait_for_line(&workspace, "l", cx);
        assert!(is_shown(cx), "{key:?}");
        cx.simulate_keystrokes("escape");
        assert!(!is_shown(cx), "{key:?}");
        // The shell was sent nothing, and with more typed there is another.
        cx.simulate_input("s");
        wait_for_line(&workspace, "ls", cx);
        assert!(is_shown(cx), "{key:?}");
        cx.simulate_keystrokes("backspace backspace");
        wait_for_line(&workspace, "", cx);
    }
}

#[gpui::test]
fn right_can_accept_it_and_leave_tab_to_the_shell(cx: &mut TestAppContext) {
    let (workspace, _file, cx) = open_with_history("right", &["ls -l"], cx);
    change(cx, |settings| settings.accept_key = AcceptKey::Right);
    cx.simulate_input("ls");
    wait_for_line(&workspace, "ls", cx);
    assert!(is_shown(cx));
    cx.simulate_keystrokes("right");
    wait_for_line(&workspace, "ls -l", cx);

    cx.simulate_keystrokes("backspace");
    wait_for_line(&workspace, "ls -", cx);
    assert!(is_shown(cx));
    cx.simulate_keystrokes("tab");
    cx.simulate_input("!");
    wait("the line", cx, |cx| screen(&workspace, cx).contains('!'));
    assert!(!screen(&workspace, cx).contains("-l"));
}

#[gpui::test]
fn the_key_beside_it_can_be_clicked_or_hidden(cx: &mut TestAppContext) {
    let (workspace, _file, cx) = open_with_history("hint", &["ls -l"], cx);
    cx.simulate_input("l");
    wait_for_line(&workspace, "l", cx);
    click(HINT, cx);
    wait_for_line(&workspace, "ls -l", cx);

    cx.simulate_keystrokes("backspace");
    wait_for_line(&workspace, "ls -", cx);
    assert!(is_shown(cx));
    change(cx, |settings| settings.suggestion_hint = false);
    assert!(!is_shown(cx));
    cx.simulate_keystrokes("tab");
    wait_for_line(&workspace, "ls -l", cx);
}

#[gpui::test]
fn it_can_be_turned_off(cx: &mut TestAppContext) {
    let (workspace, _file, cx) = open_with_history("none", &["ls -l"], cx);
    cx.simulate_input("ls");
    wait_for_line(&workspace, "ls", cx);
    assert!(is_shown(cx));
    change(cx, |settings| settings.suggestions = false);
    assert!(!is_shown(cx));
    change(cx, |settings| {
        settings.suggestions = true;
        settings.history = false;
    });
    assert!(!is_shown(cx));
}

#[gpui::test]
fn the_settings_choose_the_key(cx: &mut TestAppContext) {
    let (_, cx) = open("exec cat", cx);
    cx.dispatch_action(OpenSettings);
    let chosen = |cx: &mut VisualTestContext| cx.update(|_, cx| settings::current(cx));
    assert_eq!(chosen(cx).accept_key, AcceptKey::Tab);
    click("accept-→", cx);
    assert_eq!(chosen(cx).accept_key, AcceptKey::Right);
    click("accept-Tab", cx);
    assert_eq!(chosen(cx).accept_key, AcceptKey::Tab);
    // There is no choosing a key for something that is off.
    change(cx, |settings| settings.suggestions = false);
    assert!(cx.debug_bounds("accept-Tab").is_none());
}
