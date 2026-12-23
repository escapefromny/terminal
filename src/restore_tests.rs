use super::*;

/// A folder of its own, removed afterwards.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("terminal-restore-{name}-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&path);
        Self(path)
    }

    fn files(&self) -> usize {
        fs::read_dir(&self.0).unwrap().count()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn window(recording: &str) -> WindowState {
    let state = PaneState {
        folder: Some("/usr".into()),
        recording: recording.into(),
    };
    WindowState {
        bounds: None,
        tabs: vec![TabState {
            panes: Panes::new(7),
            contents: HashMap::from([(7, state)]),
        }],
        active: 0,
        time: 5,
    }
}

/// Takes over under a name that no other in the same process and second has.
fn start(folder: &Folder) -> (Store, Vec<WindowState>) {
    let (mut store, windows) = take_over(&folder.0).unwrap();
    static STARTED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let number = STARTED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = folder.0.join(format!("copy{number}.json"));
    fs::rename(&store.path, &path).unwrap();
    fs::rename(
        store.path.with_extension("lock"),
        path.with_extension("lock"),
    )
    .unwrap();
    store.path = path;
    (store, windows)
}

#[test]
fn windows_come_back_once_the_app_is_gone() {
    let folder = Folder::new("back");
    let (first, windows) = start(&folder);
    assert_eq!(windows, []);
    write(&first.path, &[window("a"), window("b")]).unwrap();

    // Not to another copy while it runs.
    let (second, windows) = start(&folder);
    assert_eq!(windows, []);
    assert!(second.others_are_running() && first.others_are_running());
    drop(second);
    assert!(!first.others_are_running());

    drop(first);
    let (third, windows) = start(&folder);
    assert_eq!(windows, [window("a"), window("b")]);
    // They are its own by now, so it can crash too.
    drop(third);
    let (_fourth, windows) = start(&folder);
    assert_eq!(windows.len(), 2);
    assert_eq!(folder.files(), 2, "one copy, with its lock");
}

#[test]
fn a_damaged_file_costs_only_what_was_in_it() {
    let folder = Folder::new("damaged");
    let (first, _) = start(&folder);
    let (second, _) = start(&folder);
    fs::write(&first.path, "[{").unwrap();
    let mut odd = window("odd");
    odd.tabs[0].contents.clear();
    write(&second.path, &[odd, window("fine")]).unwrap();
    drop((first, second));
    assert_eq!(start(&folder).1, [window("fine")]);
}

#[cfg(unix)]
#[test]
fn only_its_owner_can_read_it() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new("private");
    let (store, _) = start(&folder);
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&folder.0), mode(&store.path)), (0o700, 0o600));
}

#[test]
fn the_note_says_when() {
    let note = note(1_766_188_980);
    assert!(
        note.starts_with("Previous session, restored from "),
        "{note}"
    );
    assert!(note.contains("Dec ") && note.ends_with('M'), "{note}");
}

#[test]
fn the_note_does_without_a_time_that_makes_no_sense() {
    assert_eq!(note(u64::MAX), "Previous session, restored");
}
