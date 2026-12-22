//! Applies tab bar drags and scrolling to the workspace.

use std::time::Instant;

use gpui::{
    App, Context, DispatchPhase, Entity, IntoElement, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    Styled, Window, canvas, point, px,
};

use super::Workspace;
use crate::tab_drag::{Gesture, Grip, Slide};
use crate::tab_strip::TabStrip;

impl Workspace {
    pub(super) fn strip(&self) -> TabStrip {
        TabStrip::new(
            self.strip_bounds.get(),
            self.strip_scroll.offset().x,
            self.tabs.len(),
        )
    }

    pub(super) fn scroll_strip(&self, scroll: Pixels) {
        self.strip_scroll.set_offset(point(scroll, px(0.0)));
    }

    pub(super) fn show_active_tab(&self) {
        self.scroll_strip(self.strip().scroll_to_show(self.tabs.active_index()));
    }

    /// Scrolls while a tab is held at an end of the strip, taking the tab along.
    pub(super) fn scroll_for_drag(&mut self, window: &Window) {
        let now = Instant::now();
        let elapsed = self
            .drag_scrolled
            .map_or(0.0, |last| now.duration_since(last).as_secs_f32().min(0.05));
        let scroll = self
            .drag
            .reordering_at()
            .and_then(|x| self.strip().scroll_while_dragging(x, elapsed));
        self.drag_scrolled = scroll.map(|_| now);
        if let Some(scroll) = scroll {
            self.scroll_strip(scroll);
            self.reorder();
            window.request_animation_frame();
        }
    }

    pub(super) fn press_tab(&mut self, index: usize, position: Point<Pixels>) {
        let strip = self.strip();
        let grip = self.tabs.iter().nth(index).map(|tab| Grip {
            tab: tab.view.entity_id(),
            offset: strip.position(position.x) - strip.slot_left(index),
        });
        self.drag.press(position, grip);
    }

    /// Returns whether the movement belonged to a drag in the bar.
    fn drag_moved(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if event.pressed_button.is_none() {
            // The release happened where we couldn't see it.
            self.end_drag(cx);
            return false;
        }
        let gesture = self
            .drag
            .moved(event.position, event.pressed_button, self.tabs.len());
        match gesture {
            Some(Gesture::MoveWindow) => window.start_window_move(),
            Some(Gesture::Reorder) => {
                self.reorder();
                cx.notify();
            }
            None => return false,
        }
        true
    }

    /// Moves the dragged tab to the slot it is over, sliding the tabs it passes out of its way.
    fn reorder(&mut self) {
        let strip = self.strip();
        let Some((id, left)) = self.drag.floating(strip) else {
            return;
        };
        let Some(from) = self.tabs.position(|tab| tab.view.entity_id() == id) else {
            // Its shell exited mid-drag.
            self.drag.end();
            return;
        };
        let to = strip.slot_at(left);
        if from == to {
            return;
        }
        self.tabs.reorder(from, to);

        let now = Instant::now();
        let (passed, shift) = if from < to {
            (from..to, strip.tab_width)
        } else {
            (to + 1..from + 1, -strip.tab_width)
        };
        for tab in self.tabs.iter_mut().skip(passed.start).take(passed.len()) {
            let already = tab.slide.and_then(|slide| slide.offset(now));
            tab.slide = Some(Slide::new(already.unwrap_or_default() + shift, now));
        }
    }

    fn end_drag(&mut self, cx: &mut Context<Self>) {
        let strip = self.strip();
        if let Some((id, left)) = self.drag.floating(strip)
            && let Some(index) = self.tabs.position(|tab| tab.view.entity_id() == id)
            && let Some(tab) = self.tabs.iter_mut().nth(index)
        {
            tab.slide = Some(Slide::new(left - strip.slot_left(index), Instant::now()));
            // It may have been dropped while the strip was still scrolling.
            self.show_active_tab();
            cx.notify();
        }
        self.drag.end();
    }
}

/// Watches the pointer for the whole window and beyond it, because a drag that starts in the bar
/// rarely stays there. Runs ahead of the terminal so it never mistakes a tab drag for its own.
pub(super) fn listener(workspace: Entity<Workspace>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, _, window, _| {
            window.on_mouse_event({
                let workspace = workspace.clone();
                move |event: &MouseMoveEvent, phase, window: &mut Window, cx: &mut App| {
                    if phase == DispatchPhase::Capture
                        && workspace
                            .update(cx, |workspace, cx| workspace.drag_moved(event, window, cx))
                    {
                        cx.stop_propagation();
                    }
                }
            });
            window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    workspace.update(cx, |workspace, cx| workspace.end_drag(cx));
                }
            });
        },
    )
    .absolute()
    .size_0()
}
