//! Reads the history a shell kept before ours began, once.

use std::path::PathBuf;

use super::Entry;

/// What the user's shell remembers, or `None` if we can't read that shell's.
pub(super) fn from_shell() -> Option<Vec<Entry>> {
    let shell = PathBuf::from(std::env::var_os("SHELL")?);
    let home = std::env::home_dir()?;
    let variable = |name: &str| std::env::var_os(name).map(PathBuf::from);
    type Read = fn(&[u8]) -> Vec<Entry>;
    let (files, read): (Vec<_>, Read) = match shell.file_name()?.to_str()? {
        "zsh" => {
            let zdotdir = variable("ZDOTDIR").map(|folder| folder.join(".zsh_history"));
            let usual = Some(home.join(".zsh_history"));
            (vec![variable("HISTFILE"), zdotdir, usual], zsh)
        }
        "bash" => {
            let usual = Some(home.join(".bash_history"));
            (vec![variable("HISTFILE"), usual], bash)
        }
        "fish" => {
            let data = variable("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"));
            (vec![Some(data.join("fish/fish_history"))], fish)
        }
        _ => return None,
    };
    let mut files = files.into_iter().flatten();
    let bytes = files.find_map(|file| std::fs::read(file).ok())?;
    Some(read(&bytes))
}

/// Reads bash's file. With times in it, everything between two of them is one command. Without,
/// there is no telling which lines belong together.
fn bash(bytes: &[u8]) -> Vec<Entry> {
    let text = String::from_utf8_lossy(bytes);
    let mut entries: Vec<Entry> = Vec::new();
    let mut time = None;
    let mut goes_on = false;
    for line in text.lines() {
        let stamp = line.strip_prefix('#').and_then(|it| it.parse::<u64>().ok());
        if stamp.is_some() {
            time = stamp;
            goes_on = false;
        } else if let Some(entry) = entries.last_mut().filter(|_| goes_on) {
            entry.command.push('\n');
            entry.command.push_str(line);
        } else if !line.trim().is_empty() {
            entries.push(Entry {
                command: line.to_owned(),
                time,
                folder: None,
            });
            goes_on = time.is_some();
        }
    }
    entries
}

/// Reads fish's file, which looks like YAML but has rules of its own.
fn fish(bytes: &[u8]) -> Vec<Entry> {
    let text = String::from_utf8_lossy(bytes);
    let mut entries: Vec<Entry> = Vec::new();
    for line in text.lines() {
        if let Some(command) = line.strip_prefix("- cmd: ") {
            entries.push(Entry {
                command: unescape(command),
                time: None,
                folder: None,
            });
        } else if let Some(time) = line.strip_prefix("  when: ")
            && let Some(entry) = entries.last_mut()
        {
            entry.time = time.trim().parse().ok();
        }
    }
    entries.retain(|entry| !entry.command.trim().is_empty());
    entries
}

/// Undoes how fish writes line breaks and backslashes.
fn unescape(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text.chars();
    while let Some(letter) = rest.next() {
        match (letter, rest.clone().next()) {
            ('\\', Some('n')) => plain.push('\n'),
            ('\\', Some('\\')) => plain.push('\\'),
            _ => {
                plain.push(letter);
                continue;
            }
        }
        rest.next();
    }
    plain
}

/// Reads zsh's file, in which entries can have the time they were run.
fn zsh(bytes: &[u8]) -> Vec<Entry> {
    let text = String::from_utf8_lossy(&unmetafy(bytes)).into_owned();
    let mut entries = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let mut command = line.to_owned();
        // A backslash at the end of a line says that the command goes on.
        while command.ends_with('\\') {
            let Some(next) = lines.next() else {
                break;
            };
            command.pop();
            command.push('\n');
            command.push_str(next);
        }
        let (time, command) = match stamped(&command) {
            Some((time, command)) => (Some(time), command.to_owned()),
            None => (None, command),
        };
        if !command.trim().is_empty() {
            entries.push(Entry {
                command,
                time,
                folder: None,
            });
        }
    }
    entries
}

/// Splits `: 1700000000:0;command`, whose second number is how long it took.
fn stamped(line: &str) -> Option<(u64, &str)> {
    let (stamp, command) = line.strip_prefix(": ")?.split_once(';')?;
    let (time, length) = stamp.split_once(':')?;
    length.parse::<u64>().ok()?;
    Some((time.trim().parse().ok()?, command))
}

/// Undoes how zsh writes bytes that mean something to it: a marker, then the byte with a bit
/// flipped.
fn unmetafy(bytes: &[u8]) -> Vec<u8> {
    const MARKER: u8 = 0x83;
    let mut plain = Vec::with_capacity(bytes.len());
    let mut bytes = bytes.iter();
    while let Some(&byte) = bytes.next() {
        plain.push(match (byte, byte == MARKER) {
            (_, true) => bytes.next().map_or(MARKER, |byte| byte ^ 0x20),
            (byte, false) => byte,
        });
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(entries: Vec<Entry>) -> Vec<(Option<u64>, String)> {
        let entries = entries.into_iter();
        entries.map(|entry| (entry.time, entry.command)).collect()
    }

    fn read(bytes: &[u8]) -> Vec<(Option<u64>, String)> {
        plain(zsh(bytes))
    }

    #[test]
    fn what_bash_kept() {
        let without = plain(bash(b"ls\n\n# a comment\nmake\n"));
        let expected = [(None, "ls"), (None, "# a comment"), (None, "make")];
        assert_eq!(without, expected.map(|(time, it)| (time, it.to_owned())));

        let file = b"before\n#1700000000\nfor i in 1 2\ndo echo $i\n\ndone\n#1700000001\nls\n";
        let expected = [
            (None, "before"),
            (Some(1_700_000_000), "for i in 1 2\ndo echo $i\n\ndone"),
            (Some(1_700_000_001), "ls"),
        ];
        let expected = expected.map(|(time, it)| (time, it.to_owned()));
        assert_eq!(plain(bash(file)), expected);
    }

    #[test]
    fn what_fish_kept() {
        let file = r"- cmd: echo a\\n: b
  when: 1700000000
- cmd: for i in 1 2\n    echo $i\nend
  when: 1700000001
  paths:
    - a/when: 5
- cmd: ls é
";
        let expected = [
            (Some(1_700_000_000), r"echo a\n: b"),
            (Some(1_700_000_001), "for i in 1 2\n    echo $i\nend"),
            (None, "ls é"),
        ];
        let expected = expected.map(|(time, it)| (time, it.to_owned()));
        assert_eq!(plain(fish(file.as_bytes())), expected);
    }

    #[test]
    fn entries_with_and_without_times() {
        let file = b"ls\n: 1700000000:0;echo a;b\n: not a stamp\n\n: 1700000001:12;make\n";
        let expected = [
            (None, "ls"),
            (Some(1_700_000_000), "echo a;b"),
            (None, ": not a stamp"),
            (Some(1_700_000_001), "make"),
        ];
        let expected = expected.map(|(time, command)| (time, command.to_owned()));
        assert_eq!(read(file), expected);
    }

    #[test]
    fn a_command_can_have_more_than_one_line() {
        let file = b": 5:0;for i in 1 2\\\ndo echo $i\\\ndone\nls\n";
        let command = "for i in 1 2\ndo echo $i\ndone".to_owned();
        assert_eq!(read(file), [(Some(5), command), (None, "ls".into())]);
        assert_eq!(read(b"cut \\"), [(None, "cut \\".into())]);
    }

    #[test]
    fn bytes_zsh_hides_come_back() {
        // How it writes "echo é漢": 0x83 and any of 0x84 to 0xa2 are marked.
        let file = b"echo \xc3\xa9\xe6\xbc\x83\x82";
        assert_eq!(read(file), [(None, "echo é漢".into())]);
    }
}
