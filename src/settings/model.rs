//! The settings themselves, and how they are written in the file.

use std::ops::RangeInclusive;

use alacritty_terminal::vte::ansi::{CursorShape, CursorStyle};
use gpui::WindowBackgroundAppearance;
use toml_edit::{DocumentMut, Item, Table, Value};

use super::AcceptKey;
use crate::theme::{DEFAULT_DARK, DEFAULT_LIGHT};

pub const DEFAULT_FONT: &str = if cfg!(target_os = "macos") {
    "Menlo"
} else {
    "DejaVu Sans Mono"
};
pub const DEFAULT_SIZE: f32 = 13.0;
const SIZES: RangeInclusive<f32> = 6.0..=40.0;
const WEIGHTS: RangeInclusive<f32> = 100.0..=900.0;
const LINE_HEIGHTS: RangeInclusive<f32> = 0.8..=2.0;
pub const COLUMNS: RangeInclusive<f32> = 20.0..=500.0;
pub const ROWS: RangeInclusive<f32> = 5.0..=200.0;

/// Any less and text over a busy window can't be read.
pub const MIN_OPACITY: f32 = 0.3;

/// Cursors by the names they have in the file.
const CURSORS: [(&str, CursorShape); 3] = [
    ("block", CursorShape::Block),
    ("bar", CursorShape::Beam),
    ("underline", CursorShape::Underline),
];

/// What a file made only to be edited starts with.
pub(super) const TEMPLATE: &str = "\
# Settings for Terminal. They apply as soon as this file is saved.

[theme]
# name = \"Dracula\"
# follow_system = true
# light = \"Solarized Light\"
# dark = \"Solarized Dark\"

[font]
# family = \"Menlo\"
# size = 13
# weight = 400
# line_height = 1.2
# minimum_contrast = true

[prompt]
# pinned = false
# history = false
# suggestions = false
# accept = \"tab\"
# hint = false
# colors = false

[cursor]
# shape = \"bar\"
# blink = true

[window]
# restore = false
# custom_size = true
# columns = 100
# rows = 30

[background]
# opacity = 0.9
# blur = true
";

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub theme: String,
    /// Whether to use the next two instead, as the desktop goes from light to dark.
    pub follow_system: bool,
    pub light_theme: String,
    pub dark_theme: String,
    /// `None` for the default.
    pub font_family: Option<String>,
    pub font_size: f32,
    /// As CSS counts it, where 400 is usual and 700 is bold.
    pub font_weight: f32,
    /// How far apart lines are, as a multiple of what the font asks for.
    pub line_height: f32,
    /// Whether to change text in the theme's colors where it can't be read.
    pub minimum_contrast: bool,
    /// Whether the prompt stays at the bottom while everything else scrolls.
    pub pinned_prompt: bool,
    /// Whether to remember commands and list them for the up arrow.
    pub history: bool,
    /// Whether to show how a remembered command goes on while typing.
    pub suggestions: bool,
    pub accept_key: AcceptKey,
    /// Whether to show that key beside a suggestion.
    pub suggestion_hint: bool,
    /// Whether to color the parts of a command while it is typed.
    pub color_input: bool,
    pub cursor: CursorShape,
    pub blink: bool,
    /// Whether to bring back the windows there were, with what was in them.
    pub restore: bool,
    /// Whether windows open at the next two rather than at the usual size.
    pub custom_size: bool,
    pub columns: f32,
    pub rows: f32,
    /// How solid the background is.
    pub opacity: f32,
    /// Whether what shows through is blurred, where the desktop can do that.
    pub blur: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: DEFAULT_DARK.into(),
            follow_system: false,
            light_theme: DEFAULT_LIGHT.into(),
            dark_theme: DEFAULT_DARK.into(),
            font_family: None,
            font_size: DEFAULT_SIZE,
            font_weight: 400.0,
            line_height: 1.0,
            minimum_contrast: true,
            pinned_prompt: true,
            history: true,
            suggestions: true,
            // Tab would keep the shell from completing whenever there is a suggestion.
            accept_key: AcceptKey::Right,
            suggestion_hint: true,
            color_input: true,
            cursor: CursorShape::Block,
            blink: false,
            restore: true,
            custom_size: false,
            columns: 80.0,
            rows: 24.0,
            opacity: 1.0,
            blur: false,
        }
    }
}

impl Settings {
    pub fn resize_text(&mut self, by: f32) {
        self.font_size = (self.font_size + by).clamp(*SIZES.start(), *SIZES.end());
    }

    pub fn space_lines(&mut self, by: f32) {
        // Back to tenths, or they would drift apart from them.
        let height = ((self.line_height + by) * 10.0).round() / 10.0;
        self.line_height = height.clamp(*LINE_HEIGHTS.start(), *LINE_HEIGHTS.end());
    }

    pub fn cursor_style(&self) -> CursorStyle {
        CursorStyle {
            shape: self.cursor,
            blinking: self.blink,
        }
    }

    pub fn theme_for(&self, dark: bool) -> &str {
        match (self.follow_system, dark) {
            (false, _) => &self.theme,
            (true, false) => &self.light_theme,
            (true, true) => &self.dark_theme,
        }
    }

    /// How the desktop should treat what is behind the window.
    pub fn appearance(&self) -> WindowBackgroundAppearance {
        if self.opacity < 1.0 && self.blur {
            WindowBackgroundAppearance::Blurred
        } else if self.opacity < 1.0 || !cfg!(target_os = "macos") {
            // Off the Mac the shadow is ours, and what is behind it always has to show through.
            WindowBackgroundAppearance::Transparent
        } else {
            WindowBackgroundAppearance::Opaque
        }
    }

    fn numbers(&mut self) -> [(&'static str, &'static str, RangeInclusive<f32>, &mut f32); 6] {
        [
            ("font", "size", SIZES, &mut self.font_size),
            ("font", "weight", WEIGHTS, &mut self.font_weight),
            ("font", "line_height", LINE_HEIGHTS, &mut self.line_height),
            ("window", "columns", COLUMNS, &mut self.columns),
            ("window", "rows", ROWS, &mut self.rows),
            (
                "background",
                "opacity",
                MIN_OPACITY..=1.0,
                &mut self.opacity,
            ),
        ]
    }

    fn switches(&mut self) -> [(&'static str, &'static str, &mut bool); 11] {
        [
            ("theme", "follow_system", &mut self.follow_system),
            ("font", "minimum_contrast", &mut self.minimum_contrast),
            ("prompt", "pinned", &mut self.pinned_prompt),
            ("prompt", "history", &mut self.history),
            ("prompt", "suggestions", &mut self.suggestions),
            ("prompt", "hint", &mut self.suggestion_hint),
            ("prompt", "colors", &mut self.color_input),
            ("cursor", "blink", &mut self.blink),
            ("window", "restore", &mut self.restore),
            ("window", "custom_size", &mut self.custom_size),
            ("background", "blur", &mut self.blur),
        ]
    }

    fn themes(&mut self) -> [(&'static str, &mut String); 3] {
        [
            ("name", &mut self.theme),
            ("light", &mut self.light_theme),
            ("dark", &mut self.dark_theme),
        ]
    }

    /// Reads what it can. The second value says what was wrong with the rest.
    pub(super) fn read(document: &DocumentMut) -> (Self, Vec<String>) {
        let mut settings = Self::default();
        let mut problems = Vec::new();
        let find = |section: &str, key: &str| document.get(section)?.get(key);

        for (section, key, range, number) in settings.numbers() {
            let Some(item) = find(section, key) else {
                continue;
            };
            let whole = item.as_integer().map(|it| it as f64);
            let value = item.as_float().or(whole).map(|it| it as f32);
            match value.filter(|it| range.contains(it)) {
                Some(value) => *number = value,
                None => {
                    let (from, to) = (range.start(), range.end());
                    problems.push(format!("{section}.{key} should be from {from} to {to}"));
                }
            }
        }
        for (section, key, on) in settings.switches() {
            match find(section, key).map(Item::as_bool) {
                Some(Some(value)) => *on = value,
                Some(None) => problems.push(format!("{section}.{key} should be true or false")),
                None => {}
            }
        }
        let mut text = |section: &str, key: &str| {
            let item = find(section, key)?;
            if !item.is_str() {
                problems.push(format!("{section}.{key} should be a name in quotes"));
            }
            item.as_str().map(str::to_owned)
        };
        for (key, name) in settings.themes() {
            if let Some(chosen) = text("theme", key) {
                *name = chosen;
            }
        }
        settings.font_family = text("font", "family");
        let accept = text("prompt", "accept");
        if let Some(name) = text("cursor", "shape") {
            match CURSORS.iter().find(|(it, _)| *it == name) {
                Some((_, shape)) => settings.cursor = *shape,
                None => problems.push("cursor.shape should be block, bar or underline".into()),
            }
        }
        if let Some(name) = accept {
            match AcceptKey::from_key(&name) {
                Some(key) => settings.accept_key = key,
                None => problems.push("prompt.accept should be tab or right".into()),
            }
        }
        (settings, problems)
    }

    /// Changes what differs from the document.
    pub(super) fn write(&self, document: &mut DocumentMut) {
        let (mut current, _) = Self::read(document);
        let mut wanted = self.clone();
        for ((section, key, _, number), (.., was)) in
            wanted.numbers().into_iter().zip(current.numbers())
        {
            if number != was {
                set(document, section, key, tidy(*number));
            }
        }
        for ((section, key, on), (.., was)) in wanted.switches().into_iter().zip(current.switches())
        {
            if on != was {
                set(document, section, key, (*on).into());
            }
        }
        for ((key, name), (_, was)) in wanted.themes().into_iter().zip(current.themes()) {
            if name != was {
                set(document, "theme", key, name.as_str().into());
            }
        }
        if self.cursor != current.cursor
            && let Some((name, _)) = CURSORS.iter().find(|(_, shape)| *shape == self.cursor)
        {
            set(document, "cursor", "shape", (*name).into());
        }
        if self.accept_key != current.accept_key {
            set(document, "prompt", "accept", self.accept_key.key().into());
        }
        if self.font_family != current.font_family {
            match &self.font_family {
                Some(family) => set(document, "font", "family", family.as_str().into()),
                None => {
                    let font = document.get_mut("font").and_then(Item::as_table_like_mut);
                    font.map(|font| font.remove("family"));
                }
            }
        }
    }
}

/// Writes 13 rather than 13.0, and 0.85 rather than 0.8500000238418579.
fn tidy(number: f32) -> Value {
    if number.fract() == 0.0 {
        (number as i64).into()
    } else {
        ((f64::from(number) * 100.0).round() / 100.0).into()
    }
}

fn set(document: &mut DocumentMut, section: &str, key: &str, mut value: Value) {
    if !document.get(section).is_some_and(Item::is_table_like) {
        document.insert(section, Item::Table(Table::new()));
    }
    let Some(table) = document[section].as_table_like_mut() else {
        return;
    };
    // A comment after a value is part of it.
    if let Some(old) = table.get(key).and_then(Item::as_value) {
        *value.decor_mut() = old.decor().clone();
    }
    table.insert(key, Item::Value(value));
}
