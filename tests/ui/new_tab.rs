//! Where a new tab starts.

use super::*;
use std::path::{Path, PathBuf};

/// A folder with a symlink to it, removed afterwards.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("terminal-{name}-{}", std::process::id()));
        std::fs::create_dir_all(root.join("real one")).unwrap();
        std::os::unix::fs::symlink(root.join("real one"), root.join("link")).unwrap();
        Self(root)
    }

    fn link(&self) -> PathBuf {
        self.0.join("link")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Opens a shell that says where it started and then that it went to `folder`.
fn open_going_to<'a>(
    folder: &Path,
    after: &str,
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    let script = format!(
        r"printf '\033]133;A;cwd={}\007in %s.' $(pwd -L | tr '/ ' '=_'); {after} sleep 60",
        folder.display()
    );
    let (workspace, cx) = open(&script, cx);
    wait_for_text(&workspace, "in =.", cx);
    (workspace, cx)
}

/// How the script writes a path.
fn written(path: &Path) -> String {
    path.display()
        .to_string()
        .replace('/', "=")
        .replace(' ', "_")
}

/// The start of the screen, without how it wrapped.
fn started_in(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> String {
    wait_for_text(workspace, ".", cx);
    let shown = screen(workspace, cx).replace('\n', "");
    shown.split('.').next().unwrap().replace("in ", "")
}

#[gpui::test]
fn a_new_tab_starts_where_this_one_is(cx: &mut TestAppContext) {
    let folder = Folder::new("new-tab");
    let (workspace, cx) = open_going_to(&folder.link(), "", cx);
    cx.dispatch_action(NewTab);
    // By the path the shell used, not where the symlink leads.
    assert_eq!(started_in(&workspace, cx), written(&folder.link()));
}

#[gpui::test]
fn a_running_command_does_not_matter(cx: &mut TestAppContext) {
    let folder = Folder::new("new-tab-busy");
    let after = r"printf '\033]133;C;cmdline_url=ssh\007';";
    let (workspace, cx) = open_going_to(&folder.link(), after, cx);
    cx.dispatch_action(NewTab);
    assert_eq!(started_in(&workspace, cx), written(&folder.link()));
}

#[gpui::test]
fn a_folder_that_is_gone_is_not_used(cx: &mut TestAppContext) {
    let (workspace, cx) = open_going_to(Path::new("/no/such/folder"), "", cx);
    cx.dispatch_action(NewTab);
    assert_eq!(started_in(&workspace, cx), "=");
}

#[gpui::test]
fn a_shell_that_does_not_say_where_it_is_changes_nothing(cx: &mut TestAppContext) {
    let (workspace, cx) = open(r"printf 'in %s.' $(pwd | tr '/' '=');sleep 60", cx);
    wait_for_text(&workspace, "in =.", cx);
    cx.dispatch_action(NewTab);
    assert_eq!(started_in(&workspace, cx), "=");
}
