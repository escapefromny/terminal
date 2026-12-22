//! Tabs, dragging and window buttons.

use super::*;

#[gpui::test]
fn tabs_open_switch_and_close(cx: &mut TestAppContext) {
    let (workspace, cx) = open("sleep 60", cx);
    assert_eq!(state(&workspace, cx), (1, 0));
    cx.dispatch_action(NewTab);
    cx.dispatch_action(NewTab);
    assert_eq!(state(&workspace, cx), (3, 2));
    cx.dispatch_action(NextTab);
    assert_eq!(state(&workspace, cx), (3, 0));
    cx.dispatch_action(PreviousTab);
    assert_eq!(state(&workspace, cx), (3, 2));
    cx.dispatch_action(SelectTab(1));
    assert_eq!(state(&workspace, cx), (3, 1));
    cx.dispatch_action(SelectTab(7));
    assert_eq!(state(&workspace, cx), (3, 1));
    cx.dispatch_action(CloseTab);
    assert_eq!(state(&workspace, cx), (2, 1));
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn mac_shortcuts(cx: &mut TestAppContext) {
    let (workspace, cx) = open("sleep 60", cx);
    for (keys, expected) in [
        ("cmd-t", (2, 1)),
        ("cmd-t", (3, 2)),
        ("cmd-1", (3, 0)),
        ("cmd-9", (3, 2)),
        ("cmd-shift-]", (3, 0)),
        ("cmd-shift-[", (3, 2)),
        ("ctrl-tab", (3, 0)),
        ("ctrl-shift-tab", (3, 2)),
        ("cmd-w", (2, 1)),
    ] {
        cx.simulate_keystrokes(keys);
        assert_eq!(state(&workspace, cx), expected, "{keys}");
    }
}

#[gpui::test]
fn the_tab_bar_responds_to_clicks(cx: &mut TestAppContext) {
    let (workspace, cx) = open("read line; echo \"got <$line>\"; sleep 60", cx);
    let new_tab = center("new-tab", cx);
    cx.simulate_click(new_tab, Modifiers::default());
    assert_eq!(state(&workspace, cx), (2, 1));

    let first = center("tab-0", cx);
    cx.simulate_click(first, Modifiers::default());
    assert_eq!(state(&workspace, cx), (2, 0));

    // The terminal, not the tab bar, has the keyboard afterwards.
    cx.simulate_input("typed");
    cx.simulate_keystrokes("enter");
    wait_for_text(&workspace, "got <typed>", cx);

    let close = center("close-tab-0", cx);
    cx.simulate_click(close, Modifiers::default());
    assert_eq!(state(&workspace, cx), (1, 0));
    assert!(!screen(&workspace, cx).contains("typed"));
}

#[gpui::test]
fn a_background_tab_closes_when_its_shell_exits(cx: &mut TestAppContext) {
    let (workspace, cx) = open("read line", cx);
    cx.dispatch_action(NewTab);
    let second = active(&workspace, cx);
    let first = {
        cx.dispatch_action(SelectTab(0));
        let first = active(&workspace, cx);
        cx.dispatch_action(SelectTab(1));
        first
    };
    first.read_with(cx, |view, _| view.session().write(b"\r".to_vec()));
    wait("the first tab to close", cx, |cx| {
        state(&workspace, cx) == (1, 0)
    });
    assert_eq!(active(&workspace, cx), second);
}

#[gpui::test]
fn the_window_closes_with_its_last_tab(cx: &mut TestAppContext) {
    let (_, cx) = open("read line", cx);
    cx.simulate_keystrokes("enter");
    wait("the window to close", cx, |cx| cx.cx.windows().is_empty());
}

#[gpui::test]
fn the_window_title_follows_the_active_tab(cx: &mut TestAppContext) {
    // The process ID gives each tab its own title.
    let (_, cx) = open(r"printf '\033]0;busy %s\007' $$; sleep 60", cx);
    let busy = |title: &Option<String>| title.as_ref().is_some_and(|it| it.starts_with("busy"));
    wait("the first title", cx, |cx| busy(&cx.window_title()));
    let first = cx.window_title();

    cx.dispatch_action(NewTab);
    assert_ne!(cx.window_title(), first);
    wait("the second title", cx, |cx| busy(&cx.window_title()));
    assert_ne!(cx.window_title(), first);

    cx.dispatch_action(SelectTab(0));
    assert_eq!(cx.window_title(), first);
}

#[gpui::test]
fn there_is_always_room_to_grab_the_window(cx: &mut TestAppContext) {
    let (workspace, cx) = open("sleep 60", cx);
    cx.simulate_resize(gpui::size(px(500.0), px(350.0)));
    for _ in 0..12 {
        cx.dispatch_action(NewTab);
    }
    assert_eq!(state(&workspace, cx).0, 13);
    let grab = cx.debug_bounds("grab-end").unwrap();
    assert!(grab.size.width >= MIN_GRAB_WIDTH, "{grab:?}");
    assert!(grab.right() <= px(500.0), "{grab:?}");
    let new_tab = cx.debug_bounds("new-tab").unwrap();
    assert!(new_tab.right() <= grab.left(), "{new_tab:?} {grab:?}");
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn tabs_start_after_the_mac_buttons(cx: &mut TestAppContext) {
    let (_, cx) = open("sleep 60", cx);
    assert_eq!(cx.debug_bounds("tab-0").unwrap().left(), px(80.0));
    cx.update(|window, _| window.toggle_fullscreen());
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("tab-0").unwrap().left(), px(0.0));
}

#[gpui::test]
fn drawn_buttons_sit_in_the_bar_and_close_the_window(cx: &mut TestAppContext) {
    let (_, cx) = open_with("sleep 60", ButtonSource::Drawn, cx);
    // A desktop that draws its own title bar gets no second set of buttons.
    assert!(cx.debug_bounds("window-close").is_none());

    let handle = cx.window_handle();
    let tiling = gpui::Tiling::default();
    cx.simulate_window_decorations_change(handle, gpui::Decorations::Client { tiling });
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let grab = cx.debug_bounds("grab-end").unwrap();
    let close = cx.debug_bounds("window-close").unwrap();
    let minimize = cx.debug_bounds("window-minimize").unwrap();
    assert!(grab.right() <= minimize.left() && minimize.right() <= close.left());

    cx.simulate_click(close.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(cx.cx.windows().is_empty());
}

/// Presses the middle of a tab and drags it by `distance`, without letting go.
fn drag_tab(selector: &'static str, distance: Pixels, cx: &mut VisualTestContext) -> Point<Pixels> {
    let start = center(selector, cx);
    let end = point(start.x + distance, start.y);
    let step = if distance > px(0.0) {
        px(6.0)
    } else {
        px(-6.0)
    };
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(
        point(start.x + step, start.y),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    end
}

#[gpui::test]
fn dragging_a_tab_sideways_reorders_it(cx: &mut TestAppContext) {
    let (workspace, cx) = open("sleep 60", cx);
    cx.simulate_resize(gpui::size(px(1000.0), px(500.0)));
    cx.dispatch_action(NewTab);
    cx.dispatch_action(NewTab);
    cx.dispatch_action(SelectTab(0));
    let first = active(&workspace, cx);
    let slot = cx.debug_bounds("tab-0").unwrap();

    // Not far enough to pass its neighbor: it follows the pointer but keeps its place.
    let end = drag_tab("tab-0", px(60.0), cx);
    assert_eq!(state(&workspace, cx), (3, 0));
    assert_eq!(
        cx.debug_bounds("tab-0").unwrap().left(),
        slot.left() + px(60.0)
    );
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    assert_eq!(state(&workspace, cx), (3, 0));
    std::thread::sleep(Duration::from_millis(200));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("tab-0").unwrap(), slot);

    // Past everything, and past the end of the strip.
    let end = drag_tab("tab-0", px(700.0), cx);
    assert_eq!(state(&workspace, cx), (3, 2));
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    assert_eq!(state(&workspace, cx), (3, 2));
    assert_eq!(active(&workspace, cx), first);

    std::thread::sleep(Duration::from_millis(200));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let end = drag_tab("tab-2", px(-230.0), cx);
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    assert_eq!(state(&workspace, cx), (3, 1));
    assert_eq!(active(&workspace, cx), first);
}

#[gpui::test]
fn dragging_a_tab_over_the_terminal_does_not_select_text(cx: &mut TestAppContext) {
    let (workspace, cx) = open("echo hello world; sleep 60", cx);
    wait_for_text(&workspace, "hello world", cx);
    cx.dispatch_action(NewTab);
    wait_for_text(&workspace, "hello world", cx);
    let end = drag_tab("tab-1", px(-30.0), cx);
    let below = point(end.x, end.y + px(100.0));
    cx.simulate_mouse_move(below, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(below, MouseButton::Left, Modifiers::default());
    active(&workspace, cx).read_with(cx, |view, _| {
        assert!(view.session().term.lock().selection.is_none());
    });
    assert_eq!(state(&workspace, cx), (2, 1));
}

#[gpui::test]
fn a_release_outside_the_window_ends_the_drag(cx: &mut TestAppContext) {
    let (workspace, cx) = open("sleep 60", cx);
    cx.dispatch_action(NewTab);
    let end = drag_tab("tab-1", px(-30.0), cx);
    // No release arrives, only movement with the button up.
    cx.simulate_mouse_move(end, None, Modifiers::default());
    cx.simulate_mouse_move(point(px(90.0), end.y), None, Modifiers::default());
    assert_eq!(state(&workspace, cx), (2, 1));
}

#[gpui::test]
fn a_shell_can_exit_while_its_tab_is_dragged(cx: &mut TestAppContext) {
    let (workspace, cx) = open("read line", cx);
    cx.dispatch_action(NewTab);
    cx.dispatch_action(NewTab);
    let end = drag_tab("tab-2", px(-30.0), cx);
    active(&workspace, cx).read_with(cx, |view, _| view.session().write(b"\r".to_vec()));
    wait("the tab to close", cx, |cx| state(&workspace, cx).0 == 2);
    let next = point(end.x - px(200.0), end.y);
    cx.simulate_mouse_move(next, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(next, MouseButton::Left, Modifiers::default());
    assert_eq!(state(&workspace, cx), (2, 1));
}
