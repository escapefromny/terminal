//! Typing, the clipboard, the mouse and sizing.

use super::*;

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
        assert!(view.session().screen.lock().selected().is_none());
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
