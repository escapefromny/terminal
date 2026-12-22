//! Draws the tab bar, which is also the window's title bar.

use gpui::{
    Context, Div, ElementId, Hsla, IntoElement, MouseButton, MouseDownEvent, ParentElement, Pixels,
    Stateful, Styled, Window, div, prelude::*, px,
};

use super::{Tab, Workspace};
use crate::title_bar::{self, Ends};

const TAB_WIDTH: Pixels = px(220.0);

impl Workspace {
    pub(super) fn render_tab_bar(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ends = Ends::current(self.button_source, window, cx);
        let active = window.is_window_active();
        let idle = Hsla::from(self.palette.selection);
        let window_buttons =
            |side: &[_]| title_bar::buttons(side, active, idle, |window, _| window.remove_window());
        let tabs: Vec<_> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| self.render_tab(index, tab, cx).into_any_element())
            .collect();

        div()
            .id("tab-bar")
            .flex()
            .flex_none()
            .items_center()
            .h(title_bar::HEIGHT)
            .bg(Hsla::from(self.palette.bar))
            .text_size(px(12.0))
            // Every part of the bar moves the window, tabs included. Buttons keep their presses.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|workspace, event: &MouseDownEvent, window, _| {
                    // Otherwise the click's default handling takes focus from the terminal.
                    window.prevent_default();
                    workspace.drag.press(event.position);
                }),
            )
            .children(window_buttons(&ends.left))
            .child(grab_area("grab-start").flex_none().w(ends.reserved))
            .child(
                div()
                    .flex()
                    .h_full()
                    .min_w_0()
                    .overflow_hidden()
                    .children(tabs),
            )
            .child(
                div().flex_none().px_1().child(
                    self.bar_button("new-tab", "+")
                        .debug_selector(|| "new-tab".into())
                        .on_click(cx.listener(|workspace, _, window, cx| {
                            workspace.open_tab(window, cx);
                        })),
                ),
            )
            .child(
                grab_area("grab-end")
                    .flex_grow(1.0)
                    .flex_shrink_0()
                    .min_w(title_bar::MIN_GRAB_WIDTH),
            )
            .children(window_buttons(&ends.right))
    }

    fn render_tab(&self, index: usize, tab: &Tab, cx: &mut Context<Self>) -> impl IntoElement {
        let active = index == self.tabs.active_index();
        let (background, text) = if active {
            (self.palette.background, self.palette.ansi[14])
        } else {
            (self.palette.bar, self.palette.muted)
        };
        let group = format!("tab-{index}");

        div()
            .id(("tab", index))
            .debug_selector(|| format!("tab-{index}"))
            .group(group.clone())
            .flex()
            .w(TAB_WIDTH)
            .min_w_0()
            .h_full()
            .items_center()
            .gap_1()
            .pl_3()
            .pr_1()
            .bg(Hsla::from(background))
            .text_color(Hsla::from(text))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |workspace, _, window, cx| {
                    workspace.select_tab(index, window, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |workspace, _, window, cx| {
                    workspace.close_tab(index, window, cx);
                }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(tab.view.read(cx).title()),
            )
            .child(
                self.bar_button(("close-tab", index), "×")
                    .debug_selector(|| format!("close-tab-{index}"))
                    .when(!active, |button| {
                        button
                            .invisible()
                            .group_hover(group, |style| style.visible())
                    })
                    .on_click(cx.listener(move |workspace, _, window, cx| {
                        workspace.close_tab(index, window, cx);
                    })),
            )
    }

    fn bar_button(&self, id: impl Into<ElementId>, label: &'static str) -> Stateful<Div> {
        let hover = Hsla::from(self.palette.selection);
        div()
            .id(id)
            .flex()
            .flex_none()
            .size(px(20.0))
            .items_center()
            .justify_center()
            .rounded_sm()
            .text_color(Hsla::from(self.palette.muted))
            .hover(move |style| style.bg(hover))
            // Keep a press here from also selecting the tab underneath or dragging the window.
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .child(label)
    }
}

/// Empty bar, which behaves like the title bar it replaces.
fn grab_area(name: &'static str) -> Stateful<Div> {
    div()
        .id(name)
        .debug_selector(|| name.into())
        .h_full()
        .on_mouse_down(MouseButton::Left, |event, window, _| {
            if event.click_count == 2 {
                title_bar::double_click(window);
            }
        })
        .on_mouse_down(MouseButton::Right, |event, window, _| {
            if cfg!(not(target_os = "macos")) {
                window.show_window_menu(event.position);
            }
        })
}
