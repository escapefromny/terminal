//! Asking before a running command is stopped.

use super::*;
use terminal::app::Quit;
use terminal::workspace::{ClosePane, CloseWindow, SplitRight};

/// A shell with a command running.
const BUSY: &str =
    r"printf '\033]133;A\007$ make\r\n\033]133;C;cmdline_url=make\007working'; sleep 60";

fn open_busy(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let (workspace, cx) = open(BUSY, cx);
    wait_for_text(&workspace, "working", cx);
    (workspace, cx)
}

/// Opens another tab or pane and waits for its command.
fn add_busy(action: impl gpui::Action, workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    cx.dispatch_action(action);
    wait_for_text(workspace, "working", cx);
}

fn question(cx: &mut VisualTestContext) -> Option<(String, String)> {
    cx.run_until_parked();
    cx.pending_prompt()
}

fn answer(button: &str, cx: &mut VisualTestContext) {
    cx.simulate_prompt_answer(button);
    cx.run_until_parked();
}

fn is_open(cx: &mut VisualTestContext) -> bool {
    cx.run_until_parked();
    !cx.cx.windows().is_empty()
}

#[gpui::test]
fn closing_a_busy_tab_asks(cx: &mut TestAppContext) {
    let (workspace, cx) = open_busy(cx);
    add_busy(NewTab, &workspace, cx);
    cx.dispatch_action(CloseTab);
    let (message, detail) = question(cx).unwrap();
    assert_eq!(message, "Close this tab?");
    assert_eq!(detail, "“make” is still running.");
    answer("Cancel", cx);
    assert_eq!(state(&workspace, cx).0, 2);

    // It asks again the next time, and closes the tab it asked about.
    cx.dispatch_action(CloseTab);
    assert!(question(cx).is_some());
    cx.update(|_, cx| workspace.update(cx, |_, cx| cx.notify()));
    answer("Close", cx);
    assert_eq!(state(&workspace, cx).0, 1);
    assert!(question(cx).is_none());
}

#[gpui::test]
fn every_way_to_close_a_tab_asks(cx: &mut TestAppContext) {
    let (workspace, cx) = open_busy(cx);
    let (button, tab) = (center("close-tab-0", cx), center("tab-0", cx));
    cx.simulate_click(button, Modifiers::default());
    assert!(question(cx).is_some());
    answer("Cancel", cx);
    cx.simulate_mouse_down(tab, MouseButton::Middle, Modifiers::default());
    assert!(question(cx).is_some());
    answer("Cancel", cx);
    assert_eq!(state(&workspace, cx).0, 1);
}

#[gpui::test]
fn an_idle_shell_closes_at_once(cx: &mut TestAppContext) {
    let idle = r"printf '\033]133;A\007$ ls\r\n\033]133;C;cmdline_url=ls\007\033]133;D;0\007\033]133;A\007$ '; sleep 60";
    let (workspace, cx) = open(idle, cx);
    wait_for_blocks(&workspace, 2, cx);
    cx.dispatch_action(NewTab);
    wait_for_blocks(&workspace, 2, cx);
    cx.dispatch_action(CloseTab);
    assert!(question(cx).is_none());
    assert_eq!(state(&workspace, cx).0, 1);
    cx.dispatch_action(CloseWindow);
    assert!(!is_open(cx));
}

#[gpui::test]
fn closing_the_window_names_everything_running(cx: &mut TestAppContext) {
    let (workspace, cx) = open_busy(cx);
    add_busy(SplitRight, &workspace, cx);
    add_busy(NewTab, &workspace, cx);
    let everything = "These are still running:\nmake\nmake\nmake";

    cx.dispatch_action(CloseWindow);
    assert_eq!(question(cx).unwrap().1, everything);
    answer("Cancel", cx);
    // As does the system's own way to close it.
    assert!(!cx.simulate_close());
    assert_eq!(question(cx).unwrap().1, everything);
    // Asking again before there is an answer doesn't stack questions.
    assert!(!cx.simulate_close());
    answer("Close", cx);
    assert!(!is_open(cx));
}

#[gpui::test]
fn the_system_can_close_an_idle_window(cx: &mut TestAppContext) {
    let (_, cx) = open("sleep 60", cx);
    assert!(cx.simulate_close());
    assert!(!cx.has_pending_prompt());
}

#[gpui::test]
fn quitting_asks(cx: &mut TestAppContext) {
    let (_, cx) = open_busy(cx);
    cx.dispatch_action(Quit);
    assert_eq!(question(cx).unwrap().0, "Quit?");
    answer("Cancel", cx);
    assert!(is_open(cx));
}

#[gpui::test]
fn closing_a_pane_is_only_about_that_one(cx: &mut TestAppContext) {
    let (workspace, cx) = open_busy(cx);
    add_busy(SplitRight, &workspace, cx);
    cx.dispatch_action(ClosePane);
    let (message, detail) = question(cx).unwrap();
    assert_eq!(message, "Close this pane?");
    assert_eq!(detail, "“make” is still running.");
    answer("Close", cx);
    assert!(cx.debug_bounds("pane-1").is_none());
    assert_eq!(state(&workspace, cx).0, 1);
}

#[gpui::test]
fn a_shell_that_exits_takes_its_tab_without_asking(cx: &mut TestAppContext) {
    let script = r"printf '\033]133;A\007$ x\r\n\033]133;C;cmdline_url=x\007working'; read line";
    let (workspace, cx) = open(script, cx);
    wait_for_text(&workspace, "working", cx);
    add_busy(NewTab, &workspace, cx);
    cx.simulate_keystrokes("enter");
    wait("the tab to close", cx, |cx| state(&workspace, cx).0 == 1);
    assert!(!cx.has_pending_prompt());
}

#[gpui::test]
fn our_own_dialog_takes_the_keyboard_and_the_mouse(cx: &mut TestAppContext) {
    let (workspace, cx) = open_busy(cx);
    cx.update(|_, cx| terminal::prompt::install(cx));
    let ask = |cx: &mut VisualTestContext| {
        cx.dispatch_action(CloseWindow);
        cx.run_until_parked();
        assert!(cx.debug_bounds("dialog").is_some());
    };
    let is_asking = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.debug_bounds("dialog").is_some()
    };

    ask(cx);
    cx.simulate_keystrokes("x");
    assert!(is_asking(cx));
    // Clicking beside it doesn't reach what is behind, or take the keyboard.
    let beside = center("new-tab", cx);
    cx.simulate_click(beside, Modifiers::default());
    assert_eq!(state(&workspace, cx).0, 1);
    cx.simulate_keystrokes("escape");
    assert!(!is_asking(cx) && is_open(cx));
    let view = active(&workspace, cx);
    let focused = cx.update(|window, cx| view.read(cx).focus_handle().is_focused(window));
    assert!(focused);

    ask(cx);
    cx.simulate_keystrokes("tab enter");
    assert!(!is_asking(cx) && is_open(cx));
    ask(cx);
    let cancel = center("answer-1", cx);
    cx.simulate_click(cancel, Modifiers::default());
    assert!(!is_asking(cx) && is_open(cx));
    ask(cx);
    cx.simulate_keystrokes("enter");
    assert!(!is_open(cx));
}
