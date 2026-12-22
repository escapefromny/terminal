//! Windows that draw their own frame.

use super::*;
use gpui::{Decorations, Tiling};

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
