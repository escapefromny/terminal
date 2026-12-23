//! Bringing back the windows there were the last time.
//!
//! Each running copy of the app keeps a file with its windows in it, saved as they change, so that a
//! crash or a restart of the computer loses little. It holds a lock next to the file for as long as
//! it runs. A file that nobody holds the lock of was left behind, and the next copy takes it over.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{App, Bounds, Global, Pixels, WindowId};
use serde::{Deserialize, Serialize};

use crate::history;
use crate::panes::{PaneId, Panes};
use crate::settings;
use crate::workspace::Workspace;

/// How often windows are asked what has changed.
pub const INTERVAL: Duration = Duration::from_secs(2);

/// Most rows to keep of each terminal.
pub const ROWS: usize = 1000;

/// Changes when there is something new to save of a terminal.
pub type Seen = (u64, usize, usize);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PaneState {
    pub folder: Option<String>,
    /// Its blocks, as [`crate::screen::Screen::record`] writes them.
    pub recording: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabState {
    pub panes: Panes,
    pub contents: HashMap<PaneId, PaneState>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowState {
    pub bounds: Option<Bounds<Pixels>>,
    pub tabs: Vec<TabState>,
    pub active: usize,
    /// When it was saved, in seconds since 1970.
    #[serde(default)]
    pub time: u64,
}

struct Store {
    path: PathBuf,
    /// Held for as long as the app runs.
    _lock: File,
    windows: Vec<(WindowId, WindowState)>,
}

impl Global for Store {}

/// Where the files are kept.
pub fn default_folder() -> Option<PathBuf> {
    Some(history::default_path()?.with_file_name("terminal-windows"))
}

/// Starts keeping track of windows, and returns the ones that were left behind.
pub fn install(folder: &Path, cx: &mut App) -> Vec<WindowState> {
    match take_over(folder) {
        Ok((store, windows)) => {
            cx.set_global(store);
            if settings::current(cx).restore {
                return windows;
            }
            // Turned off, there shouldn't be anything on disk either.
            forget(cx);
            Vec::new()
        }
        Err(err) => {
            log::error!("windows won't be brought back: {err}");
            Vec::new()
        }
    }
}

fn take_over(folder: &Path) -> io::Result<(Store, Vec<WindowState>)> {
    create_folder(folder)?;
    let mut left_behind = Vec::new();
    for entry in fs::read_dir(folder)?.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|it| it == "lock") {
            // Not being able to tell is as good as somebody holding it.
            let lock = open(OpenOptions::new().write(true), &path);
            if let Ok(lock) = lock
                && lock.try_lock().is_ok()
            {
                left_behind.push((path, lock));
            }
        }
    }

    let name = format!("{}-{}", std::process::id(), history::now());
    let path = folder.join(name).with_extension("json");
    let lock = open(
        OpenOptions::new().write(true).create(true).truncate(true),
        &path.with_extension("lock"),
    )?;
    lock.try_lock().map_err(io::Error::from)?;

    let mut windows = Vec::new();
    for (lock_path, _) in &left_behind {
        match read(&lock_path.with_extension("json")) {
            Ok(found) => windows.extend(found),
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => log::error!("could not read {}: {err}", lock_path.display()),
        }
    }
    // Ours before theirs goes, so there is always one to come back to.
    write(&path, &windows)?;
    for (lock_path, _) in &left_behind {
        let _ = fs::remove_file(lock_path.with_extension("json"));
        let _ = fs::remove_file(lock_path);
    }
    let store = Store {
        path,
        _lock: lock,
        windows: Vec::new(),
    };
    Ok((store, windows))
}

/// Notes how a window is now, and saves that if it is different.
pub fn update(id: WindowId, mut state: WindowState, cx: &mut App) {
    if cx.try_global::<Store>().is_none() || !settings::current(cx).restore {
        return;
    }
    let store = cx.global_mut::<Store>();
    let known = store.windows.iter_mut().find(|(known, _)| *known == id);
    match known {
        Some((_, before)) => {
            state.time = before.time;
            if *before == state {
                return;
            }
            state.time = history::now();
            *before = state;
        }
        None => {
            state.time = history::now();
            store.windows.push((id, state));
        }
    }
    store.save();
}

/// Lets go of a window that was closed. The last one is kept, as that is how many people quit.
pub fn closed(id: WindowId, cx: &mut App) {
    if cx.windows().is_empty() || cx.try_global::<Store>().is_none() {
        return;
    }
    let store = cx.global_mut::<Store>();
    store.windows.retain(|(known, _)| *known != id);
    store.save();
}

/// Saves everything as it is on the way out. If other copies of the app go on running, this one was
/// closed as a window is, and isn't kept.
pub fn quit(cx: &mut App) {
    for window in cx.windows() {
        let Some(window) = window.downcast::<Workspace>() else {
            continue;
        };
        let saved = window.update(cx, |workspace, window, cx| workspace.save(window, cx));
        if let Err(err) = saved {
            log::error!("could not save a window: {err:#}");
        }
    }
    if cx
        .try_global::<Store>()
        .is_some_and(|store| store.others_are_running())
    {
        forget(cx);
    }
}

/// Removes what has been saved.
pub fn forget(cx: &mut App) {
    if cx.try_global::<Store>().is_some() {
        let store = cx.global_mut::<Store>();
        store.windows.clear();
        let _ = fs::remove_file(&store.path);
    }
}

impl Store {
    fn save(&self) {
        let windows = self.windows.iter().map(|(_, state)| state);
        if let Err(err) = write(&self.path, &windows.collect::<Vec<_>>()) {
            log::error!("could not save the windows: {err}");
        }
    }

    fn others_are_running(&self) -> bool {
        let ours = self.path.with_extension("lock");
        let entries = self.path.parent().and_then(|it| fs::read_dir(it).ok());
        let mut paths = entries.into_iter().flatten().flatten().map(|it| it.path());
        paths.any(|path| {
            path.extension().is_some_and(|it| it == "lock")
                && path != ours
                && File::open(&path).is_ok_and(|lock| lock.try_lock().is_err())
        })
    }
}

fn read(path: &Path) -> io::Result<Vec<WindowState>> {
    let windows: Vec<WindowState> = serde_json::from_slice(&fs::read(path)?)?;
    let is_whole = |tab: &TabState| {
        let panes = tab.panes.ids();
        !panes.is_empty() && panes.iter().all(|id| tab.contents.contains_key(id))
    };
    let whole = windows.into_iter().filter_map(|mut window| {
        window.tabs.retain(is_whole);
        (!window.tabs.is_empty()).then_some(window)
    });
    Ok(whole.collect())
}

fn write<T: Serialize>(path: &Path, windows: &[T]) -> io::Result<()> {
    let partial = path.with_extension("partial");
    let mut file = open(
        OpenOptions::new().write(true).create(true).truncate(true),
        &partial,
    )?;
    file.write_all(&serde_json::to_vec(windows)?)?;
    fs::rename(&partial, path)
}

/// Private, as what is on a screen often is.
fn open(options: &mut OpenOptions, path: &Path) -> io::Result<File> {
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(options, 0o600);
    options.open(path)
}

fn create_folder(folder: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.recursive(true).create(folder)
}

/// What to say between what was there before and what is new.
pub fn note(time: u64) -> String {
    let when = i64::try_from(time)
        .ok()
        .and_then(|time| jiff::Timestamp::from_second(time).ok())
        .map(|time| time.to_zoned_datetime(jiff::tz::TimeZone::system()));
    match when {
        Some(when) => format!(
            "Previous session, restored from {}",
            when.strftime("%a %b %-d at %-I:%M %p")
        ),
        None => "Previous session, restored".into(),
    }
}

#[cfg(test)]
#[path = "restore_tests.rs"]
mod tests;
