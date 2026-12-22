//! The shadow of a window that can be seen through. A shadow is drawn whole, including the part
//! under the window, where it would darken what shows through.

use gpui::{
    Bounds, BoxShadow, ContentMask, Corners, Edges, IntoElement, Pixels, Styled, canvas, point, px,
};

/// Draws only what falls outside the window, which is as far inside this element as the margins.
pub(super) fn shadow_around(
    margins: Edges<Pixels>,
    corners: Corners<Pixels>,
    shadow: Vec<BoxShadow>,
) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |surface, (), window, _| {
            let inner = Bounds::from_corners(
                surface.origin + point(margins.left, margins.top),
                surface.bottom_right() - point(margins.right, margins.bottom),
            );
            let row = px(1.0 / window.scale_factor());
            for bounds in outside(surface, inner, corners, row) {
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    window.paint_drop_shadows(inner, corners, &shadow);
                });
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// Everything between a surface and the rounded rectangle in it. The corners are cut into rows.
fn outside(
    surface: Bounds<Pixels>,
    inner: Bounds<Pixels>,
    corners: Corners<Pixels>,
    row: Pixels,
) -> Vec<Bounds<Pixels>> {
    let area =
        |left, top, right, bottom| Bounds::from_corners(point(left, top), point(right, bottom));
    let mut areas = vec![
        area(surface.left(), surface.top(), surface.right(), inner.top()),
        area(
            surface.left(),
            inner.bottom(),
            surface.right(),
            surface.bottom(),
        ),
        area(surface.left(), inner.top(), inner.left(), inner.bottom()),
        area(inner.right(), inner.top(), surface.right(), inner.bottom()),
    ];
    for (radius, at_left, at_top) in [
        (corners.top_left, true, true),
        (corners.top_right, false, true),
        (corners.bottom_left, true, false),
        (corners.bottom_right, false, false),
    ] {
        for index in 0..(radius / row).ceil() as usize {
            let from_edge = row * index as f32;
            // Up to where the curve is halfway down the row, in whole pixels.
            let rise = radius - from_edge - row / 2.0;
            let curve = f32::from(radius).powi(2) - f32::from(rise).powi(2);
            let width = radius - px(curve.max(0.0).sqrt());
            let width = row * (width / row).round();
            let top = if at_top {
                inner.top() + from_edge
            } else {
                inner.bottom() - from_edge - row
            };
            let left = if at_left {
                inner.left()
            } else {
                inner.right() - width
            };
            areas.push(area(left, top, left + width, top + row));
        }
    }
    areas.retain(|area| !area.is_empty());
    areas
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(left: f32, top: f32, right: f32, bottom: f32) -> Bounds<Pixels> {
        Bounds::from_corners(point(px(left), px(top)), point(px(right), px(bottom)))
    }

    #[test]
    fn covers_the_margin_and_the_corners_once_and_nothing_else() {
        let (surface, inner) = (bounds(0., 0., 100., 80.), bounds(20., 20., 80., 60.));
        let areas = outside(surface, inner, Corners::all(px(12.0)), px(0.5));
        for x in 0..200 {
            for y in 0..160 {
                let (x, y) = (x as f32 * 0.5 + 0.25, y as f32 * 0.5 + 0.25);
                // How far outside the rounded rectangle this is.
                let past = |at: f32, from: f32, to: f32| (from + 12.0 - at).max(at - to + 12.0);
                let (dx, dy) = (past(x, 20., 80.), past(y, 20., 60.));
                let distance = if dx > 0.0 && dy > 0.0 {
                    dx.hypot(dy) - 12.0
                } else {
                    dx.max(dy) - 12.0
                };
                let at = point(px(x), px(y));
                let count = areas.iter().filter(|area| area.contains(&at)).count();
                if distance > 0.5 {
                    assert_eq!(count, 1, "outside at {x}, {y}");
                } else if distance < -0.5 {
                    assert_eq!(count, 0, "inside at {x}, {y}");
                } else {
                    assert!(count <= 1, "at the edge at {x}, {y}");
                }
            }
        }
    }

    #[test]
    fn a_window_that_fills_its_surface_has_no_outside() {
        let surface = bounds(0., 0., 100., 80.);
        assert!(outside(surface, surface, Corners::default(), px(1.0)).is_empty());
    }
}
