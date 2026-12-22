//! The pieces that settings are made of.

use gpui::{
    App, Div, FontWeight, IntoElement, ParentElement, Pixels, Stateful, Styled, Window, div,
    prelude::*, px,
};

use super::SettingsView;
use crate::settings::{self, Settings};
use crate::title_bar;
use crate::window_frame::WindowFrame;

impl SettingsView {
    pub(super) fn heading(&self, title: &'static str) -> Div {
        div()
            .text_size(px(17.0))
            .font_weight(FontWeight::BOLD)
            .child(title)
    }

    pub(super) fn section(&self, title: &'static str) -> Div {
        let section = div().flex().flex_col().gap_3();
        section.child(self.heading(title))
    }

    pub(super) fn line(&self) -> Div {
        div().h(px(1.0)).bg(self.palette.faint())
    }

    pub(super) fn row(&self, label: &'static str, control: impl IntoElement) -> Div {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .min_h(px(28.0))
            .child(div().min_w_0().child(label))
            .child(control)
    }

    /// A small button with a border.
    pub(super) fn button(
        &self,
        id: &'static str,
        label: &'static str,
        window: &Window,
    ) -> Stateful<Div> {
        let hover = self.palette.faint();
        div()
            .id(id)
            .debug_selector(move || id.into())
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(px(26.0))
            .min_w(px(26.0))
            .px_2()
            .rounded_md()
            .border_1()
            .border_color(hover)
            .cursor_pointer()
            .when(title_bar::mouse_is_inside(window), |button| {
                button.hover(move |style| style.bg(hover))
            })
            .child(label)
    }

    pub(super) fn switch(
        &self,
        id: &'static str,
        on: bool,
        flip: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Stateful<Div> {
        let track = if on {
            self.palette.accent
        } else {
            self.palette.muted
        };
        div()
            .id(id)
            .debug_selector(move || id.into())
            .flex()
            .flex_none()
            .when(on, |switch| switch.justify_end())
            .w(px(36.0))
            .h(px(20.0))
            .p(px(3.0))
            .rounded_full()
            .cursor_pointer()
            .bg(self.color(track))
            .child(div().size(px(14.0)).rounded_full().bg(gpui::white()))
            .on_click(move |_, window, cx| flip(window, cx))
    }

    pub(super) fn size_control(
        &self,
        chosen: &Settings,
        window: &Window,
    ) -> impl IntoElement + use<> {
        let step = |by: f32| {
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                settings::change(cx, |settings| settings.resize_text(by));
                settings::save(cx);
            }
        };
        let smaller = self.button("smaller", "−", window);
        let larger = self.button("larger", "+", window);
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(smaller.on_click(step(-1.0)))
            .child(
                div()
                    .min_w(px(32.0))
                    .text_center()
                    .child(chosen.font_size.to_string()),
            )
            .child(larger.on_click(step(1.0)))
    }

    /// How round the window is where this tab ends.
    pub(super) fn lower_left(&self, window: &Window) -> Pixels {
        WindowFrame::of(window).corners().bottom_left
    }
}
