//! The settings themselves, and how they are written in the file.

use gpui::WindowBackgroundAppearance;
use toml_edit::{DocumentMut, Item, Table, Value};

pub const DEFAULT_FONT: &str = if cfg!(target_os = "macos") {
    "Menlo"
} else {
    "DejaVu Sans Mono"
};
pub const DEFAULT_SIZE: f32 = 13.0;
const SIZES: std::ops::RangeInclusive<f32> = 6.0..=40.0;

/// Any less and text over a busy window can't be read.
pub const MIN_OPACITY: f32 = 0.3;

/// What a file made only to be edited starts with.
pub(super) const TEMPLATE: &str = "\
# Settings for Terminal. They apply as soon as this file is saved.

[font]
# family = \"Menlo\"
# size = 13

[background]
# opacity = 0.9
# blur = true
";

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// `None` for the default.
    pub font_family: Option<String>,
    pub font_size: f32,
    /// How solid the background is.
    pub opacity: f32,
    /// Whether what shows through is blurred, where the desktop can do that.
    pub blur: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            font_family: None,
            font_size: DEFAULT_SIZE,
            opacity: 1.0,
            blur: false,
        }
    }
}

impl Settings {
    pub fn resize_text(&mut self, by: f32) {
        self.font_size = (self.font_size + by).clamp(*SIZES.start(), *SIZES.end());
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

    /// Reads what it can. The second value says what was wrong with the rest.
    pub(super) fn read(document: &DocumentMut) -> (Self, Vec<String>) {
        let mut settings = Self::default();
        let mut problems = Vec::new();
        let mut number = |section: &str, key: &str, range: std::ops::RangeInclusive<f32>| {
            let item = document.get(section)?.get(key)?;
            let number = item
                .as_float()
                .or_else(|| item.as_integer().map(|it| it as f64));
            let number = number.map(|it| it as f32).filter(|it| range.contains(it));
            if number.is_none() {
                let (from, to) = (range.start(), range.end());
                problems.push(format!("{section}.{key} should be from {from} to {to}"));
            }
            number
        };
        if let Some(size) = number("font", "size", SIZES) {
            settings.font_size = size;
        }
        if let Some(opacity) = number("background", "opacity", MIN_OPACITY..=1.0) {
            settings.opacity = opacity;
        }
        if let Some(item) = document.get("font").and_then(|it| it.get("family")) {
            settings.font_family = item.as_str().map(str::to_owned);
            if settings.font_family.is_none() {
                problems.push("font.family should be a name in quotes".into());
            }
        }
        if let Some(item) = document.get("background").and_then(|it| it.get("blur")) {
            match item.as_bool() {
                Some(blur) => settings.blur = blur,
                None => problems.push("background.blur should be true or false".into()),
            }
        }
        (settings, problems)
    }

    /// Changes what differs from the document.
    pub(super) fn write(&self, document: &mut DocumentMut) {
        let (current, _) = Self::read(document);
        if self.font_family != current.font_family {
            match &self.font_family {
                Some(family) => set(document, "font", "family", family.as_str().into()),
                None => {
                    let font = document.get_mut("font").and_then(Item::as_table_like_mut);
                    font.map(|font| font.remove("family"));
                }
            }
        }
        if self.font_size != current.font_size {
            set(document, "font", "size", tidy(self.font_size));
        }
        if self.opacity != current.opacity {
            set(document, "background", "opacity", tidy(self.opacity));
        }
        if self.blur != current.blur {
            set(document, "background", "blur", self.blur.into());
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
