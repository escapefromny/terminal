//! Draws the tab bar, which is also the window's title bar.

use std::time::Instant;

use gpui::{
    AnyElement, Context, Div, ElementId, Hsla, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Stateful, Styled, Window, div, linear_color_stop, linear_gradient, prelude::*,
    px,
};

use super::closing::Target;
use super::{Tab, Workspace, dragging};
use crate::tab_strip::{ARROW_WIDTH, End, MAX_TAB_WIDTH, MIN_TAB_WIDTH};
use crate::tab_title;
use crate::title_bar::{self, Ends};
use crate::window_frame::WindowFrame;

impl Workspace {
    pub(super) fn render_tab_bar(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ends = Ends::current(self.button_source, window, cx);
        let corners = WindowFrame::of(window).corners();
        let active = window.is_window_active();
        let hoverable = title_bar::mouse_is_inside(window);
        let idle = Hsla::from(self.palette.selection);
        let this = cx.entity();
        let window_buttons = |side: &[_]| {
            let workspace = this.clone();
            title_bar::buttons(side, active, hoverable, idle, move |window, cx| {
                workspace.update(cx, |workspace, cx| {
                    workspace.ask_to_close(Target::Window, window, cx);
                });
            })
        };
        let tabs = self.render_tabs(window, cx);
        let hidden = self.strip().hidden();
        let strip_bounds = self.strip_bounds.clone();
        let workspace = cx.entity();

        div()
            .id("tab-bar")
            .flex()
            .flex_none()
            .items_center()
            .h(title_bar::HEIGHT)
            .bg(Hsla::from(self.palette.bar))
            .rounded_tl(corners.top_left)
            .rounded_tr(corners.top_right)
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
                    .relative()
                    .flex()
                    .h_full()
                    .min_w_0()
                    .on_children_prepainted(move |bounds, window, cx| {
                        let Some(&bounds) = bounds.first() else {
                            return;
                        };
                        let previous = strip_bounds.replace(bounds);
                        if previous.size.width != bounds.size.width {
                            // Less room may have pushed the active tab out of sight.
                            let workspace = workspace.clone();
                            window.defer(cx, move |_, cx| {
                                workspace.update(cx, |workspace, cx| {
                                    workspace.show_active_tab();
                                    cx.notify();
                                });
                            });
                        }
                    })
                    .child(
                        div()
                            .id("tab-strip")
                            .debug_selector(|| "tab-strip".into())
                            .relative()
                            .flex()
                            .h_full()
                            .min_w_0()
                            .overflow_x_scroll()
                            .track_scroll(&self.strip_scroll)
                            .children(tabs),
                    )
                    .when(hidden.left, |strip| {
                        strip.child(self.arrow(End::Left, hoverable, cx))
                    })
                    .when(hidden.right, |strip| {
                        strip.child(self.arrow(End::Right, hoverable, cx))
                    }),
            )
            .child(
                div().flex_none().px_1().child(
                    self.bar_button("new-tab", "+", hoverable)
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
        let strip = self.strip();
        let now = Instant::now();
        let hoverable = title_bar::mouse_is_inside(window);
        let floating = self.drag.floating(strip);
        let mut on_top = None;
        let mut sliding = false;
        let mut tabs = Vec::with_capacity(self.tabs.len() + 1);

        for (index, tab) in self.tabs.iter().enumerate() {
            let element = self.render_tab(index, tab, hoverable, cx);
            if let Some((_, left)) = floating.filter(|(id, _)| *id == tab.id) {
                tabs.push(slot().into_any_element());
                on_top = Some(element.absolute().h_full().left(left).w(strip.tab_width));
                continue;
            }
            let offset = tab.slide.and_then(|slide| slide.offset(now));
            sliding |= offset.is_some();
            // The tab moves inside its slot. Moving the slot would change how far the strip scrolls.
            let element = element
                .absolute()
                .size_full()
                .left(offset.unwrap_or_default());
            tabs.push(slot().relative().child(element).into_any_element());
        }
        tabs.extend(on_top.map(IntoElement::into_any_element));

        if sliding {
            window.request_animation_frame();
        }
        tabs
    }

    fn render_tab(
        &self,
        index: usize,
        tab: &Tab,
        hoverable: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let active = index == self.tabs.active_index();
        let (background, text) = if active {
            (self.palette.background, self.palette.ansi[14])
        } else {
            (self.palette.bar, self.palette.muted)
        };
        // Follows the tab when it moves, so it keeps its hover state.
        let id = tab.id;
        let group = format!("tab-{id}");
        let title = tab
            .active_view()
            .map_or_else(Default::default, |view| view.read(cx).title());
        let label = tab_title::label(&title, &self.user, &self.host).to_owned();

        div()
            .id(("tab", id))
            .debug_selector(|| format!("tab-{index}"))
            .when(hoverable, |tab| tab.group(group.clone()))
            .flex()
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
                    workspace.ask_to_close_tab(index, window, cx);
                }),
            )
            .child(div().flex_1().min_w_0().truncate().child(label))
            .child(
                self.bar_button(("close-tab", id), "×", hoverable)
                    .debug_selector(|| format!("close-tab-{index}"))
                    .when(!active, |button| {
                        button
                            .invisible()
                            .group_hover(group, |style| style.visible())
                    })
                    .on_click(cx.listener(move |workspace, _, window, cx| {
                        workspace.ask_to_close_tab(index, window, cx);
                    })),
            )
            // The active tab's background already sets it apart from its neighbors.
            .when(!active && index + 1 != self.tabs.active_index(), |tab| {
                tab.child(
                    div()
                        .absolute()
                        .right_0()
                        .top(px(11.0))
                        .w(px(1.0))
                        .h(px(16.0))
                        .bg(Hsla::from(self.palette.selection)),
                )
            })
    }

    /// Marks an end of the strip that has more tabs, and pages toward them.
    fn arrow(&self, end: End, hoverable: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let bar = Hsla::from(self.palette.bar);
        let (name, symbol, angle) = match end {
            End::Left => ("more-left", "‹", 90.0),
            End::Right => ("more-right", "›", 270.0),
        };
        let hover = Hsla::from(self.palette.ansi[14]);
        div()
            .id(name)
            .debug_selector(|| name.into())
            .absolute()
            .top_0()
            .map(|arrow| match end {
                End::Left => arrow.left_0(),
                End::Right => arrow.right_0(),
            })
            .flex()
            .items_center()
            .justify_center()
            .w(ARROW_WIDTH)
            .h_full()
            // Solid behind the arrow, then fading over the tab that passes beneath it.
            .bg(linear_gradient(
                angle,
                linear_color_stop(bar, 0.7),
                linear_color_stop(bar.opacity(0.0), 1.0),
            ))
            .text_size(px(16.0))
            .text_color(Hsla::from(self.palette.muted))
            .when(hoverable, |arrow| {
                arrow.hover(move |style| style.text_color(hover))
            })
            // Block the tab underneath, but let the wheel through to the strip.
            .block_mouse_except_scroll()
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(cx.listener(move |workspace, _, _, cx| {
                workspace.scroll_strip(workspace.strip().scroll_page(end));
                cx.notify();
            }))
            .child(symbol)
    }

    fn bar_button(
        &self,
        id: impl Into<ElementId>,
        label: &'static str,
        hoverable: bool,
    ) -> Stateful<Div> {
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
            .when(hoverable, |button| {
                button.hover(move |style| style.bg(hover))
            })
            // Keep a press here from also selecting the tab underneath or dragging the window.
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .child(label)
    }
}

/// The space one tab takes. The widths here are the ones `TabStrip` calculates with.
fn slot() -> Div {
    div().w(MAX_TAB_WIDTH).min_w(MIN_TAB_WIDTH).h_full()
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
