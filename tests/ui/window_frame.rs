//! Windows that draw their own frame.

use super::*;
use gpui::{Decorations, Tiling};
use terminal::workspace::{SplitDown, SplitRight};

fn tile(tiling: Tiling, cx: &mut VisualTestContext) {
    let handle = cx.window_handle();
    cx.simulate_window_decorations_change(handle, Decorations::Client { tiling });
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

#[gpui::test]
fn drawn_buttons_sit_in_the_bar_and_close_the_window(cx: &mut TestAppContext) {
    let (_, cx) = open_with("sleep 60", ButtonSource::Drawn, cx);
    // A desktop that draws its own title bar gets no second set of buttons.
    assert!(cx.debug_bounds("window-close").is_none());

    let handle = cx.window_handle();
    let tiling = gpui::Tiling::default();
    cx.simulate_window_decorations_change(handle, gpui::Decorations::Client { tiling });
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let grab = cx.debug_bounds("grab-end").unwrap();
    let close = cx.debug_bounds("window-close").unwrap();
    let minimize = cx.debug_bounds("window-minimize").unwrap();
    assert!(grab.right() <= minimize.left() && minimize.right() <= close.left());

    cx.simulate_click(close.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(cx.cx.windows().is_empty());
}

#[gpui::test]
fn the_frame_goes_around_everything(cx: &mut TestAppContext) {
    let (workspace, cx) = open_with("sleep 60", ButtonSource::Drawn, cx);
    cx.simulate_resize(gpui::size(px(1000.0), px(700.0)));
    let columns = |cx: &mut VisualTestContext| {
        active(&workspace, cx).read_with(cx, |view, _| view.session().size().columns)
    };
    cx.run_until_parked();
    let unframed = columns(cx);

    tile(Tiling::default(), cx);
    let window = cx.debug_bounds("window").unwrap();
    assert_eq!(window.origin, point(px(40.0), px(40.0)));
    assert_eq!(window.size, gpui::size(px(920.0), px(620.0)));
    let framed = columns(cx);
    assert!(framed < unframed);
    // A new tab starts at the size it is drawn at, not the size of the surface.
    cx.dispatch_action(NewTab);
    assert_eq!(columns(cx), framed);

    // The grips are just outside, and the first tab keeps clear of the corner.
    let grip = cx.debug_bounds("grip-right").unwrap();
    assert_eq!((grip.left(), grip.size.width), (window.right(), px(10.0)));
    let corner = cx.debug_bounds("grip-bottom-right").unwrap();
    assert!(corner.contains(&window.bottom_right()));
    assert!(cx.debug_bounds("tab-0").unwrap().left() >= window.left() + px(12.0));

    tile(Tiling::tiled(), cx);
    assert!(cx.debug_bounds("grip-right").is_none());
    assert_eq!(columns(cx), unframed);
}

#[gpui::test]
fn panes_reach_the_edges_of_the_window_at_any_scale(cx: &mut TestAppContext) {
    let (_, cx) = open_with("sleep 60", ButtonSource::Drawn, cx);
    cx.dispatch_action(SplitRight);
    cx.dispatch_action(SplitDown);
    for scale in [1.0, 1.25, 1.333_333_4, 1.5, 1.666_666_6, 1.75, 2.0] {
        for width in [1040.0, 1041.0, 1043.0] {
            cx.simulate_resize(gpui::size(px(width), px(width - 339.0)));
            cx.simulate_scale_factor_change(scale);
            tile(Tiling::default(), cx);
            // In pixels of the screen.
            let mut edges = |name: &'static str| {
                let bounds = cx.debug_bounds(name).unwrap();
                let whole = |at: Pixels| f32::from(at * scale).round() as i32;
                let (from, to) = (bounds.origin.map(whole), bounds.bottom_right().map(whole));
                (from.x, from.y, to.x, to.y)
            };
            let at = format!("{width} at {scale}");
            let window = edges("window");
            let (first, second, third) = (edges("pane-0"), edges("pane-1"), edges("pane-2"));
            assert_eq!((first.0, first.3), (window.0, window.3), "{at}");
            assert_eq!((second.2, third.2), (window.2, window.2), "{at}");
            assert_eq!(third.3, window.3, "{at}");
        }
    }
}
