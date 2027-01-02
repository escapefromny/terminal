//! Terminal colors.

use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb as AnsiRgb};

mod contrast;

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

    /// This color with some of another in it, from 0 to 1.
    pub fn mix(self, other: Self, amount: f32) -> Self {
        let channel = |a: u8, b: u8| {
            let (a, b) = (f32::from(a), f32::from(b));
            (a + (b - a) * amount).round() as u8
        };
        Self {
            r: channel(self.r, other.r),
            g: channel(self.g, other.g),
            b: channel(self.b, other.b),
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
    /// Behind selected text.
    pub selection: Rgb,
    /// The tab bar, behind the inactive tabs.
    pub bar: Rgb,
    /// Text that should recede, such as inactive tab titles.
    pub muted: Rgb,
    /// Text of the window itself, and less important text.
    pub text: Rgb,
    pub subtle: Rgb,
    /// Menus and dialogs, and the lines around them.
    pub panel: Rgb,
    pub outline: Rgb,
    /// What is switched on, chosen or has the keyboard.
    pub accent: Rgb,
    pub ansi: [Rgb; 16],
    /// Whether to change text colors that can't be read.
    pub minimum_contrast: bool,
}

impl Palette {
    /// Works out the colors that a terminal theme doesn't have.
    pub fn new(background: Rgb, foreground: Rgb, accent: Rgb, ansi: [Rgb; 16]) -> Self {
        let is_light = background.luminance() > foreground.luminance();
        // Light themes choose soft text, which is too faint for a window's small print.
        let text = foreground.mix(Rgb::hex(0), if is_light { 0.3 } else { 0.0 });
        let toward_text = |amount| background.mix(text, amount);
        let darker = if is_light { 0.05 } else { 0.2 };
        Self {
            foreground,
            background,
            cursor: accent,
            selection: toward_text(if is_light { 0.14 } else { 0.18 }),
            bar: background.mix(Rgb::hex(0), darker),
            muted: toward_text(0.65),
            text,
            subtle: toward_text(0.85),
            panel: toward_text(0.05),
            outline: toward_text(0.35),
            accent,
            ansi,
            minimum_contrast: true,
        }
    }

    pub fn solarized_dark() -> Self {
        Self {
            foreground: Rgb::hex(0xf8f8f2),
            background: Rgb::hex(0x002b36),
            cursor: Rgb::hex(0xcb4b16),
            selection: Rgb::hex(0x0f4b5a),
            bar: Rgb::hex(0x00212b),
            muted: Rgb::hex(0x657b83),
            text: Rgb::hex(0xeee8d5),
            subtle: Rgb::hex(0x93a1a1),
            panel: Rgb::hex(0x073642),
            outline: Rgb::hex(0x586e75),
            accent: Rgb::hex(0xcb4b16),
            ansi: [
                0x073642, 0xdc322f, 0x859900, 0xb58900, 0x268bd2, 0xd33682, 0x2aa198, 0xeee8d5,
                0x002b36, 0xcb4b16, 0x586e75, 0x657b83, 0x839496, 0x6c71c4, 0x93a1a1, 0xfdf6e3,
            ]
            .map(Rgb::hex),
            minimum_contrast: true,
        }
    }

    pub fn is_dark(&self) -> bool {
        self.background.luminance() <= 0.4
    }

    /// Laid over the background of a selected block, whatever that background is.
    pub fn over_selected_block(&self) -> gpui::Hsla {
        // A bright color, or any color on white, stands out with less of it.
        let is_strong = self.accent.luminance() > 0.25 || self.background.luminance() > 0.4;
        gpui::Hsla::from(self.accent).opacity(if is_strong { 0.15 } else { 0.25 })
    }

    /// Lines, borders and what the mouse is over. It is laid over the background, so that it stands
    /// out as much when that is see-through.
    pub fn faint(&self) -> gpui::Hsla {
        gpui::Hsla::from(self.text).opacity(0.15)
    }

    /// The same for a block whose command failed.
    pub fn over_failed_block(&self) -> gpui::Hsla {
        gpui::Hsla::from(self.ansi[1]).opacity(0.18)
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
