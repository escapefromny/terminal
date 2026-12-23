//! Application setup: key bindings, menus and the window.

use gpui::{App, KeyBinding, Menu, MenuItem, OsAction, actions};

use crate::history;
use crate::prompt;
use crate::restore;
use crate::session::SessionOptions;
use crate::settings::{self, Settings};
use crate::title_bar::ButtonSource;
use crate::view::{
    ClearBlocks, Copy, CopyCommand, CopyOutput, Cut, FilterBlock, Find, Paste, ScrollPageDown,
    ScrollPageUp, ScrollToBottom, ScrollToTop, SelectInput, SelectNewerBlock, SelectOlderBlock,
};
use crate::workspace::{
    ClosePane, CloseTab, CloseWindow, FocusPaneAbove, FocusPaneBelow, FocusPaneLeft,
    FocusPaneRight, NewTab, NewWindow, NextTab, OpenSettings, PreviousTab, SelectLastTab,
    SelectTab, SplitDown, SplitRight, Workspace,
};

mod window;

use window::APP_NAME;
pub use window::{APP_ID, window_size};
pub(crate) use window::{Place, open_window};

actions!(app, [Quit, LargerText, SmallerText, UsualTextSize]);

pub fn run() {
    gpui_platform::application().run(|cx: &mut App| {
        handle_without_window(cx);
        if let Some(path) = settings::default_path() {
            settings::install(path, cx);
        }
        if let Some(path) = history::default_path() {
            history::install(path, cx);
        }
        handle_text_size(cx);
        cx.on_window_closed(|cx, id| {
            restore::closed(id, cx);
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        // The Mac has a dialog of its own.
        if !cfg!(target_os = "macos") {
            prompt::install(cx);
        }
        bind_keys(cx);
        set_menus(cx);
        open_windows(cx);
        cx.activate(true);
    });
}

/// Opens the windows there were the last time, or else a new one.
fn open_windows(cx: &mut App) {
    let folder = restore::default_folder();
    let before = folder.map_or_else(Vec::new, |folder| restore::install(&folder, cx));
    cx.on_app_quit(|cx| {
        restore::quit(cx);
        async {}
    })
    .detach();
    if before.is_empty() {
        open_window(first_session(), ButtonSource::NATIVE, Place::Middle, cx);
    }
    for window in before {
        let place = Place::Again(Box::new(window));
        open_window(first_session(), ButtonSource::NATIVE, place, cx);
    }
}

/// Handles what can be asked for while no window has the keyboard, as from the Mac's dock.
pub fn handle_without_window(cx: &mut App) {
    cx.on_action(|_: &NewWindow, cx| {
        open_window(first_session(), ButtonSource::NATIVE, Place::Middle, cx);
    });
    cx.on_action(|_: &Quit, cx| {
        let mut windows = cx.windows().into_iter();
        let window = windows.find_map(|window| window.downcast::<Workspace>());
        let asked = window.map(|window| {
            window.update(cx, |workspace, window, cx| {
                workspace.ask_to_quit(window, cx);
            })
        });
        if !matches!(asked, Some(Ok(()))) {
            cx.quit();
        }
    });
}

fn first_session() -> SessionOptions {
    SessionOptions {
        working_directory: std::env::home_dir(),
        ..SessionOptions::default()
    }
}

/// Changes the size of terminal text from anywhere in the app.
pub fn handle_text_size(cx: &mut App) {
    fn change(cx: &mut App, change: impl FnOnce(&mut Settings)) {
        settings::change(cx, change);
        settings::save(cx);
    }
    cx.on_action(|_: &LargerText, cx| change(cx, |settings| settings.resize_text(1.0)));
    cx.on_action(|_: &SmallerText, cx| change(cx, |settings| settings.resize_text(-1.0)));
    cx.on_action(|_: &UsualTextSize, cx| {
        change(cx, |settings| settings.font_size = settings::DEFAULT_SIZE);
    });
}

/// Off the Mac, Ctrl alone belongs to the shell, so shortcuts add Shift as other terminals do.
pub fn bind_keys(cx: &mut App) {
    let mac = cfg!(target_os = "macos");
    let keys = |on_mac: &'static str, elsewhere: &'static str| if mac { on_mac } else { elsewhere };
    let terminal = Some("Terminal");

    cx.bind_keys([
        KeyBinding::new(keys("cmd-q", "ctrl-shift-q"), Quit, None),
        KeyBinding::new(keys("cmd-n", "ctrl-shift-n"), NewWindow, None),
        KeyBinding::new(keys("cmd-t", "ctrl-shift-t"), NewTab, None),
        KeyBinding::new(keys("cmd-w", "ctrl-shift-w"), CloseTab, None),
        KeyBinding::new(keys("cmd-shift-w", "ctrl-alt-w"), CloseWindow, None),
        KeyBinding::new(keys("cmd-d", "ctrl-shift-d"), SplitRight, None),
        KeyBinding::new(keys("cmd-shift-d", "ctrl-shift-e"), SplitDown, None),
        KeyBinding::new(keys("cmd-alt-left", "alt-shift-left"), FocusPaneLeft, None),
        KeyBinding::new(
            keys("cmd-alt-right", "alt-shift-right"),
            FocusPaneRight,
            None,
        ),
        KeyBinding::new(keys("cmd-alt-up", "alt-shift-up"), FocusPaneAbove, None),
        KeyBinding::new(keys("cmd-alt-down", "alt-shift-down"), FocusPaneBelow, None),
        KeyBinding::new(keys("cmd-,", "ctrl-,"), OpenSettings, None),
        // Larger is on the same key as "=", with or without Shift.
        KeyBinding::new(keys("cmd-+", "ctrl-+"), LargerText, None),
        KeyBinding::new(keys("cmd-=", "ctrl-="), LargerText, None),
        KeyBinding::new(keys("cmd--", "ctrl--"), SmallerText, None),
        KeyBinding::new(keys("cmd-0", "ctrl-0"), UsualTextSize, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, None),
        KeyBinding::new(keys("cmd-shift-]", "ctrl-pagedown"), NextTab, None),
        KeyBinding::new(keys("cmd-shift-[", "ctrl-pageup"), PreviousTab, None),
        KeyBinding::new(keys("cmd-c", "ctrl-shift-c"), Copy, terminal),
        KeyBinding::new(keys("cmd-v", "ctrl-shift-v"), Paste, terminal),
        KeyBinding::new(keys("cmd-x", "ctrl-shift-x"), Cut, terminal),
        KeyBinding::new(keys("cmd-a", "ctrl-shift-a"), SelectInput, terminal),
        KeyBinding::new(keys("cmd-shift-c", "ctrl-alt-c"), CopyCommand, terminal),
        KeyBinding::new(keys("cmd-alt-shift-c", "ctrl-alt-o"), CopyOutput, terminal),
        KeyBinding::new(keys("cmd-f", "ctrl-shift-f"), Find, terminal),
        KeyBinding::new(keys("alt-shift-f", "ctrl-alt-f"), FilterBlock, terminal),
        KeyBinding::new(keys("cmd-k", "ctrl-shift-k"), ClearBlocks, terminal),
        KeyBinding::new(keys("cmd-up", "ctrl-shift-up"), SelectOlderBlock, terminal),
        KeyBinding::new(
            keys("cmd-down", "ctrl-shift-down"),
            SelectNewerBlock,
            terminal,
        ),
        KeyBinding::new("shift-pageup", ScrollPageUp, terminal),
        KeyBinding::new("shift-pagedown", ScrollPageDown, terminal),
        KeyBinding::new("shift-home", ScrollToTop, terminal),
        KeyBinding::new("shift-end", ScrollToBottom, terminal),
        KeyBinding::new(keys("cmd-9", "alt-9"), SelectLastTab, None),
    ]);
    let digits = if mac {
        [
            "cmd-1", "cmd-2", "cmd-3", "cmd-4", "cmd-5", "cmd-6", "cmd-7", "cmd-8",
        ]
    } else {
        [
            "alt-1", "alt-2", "alt-3", "alt-4", "alt-5", "alt-6", "alt-7", "alt-8",
        ]
    };
    cx.bind_keys(
        digits
            .into_iter()
            .enumerate()
            .map(|(index, keys)| KeyBinding::new(keys, SelectTab(index), None)),
    );
}

fn set_menus(cx: &mut App) {
    cx.set_dock_menu(vec![MenuItem::action("New Window", NewWindow)]);
    cx.set_menus([
        Menu::new(APP_NAME).items([
            MenuItem::action("Settings…", OpenSettings),
            MenuItem::separator(),
            MenuItem::action(format!("Quit {APP_NAME}"), Quit),
        ]),
        Menu::new("Shell").items([
            MenuItem::action("New Window", NewWindow),
            MenuItem::action("New Tab", NewTab),
            MenuItem::action("Split Right", SplitRight),
            MenuItem::action("Split Down", SplitDown),
            MenuItem::separator(),
            MenuItem::action("Close Pane", ClosePane),
            MenuItem::action("Close Tab", CloseTab),
            MenuItem::action("Close Window", CloseWindow),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Cut", Cut, OsAction::Cut),
            MenuItem::os_action("Copy", Copy, OsAction::Copy),
            MenuItem::os_action("Paste", Paste, OsAction::Paste),
            MenuItem::action("Select Typed Text", SelectInput),
            MenuItem::separator(),
            MenuItem::action("Copy Block Command", CopyCommand),
            MenuItem::action("Copy Block Output", CopyOutput),
            MenuItem::separator(),
            MenuItem::action("Find…", Find),
        ]),
        Menu::new("Blocks").items([
            MenuItem::action("Select Previous Block", SelectOlderBlock),
            MenuItem::action("Select Next Block", SelectNewerBlock),
            MenuItem::separator(),
            MenuItem::action("Filter Block", FilterBlock),
            MenuItem::action("Clear Blocks", ClearBlocks),
        ]),
        Menu::new("View").items([
            MenuItem::action("Larger Text", LargerText),
            MenuItem::action("Smaller Text", SmallerText),
            MenuItem::action("Usual Text Size", UsualTextSize),
        ]),
        Menu::new("Window").items([
            MenuItem::action("Next Tab", NextTab),
            MenuItem::action("Previous Tab", PreviousTab),
            MenuItem::separator(),
            MenuItem::action("Pane on the Left", FocusPaneLeft),
            MenuItem::action("Pane on the Right", FocusPaneRight),
            MenuItem::action("Pane Above", FocusPaneAbove),
            MenuItem::action("Pane Below", FocusPaneBelow),
        ]),
    ]);
}
