//! Gets shells to mark their prompts and commands, without touching the user's own startup files.
//!
//! zsh and bash are pointed at a file of ours, which reads the user's own and then adds the marks.
//! fish has marks of its own. Any other shell still works, as one long block unless it has them too.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::{fs, io};

/// The name each file has to have, and what is in it.
const ZSH: (&str, &str) = (".zshenv", include_str!("../shell/zshenv"));
const BASH: (&str, &str) = ("bashrc", include_str!("../shell/bashrc"));

fn is(shell: Option<&str>, name: &str) -> bool {
    shell.is_some_and(|shell| Path::new(shell).file_name().is_some_and(|it| it == name))
}

/// The environment that makes zsh load our marks, or nothing for other shells.
pub fn environment(shell: Option<&str>, zdotdir: Option<&str>) -> HashMap<String, String> {
    let Some(folder) = is(shell, "zsh").then(|| installed("zsh", ZSH)).flatten() else {
        return HashMap::new();
    };
    let mut env = HashMap::from([("ZDOTDIR".to_owned(), folder.display().to_string())]);
    if let Some(zdotdir) = zdotdir {
        env.insert("TERMINAL_ZDOTDIR".to_owned(), zdotdir.to_owned());
    }
    env
}

/// The program and arguments that make the user's shell load our marks, if it takes more than an
/// environment.
pub fn command(shell: Option<&str>) -> Option<(String, Vec<String>)> {
    // Terminals on the Mac start login shells.
    let is_login = cfg!(target_os = "macos");
    let (program, args) = bash(shell?, is_login)?;
    if !is_login {
        return Some((program, args));
    }
    // By way of `login`, so that it counts as a session. It only looks for the file that keeps it
    // quiet in the folder it starts in.
    let is_quiet = std::env::home_dir().is_some_and(|home| home.join(".hushlogin").exists());
    let flags = if is_quiet { "-qflp" } else { "-flp" };
    let user = std::env::var("USER").ok()?;
    let mut all = vec![flags.to_owned(), user, program];
    all.extend(args);
    Some(("/usr/bin/login".into(), all))
}

/// How to start bash with our marks, or `None` if this is another shell.
pub fn bash(shell: &str, is_login: bool) -> Option<(String, Vec<String>)> {
    let folder = is(Some(shell), "bash").then(|| installed("bash", BASH))??;
    let file = folder.join(BASH.0).display().to_string();
    let args = ["--rcfile".to_owned(), file];
    Some(if is_login {
        let mut all = vec!["TERMINAL_LOGIN=1".to_owned(), shell.to_owned()];
        all.extend(args);
        ("/usr/bin/env".into(), all)
    } else {
        (shell.to_owned(), args.into())
    })
}

/// The folder that holds a shell's file, which is written if it isn't there already.
fn installed(shell: &str, file: (&str, &str)) -> Option<PathBuf> {
    let folder = cache_folder()?.join(shell);
    match install_in(&folder, file) {
        Ok(()) => Some(folder),
        Err(err) => {
            log::error!("command blocks are off: could not write the hooks for {shell}: {err}");
            None
        }
    }
}

fn install_in(folder: &Path, (name, text): (&str, &str)) -> io::Result<()> {
    /// Shells starting together must not write through the same temporary name.
    static INSTALLING: Mutex<()> = Mutex::new(());
    let _guard = INSTALLING.lock().unwrap_or_else(PoisonError::into_inner);

    let file = folder.join(name);
    if fs::read_to_string(&file).is_ok_and(|current| current == text) {
        return Ok(());
    }
    fs::create_dir_all(folder)?;
    // Renamed into place so a shell starting now never reads half of it.
    let partial = folder.join(format!("{name}.{}", std::process::id()));
    fs::write(&partial, text)?;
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
        for shell in [None, Some("/opt/homebrew/bin/fish"), Some("/bin/sh")] {
            assert!(environment(shell, Some("/somewhere")).is_empty());
            assert_eq!(command(shell), None);
        }
        // Each in its own way.
        assert!(environment(Some("/bin/bash"), None).is_empty());
        assert_eq!(command(Some("/bin/zsh")), None);
    }

    #[test]
    fn bash_is_given_our_file() {
        let (program, args) = bash("/some/bin/bash", false).unwrap();
        assert_eq!(
            (program.as_str(), args[0].as_str()),
            ("/some/bin/bash", "--rcfile")
        );
        assert_eq!(fs::read_to_string(&args[1]).unwrap(), BASH.1);
        let (program, args) = bash("/some/bin/bash", true).unwrap();
        assert_eq!(program, "/usr/bin/env");
        assert_eq!(
            args[..3],
            ["TERMINAL_LOGIN=1", "/some/bin/bash", "--rcfile"]
        );
    }

    #[test]
    fn installing_replaces_an_old_version() {
        let folder = std::env::temp_dir().join(format!("terminal-test-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(".zshenv"), "old").unwrap();
        install_in(&folder, ZSH).unwrap();
        install_in(&folder, ZSH).unwrap();
        assert_eq!(fs::read_to_string(folder.join(".zshenv")).unwrap(), ZSH.1);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn installing_from_several_threads_works() {
        let folder = std::env::temp_dir().join(format!("terminal-race-{}", std::process::id()));
        for _ in 0..50 {
            std::thread::scope(|scope| {
                for _ in 0..8 {
                    scope.spawn(|| install_in(&folder, BASH).unwrap());
                }
            });
            fs::remove_dir_all(&folder).unwrap();
        }
    }
}
