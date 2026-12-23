//! The list of earlier commands, over a stand-in for a shell that edits its line.

use super::*;
use terminal::history::{self, Entry};

/// Enough of a line editor to type, paste and delete at, which says what it was asked to run.
const SHELL: &str = r#"stty raw -echo
    exec perl -e '
        $| = 1; my $line = "";
        sub prompt { print "\e]133;A;cwd=/tmp\a\$ \e]133;B\a\e[?2004h" }
        prompt();
        while (sysread STDIN, my $keys, 4096) {
            $keys =~ s/\e\[20[01]~|\e\[[CD]//g;
            for my $key (split //, $keys) {
                if ($key eq "\x7f") { print "\b \b" if length $line; chop $line }
                elsif ($key eq "\r") {
                    print "\r\n\e]133;C;cmdline_url=$line\aran $line\r\n\e]133;D;0\a";
                    $line = ""; prompt();
                }
                else { $line .= $key; print $key }
            }
        }'"#;

pub struct File(std::path::PathBuf);

impl Drop for File {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.0.parent().unwrap());
    }
}

pub fn open_with_history<'a>(
    name: &str,
    commands: &[&str],
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, File, &'a mut VisualTestContext) {
    let folder = format!("terminal-ui-history-{name}-{}", std::process::id());
    let path = std::env::temp_dir().join(folder).join("history");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "").unwrap();
    cx.update(|cx| {
        history::install(path.clone(), cx);
        for command in commands {
            let entry = Entry {
                command: (*command).to_owned(),
                time: Some(history::now()),
                folder: None,
            };
            history::record(entry, cx);
        }
    });
    let (workspace, cx) = open(SHELL, cx);
    cx.update(|_, cx| settings::change(cx, |settings| settings.pinned_prompt = true));
    wait_for_line(&workspace, "", cx);
    (workspace, File(path), cx)
}

#[track_caller]
pub fn wait_for_line(workspace: &Entity<Workspace>, line: &str, cx: &mut VisualTestContext) {
    wait(line, cx, |cx| {
        active(workspace, cx).read_with(cx, |view, _| {
            view.session().screen.lock().typed().as_deref() == Some(line)
        })
    });
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

fn is_open(cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds("recall").is_some()
}

#[gpui::test]
fn up_goes_back_and_down_returns(cx: &mut TestAppContext) {
    let (workspace, _file, cx) = open_with_history("up", &["one", "second", "three"], cx);
    cx.simulate_keystrokes("up");
    wait_for_line(&workspace, "three", cx);
    assert!(is_open(cx));
    // Faster than the shell can keep up with.
    cx.simulate_keystrokes("up up up");
    wait_for_line(&workspace, "one", cx);
    cx.simulate_keystrokes("down");
    wait_for_line(&workspace, "second", cx);
    cx.simulate_keystrokes("down down");
    wait_for_line(&workspace, "", cx);
    assert!(!is_open(cx));
}

#[gpui::test]
fn enter_runs_the_one_that_is_picked(cx: &mut TestAppContext) {
    let (workspace, _file, cx) = open_with_history("enter", &["one", "two"], cx);
    cx.simulate_keystrokes("up up enter");
    wait_for_blocks(&workspace, 2, cx);
    assert!(!is_open(cx));
    let output = active(&workspace, cx)
        .read_with(cx, |view, _| view.session().screen.lock().block(0).output());
    assert_eq!(output, "ran one");
    // Which makes it the newest.
    cx.simulate_keystrokes("up");
    wait_for_line(&workspace, "one", cx);
    cx.simulate_keystrokes("up");
    wait_for_line(&workspace, "two", cx);
}

#[gpui::test]
fn only_what_starts_like_the_line_is_listed(cx: &mut TestAppContext) {
    let (workspace, _file, cx) = open_with_history("start", &["git a", "ls", "git b"], cx);
    cx.simulate_input("git");
    wait_for_line(&workspace, "git", cx);
    cx.simulate_keystrokes("up up");
    wait_for_line(&workspace, "git a", cx);
    cx.simulate_keystrokes("escape");
    wait_for_line(&workspace, "git", cx);
    assert!(!is_open(cx));

    // With nothing to list, the key goes to the shell.
    cx.simulate_input("x");
    wait_for_line(&workspace, "gitx", cx);
    cx.simulate_keystrokes("up");
    assert!(!is_open(cx));
}

#[gpui::test]
fn typing_goes_on_from_the_one_that_is_picked(cx: &mut TestAppContext) {
    let (workspace, _file, cx) = open_with_history("type", &["one"], cx);
    cx.simulate_keystrokes("up");
    wait_for_line(&workspace, "one", cx);
    cx.simulate_input("s");
    wait_for_line(&workspace, "ones", cx);
    assert!(!is_open(cx));
}

#[gpui::test]
fn one_can_be_clicked(cx: &mut TestAppContext) {
    let (workspace, _file, cx) = open_with_history("click", &["one", "two", "three"], cx);
    cx.simulate_keystrokes("up");
    wait_for_line(&workspace, "three", cx);
    let at = center("recall-0", cx);
    cx.simulate_click(at, Modifiers::default());
    wait_for_line(&workspace, "one", cx);
    assert!(!is_open(cx));
}

#[gpui::test]
fn a_long_list_follows_the_one_that_is_picked(cx: &mut TestAppContext) {
    let many: Vec<_> = (0..40).map(|index| format!("run {index}")).collect();
    let many: Vec<_> = many.iter().map(String::as_str).collect();
    let (workspace, _file, cx) = open_with_history("long", &many, cx);
    cx.simulate_keystrokes("up");
    wait_for_line(&workspace, "run 39", cx);
    assert!(cx.debug_bounds("recall-31").is_some() && cx.debug_bounds("recall-30").is_none());
    for _ in 0..12 {
        cx.simulate_keystrokes("up");
    }
    wait_for_line(&workspace, "run 27", cx);
    assert!(cx.debug_bounds("recall-27").is_some() && cx.debug_bounds("recall-36").is_none());
    let panel = cx.debug_bounds("recall").unwrap();
    let row = cx.debug_bounds("recall-27").unwrap();
    assert!(panel.contains(&row.center()));
}

#[gpui::test]
fn turned_off_it_neither_lists_nor_remembers(cx: &mut TestAppContext) {
    let (workspace, file, cx) = open_with_history("off", &["one"], cx);
    cx.update(|_, cx| settings::change(cx, |settings| settings.history = false));
    cx.simulate_keystrokes("up");
    assert!(!is_open(cx));
    cx.simulate_input("two");
    cx.simulate_keystrokes("enter");
    wait_for_blocks(&workspace, 2, cx);
    let kept = std::fs::read_to_string(&file.0).unwrap();
    assert!(kept.contains("one") && !kept.contains("two"), "{kept}");
}
