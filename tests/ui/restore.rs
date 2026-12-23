//! Windows that come back with what was in them.

use super::*;
use terminal::restore::{self, WindowState};
use terminal::workspace::{OpenSettings, SplitDown, SplitRight};

/// A shell that has run one command, and says where it was started.
const RAN: &str = r"printf '\033]133;A;cwd=/usr\007$ make\r\n\033]133;C;cmdline_url=make\007'
    printf 'made\r\n\033]133;D;2\007\033]133;A;cwd=/usr\007'
    echo at $PWD; exec cat";

struct Folder(std::path::PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("terminal-ui-restore-{name}-{}", std::process::id());
        Self(std::env::temp_dir().join(name))
    }

    /// What is saved right now.
    fn saved(&self) -> Vec<WindowState> {
        let files = std::fs::read_dir(&self.0).unwrap().flatten();
        let mut files = files.map(|file| file.path());
        let file = files.find(|path| path.extension().is_some_and(|it| it == "json"));
        file.map_or_else(Vec::new, |file| {
            serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap()
        })
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn pass_time(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(restore::INTERVAL * 2);
    cx.run_until_parked();
}

/// Opens a window as it was saved, with other shells than it had.
fn open_again(
    state: WindowState,
    cx: &mut VisualTestContext,
) -> (Entity<Workspace>, &mut VisualTestContext) {
    let options = SessionOptions {
        command: Some(("/bin/sh".into(), vec!["-c".into(), RAN.into()])),
        working_directory: Some("/".into()),
        ..SessionOptions::default()
    };
    let window = cx.cx.add_window(|window, cx| {
        Workspace::opening(options, ButtonSource::NATIVE, Some(state), window, cx)
    });
    let workspace = window.root(&mut cx.cx).unwrap();
    let cx = VisualTestContext::from_window(window.into(), &cx.cx).into_mut();
    cx.run_until_parked();
    (workspace, cx)
}

fn blocks(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<String> {
    active(workspace, cx).read_with(cx, |view, _| {
        let screen = view.session().screen.lock();
        let blocks = (0..screen.count()).map(|index| {
            let block = screen.block(index);
            rows::text(block.grid, (0, 0), (block.rows - 1, usize::MAX))
        });
        blocks.collect()
    })
}

#[gpui::test]
fn a_window_comes_back_with_its_tabs_and_panes(cx: &mut TestAppContext) {
    let folder = Folder::new("tabs");
    cx.update(|cx| assert_eq!(restore::install(&folder.0, cx), []));
    let (workspace, cx) = open(RAN, cx);
    wait_for_text(&workspace, "at /", cx);
    cx.dispatch_action(OpenSettings);
    cx.dispatch_action(SelectTab(0));
    cx.dispatch_action(NewTab);
    cx.dispatch_action(SplitRight);
    cx.dispatch_action(SplitDown);
    wait_for_text(&workspace, "at /usr", cx);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let bounds = |cx: &mut VisualTestContext| {
        ["pane-0", "pane-1", "pane-2"].map(|pane| cx.debug_bounds(pane).unwrap())
    };
    let before = bounds(cx);
    pass_time(cx);

    let saved = folder.saved();
    assert_eq!(saved.len(), 1);
    // Settings aren't something to come back to.
    assert_eq!((saved[0].tabs.len(), saved[0].active), (2, 1));

    let (again, cx) = open_again(saved[0].clone(), cx);
    assert_eq!(state(&again, cx), (2, 1));
    wait_for_text(&again, "at /usr", cx);
    let shown = blocks(&again, cx);
    assert_eq!(shown[0], "$ make\nmade");
    assert!(
        shown[1].starts_with("Previous session, restored from "),
        "{shown:?}"
    );
    // And then what the new shell shows.
    assert_eq!(shown[2], "$ make\nmade");
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert_eq!(bounds(cx), before);
    active(&again, cx).read_with(cx, |view, _| {
        let screen = view.session().screen.lock();
        assert!(screen.block(0).info.failed(), "it failed then too");
    });
}

#[gpui::test]
fn it_saves_again_only_when_something_has_changed(cx: &mut TestAppContext) {
    let folder = Folder::new("changes");
    cx.update(|cx| restore::install(&folder.0, cx));
    let (workspace, cx) = open(RAN, cx);
    wait_for_text(&workspace, "at /", cx);
    pass_time(cx);
    let first = folder.saved();
    let file = std::fs::read_dir(&folder.0).unwrap().flatten();
    let mut file = file
        .map(|it| it.path())
        .filter(|it| it.extension().unwrap() == "json");
    let file = file.next().unwrap();
    std::fs::write(&file, "[]").unwrap();
    pass_time(cx);
    assert_eq!(folder.saved(), [], "nothing was written");
    cx.dispatch_action(NewTab);
    pass_time(cx);
    let second = folder.saved();
    assert_eq!((first[0].tabs.len(), second[0].tabs.len()), (1, 2));
}

#[gpui::test]
fn a_window_that_is_closed_stays_gone_unless_it_is_the_last(cx: &mut TestAppContext) {
    let folder = Folder::new("closed");
    cx.update(|cx| {
        restore::install(&folder.0, cx);
        cx.on_window_closed(|cx, id| restore::closed(id, cx))
            .detach();
    });
    let (first, cx) = open(RAN, cx);
    wait_for_text(&first, "at /", cx);
    pass_time(cx);
    let state = folder.saved().remove(0);
    let (_, second_cx) = open_again(state, cx);
    pass_time(second_cx);
    assert_eq!(folder.saved().len(), 2);
    second_cx.update(|window, _| window.remove_window());
    second_cx.run_until_parked();
    assert_eq!(folder.saved().len(), 1);
    cx.update(|window, _| window.remove_window());
    cx.cx.run_until_parked();
    assert_eq!(folder.saved().len(), 1);
}

#[gpui::test]
fn turned_off_nothing_is_kept(cx: &mut TestAppContext) {
    let folder = Folder::new("off");
    cx.update(|cx| restore::install(&folder.0, cx));
    let (workspace, cx) = open(RAN, cx);
    wait_for_text(&workspace, "at /", cx);
    pass_time(cx);
    assert_eq!(folder.saved().len(), 1);
    cx.dispatch_action(OpenSettings);
    super::settings_tab::click("restore", cx);
    cx.dispatch_action(NewTab);
    pass_time(cx);
    assert_eq!(folder.saved(), []);
}

#[gpui::test]
fn a_folder_that_is_gone_is_no_reason_to_fail(cx: &mut TestAppContext) {
    let folder = Folder::new("gone");
    cx.update(|cx| restore::install(&folder.0, cx));
    let (workspace, cx) = open(RAN, cx);
    wait_for_text(&workspace, "at /", cx);
    pass_time(cx);
    let mut saved = folder.saved().remove(0);
    for pane in saved.tabs[0].contents.values_mut() {
        pane.folder = Some("/no/such/folder".into());
    }
    let (again, cx) = open_again(saved, cx);
    wait_for_text(&again, "at /", cx);
    assert_eq!(state(&again, cx), (1, 0));
}

#[gpui::test]
fn what_was_cleared_does_not_come_back(cx: &mut TestAppContext) {
    let folder = Folder::new("cleared");
    cx.update(|cx| restore::install(&folder.0, cx));
    let (workspace, cx) = open(RAN, cx);
    wait_for_text(&workspace, "at /", cx);
    pass_time(cx);
    let recording = |saved: &WindowState| {
        let mut contents = saved.tabs[0].contents.values();
        contents.next().unwrap().recording.clone()
    };
    assert!(recording(&folder.saved()[0]).contains("made"));
    active(&workspace, cx).read_with(cx, |view, _| {
        view.session().screen.lock().clear_blocks();
    });
    pass_time(cx);
    assert_eq!(recording(&folder.saved()[0]), "");
}
