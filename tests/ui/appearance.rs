//! Font, cursor and window size settings, as they show.

use terminal::app::window_size;
use terminal::settings;
use terminal::title_bar;
use terminal::view::{cell_size, grid_in};
use terminal::workspace::OpenSettings;

use super::settings_tab::{click, install};
use super::*;

#[gpui::test]
fn lists_open_pick_and_close(cx: &mut TestAppContext) {
    let file = install("lists", cx);
    let (_, cx) = open("exec cat", cx);
    cx.dispatch_action(OpenSettings);
    click("open-Weight", cx);
    // Light, normal, medium, …
    click("entry-2", cx);
    assert!(cx.debug_bounds("list").is_none());
    assert!(file.read().contains("weight = 500"), "{}", file.read());
    let weight = cx.update(|_, cx| settings::font(cx).weight.0);
    assert_eq!(weight, 500.0);

    click("open-Font", cx);
    assert!(cx.debug_bounds("list").is_some());
    cx.simulate_keystrokes("escape");
    assert!(cx.debug_bounds("list").is_none());
    click("open-Font", cx);
    // Anywhere else only closes it.
    click("blink", cx);
    assert!(cx.debug_bounds("list").is_none());
    assert!(!cx.update(|_, cx| settings::current(cx).blink));
}

#[gpui::test]
fn lines_can_be_further_apart(cx: &mut TestAppContext) {
    let file = install("line-height", cx);
    let (workspace, cx) = open("exec cat", cx);
    let lines = |cx: &mut VisualTestContext| {
        active(&workspace, cx).read_with(cx, |view, _| view.session().size().lines)
    };
    let before = (cx.update(|_, cx| cell_size(cx)), lines(cx));
    cx.dispatch_action(OpenSettings);
    for _ in 0..5 {
        click("apart", cx);
    }
    click("closer", cx);
    assert!(file.read().contains("line_height = 1.4"), "{}", file.read());
    cx.dispatch_action(SelectTab(0));
    let after = (cx.update(|_, cx| cell_size(cx)), lines(cx));
    assert_eq!(after.0.width, before.0.width);
    assert!(after.0.height > before.0.height && after.1 < before.1);
}

#[gpui::test]
fn the_cursor_is_the_one_chosen_until_a_program_asks(cx: &mut TestAppContext) {
    let file = install("cursor", cx);
    let (workspace, cx) = open(
        "stty -echo; read -r go; printf '\\033[3 q>'; read -r go; printf '\\033[0 q<'; sleep 60",
        cx,
    );
    let terminal = active(&workspace, cx);
    let style = |cx: &mut VisualTestContext| {
        terminal.read_with(cx, |view, _| {
            let style = view.session().screen.lock().term.cursor_style();
            (format!("{:?}", style.shape), style.blinking)
        })
    };
    assert_eq!(style(cx), ("Block".into(), false));
    cx.dispatch_action(OpenSettings);
    click("cursor-Bar", cx);
    assert_eq!(style(cx), ("Beam".into(), false));
    assert!(file.read().contains("shape = \"bar\""), "{}", file.read());

    cx.dispatch_action(SelectTab(0));
    terminal.read_with(cx, |view, _| view.session().write(b"\n".to_vec()));
    wait_for_text(&workspace, ">", cx);
    assert_eq!(style(cx), ("Underline".into(), true));
    terminal.read_with(cx, |view, _| view.session().write(b"\n".to_vec()));
    wait_for_text(&workspace, "<", cx);
    assert_eq!(style(cx), ("Beam".into(), false));

    // New ones start out with it.
    cx.dispatch_action(NewTab);
    let fresh = active(&workspace, cx).read_with(cx, |view, _| {
        view.session().screen.lock().term.cursor_style().shape
    });
    assert_eq!(format!("{fresh:?}"), "Beam");
}

#[gpui::test]
fn a_window_opens_at_the_size_that_was_set(cx: &mut TestAppContext) {
    let file = install("window-size", cx);
    let (_, cx) = open("exec cat", cx);
    let usual = cx.update(|_, cx| window_size(cx));
    cx.dispatch_action(OpenSettings);
    assert!(cx.debug_bounds("Columns").is_none());
    click("custom-size", cx);

    // Too few to use until the second digit. Clicking twice selects what was there.
    let type_over = |selector, text: &str, cx: &mut VisualTestContext| {
        let at = center(selector, cx);
        cx.simulate_event(gpui::MouseDownEvent {
            position: at,
            click_count: 3,
            button: MouseButton::Left,
            ..Default::default()
        });
        cx.simulate_event(gpui::MouseUpEvent {
            position: at,
            click_count: 3,
            button: MouseButton::Left,
            ..Default::default()
        });
        cx.simulate_input(text);
    };
    type_over("Columns", "9", cx);
    assert!(!file.read().contains("columns"), "{}", file.read());
    cx.simulate_input("0");
    type_over("Rows", "32", cx);
    assert!(file.read().contains("columns = 90"), "{}", file.read());
    assert!(file.read().contains("rows = 32"), "{}", file.read());

    let (size, grid) = cx.update(|_, cx| {
        let mut size = window_size(cx);
        let whole = size;
        size.height -= title_bar::HEIGHT;
        (whole, grid_in(size, cell_size(cx)))
    });
    assert_ne!(size, usual);
    assert_eq!((grid.columns, grid.lines), (90, 32));
}

#[gpui::test]
fn the_cursor_blinks_and_typing_starts_it_over(cx: &mut TestAppContext) {
    let _file = install("blink", cx);
    cx.update(|cx| settings::change(cx, |settings| settings.blink = true));
    let (workspace, cx) = open("exec cat", cx);
    // Only the window in use has a cursor that blinks.
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    let terminal = active(&workspace, cx);
    let shows = |focused, cx: &mut VisualTestContext| {
        cx.update(|_, cx| terminal.update(cx, |view, cx| view.cursor_shows(focused, cx)))
    };
    let pass = |millis, cx: &mut VisualTestContext| {
        cx.executor().advance_clock(Duration::from_millis(millis));
    };
    terminal.update(cx, |view, cx| view.type_bytes(b"a".to_vec(), cx));
    assert!(shows(true, cx));
    pass(600, cx);
    assert!(!shows(true, cx));
    pass(500, cx);
    assert!(shows(true, cx));

    pass(500, cx);
    assert!(!shows(true, cx));
    terminal.update(cx, |view, cx| view.type_bytes(b"b".to_vec(), cx));
    assert!(shows(true, cx));
    // The hollow one of a terminal without the keyboard stays.
    pass(600, cx);
    assert!(shows(false, cx));
}
