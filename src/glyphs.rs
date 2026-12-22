//! Prompt symbols drawn as shapes.
//!
//! Powerline-style prompts (oh-my-zsh's agnoster, for one) use private-use characters that stock
//! fonts lack. Drawing them also makes separators meet the cells beside them exactly.

use gpui::{Bounds, Hsla, PathBuilder, Pixels, Point, Window, point, px};

/// Draws `character` into its cell if it is one of ours, returning whether it was.
pub fn paint(character: char, cell: Bounds<Pixels>, color: Hsla, window: &mut Window) -> bool {
    let at = |x: f32, y: f32| {
        point(
            cell.left() + cell.size.width * x,
            cell.top() + cell.size.height * y,
        )
    };
    match character {
        '\u{e0a0}' => branch(at, color, window),
        '\u{e0b0}' => triangle([at(0.0, 0.0), at(1.0, 0.5), at(0.0, 1.0)], color, window),
        '\u{e0b1}' => line(&[at(0.0, 0.0), at(1.0, 0.5), at(0.0, 1.0)], color, window),
        '\u{e0b2}' => triangle([at(1.0, 0.0), at(0.0, 0.5), at(1.0, 1.0)], color, window),
        '\u{e0b3}' => line(&[at(1.0, 0.0), at(0.0, 0.5), at(1.0, 1.0)], color, window),
        _ => return false,
    }
    true
}

/// The version-control symbol: a trunk with a second line joining it.
fn branch(at: impl Fn(f32, f32) -> Point<Pixels>, color: Hsla, window: &mut Window) {
    line(&[at(0.25, 0.2), at(0.25, 0.82)], color, window);
    line(
        &[at(0.8, 0.2), at(0.8, 0.42), at(0.25, 0.64)],
        color,
        window,
    );
}

fn triangle(corners: [Point<Pixels>; 3], color: Hsla, window: &mut Window) {
    let mut path = PathBuilder::fill();
    path.add_polygon(&corners, true);
    finish(path, color, window);
}

fn line(points: &[Point<Pixels>], color: Hsla, window: &mut Window) {
    let mut path = PathBuilder::stroke(px(1.2));
    path.add_polygon(points, false);
    finish(path, color, window);
}

fn finish(path: PathBuilder, color: Hsla, window: &mut Window) {
    match path.build() {
        Ok(path) => window.paint_path(path, color),
        Err(err) => log::warn!("could not draw a prompt symbol: {err}"),
    }
}
