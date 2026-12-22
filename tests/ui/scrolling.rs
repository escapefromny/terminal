//! The prompt at the bottom, the scrollbar, and the button back to the bottom.

use super::settings_tab::click;
use super::*;
use terminal::workspace::OpenSettings;

/// A command with far more output than fits, then a prompt that repeats what is typed.
const LONG: &str = r"
    printf '\033]133;A\007$ count\r\n\033]133;C;cmdline_url=count\007'
    i=100; while [ $i -lt 300 ]; do printf 'row %d\r\n' $i; i=$((i+1)); done
    printf '\033]133;D;0\007\033]133;A\007$ '
    exec cat";

fn open_pinned<'a>(
    script: &str,
    blocks: usize,
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    let (workspace, cx) = open(script, cx);
    cx.update(|_, cx| settings::change(cx, |settings| settings.pinned_prompt = true));
    wait_for_blocks(&workspace, blocks, cx);
    (workspace, cx)
}

/// How much is above the view, and whether it is at the bottom.
fn scrolled(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> (f32, bool) {
    cx.run_until_parked();
    active(workspace, cx).read_with(cx, |view, _| {
        let mut screen = view.session().screen.lock();
        let above = screen.extent().map_or(0.0, |extent| extent.above);
        (above, screen.is_at_bottom())
    })
}

fn wheel(lines: f32, cx: &mut VisualTestContext) {
    let position = center("pane-0", cx);
    cx.simulate_event(gpui::ScrollEvent {
        position,
        delta: gpui::ScrollDelta::Lines(point(0.0, lines)),
        ..Default::default()
    });
}

#[gpui::test]
fn a_new_terminal_has_its_prompt_at_the_bottom(cx: &mut TestAppContext) {
    let (workspace, cx) = open_pinned(r"printf '\033]133;A\007$ '; exec cat", 1, cx);
    wait_for_text(&workspace, "$", cx);
    let pane = cx.debug_bounds("pane-0").unwrap();
    // Its text can be selected down there.
    let cell_height = cx.update(|_, cx| terminal::view::cell_size(cx)).height;
    let row = pane.bottom() - px(BLOCK_PADDING) - cell_height / 2.0;
    let start = point(pane.left() + terminal::view::PADDING + px(1.0), row);
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    let end = point(start.x + px(10.0), row);
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.dispatch_action(terminal::view::Copy);
    assert_eq!(clipboard(cx).as_deref(), Some("$"));
}

#[gpui::test]
fn typing_leaves_the_view_where_it_is_until_enter(cx: &mut TestAppContext) {
    let (workspace, cx) = open_pinned(LONG, 2, cx);
    let (bottom, _) = scrolled(&workspace, cx);
    wheel(10.0, cx);
    let (above, at_bottom) = scrolled(&workspace, cx);
    assert!(above < bottom && !at_bottom);
    cx.simulate_input("hello");
    wait_for_text(&workspace, "hello", cx);
    assert_eq!(scrolled(&workspace, cx), (above, false));
    cx.simulate_keystrokes("enter");
    assert!(scrolled(&workspace, cx).1);
}

#[gpui::test]
fn typing_goes_back_to_a_prompt_that_scrolled_away(cx: &mut TestAppContext) {
    let (workspace, cx) = open(LONG, cx);
    wait_for_blocks(&workspace, 2, cx);
    wheel(10.0, cx);
    assert!(!scrolled(&workspace, cx).1);
    cx.simulate_input("h");
    assert!(scrolled(&workspace, cx).1);
}

#[gpui::test]
fn the_button_goes_back_to_the_bottom(cx: &mut TestAppContext) {
    let (workspace, cx) = open_pinned(LONG, 2, cx);
    assert!(cx.debug_bounds("jump").is_none());
    wheel(10.0, cx);
    cx.run_until_parked();
    click("jump", cx);
    assert!(scrolled(&workspace, cx).1);
    assert!(cx.debug_bounds("jump").is_none());
}

#[gpui::test]
fn the_scrollbar_comes_and_goes(cx: &mut TestAppContext) {
    let (_, cx) = open_pinned(LONG, 2, cx);
    assert!(cx.debug_bounds("scrollbar").is_none());
    wheel(3.0, cx);
    cx.run_until_parked();
    assert!(cx.debug_bounds("scrollbar").is_some());
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    assert!(cx.debug_bounds("scrollbar").is_none());

    let pane = cx.debug_bounds("pane-0").unwrap();
    let edge = point(pane.right() - px(5.0), pane.center().y);
    cx.simulate_mouse_move(edge, None, Modifiers::default());
    assert!(cx.debug_bounds("scrollbar").is_some());
    cx.simulate_mouse_move(pane.center(), None, Modifiers::default());
    assert!(cx.debug_bounds("scrollbar").is_none());
}

#[gpui::test]
fn the_scrollbar_can_be_dragged(cx: &mut TestAppContext) {
    let (workspace, cx) = open_pinned(LONG, 2, cx);
    let (bottom, _) = scrolled(&workspace, cx);
    let pane = cx.debug_bounds("pane-0").unwrap();
    let edge = point(pane.right() - px(5.0), pane.center().y);
    cx.simulate_mouse_move(edge, None, Modifiers::default());
    let bar = cx.debug_bounds("scrollbar").unwrap();
    assert!(bar.bottom() < pane.bottom(), "it stops above the prompt");

    let held = center("scrollbar-thumb", cx);
    cx.simulate_mouse_down(held, MouseButton::Left, Modifiers::default());
    assert!(scrolled(&workspace, cx).1, "taking hold moves nothing");
    // Nobody keeps to the bar while dragging.
    let away = point(held.x - px(200.0), held.y - px(60.0));
    cx.simulate_mouse_move(away, MouseButton::Left, Modifiers::default());
    let (above, at_bottom) = scrolled(&workspace, cx);
    assert!(above > 0.0 && above < bottom && !at_bottom);
    let past = point(held.x, pane.top() - px(300.0));
    cx.simulate_mouse_move(past, MouseButton::Left, Modifiers::default());
    assert_eq!(scrolled(&workspace, cx).0, 0.0);
    cx.simulate_mouse_up(past, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(edge, None, Modifiers::default());
    assert_eq!(scrolled(&workspace, cx).0, 0.0, "it was let go");

    // A click on the track goes there.
    cx.simulate_click(edge, Modifiers::default());
    let middle = scrolled(&workspace, cx).0;
    assert!((0.3..0.8).contains(&(middle / bottom)), "{middle}");
}

#[gpui::test]
fn the_settings_say_where_the_prompt_goes(cx: &mut TestAppContext) {
    let file = settings_tab::install("prompt", cx);
    let (_, cx) = open("exec cat", cx);
    cx.update(|_, cx| settings::change(cx, |settings| settings.pinned_prompt = true));
    cx.dispatch_action(OpenSettings);
    click("pinned-prompt", cx);
    assert!(file.read().contains("pinned = false"), "{}", file.read());
}
