//! The themes that come with the app, and reading ones the user made.
//!
//! The colors are the ones each theme publishes for terminals. The rest of the window's colors are
//! worked out from those.

use toml_edit::{DocumentMut, Item};

use crate::palette::{Palette, Rgb};

pub const DEFAULT_DARK: &str = "Solarized Dark";
pub const DEFAULT_LIGHT: &str = "Solarized Light";

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub name: String,
    pub palette: Palette,
}

impl Theme {
    pub fn is_light(&self) -> bool {
        self.palette.background.luminance() > 0.4
    }

    /// Reads a theme from a file. `name` is what to call it unless it says.
    pub fn parse(text: &str, name: &str) -> Result<Self, String> {
        let document: DocumentMut = text
            .parse()
            .map_err(|err: toml_edit::TomlError| err.to_string().trim_end().to_owned())?;
        let color = |key: &str| {
            let text = document.get(key).and_then(Item::as_str);
            text.and_then(parse_color)
                .ok_or(format!("{key} should be a color such as \"#268bd2\""))
        };
        let ansi = document
            .get("ansi")
            .and_then(Item::as_array)
            .and_then(|colors| {
                let colors = colors.iter().map(|it| parse_color(it.as_str()?));
                colors.collect::<Option<Vec<_>>>()?.try_into().ok()
            })
            .ok_or("ansi should be a list of 16 colors")?;
        let name = document.get("name").and_then(Item::as_str).unwrap_or(name);
        Ok(Self {
            name: name.to_owned(),
            palette: Palette::new(
                color("background")?,
                color("foreground")?,
                color("accent")?,
                ansi,
            ),
        })
    }
}

fn parse_color(text: &str) -> Option<Rgb> {
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 || !digits.is_ascii() {
        return None;
    }
    u32::from_str_radix(digits, 16).ok().map(Rgb::hex)
}

/// In the order they are offered.
pub fn built_in() -> Vec<Theme> {
    let mut themes = vec![Theme {
        name: DEFAULT_DARK.into(),
        palette: Palette::solarized_dark(),
    }];
    themes.extend(PUBLISHED.iter().map(|theme| Theme {
        name: theme.name.into(),
        palette: Palette::new(
            Rgb::hex(theme.background),
            Rgb::hex(theme.foreground),
            Rgb::hex(theme.accent),
            theme.ansi.map(Rgb::hex),
        ),
    }));
    themes
}

struct Published {
    name: &'static str,
    background: u32,
    foreground: u32,
    accent: u32,
    ansi: [u32; 16],
}

const PUBLISHED: [Published; 9] = [
    Published {
        name: DEFAULT_LIGHT,
        background: 0xfdf6e3,
        // Its emphasized text. The usual one is faint next to other light themes.
        foreground: 0x586e75,
        accent: 0x2aa198,
        ansi: [
            0x073642, 0xdc322f, 0x859900, 0xb58900, 0x268bd2, 0xd33682, 0x2aa198, 0xbbb5a2,
            0x002b36, 0xcb4b16, 0x586e75, 0x657b83, 0x839496, 0x6c71c4, 0x93a1a1, 0xfdf6e3,
        ],
    },
    Published {
        name: "Dracula",
        background: 0x282a36,
        foreground: 0xf8f8f2,
        accent: 0xbd93f9,
        ansi: [
            0x21222c, 0xff5555, 0x50fa7b, 0xf1fa8c, 0xbd93f9, 0xff79c6, 0x8be9fd, 0xf8f8f2,
            0x6272a4, 0xff6e6e, 0x69ff94, 0xffffa5, 0xd6acff, 0xff92df, 0xa4ffff, 0xffffff,
        ],
    },
    Published {
        name: "Nord",
        background: 0x2e3440,
        foreground: 0xd8dee9,
        accent: 0x88c0d0,
        ansi: [
            0x3b4252, 0xbf616a, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x88c0d0, 0xe5e9f0,
            0x596377, 0xbf616a, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x8fbcbb, 0xeceff4,
        ],
    },
    Published {
        name: "Gruvbox Dark",
        background: 0x282828,
        foreground: 0xebdbb2,
        accent: 0xfabd2f,
        ansi: [
            0x282828, 0xcc241d, 0x98971a, 0xd79921, 0x458588, 0xb16286, 0x689d6a, 0xa89984,
            0x928374, 0xfb4934, 0xb8bb26, 0xfabd2f, 0x83a598, 0xd3869b, 0x8ec07c, 0xebdbb2,
        ],
    },
    Published {
        name: "One Dark",
        background: 0x21252b,
        foreground: 0xabb2bf,
        accent: 0x61afef,
        ansi: [
            0x21252b, 0xe06c75, 0x98c379, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xabb2bf,
            0x767676, 0xe06c75, 0x98c379, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xabb2bf,
        ],
    },
    Published {
        name: "Tokyo Night",
        background: 0x1a1b26,
        foreground: 0xc0caf5,
        accent: 0x7aa2f7,
        ansi: [
            0x15161e, 0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xa9b1d6,
            0x414868, 0xff899d, 0x9fe044, 0xfaba4a, 0x8db0ff, 0xc7a9ff, 0xa4daff, 0xc0caf5,
        ],
    },
    Published {
        name: "Catppuccin Mocha",
        background: 0x1e1e2e,
        foreground: 0xcdd6f4,
        accent: 0xf5c2e7,
        ansi: [
            0x45475a, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xbac2de,
            0x585b70, 0xf7aec2, 0xc2ecbf, 0xfcd682, 0xaeccfc, 0xf398da, 0xb1eae1, 0xa6adc8,
        ],
    },
    Published {
        name: "Monokai",
        background: 0x272822,
        foreground: 0xfdfff1,
        accent: 0xf92672,
        ansi: [
            0x272822, 0xf92672, 0xa6e22e, 0xe6db74, 0xfd971f, 0xae81ff, 0x66d9ef, 0xfdfff1,
            0x6e7066, 0xf92672, 0xa6e22e, 0xe6db74, 0xfd971f, 0xae81ff, 0x66d9ef, 0xfdfff1,
        ],
    },
    Published {
        name: "GitHub Light",
        background: 0xffffff,
        foreground: 0x1f2328,
        accent: 0x0969da,
        ansi: [
            0x1f2328, 0xcf222e, 0x116329, 0x4d2d00, 0x0969da, 0x8250df, 0x1b7c83, 0x59636e,
            0x393f46, 0xa40e26, 0x1a7f37, 0x633c01, 0x218bff, 0xa475f9, 0x3192aa, 0x818b98,
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_are_ten_with_both_defaults_among_them() {
        let themes = built_in();
        assert_eq!(themes.len(), 10);
        let light: Vec<_> = themes.iter().filter(|it| it.is_light()).collect();
        assert_eq!(light.len(), 2);
        assert_eq!(light[0].name, DEFAULT_LIGHT);
        assert_eq!(themes[0].name, DEFAULT_DARK);
        assert_eq!(themes[0].palette, Palette::solarized_dark());
    }

    #[test]
    fn the_window_can_be_read_in_every_theme() {
        for Theme { name, palette } in built_in() {
            let on = |text: Rgb, behind: Rgb, least: f32| {
                let contrast = text.contrast(behind);
                assert!(contrast >= least, "{name}: {contrast}");
            };
            for behind in [palette.background, palette.bar, palette.panel] {
                on(palette.text, behind, 4.5);
                on(palette.subtle, behind, 3.0);
                on(palette.muted, behind, 2.0);
            }
            on(palette.accent, palette.background, 2.5);
            on(palette.accent.text_on(), palette.accent, 2.5);
        }
    }

    fn file(ansi: usize) -> String {
        let colors = vec!["\"#112233\""; ansi].join(", ");
        format!(
            "background = \"#000000\"\nforeground = \"#ffffff\"\naccent = \"#FF8800\"\n\
             ansi = [{colors}]"
        )
    }

    #[test]
    fn a_file_makes_a_theme() {
        let theme = Theme::parse(&file(16), "mine").unwrap();
        assert_eq!(theme.name, "mine");
        assert_eq!(theme.palette.accent, Rgb::hex(0xff8800));
        assert_eq!(theme.palette.ansi, [Rgb::hex(0x112233); 16]);
        assert!(!theme.is_light());
        let named = format!("name = \"Night\"\n{}", file(16));
        assert_eq!(Theme::parse(&named, "mine").unwrap().name, "Night");
    }

    #[test]
    fn a_file_says_what_is_wrong_with_it() {
        let problem = |text: &str| Theme::parse(text, "mine").unwrap_err();
        assert!(problem(&file(15)).contains("16 colors"));
        assert!(problem(&file(16).replace("#000000", "black")).starts_with("background should"));
        assert!(problem(&file(16).replace("#ffffff", "#ffééé")).starts_with("foreground should"));
        assert!(problem("background =").contains("TOML"));
    }
}
