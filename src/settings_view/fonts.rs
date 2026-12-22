//! Finds fonts a terminal can use.

use gpui::{App, SharedString, Window, font, px};

use super::SettingsView;
use super::dropdown::Entry;
use crate::settings::{self, Settings};

/// Parts of the names that such fonts go by. Measuring every font installed would mean loading them
/// all, which can take seconds.
const HINTS: [&str; 16] = [
    "mono",
    "code",
    "consol",
    "courier",
    "fixed",
    "hack",
    "iosevka",
    "menlo",
    "nerd",
    "pragmata",
    "console",
    "terminal",
    "terminus",
    "typewriter",
    "cascadia",
    "monaco",
];

impl SettingsView {
    pub(super) fn font_names(&self, chosen: &Settings) -> Vec<Entry> {
        let entry = |name: SharedString, is_default: bool| {
            let family = (!is_default).then(|| name.to_string());
            Entry {
                label: name.clone(),
                font: Some(name),
                note: is_default.then_some("default"),
                is_chosen: family == chosen.font_family,
                pick: Box::new(move |settings| settings.font_family = family.clone()),
            }
        };
        let default = SharedString::from(settings::DEFAULT_FONT);
        let mut entries = vec![entry(default.clone(), true)];
        let others = self.fonts.iter().filter(|name| **name != default);
        entries.extend(others.map(|name| entry(name.clone(), false)));
        // Written in the file, but not found or not recognized.
        if let Some(family) = &chosen.font_family
            && entries.iter().all(|entry| !entry.is_chosen)
        {
            entries.push(entry(family.clone().into(), false));
        }
        entries
    }
}

pub(super) fn fixed_width(window: &Window, cx: &App) -> Vec<SharedString> {
    let text = window.text_system();
    let names = cx.text_system().all_font_names().into_iter();
    names
        .filter(|name| may_be_fixed_width(name))
        .map(SharedString::from)
        .filter(|name| {
            let id = text.resolve_font(&font(name.clone()));
            let width = |character| f32::from(text.layout_width(id, px(100.0), character));
            (width('i') - width('m')).abs() < 0.5
        })
        .collect()
}

fn may_be_fixed_width(name: &str) -> bool {
    // The Mac's own, which aren't meant to be picked by name.
    if name.starts_with('.') {
        return false;
    }
    let name = name.to_lowercase();
    HINTS.iter().any(|hint| name.contains(hint))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fonts_are_picked_by_name_first() {
        for name in [
            "Fira Code",
            "JetBrainsMono Nerd Font",
            "Menlo",
            "Courier New",
        ] {
            assert!(may_be_fixed_width(name), "{name}");
        }
        for name in ["Helvetica", ".SF NS Mono", "Noto Color Emoji"] {
            assert!(!may_be_fixed_width(name), "{name}");
        }
    }
}
