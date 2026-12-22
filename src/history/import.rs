//! Reads the history a shell kept before ours began, once.

use std::path::{Path, PathBuf};

use super::Entry;

/// What the user's shell remembers, or `None` if we can't read that shell's.
pub(super) fn from_shell() -> Option<Vec<Entry>> {
    let shell = PathBuf::from(std::env::var_os("SHELL")?);
    if shell.file_name()? != "zsh" {
        return None;
    }
    let home = std::env::home_dir()?;
    let named = std::env::var_os("HISTFILE").map(PathBuf::from);
    let zdotdir = std::env::var_os("ZDOTDIR").map(|folder| Path::new(&folder).join(".zsh_history"));
    let files = [named, zdotdir, Some(home.join(".zsh_history"))];
    let bytes = files
        .into_iter()
        .flatten()
        .find_map(|file| std::fs::read(file).ok())?;
    Some(zsh(&bytes))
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

    fn read(bytes: &[u8]) -> Vec<(Option<u64>, String)> {
        let entries = zsh(bytes).into_iter();
        entries.map(|entry| (entry.time, entry.command)).collect()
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
