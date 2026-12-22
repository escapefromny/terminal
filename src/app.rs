//! Application setup: key bindings, menus and the window.

use gpui::{
    App, Bounds, KeyBinding, Menu, MenuItem, OsAction, TitlebarOptions, WindowBackgroundAppearance,
    WindowBounds, WindowDecorations, WindowOptions, actions, prelude::*, px, size,
};

use crate::prompt;
use crate::session::SessionOptions;
use crate::title_bar::{self, ButtonSource};
use crate::view::{
    ClearBlocks, Copy, CopyCommand, CopyOutput, FilterBlock, Find, Paste, ScrollPageDown,
    ScrollPageUp, ScrollToBottom, ScrollToTop, SelectNewerBlock, SelectOlderBlock,
};
use crate::window_frame::WindowFrame;
use crate::workspace::{
    ClosePane, CloseTab, CloseWindow, FocusPaneAbove, FocusPaneBelow, FocusPaneLeft,
    FocusPaneRight, NewTab, NextTab, PreviousTab, SelectLastTab, SelectTab, SplitDown, SplitRight,
    Workspace,
};

actions!(app, [Quit]);

const APP_NAME: &str = "Terminal";
/// Desktops group windows by this, and cabbie will match it to treat us as a terminal.
pub const APP_ID: &str = "org.escapefromny.Terminal";

pub fn run() {
    gpui_platform::application().run(|cx: &mut App| {
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.on_window_closed(|cx, _| {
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
        open_window(cx);
        cx.activate(true);
    });
}

fn open_window(cx: &mut App) {
    let surface = WindowFrame::surface_for(size(px(960.0), px(620.0)));
    let bounds = Bounds::centered(None, surface, cx);
    let opening = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some(APP_NAME.into()),
                appears_transparent: true,
                traffic_light_position: Some(title_bar::system_button_position()),
            }),
            // The tab bar is the title bar, and moves the window itself.
            app_owns_titlebar_drag: true,
            window_decorations: Some(WindowDecorations::Client),
            // Off the Mac the shadow is ours, and what is behind it has to show through.
            window_background: if cfg!(target_os = "macos") {
                WindowBackgroundAppearance::Opaque
            } else {
                WindowBackgroundAppearance::Transparent
            },
            app_id: Some(APP_ID.into()),
            window_min_size: Some(size(px(320.0), px(200.0))),
            ..WindowOptions::default()
        },
        |window, cx| {
            let options = SessionOptions {
                working_directory: std::env::home_dir(),
                ..SessionOptions::default()
            };
            cx.new(|cx| Workspace::new(options, ButtonSource::NATIVE, window, cx))
        },
    );
    cx.spawn(async move |cx| {
        if let Err(err) = opening.await {
            log::error!("could not open a window: {err:#}");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
}

/// Off the Mac, Ctrl alone belongs to the shell, so shortcuts add Shift as other terminals do.
pub fn bind_keys(cx: &mut App) {
    let mac = cfg!(target_os = "macos");
    let keys = |on_mac: &'static str, elsewhere: &'static str| if mac { on_mac } else { elsewhere };
    let terminal = Some("Terminal");

    cx.bind_keys([
        KeyBinding::new(keys("cmd-q", "ctrl-shift-q"), Quit, None),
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
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, None),
        KeyBinding::new(keys("cmd-shift-]", "ctrl-pagedown"), NextTab, None),
        KeyBinding::new(keys("cmd-shift-[", "ctrl-pageup"), PreviousTab, None),
        KeyBinding::new(keys("cmd-c", "ctrl-shift-c"), Copy, terminal),
        KeyBinding::new(keys("cmd-v", "ctrl-shift-v"), Paste, terminal),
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
    cx.set_menus([
        Menu::new(APP_NAME).items([MenuItem::action(format!("Quit {APP_NAME}"), Quit)]),
        Menu::new("Shell").items([
            MenuItem::action("New Tab", NewTab),
            MenuItem::action("Split Right", SplitRight),
            MenuItem::action("Split Down", SplitDown),
            MenuItem::separator(),
            MenuItem::action("Close Pane", ClosePane),
            MenuItem::action("Close Tab", CloseTab),
            MenuItem::action("Close Window", CloseWindow),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Copy", Copy, OsAction::Copy),
            MenuItem::os_action("Paste", Paste, OsAction::Paste),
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
