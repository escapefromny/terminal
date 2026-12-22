//! The menu on a block, and the buttons that appear on one.

use super::*;
use terminal::view::{Choice, Copy, Purpose};

/// Two finished commands, only the first of them in a repository, then a prompt.
const SCRIPT: &str = r"
    printf '\033]133;A;cwd=/work;branch=main\007$ one\r\n\033]133;C;cmdline_url=one\007first\r\nother\r\n\033]133;D;0\007'
    printf '\033]133;A;cwd=/tmp\007$ two\r\n\033]133;C;cmdline_url=two\007\033]133;D;1\007'
    printf '\033]133;A;cwd=/tmp\007$ '
    sleep 60";

fn open_blocks(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let (workspace, cx) = open(SCRIPT, cx);
    wait_for_blocks(&workspace, 3, cx);
    (workspace, cx)
}

/// A place in the first row of the output of the first block.
fn output(cx: &mut VisualTestContext) -> Point<Pixels> {
    let height = cx
        .update(|window, cx| terminal::view::cell_size(window, cx))
        .height;
    let first = cell(1, cx);
    point(first.x, first.y + height + px(OUTPUT_GAP))
}

/// A place on the second block's command.
fn second(cx: &mut VisualTestContext) -> Point<Pixels> {
    let height = cx
        .update(|window, cx| terminal::view::cell_size(window, cx))
        .height;
    let first = cell(1, cx);
    point(
        first.x,
        first.y + height * 3.0 + px(BLOCK_PADDING * 2.0 + OUTPUT_GAP),
    )
}

fn right_click(at: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
}

fn choices(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<Vec<Choice>> {
    active(workspace, cx).read_with(cx, |view, _| view.menu_choices().map(<[Choice]>::to_vec))
}

fn choose(selector: &'static str, cx: &mut VisualTestContext) {
    let row = center(selector, cx);
    cx.simulate_click(row, Modifiers::default());
}

fn terminal_is_focused(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> bool {
    let view = active(workspace, cx);
    cx.update(|window, cx| view.read(cx).focus_handle().is_focused(window))
}

#[gpui::test]
fn right_clicking_copies_parts_of_a_block(cx: &mut TestAppContext) {
    let (workspace, cx) = open_blocks(cx);
    for (selector, copied) in [
        ("menu-Copy", "one\nfirst\nother"),
        ("menu-CopyCommand", "one"),
        ("menu-CopyOutput", "first\nother"),
        ("menu-CopyFolder", "/work"),
        ("menu-CopyBranch", "main"),
    ] {
        let at = output(cx);
        right_click(at, cx);
        choose(selector, cx);
        assert_eq!(clipboard(cx).as_deref(), Some(copied));
        assert_eq!(choices(&workspace, cx), None);
        assert!(terminal_is_focused(&workspace, cx));
    }
}

#[gpui::test]
fn only_what_makes_sense_is_offered(cx: &mut TestAppContext) {
    use Choice::{Clear, Copy, CopyCommand, CopyFolder, Filter, Find};
    let (workspace, cx) = open_blocks(cx);
    // No output, and not in a repository.
    let at = second(cx);
    right_click(at, cx);
    let expected = [Copy, CopyCommand, CopyFolder, Find, Filter, Clear];
    assert_eq!(choices(&workspace, cx).unwrap(), expected);
    // Choosing something that isn't on offer does nothing.
    choose("menu-CopyOutput", cx);
    assert_eq!(clipboard(cx), None);
    assert!(choices(&workspace, cx).is_some());
    cx.simulate_keystrokes("escape");

    // At the prompt there is nothing to copy but where it is.
    let below = second(cx);
    right_click(point(below.x, below.y + px(200.0)), cx);
    let expected = [CopyFolder, Find, Clear];
    assert_eq!(choices(&workspace, cx).unwrap(), expected);
}

#[gpui::test]
fn copying_selected_text_wins(cx: &mut TestAppContext) {
    let (_, cx) = open_blocks(cx);
    let from = output(cx);
    let size = cx.update(|window, cx| terminal::view::cell_size(window, cx));
    let to = point(from.x + size.width * 3.0, from.y);
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    right_click(from, cx);
    choose("menu-Copy", cx);
    assert_eq!(clipboard(cx).as_deref(), Some("irs"));
}

#[gpui::test]
fn the_menu_works_from_the_keyboard(cx: &mut TestAppContext) {
    let (workspace, cx) = open_blocks(cx);
    let at = output(cx);
    right_click(at, cx);
    cx.simulate_keystrokes("x down down enter");
    assert_eq!(clipboard(cx).as_deref(), Some("one"));
    right_click(at, cx);
    cx.simulate_keystrokes("up enter");
    let count =
        active(&workspace, cx).read_with(cx, |view, _| view.session().screen.lock().count());
    assert_eq!(count, 1);
    // None of that reached the shell.
    assert!(!screen(&workspace, cx).contains('x'));
}

#[gpui::test]
fn clicking_elsewhere_only_closes_it(cx: &mut TestAppContext) {
    let (workspace, cx) = open_blocks(cx);
    let at = output(cx);
    right_click(at, cx);
    let tab = center("new-tab", cx);
    cx.simulate_click(tab, Modifiers::default());
    assert_eq!(choices(&workspace, cx), None);
    assert_eq!(state(&workspace, cx).0, 1);
    assert!(terminal_is_focused(&workspace, cx));
}

#[gpui::test]
fn buttons_appear_on_the_block_under_the_mouse(cx: &mut TestAppContext) {
    let (workspace, cx) = open_blocks(cx);
    assert!(cx.debug_bounds("more-0").is_none());
    let at = output(cx);
    cx.simulate_mouse_move(at, None, Modifiers::default());
    assert!(cx.debug_bounds("filter-0").is_some());
    assert!(cx.debug_bounds("more-1").is_none());

    // They stay while the mouse is on them.
    let more = center("more-0", cx);
    cx.simulate_mouse_move(more, None, Modifiers::default());
    cx.simulate_click(more, Modifiers::default());
    assert!(
        choices(&workspace, cx)
            .unwrap()
            .contains(&Choice::CopyBranch)
    );
    cx.simulate_keystrokes("escape");

    let filter = center("filter-0", cx);
    cx.simulate_click(filter, Modifiers::default());
    let purpose = active(&workspace, cx).read_with(cx, |view, _| view.bar());
    assert_eq!(purpose, Some(Purpose::Filter(0)));
}

#[gpui::test]
fn the_button_opens_a_menu_near_the_bottom_without_choosing(cx: &mut TestAppContext) {
    let (workspace, cx) = open_blocks(cx);
    // So short that the menu has to open over the button.
    cx.simulate_resize(gpui::size(px(400.0), px(260.0)));
    cx.run_until_parked();
    let at = output(cx);
    cx.simulate_mouse_move(at, None, Modifiers::default());
    let more = center("more-0", cx);
    cx.simulate_click(more, Modifiers::default());
    assert!(choices(&workspace, cx).is_some());
    assert_eq!(clipboard(cx), None);
    cx.dispatch_action(Copy);
}

/// A command of thirty columns, with its prompt, and output that fills any width.
const LONG: &str = r"
    printf '\033]133;A\007$ %028d\r\n\033]133;C;cmdline_url=long\007' 0
    printf '%0200d\r\n\033]133;D;0\007\033]133;A\007$ ' 0
    sleep 60";

/// Makes the terminal this many columns wide and points at the first block.
fn narrow_to(columns: usize, cx: &mut VisualTestContext) {
    let cell_width = cx
        .update(|window, cx| terminal::view::cell_size(window, cx))
        .width;
    let width = cell_width * columns as f32 + terminal::view::PADDING * 2.0 + px(1.0);
    cx.simulate_resize(gpui::size(width, px(600.0)));
    cx.run_until_parked();
    let command = cell(1, cx);
    // Nudged, so that it counts as a move wherever the mouse was before.
    cx.simulate_mouse_move(
        point(command.x + px(2.0), command.y),
        None,
        Modifiers::default(),
    );
    cx.simulate_mouse_move(command, None, Modifiers::default());
    cx.run_until_parked();
}

/// Which row of the command a button is on, if it is showing.
fn row_of(button: &'static str, cx: &mut VisualTestContext) -> Option<usize> {
    let first = cell(1, cx).y;
    let height = cx
        .update(|window, cx| terminal::view::cell_size(window, cx))
        .height;
    let button = cx.debug_bounds(button)?;
    assert_eq!(button.size.height, height);
    Some(((button.center().y - first) / height).round() as usize)
}

#[gpui::test]
fn buttons_go_where_they_fit(cx: &mut TestAppContext) {
    let (workspace, cx) = open(LONG, cx);
    wait_for_blocks(&workspace, 2, cx);
    for (columns, row) in [
        (80, Some(0)),
        // The command fits, but not with buttons after it.
        (32, None),
        (30, None),
        // It wraps, and its last row has space.
        (25, Some(1)),
        (16, None),
    ] {
        narrow_to(columns, cx);
        assert_eq!(row_of("more-0", cx), row, "{columns} columns");
        assert_eq!(row_of("filter-0", cx), row, "{columns} columns");
    }
}

#[gpui::test]
fn a_filter_always_shows(cx: &mut TestAppContext) {
    let (workspace, cx) = open(LONG, cx);
    wait_for_blocks(&workspace, 2, cx);
    cx.dispatch_action(terminal::view::FilterBlock);
    cx.simulate_input("0");
    cx.simulate_keystrokes("enter");
    narrow_to(30, cx);
    assert_eq!(row_of("filter-0", cx), Some(0));
    assert_eq!(row_of("more-0", cx), None);
}
