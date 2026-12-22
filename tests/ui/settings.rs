use std::path::PathBuf;

use terminal::app::{LargerText, SmallerText, UsualTextSize, handle_text_size};
use terminal::settings;
use terminal::view::cell_size;
use terminal::workspace::{OpenSettings, SplitRight};

use super::*;

/// A settings file of its own, removed afterwards.
pub struct File(PathBuf);

impl File {
    pub fn read(&self) -> String {
        std::fs::read_to_string(&self.0).unwrap_or_default()
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.0.parent().unwrap());
    }
}

pub fn install(name: &str, cx: &mut TestAppContext) -> File {
    let folder = format!("terminal-ui-settings-{name}-{}", std::process::id());
    let path = std::env::temp_dir().join(folder).join("terminal.toml");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    cx.update(|cx| {
        settings::install(path.clone(), cx);
        handle_text_size(cx);
    });
    File(path)
}

pub fn click(selector: &'static str, cx: &mut VisualTestContext) {
    let at = center(selector, cx);
    cx.simulate_click(at, Modifiers::default());
}

#[gpui::test]
fn the_gear_opens_one_settings_tab(cx: &mut TestAppContext) {
    let (workspace, cx) = open("exec cat", cx);
    click("open-settings", cx);
    assert_eq!(state(&workspace, cx), (2, 1));
    assert!(cx.debug_bounds("settings").is_some());

    // From another tab it goes back to the one that is there.
    cx.dispatch_action(SelectTab(0));
    assert!(cx.debug_bounds("settings").is_none());
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-,"
    } else {
        "ctrl-,"
    });
    assert_eq!(state(&workspace, cx), (2, 1));

    cx.dispatch_action(CloseTab);
    assert_eq!(state(&workspace, cx), (1, 0));
    assert!(cx.debug_bounds("pane-0").is_some());
}

#[gpui::test]
fn settings_have_no_panes_but_other_tabs_open_beside_them(cx: &mut TestAppContext) {
    let (workspace, cx) = open("exec cat", cx);
    cx.dispatch_action(OpenSettings);
    cx.dispatch_action(SplitRight);
    assert_eq!(state(&workspace, cx), (2, 1));
    assert!(cx.debug_bounds("settings").is_some());
    cx.dispatch_action(NewTab);
    assert_eq!(state(&workspace, cx), (3, 2));
    assert!(cx.debug_bounds("pane-0").is_some());
}

#[gpui::test]
fn the_gear_is_across_from_the_window_buttons(cx: &mut TestAppContext) {
    let (_, cx) = open_with("exec cat", ButtonSource::Drawn, cx);
    let gear = center("open-settings", cx).x;
    let (tab, new_tab) = (center("tab-0", cx).x, center("new-tab", cx).x);
    match cx.debug_bounds("window-close") {
        Some(close) if close.left() > new_tab => assert!(gear < tab),
        _ => assert!(gear > new_tab),
    }
}

#[gpui::test]
fn text_size_changes_at_once_and_is_kept(cx: &mut TestAppContext) {
    let file = install("size", cx);
    let (workspace, cx) = open("exec cat", cx);
    let size = |cx: &mut VisualTestContext| cx.update(|window, cx| cell_size(window, cx));
    let columns = |cx: &mut VisualTestContext| {
        let layout = active(&workspace, cx).read_with(cx, |view, _| view.session().size());
        layout.columns
    };
    let (cell, before) = (size(cx), columns(cx));
    for _ in 0..4 {
        cx.dispatch_action(LargerText);
    }
    assert!(size(cx).width > cell.width);
    assert!(columns(cx) < before);
    assert!(file.read().contains("size = 17"), "{}", file.read());
    cx.dispatch_action(SmallerText);
    assert!(file.read().contains("size = 16"), "{}", file.read());
    cx.dispatch_action(UsualTextSize);
    assert_eq!((size(cx), columns(cx)), (cell, before));

    cx.dispatch_action(OpenSettings);
    click("larger", cx);
    assert!(file.read().contains("size = 14"), "{}", file.read());
    click("smaller", cx);
    assert!(file.read().contains("size = 13"), "{}", file.read());
}

#[gpui::test]
fn opacity_follows_the_mouse_and_is_kept_on_release(cx: &mut TestAppContext) {
    let file = install("opacity", cx);
    let (_, cx) = open("exec cat", cx);
    cx.dispatch_action(OpenSettings);
    let opacity = |cx: &mut VisualTestContext| cx.update(|_, cx| settings::opacity(cx));
    let slider = cx.debug_bounds("opacity").unwrap();
    let none = Modifiers::default();

    cx.simulate_mouse_down(slider.center(), MouseButton::Left, none);
    assert_eq!(opacity(cx), 0.65);
    // Well past the end, and off the slider.
    let past = point(slider.left() - px(100.0), slider.bottom() + px(100.0));
    cx.simulate_mouse_move(past, MouseButton::Left, none);
    assert_eq!(opacity(cx), settings::MIN_OPACITY);
    assert_eq!(file.read(), "");
    cx.simulate_mouse_up(past, MouseButton::Left, none);
    assert!(file.read().contains("opacity = 0.3"), "{}", file.read());

    cx.simulate_mouse_move(slider.center(), None, none);
    assert_eq!(opacity(cx), settings::MIN_OPACITY, "it was let go");
}

#[gpui::test]
fn an_edit_to_the_file_shows_without_a_restart(cx: &mut TestAppContext) {
    let file = install("edit", cx);
    let (_, cx) = open("exec cat", cx);
    let size = |cx: &mut VisualTestContext| cx.update(|window, cx| cell_size(window, cx));
    let before = size(cx);
    std::fs::write(&file.0, "[font]\nsize = 26").unwrap();
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    assert!(size(cx).width > before.width * 1.5);

    // What is wrong with it is shown.
    cx.dispatch_action(OpenSettings);
    assert!(cx.debug_bounds("settings-problems").is_none());
    std::fs::write(&file.0, "[font]\nsize = 2600").unwrap();
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    assert!(cx.debug_bounds("settings-problems").is_some());
    assert_eq!(size(cx), before);
}
