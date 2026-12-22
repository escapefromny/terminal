//! The lines between panes, and dragging them.

use gpui::{
    Bounds, Context, CursorStyle, DispatchPhase, Entity, Hsla, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Styled, Window, canvas,
    point, prelude::*, px,
};

use super::Workspace;
use super::panes::place;
use super::tab::Tab;
use crate::panes::{Axis, Divider};
use crate::title_bar;
use crate::window_frame::WindowFrame;

/// How close to a divider the mouse can take hold of it.
const REACH: Pixels = px(3.0);

impl Workspace {
    pub(super) fn render_divider(
        &self,
        index: usize,
        divider: Divider,
        hoverable: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let hover = Hsla::from(self.palette.ansi[4]);
        let (line, cursor) = (
            divider.line,
            match divider.axis {
                Axis::Across => CursorStyle::ResizeColumn,
                Axis::Down => CursorStyle::ResizeRow,
            },
        );
        // The line itself, inside a wider strip that can be taken hold of.
        let strip = match divider.axis {
            Axis::Across => line.extend(gpui::Edges {
                left: REACH,
                right: REACH,
                ..gpui::Edges::default()
            }),
            Axis::Down => line.extend(gpui::Edges {
                top: REACH,
                bottom: REACH,
                ..gpui::Edges::default()
            }),
        };
        let group = format!("divider-{index}");
        let inner = Bounds::new(line.origin - strip.origin, line.size);
        place(strip)
            .id(("divider", index))
            .debug_selector(|| format!("divider-{index}"))
            .group(group.clone())
            .cursor(cursor)
            .occlude()
            .child(
                place(inner)
                    .bg(Hsla::from(self.palette.selection))
                    .when(hoverable, |line| {
                        line.group_hover(group, move |style| style.bg(hover))
                    }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |workspace, event: &MouseDownEvent, window, cx| {
                    // Otherwise the click's default handling takes focus from the terminal.
                    window.prevent_default();
                    cx.stop_propagation();
                    if event.click_count == 2 {
                        if let Some(terminals) = workspace.active_terminals_mut() {
                            terminals.panes.even_out(&divider);
                        }
                    } else {
                        workspace.divider = Some(divider.clone());
                    }
                    cx.notify();
                }),
            )
    }

    fn drag_divider(&mut self, event: &MouseMoveEvent, window: &Window, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            // The release happened where we couldn't see it.
            self.divider = None;
        }
        let margins = WindowFrame::of(window).margins();
        let origin = point(margins.left, margins.top + title_bar::HEIGHT);
        let terminals = self.tabs.active_mut().and_then(Tab::terminals_mut);
        if let (Some(divider), Some(terminals)) = (&self.divider, terminals) {
            terminals.panes.drag(divider, event.position - origin);
        }
        cx.notify();
    }
}

/// Follows the mouse wherever it goes while a divider is held, ahead of the terminals.
pub(super) fn divider_listener(workspace: Entity<Workspace>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, (), window, _| {
            window.on_mouse_event({
                let workspace = workspace.clone();
                move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture {
                        workspace.update(cx, |it, cx| it.drag_divider(event, window, cx));
                        cx.stop_propagation();
                    }
                }
            });
            window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    workspace.update(cx, |workspace, cx| {
                        workspace.divider = None;
                        cx.notify();
                    });
                }
            });
        },
    )
    .absolute()
    .size_0()
}
