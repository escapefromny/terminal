//! Editing at the prompt with the mouse. A stand-in for a shell says which keys it was sent.

use super::*;
use terminal::view::{Cut, SelectInput};

/// "$ hello world", with the cursor at its end, and then the keys as `cat -v` writes them.
const LINE: &str = r"stty raw -echo
    printf '\033]133;A\007$ \033]133;B\007hello world'
    cat -vu > KEYS";

struct Keys(std::path::PathBuf);

impl Keys {
    #[track_caller]
    fn wait(&self, expected: &str, cx: &mut VisualTestContext) {
        wait(expected, cx, |_| {
            let sent = std::fs::read_to_string(&self.0).unwrap_or_default();
            assert!(sent.len() <= expected.len(), "sent {sent:?}");
            sent == expected
        });
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn open_line<'a>(
    name: &str,
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, Keys, &'a mut VisualTestContext) {
    open_script(name, LINE, cx)
}

fn open_script<'a>(
    name: &str,
    script: &str,
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, Keys, &'a mut VisualTestContext) {
    let file = format!("terminal-keys-{name}-{}", std::process::id());
    let keys = Keys(std::env::temp_dir().join(file));
    let script = script.replace("KEYS", &format!("'{}'", keys.0.display()));
    let (workspace, cx) = open(&script, cx);
    wait_for_text(&workspace, "world", cx);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    (workspace, keys, cx)
}

fn drag(from: usize, to: usize, cx: &mut VisualTestContext) {
    let (from, to) = (cell(from, cx), cell(to, cx));
    let none = Modifiers::default();
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    cx.simulate_mouse_move(to, MouseButton::Left, none);
    cx.simulate_mouse_up(to, MouseButton::Left, none);
}

#[gpui::test]
fn a_click_moves_the_cursor(cx: &mut TestAppContext) {
    let (workspace, keys, cx) = open_line("click", cx);
    // The "w" is at column 8, five before the end.
    let at = cell(8, cx);
    cx.simulate_click(at, Modifiers::default());
    keys.wait(&"^[[D".repeat(5), cx);
    active(&workspace, cx).read_with(cx, |view, _| {
        assert!(view.session().screen.lock().selected_block().is_none());
    });
}

#[gpui::test]
fn typing_replaces_what_is_selected(cx: &mut TestAppContext) {
    let (_, keys, cx) = open_line("type", cx);
    drag(8, 11, cx);
    cx.simulate_input("n");
    keys.wait("^[[D^[[D^?^?^?n", cx);
}

#[gpui::test]
fn backspace_only_removes_it(cx: &mut TestAppContext) {
    let (_, keys, cx) = open_line("backspace", cx);
    drag(2, 7, cx);
    cx.simulate_keystrokes("backspace");
    keys.wait(&("^[[D".repeat(6) + &"^?".repeat(5)), cx);
}

#[gpui::test]
fn everything_can_be_selected_and_cut(cx: &mut TestAppContext) {
    let (_, keys, cx) = open_line("cut", cx);
    cx.dispatch_action(SelectInput);
    cx.dispatch_action(Cut);
    assert_eq!(clipboard(cx).as_deref(), Some("hello world"));
    keys.wait(&"^?".repeat(11), cx);
}

#[cfg(not(target_os = "macos"))]
#[gpui::test]
fn control_a_and_x_select_and_cut_as_on_a_pc(cx: &mut TestAppContext) {
    let (workspace, keys, cx) = open_line("pc", cx);
    cx.simulate_keystrokes("ctrl-a");
    active(&workspace, cx).read_with(cx, |view, _| {
        let selected = view.session().screen.lock().selected_text();
        assert_eq!(selected.as_deref(), Some("hello world"));
    });
    cx.simulate_keystrokes("ctrl-x");
    assert_eq!(clipboard(cx).as_deref(), Some("hello world"));
    keys.wait(&"^?".repeat(11), cx);
}

#[cfg(not(target_os = "macos"))]
#[gpui::test]
fn control_x_is_the_shells_when_nothing_typed_is_selected(cx: &mut TestAppContext) {
    let (_, keys, cx) = open_line("pc-x", cx);
    cx.simulate_keystrokes("ctrl-x");
    keys.wait("^X", cx);
}

#[cfg(not(target_os = "macos"))]
#[gpui::test]
fn control_a_and_x_are_a_running_programs(cx: &mut TestAppContext) {
    let script = LINE.replace(r"\033]133;B\007", "");
    assert_ne!(script, LINE);
    let (_, keys, cx) = open_script("pc-program", &script, cx);
    drag(2, 7, cx);
    cx.simulate_keystrokes("ctrl-x ctrl-a");
    keys.wait("^X^A", cx);
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn control_a_and_x_are_the_shells_on_the_mac(cx: &mut TestAppContext) {
    let (_, keys, cx) = open_line("mac", cx);
    cx.simulate_keystrokes("ctrl-a ctrl-x");
    keys.wait("^A^X", cx);
}

#[gpui::test]
fn a_paste_replaces_what_is_selected(cx: &mut TestAppContext) {
    let (_, keys, cx) = open_line("paste", cx);
    cx.write_to_clipboard(ClipboardItem::new_string("you".into()));
    drag(8, 13, cx);
    cx.dispatch_action(terminal::view::Paste);
    keys.wait("^?^?^?^?^?you", cx);
}

#[gpui::test]
fn an_arrow_lets_go_at_that_end(cx: &mut TestAppContext) {
    let (_, keys, cx) = open_line("arrow", cx);
    drag(8, 11, cx);
    cx.simulate_keystrokes("left");
    keys.wait(&"^[[D".repeat(5), cx);
}

#[gpui::test]
fn shift_selects_from_the_keyboard(cx: &mut TestAppContext) {
    let (workspace, keys, cx) = open_line("shift", cx);
    let selected = |cx: &mut VisualTestContext| {
        active(&workspace, cx).read_with(cx, |view, _| view.session().screen.lock().selected_text())
    };
    cx.simulate_keystrokes("shift-left shift-left");
    assert_eq!(selected(cx).as_deref(), Some("ld"));
    keys.wait("^[[D^[[D", cx);
    cx.simulate_keystrokes("shift-up");
    assert_eq!(selected(cx).as_deref(), Some("hello world"));
    cx.simulate_keystrokes("shift-down");
    assert_eq!(selected(cx), None);
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "alt-shift-left"
    } else {
        "ctrl-shift-left"
    });
    assert_eq!(selected(cx).as_deref(), Some("world"));
    cx.simulate_input("you");
    assert_eq!(selected(cx), None);
    let moves = "^[[D".repeat(11) + &"^[[C".repeat(11) + &"^[[D".repeat(5);
    keys.wait(&(moves + &"^[[C".repeat(5) + &"^?".repeat(5) + "you"), cx);
}

#[gpui::test]
fn shift_at_the_ends_of_the_line_types_nothing(cx: &mut TestAppContext) {
    let (_, keys, cx) = open_line("shift-end", cx);
    cx.simulate_keystrokes("shift-right shift-right shift-down");
    cx.simulate_input("x");
    keys.wait("x", cx);
}
