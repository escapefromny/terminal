//! Blocks as the mouse and keyboard see them.

use super::*;
use gpui::Action;
use terminal::view::{Copy, CopyCommand, CopyOutput, SelectNewerBlock, SelectOlderBlock};

/// Two finished commands, the second one a failure, then a prompt.
const SCRIPT: &str = r"
    printf '\033]133;A\007$ one\r\n\033]133;C;cmdline_url=one\007first\r\n\033]133;D;0\007'
    printf '\033]133;A\007$ two\r\n\033]133;C;cmdline_url=two\007second\r\n\033]133;D;1\007'
    printf '\033]133;A\007$ '
    sleep 60";

fn open_blocks(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let (workspace, cx) = open(SCRIPT, cx);
    wait("the blocks", cx, |cx| {
        active(&workspace, cx).read_with(cx, |view, _| view.session().screen.lock().count() == 3)
    });
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    (workspace, cx)
}

/// The middle of a row in one of these blocks, which are two rows each.
fn place(block: usize, row: usize, column: usize, cx: &mut VisualTestContext) -> Point<Pixels> {
    let height = cx
        .update(|window, _| terminal::view::cell_size(window))
        .height;
    let above = (height * 2.0 + px(16.0)) * block as f32 + height * row as f32;
    let first = cell(column, cx);
    point(first.x, first.y + above)
}

fn selected(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<u64> {
    active(workspace, cx).read_with(cx, |view, _| {
        let screen = view.session().screen.lock();
        screen.selected_block().map(|block| block.id)
    })
}

fn clipboard(cx: &mut VisualTestContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
}

#[gpui::test]
fn clicking_a_block_selects_it_to_copy(cx: &mut TestAppContext) {
    let (workspace, cx) = open_blocks(cx);
    let second = place(1, 0, 10, cx);
    cx.simulate_click(second, Modifiers::default());
    assert_eq!(selected(&workspace, cx), Some(1));

    for (copied, action) in [
        ("two\nsecond", Copy.boxed_clone()),
        ("two", CopyCommand.boxed_clone()),
        ("second", CopyOutput.boxed_clone()),
    ] {
        cx.update(|window, cx| window.dispatch_action(action, cx));
        cx.run_until_parked();
        assert_eq!(clipboard(cx).as_deref(), Some(copied));
    }

    // Clicking it again lets go, as does clicking the prompt.
    cx.simulate_click(second, Modifiers::default());
    assert_eq!(selected(&workspace, cx), None);
    cx.simulate_click(second, Modifiers::default());
    let prompt = place(2, 0, 10, cx);
    cx.simulate_click(prompt, Modifiers::default());
    assert_eq!(selected(&workspace, cx), None);
}

#[gpui::test]
fn text_can_be_dragged_across_blocks(cx: &mut TestAppContext) {
    let (workspace, cx) = open_blocks(cx);
    let (start, end) = (place(0, 1, 2, cx), place(1, 0, 5, cx));
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    assert_eq!(selected(&workspace, cx), None);
    cx.dispatch_action(Copy);
    assert_eq!(clipboard(cx).as_deref(), Some("rst\n$ two"));
}

#[gpui::test]
fn the_keyboard_steps_through_blocks(cx: &mut TestAppContext) {
    let (workspace, cx) = open_blocks(cx);
    cx.dispatch_action(SelectOlderBlock);
    assert_eq!(selected(&workspace, cx), Some(1));
    cx.dispatch_action(SelectOlderBlock);
    assert_eq!(selected(&workspace, cx), Some(0));
    cx.dispatch_action(SelectNewerBlock);
    assert_eq!(selected(&workspace, cx), Some(1));
    cx.simulate_keystrokes("escape");
    assert_eq!(selected(&workspace, cx), None);

    // Typing goes back to the prompt.
    cx.dispatch_action(SelectOlderBlock);
    cx.simulate_input("x");
    assert_eq!(selected(&workspace, cx), None);
}

#[gpui::test]
fn control_c_copies_a_selected_block(cx: &mut TestAppContext) {
    let (workspace, cx) = open_blocks(cx);
    cx.dispatch_action(SelectOlderBlock);
    cx.simulate_keystrokes("ctrl-c");
    assert_eq!(clipboard(cx).as_deref(), Some("two\nsecond"));
    assert_eq!(selected(&workspace, cx), None);
}
