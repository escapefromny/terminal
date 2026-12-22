//! More tabs than fit.

use super::*;

/// Opens tabs until there are `count`, in a window with room for about five.
fn crowd(count: usize, cx: &mut VisualTestContext) {
    cx.simulate_resize(gpui::size(px(800.0), px(400.0)));
    while cx
        .debug_bounds(format!("tab-{}", count - 1).leak())
        .is_none()
    {
        cx.dispatch_action(NewTab);
    }
}

#[track_caller]
fn assert_in_view(tab: &'static str, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    let strip = cx.debug_bounds("tab-strip").unwrap();
    let tab = cx.debug_bounds(tab).unwrap();
    assert!(
        tab.left() >= strip.left() && tab.right() <= strip.right(),
        "{tab:?} is outside {strip:?}"
    );
}

#[gpui::test]
fn crowded_tabs_stay_readable_and_the_active_one_in_view(cx: &mut TestAppContext) {
    let (_, cx) = open("sleep 60", cx);
    crowd(24, cx);
    assert_in_view("tab-23", cx);
    for tab in ["tab-0", "tab-12", "tab-23"] {
        assert_eq!(cx.debug_bounds(tab).unwrap().size.width, px(120.0));
    }
    let grab = cx.debug_bounds("grab-end").unwrap();
    assert!(grab.size.width >= MIN_GRAB_WIDTH && grab.right() <= px(800.0));

    cx.dispatch_action(SelectTab(0));
    assert_in_view("tab-0", cx);
    cx.dispatch_action(PreviousTab);
    assert_in_view("tab-23", cx);
    cx.simulate_resize(gpui::size(px(500.0), px(400.0)));
    assert_in_view("tab-23", cx);
    cx.dispatch_action(CloseTab);
    assert_in_view("tab-22", cx);
}

#[gpui::test]
fn the_wheel_scrolls_crowded_tabs(cx: &mut TestAppContext) {
    let (workspace, cx) = open("sleep 60", cx);
    crowd(24, cx);
    let position = cx.debug_bounds("tab-strip").unwrap().center();
    cx.simulate_event(gpui::ScrollEvent {
        position,
        delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(9000.0))),
        ..Default::default()
    });
    assert_in_view("tab-0", cx);
    // Looking around doesn't change tabs, and a scrolled tab is where it looks like it is.
    assert_eq!(state(&workspace, cx), (24, 23));
    let second = center("tab-1", cx);
    cx.simulate_click(second, Modifiers::default());
    assert_eq!(state(&workspace, cx), (24, 1));
}

#[gpui::test]
fn a_tab_can_be_dragged_past_what_is_visible(cx: &mut TestAppContext) {
    let (workspace, cx) = open("sleep 60", cx);
    crowd(12, cx);
    cx.dispatch_action(SelectTab(0));
    cx.run_until_parked();
    let first = active(&workspace, cx);
    let end = drag_tab("tab-0", px(700.0), cx);
    wait("the strip to scroll to its end", cx, |cx| {
        cx.update(|window, _| window.refresh());
        state(&workspace, cx).1 == 11
    });
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    assert_eq!(active(&workspace, cx), first);
    std::thread::sleep(Duration::from_millis(200));
    cx.update(|window, _| window.refresh());
    assert_in_view("tab-11", cx);
}

#[gpui::test]
fn arrows_page_through_hidden_tabs(cx: &mut TestAppContext) {
    let (workspace, cx) = open("sleep 60", cx);
    assert!(cx.debug_bounds("more-left").is_none() && cx.debug_bounds("more-right").is_none());

    crowd(12, cx);
    cx.run_until_parked();
    assert!(cx.debug_bounds("more-left").is_some() && cx.debug_bounds("more-right").is_none());

    let before = cx.debug_bounds("tab-11").unwrap().left();
    let arrow = center("more-left", cx);
    cx.simulate_click(arrow, Modifiers::default());
    cx.run_until_parked();
    assert!(cx.debug_bounds("tab-11").unwrap().left() > before);
    assert!(cx.debug_bounds("more-right").is_some());
    // The tab beneath the arrow was not clicked.
    assert_eq!(state(&workspace, cx), (12, 11));

    // A tab that gets shown is clear of both arrows.
    cx.dispatch_action(SelectTab(4));
    cx.run_until_parked();
    let tab = cx.debug_bounds("tab-4").unwrap();
    assert!(tab.left() >= cx.debug_bounds("more-left").unwrap().right());
    assert!(tab.right() <= cx.debug_bounds("more-right").unwrap().left());
}
