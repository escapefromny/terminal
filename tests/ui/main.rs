//! The window driven as a user would, with real shells behind it.

mod appearance;
mod bar;
mod blocks;
mod closing;
mod control_c;
mod editing;
mod history_list;
mod menu;
mod new_tab;
mod new_window;
mod panes;
mod pinned;
mod restore;
mod scrolling;
#[path = "settings.rs"]
mod settings_tab;
mod suggest;
mod tab_bar;
mod tab_strip;
mod terminal_view;
mod themes;
mod window_frame;

use std::time::{Duration, Instant};

use gpui::{
    ClipboardItem, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualContext,
    VisualTestContext, point, px,
};
use terminal::app::bind_keys;
use terminal::screen::{BLOCK_PADDING, OUTPUT_GAP, rows};
use terminal::session::SessionOptions;
use terminal::settings;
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
    allow_many_shells();
    cx.update(|cx| {
        // Most tests look for things from the top of the view, where they are without this.
        if settings::path(cx).is_none() {
            settings::install("/nowhere/terminal.toml".into(), cx);
        }
        settings::change(cx, |settings| settings.pinned_prompt = false);
    });
    cx.executor().allow_parking();
    cx.update(bind_keys);
    let options = SessionOptions {
        command: Some(("/bin/sh".into(), vec!["-c".into(), script.into()])),
        working_directory: Some("/".into()),
        ..SessionOptions::default()
    };
    let (workspace, cx) =
        cx.add_window_view(|window, cx| Workspace::new(options, buttons, window, cx));
    cx.run_until_parked();
    (workspace, cx)
}

/// Test windows are never dropped, so shells add up until every test is done. Together they need more
/// files than Linux lets a process open unless it asks.
fn allow_many_shells() {
    use rustix::process::{Resource, getrlimit, setrlimit};
    let mut limit = getrlimit(Resource::Nofile);
    limit.current = limit.maximum.or(limit.current).map(|most| most.min(8192));
    // Where this isn't allowed the usual limit may do.
    let _ = setrlimit(Resource::Nofile, limit);
}

fn active(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Entity<TerminalView> {
    workspace.read_with(cx, |workspace, _| workspace.active_view().unwrap().clone())
}

fn screen(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> String {
    active(workspace, cx).read_with(cx, |view, _| {
        let screen = view.session().screen.lock();
        let block = screen.block(screen.count() - 1);
        rows::text(block.grid, (0, 0), (block.rows - 1, usize::MAX))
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

fn clipboard(cx: &mut VisualTestContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
}

/// Waits for this many blocks, counting the one in progress, and draws them.
#[track_caller]
fn wait_for_blocks(workspace: &Entity<Workspace>, count: usize, cx: &mut VisualTestContext) {
    wait("the blocks", cx, |cx| {
        active(workspace, cx).read_with(cx, |view, _| view.session().screen.lock().count() == count)
    });
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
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
    let size = cx.update(|_, cx| terminal::view::cell_size(cx));
    let x = terminal::view::PADDING + size.width * (column as f32 + 0.25);
    point(x, tab_bar + px(BLOCK_PADDING) + size.height * 0.5)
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
