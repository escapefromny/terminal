//! The window driven as a user would, with real shells behind it.

use std::time::{Duration, Instant};

use gpui::{
    ClipboardItem, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualContext,
    VisualTestContext, point, px,
};
use terminal::app::bind_keys;
use terminal::session::SessionOptions;
use terminal::title_bar::{ButtonSource, MIN_GRAB_WIDTH};
use terminal::view::TerminalView;
use terminal::workspace::{CloseTab, NewTab, NextTab, PreviousTab, SelectTab, Workspace};

const TIMEOUT: Duration = Duration::from_secs(10);

/// Opens a window whose tabs each run `script`.
fn open<'a>(
    script: &str,
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    open_with(script, ButtonSource::NATIVE, cx)
}

fn open_with<'a>(
    script: &str,
    buttons: ButtonSource,
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    cx.executor().allow_parking();
    cx.update(bind_keys);
    let options = SessionOptions {
        command: Some(("/bin/sh".into(), vec!["-c".into(), script.into()])),
        working_directory: Some("/".into()),
    };
    let (workspace, cx) =
        cx.add_window_view(|window, cx| Workspace::new(options, buttons, window, cx));
    cx.run_until_parked();
    (workspace, cx)
}

fn active(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Entity<TerminalView> {
    workspace.read_with(cx, |workspace, _| workspace.active_view().unwrap().clone())
}

fn screen(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> String {
    active(workspace, cx).read_with(cx, |view, _| {
        use alacritty_terminal::grid::Dimensions;
        use alacritty_terminal::index::{Column, Line, Point};
        let term = view.session().term.lock();
        let end = Point::new(
            Line(term.screen_lines() as i32 - 1),
            Column(term.columns() - 1),
        );
        term.bounds_to_string(Point::new(Line(0), Column(0)), end)
    })
}

/// Shells answer on their own time, which the test clock knows nothing about.
#[track_caller]
fn wait(
    what: &str,
    cx: &mut VisualTestContext,
    mut done: impl FnMut(&mut VisualTestContext) -> bool,
) {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        cx.run_until_parked();
        if done(cx) {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[track_caller]
fn wait_for_text(workspace: &Entity<Workspace>, text: &str, cx: &mut VisualTestContext) {
    wait(text, cx, |cx| screen(workspace, cx).contains(text));
}

fn state(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> (usize, usize) {
    workspace.read_with(cx, |workspace, _| {
        (workspace.tab_count(), workspace.active_index())
    })
}

fn center(selector: &'static str, cx: &mut VisualTestContext) -> Point<Pixels> {
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not on screen"))
        .center()
}

/// The middle of a cell in the first row.
fn cell(column: usize, cx: &mut VisualTestContext) -> Point<Pixels> {
    let tab_bar = cx.debug_bounds("tab-0").unwrap().bottom();
    let size = cx.update(|window, _| terminal::view::cell_size(window));
    let x = terminal::view::PADDING + size.width * (column as f32 + 0.25);
    point(x, tab_bar + terminal::view::PADDING + size.height * 0.5)
}

#[gpui::test]
fn typing_and_keys_reach_the_shell(cx: &mut TestAppContext) {
    let (workspace, cx) = open("read line; echo \"got <$line>\"; sleep 60", cx);
    cx.simulate_input("hellp");
    cx.simulate_keystrokes("backspace");
    cx.simulate_input("o");
    cx.simulate_keystrokes("enter");
    wait_for_text(&workspace, "got <hello>", cx);
}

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
    let (_, cx) = open(r"printf '\033]0;busy\007'; sleep 60", cx);
    wait("the title", cx, |cx| {
        cx.window_title().as_deref() == Some("busy")
    });
    cx.dispatch_action(NewTab);
    assert_eq!(cx.window_title().as_deref(), Some("Terminal"));
}

#[gpui::test]
fn dragging_selects_text_to_copy(cx: &mut TestAppContext) {
    let (workspace, cx) = open("echo hello world; sleep 60", cx);
    wait_for_text(&workspace, "hello world", cx);
    let (start, end) = (cell(6, cx), cell(11, cx));
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.dispatch_action(terminal::view::Copy);
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("world"));

    // A plain click clears the selection, and copying nothing keeps the clipboard.
    cx.simulate_click(start, Modifiers::default());
    active(&workspace, cx).read_with(cx, |view, _| {
        assert!(view.session().term.lock().selection.is_none());
    });
    cx.dispatch_action(terminal::view::Copy);
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("world"));
}

#[gpui::test]
fn pasting_types_the_clipboard(cx: &mut TestAppContext) {
    let (workspace, cx) = open("read a; read b; echo \"got <$a> <$b>\"; sleep 60", cx);
    cx.write_to_clipboard(ClipboardItem::new_string("one\ntwo\n".into()));
    cx.dispatch_action(terminal::view::Paste);
    wait_for_text(&workspace, "got <one> <two>", cx);
}

#[gpui::test]
fn programs_receive_clicks_they_ask_for(cx: &mut TestAppContext) {
    let script = r"stty raw -echo; printf '\033[?1000h\033[?1006hready\r\n'
        dd bs=1 count=18 2>/dev/null | tr '\033' '^'; sleep 60";
    let (workspace, cx) = open(script, cx);
    wait_for_text(&workspace, "ready", cx);
    let position = cell(4, cx);
    cx.simulate_click(position, Modifiers::default());
    wait_for_text(&workspace, "^[<0;5;1M^[<0;5;1m", cx);
}

#[gpui::test]
fn resizing_the_window_resizes_the_shell(cx: &mut TestAppContext) {
    let (workspace, cx) = open("sleep 60", cx);
    let grid = |cx: &mut VisualTestContext| {
        active(&workspace, cx).read_with(cx, |view, _| view.session().size())
    };
    cx.simulate_resize(gpui::size(px(1000.0), px(700.0)));
    cx.run_until_parked();
    let large = grid(cx);
    cx.simulate_resize(gpui::size(px(500.0), px(350.0)));
    cx.run_until_parked();
    let small = grid(cx);
    assert!(small.columns < large.columns && small.lines < large.lines);

    // A new tab starts at the size it will be drawn at.
    cx.dispatch_action(NewTab);
    assert_eq!(grid(cx), small);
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
