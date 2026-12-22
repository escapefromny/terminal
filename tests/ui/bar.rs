//! Typing what to find, and what to filter by.

use super::*;
use terminal::view::{Copy, FilterBlock, Find, Paste, Purpose, SelectOlderBlock};

/// Two commands with numbered rows, then a prompt.
const SCRIPT: &str = r"
    count() { i=$1; while [ $i -lt $2 ]; do printf 'Row %d\r\n' $i; i=$((i+1)); done; }
    printf '\033]133;A\007$ one\r\n\033]133;C;cmdline_url=one\007'; count 100 200
    printf '\033]133;D;0\007\033]133;A\007$ two\r\n\033]133;C;cmdline_url=two\007'; count 150 160
    printf '\033]133;D;0\007\033]133;A\007$ '
    sleep 60";

fn open_blocks(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let (workspace, cx) = open(SCRIPT, cx);
    wait_for_blocks(&workspace, 3, cx);
    (workspace, cx)
}

fn bar(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<Purpose> {
    active(workspace, cx).read_with(cx, |view, _| view.bar())
}

/// The current match and how many there are.
fn progress(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> (usize, usize) {
    active(workspace, cx).read_with(cx, |view, _| {
        let progress = view.session().screen.lock().find_progress();
        (progress.current, progress.total)
    })
}

/// What a block's filter leaves of its output.
fn left(workspace: &Entity<Workspace>, index: usize, cx: &mut VisualTestContext) -> usize {
    active(workspace, cx).read_with(cx, |view, _| {
        let screen = view.session().screen.lock();
        screen.block(index).shown_rows() - 1
    })
}

fn press(selector: &'static str, cx: &mut VisualTestContext) {
    let button = center(selector, cx);
    cx.simulate_click(button, Modifiers::default());
}

#[gpui::test]
fn finding_everywhere(cx: &mut TestAppContext) {
    let (workspace, cx) = open_blocks(cx);
    cx.dispatch_action(Find);
    assert_eq!(bar(&workspace, cx), Some(Purpose::Find(None)));
    cx.simulate_input("row 15");
    assert_eq!(progress(&workspace, cx).1, 20);

    let (first, _) = progress(&workspace, cx);
    cx.simulate_keystrokes("enter");
    assert_eq!(progress(&workspace, cx).0, first % 20 + 1);
    cx.simulate_keystrokes("shift-enter");
    assert_eq!(progress(&workspace, cx).0, first);
    press("find-down", cx);
    assert_eq!(progress(&workspace, cx).0, first % 20 + 1);

    press("match-case", cx);
    assert_eq!(progress(&workspace, cx).1, 0);
    press("match-case", cx);
    press("regex", cx);
    // The bar kept the keyboard through all of that.
    cx.simulate_input("[127]$");
    assert_eq!(progress(&workspace, cx).1, 6);

    cx.simulate_keystrokes("escape");
    assert_eq!(bar(&workspace, cx), None);
    assert_eq!(progress(&workspace, cx).1, 0);
    // None of it was typed at the shell.
    assert_eq!(screen(&workspace, cx), "$");
}

#[gpui::test]
fn finding_in_the_selected_block(cx: &mut TestAppContext) {
    let (workspace, cx) = open_blocks(cx);
    cx.dispatch_action(SelectOlderBlock);
    cx.dispatch_action(Find);
    assert_eq!(bar(&workspace, cx), Some(Purpose::Find(Some(1))));
    cx.simulate_input("row 15");
    assert_eq!(progress(&workspace, cx).1, 10);
}

#[gpui::test]
fn filtering_outlasts_the_bar_until_it_is_removed(cx: &mut TestAppContext) {
    let (workspace, cx) = open_blocks(cx);
    // With nothing selected, it is the newest block.
    cx.dispatch_action(FilterBlock);
    assert_eq!(bar(&workspace, cx), Some(Purpose::Filter(1)));
    cx.simulate_input("5");
    assert_eq!(left(&workspace, 1, cx), 10);
    cx.simulate_input("5");
    assert_eq!(left(&workspace, 1, cx), 1);
    press("more-context", cx);
    press("more-context", cx);
    assert_eq!(left(&workspace, 1, cx), 5);
    press("less-context", cx);
    press("invert", cx);
    press("less-context", cx);
    assert_eq!(left(&workspace, 1, cx), 9);

    // Enter keeps it, and it can be picked up again.
    cx.simulate_keystrokes("enter");
    assert_eq!(bar(&workspace, cx), None);
    assert_eq!(left(&workspace, 1, cx), 9);
    let button = center("filter-1", cx);
    cx.simulate_click(button, Modifiers::default());
    press("invert", cx);
    assert_eq!(left(&workspace, 1, cx), 1);
    cx.simulate_keystrokes("escape");
    assert_eq!(left(&workspace, 1, cx), 10);
    assert!(cx.debug_bounds("filter-1").is_none());
}

#[gpui::test]
fn an_empty_filter_does_not_linger(cx: &mut TestAppContext) {
    let (workspace, cx) = open_blocks(cx);
    cx.dispatch_action(FilterBlock);
    cx.simulate_keystrokes("enter");
    let filtered = active(&workspace, cx).read_with(cx, |view, _| {
        view.session().screen.lock().filter(1).is_some()
    });
    assert!(!filtered);
}

#[gpui::test]
fn the_shortcut_toggles_the_filter(cx: &mut TestAppContext) {
    let (workspace, cx) = open_blocks(cx);
    cx.dispatch_action(FilterBlock);
    cx.simulate_input("5");
    cx.dispatch_action(FilterBlock);
    assert_eq!(bar(&workspace, cx), None);
    assert_eq!(left(&workspace, 1, cx), 10);
}

#[gpui::test]
fn the_field_edits_like_any_other(cx: &mut TestAppContext) {
    let (workspace, cx) = open_blocks(cx);
    cx.dispatch_action(FilterBlock);
    cx.write_to_clipboard(ClipboardItem::new_string("Row 15".into()));
    cx.dispatch_action(Paste);
    assert_eq!(left(&workspace, 1, cx), 10);
    cx.simulate_keystrokes("shift-left shift-left");
    cx.dispatch_action(Copy);
    assert_eq!(clipboard(cx).as_deref(), Some("15"));
    cx.simulate_input("152");
    assert_eq!(left(&workspace, 1, cx), 1);
    // Clicking in it moves the cursor rather than picking the block behind.
    let field = cx.debug_bounds("field").unwrap();
    let start = point(field.left() + px(1.0), field.center().y);
    cx.simulate_click(start, Modifiers::default());
    cx.simulate_input("x");
    assert_eq!(left(&workspace, 1, cx), 0);
    cx.simulate_keystrokes("backspace");
    assert_eq!(left(&workspace, 1, cx), 1);
}

#[gpui::test]
fn the_bar_stays_in_view(cx: &mut TestAppContext) {
    let (_, cx) = open_blocks(cx);
    for (width, height) in [(1000.0, 700.0), (320.0, 200.0)] {
        cx.simulate_resize(gpui::size(px(width), px(height)));
        cx.dispatch_action(FilterBlock);
        cx.run_until_parked();
        let bar = cx.debug_bounds("bar").unwrap();
        assert!(bar.left() >= px(0.0) && bar.right() <= px(width), "{bar:?}");
        assert!(
            bar.top() >= px(38.0) && bar.bottom() <= px(height),
            "{bar:?}"
        );
        cx.simulate_keystrokes("escape");
    }
}

/// A command that goes on repeating what is typed at it.
const RUNNING: &str = r"
    printf '\033]133;A\007$ tail\r\n\033]133;C;cmdline_url=tail\007one\r\ntwo\r\n'
    cat";

#[gpui::test]
fn a_running_command_can_be_filtered(cx: &mut TestAppContext) {
    let (workspace, cx) = open(RUNNING, cx);
    wait_for_text(&workspace, "two", cx);
    let shown = |cx: &mut VisualTestContext| -> Vec<String> {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        active(&workspace, cx).read_with(cx, |view, _| {
            let screen = view.session().screen.lock();
            let block = screen.block(0);
            let row = |shown| {
                let row = block.row_at(shown);
                rows::text(block.grid, (row, 0), (row, usize::MAX))
            };
            (0..block.shown_rows()).map(row).collect()
        })
    };
    cx.dispatch_action(FilterBlock);
    assert_eq!(bar(&workspace, cx), Some(Purpose::Filter(0)));
    cx.simulate_input("two");
    assert_eq!(shown(cx), ["$ tail", "two", ""]);
    cx.simulate_keystrokes("enter");
    assert!(cx.debug_bounds("filter-0").is_some());

    // The keyboard is back with the command, whose output keeps being filtered.
    cx.simulate_input("three");
    cx.simulate_keystrokes("enter");
    // Typing during the answer could put both on one row.
    wait("the first answer", cx, |cx| {
        screen(&workspace, cx).matches("three").count() == 2
    });
    cx.simulate_input("two more");
    cx.simulate_keystrokes("enter");
    // Once as it was typed and once from the command.
    wait("the command's answer", cx, |cx| shown(cx).len() == 5);
    assert_eq!(shown(cx), ["$ tail", "two", "two more", "two more", ""]);
}
