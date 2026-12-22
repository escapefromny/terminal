//! The settings button's picture.

use std::f32::consts::TAU;

use gpui::{
    Bounds, Hsla, IntoElement, PathBuilder, Pixels, Point, Styled, Window, canvas, point, px,
};

const SIZE: Pixels = px(15.0);
const TEETH: usize = 8;
const LINE: Pixels = px(1.2);

/// Out to the tips of the teeth, in to between them, and the hole, as parts of the width.
const TIP: f32 = 0.46;
const ROOT: f32 = 0.34;
const HOLE: f32 = 0.15;

pub(super) fn gear(color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| paint(bounds, color, window),
    )
    .size(SIZE)
}

fn paint(bounds: Bounds<Pixels>, color: Hsla, window: &mut Window) {
    let at = |radius: f32, turn: f32| {
        let (y, x) = (turn * TAU).sin_cos();
        let radius = bounds.size.width * radius;
        bounds.center() + point(radius * x, radius * y)
    };
    let teeth: Vec<Point<Pixels>> = (0..TEETH)
        .flat_map(|tooth| {
            // Teeth narrow a little towards their tips.
            let sides = [(ROOT, -0.29), (TIP, -0.19), (TIP, 0.19), (ROOT, 0.29)];
            sides.map(|(radius, side)| at(radius, (tooth as f32 + side) / TEETH as f32))
        })
        .collect();
    let hole: Vec<_> = (0..24).map(|step| at(HOLE, step as f32 / 24.0)).collect();
    for outline in [teeth, hole] {
        let mut path = PathBuilder::stroke(LINE);
        path.add_polygon(&outline, true);
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    }
}
