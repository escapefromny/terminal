//! What the tab bar does as the window's title bar: hold the window buttons and move the window.

use efnyui::buttons;
use gpui::{App, Decorations, Pixels, Point, Window, WindowButton, point, px};

pub use efnyui::buttons::{double_click, mouse_is_inside};

use crate::window_frame::RADIUS;

pub const HEIGHT: Pixels = px(38.0);

/// The bar always keeps at least this much empty space, however many tabs are open, so there is
/// somewhere obvious to grab the window.
pub const MIN_GRAB_WIDTH: Pixels = px(96.0);

/// Room for the Mac's own buttons, including the space around them.
const SYSTEM_BUTTONS_WIDTH: Pixels = px(80.0);
const SYSTEM_BUTTON_SIZE: Pixels = px(14.0);

/// Where the Mac should put its buttons, centered in the bar.
pub fn system_button_position() -> Point<Pixels> {
    point(px(13.0), (HEIGHT - SYSTEM_BUTTON_SIZE) / 2.0)
}

/// What goes at each end of the bar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ends {
    /// Space to leave for buttons the system draws, or for a rounded corner.
    pub reserved: Pixels,
    pub left: Vec<WindowButton>,
    pub right: Vec<WindowButton>,
}

impl Ends {
    pub fn current(window: &Window, cx: &App) -> Self {
        if cfg!(target_os = "macos") {
            return Self::system(window.is_fullscreen());
        }
        let drawn = window.window_decorations() != Decorations::Server;
        Self::drawn(buttons::Ends::of(window, cx), drawn)
    }

    fn system(fullscreen: bool) -> Self {
        Self {
            // Full screen hides the buttons, so there is nothing to make room for.
            reserved: if fullscreen {
                px(0.0)
            } else {
                SYSTEM_BUTTONS_WIDTH
            },
            ..Self::default()
        }
    }

    /// With the desktop's buttons, in a frame that is `drawn` by us or not.
    fn drawn(buttons: buttons::Ends, drawn: bool) -> Self {
        let buttons::Ends { left, right } = buttons;
        // Without buttons there, the first tab would stick out of the window's corner.
        let in_corner = drawn && left.is_empty();
        Self {
            reserved: if in_corner { RADIUS } else { px(0.0) },
            left,
            right,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use WindowButton::{Close, Maximize, Minimize};

    fn drawn(left: &[WindowButton], right: &[WindowButton]) -> Ends {
        let (left, right) = (left.into(), right.into());
        Ends::drawn(buttons::Ends { left, right }, true)
    }

    #[test]
    fn the_mac_gets_room_for_its_buttons_except_in_full_screen() {
        assert_eq!(Ends::system(false).reserved, SYSTEM_BUTTONS_WIDTH);
        assert_eq!(Ends::system(true), Ends::default());
    }

    #[test]
    fn the_first_tab_clears_the_corner_without_buttons_there() {
        let left = drawn(&[Close, Minimize, Maximize], &[]);
        assert_eq!(left.left, [Close, Minimize, Maximize]);
        assert_eq!(left.reserved, px(0.0));
        // GNOME's default has only a close button.
        let right = drawn(&[], &[Close]);
        assert_eq!(right.right, [Close]);
        assert_eq!(right.reserved, RADIUS);
        // The desktop's own frame has no corner of ours.
        assert_eq!(
            Ends::drawn(buttons::Ends::default(), false),
            Ends::default()
        );
    }
}
