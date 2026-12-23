//! The commands that have been run, in every window and from one day to the next.
//!
//! They are kept in a file of our own, so that it is the same whichever shell ran them. Each is a
//! line added to its end, which any number of copies of the app can do at once.

use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{App, Global};

mod import;

/// Most commands to keep. The file can have twice as many before the oldest are dropped.
const MOST: usize = 20_000;

/// Longer than this is a pasted script rather than something to look for again.
const LONGEST: usize = 4096;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub command: String,
    /// When it was run, in seconds since 1970, if that is known.
    pub time: Option<u64>,
    /// Where it was run, if the shell said.
    pub folder: Option<String>,
}

struct Store {
    path: PathBuf,
    /// How much of the file has been read.
    read: u64,
    entries: Vec<Entry>,
}

impl Global for Store {}

/// Where the history is kept.
pub fn default_path() -> Option<PathBuf> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| Some(std::env::home_dir()?.join(".local/state")))?;
    Some(state.join("escapefromny").join("terminal-history"))
}

/// Loads the history. The first time, it starts out as the shell's own.
pub fn install(path: PathBuf, cx: &mut App) {
    if !path.exists()
        && let Some(entries) = import::from_shell()
        && let Err(err) = write_all(&path, &entries)
    {
        log::error!("could not start a history: {err}");
    }
    let mut store = Store {
        path,
        read: 0,
        entries: Vec::new(),
    };
    store.refresh();
    if store.entries.len() > 2 * MOST {
        store.entries.drain(..store.entries.len() - MOST);
        match write_all(&store.path, &store.entries) {
            Ok(length) => store.read = length,
            Err(err) => log::error!("could not shorten the history: {err}"),
        }
    }
    cx.set_global(store);
}

pub fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs())
}

/// Remembers a command. One typed with a space in front asks not to be.
pub fn record(entry: Entry, cx: &mut App) {
    let is_kept = !entry.command.starts_with(' ')
        && !entry.command.trim().is_empty()
        && entry.command.len() <= LONGEST;
    if !is_kept || cx.try_global::<Store>().is_none() {
        return;
    }
    let store = cx.global::<Store>();
    let line = format!("{}\n", write_line(&entry));
    if let Err(err) = append(&store.path, line.as_bytes()) {
        log::error!("could not remember a command: {err}");
    }
}

/// The commands that start this way, oldest first and each only where it was last run.
pub fn matching(start: &str, cx: &mut App) -> Vec<Entry> {
    if cx.try_global::<Store>().is_none() {
        return Vec::new();
    }
    let store = cx.global_mut::<Store>();
    store.refresh();
    let mut seen = HashSet::new();
    let newest_first = store.entries.iter().rev();
    let mut found: Vec<_> = newest_first
        .filter(|entry| entry.command.starts_with(start) && seen.insert(entry.command.as_str()))
        .cloned()
        .collect();
    found.reverse();
    found
}

/// The newest command that goes on from what is typed. Only one that is safe to show and type as
/// it is, on a single line.
pub fn continuing(start: &str, cx: &mut App) -> Option<String> {
    cx.try_global::<Store>()?;
    let store = cx.global_mut::<Store>();
    store.refresh();
    let mut newest_first = store.entries.iter().rev().map(|entry| &entry.command);
    let found = newest_first.find(|command| {
        let rest = command.strip_prefix(start);
        rest.is_some_and(|rest| !rest.trim().is_empty()) && !command.contains(char::is_control)
    });
    found.cloned()
}

impl Store {
    /// Reads what has been added since, by this copy of the app or another.
    fn refresh(&mut self) {
        match self.read_more() {
            Err(err) if err.kind() != io::ErrorKind::NotFound => {
                log::error!("could not read the history: {err}");
            }
            _ => {}
        }
    }

    fn read_more(&mut self) -> io::Result<()> {
        let mut file = fs::File::open(&self.path)?;
        if file.metadata()?.len() < self.read {
            // Another copy shortened it.
            self.read = 0;
            self.entries.clear();
        }
        file.seek(SeekFrom::Start(self.read))?;
        let mut added = Vec::new();
        file.read_to_end(&mut added)?;
        // A line that is still being written has no end yet. It is read the next time.
        let whole = added.iter().rposition(|&byte| byte == b'\n');
        let whole = whole.map_or(0, |end| end + 1);
        self.read += whole as u64;
        let text = String::from_utf8_lossy(&added[..whole]);
        self.entries.extend(text.lines().filter_map(read_line));
        Ok(())
    }
}

/// Private, as commands can have passwords in them.
fn open(options: &mut OpenOptions, path: &Path) -> io::Result<fs::File> {
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(options, 0o600);
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    options.open(path)
}

fn append(path: &Path, line: &[u8]) -> io::Result<()> {
    // All in one write, so lines from different copies of the app can't mix.
    open(OpenOptions::new().append(true).create(true), path)?.write_all(line)
}

fn write_all(path: &Path, entries: &[Entry]) -> io::Result<u64> {
    let lines: String = entries
        .iter()
        .map(|entry| format!("{}\n", write_line(entry)))
        .collect();
    let partial = path.with_extension(std::process::id().to_string());
    let mut options = OpenOptions::new();
    open(options.write(true).create(true).truncate(true), &partial)?.write_all(lines.as_bytes())?;
    fs::rename(&partial, path)?;
    Ok(lines.len() as u64)
}

/// The time, the folder and the command, with tabs between them.
fn write_line(entry: &Entry) -> String {
    let time = entry.time.map(|time| time.to_string()).unwrap_or_default();
    let folder = escape(entry.folder.as_deref().unwrap_or_default());
    format!("{time}\t{folder}\t{}", escape(&entry.command))
}

fn read_line(line: &str) -> Option<Entry> {
    let mut fields = line.splitn(3, '\t');
    let (time, folder, command) = (fields.next()?, fields.next()?, fields.next()?);
    Some(Entry {
        command: unescape(command),
        time: time.parse().ok(),
        folder: Some(unescape(folder)).filter(|folder| !folder.is_empty()),
    })
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}

fn unescape(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        plain.push(match character {
            '\\' => match characters.next() {
                Some('n') => '\n',
                Some('r') => '\r',
                Some('t') => '\t',
                Some(other) => other,
                None => '\\',
            },
            other => other,
        });
    }
    plain
}

/// How long ago something was, in the largest unit that fits.
pub fn ago(time: u64, now: u64) -> String {
    const UNITS: [(u64, &str); 6] = [
        (365 * 86_400, "year"),
        (30 * 86_400, "month"),
        (7 * 86_400, "week"),
        (86_400, "day"),
        (3600, "hour"),
        (60, "min"),
    ];
    let seconds = now.saturating_sub(time);
    let unit = UNITS.iter().find(|(length, _)| seconds >= *length);
    match unit.map(|(length, name)| (seconds / length, *name)) {
        None => "just now".into(),
        Some((count, "min")) => format!("{count} min ago"),
        Some((1, name)) => format!("1 {name} ago"),
        Some((count, name)) => format!("{count} {name}s ago"),
    }
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod tests;
