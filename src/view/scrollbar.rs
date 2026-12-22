//! The scrollbar, and the button that goes back to the bottom.

use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Context, DispatchPhase, Entity, Hsla, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, PathBuilder, Pixels, Styled, Task, Window, canvas,
    div, point, prelude::*, px,
};

use super::tip::{shortcut, tip};
use super::{ScrollToBottom, TerminalView};
use crate::screen::dock::Extent;
use crate::session::SessionScreen;

/// How long it stays after scrolling.
const LINGER: Duration = Duration::from_millis(1200);
/// How close to the edge the mouse brings it out.
const NEAR: Pixels = px(18.0);
/// The part that takes the mouse, and the part that shows.
const TRACK: Pixels = px(12.0);
const THUMB: Pixels = px(6.0);
const SHORTEST: f32 = 28.0;

const BUTTON: f32 = 30.0;

#[derive(Default)]
pub(super) struct Scrollbar {
    /// When the view last scrolled.
    scrolled: Option<Instant>,
    /// Hides it again.
    hide: Option<Task<()>>,
    /// Whether the mouse was last close enough to bring it out.
    near: bool,
    /// Where on the thumb it is held.
    held: Option<f32>,
}

/// Where the thumb goes in the track, both from the top of the view.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Thumb {
    top: f32,
    length: f32,
}

impl Thumb {
    fn new(extent: Extent) -> Self {
        let length = extent.room * extent.room / (extent.most + extent.room);
        let length = length.max(SHORTEST).min(extent.room);
        Self {
            top: (extent.room - length) * (extent.above / extent.most).min(1.0),
            length,
        }
    }

    /// How much is above the view with the top of the thumb here.
    fn distance(self, extent: Extent, top: f32) -> f32 {
        let travel = extent.room - self.length;
        if travel <= 0.0 {
            return 0.0;
        }
        extent.most * (top / travel).clamp(0.0, 1.0)
    }
}

impl TerminalView {
    /// Brings the scrollbar out for a while.
    pub(super) fn show_scrollbar(&mut self, cx: &mut Context<Self>) {
        self.scrollbar.scrolled = Some(cx.background_executor().now());
        let timer = cx.background_executor().timer(LINGER);
        self.scrollbar.hide = Some(cx.spawn(async move |view, cx| {
            timer.await;
            // Fails only if the terminal has closed in the meantime.
            let _ = view.update(cx, |view, cx| {
                view.scrollbar.scrolled = None;
                cx.notify();
            });
        }));
    }

    /// Notices the mouse coming near the scrollbar or leaving it.
    pub(super) fn approach_scrollbar(&mut self, cx: &mut Context<Self>) {
        let edge = self.layout.map(|layout| layout.bounds.right() - NEAR);
        let mouse = self.mouse.map(|mouse| mouse.x);
        let near = mouse.zip(edge).is_some_and(|(mouse, edge)| mouse >= edge);
        if self.scrollbar.near != near {
            self.scrollbar.near = near;
            cx.notify();
        }
    }

    pub(super) fn render_scrollbar(
        &self,
        extent: Option<Extent>,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let extent = extent?;
        let bar = &self.scrollbar;
        if bar.scrolled.is_none() && !bar.near && bar.held.is_none() {
            return None;
        }
        let thumb = Thumb::new(extent);
        let strong = bar.near || bar.held.is_some();
        let color = Hsla::from(self.palette.text).opacity(if strong { 0.55 } else { 0.35 });
        Some(
            div()
                .debug_selector(|| "scrollbar".into())
                .absolute()
                .top_0()
                .right_0()
                .w(TRACK)
                .h(px(extent.room))
                .occlude()
                .cursor_default()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|view, event: &MouseDownEvent, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                        view.grab_scrollbar(event.position.y, cx);
                    }),
                )
                .child(
                    div()
                        .debug_selector(|| "scrollbar-thumb".into())
                        .absolute()
                        .top(px(thumb.top))
                        .right(px(3.0))
                        .w(THUMB)
                        .h(px(thumb.length))
                        .rounded_full()
                        .bg(color),
                )
                .children(bar.held.map(|_| listener(cx.entity()))),
        )
    }

    fn grab_scrollbar(&mut self, y: Pixels, cx: &mut Context<Self>) {
        let extent = self.session.screen.lock().extent();
        let (Some(extent), Some(layout)) = (extent, self.layout) else {
            return;
        };
        let thumb = Thumb::new(extent);
        let along = f32::from(y - layout.bounds.top()) - thumb.top;
        // Anywhere else on the track brings the thumb there first.
        let on_thumb = (0.0..=thumb.length).contains(&along);
        self.scrollbar.held = Some(if on_thumb { along } else { thumb.length / 2.0 });
        self.drag_scrollbar(y, cx);
    }

    fn drag_scrollbar(&mut self, y: Pixels, cx: &mut Context<Self>) {
        let (Some(held), Some(layout)) = (self.scrollbar.held, self.layout) else {
            return;
        };
        let mut screen = self.session.screen.lock();
        if let Some(extent) = screen.extent() {
            let top = f32::from(y - layout.bounds.top()) - held;
            let distance = Thumb::new(extent).distance(extent, top);
            screen.scroll_to_distance(distance);
        }
        drop(screen);
        cx.notify();
    }

    fn release_scrollbar(&mut self, cx: &mut Context<Self>) {
        self.scrollbar.held = None;
        self.show_scrollbar(cx);
        cx.notify();
    }

    /// Goes back to the newest output, for when that is out of view.
    pub(super) fn jump_button(
        &self,
        room: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let keys = shortcut(&ScrollToBottom, &self.focus_handle, window);
        let text = keys.map_or("Jump to the bottom".into(), |keys| {
            format!("Jump to the bottom  {keys}")
        });
        let color = self.color(self.palette.subtle);
        let (panel, over) = (
            self.color(self.palette.panel),
            self.color(self.palette.selection),
        );
        div()
            .id("jump")
            .debug_selector(|| "jump".into())
            .absolute()
            .top(px(room - BUTTON - 10.0))
            .right(px(20.0))
            .size(px(BUTTON))
            .rounded_md()
            .border_1()
            .border_color(self.color(self.palette.outline))
            .bg(panel)
            .hover(move |style| style.bg(over))
            .shadow_md()
            .occlude()
            .cursor_pointer()
            .tooltip(tip(text, &self.palette))
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(cx.listener(|view, _, _, cx| {
                view.with_screen(SessionScreen::scroll_to_bottom, cx);
            }))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, (), window, _| arrow(bounds, color, window),
                )
                .size_full(),
            )
    }
}

/// An arrow down to a line.
fn arrow(bounds: Bounds<Pixels>, color: Hsla, window: &mut Window) {
    let at = |x: f32, y: f32| bounds.center() + point(px(x), px(y));
    for stroke in [
        [at(0.0, -7.0), at(0.0, 3.0), at(0.0, 3.0)],
        [at(-3.5, -0.5), at(0.0, 3.0), at(3.5, -0.5)],
        [at(-6.0, 7.0), at(0.0, 7.0), at(6.0, 7.0)],
    ] {
        let mut path = PathBuilder::stroke(px(1.5));
        path.add_polygon(&stroke, false);
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    }
}

/// Follows the mouse wherever it goes while the thumb is held.
fn listener(view: Entity<TerminalView>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, (), window, _| {
            window.on_mouse_event({
                let view = view.clone();
                move |event: &MouseMoveEvent, phase, _, cx: &mut App| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    view.update(cx, |view, cx| {
                        if event.pressed_button == Some(MouseButton::Left) {
                            view.drag_scrollbar(event.position.y, cx);
                        } else {
                            // The release happened where we couldn't see it.
                            view.release_scrollbar(cx);
                        }
                    });
                    cx.stop_propagation();
                }
            });
            window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    view.update(cx, |view, cx| view.release_scrollbar(cx));
                }
            });
        },
    )
    .absolute()
    .size_0()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn extent(above: f32) -> Extent {
        Extent {
            above,
            most: 900.0,
            room: 300.0,
        }
    }

    #[test]
    fn the_thumb_is_as_long_as_what_shows() {
        let thumb = Thumb::new(extent(0.0));
        assert_eq!((thumb.top, thumb.length), (0.0, 75.0));
        let lowest = Thumb::new(extent(900.0));
        assert_eq!(lowest.top + lowest.length, 300.0);
        let long = Extent {
            most: 1_000_000.0,
            ..extent(0.0)
        };
        assert_eq!(Thumb::new(long).length, SHORTEST);
    }

    #[test]
    fn dragging_undoes_where_the_thumb_goes() {
        for above in [0.0, 123.0, 900.0] {
            let extent = extent(above);
            let thumb = Thumb::new(extent);
            assert!((thumb.distance(extent, thumb.top) - above).abs() < 0.01);
        }
        let extent = extent(0.0);
        assert_eq!(Thumb::new(extent).distance(extent, -50.0), 0.0);
        assert_eq!(Thumb::new(extent).distance(extent, 5000.0), 900.0);
    }

    #[test]
    fn a_view_with_no_room_has_a_thumb_that_goes_nowhere() {
        let extent = Extent {
            room: 10.0,
            ..extent(900.0)
        };
        let thumb = Thumb::new(extent);
        assert_eq!((thumb.top, thumb.length), (0.0, 10.0));
        assert_eq!(thumb.distance(extent, 5.0), 0.0);
    }
}
