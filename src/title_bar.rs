//! What the tab bar does as the window's title bar: hold the window buttons and move the window.

use gpui::{
    AnyElement, App, Bounds, Decorations, Hsla, IntoElement, MouseButton, ParentElement,
    PathBuilder, Pixels, Point, Styled, Window, WindowButton, WindowButtonLayout, WindowControls,
    canvas, div, point, prelude::*, px, rgb,
};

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

/// Who draws the close, minimize and maximize buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonSource {
    /// The Mac draws them over the bar, and the bar leaves room.
    System,
    /// We draw them where the desktop's settings say, unless it insists on its own title bar.
    Drawn,
}

impl ButtonSource {
    pub const NATIVE: Self = if cfg!(target_os = "macos") {
        Self::System
    } else {
        Self::Drawn
    };
}

/// What goes at each end of the bar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ends {
    /// Space to leave for buttons the system draws.
    pub reserved: Pixels,
    pub left: Vec<WindowButton>,
    pub right: Vec<WindowButton>,
}

impl Ends {
    pub fn current(source: ButtonSource, window: &Window, cx: &App) -> Self {
        match source {
            ButtonSource::System => Self::system(window.is_fullscreen()),
            ButtonSource::Drawn if window.window_decorations() == Decorations::Server => {
                Self::default()
            }
            ButtonSource::Drawn => Self::drawn(cx.button_layout(), window.window_controls()),
        }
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

    fn drawn(layout: Option<WindowButtonLayout>, supported: WindowControls) -> Self {
        let layout = layout.unwrap_or(WindowButtonLayout {
            left: [None; 3],
            right: [
                Some(WindowButton::Minimize),
                Some(WindowButton::Maximize),
                Some(WindowButton::Close),
            ],
        });
        let usable = |side: [Option<WindowButton>; 3]| {
            let buttons = side.into_iter().flatten();
            buttons
                .filter(|button| match button {
                    WindowButton::Minimize => supported.minimize,
                    WindowButton::Maximize => supported.maximize,
                    WindowButton::Close => true,
                })
                .collect()
        };
        Self {
            reserved: px(0.0),
            left: usable(layout.left),
            right: usable(layout.right),
        }
    }
}

/// Tells a drag from a click, so pressing a tab can both show it and move the window.
#[derive(Debug, Default)]
pub struct WindowDrag {
    pressed_at: Option<Point<Pixels>>,
}

impl WindowDrag {
    const THRESHOLD: f32 = 4.0;

    pub fn press(&mut self, position: Point<Pixels>) {
        self.pressed_at = Some(position);
    }

    /// Returns true once per press, when the pointer has moved far enough to mean it. The system
    /// takes over from there and we may never see the release.
    pub fn moved(&mut self, position: Point<Pixels>, pressed: Option<MouseButton>) -> bool {
        if pressed != Some(MouseButton::Left) {
            self.pressed_at = None;
            return false;
        }
        let Some(start) = self.pressed_at else {
            return false;
        };
        let distance = (position - start).magnitude() as f32;
        let started = distance >= Self::THRESHOLD;
        if started {
            self.pressed_at = None;
        }
        started
    }
}

/// Does what a double-click on a title bar does on this desktop.
pub fn double_click(window: &Window) {
    if cfg!(target_os = "macos") {
        window.titlebar_double_click();
    } else {
        window.zoom_window();
    }
}

/// Draws one side's buttons. `close` runs instead of closing the window directly, so the caller
/// decides what closing means.
pub fn buttons(
    buttons: &[WindowButton],
    active: bool,
    idle: Hsla,
    close: impl Fn(&mut Window, &mut App) + Clone + 'static,
) -> Option<AnyElement> {
    const GROUP: &str = "window-buttons";
    if buttons.is_empty() {
        return None;
    }
    let circles: Vec<_> = buttons
        .iter()
        .map(|&button| {
            let color = match button {
                WindowButton::Close => rgb(0xff5f57),
                WindowButton::Minimize => rgb(0xfebc2e),
                WindowButton::Maximize => rgb(0x28c840),
            };
            let close = close.clone();
            div()
                .id(button.id())
                .debug_selector(|| format!("window-{}", button.id()))
                .size(px(12.0))
                .rounded_full()
                .bg(if active { color.into() } else { idle })
                .group_hover(GROUP, move |style| style.bg(color))
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .on_click(move |_, window, cx| match button {
                    WindowButton::Close => close(window, cx),
                    WindowButton::Minimize => window.minimize_window(),
                    WindowButton::Maximize => window.zoom_window(),
                })
                .child(
                    div()
                        .size_full()
                        .invisible()
                        .group_hover(GROUP, |style| style.visible())
                        .child(
                            canvas(
                                |_, _, _| {},
                                move |bounds, _, window, _| paint_symbol(button, bounds, window),
                            )
                            .size_full(),
                        ),
                )
        })
        .collect();
    Some(
        div()
            .group(GROUP)
            .flex()
            .flex_none()
            .h_full()
            .items_center()
            .gap_2()
            .px(px(13.0))
            .children(circles)
            .into_any_element(),
    )
}

fn paint_symbol(button: WindowButton, bounds: Bounds<Pixels>, window: &mut Window) {
    let at = |x: f32, y: f32| {
        point(
            bounds.left() + bounds.size.width * x,
            bounds.top() + bounds.size.height * y,
        )
    };
    let strokes: &[[Point<Pixels>; 2]] = &match button {
        WindowButton::Close => [[at(0.3, 0.3), at(0.7, 0.7)], [at(0.7, 0.3), at(0.3, 0.7)]],
        WindowButton::Minimize => [[at(0.24, 0.5), at(0.76, 0.5)]; 2],
        WindowButton::Maximize => [
            [at(0.24, 0.5), at(0.76, 0.5)],
            [at(0.5, 0.24), at(0.5, 0.76)],
        ],
    };
    for stroke in strokes {
        let mut path = PathBuilder::stroke(px(1.2));
        path.add_polygon(stroke, false);
        if let Ok(path) = path.build() {
            window.paint_path(path, gpui::black().opacity(0.6));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use WindowButton::{Close, Maximize, Minimize};

    fn drawn(left: &[WindowButton], right: &[WindowButton], supported: WindowControls) -> Ends {
        let side = |buttons: &[WindowButton]| std::array::from_fn(|i| buttons.get(i).copied());
        let layout = WindowButtonLayout {
            left: side(left),
            right: side(right),
        };
        Ends::drawn(Some(layout), supported)
    }

    #[test]
    fn the_mac_gets_room_for_its_buttons_except_in_full_screen() {
        assert_eq!(Ends::system(false).reserved, SYSTEM_BUTTONS_WIDTH);
        assert_eq!(Ends::system(true), Ends::default());
    }

    #[test]
    fn drawn_buttons_follow_the_desktop() {
        let all = WindowControls::default();
        let left = drawn(&[Close, Minimize, Maximize], &[], all);
        assert_eq!(left.left, [Close, Minimize, Maximize]);
        assert!(left.right.is_empty());

        let split = drawn(&[Close], &[Minimize, Maximize], all);
        assert_eq!(split.left, [Close]);
        assert_eq!(split.right, [Minimize, Maximize]);

        // GNOME's default has only a close button.
        assert_eq!(drawn(&[], &[Close], all).right, [Close]);
        assert_eq!(drawn(&[], &[], all), Ends::default());
    }

    #[test]
    fn an_unknown_layout_falls_back_to_the_right() {
        let ends = Ends::drawn(None, WindowControls::default());
        assert!(ends.left.is_empty());
        assert_eq!(ends.right, [Minimize, Maximize, Close]);
    }

    #[test]
    fn buttons_that_would_do_nothing_are_left_out() {
        let supported = WindowControls {
            minimize: false,
            maximize: false,
            ..WindowControls::default()
        };
        let ends = drawn(&[Close, Minimize, Maximize], &[], supported);
        assert_eq!(ends.left, [Close]);
    }

    #[test]
    fn a_drag_starts_once_past_the_threshold() {
        let held = Some(MouseButton::Left);
        let mut drag = WindowDrag::default();
        drag.press(point(px(10.0), px(10.0)));
        assert!(!drag.moved(point(px(12.0), px(11.0)), held));
        assert!(drag.moved(point(px(10.0), px(15.0)), held));
        assert!(!drag.moved(point(px(50.0), px(50.0)), held));
    }

    #[test]
    fn moving_without_a_press_in_the_bar_does_nothing() {
        let far = point(px(500.0), px(500.0));
        let mut drag = WindowDrag::default();
        assert!(!drag.moved(far, Some(MouseButton::Left)));

        // The button came up somewhere we didn't see.
        drag.press(point(px(0.0), px(0.0)));
        assert!(!drag.moved(far, None));
        assert!(!drag.moved(far, Some(MouseButton::Left)));
    }
}
