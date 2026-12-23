use gpui::TestAppContext;

use super::*;

/// A history file of its own, removed afterwards.
struct File(PathBuf);

impl File {
    fn new(name: &str) -> Self {
        let folder = format!("terminal-history-{name}-{}", std::process::id());
        let path = std::env::temp_dir().join(folder).join("history");
        // One that exists isn't filled from the shell of whoever runs the tests.
        write_all(&path, &[]).unwrap();
        Self(path)
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.0.parent().unwrap());
    }
}

fn entry(command: &str, time: u64) -> Entry {
    Entry {
        command: command.into(),
        time: Some(time),
        folder: Some("/work".into()),
    }
}

fn commands(start: &str, cx: &mut App) -> Vec<String> {
    let found = matching(start, cx).into_iter();
    found.map(|entry| entry.command).collect()
}

#[test]
fn a_line_holds_any_command() {
    for command in ["ls", "a\tb\nc\\n\\", "echo é漢 '\r'"] {
        let mut entry = entry(command, 7);
        let line = write_line(&entry);
        assert!(!line.contains('\n'), "{line:?}");
        assert_eq!(read_line(&line), Some(entry.clone()));
        (entry.time, entry.folder) = (None, None);
        assert_eq!(read_line(&write_line(&entry)), Some(entry));
    }
    assert_eq!(read_line("nonsense"), None);
}

#[gpui::test]
fn commands_are_found_where_they_were_last_run(cx: &mut TestAppContext) {
    let file = File::new("found");
    cx.update(|cx| {
        install(file.0.clone(), cx);
        for (time, command) in ["ls", "cd work", "git log", "ls", "cd .."]
            .iter()
            .enumerate()
        {
            record(entry(command, time as u64), cx);
        }
        assert_eq!(commands("", cx), ["cd work", "git log", "ls", "cd .."]);
        assert_eq!(commands("cd", cx), ["cd work", "cd .."]);
        assert_eq!(commands("nothing", cx), [""; 0]);
        assert_eq!(matching("l", cx)[0].time, Some(3));
    });
}

#[gpui::test]
fn some_commands_are_not_kept(cx: &mut TestAppContext) {
    let file = File::new("kept");
    cx.update(|cx| {
        install(file.0.clone(), cx);
        for command in [" secret", "", "\n", &"x".repeat(LONGEST + 1)] {
            record(entry(command, 1), cx);
        }
        assert!(matching("", cx).is_empty());
    });
    assert_eq!(fs::read(&file.0).unwrap(), b"");
}

#[gpui::test]
fn copies_of_the_app_share_it(cx: &mut TestAppContext) {
    let file = File::new("shared");
    cx.update(|cx| {
        install(file.0.clone(), cx);
        record(entry("one", 1), cx);
        // Another copy, partway through writing its second.
        append(&file.0, b"2\t\ttwo\n3\t\tth").unwrap();
        assert_eq!(commands("", cx), ["one", "two"]);
        append(&file.0, b"ree\n").unwrap();
        assert_eq!(commands("", cx), ["one", "two", "three"]);
        write_all(&file.0, &[entry("new", 4)]).unwrap();
        assert_eq!(commands("", cx), ["new"]);
    });
}

#[gpui::test]
fn it_does_not_grow_forever(cx: &mut TestAppContext) {
    let file = File::new("long");
    let many: Vec<_> = (0..2 * MOST as u64 + 1)
        .map(|index| entry(&format!("echo {index}"), index))
        .collect();
    write_all(&file.0, &many).unwrap();
    cx.update(|cx| {
        install(file.0.clone(), cx);
        let kept = commands("", cx);
        assert_eq!(kept.len(), MOST);
        assert_eq!(kept.last().unwrap(), &format!("echo {}", 2 * MOST));
        record(entry("last", 0), cx);
        assert_eq!(commands("", cx).len(), MOST + 1);
    });
}

#[cfg(unix)]
#[test]
fn only_its_owner_can_read_it() {
    use std::os::unix::fs::PermissionsExt;
    let file = File::new("private");
    append(&file.0, b"1\t\tls\n").unwrap();
    let mode = fs::metadata(&file.0).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn how_long_ago_is_rounded_down() {
    let now = 100_000_000;
    for (seconds, expected) in [
        (0, "just now"),
        (59, "just now"),
        (60, "1 min ago"),
        (3599, "59 min ago"),
        (3600, "1 hour ago"),
        (7300, "2 hours ago"),
        (86_400, "1 day ago"),
        (13 * 86_400, "1 week ago"),
        (70 * 86_400, "2 months ago"),
        (800 * 86_400, "2 years ago"),
    ] {
        assert_eq!(ago(now - seconds, now), expected);
    }
    assert_eq!(ago(now + 5, now), "just now", "clocks can go back");
}

#[gpui::test]
fn the_newest_that_goes_on_is_suggested(cx: &mut TestAppContext) {
    let file = File::new("continuing");
    cx.update(|cx| {
        assert_eq!(continuing("l", cx), None);
        install(file.0.clone(), cx);
        let commands = ["ls -a", "ls -l", "ls", "ls ", "for a\ndo", "git a\tb"];
        for (time, command) in commands.iter().enumerate() {
            record(entry(command, time as u64), cx);
        }
        assert_eq!(continuing("l", cx).as_deref(), Some("ls "));
        assert_eq!(continuing("ls", cx).as_deref(), Some("ls -l"));
        assert_eq!(continuing("ls -a", cx), None);
        assert_eq!(continuing("for", cx), None);
        assert_eq!(continuing("git", cx), None);
    });
}
