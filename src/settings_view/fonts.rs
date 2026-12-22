//! Finds fonts a terminal can use.

use gpui::{
    App, IntoElement, ParentElement, Pixels, SharedString, Styled, Window, div, font, prelude::*,
    px,
};

use super::SettingsView;
use crate::settings::{self, Settings};
use crate::title_bar;

const FONT_LIST_HEIGHT: Pixels = px(172.0);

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
    pub(super) fn font_list(&self, chosen: &Settings, window: &Window) -> impl IntoElement + use<> {
        let lit = self.palette.faint();
        let hoverable = title_bar::mouse_is_inside(window);
        let default = SharedString::from(settings::DEFAULT_FONT);
        let mut names = vec![(None, default.clone())];
        let others = self.fonts.iter().filter(|name| **name != default);
        names.extend(others.map(|name| (Some(name.to_string()), name.clone())));
        // Written in the file, but not found or not recognized.
        if let Some(family) = &chosen.font_family
            && names.iter().all(|(_, name)| name != family)
        {
            names.push((Some(family.clone()), family.clone().into()));
        }
        let rows =
            names
                .into_iter()
                .enumerate()
                .map(|(index, (family, name))| {
                    let is_chosen = match &chosen.font_family {
                        None => family.is_none(),
                        Some(chosen) => *chosen == *name,
                    };
                    let note = family.is_none().then_some("default");
                    div()
                        .id(("font", index))
                        .debug_selector(move || format!("font-{index}"))
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_between()
                        .h(px(28.0))
                        .px_3()
                        .cursor_pointer()
                        .when(is_chosen, |row| row.bg(lit))
                        .when(hoverable && !is_chosen, |row| {
                            row.hover(move |style| style.bg(lit.opacity(0.5)))
                        })
                        .on_click(move |_, _, cx| {
                            settings::change(cx, |settings| settings.font_family = family.clone());
                            settings::save(cx);
                        })
                        .child(div().font_family(name.clone()).child(name))
                        .children(note.map(|note| {
                            div().text_color(self.color(self.palette.muted)).child(note)
                        }))
                });
        div()
            .id("fonts")
            .debug_selector(|| "fonts".into())
            .flex()
            .flex_col()
            .max_h(FONT_LIST_HEIGHT)
            .overflow_y_scroll()
            .rounded_md()
            .border_1()
            .border_color(lit)
            .children(rows)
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
