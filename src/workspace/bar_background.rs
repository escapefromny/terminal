//! What the tab bar and its active tab are drawn on. Both may be see-through, so they are painted
//! side by side rather than one over the other, which would be more solid where they overlap.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Bounds, Corners, Hsla, IntoElement, Pixels, Styled, Window, canvas, fill, point, px, size,
};

/// Where the active tab was laid out.
pub(super) type TabBounds = Rc<Cell<Option<Bounds<Pixels>>>>;

/// Goes in the active tab, to note where it is.
pub(super) fn note_bounds(bounds: TabBounds) -> impl IntoElement {
    canvas(move |area, _, _| bounds.set(Some(area)), |_, (), _, _| {})
        .absolute()
        .top_0()
        .left_0()
        .size_full()
}

/// Goes in the bar before anything else. `strip` is the part of the bar where tabs show.
pub(super) fn background(
    bar: Hsla,
    active: Hsla,
    corners: Corners<Pixels>,
    tab: TabBounds,
    strip: Rc<Cell<Bounds<Pixels>>>,
) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |area, (), window, _| {
            paint(area, bar, active, corners, tab.get(), strip.get(), window)
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

fn paint(
    area: Bounds<Pixels>,
    bar: Hsla,
    active: Hsla,
    corners: Corners<Pixels>,
    tab: Option<Bounds<Pixels>>,
    strip: Bounds<Pixels>,
    window: &mut Window,
) {
    let (left, right) = tab_edges(area, tab, strip);
    let (left, right) = (window.pixel_snap(left), window.pixel_snap(right));
    let mut piece = |from: Pixels, to: Pixels, color: Hsla, corners: Corners<Pixels>| {
        if to > from {
            let bounds = Bounds::new(point(from, area.top()), size(to - from, area.size.height));
            window.paint_quad(fill(bounds, color).corner_radii(corners));
        }
    };
    let zero = px(0.0);
    let start = Corners {
        top_left: corners.top_left,
        top_right: if left < area.right() {
            zero
        } else {
            corners.top_right
        },
        ..Corners::default()
    };
    let end = Corners {
        top_right: corners.top_right,
        ..Corners::default()
    };
    piece(area.left(), left, bar, start);
    piece(left, right, active, Corners::default());
    piece(right, area.right(), bar, end);
}

/// The part of the bar the active tab takes. Without one, everything is left of it.
fn tab_edges(
    area: Bounds<Pixels>,
    tab: Option<Bounds<Pixels>>,
    strip: Bounds<Pixels>,
) -> (Pixels, Pixels) {
    let visible = tab.map(|tab| tab.intersect(&strip));
    match visible.filter(|visible| visible.size.width > px(0.0)) {
        Some(visible) => (visible.left(), visible.right()),
        None => (area.right(), area.right()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_active_tab_leaves_a_gap_as_wide_as_what_shows_of_it() {
        let along = |from: f32, to: f32| {
            Bounds::from_corners(point(px(from), px(0.0)), point(px(to), px(38.0)))
        };
        let (bar, strip) = (along(0.0, 500.0), along(20.0, 400.0));
        let edges = |tab| tab_edges(bar, tab, strip);
        assert_eq!(edges(Some(along(100.0, 200.0))), (px(100.0), px(200.0)));
        assert_eq!(edges(Some(along(350.0, 450.0))), (px(350.0), px(400.0)));
        assert_eq!(edges(Some(along(-50.0, 50.0))), (px(20.0), px(50.0)));
        let whole = (px(500.0), px(500.0));
        assert_eq!(edges(Some(along(420.0, 520.0))), whole);
        assert_eq!(edges(None), whole);
    }
}
