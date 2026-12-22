//! More than one window.

use terminal::app::{Quit, handle_without_window};
use terminal::workspace::{CloseWindow, NewWindow};

use super::*;

/// Says where it is, as our shell hook does, then what it was started in, and stays busy.
const BUSY: &str = r"printf '\033]133;A;cwd=/usr\007$ make\r\n\033]133;C;cmdline_url=make\007'
    echo in $PWD; sleep 60";

/// Opens another window and gives back its contents.
fn open_another(cx: &mut VisualTestContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let before = cx.cx.windows();
    cx.dispatch_action(NewWindow);
    cx.run_until_parked();
    let mut opened = cx.cx.windows();
    opened.retain(|window| !before.contains(window));
    let [window] = opened[..] else {
        panic!("{} windows opened", opened.len());
    };
    let window = window.downcast::<Workspace>().unwrap();
    let workspace = window.root(&mut cx.cx).unwrap();
    let cx = VisualTestContext::from_window(window.into(), &cx.cx).into_mut();
    (workspace, cx)
}

#[gpui::test]
fn a_new_window_starts_in_the_same_folder(cx: &mut TestAppContext) {
    let (first, cx) = open(BUSY, cx);
    wait_for_text(&first, "in /", cx);
    let (second, second_cx) = open_another(cx);
    wait_for_text(&second, "in /usr", second_cx);

    // They have nothing to do with each other.
    second_cx.dispatch_action(NewTab);
    assert_eq!(state(&second, second_cx).0, 2);
    assert_eq!(state(&first, cx).0, 1);
}

#[gpui::test]
fn closing_one_window_leaves_the_other(cx: &mut TestAppContext) {
    let (first, cx) = open("exec cat", cx);
    let (_, second_cx) = open_another(cx);
    second_cx.dispatch_action(CloseWindow);
    second_cx.run_until_parked();
    assert_eq!(cx.cx.windows().len(), 1);
    assert_eq!(state(&first, cx).0, 1);
}

#[gpui::test]
fn quitting_asks_about_every_window(cx: &mut TestAppContext) {
    let (first, cx) = open(BUSY, cx);
    wait_for_text(&first, "in /", cx);
    let (second, second_cx) = open_another(cx);
    wait_for_text(&second, "in /usr", second_cx);
    second_cx.dispatch_action(Quit);
    second_cx.run_until_parked();
    let (message, detail) = second_cx.pending_prompt().unwrap();
    assert_eq!(message, "Quit?");
    assert_eq!(detail, "These are still running:\nmake\nmake");
}

#[gpui::test]
fn quitting_asks_even_without_a_window_in_front(cx: &mut TestAppContext) {
    cx.update(handle_without_window);
    let (workspace, cx) = open(BUSY, cx);
    wait_for_text(&workspace, "in /", cx);
    cx.cx.update(|cx| cx.dispatch_action(&Quit));
    cx.run_until_parked();
    assert_eq!(cx.pending_prompt().unwrap().0, "Quit?");
}
