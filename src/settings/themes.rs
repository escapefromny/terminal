//! Finds the themes there are, and works out which one to use.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{App, WindowAppearance};

use super::{Settings, Stamp, stamp};
use crate::palette::Palette;
use crate::theme::{self, Theme};

/// The themes, and what came of reading the user's own.
#[derive(Default)]
pub(super) struct Themes {
    pub all: Vec<Theme>,
    pub problems: Vec<String>,
    stamps: Vec<(PathBuf, Stamp)>,
}

impl Themes {
    /// The ones that come with the app, then the user's. One of theirs replaces ours of that name.
    pub fn load(folder: &Path) -> Self {
        let mut themes = Self {
            all: theme::built_in(),
            problems: Vec::new(),
            stamps: files(folder),
        };
        for (path, _) in &themes.stamps {
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            let text = fs::read_to_string(path).map_err(|err| err.to_string());
            match text.and_then(|text| Theme::parse(&text, &name)) {
                Ok(theme) => match themes.all.iter_mut().find(|it| same(&it.name, &theme.name)) {
                    Some(existing) => *existing = theme,
                    None => themes.all.push(theme),
                },
                Err(err) => themes.problems.push(format!("The theme “{name}”: {err}")),
            }
        }
        themes
    }

    pub fn is_stale(&self, folder: &Path) -> bool {
        self.stamps != files(folder)
    }

    pub fn find(&self, name: &str) -> Option<&Theme> {
        self.all.iter().find(|theme| same(&theme.name, name))
    }

    /// The colors to use, and what is wrong if they aren't the ones that were asked for.
    pub fn choose(&self, settings: &Settings, dark: bool) -> (Arc<Palette>, Option<String>) {
        let name = settings.theme_for(dark);
        let (mut palette, problem) = match self.find(name) {
            Some(theme) => (theme.palette.clone(), None),
            None => (
                Palette::solarized_dark(),
                Some(format!("There is no theme called “{name}”")),
            ),
        };
        palette.minimum_contrast = settings.minimum_contrast;
        (Arc::new(palette), problem)
    }
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn files(folder: &Path) -> Vec<(PathBuf, Stamp)> {
    // Most people have no such folder.
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let paths = entries.map(|entry| entry.path());
    let mut files: Vec<_> = paths
        .filter(|path| path.extension().is_some_and(|it| it == "toml"))
        .map(|path| {
            let stamp = stamp(&path);
            (path, stamp)
        })
        .collect();
    files.sort();
    files
}

pub(super) fn system_is_dark(cx: &App) -> bool {
    matches!(
        cx.window_appearance(),
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}
