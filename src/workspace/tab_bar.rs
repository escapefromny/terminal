//! Draws the tab bar, which is also the window's title bar.

use efnyui::buttons;
use gpui::{
    Context, Div, ElementId, Hsla, IntoElement, MouseButton, MouseDownEvent, ParentElement,
    Stateful, Styled, Window, div, prelude::*, px,
};

use super::bar_background::{TabBounds, background};
use super::closing::Target;
use super::gear::gear;
use super::{OpenSettings, Workspace, dragging};
use crate::settings;
use crate::tab_strip::End;
use crate::title_bar::{self, Ends};
use crate::view::tip::{shortcut, tip};
use crate::window_frame::WindowFrame;

impl Workspace {
    pub(super) fn render_tab_bar(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ends = Ends::current(window, cx);
        let corners = WindowFrame::of(window).corners();
        let hoverable = title_bar::mouse_is_inside(window);
        let dark = self.palette.is_dark();
        let this = cx.entity();
        let window_buttons = |side: &[_], window: &Window| {
            let workspace = this.clone();
            let drawn = buttons::draw(side, dark, window, move |window, cx| {
                workspace.update(cx, |workspace, cx| {
                    workspace.ask_to_close(Target::Window, window, cx);
                });
            });
            drawn.map(|drawn| div().flex_none().px(buttons::INSET).child(drawn))
        };
        let active_tab = TabBounds::default();
        let tabs = self.render_tabs(&active_tab, window, cx);
        let opacity = settings::opacity(cx);
        let [bar, front] = [self.palette.bar, self.palette.background]
            .map(|color| Hsla::from(color).opacity(opacity));
        // Across from the window's buttons.
        let gear_first = ends.left.is_empty() && !ends.right.is_empty();
        let gear = self.settings_button(hoverable, window, cx);
        let (first, last) = if gear_first {
            (Some(gear), None)
        } else {
            (None, Some(gear))
        };
        let hidden = self.strip().hidden();
        let strip_bounds = self.strip_bounds.clone();
        let workspace = cx.entity();

        div()
            .id("tab-bar")
            .flex()
            .flex_none()
            .items_center()
            .h(title_bar::HEIGHT)
            .relative()
            .text_size(px(12.0))
            .child(background(
                bar,
                front,
                corners,
                active_tab,
                self.strip_bounds.clone(),
            ))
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
            .children(window_buttons(&ends.left, window))
            .child(grab_area("grab-start").flex_none().w(ends.reserved))
            .children(first)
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
            .children(last)
            .children(window_buttons(&ends.right, window))
    }

    fn settings_button(
        &self,
        hoverable: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let focus = self.tabs.active().and_then(|tab| tab.focus_handle(cx));
        let keys = focus.and_then(|focus| shortcut(&OpenSettings, &focus, window));
        let text = keys.map_or("Settings".into(), |keys| format!("Settings  {keys}"));
        let picture = gear(self.palette.muted.into());
        div().flex_none().px_2().child(
            self.bar_button("open-settings", picture, hoverable)
                .debug_selector(|| "open-settings".into())
                .tooltip(tip(text, &self.palette))
                .on_click(cx.listener(|workspace, _, window, cx| {
                    workspace.open_settings(window, cx);
                })),
        )
    }

    pub(super) fn bar_button(
        &self,
        id: impl Into<ElementId>,
        label: impl IntoElement,
        hoverable: bool,
    ) -> Stateful<Div> {
        let hover = self.palette.faint();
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
