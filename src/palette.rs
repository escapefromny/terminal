//! Terminal colors.

use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb as AnsiRgb};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn hex(value: u32) -> Self {
        Self {
            r: (value >> 16) as u8,
            g: (value >> 8) as u8,
            b: value as u8,
        }
    }

    pub fn dimmed(self) -> Self {
        let dim = |channel: u8| (u16::from(channel) * 2 / 3) as u8;
        Self {
            r: dim(self.r),
            g: dim(self.g),
            b: dim(self.b),
        }
    }
}

impl From<AnsiRgb> for Rgb {
    fn from(color: AnsiRgb) -> Self {
        Self {
            r: color.r,
            g: color.g,
            b: color.b,
        }
    }
}

impl From<Rgb> for gpui::Hsla {
    fn from(color: Rgb) -> Self {
        let value = (u32::from(color.r) << 16) | (u32::from(color.g) << 8) | u32::from(color.b);
        gpui::rgb(value).into()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Palette {
    pub foreground: Rgb,
    pub background: Rgb,
    pub cursor: Rgb,
    pub selection: Rgb,
    /// The tab bar, behind the inactive tabs.
    pub bar: Rgb,
    /// Text that should recede, such as inactive tab titles.
    pub muted: Rgb,
    pub ansi: [Rgb; 16],
}

impl Palette {
    pub fn solarized_dark() -> Self {
        Self {
            foreground: Rgb::hex(0xf8f8f2),
            background: Rgb::hex(0x002b36),
            cursor: Rgb::hex(0x93a1a1),
            selection: Rgb::hex(0x0f4b5a),
            bar: Rgb::hex(0x00212b),
            muted: Rgb::hex(0x657b83),
            ansi: [
                0x073642, 0xdc322f, 0x859900, 0xb58900, 0x268bd2, 0xd33682, 0x2aa198, 0xeee8d5,
                0x002b36, 0xcb4b16, 0x586e75, 0x657b83, 0x839496, 0x6c71c4, 0x93a1a1, 0xfdf6e3,
            ]
            .map(Rgb::hex),
        }
    }

    /// Laid over the background of a selected block, whatever that background is.
    pub fn over_selected_block(&self) -> gpui::Hsla {
        gpui::Hsla::from(self.ansi[9]).opacity(0.25)
    }

    /// Resolves a cell's color, honoring colors a program has redefined.
    pub fn resolve(&self, color: Color, overrides: &Colors) -> Rgb {
        let index = match color {
            Color::Spec(rgb) => return rgb.into(),
            Color::Indexed(index) => usize::from(index),
            Color::Named(name) => name as usize,
        };
        overrides[index].map_or_else(|| self.indexed(index), Rgb::from)
    }

    /// Looks up a color by alacritty's index: 0-255 as in xterm, then the named colors.
    pub fn indexed(&self, index: usize) -> Rgb {
        const DIM_BLACK: usize = NamedColor::DimBlack as usize;
        const DIM_WHITE: usize = NamedColor::DimWhite as usize;
        const FOREGROUND: usize = NamedColor::Foreground as usize;
        const BACKGROUND: usize = NamedColor::Background as usize;
        const CURSOR: usize = NamedColor::Cursor as usize;
        const DIM_FOREGROUND: usize = NamedColor::DimForeground as usize;

        match index {
            0..16 => self.ansi[index],
            16..232 => {
                let cube = index - 16;
                let level = |step: usize| if step == 0 { 0 } else { (55 + step * 40) as u8 };
                Rgb {
                    r: level(cube / 36),
                    g: level(cube / 6 % 6),
                    b: level(cube % 6),
                }
            }
            232..256 => {
                let gray = (8 + (index - 232) * 10) as u8;
                Rgb {
                    r: gray,
                    g: gray,
                    b: gray,
                }
            }
            FOREGROUND => self.foreground,
            BACKGROUND => self.background,
            CURSOR => self.cursor,
            DIM_BLACK..=DIM_WHITE => self.ansi[index - DIM_BLACK].dimmed(),
            DIM_FOREGROUND => self.foreground.dimmed(),
            _ => self.foreground,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(color: Color) -> Rgb {
        Palette::solarized_dark().resolve(color, &Colors::default())
    }

    #[test]
    fn named_colors_come_from_the_palette() {
        let palette = Palette::solarized_dark();
        for (name, expected) in [
            (NamedColor::Black, palette.ansi[0]),
            (NamedColor::Red, palette.ansi[1]),
            (NamedColor::BrightWhite, palette.ansi[15]),
            (NamedColor::Foreground, palette.foreground),
            (NamedColor::BrightForeground, palette.foreground),
            (NamedColor::Background, palette.background),
            (NamedColor::Cursor, palette.cursor),
            (NamedColor::DimRed, palette.ansi[1].dimmed()),
            (NamedColor::DimWhite, palette.ansi[7].dimmed()),
            (NamedColor::DimForeground, palette.foreground.dimmed()),
        ] {
            assert_eq!(resolve(Color::Named(name)), expected, "{name:?}");
        }
    }

    #[test]
    fn indexed_colors_match_xterm() {
        for (index, expected) in [
            (16, 0x000000),
            (17, 0x00005f),
            (21, 0x0000ff),
            (46, 0x00ff00),
            (196, 0xff0000),
            (208, 0xff8700),
            (231, 0xffffff),
            (232, 0x080808),
            (255, 0xeeeeee),
        ] {
            assert_eq!(
                resolve(Color::Indexed(index)),
                Rgb::hex(expected),
                "{index}"
            );
        }
    }

    #[test]
    fn true_color_passes_through() {
        let color = AnsiRgb { r: 1, g: 2, b: 3 };
        assert_eq!(resolve(Color::Spec(color)), Rgb::hex(0x010203));
    }

    #[test]
    fn program_overrides_win() {
        let mut overrides = Colors::default();
        overrides[1] = Some(AnsiRgb { r: 9, g: 8, b: 7 });
        let palette = Palette::solarized_dark();
        let red = palette.resolve(Color::Named(NamedColor::Red), &overrides);
        assert_eq!(red, Rgb::hex(0x090807));
        assert_eq!(palette.resolve(Color::Indexed(1), &overrides), red);
    }

    #[test]
    fn every_index_resolves() {
        let palette = Palette::solarized_dark();
        for index in 0..alacritty_terminal::term::color::COUNT {
            palette.indexed(index);
        }
    }
}
