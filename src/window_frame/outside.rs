//! The shadow of a window that can be seen through. A shadow is drawn whole, including the part
//! under the window, where it would darken what shows through.

use std::cell::Cell;
use std::rc::Rc;

use super::whole_pixels;
use gpui::{
    Bounds, BoxShadow, ContentMask, Corners, IntoElement, Pixels, Styled, canvas, point, px,
};

/// How far to stay clear of a pixel that shouldn't be drawn, in pixels of the screen.
const SHORT: f32 = 0.25;

/// Where the window ended up inside its surface, once that is known.
pub(super) type Place = Rc<Cell<Bounds<Pixels>>>;

/// Draws only what falls outside the window. Its place comes from the layout, as working it out
/// from the margins can be a pixel off.
pub(super) fn shadow_around(
    place: Place,
    corners: Corners<Pixels>,
    shadow: Vec<BoxShadow>,
) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |surface, (), window, _| {
            let (inner, scale) = (place.get(), window.scale_factor());
            // Shadows take in all of any pixel they touch too.
            let short = px(SHORT / scale);
            let shape = Bounds::from_corners(
                inner.origin + point(short, short),
                inner.bottom_right() - point(short, short),
            );
            let shadow = shadow.iter().map(|layer| BoxShadow {
                offset: layer.offset.map(|at| whole_pixels(at, scale)),
                spread_radius: whole_pixels(layer.spread_radius, scale),
                ..layer.clone()
            });
            let shadow: Vec<_> = shadow.collect();
            for bounds in masks(surface, inner, corners, scale) {
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    window.paint_drop_shadows(shape, corners, &shadow);
                });
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// Masks that together let through what is outside the window, and no pixel of the screen twice.
///
/// A mask that ends partway through a pixel takes in all of it, and at a scale like 4/3 most would.
/// So the window is cut up in pixels of the screen, and each mask ends just short of its last ones.
fn masks(
    surface: Bounds<Pixels>,
    inner: Bounds<Pixels>,
    corners: Corners<Pixels>,
    scale: f32,
) -> Vec<Bounds<Pixels>> {
    let round = |bounds: Bounds<Pixels>| {
        let round = |at: Pixels| (whole_pixels(at, scale) * scale).round();
        Bounds::from_corners(bounds.origin.map(round), bounds.bottom_right().map(round))
    };
    let corners = corners.map(|radius| *radius * scale);
    let areas = outside(round(surface), round(inner), corners).into_iter();
    let masks = areas.map(|area| {
        let short = point(px(SHORT), px(SHORT));
        Bounds::from_corners(
            (area.origin + short).map(|at| at / scale),
            (area.bottom_right() - short).map(|at| at / scale),
        )
    });
    masks.collect()
}

/// Everything between a surface and the rounded rectangle in it, in pixels of the screen. The
/// corners are cut into rows.
fn outside(
    surface: Bounds<Pixels>,
    inner: Bounds<Pixels>,
    corners: Corners<Pixels>,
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
        for index in 0..f32::from(radius).ceil() as usize {
            let from_edge = px(index as f32);
            // Up to where the curve is halfway down the row.
            let rise = f32::from(radius - from_edge) - 0.5;
            let curve = f32::from(radius).powi(2) - rise.powi(2);
            let width = (radius - px(curve.max(0.0).sqrt())).round();
            let top = if at_top {
                inner.top() + from_edge
            } else {
                inner.bottom() - from_edge - px(1.0)
            };
            let left = if at_left {
                inner.left()
            } else {
                inner.right() - width
            };
            areas.push(area(left, top, left + width, top + px(1.0)));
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

    /// How often each pixel of the screen is drawn. gpui takes in all of any pixel a mask touches.
    fn drawn(masks: &[Bounds<Pixels>], scale: f32, (width, height): (usize, usize)) -> Vec<usize> {
        let mut drawn = vec![0; width * height];
        for mask in masks {
            let first = |at: Pixels| (f32::from(at) * scale).floor() as usize;
            let last = |at: Pixels| (f32::from(at) * scale).ceil() as usize;
            for y in first(mask.top())..last(mask.bottom()).min(height) {
                for x in first(mask.left())..last(mask.right()).min(width) {
                    drawn[y * width + x] += 1;
                }
            }
        }
        drawn
    }

    #[test]
    fn every_pixel_outside_is_drawn_once_at_any_scale() {
        for scale in [1.0, 1.25, 1.333_333_4, 1.5, 1.666_666_6, 1.75, 2.0, 3.0] {
            for more in [0.0, 1.0, 2.0] {
                let surface = bounds(0., 0., 200. + more, 160. + more);
                let inner = bounds(40., 40., 160. + more, 120. + more);
                let masks = masks(surface, inner, Corners::all(px(12.0)), scale);
                let on_screen = |at: f32| (at * scale - 0.5).ceil();
                let (width, height) = (on_screen(200. + more), on_screen(160. + more));
                let (width, height) = (width as usize, height as usize);
                let drawn = drawn(&masks, scale, (width, height));

                let radius = 12.0 * scale;
                let from = on_screen(40.);
                let (right, bottom) = (on_screen(160. + more), on_screen(120. + more));
                for (index, count) in drawn.into_iter().enumerate() {
                    let (x, y) = (index % width, index / width);
                    // How far outside the rounded rectangle its middle is.
                    let past = |at: usize, to: f32| {
                        let at = at as f32 + 0.5;
                        (from + radius - at).max(at - to + radius)
                    };
                    let (dx, dy) = (past(x, right), past(y, bottom));
                    let distance = if dx > 0.0 && dy > 0.0 {
                        dx.hypot(dy) - radius
                    } else {
                        dx.max(dy) - radius
                    };
                    let at = format!("{x}, {y} at {scale}, {more} larger");
                    if distance > 1.0 {
                        assert_eq!(count, 1, "outside: {at}");
                    } else if distance < -1.0 {
                        assert_eq!(count, 0, "inside: {at}");
                    } else {
                        assert!(count <= 1, "at the edge: {at}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_window_that_fills_its_surface_has_no_outside() {
        let surface = bounds(0., 0., 100., 80.);
        assert!(masks(surface, surface, Corners::default(), 1.333_333_4).is_empty());
    }
}
