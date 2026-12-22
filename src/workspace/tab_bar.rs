//! Draws the tab bar, which is also the window's title bar.

use std::time::Instant;

use gpui::{
    AnyElement, Context, Div, ElementId, Hsla, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Pixels, Stateful, Styled, Window, div, prelude::*, px,
};

use super::{Tab, Workspace, dragging};
use crate::tab_drag::TabStrip;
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
        let tabs = self.render_tabs(window, cx);
        let (strip, count) = (self.strip.clone(), self.tabs.len());

        div()
            .id("tab-bar")
            .flex()
            .flex_none()
            .items_center()
            .h(title_bar::HEIGHT)
            .bg(Hsla::from(self.palette.bar))
            .text_size(px(12.0))
            .child(dragging::listener(cx.entity()))
            // Tabs and buttons handle their own presses; the rest of the bar moves the window.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|workspace, event: &MouseDownEvent, window, _| {
                    // Otherwise the click's default handling takes focus from the terminal.
                    window.prevent_default();
                    workspace.drag.press(event.position, None);
                }),
            )
            .children(window_buttons(&ends.left))
            .child(grab_area("grab-start").flex_none().w(ends.reserved))
            .child(
                div()
                    .flex()
                    .h_full()
                    .min_w_0()
                    .on_children_prepainted(move |bounds, _, _| {
                        if let Some(bounds) = bounds.first() {
                            strip.set(TabStrip::new(*bounds, count));
                        }
                    })
                    .child(
                        div()
                            .relative()
                            .flex()
                            .h_full()
                            .min_w_0()
                            .overflow_hidden()
                            .children(tabs),
                    ),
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

    /// Tabs in their slots, except that one being dragged leaves a gap and is drawn last, over
    /// the others.
    fn render_tabs(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let strip = self.strip.get();
        let now = Instant::now();
        let floating = self.drag.floating(strip);
        let mut on_top = None;
        let mut sliding = false;
        let mut tabs = Vec::with_capacity(self.tabs.len() + 1);

        for (index, tab) in self.tabs.iter().enumerate() {
            let element = self.render_tab(index, tab, cx);
            if let Some((_, left)) = floating.filter(|(id, _)| *id == tab.view.entity_id()) {
                tabs.push(div().w(TAB_WIDTH).min_w_0().h_full().into_any_element());
                on_top = Some(element.absolute().left(left).w(strip.tab_width));
                continue;
            }
            let offset = tab.slide.and_then(|slide| slide.offset(now));
            sliding |= offset.is_some();
            let element = element.relative().left(offset.unwrap_or_default());
            tabs.push(element.into_any_element());
        }
        tabs.extend(on_top.map(IntoElement::into_any_element));

        if sliding {
            window.request_animation_frame();
        }
        tabs
    }

    fn render_tab(&self, index: usize, tab: &Tab, cx: &mut Context<Self>) -> Stateful<Div> {
        let active = index == self.tabs.active_index();
        let (background, text) = if active {
            (self.palette.background, self.palette.ansi[14])
        } else {
            (self.palette.bar, self.palette.muted)
        };
        // Follows the tab when it moves, so it keeps its hover state.
        let id = tab.view.entity_id();
        let group = format!("tab-{id}");

        div()
            .id(("tab", id))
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
                cx.listener(move |workspace, event: &MouseDownEvent, window, cx| {
                    // Otherwise the click's default handling takes focus from the terminal.
                    window.prevent_default();
                    cx.stop_propagation();
                    workspace.select_tab(index, window, cx);
                    workspace.press_tab(index, event.position);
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
                self.bar_button(("close-tab", id), "×")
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
