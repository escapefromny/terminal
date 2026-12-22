//! Splitting a tab into panes.

use super::*;
use terminal::view::Choice;
use terminal::workspace::{
    ClosePane, CloseWindow, FocusPaneAbove, FocusPaneBelow, FocusPaneLeft, FocusPaneRight,
    SplitDown, SplitRight,
};

fn pane(index: usize, cx: &mut VisualTestContext) -> Option<gpui::Bounds<Pixels>> {
    cx.run_until_parked();
    let names = ["pane-0", "pane-1", "pane-2", "pane-3"];
    cx.debug_bounds(names[index])
}

/// Which pane of the active tab has the keyboard, by where it is.
fn focused(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> bool {
    let view = active(workspace, cx);
    cx.update(|window, cx| view.read(cx).focus_handle().is_focused(window))
}

fn is_same(a: &Entity<TerminalView>, b: &Entity<TerminalView>) -> bool {
    a.entity_id() == b.entity_id()
}

#[gpui::test]
fn splitting_starts_a_shell_at_its_size(cx: &mut TestAppContext) {
    let (workspace, cx) = open("sleep 60", cx);
    let first = active(&workspace, cx);
    let whole = first.read_with(cx, |view, _| view.session().size());

    cx.dispatch_action(SplitRight);
    let second = active(&workspace, cx);
    assert!(!is_same(&first, &second) && focused(&workspace, cx));
    // Right from the start, before it has been drawn.
    let started = second.read_with(cx, |view, _| view.session().size());
    let (left, right) = (pane(0, cx).unwrap(), pane(1, cx).unwrap());
    assert_eq!(
        second.read_with(cx, |view, _| view.session().size()),
        started
    );
    assert!(started.columns < whole.columns / 2 + 1 && started.lines == whole.lines);
    let shrunk = first.read_with(cx, |view, _| view.session().size());
    assert!(shrunk.columns < whole.columns / 2 + 1);
    assert!(left.right() < right.left() && left.size.height == right.size.height);

    cx.dispatch_action(SplitDown);
    let below = pane(2, cx).unwrap();
    assert_eq!(below.left(), right.left());
    assert!(below.top() > right.top());
    // It is still one tab.
    assert_eq!(state(&workspace, cx), (1, 0));
}

#[gpui::test]
fn moving_between_panes(cx: &mut TestAppContext) {
    let (workspace, cx) = open("sleep 60", cx);
    let left = active(&workspace, cx);
    cx.dispatch_action(SplitRight);
    let above = active(&workspace, cx);
    cx.dispatch_action(SplitDown);
    let below = active(&workspace, cx);

    cx.dispatch_action(FocusPaneAbove);
    assert!(is_same(&active(&workspace, cx), &above));
    cx.dispatch_action(FocusPaneLeft);
    assert!(is_same(&active(&workspace, cx), &left) && focused(&workspace, cx));
    // There is nothing further that way.
    cx.dispatch_action(FocusPaneLeft);
    assert!(is_same(&active(&workspace, cx), &left));
    cx.dispatch_action(FocusPaneRight);
    cx.dispatch_action(FocusPaneBelow);
    assert!(is_same(&active(&workspace, cx), &below));

    let place = pane(0, cx).unwrap().center();
    cx.simulate_click(place, Modifiers::default());
    cx.run_until_parked();
    assert!(is_same(&active(&workspace, cx), &left) && focused(&workspace, cx));
}

#[gpui::test]
fn typing_goes_to_the_active_pane(cx: &mut TestAppContext) {
    let (workspace, cx) = open("cat", cx);
    let first = active(&workspace, cx);
    cx.dispatch_action(SplitRight);
    cx.simulate_input("second");
    wait_for_text(&workspace, "second", cx);
    cx.dispatch_action(FocusPaneLeft);
    cx.simulate_input("first");
    wait_for_text(&workspace, "first", cx);
    assert!(is_same(&active(&workspace, cx), &first));
    assert!(!screen(&workspace, cx).contains("second"));
}

#[gpui::test]
fn a_pane_goes_with_its_shell_and_the_tab_with_the_last(cx: &mut TestAppContext) {
    let (workspace, cx) = open("read line", cx);
    cx.dispatch_action(NewTab);
    let first = active(&workspace, cx);
    cx.dispatch_action(SplitRight);
    cx.simulate_keystrokes("enter");
    wait("the pane to close", cx, |cx| {
        cx.debug_bounds("pane-1").is_none()
    });
    assert!(is_same(&active(&workspace, cx), &first) && focused(&workspace, cx));
    assert_eq!(state(&workspace, cx).0, 2);
    cx.simulate_keystrokes("enter");
    wait("the tab to close", cx, |cx| state(&workspace, cx).0 == 1);
}

#[gpui::test]
fn closing_a_tab_takes_all_its_panes(cx: &mut TestAppContext) {
    let (workspace, cx) = open("sleep 60", cx);
    cx.dispatch_action(NewTab);
    cx.dispatch_action(SplitRight);
    cx.dispatch_action(SplitDown);
    cx.dispatch_action(CloseTab);
    assert_eq!(state(&workspace, cx), (1, 0));
    assert!(pane(1, cx).is_none() && focused(&workspace, cx));
    // Each tab has panes of its own.
    cx.dispatch_action(SplitRight);
    assert!(pane(1, cx).is_some());
    cx.dispatch_action(NewTab);
    assert!(pane(1, cx).is_none());
    cx.dispatch_action(CloseWindow);
    cx.run_until_parked();
    assert!(cx.cx.windows().is_empty());
}

#[gpui::test]
fn only_a_split_tab_offers_to_close_a_pane(cx: &mut TestAppContext) {
    let (workspace, cx) = open("sleep 60", cx);
    let right_click = |index: usize, cx: &mut VisualTestContext| {
        let at = pane(index, cx).unwrap().center();
        cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
        cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
        active(&workspace, cx).read_with(cx, |view, _| {
            view.menu_choices().unwrap().contains(&Choice::ClosePane)
        })
    };
    assert!(!right_click(0, cx));
    assert!(cx.debug_bounds("menu-ClosePane").is_none());
    cx.simulate_keystrokes("escape");
    cx.dispatch_action(ClosePane);
    assert_eq!(state(&workspace, cx).0, 1);

    let first = active(&workspace, cx);
    cx.dispatch_action(SplitRight);
    let second = active(&workspace, cx);
    // The one that was clicked, not the one that was active.
    assert!(right_click(0, cx));
    let close = center("menu-ClosePane", cx);
    cx.simulate_click(close, Modifiers::default());
    cx.run_until_parked();
    assert!(!is_same(&first, &second));
    assert!(is_same(&active(&workspace, cx), &second));
    assert!(pane(1, cx).is_none());
}

#[gpui::test]
fn dragging_a_divider(cx: &mut TestAppContext) {
    let (workspace, cx) = open("sleep 60", cx);
    cx.dispatch_action(SplitRight);
    let before = pane(0, cx).unwrap();
    let start = center("divider-0", cx);
    let end = point(start.x - px(200.0), start.y + px(30.0));
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    let after = pane(0, cx).unwrap();
    assert_eq!(after.size.width, before.size.width - px(200.0));
    // Letting go is the end of it, and no text was selected on the way.
    cx.simulate_mouse_move(start, None, Modifiers::default());
    assert_eq!(pane(0, cx).unwrap(), after);
    let selected = active(&workspace, cx).read_with(cx, |view, _| {
        view.session().screen.lock().selected().is_some()
    });
    assert!(!selected && focused(&workspace, cx));
}

#[gpui::test]
fn a_program_hears_of_no_click_in_another_pane(cx: &mut TestAppContext) {
    // Shows whatever it is sent, with the mouse turned on.
    let script = r"stty raw -echo; printf '\033[?1000h\033[?1006hready'; cat -v";
    let (workspace, cx) = open(script, cx);
    wait_for_text(&workspace, "ready", cx);
    let first = active(&workspace, cx);
    cx.dispatch_action(SplitRight);
    wait_for_text(&workspace, "ready", cx);
    let at = pane(1, cx).unwrap().center();
    cx.simulate_click(at, Modifiers::default());
    // Both the press and the release reach the one that was clicked.
    wait("the click", cx, |cx| screen(&workspace, cx).contains('m'));
    cx.dispatch_action(FocusPaneLeft);
    assert!(is_same(&active(&workspace, cx), &first));
    assert_eq!(screen(&workspace, cx), "ready");
}

#[gpui::test]
fn there_is_a_limit_to_splitting(cx: &mut TestAppContext) {
    let (_, cx) = open("sleep 60", cx);
    cx.simulate_resize(gpui::size(px(320.0), px(300.0)));
    cx.run_until_parked();
    cx.dispatch_action(SplitRight);
    assert!(pane(1, cx).is_some());
    cx.dispatch_action(SplitRight);
    assert!(pane(2, cx).is_none());
}
