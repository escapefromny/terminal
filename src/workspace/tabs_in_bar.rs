//! Draws the tabs in the tab bar.

use std::time::Instant;

use gpui::{
    AnyElement, Context, Div, Hsla, IntoElement, MouseButton, MouseDownEvent, ParentElement,
    Stateful, Styled, Window, div, linear_color_stop, linear_gradient, prelude::*, px,
};

use super::bar_background::{TabBounds, note_bounds};
use super::{Tab, Workspace};
use crate::tab_strip::{ARROW_WIDTH, End, MAX_TAB_WIDTH, MIN_TAB_WIDTH};
use crate::tab_title;
use crate::title_bar;

impl Workspace {
    /// Tabs in their slots, except that one being dragged leaves a gap and is drawn last, over
    /// the others.
    pub(super) fn render_tabs(
        &self,
        active_bounds: &TabBounds,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let strip = self.strip();
        let now = Instant::now();
        let hoverable = title_bar::mouse_is_inside(window);
        let floating = self.drag.floating(strip);
        let mut on_top = None;
        let mut sliding = false;
        let mut tabs = Vec::with_capacity(self.tabs.len() + 1);

        for (index, tab) in self.tabs.iter().enumerate() {
            let floats = floating.filter(|(id, _)| *id == tab.id);
            let offset = tab.slide.and_then(|slide| slide.offset(now));
            let moving = floats.is_some() || offset.is_some();
            let element = self
                .render_tab(index, tab, hoverable, cx)
                // One that is moving can pass over others, and has to hide them.
                .when(moving, |element| element.bg(self.tab_colors(index).0))
                .when(index == self.tabs.active_index(), |element| {
                    element.child(note_bounds(active_bounds.clone()))
                });
            if let Some((_, left)) = floats {
                tabs.push(slot().into_any_element());
                on_top = Some(element.absolute().h_full().left(left).w(strip.tab_width));
                continue;
            }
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
        let (_, text) = self.tab_colors(index);
        // Follows the tab when it moves, so it keeps its hover state.
        let id = tab.id;
        let group = format!("tab-{id}");
        let title = tab.title(cx);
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
            .text_color(text)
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

    /// A tab's background and text.
    fn tab_colors(&self, index: usize) -> (Hsla, Hsla) {
        let (background, text) = if index == self.tabs.active_index() {
            (self.palette.background, self.palette.ansi[14])
        } else {
            (self.palette.bar, self.palette.muted)
        };
        (background.into(), text.into())
    }

    /// Marks an end of the strip that has more tabs, and pages toward them.
    pub(super) fn arrow(
        &self,
        end: End,
        hoverable: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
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
}

/// The space one tab takes. The widths here are the ones `TabStrip` calculates with.
fn slot() -> Div {
    div().w(MAX_TAB_WIDTH).min_w(MIN_TAB_WIDTH).h_full()
}
