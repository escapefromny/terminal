//! The slider for how solid the background is.

use gpui::{
    App, Bounds, Context, DispatchPhase, Entity, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Styled, canvas, div, prelude::*, px,
};

use super::SettingsView;
use crate::settings::{self, MIN_OPACITY, Settings};

const TRACK: Pixels = px(180.0);
const KNOB: Pixels = px(14.0);

impl SettingsView {
    pub(super) fn slider(
        &self,
        chosen: &Settings,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let along = (chosen.opacity - MIN_OPACITY) / (1.0 - MIN_OPACITY);
        let filled = (TRACK - KNOB) * along + KNOB / 2.0;
        let bounds = self.slider.clone();
        let bar = |width| {
            let bar = div().absolute().left_0().top(px(8.0)).h(px(4.0));
            bar.w(width).rounded_full()
        };
        let track = div()
            .id("opacity")
            .debug_selector(|| "opacity".into())
            .relative()
            .w(TRACK)
            .h(px(20.0))
            .cursor_pointer()
            .child(
                canvas(move |area, _, _| bounds.set(area), |_, (), _, _| {})
                    .absolute()
                    .size_full(),
            )
            .child(bar(TRACK).bg(self.color(self.palette.selection)))
            .child(bar(filled).bg(self.color(self.palette.ansi[4])))
            .child(
                div()
                    .absolute()
                    .left(filled - KNOB / 2.0)
                    .top(px(3.0))
                    .size(KNOB)
                    .rounded_full()
                    .bg(self.color(self.palette.ansi[15])),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, event: &MouseDownEvent, _, cx| {
                    view.sliding = true;
                    view.slide_to(event.position.x, cx);
                }),
            );
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(track)
            .child(
                div()
                    .w(px(40.0))
                    .text_right()
                    .child(format!("{}%", (chosen.opacity * 100.0).round())),
            )
            .children(self.sliding.then(|| listener(cx.entity())))
    }

    fn slide_to(&mut self, x: Pixels, cx: &mut Context<Self>) {
        let opacity = opacity_at(x, self.slider.get());
        settings::change(cx, |settings| settings.opacity = opacity);
        cx.notify();
    }

    fn slide(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if event.pressed_button == Some(MouseButton::Left) {
            self.slide_to(event.position.x, cx);
        } else {
            // The release happened where we couldn't see it.
            self.stop_sliding(cx);
        }
    }

    fn stop_sliding(&mut self, cx: &mut Context<Self>) {
        self.sliding = false;
        settings::save(cx);
        cx.notify();
    }
}

/// In whole percents, with the knob's middle under the mouse.
fn opacity_at(x: Pixels, track: Bounds<Pixels>) -> f32 {
    let along = (x - track.left() - KNOB / 2.0) / (track.size.width - KNOB);
    let opacity = MIN_OPACITY + along.clamp(0.0, 1.0) * (1.0 - MIN_OPACITY);
    (opacity * 100.0).round() / 100.0
}

/// Follows the mouse wherever it goes while the knob is held.
fn listener(view: Entity<SettingsView>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, (), window, _| {
            window.on_mouse_event({
                let view = view.clone();
                move |event: &MouseMoveEvent, phase, _, cx: &mut App| {
                    if phase == DispatchPhase::Capture {
                        view.update(cx, |view, cx| view.slide(event, cx));
                    }
                }
            });
            window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    view.update(cx, |view, cx| view.stop_sliding(cx));
                }
            });
        },
    )
    .absolute()
    .size_0()
}

#[cfg(test)]
mod tests {
    use gpui::{point, size};

    use super::*;

    #[test]
    fn the_slider_runs_from_the_least_to_solid() {
        let track = Bounds::new(point(px(100.0), px(0.0)), size(px(180.0), px(20.0)));
        let at = |x: f32| opacity_at(px(x), track);
        assert_eq!((at(0.0), at(107.0)), (MIN_OPACITY, MIN_OPACITY));
        assert_eq!((at(273.0), at(900.0)), (1.0, 1.0));
        assert_eq!(at(190.0), 0.65);
        assert_eq!(at(190.7), 0.65, "whole percents");
    }
}
