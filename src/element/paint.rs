//! Paints the pieces of a terminal.

use alacritty_terminal::vte::ansi::CursorShape;
use gpui::{
    App, BorderStyle, Bounds, Corners, Hsla, Pixels, Point, ShapedLine, TextAlign, Window, fill,
    outline, point, px, size,
};

use super::GridLayout;
use crate::frame::{BlockFrame, Cursor};
use crate::palette::Palette;

/// Everything about a block except its text: selection, failure and the line above it.
pub(super) fn surroundings(
    block: &BlockFrame,
    layout: GridLayout,
    corners: Corners<Pixels>,
    palette: &Palette,
    window: &mut Window,
) {
    let view = layout.bounds;
    let area = Bounds::new(
        point(view.left(), view.top() + px(block.top)),
        size(view.size.width, px(block.height)),
    );
    let accent = Hsla::from(palette.selection);
    if block.selected {
        // At the bottom of the view, follow the window's corners instead of poking out of them.
        let reaches_bottom = area.bottom() >= view.bottom();
        let (area, corners) = if reaches_bottom {
            (
                Bounds::from_corners(area.origin, view.bottom_right()),
                corners,
            )
        } else {
            (area, Corners::default())
        };
        let border = Hsla::from(palette.ansi[4]);
        window.paint_quad(fill(area, accent.opacity(0.35)).corner_radii(corners));
        window.paint_quad(outline(area, border, BorderStyle::default()).corner_radii(corners));
    } else if block.divided {
        let line = Bounds::new(area.origin, size(area.size.width, px(1.0)));
        window.paint_quad(fill(line, accent));
    }
    if block.failed {
        let bottom = area.bottom().min(view.bottom() - corners.bottom_left);
        let stripe = Bounds::new(area.origin, size(px(3.0), bottom - area.top()));
        window.paint_quad(fill(stripe, Hsla::from(palette.ansi[1])));
    }
}

pub(super) fn line(
    line: &ShapedLine,
    origin: Point<Pixels>,
    height: Pixels,
    window: &mut Window,
    cx: &mut App,
) {
    if let Err(err) = line.paint(origin, height, TextAlign::Left, None, window, cx) {
        log::warn!("could not paint text: {err}");
    }
}

pub(super) fn cursor(cursor: Cursor, cells: Bounds<Pixels>, window: &mut Window) {
    let color = Hsla::from(cursor.color);
    let thickness = px(2.0);
    match cursor.shape {
        CursorShape::Block => window.paint_quad(fill(cells, color)),
        CursorShape::HollowBlock => {
            window.paint_quad(outline(cells, color, BorderStyle::default()));
        }
        CursorShape::Beam => {
            let bar = Bounds::new(cells.origin, size(thickness, cells.size.height));
            window.paint_quad(fill(bar, color));
        }
        CursorShape::Underline => {
            let origin = point(cells.left(), cells.bottom() - thickness);
            let bar = Bounds::new(origin, size(cells.size.width, thickness));
            window.paint_quad(fill(bar, color));
        }
        CursorShape::Hidden => {}
    }
}
