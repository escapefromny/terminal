use terminal::palette::Rgb;
use terminal::settings;
use terminal::workspace::OpenSettings;

use super::settings_tab::{click, install};
use super::*;

/// Lets the panel finish sliding in.
fn settle(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_millis(250));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

fn background(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Rgb {
    active(workspace, cx).read_with(cx, |view, _| view.palette().background)
}

#[gpui::test]
fn picking_a_theme_changes_every_terminal(cx: &mut TestAppContext) {
    let file = install("pick-theme", cx);
    // Asks what the background is, which an editor does to tell light from dark.
    let (workspace, cx) = open(
        "stty raw -echo; read -r go; printf '\\033]11;?\\007'; head -c 24 | od -An -c; sleep 60",
        cx,
    );
    let terminal = active(&workspace, cx);
    cx.dispatch_action(OpenSettings);
    assert!(cx.debug_bounds("themes").is_none());
    click("theme-Always", cx);
    settle(cx);
    click("choose-Dracula", cx);
    assert!(
        file.read().contains("name = \"Dracula\""),
        "{}",
        file.read()
    );
    assert!(cx.debug_bounds("themes").is_some(), "to try another");

    cx.simulate_keystrokes("escape");
    assert!(cx.debug_bounds("themes").is_none());
    cx.dispatch_action(SelectTab(0));
    assert_eq!(background(&workspace, cx), Rgb::hex(0x282a36));
    terminal.read_with(cx, |view, _| view.session().write(b"go\n".to_vec()));
    wait("the answer", cx, |cx| {
        let screen: String = screen(&workspace, cx).split_whitespace().collect();
        screen.contains("rgb:2828/2a2a/3636")
    });

    // New ones start out with it.
    cx.dispatch_action(NewTab);
    assert_eq!(background(&workspace, cx), Rgb::hex(0x282a36));
}

#[gpui::test]
fn following_the_system_asks_for_two_themes(cx: &mut TestAppContext) {
    let file = install("two-themes", cx);
    let (_, cx) = open("exec cat", cx);
    cx.dispatch_action(OpenSettings);
    click("follow-system", cx);
    assert!(cx.debug_bounds("theme-Always").is_none());
    click("theme-Light", cx);
    settle(cx);
    // Only those that fit.
    assert!(cx.debug_bounds("choose-Dracula").is_none());
    click("choose-GitHub Light", cx);
    assert!(file.read().contains("light = \"GitHub Light\""));
    let shown = cx.update(|_, cx| settings::palette(cx).background);
    assert_eq!(shown, Rgb::hex(0xffffff));

    click("theme-Dark", cx);
    settle(cx);
    assert!(cx.debug_bounds("choose-Dracula").is_some());
    assert!(cx.debug_bounds("choose-GitHub Light").is_none());
    click("close-themes", cx);
    assert!(cx.debug_bounds("themes").is_none());
}
