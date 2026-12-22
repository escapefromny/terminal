//! Keeps text apart from what it is drawn on.

use std::sync::LazyLock;

use super::{Palette, Rgb};

/// As WCAG counts it, where 1 is invisible and 21 is black on white. Enough to read, while text
/// that is meant to recede still does.
const READABLE: f32 = 3.0;

/// How much light each level of a channel gives off.
static LIGHT: LazyLock<[f32; 256]> = LazyLock::new(|| {
    std::array::from_fn(|level| {
        let level = level as f32 / 255.0;
        if level <= 0.04045 {
            level / 12.92
        } else {
            ((level + 0.055) / 1.055).powf(2.4)
        }
    })
});

impl Rgb {
    pub fn luminance(self) -> f32 {
        let light = |channel: u8| LIGHT[usize::from(channel)];
        0.2126 * light(self.r) + 0.7152 * light(self.g) + 0.0722 * light(self.b)
    }

    pub fn contrast(self, other: Self) -> f32 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// Black or white, whichever can be read on this.
    pub fn text_on(self) -> Self {
        let (black, white) = (Self::hex(0x000000), Self::hex(0xffffff));
        // White looks better than the numbers say, so it wins unless it is hard to read.
        if self.contrast(white) >= READABLE {
            white
        } else {
            black
        }
    }
}

impl Palette {
    /// The color to draw text in so that it can be read, which is the one given if possible.
    pub fn readable(&self, text: Rgb, behind: Rgb) -> Rgb {
        if !self.minimum_contrast || text.contrast(behind) >= READABLE {
            return text;
        }
        let ends = [self.foreground, self.background];
        let toward = if ends[0].contrast(behind) >= ends[1].contrast(behind) {
            ends[0]
        } else {
            ends[1]
        };
        (1..10)
            .map(|step| text.mix(toward, step as f32 / 10.0))
            .find(|mixed| mixed.contrast(behind) >= READABLE)
            .unwrap_or(toward)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_is_counted_as_wcag_does() {
        let (black, white) = (Rgb::hex(0), Rgb::hex(0xffffff));
        assert!((black.contrast(white) - 21.0).abs() < 0.01);
        assert_eq!(white.contrast(white), 1.0);
        let gray = Rgb::hex(0x777777);
        assert!((gray.contrast(white) - 4.48).abs() < 0.01);
    }

    #[test]
    fn only_text_that_cannot_be_read_changes() {
        let mut palette = Palette::solarized_dark();
        let behind = palette.background;
        // Solarized's bright black is its background.
        assert_eq!(palette.ansi[8], behind);
        let lifted = palette.readable(palette.ansi[8], behind);
        assert!(lifted.contrast(behind) >= READABLE);
        assert!(lifted.contrast(behind) < 4.5, "no more than it takes");
        assert_eq!(palette.readable(palette.ansi[4], behind), palette.ansi[4]);

        palette.minimum_contrast = false;
        assert_eq!(palette.readable(palette.ansi[8], behind), behind);
    }

    #[test]
    fn text_on_a_bright_color_is_black() {
        assert_eq!(Rgb::hex(0xbd93f9).text_on(), Rgb::hex(0));
        assert_eq!(Rgb::hex(0xcb4b16).text_on(), Rgb::hex(0xffffff));
    }
}
