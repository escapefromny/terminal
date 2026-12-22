//! The command that stays at the top while its output scrolls, as the mouse sees it.

use super::*;
use terminal::view::{Copy, ScrollToTop};

/// A command with far more output than fits, then a prompt.
const SCRIPT: &str = r"
    printf '\033]133;A\007$ count\r\n\033]133;C;cmdline_url=count\007'
    i=100; while [ $i -lt 300 ]; do printf 'row %d\r\n' $i; i=$((i+1)); done
    printf '\033]133;D;0\007\033]133;A\007$ '
    sleep 60";

fn open_long(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let (workspace, cx) = open(SCRIPT, cx);
    wait("the output", cx, |cx| {
        active(&workspace, cx).read_with(cx, |view, _| view.session().screen.lock().count() == 2)
    });
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    (workspace, cx)
}

fn clipboard(cx: &mut VisualTestContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
}

fn drag(from: Point<Pixels>, to: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
}

#[gpui::test]
fn clicking_it_selects_its_block(cx: &mut TestAppContext) {
    let (workspace, cx) = open_long(cx);
    let command = cell(10, cx);
    cx.simulate_click(command, Modifiers::default());
    let selected = active(&workspace, cx).read_with(cx, |view, _| {
        let screen = view.session().screen.lock();
        screen.selected_block().map(|block| block.id)
    });
    assert_eq!(selected, Some(0));
    cx.dispatch_action(Copy);
    assert!(clipboard(cx).unwrap().starts_with("count\nrow 100\n"));
}

#[gpui::test]
fn its_text_can_be_selected(cx: &mut TestAppContext) {
    let (_, cx) = open_long(cx);
    let (from, to) = (cell(2, cx), cell(7, cx));
    drag(from, to, cx);
    cx.dispatch_action(Copy);
    assert_eq!(clipboard(cx).as_deref(), Some("count"));
}

#[gpui::test]
fn dragging_from_the_output_onto_it_scrolls_instead(cx: &mut TestAppContext) {
    let (_, cx) = open_long(cx);
    let command = cell(0, cx);
    let height = cx
        .update(|window, _| terminal::view::cell_size(window))
        .height;
    drag(point(command.x, command.y + height * 5.0), command, cx);
    cx.dispatch_action(Copy);
    // Only rows near the pointer, not everything back to the command.
    let copied = clipboard(cx).unwrap();
    assert!(!copied.contains("count"), "{copied}");
    assert!((3..10).contains(&copied.lines().count()), "{copied}");
}

#[gpui::test]
fn it_gives_way_to_the_real_one(cx: &mut TestAppContext) {
    let (_, cx) = open_long(cx);
    cx.dispatch_action(ScrollToTop);
    cx.run_until_parked();
    let first = cell(0, cx);
    let end = cell(7, cx);
    let height = cx
        .update(|window, _| terminal::view::cell_size(window))
        .height;
    drag(first, point(end.x, end.y + height), cx);
    cx.dispatch_action(Copy);
    assert_eq!(clipboard(cx).as_deref(), Some("$ count\nrow 100"));
}
