//! What the user has chosen, and the file it is kept in.
//!
//! The file can be edited by hand while we run. Saving changes only the values that differ, so
//! comments, order and anything we don't know about stay as they are.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use std::{fs, io};

use gpui::{App, Font, FontFeatures, Global, Pixels, SharedString, px};
use toml_edit::DocumentMut;

mod model;
mod themes;

use crate::palette::Palette;
use crate::theme::Theme;
use model::TEMPLATE;
pub use model::{DEFAULT_FONT, DEFAULT_SIZE, MIN_OPACITY, Settings};
use themes::{Themes, system_is_dark};

/// How often to look whether the file was edited.
const CHECK: Duration = Duration::from_secs(1);

/// When a file was last written and how long it is.
type Stamp = Option<(SystemTime, u64)>;

struct Store {
    settings: Settings,
    path: PathBuf,
    stamp: Stamp,
    /// The font to use, which is the default if the chosen one isn't installed.
    family: SharedString,
    themes: Themes,
    /// The colors to use now.
    palette: Arc<Palette>,
    /// What is wrong with the file, with the font or theme it names, and with saving it.
    problems: Vec<String>,
    font_problem: Option<String>,
    theme_problem: Option<String>,
    save_problem: Option<String>,
    /// Whether the file can't be read as TOML at all. Saving would lose what is in it.
    is_broken: bool,
}

impl Global for Store {}

/// Where the settings are kept.
pub fn default_path() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| Some(std::env::home_dir()?.join(".config")))?;
    Some(config.join("escapefromny").join("terminal.toml"))
}

/// Loads the settings, and keeps them up to date with the file.
pub fn install(path: PathBuf, cx: &mut App) {
    load(path, cx);
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(CHECK).await;
            cx.update(reload_if_edited);
        }
    })
    .detach();
}

fn stamp(path: &Path) -> Stamp {
    let metadata = fs::metadata(path).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

fn load(path: PathBuf, cx: &mut App) {
    let stamp = stamp(&path);
    let previous = cx.try_global::<Store>().map(|store| store.settings.clone());
    let text = match fs::read_to_string(&path) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        text => text.map_err(|err| err.to_string()),
    };
    let document = text.and_then(|text| {
        let document = text.parse::<DocumentMut>();
        document.map_err(|err| err.to_string().trim_end().to_owned())
    });
    let (settings, problems, is_broken) = match document {
        Ok(document) => {
            let (settings, problems) = Settings::read(&document);
            (settings, problems, false)
        }
        // Half-typed, most likely. Keep what there was.
        Err(err) => (previous.unwrap_or_default(), vec![err], true),
    };
    for problem in &problems {
        log::warn!("{}: {problem}", path.display());
    }
    let themes = Themes::load(&themes_folder(&path));
    let mut store = Store {
        settings,
        path,
        stamp,
        family: DEFAULT_FONT.into(),
        themes,
        palette: Arc::new(Palette::solarized_dark()),
        problems,
        font_problem: None,
        theme_problem: None,
        save_problem: None,
        is_broken,
    };
    find_font(&mut store, cx);
    choose_theme(&mut store, cx);
    cx.set_global(store);
}

fn find_font(store: &mut Store, cx: &App) {
    store.font_problem = None;
    store.family = DEFAULT_FONT.into();
    if let Some(family) = &store.settings.font_family {
        if cx.text_system().all_font_names().contains(family) {
            store.family = family.clone().into();
        } else {
            store.font_problem = Some(format!("The font “{family}” is not installed"));
        }
    }
}

fn choose_theme(store: &mut Store, cx: &App) {
    let dark = system_is_dark(cx);
    (store.palette, store.theme_problem) = store.themes.choose(&store.settings, dark);
}

/// Where users can put themes of their own.
fn themes_folder(settings: &Path) -> PathBuf {
    settings.with_file_name("themes")
}

/// Loads the settings and themes again if they aren't as we left them.
pub fn reload_if_edited(cx: &mut App) {
    let Some(store) = cx.try_global::<Store>() else {
        return;
    };
    if stamp(&store.path) != store.stamp || store.themes.is_stale(&themes_folder(&store.path)) {
        load(store.path.clone(), cx);
    }
}

pub fn current(cx: &App) -> Settings {
    cx.try_global::<Store>()
        .map(|store| store.settings.clone())
        .unwrap_or_default()
}

/// The font for terminals, without ligatures, which don't keep to a grid.
pub fn font(cx: &App) -> Font {
    let family = cx.try_global::<Store>().map(|store| store.family.clone());
    Font {
        features: FontFeatures::disable_ligatures(),
        ..gpui::font(family.unwrap_or(DEFAULT_FONT.into()))
    }
}

pub fn font_size(cx: &App) -> Pixels {
    let size = cx.try_global::<Store>().map(|it| it.settings.font_size);
    px(size.unwrap_or(DEFAULT_SIZE))
}

pub fn opacity(cx: &App) -> f32 {
    cx.try_global::<Store>()
        .map_or(1.0, |store| store.settings.opacity)
}

/// What is wrong with the file, if anything.
pub fn problems(cx: &App) -> Vec<String> {
    let Some(store) = cx.try_global::<Store>() else {
        return Vec::new();
    };
    let named = [&store.font_problem, &store.theme_problem];
    let others = named.into_iter().flatten().chain(&store.themes.problems);
    let all = store.problems.iter().chain(others);
    all.chain(&store.save_problem).cloned().collect()
}

pub fn palette(cx: &App) -> Arc<Palette> {
    cx.try_global::<Store>()
        .map(|store| store.palette.clone())
        .unwrap_or_else(|| Arc::new(Palette::solarized_dark()))
}

pub fn themes(cx: &App) -> Vec<Theme> {
    cx.try_global::<Store>()
        .map(|store| store.themes.all.clone())
        .unwrap_or_default()
}

pub fn find_theme(name: &str, cx: &App) -> Option<Theme> {
    cx.try_global::<Store>()?.themes.find(name).cloned()
}

/// Call when the desktop goes from light to dark or back.
pub fn system_theme_changed(cx: &mut App) {
    if current(cx).follow_system {
        change(cx, |_| {});
    }
}

/// Starts following the desktop, or stops. Either way the theme that is showing stays if it can.
pub fn follow_system(cx: &mut App) {
    let dark = system_is_dark(cx);
    let showing = current(cx).theme_for(dark).to_owned();
    let is_light = find_theme(&showing, cx).is_some_and(|theme| theme.is_light());
    change(cx, |settings| {
        settings.follow_system = !settings.follow_system;
        if !settings.follow_system {
            settings.theme = showing;
        } else if is_light {
            settings.light_theme = showing;
        } else {
            settings.dark_theme = showing;
        }
    });
    save(cx);
}

pub fn path(cx: &App) -> Option<PathBuf> {
    cx.try_global::<Store>().map(|store| store.path.clone())
}

/// Calls back whenever anything here changes.
pub fn observe<T: 'static>(
    window: &gpui::Window,
    cx: &mut gpui::Context<T>,
    changed: impl FnMut(&mut T, &mut gpui::Window, &mut gpui::Context<T>) + 'static,
) -> gpui::Subscription {
    cx.observe_global_in::<Store>(window, changed)
}

/// Changes the settings for now. Follow with [`save`] to keep them.
pub fn change(cx: &mut App, change: impl FnOnce(&mut Settings)) {
    if cx.try_global::<Store>().is_none() {
        return;
    }
    let mut store = cx.remove_global::<Store>();
    let family = store.settings.font_family.clone();
    change(&mut store.settings);
    if store.settings.font_family != family {
        find_font(&mut store, cx);
    }
    choose_theme(&mut store, cx);
    cx.set_global(store);
}

pub fn save(cx: &mut App) {
    if cx.try_global::<Store>().is_none() {
        return;
    }
    let mut store = cx.remove_global::<Store>();
    if !store.is_broken {
        match write_file(&store.path, &store.settings) {
            Ok(()) => {
                store.stamp = stamp(&store.path);
                store.save_problem = None;
            }
            Err(err) => {
                log::error!("could not save {}: {err}", store.path.display());
                store.save_problem = Some(format!("Could not save: {err}"));
            }
        }
    }
    cx.set_global(store);
}

/// Shows the file in the file manager, making it first if there is none.
pub fn show_file(cx: &mut App) {
    let Some(path) = path(cx) else {
        return;
    };
    if !path.exists()
        && let Err(err) = replace(&path, TEMPLATE)
    {
        log::error!("could not make {}: {err}", path.display());
    }
    cx.reveal_path(&path);
}

fn write_file(path: &Path, settings: &Settings) -> io::Result<()> {
    // Written through a link, as people who keep their settings elsewhere have.
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let text = match fs::read_to_string(&path) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => String::new(),
        text => text?,
    };
    let mut document = text
        .parse::<DocumentMut>()
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    settings.write(&mut document);
    let changed = document.to_string();
    if changed == text {
        return Ok(());
    }
    replace(&path, &changed)
}

fn replace(path: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    // Renamed into place, so nobody reads half of it.
    let partial = path.with_extension(format!("toml.{}", std::process::id()));
    fs::write(&partial, text)?;
    fs::rename(&partial, path)
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;

#[cfg(test)]
mod theme_tests;
