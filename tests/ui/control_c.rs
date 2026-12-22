//! Ctrl-C copying, interrupting and being held.

use super::*;
use gpui::{KeyDownEvent, KeyUpEvent, Keystroke};
use terminal::view::HOLD;

/// Counts interrupts, on lines of their own under the text to select.
const SCRIPT: &str = "n=0; trap 'n=$((n+1)); echo caught $n' INT; echo hello world
    while :; do sleep 0.02; done";

fn press(is_held: bool, cx: &mut VisualTestContext) {
    cx.simulate_event(KeyDownEvent {
        keystroke: Keystroke::parse("ctrl-c").unwrap(),
        is_held,
        prefer_character_input: false,
    });
}

fn release(cx: &mut VisualTestContext) {
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("ctrl-c").unwrap(),
    });
}

fn open_selected(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let (workspace, cx) = open(SCRIPT, cx);
    wait_for_text(&workspace, "hello world", cx);
    cx.update(|window, _| window.activate_window());
    select_world(cx);
    (workspace, cx)
}

fn select_world(cx: &mut VisualTestContext) {
    let (start, end) = (cell(6, cx), cell(11, cx));
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
}

fn clipboard(cx: &mut VisualTestContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
}

/// Lets this much time pass on the test clock, and some for the shell to react.
fn pass(time: Duration, cx: &mut VisualTestContext) {
    cx.executor().advance_clock(time);
    cx.run_until_parked();
    std::thread::sleep(Duration::from_millis(150));
    cx.run_until_parked();
}

#[gpui::test]
fn it_copies_a_selection_and_interrupts_the_next_time(cx: &mut TestAppContext) {
    let (workspace, cx) = open_selected(cx);
    press(false, cx);
    release(cx);
    assert_eq!(clipboard(cx).as_deref(), Some("world"));
    // Letting go in time means it never interrupts, however long after.
    pass(HOLD * 4, cx);
    assert!(!screen(&workspace, cx).contains("caught"));

    press(false, cx);
    release(cx);
    wait_for_text(&workspace, "caught 1", cx);
}

#[gpui::test]
fn holding_it_interrupts_once(cx: &mut TestAppContext) {
    let (workspace, cx) = open_selected(cx);
    press(false, cx);
    assert_eq!(clipboard(cx).as_deref(), Some("world"));
    press(true, cx);
    pass(HOLD / 2, cx);
    assert!(!screen(&workspace, cx).contains("caught"));

    pass(HOLD, cx);
    wait_for_text(&workspace, "caught 1", cx);
    press(true, cx);
    press(true, cx);
    pass(HOLD * 4, cx);
    assert!(!screen(&workspace, cx).contains("caught 2"));
}

#[gpui::test]
fn it_interrupts_at_once_with_nothing_selected(cx: &mut TestAppContext) {
    let (workspace, cx) = open(SCRIPT, cx);
    wait_for_text(&workspace, "hello world", cx);
    press(false, cx);
    release(cx);
    wait_for_text(&workspace, "caught 1", cx);
    assert_eq!(clipboard(cx), None);
}

#[gpui::test]
fn another_key_ends_the_hold(cx: &mut TestAppContext) {
    let (workspace, cx) = open_selected(cx);
    press(false, cx);
    cx.simulate_keystrokes("ctrl-a");
    pass(HOLD * 2, cx);
    assert!(!screen(&workspace, cx).contains("caught"));
}

#[gpui::test]
fn a_hold_ends_with_focus(cx: &mut TestAppContext) {
    let (workspace, cx) = open_selected(cx);
    let first = active(&workspace, cx);
    press(false, cx);
    cx.dispatch_action(NewTab);
    pass(HOLD * 2, cx);
    cx.dispatch_action(SelectTab(0));
    assert_eq!(active(&workspace, cx), first);
    assert!(!screen(&workspace, cx).contains("caught"));
}
