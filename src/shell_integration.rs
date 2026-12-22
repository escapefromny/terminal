//! Gets zsh to mark its prompts and commands, without touching the user's own startup files.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::{fs, io};

const ZSHENV: &str = include_str!("../shell/zshenv");

/// The environment that makes a shell load our marks, or nothing if we can't do that for it. A
/// shell without marks still works, as one long block.
pub fn environment(shell: Option<&str>, zdotdir: Option<&str>) -> HashMap<String, String> {
    let is_zsh = shell.is_some_and(|shell| Path::new(shell).file_name() == Some(OsStr::new("zsh")));
    if !is_zsh {
        return HashMap::new();
    }
    let folder = match install() {
        Ok(folder) => folder,
        Err(err) => {
            log::error!("command blocks are off: could not write their zsh hooks: {err}");
            return HashMap::new();
        }
    };
    let mut env = HashMap::from([("ZDOTDIR".to_owned(), folder.display().to_string())]);
    if let Some(zdotdir) = zdotdir {
        env.insert("TERMINAL_ZDOTDIR".to_owned(), zdotdir.to_owned());
    }
    env
}

/// Writes our .zshenv if it isn't there already, returning the folder it is in.
fn install() -> io::Result<PathBuf> {
    let folder = cache_folder()
        .ok_or_else(|| io::Error::other("there is no home folder"))?
        .join("zsh");
    install_in(&folder)?;
    Ok(folder)
}

fn install_in(folder: &Path) -> io::Result<()> {
    /// Shells starting together must not write through the same temporary name.
    static INSTALLING: Mutex<()> = Mutex::new(());
    let _guard = INSTALLING.lock().unwrap_or_else(PoisonError::into_inner);

    let file = folder.join(".zshenv");
    if fs::read_to_string(&file).is_ok_and(|current| current == ZSHENV) {
        return Ok(());
    }
    fs::create_dir_all(folder)?;
    // Renamed into place so a shell starting now never reads half of it.
    let partial = folder.join(format!(".zshenv.{}", std::process::id()));
    fs::write(&partial, ZSHENV)?;
    fs::rename(&partial, &file)
}

fn cache_folder() -> Option<PathBuf> {
    let home = std::env::home_dir()?;
    let caches = if cfg!(target_os = "macos") {
        home.join("Library/Caches")
    } else {
        std::env::var_os("XDG_CACHE_HOME").map_or_else(|| home.join(".cache"), PathBuf::from)
    };
    Some(caches.join(crate::app::APP_ID))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_shells_are_left_alone() {
        for shell in [None, Some("/bin/bash"), Some("/opt/homebrew/bin/fish")] {
            assert!(environment(shell, Some("/somewhere")).is_empty());
        }
    }

    #[test]
    fn installing_replaces_an_old_version() {
        let folder = std::env::temp_dir().join(format!("terminal-test-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(".zshenv"), "old").unwrap();
        install_in(&folder).unwrap();
        install_in(&folder).unwrap();
        assert_eq!(fs::read_to_string(folder.join(".zshenv")).unwrap(), ZSHENV);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn installing_from_several_threads_works() {
        let folder = std::env::temp_dir().join(format!("terminal-race-{}", std::process::id()));
        for _ in 0..50 {
            std::thread::scope(|scope| {
                for _ in 0..8 {
                    scope.spawn(|| install_in(&folder).unwrap());
                }
            });
            fs::remove_dir_all(&folder).unwrap();
        }
    }
}
