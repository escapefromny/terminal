//! The edge of a window that has to draw its own, as on GNOME: shadow, rounded corners and
//! somewhere to resize it. The Mac draws all of this itself.
//!
//! The window's surface is larger than the window looks. The margin holds the shadow, and the part
//! of it nearest the window resizes it. An edge against the screen or another window has none.

use gpui::{
    AnyElement, Bounds, BoxShadow, Corners, CursorStyle, Decorations, Div, Edges, Hsla,
    IntoElement, MouseButton, ParentElement, Pixels, ResizeEdge, Size, Stateful, Styled, Tiling,
    Window, div, point, prelude::*, px, size,
};

mod outside;

/// Rounds to whole pixels of the screen, the way that layout and painting do. At a scale like 4/3
/// few lengths are whole already, and sums of them end up a pixel off unless each is rounded first.
pub fn whole_pixels(length: Pixels, scale: f32) -> Pixels {
    (length * scale - px(0.5)).ceil() / scale
}

/// Room for the shadow around the window.
const MARGIN: Pixels = px(40.0);

/// How far outside the window it can still be grabbed to resize.
const GRIP: Pixels = px(10.0);

/// How far along an edge its corner reaches.
const CORNER_REACH: Pixels = px(20.0);

pub const RADIUS: Pixels = px(12.0);

const EDGES: [ResizeEdge; 8] = [
    ResizeEdge::Top,
    ResizeEdge::Bottom,
    ResizeEdge::Left,
    ResizeEdge::Right,
    // After the sides, so that corners win where they overlap.
    ResizeEdge::TopLeft,
    ResizeEdge::TopRight,
    ResizeEdge::BottomLeft,
    ResizeEdge::BottomRight,
];

/// Which edges are ours to draw.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WindowFrame {
    /// `None` when the system draws the frame.
    tiling: Option<Tiling>,
    /// The margin of a free edge, in whole pixels of the screen as layout has it.
    margin: Pixels,
}

impl WindowFrame {
    pub fn of(window: &Window) -> Self {
        let tiling = match window.window_decorations() {
            Decorations::Server => None,
            Decorations::Client { tiling } => Some(tiling),
        };
        let margin = whole_pixels(MARGIN, window.scale_factor());
        Self { tiling, margin }
    }

    /// The space between the surface and the window.
    pub fn margins(&self) -> Edges<Pixels> {
        let margin = |tiled: bool| if tiled { px(0.0) } else { self.margin };
        self.tiling.map_or(Edges::default(), |tiling| Edges {
            top: margin(tiling.top),
            right: margin(tiling.right),
            bottom: margin(tiling.bottom),
            left: margin(tiling.left),
        })
    }

    /// A corner is round only where both of its edges are free.
    pub fn corners(&self) -> Corners<Pixels> {
        let radius = |tiled: bool| if tiled { px(0.0) } else { RADIUS };
        self.tiling.map_or(Corners::default(), |tiling| Corners {
            top_left: radius(tiling.top || tiling.left),
            top_right: radius(tiling.top || tiling.right),
            bottom_right: radius(tiling.bottom || tiling.right),
            bottom_left: radius(tiling.bottom || tiling.left),
        })
    }

    /// The surface to open so that the window has this size. Whether the desktop will draw the frame
    /// isn't known until then, so this goes by what is usual.
    pub fn surface_for(window: Size<Pixels>) -> Size<Pixels> {
        if cfg!(target_os = "macos") {
            window
        } else {
            size(window.width + MARGIN * 2.0, window.height + MARGIN * 2.0)
        }
    }

    /// The size of the window inside a surface of this size.
    pub fn inner_size(&self, surface: Size<Pixels>) -> Size<Pixels> {
        let margins = self.margins();
        size(
            surface.width - margins.left - margins.right,
            surface.height - margins.top - margins.bottom,
        )
    }

    /// The part of the surface that takes the mouse. The rest of the shadow lets it through to
    /// whatever is behind.
    fn input_region(&self, surface: Size<Pixels>) -> Bounds<Pixels> {
        let margins = self.margins();
        let unused = |margin: Pixels| (margin - GRIP).max(px(0.0));
        Bounds::from_corners(
            point(unused(margins.left), unused(margins.top)),
            point(
                surface.width - unused(margins.right),
                surface.height - unused(margins.bottom),
            ),
        )
    }

    fn can_resize(&self, edge: ResizeEdge) -> bool {
        let Some(tiling) = self.tiling else {
            return false;
        };
        match edge {
            ResizeEdge::Top => !tiling.top,
            ResizeEdge::Bottom => !tiling.bottom,
            ResizeEdge::Left => !tiling.left,
            ResizeEdge::Right => !tiling.right,
            ResizeEdge::TopLeft => !tiling.top && !tiling.left,
            ResizeEdge::TopRight => !tiling.top && !tiling.right,
            ResizeEdge::BottomLeft => !tiling.bottom && !tiling.left,
            ResizeEdge::BottomRight => !tiling.bottom && !tiling.right,
        }
    }

    /// Puts the frame around a window's contents, which must round their own corners. If it is
    /// possible to see through them, the shadow stops at the window's edge.
    pub fn wrap(&self, contents: Div, see_through: bool, window: &mut Window) -> AnyElement {
        if self.tiling.is_none() {
            return contents.into_any_element();
        }
        window.set_client_inset(MARGIN);
        let corners = self.corners();
        window.set_client_corner_radii(corners);
        let region = self.input_region(window.viewport_size());
        window.set_input_region(Some(&[region]));

        let active = window.is_window_active();
        let margins = self.margins();
        let grips = EDGES
            .into_iter()
            .filter(|&edge| self.can_resize(edge))
            .map(|edge| grip(edge, margins));
        let contents = contents
            .debug_selector(|| "window".into())
            .rounded_tl(corners.top_left)
            .rounded_tr(corners.top_right)
            .rounded_br(corners.bottom_right)
            .rounded_bl(corners.bottom_left)
            .when(!see_through, |contents| contents.shadow(shadow(active)))
            // Covers the inner part of the grips.
            .occlude();
        div()
            .relative()
            .size_full()
            .pt(margins.top)
            .pr(margins.right)
            .pb(margins.bottom)
            .pl(margins.left)
            .when(see_through, |frame| {
                let place = outside::Place::default();
                let shadow = outside::shadow_around(place.clone(), corners, shadow(active));
                frame
                    .on_children_prepainted(move |children, _, _| {
                        // The contents come last.
                        place.set(children.last().copied().unwrap_or_default());
                    })
                    .child(shadow)
            })
            .children(grips)
            .child(contents)
            .into_any_element()
    }
}

/// A thin outline, then a soft shadow that falls downwards. It recedes when another window is in
/// use.
fn shadow(active: bool) -> Vec<BoxShadow> {
    let strength = if active { 1.0 } else { 0.55 };
    let layer = |down: f32, blur: f32, spread: f32, alpha: f32| {
        let color = Hsla {
            a: alpha * strength,
            ..gpui::black()
        };
        BoxShadow::new(px(0.0), px(down), color)
            .blur_radius(px(blur))
            .spread_radius(px(spread))
    };
    vec![
        layer(0.0, 0.0, 1.0, 0.3),
        layer(2.0, 4.0, 0.0, 0.25),
        layer(8.0, 10.0, 0.0, 0.4),
    ]
}

/// An invisible strip along an edge that resizes the window.
fn grip(edge: ResizeEdge, margins: Edges<Pixels>) -> Stateful<Div> {
    let (name, cursor) = match edge {
        ResizeEdge::Top => ("grip-top", CursorStyle::ResizeUpDown),
        ResizeEdge::Bottom => ("grip-bottom", CursorStyle::ResizeUpDown),
        ResizeEdge::Left => ("grip-left", CursorStyle::ResizeLeftRight),
        ResizeEdge::Right => ("grip-right", CursorStyle::ResizeLeftRight),
        ResizeEdge::TopLeft => ("grip-top-left", CursorStyle::ResizeUpLeftDownRight),
        ResizeEdge::BottomRight => ("grip-bottom-right", CursorStyle::ResizeUpLeftDownRight),
        ResizeEdge::TopRight => ("grip-top-right", CursorStyle::ResizeUpRightDownLeft),
        ResizeEdge::BottomLeft => ("grip-bottom-left", CursorStyle::ResizeUpRightDownLeft),
    };
    let (outer, reach) = (|margin: Pixels| margin - GRIP, GRIP + CORNER_REACH);
    let strip = div()
        .id(name)
        .debug_selector(|| name.into())
        .absolute()
        .cursor(cursor)
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
            window.start_window_resize(edge);
        });
    // Sides run the whole length of the window. Corners are squares reaching in under it.
    let across = |strip: Stateful<Div>| strip.left(margins.left).right(margins.right).h(GRIP);
    let along = |strip: Stateful<Div>| strip.top(margins.top).bottom(margins.bottom).w(GRIP);
    match edge {
        ResizeEdge::Top => across(strip).top(outer(margins.top)),
        ResizeEdge::Bottom => across(strip).bottom(outer(margins.bottom)),
        ResizeEdge::Left => along(strip).left(outer(margins.left)),
        ResizeEdge::Right => along(strip).right(outer(margins.right)),
        ResizeEdge::TopLeft => strip
            .size(reach)
            .top(outer(margins.top))
            .left(outer(margins.left)),
        ResizeEdge::TopRight => strip
            .size(reach)
            .top(outer(margins.top))
            .right(outer(margins.right)),
        ResizeEdge::BottomLeft => strip
            .size(reach)
            .bottom(outer(margins.bottom))
            .left(outer(margins.left)),
        ResizeEdge::BottomRight => strip
            .size(reach)
            .bottom(outer(margins.bottom))
            .right(outer(margins.right)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiled(top: bool, right: bool, bottom: bool, left: bool) -> WindowFrame {
        WindowFrame {
            tiling: Some(Tiling {
                top,
                left,
                right,
                bottom,
            }),
            margin: MARGIN,
        }
    }

    const SURFACE: Size<Pixels> = Size {
        width: px(1000.0),
        height: px(700.0),
    };

    #[test]
    fn a_free_window_has_a_frame_all_round() {
        let frame = tiled(false, false, false, false);
        assert_eq!(frame.margins(), Edges::all(MARGIN));
        assert_eq!(frame.corners(), Corners::all(RADIUS));
        assert_eq!(frame.inner_size(SURFACE), size(px(920.0), px(620.0)));
        if !cfg!(target_os = "macos") {
            let window = size(px(960.0), px(620.0));
            assert_eq!(frame.inner_size(WindowFrame::surface_for(window)), window);
        }
        assert!(EDGES.into_iter().all(|edge| frame.can_resize(edge)));
        // Only the grips take the mouse from what is behind the shadow.
        let region = frame.input_region(SURFACE);
        assert_eq!(region.origin, point(px(30.0), px(30.0)));
        assert_eq!(region.size, size(px(940.0), px(640.0)));
    }

    #[test]
    fn a_maximized_window_has_none() {
        let frame = tiled(true, true, true, true);
        assert_eq!(frame.margins(), Edges::default());
        assert_eq!(frame.corners(), Corners::default());
        assert_eq!(frame.inner_size(SURFACE), SURFACE);
        assert_eq!(frame.input_region(SURFACE).size, SURFACE);
        assert!(!EDGES.into_iter().any(|edge| frame.can_resize(edge)));
    }

    #[test]
    fn a_window_filling_the_left_half_is_free_only_on_the_right() {
        let frame = tiled(true, false, true, true);
        let right = Edges {
            right: MARGIN,
            ..Edges::default()
        };
        assert_eq!(frame.margins(), right);
        assert_eq!(frame.corners(), Corners::default());
        let resizable: Vec<_> = EDGES
            .into_iter()
            .filter(|&edge| frame.can_resize(edge))
            .collect();
        assert!(matches!(resizable[..], [ResizeEdge::Right]));
    }

    #[test]
    fn a_system_frame_is_left_alone() {
        let frame = WindowFrame::default();
        assert_eq!(frame.inner_size(SURFACE), SURFACE);
        assert_eq!(frame.corners(), Corners::default());
        assert!(!frame.can_resize(ResizeEdge::Top));
    }

    #[test]
    fn lengths_are_rounded_to_pixels_of_the_screen() {
        let pixels = |length, scale| f32::from(whole_pixels(px(length), scale) * scale).round();
        assert_eq!(pixels(40.0, 1.333_333_4), 53.0);
        assert_eq!(pixels(1040.0, 1.333_333_4), 1387.0);
        // Halfway goes down, as it does in gpui.
        assert_eq!(pixels(1.0, 1.5), 1.0);
        assert_eq!(whole_pixels(px(40.0), 2.0), px(40.0));
    }

    #[test]
    fn the_shadow_fits_its_margin() {
        for layer in shadow(true) {
            // gpui draws a blur out to three times its radius, though little shows past two.
            let reach = layer.offset.y + layer.spread_radius + layer.blur_radius * 3.0;
            assert!(reach <= MARGIN, "{reach:?}");
        }
    }
}
